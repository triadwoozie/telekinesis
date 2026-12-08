use egui::Context;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tk_core::updater::{self, AppUpdateInfo, DownloadProgress, UpdateClient};
use tk_platform::updater::{RelaunchTarget, StagedUpdate, cleanup_old_update_artifacts};
use tokio::sync::{mpsc, watch};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, Default)]
pub(crate) enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    CheckFailed(String),
    Available {
        info: Arc<AppUpdateInfo>,
        error: Option<String>,
    },
    Downloading {
        info: Arc<AppUpdateInfo>,
        progress: DownloadProgress,
    },
    Ready {
        info: Arc<AppUpdateInfo>,
        error: Option<String>,
    },
    Restarting(Arc<AppUpdateInfo>),
    Relaunching,
}

impl State {
    pub(crate) fn release(&self) -> Option<&AppUpdateInfo> {
        match self {
            Self::Available { info, .. }
            | Self::Downloading { info, .. }
            | Self::Ready { info, .. }
            | Self::Restarting(info) => Some(info),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Command {
    Check,
    Download,
    Restart,
}

pub(crate) struct Handle {
    pub(crate) commands: mpsc::Sender<Command>,
    pub(crate) state: watch::Receiver<State>,
}

pub(crate) struct Worker {
    commands: mpsc::Receiver<Command>,
    state: watch::Sender<State>,
    ctx: Context,
}

pub(crate) fn channel(ctx: Context) -> (Handle, Worker) {
    let (send_command, commands) = mpsc::channel(1);
    let (state, view) = watch::channel(State::Idle);
    (
        Handle {
            commands: send_command,
            state: view,
        },
        Worker {
            commands,
            state,
            ctx,
        },
    )
}

enum Prepared {
    Staged(StagedUpdate),
    Installed(RelaunchTarget),
}

impl Worker {
    fn publish(&self, state: State) {
        self.state.send_replace(state);
        self.ctx.request_repaint();
    }

    pub(crate) async fn run(mut self, auto_check: bool, updates_dir: PathBuf, data_dir: PathBuf) {
        let mut cleanup = Some(tokio::task::spawn_blocking(|| {
            if let Err(err) = cleanup_old_update_artifacts() {
                tracing::warn!(%err, "Could not clean up previous app update");
            }
        }));
        let startup_delay = tokio::time::sleep(Duration::from_secs(2));
        tokio::pin!(startup_delay);
        let mut startup_check = auto_check;
        let mut prepared = None;
        let mut client = None;

        loop {
            let command = tokio::select! {
                biased;
                command = self.commands.recv() => {
                    let Some(command) = command else { return };
                    command
                }
                () = &mut startup_delay, if startup_check => Command::Check,
            };
            let state = self.state.borrow().clone();
            match (command, state) {
                (
                    Command::Check,
                    State::Idle | State::UpToDate | State::CheckFailed(_) | State::Available { .. },
                ) => {
                    startup_check = false;
                    self.publish(State::Checking);
                    let result =
                        match UpdateClient::new(&data_dir.join(updater::TOKEN_FILENAME)).await {
                            Ok(http) => {
                                let result = updater::check_for_updates(&http).await;
                                client = Some(http);
                                result
                            }
                            Err(err) => {
                                self.publish(State::CheckFailed(err.to_string()));
                                continue;
                            }
                        };
                    self.publish(match result {
                        Ok(Some(mut info)) => {
                            info.title = release_text(&info.title, 200);
                            info.notes = release_text(&info.notes, 12_000);
                            State::Available {
                                info: Arc::new(info),
                                error: None,
                            }
                        }
                        Ok(None) => State::UpToDate,
                        Err(err) => State::CheckFailed(err.to_string()),
                    });
                }
                (Command::Download, State::Available { info, .. }) => match &client {
                    Some(client) => match self.download(client, &updates_dir, &info).await {
                        Ok(update) => {
                            prepared = Some(Prepared::Staged(update));
                            self.publish(State::Ready { info, error: None });
                        }
                        Err(error) => self.publish(State::Available {
                            info,
                            error: Some(error),
                        }),
                    },
                    None => self.publish(State::CheckFailed(
                        "The update connection was lost. Check again.".into(),
                    )),
                },
                (Command::Restart, State::Ready { info, .. }) => {
                    let Some(update) = prepared.take() else {
                        self.publish(State::Available {
                            info,
                            error: Some("The staged update was lost. Download it again.".into()),
                        });
                        continue;
                    };
                    self.publish(State::Restarting(Arc::clone(&info)));
                    if let Some(cleanup) = cleanup.take()
                        && let Err(err) = cleanup.await
                    {
                        tracing::warn!(%err, "Update cleanup task stopped");
                    }
                    match tokio::task::spawn_blocking(move || restart(update)).await {
                        Ok(Ok(())) => {
                            self.publish(State::Relaunching);
                            return;
                        }
                        Ok(Err((update, error))) => {
                            prepared = Some(update);
                            self.publish(State::Ready {
                                info,
                                error: Some(error),
                            });
                        }
                        Err(err) => self.publish(State::Available {
                            info,
                            error: Some(format!("Update restart task stopped: {err}")),
                        }),
                    }
                }
                _ => tracing::debug!(?command, "Ignoring an app update command outside its phase"),
            }
        }
    }

    async fn download(
        &self,
        client: &UpdateClient,
        updates_dir: &std::path::Path,
        info: &Arc<AppUpdateInfo>,
    ) -> Result<StagedUpdate, String> {
        let asset = info.installable_asset().map_err(|err| err.to_string())?;
        self.publish(State::Downloading {
            info: Arc::clone(info),
            progress: DownloadProgress {
                total_bytes: (asset.size != 0).then_some(asset.size),
                ..Default::default()
            },
        });
        let mut last_report = Instant::now();
        let verified =
            updater::download_and_verify_update(client, asset, updates_dir, |progress| {
                if progress.verifying || last_report.elapsed() >= Duration::from_millis(40) {
                    last_report = Instant::now();
                    self.publish(State::Downloading {
                        info: Arc::clone(info),
                        progress,
                    });
                }
            })
            .await
            .map_err(|err| err.to_string())?;
        tokio::task::spawn_blocking(move || StagedUpdate::prepare(verified))
            .await
            .map_err(|err| format!("Could not prepare the update: {err}"))?
            .map_err(|err| err.to_string())
    }
}

pub(crate) fn release_text(text: &str, limit: usize) -> String {
    let mut graphemes = text
        .graphemes(true)
        .filter(|grapheme| emojis::get(grapheme).is_none());
    let mut preview: String = graphemes.by_ref().take(limit).collect();
    if graphemes.next().is_some() {
        preview.push_str("...");
    }
    preview
}

fn restart(update: Prepared) -> Result<(), (Prepared, String)> {
    let target = match update {
        Prepared::Staged(staged) => match staged.apply() {
            Ok(target) => target,
            Err(err) => {
                return Err((
                    Prepared::Staged(staged),
                    format!("Could not apply the update: {err}"),
                ));
            }
        },
        Prepared::Installed(target) => target,
    };
    target.relaunch_current_exe().map_err(|err| {
        (
            Prepared::Installed(target),
            format!("The update was installed, but Telekinesis could not restart: {err}"),
        )
    })
}
