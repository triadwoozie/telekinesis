#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Embedded Telekinesis bent-spoon SVG icon (`icons/3.svg`).
const SPOON_SVG_BYTES: &[u8] = include_bytes!("../../../icons/3.svg");

/// Embedded Telekinesis application icon (`appicon.png` at project root).
const APP_ICON_PNG: &[u8] = include_bytes!("../../../appicon.png");

/// Embedded installer payload (`payload.zip` created by CI or empty fallback).
const PAYLOAD_ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct LanguageChoice {
    name: &'static str,
    code: &'static str,
}

const LANGUAGES: &[LanguageChoice] = &[
    LanguageChoice {
        name: "English (Default)",
        code: "english",
    },
    LanguageChoice {
        name: "Japanese",
        code: "japanese",
    },
    LanguageChoice {
        name: "Russian",
        code: "russian",
    },
    LanguageChoice {
        name: "French",
        code: "french",
    },
    LanguageChoice {
        name: "German",
        code: "german",
    },
    LanguageChoice {
        name: "Spanish",
        code: "spanish",
    },
    LanguageChoice {
        name: "Italian",
        code: "italian",
    },
    LanguageChoice {
        name: "Portuguese (Brazil)",
        code: "portuguese-brazil",
    },
    LanguageChoice {
        name: "Polish",
        code: "polish",
    },
    LanguageChoice {
        name: "Korean",
        code: "korean",
    },
    LanguageChoice {
        name: "Simplified Chinese",
        code: "chinese-simplified",
    },
    LanguageChoice {
        name: "Traditional Chinese",
        code: "chinese-traditional",
    },
];

#[derive(Clone, Debug)]
enum InstallMsg {
    Progress(f32, String),
    Finished(PathBuf),
    Error(String),
}

#[derive(PartialEq, Eq)]
enum InstallState {
    Ready,
    Installing,
    Finished(PathBuf),
    Failed(String),
}

struct InstallerApp {
    target_dir: PathBuf,
    selected_lang_idx: usize,
    show_lang_menu: bool,
    create_shortcuts: bool,
    state: InstallState,
    progress: f32,
    status_label: String,
    tx: Sender<InstallMsg>,
    rx: Receiver<InstallMsg>,
    icon_texture: Option<egui::TextureHandle>,
    icon_aspect: f32,
    gradient_texture: egui::TextureHandle,
    screenshot_path: Option<PathBuf>,
    screenshot_frames: u32,
    screenshot_requested: bool,
}

impl InstallerApp {
    fn new(cc: &eframe::CreationContext<'_>, screenshot_path: Option<PathBuf>) -> Self {
        install_phosphor_fonts(&cc.egui_ctx);
        let (tx, rx) = channel();

        let (icon_texture, icon_aspect) =
            if let Some((w, h, rgba)) = rasterize_svg_rgba(SPOON_SVG_BYTES, 96) {
                let aspect = w as f32 / (h as f32).max(1.0);
                let color_image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                let tex = cc.egui_ctx.load_texture(
                    "tk_installer_spoon",
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                (Some(tex), aspect)
            } else {
                (None, 1.0)
            };

        // 1x256 vertical dark-charcoal gradient (#1e1f22 -> #161618)
        let gradient_texture = {
            let mut pixels = Vec::with_capacity(256 * 4);
            let top = [0x1eu8, 0x1fu8, 0x22u8, 255u8];
            let bot = [0x16u8, 0x16u8, 0x18u8, 255u8];
            for i in 0..256 {
                let t = i as f32 / 255.0;
                let r = (top[0] as f32 * (1.0 - t) + bot[0] as f32 * t).round() as u8;
                let g = (top[1] as f32 * (1.0 - t) + bot[1] as f32 * t).round() as u8;
                let b = (top[2] as f32 * (1.0 - t) + bot[2] as f32 * t).round() as u8;
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([1, 256], &pixels);
            cc.egui_ctx
                .load_texture("tk_installer_bg", img, egui::TextureOptions::LINEAR)
        };

        Self {
            target_dir: default_install_dir(),
            selected_lang_idx: 0,
            show_lang_menu: false,
            create_shortcuts: true,
            state: InstallState::Ready,
            progress: 0.0,
            status_label: "Ready to install".to_string(),
            tx,
            rx,
            icon_texture,
            icon_aspect,
            gradient_texture,
            screenshot_path,
            screenshot_frames: 0,
            screenshot_requested: false,
        }
    }

    fn start_installation(&mut self) {
        self.state = InstallState::Installing;
        self.progress = 0.05;
        self.status_label = "Preparing installation...".to_string();

        let tx = self.tx.clone();
        let target_dir = self.target_dir.clone();
        let lang_code = LANGUAGES[self.selected_lang_idx].code;
        let create_shortcuts = self.create_shortcuts;

        std::thread::spawn(move || {
            let res = run_install(&target_dir, lang_code, create_shortcuts, |prog, msg| {
                let _ = tx.send(InstallMsg::Progress(prog, msg.to_string()));
            });

            match res {
                Ok(exe_path) => {
                    let _ = tx.send(InstallMsg::Progress(
                        1.0,
                        "Installation complete.".to_string(),
                    ));
                    let _ = tx.send(InstallMsg::Finished(exe_path));
                }
                Err(e) => {
                    let _ = tx.send(InstallMsg::Error(e));
                }
            }
        });
    }

    fn poll_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                InstallMsg::Progress(p, status) => {
                    self.progress = p;
                    self.status_label = status;
                }
                InstallMsg::Finished(exe_path) => {
                    self.state = InstallState::Finished(exe_path);
                    self.status_label = "Telekinesis was successfully installed.".to_string();
                }
                InstallMsg::Error(err) => {
                    self.state = InstallState::Failed(err.clone());
                    self.status_label = err;
                }
            }
        }
    }

    fn handle_screenshot_hook(&mut self, ctx: &egui::Context) {
        let Some(ref out_path) = self.screenshot_path else {
            return;
        };
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(color_img) = captured {
            let w = color_img.width() as u32;
            let h = color_img.height() as u32;
            let raw: Vec<u8> = color_img
                .pixels
                .iter()
                .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                .collect();
            if let Some(buf) = image::RgbaImage::from_raw(w, h, raw) {
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = buf.save(out_path);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.screenshot_frames += 1;
        if self.screenshot_frames >= 10 && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint();
    }
}

impl eframe::App for InstallerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_messages();
        self.handle_screenshot_hook(&ctx);
        if self.state == InstallState::Installing {
            ctx.request_repaint();
        }

        let rect = ui.content_rect();
        let radius = CornerRadius::same(12);

        // Background gradient (#1e1f22 -> #161618) + 1px #2e3036 border
        ui.painter().image(
            self.gradient_texture.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)),
            StrokeKind::Inside,
        );

        // Top 42px frameless draggable titlebar
        let titlebar_rect = Rect::from_min_size(rect.min, vec2(rect.width(), 42.0));
        let drag_rect = Rect::from_min_max(rect.min, pos2(rect.max.x - 90.0, titlebar_rect.max.y));
        let drag_resp = ui.interact(drag_rect, ui.id().with("titlebar_drag"), Sense::drag());
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // Top-right circular Close & Minimize buttons (12px inset from top-right)
        let close_pos = pos2(rect.max.x - 26.0, rect.min.y + 26.0);
        let close_rect = Rect::from_center_size(close_pos, vec2(28.0, 28.0));
        let close_resp = ui.interact(close_rect, ui.id().with("btn_close"), Sense::click());
        ui.painter().circle_filled(
            close_pos,
            14.0,
            if close_resp.hovered() {
                Color32::from_rgb(0x96, 0x44, 0x3a)
            } else {
                Color32::from_rgb(0x28, 0x29, 0x2e)
            },
        );
        ui.painter().text(
            close_pos,
            egui::Align2::CENTER_CENTER,
            phosphor_egui::regular::X,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(0xf0, 0xed, 0xe6),
        );
        if close_resp.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        let min_pos = pos2(rect.max.x - 62.0, rect.min.y + 26.0);
        let min_rect = Rect::from_center_size(min_pos, vec2(28.0, 28.0));
        let min_resp = ui.interact(min_rect, ui.id().with("btn_min"), Sense::click());
        ui.painter().circle_filled(
            min_pos,
            14.0,
            if min_resp.hovered() {
                Color32::from_rgb(0x34, 0x35, 0x3c)
            } else {
                Color32::from_rgb(0x28, 0x29, 0x2e)
            },
        );
        ui.painter().text(
            min_pos,
            egui::Align2::CENTER_CENTER,
            phosphor_egui::regular::MINUS,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(0xf0, 0xed, 0xe6),
        );
        if min_resp.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Smoothly adjust window height when the language dropdown opens
        let target_h = if self.show_lang_menu && self.state == InstallState::Ready {
            420.0
        } else {
            372.0
        };
        let anim_h = ctx.animate_value_with_time(ui.id().with("wizard_h"), target_h, 0.16);
        if (rect.height() - anim_h).abs() > 0.5 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(500.0, anim_h)));
        }

        // Main centered content
        let content_rect = Rect::from_min_max(rect.min, rect.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(28.0);

                // Telekinesis Bent Spoon Hero Icon (48px tall, intrinsic aspect ratio)
                let icon_h = 48.0;
                let icon_w = (icon_h * self.icon_aspect).clamp(24.0, 96.0);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(icon_w, icon_h), Sense::hover());
                if let Some(ref tex) = self.icon_texture {
                    ui.painter().image(
                        tex.id(),
                        icon_rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                ui.add_space(12.0);
                ui.label(
                    RichText::new("Install Telekinesis")
                        .size(21.0)
                        .strong()
                        .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Set up Telekinesis game launcher and repack installer on your system.",
                    )
                    .size(13.0)
                    .color(Color32::from_rgb(0x7e, 0x80, 0x8a)),
                );
                ui.add_space(18.0);

                match &self.state {
                    InstallState::Ready => {
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(vec2(160.0, 36.0), Sense::click());
                        let bg_btn = if btn_resp.is_pointer_button_down_on() {
                            Color32::from_rgb(0xb3, 0x86, 0x00)
                        } else if btn_resp.hovered() {
                            Color32::from_rgb(0xde, 0xb0, 0x32)
                        } else {
                            Color32::from_rgb(0xc9, 0x9a, 0x26)
                        };
                        ui.painter()
                            .rect_filled(btn_rect, CornerRadius::same(8), bg_btn);

                        let cx = btn_rect.center().x;
                        let cy = btn_rect.center().y;
                        ui.painter().text(
                            pos2(cx - 24.0, cy),
                            egui::Align2::CENTER_CENTER,
                            phosphor_egui::regular::DOWNLOAD_SIMPLE,
                            egui::FontId::proportional(15.0),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        ui.painter().text(
                            pos2(cx + 12.0, cy),
                            egui::Align2::CENTER_CENTER,
                            "Install",
                            egui::FontId::proportional(13.5),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        if btn_resp.clicked() {
                            self.start_installation();
                        }
                    }
                    InstallState::Installing => {
                        let (bar_rect, _) =
                            ui.allocate_exact_size(vec2(240.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(
                            bar_rect,
                            CornerRadius::same(3),
                            Color32::from_rgb(0x16, 0x17, 0x1a),
                        );
                        let fill_w = (bar_rect.width() * self.progress.clamp(0.0, 1.0)).max(6.0);
                        ui.painter().rect_filled(
                            Rect::from_min_size(bar_rect.min, vec2(fill_w, bar_rect.height())),
                            CornerRadius::same(3),
                            Color32::from_rgb(0xc9, 0x9a, 0x26),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(&self.status_label)
                                .size(12.0)
                                .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                        );
                    }
                    InstallState::Finished(exe_path) => {
                        let exe_clone = exe_path.clone();
                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(vec2(188.0, 38.0), Sense::click());
                        let bg_btn = if btn_resp.is_pointer_button_down_on() {
                            Color32::from_rgb(0xb3, 0x86, 0x00)
                        } else if btn_resp.hovered() {
                            Color32::from_rgb(0xde, 0xb0, 0x32)
                        } else {
                            Color32::from_rgb(0xc9, 0x9a, 0x26)
                        };
                        ui.painter()
                            .rect_filled(btn_rect, CornerRadius::same(8), bg_btn);

                        let cx = btn_rect.center().x;
                        let cy = btn_rect.center().y;
                        ui.painter().text(
                            pos2(cx - 58.0, cy),
                            egui::Align2::CENTER_CENTER,
                            phosphor_egui::regular::PLAY,
                            egui::FontId::proportional(15.0),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        ui.painter().text(
                            pos2(cx + 10.0, cy),
                            egui::Align2::CENTER_CENTER,
                            "Launch Telekinesis",
                            egui::FontId::proportional(13.5),
                            Color32::from_rgb(0x14, 0x14, 0x16),
                        );
                        if btn_resp.clicked() {
                            let _ = std::process::Command::new(&exe_clone).spawn();
                            std::thread::sleep(std::time::Duration::from_millis(120));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Installation completed successfully.")
                                .size(11.5)
                                .color(Color32::from_rgb(0x4e, 0xa6, 0x7a)),
                        );
                    }
                    InstallState::Failed(err) => {
                        ui.label(
                            RichText::new(format!("Error: {err}"))
                                .size(12.0)
                                .color(Color32::from_rgb(0xe0, 0x7a, 0x6f)),
                        );
                        ui.add_space(8.0);
                        if ui.button("Retry").clicked() {
                            self.state = InstallState::Ready;
                        }
                    }
                }

                ui.add_space(20.0);
                let options_width = 400.0;
                ui.allocate_ui_with_layout(
                    vec2(options_width, 130.0),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        // Row 1: Language
                        ui.horizontal(|ui| {
                            ui.set_width(options_width);
                            ui.add_sized(
                                vec2(74.0, 18.0),
                                egui::Label::new(
                                    RichText::new("Language")
                                        .size(12.5)
                                        .color(Color32::from_rgb(0x7e, 0x80, 0x8a)),
                                ),
                            );
                            ui.label(
                                RichText::new(LANGUAGES[self.selected_lang_idx].name)
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.state == InstallState::Ready
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Change")
                                                        .size(12.5)
                                                        .strong()
                                                        .color(Color32::from_rgb(0xde, 0xb0, 0x32)),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        self.show_lang_menu = !self.show_lang_menu;
                                    }
                                },
                            );
                        });

                        if self.show_lang_menu && self.state == InstallState::Ready {
                            ui.add_space(4.0);
                            egui::Frame::new()
                                .fill(Color32::from_rgb(0x16, 0x17, 0x1a))
                                .corner_radius(CornerRadius::same(6))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x2e, 0x30, 0x36)))
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    egui::ScrollArea::vertical()
                                        .max_height(86.0)
                                        .show(ui, |ui| {
                                            for (idx, loc) in LANGUAGES.iter().enumerate() {
                                                let is_selected = idx == self.selected_lang_idx;
                                                let label = if is_selected {
                                                    format!("[x] {}", loc.name)
                                                } else {
                                                    format!("    {}", loc.name)
                                                };
                                                if ui.selectable_label(is_selected, label).clicked()
                                                {
                                                    self.selected_lang_idx = idx;
                                                    self.show_lang_menu = false;
                                                }
                                            }
                                        });
                                });
                        }

                        ui.add_space(10.0);
                        // Row 2: Location
                        ui.horizontal(|ui| {
                            ui.set_width(options_width);
                            ui.add_sized(
                                vec2(74.0, 18.0),
                                egui::Label::new(
                                    RichText::new("Location")
                                        .size(12.5)
                                        .color(Color32::from_rgb(0x7e, 0x80, 0x8a)),
                                ),
                            );
                            let raw_path = self.target_dir.to_string_lossy();
                            let display_path = if let Ok(home) = std::env::var("HOME") {
                                if raw_path.starts_with(&home) {
                                    format!("~{}", &raw_path[home.len()..])
                                } else {
                                    raw_path.to_string()
                                }
                            } else {
                                raw_path.to_string()
                            };
                            let ellipsized = middle_ellipsize(&display_path, 34);
                            ui.label(
                                RichText::new(ellipsized)
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::from_rgb(0xf0, 0xed, 0xe6)),
                            )
                            .on_hover_text(self.target_dir.to_string_lossy().as_ref());

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.state == InstallState::Ready
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Change")
                                                        .size(12.5)
                                                        .strong()
                                                        .color(Color32::from_rgb(0xde, 0xb0, 0x32)),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        && let Some(dir) = rfd::FileDialog::new()
                                            .set_directory(&self.target_dir)
                                            .pick_folder()
                                    {
                                        self.target_dir = dir;
                                    }
                                },
                            );
                        });

                        ui.add_space(14.0);
                        if self.state == InstallState::Ready {
                            ui.horizontal(|ui| {
                                ui.set_width(options_width);
                                ui.checkbox(
                                    &mut self.create_shortcuts,
                                    RichText::new("Create desktop & application menu shortcuts")
                                        .size(12.0)
                                        .color(Color32::from_rgb(0xb4, 0xb4, 0xbc)),
                                );
                            });
                        }
                        ui.add_space(24.0);
                    },
                );
            });
        });
    }
}

fn middle_ellipsize(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return s.to_string();
    }
    let keep = (max_chars - 3) / 2;
    let start: String = chars[..keep].iter().collect();
    let end: String = chars[chars.len() - keep..].iter().collect();
    format!("{start}...{end}")
}

fn default_install_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local).join("Programs").join("Telekinesis")
        } else {
            PathBuf::from(r"C:\Program Files\Telekinesis")
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            PathBuf::from(home).join(".local/share/telekinesis")
        } else {
            PathBuf::from("/usr/local/share/telekinesis")
        }
    }
}

fn run_install(
    target_dir: &Path,
    lang_code: &str,
    create_shortcuts: bool,
    mut on_progress: impl FnMut(f32, &str),
) -> Result<PathBuf, String> {
    on_progress(0.10, "Creating target directory...");
    std::fs::create_dir_all(target_dir)
        .map_err(|e| format!("Cannot create {}: {e}", target_dir.display()))?;

    if PAYLOAD_ZIP.len() > 30 {
        on_progress(0.20, "Extracting application files...");
        let cursor = std::io::Cursor::new(PAYLOAD_ZIP);
        let mut archive = zip::ZipArchive::new(cursor).map_err(|e| format!("Invalid zip: {e}"))?;
        let count = archive.len();

        for i in 0..count {
            let mut file = archive.by_index(i).map_err(|e| format!("Zip entry: {e}"))?;
            let raw_name = file
                .name()
                .map_err(|e| format!("Zip entry name: {e}"))?
                .to_string();
            let entry_name = raw_name.replace('\\', "/");
            if entry_name.contains("..") || entry_name.starts_with('/') {
                continue;
            }
            let out_path = target_dir.join(&entry_name);

            if file.is_dir() {
                let _ = std::fs::create_dir_all(&out_path);
            } else {
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let mut out_file = std::fs::File::create(&out_path)
                    .map_err(|e| format!("Cannot create {}: {e}", out_path.display()))?;
                std::io::copy(&mut file, &mut out_file)
                    .map_err(|e| format!("Cannot extract {}: {e}", out_path.display()))?;

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Some(mode) = file.unix_mode() {
                        let _ = std::fs::set_permissions(
                            &out_path,
                            std::fs::Permissions::from_mode(mode),
                        );
                    } else if entry_name == "telekinesis" || entry_name.ends_with("/telekinesis") {
                        let _ = std::fs::set_permissions(
                            &out_path,
                            std::fs::Permissions::from_mode(0o755),
                        );
                    }
                }
            }

            let prog = 0.20 + (i as f32 / count.max(1) as f32) * 0.55;
            if i % 4 == 0 || i + 1 == count {
                on_progress(prog, &format!("Extracting {raw_name}..."));
            }
        }
    }

    on_progress(0.80, "Saving installer preferences...");
    let _ = std::fs::write(target_dir.join("preferred_language.txt"), lang_code);

    let installed_exe = if cfg!(windows) {
        target_dir.join("telekinesis.exe")
    } else {
        let in_bin = target_dir.join("bin").join("telekinesis");
        if in_bin.exists() {
            in_bin
        } else {
            target_dir.join("telekinesis")
        }
    };

    if create_shortcuts {
        on_progress(0.88, "Creating shortcuts and desktop integration...");
        configure_system_integration(target_dir, &installed_exe)?;
    }

    on_progress(0.98, "Finalizing...");
    std::thread::sleep(std::time::Duration::from_millis(120));
    Ok(installed_exe)
}

fn configure_system_integration(target_dir: &Path, installed_exe: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile,
        };
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegSetValueExW,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{Interface, PCWSTR};

        let exe_str = installed_exe.to_string_lossy().into_owned();
        let dir_str = target_dir.to_string_lossy().into_owned();
        let to_wide = |s: &str| -> Vec<u16> {
            std::ffi::OsStr::new(s)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut lnk_targets = Vec::new();
            if let Ok(appdata) = std::env::var("APPDATA") {
                let sm = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
                let _ = std::fs::create_dir_all(&sm);
                lnk_targets.push(sm.join("Telekinesis.lnk"));
            }
            if let Ok(profile) = std::env::var("USERPROFILE") {
                lnk_targets.push(PathBuf::from(profile).join(r"Desktop\Telekinesis.lnk"));
            }
            for lnk_path in lnk_targets {
                if let Ok(link) =
                    CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER)
                {
                    let exe_w = to_wide(&exe_str);
                    let dir_w = to_wide(&dir_str);
                    let desc_w = to_wide("Telekinesis Game Launcher & Repack Installer");
                    let _ = link.SetPath(PCWSTR(exe_w.as_ptr()));
                    let _ = link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()));
                    let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));
                    if let Ok(pf) = link.cast::<IPersistFile>() {
                        let lnk_w = to_wide(&lnk_path.to_string_lossy());
                        let _ = pf.Save(PCWSTR(lnk_w.as_ptr()), true);
                    }
                }
            }
            CoUninitialize();

            // Register Add/Remove Programs uninstall entry
            let subkey_w =
                to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Telekinesis");
            let mut hkey = Default::default();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
            .is_ok()
            {
                let set_sz = |name: &str, val: &str| {
                    let name_w = to_wide(name);
                    let val_w = to_wide(val);
                    let bytes =
                        std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
                    let _ =
                        RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), Some(0), REG_SZ, Some(bytes));
                };
                set_sz("DisplayName", "Telekinesis");
                set_sz("DisplayVersion", env!("CARGO_PKG_VERSION"));
                set_sz("Publisher", "triadwoozie");
                set_sz("InstallLocation", &dir_str);
                set_sz("DisplayIcon", &exe_str);
                set_sz("URLInfoAbout", "https://github.com/triadwoozie/telekinesis");
                let _ = RegCloseKey(hkey);
            }
        }
    }

    #[cfg(unix)]
    {
        let _ = target_dir;
        if let Ok(home) = std::env::var("HOME") {
            let home_path = PathBuf::from(home);
            let bin_dir = home_path.join(".local/bin");
            let _ = std::fs::create_dir_all(&bin_dir);
            let symlink_path = bin_dir.join("telekinesis");
            let _ = std::fs::remove_file(&symlink_path);
            let _ = std::os::unix::fs::symlink(installed_exe, &symlink_path);

            let apps_dir = home_path.join(".local/share/applications");
            let _ = std::fs::create_dir_all(&apps_dir);
            let desktop_path = apps_dir.join("io.github.triadwoozie.telekinesis.desktop");
            let desktop_content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Telekinesis\n\
                 Comment=Game Launcher and Repack Installer\n\
                 Exec={} %F\n\
                 Icon=io.github.triadwoozie.telekinesis\n\
                 StartupWMClass=io.github.triadwoozie.telekinesis\n\
                 Terminal=false\n\
                 Categories=Game;\n",
                installed_exe.display()
            );
            let _ = std::fs::write(&desktop_path, desktop_content);

            if let Some(png_bytes) = load_app_icon_png_256() {
                let icon_dir = home_path.join(".local/share/icons/hicolor/256x256/apps");
                let _ = std::fs::create_dir_all(&icon_dir);
                let _ = std::fs::write(
                    icon_dir.join("io.github.triadwoozie.telekinesis.png"),
                    &png_bytes,
                );
                let pixmaps = home_path.join(".local/share/pixmaps");
                let _ = std::fs::create_dir_all(&pixmaps);
                let _ = std::fs::write(
                    pixmaps.join("io.github.triadwoozie.telekinesis.png"),
                    &png_bytes,
                );
            }

            let _ = std::process::Command::new("update-desktop-database")
                .arg(&apps_dir)
                .output();
            let _ = std::process::Command::new("gtk-update-icon-cache")
                .args(["-f", "-t"])
                .arg(home_path.join(".local/share/icons/hicolor"))
                .output();
        }
    }

    Ok(())
}

fn rasterize_svg_rgba(svg_bytes: &[u8], target_h: u32) -> Option<(usize, usize, Vec<u8>)> {
    let tree = resvg::usvg::Tree::from_data(svg_bytes, &resvg::usvg::Options::default()).ok()?;
    let sz = tree.size();
    let iw = sz.width().max(1.0);
    let ih = sz.height().max(1.0);
    let px_h = target_h.max(2);
    let px_w = ((px_h as f32 * (iw / ih)).round() as u32).max(2);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(px_w, px_h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(px_w as f32 / iw, px_h as f32 / ih),
        &mut pixmap.as_mut(),
    );
    Some((px_w as usize, px_h as usize, pixmap.data().to_vec()))
}

fn install_phosphor_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "phosphor".to_owned(),
        egui::FontData::from_static(phosphor_egui::bytes::regular::FONT).into(),
    );
    if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        fam.push("phosphor".to_owned());
    }
    ctx.set_fonts(fonts);
}

#[cfg(not(target_os = "windows"))]
fn load_app_icon_png_256() -> Option<Vec<u8>> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
    let mut out = Vec::new();
    resized
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width: 128,
        height: 128,
    })
}

fn main() -> eframe::Result<()> {
    let screenshot_path = std::env::args()
        .position(|a| a == "--screenshot")
        .and_then(|idx| std::env::args().nth(idx + 1))
        .map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([500.0, 372.0])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_app_id("io.github.triadwoozie.telekinesis")
        .with_title("Telekinesis Setup");
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Telekinesis Setup",
        options,
        Box::new(move |cc| Ok(Box::new(InstallerApp::new(cc, screenshot_path)))),
    )
}
