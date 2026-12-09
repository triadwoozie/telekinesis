use tk_core::InstallStage;

const DOWNLOADING_VERBS: &[&str] = &[
    "Divining",
    "Siphoning",
    "Threading",
    "Beaming",
    "Foretelling",
];
const VERIFYING_VERBS: &[&str] = &[
    "Safeguarding",
    "Reflecting",
    "Shielding",
    "Attuning",
    "Warding",
];
const PREFIX_VERBS: &[&str] = &["Duplicating", "Substituting", "Mirroring", "Phasing"];
const UNPACKING_VERBS: &[&str] = &[
    "Bending",
    "Slicing",
    "Untangling",
    "Reconstructing",
    "Channeling",
    "Overcharging",
    "Plotting",
    "Enduring",
    "Meditating",
    "Levitating",
];
const DEPS_VERBS: &[&str] = &["Triangulating", "Focusing", "Synthesizing", "Calibrating"];
const FINALIZING_VERBS: &[&str] = &["Warping", "Manifesting", "Gleaming", "Polishing"];

/// Cycles through stage-mapped Alakazam moveset verbs every 10 seconds.
pub fn install_status_verb(stage: InstallStage, elapsed_secs: f64) -> &'static str {
    let pool: &[&str] = match stage {
        InstallStage::Pending | InstallStage::Downloading => DOWNLOADING_VERBS,
        InstallStage::VerifyingBins => VERIFYING_VERBS,
        InstallStage::PreparingPrefix => PREFIX_VERBS,
        InstallStage::UnpackingRepack => UNPACKING_VERBS,
        InstallStage::InstallingDependencies => DEPS_VERBS,
        InstallStage::FinalizingLibrary => FINALIZING_VERBS,
        InstallStage::Paused => &["Meditating"],
        InstallStage::Completed => &["Manifested"],
        InstallStage::Cancelled => &["Cancelled"],
        InstallStage::Failed => &["Failed"],
    };
    let idx = ((elapsed_secs.max(0.0) / 10.0).floor() as usize) % pool.len();
    pool[idx]
}

/// Ping-pong ellipsis sequence (`"."` -> `".."` -> `"..."` -> `".."`) at `450 ms` per step.
pub fn ping_pong_ellipsis(elapsed_secs: f64) -> &'static str {
    const DOTS: [&str; 4] = [".", "..", "...", ".."];
    let step = ((elapsed_secs.max(0.0) / 0.45).floor() as usize) % DOTS.len();
    DOTS[step]
}

/// Formats the rotating stage verb with animated ping-pong trailing dots when active.
pub fn format_install_verb_animated(
    stage: InstallStage,
    elapsed_secs: f64,
    active: bool,
) -> String {
    let verb = install_status_verb(stage, elapsed_secs);
    if active {
        format!("{verb}{}", ping_pong_ellipsis(elapsed_secs))
    } else {
        format!("{verb}...")
    }
}

/// Convenience helper for UI widgets that also schedules a 450 ms repaint when active
/// so ping-pong dots (`"."` -> `".."` -> `"..."` -> `".."`) animate continuously.
#[allow(dead_code)]
pub fn format_install_verb_ui(ui: &eframe::egui::Ui, stage: InstallStage, active: bool) -> String {
    let elapsed = ui.input(|i| i.time);
    if active {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(450));
    }
    format_install_verb_animated(stage, elapsed, active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_status_verb_rotates_every_10_seconds() {
        assert_eq!(
            install_status_verb(InstallStage::Downloading, 0.0),
            "Divining"
        );
        assert_eq!(
            install_status_verb(InstallStage::Downloading, 9.9),
            "Divining"
        );
        assert_eq!(
            install_status_verb(InstallStage::Downloading, 10.1),
            "Siphoning"
        );
        assert_eq!(
            install_status_verb(InstallStage::UnpackingRepack, 0.0),
            "Bending"
        );
        assert_eq!(
            install_status_verb(InstallStage::UnpackingRepack, 10.1),
            "Slicing"
        );
        assert_eq!(
            install_status_verb(InstallStage::VerifyingBins, 20.1),
            "Shielding"
        );
    }

    #[test]
    fn ping_pong_ellipsis_cycles_dots_at_450ms_steps() {
        assert_eq!(ping_pong_ellipsis(0.0), ".");
        assert_eq!(ping_pong_ellipsis(0.50), "..");
        assert_eq!(ping_pong_ellipsis(0.95), "...");
        assert_eq!(ping_pong_ellipsis(1.40), "..");
        assert_eq!(ping_pong_ellipsis(1.85), ".");
        assert_eq!(
            format_install_verb_animated(InstallStage::Downloading, 0.50, true),
            "Divining.."
        );
    }
}
