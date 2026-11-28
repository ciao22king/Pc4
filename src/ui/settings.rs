//! Settings window: general, CPU, GPU, audio, input, paths and advanced options.

use egui::{Align2, Color32, Context, FontId, Rect, Response, ScrollArea, Sense, Ui, Vec2, Window};

use super::app::EmulatorSettings;
use super::icons::{self, Icon, BtnKind};
use super::theme::{mix, FontSize, Palette, Radii, Spacing};
use crate::crypto;
use crate::perf::{self, Filter, HardwareProfile, PerformancePlan};

#[derive(PartialEq, Clone, Copy)]
enum SettingsTab {
    General,
    Cpu,
    Gpu,
    Audio,
    Input,
    Paths,
    Advanced,
}

impl SettingsTab {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Cpu,
        Self::Gpu,
        Self::Audio,
        Self::Input,
        Self::Paths,
        Self::Advanced,
    ];

    fn label(&self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Cpu => "CPU",
            Self::Gpu => "Graphics",
            Self::Audio => "Audio",
            Self::Input => "Input",
            Self::Paths => "Folders",
            Self::Advanced => "Advanced",
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Self::General => Icon::Sliders,
            Self::Cpu => Icon::Cpu,
            Self::Gpu => Icon::Gpu,
            Self::Audio => Icon::Volume,
            Self::Input => Icon::Gamepad,
            Self::Paths => Icon::Folder,
            Self::Advanced => Icon::Info,
        }
    }
}

/// Cache sizes offered for the preload, in megabytes. Zero defers to the RAM.
pub const BUDGET_CHOICES: [(u32, &str); 6] = [
    (0, "Automatic"),
    (512, "512 MB"),
    (1024, "1 GB"),
    (2048, "2 GB"),
    (4096, "4 GB"),
    (8192, "8 GB"),
];

/// Name shown for a cache size, "Custom" when it is not one of the presets.
pub fn budget_label(megabytes: u32) -> &'static str {
    BUDGET_CHOICES
        .iter()
        .find(|(value, _)| *value == megabytes)
        .map(|(_, name)| *name)
        .unwrap_or("Custom")
}

pub struct SettingsWindow {
    tab: SettingsTab,
}

impl Default for SettingsWindow {
    fn default() -> Self {
        Self {
            tab: SettingsTab::General,
        }
    }
}

impl SettingsWindow {
    pub fn show(
        &mut self,
        ctx: &Context,
        open: &mut bool,
        settings: &mut EmulatorSettings,
        profile: &HardwareProfile,
    ) {
        let mut close_clicked = false;

        Window::new("Settings")
            .open(open)
            .collapsible(false)
            .resizable(true)
            .min_size([732.0, 520.0])
            .fixed_size([732.0, 520.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(Palette::BG_PANEL)
                    .rounding(Radii::LG),
            )
            .show(ctx, |ui| {
                const BODY_H: f32 = 400.0;
                ui.set_width(700.0);

                ui.horizontal_top(|ui| {
                    egui::Frame::none()
                        .fill(Palette::BG_DARK)
                        .rounding(Radii::MD)
                        .inner_margin(egui::Margin::same(Spacing::XS))
                        .show(ui, |ui| {
                            ui.set_width(148.0);
                            ui.set_height(BODY_H);
                            ui.vertical(|ui| {
                                for tab in SettingsTab::ALL {
                                    if tab_row(ui, tab, self.tab == tab).clicked() {
                                        self.tab = tab;
                                    }
                                }
                            });
                        });

                    ui.add_space(Spacing::MD);

                    let content_width = (ui.available_width() - Spacing::MD).max(320.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_width, BODY_H),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("settings_body")
                                .max_height(BODY_H)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    match self.tab {
                                        SettingsTab::General => tab_general(ui, settings),
                                        SettingsTab::Cpu => tab_cpu(ui, settings),
                                        SettingsTab::Gpu => tab_gpu(ui, settings, profile),
                                        SettingsTab::Audio => tab_audio(ui, settings),
                                        SettingsTab::Input => tab_input(ui, settings),
                                        SettingsTab::Paths => tab_paths(ui, settings),
                                        SettingsTab::Advanced => tab_advanced(ui, settings),
                                    }
                                });
                        },
                    );
                });

                ui.add_space(Spacing::MD);
                super::theme::hairline(ui);
                ui.add_space(Spacing::SM);

                ui.horizontal(|ui| {
                    if icons::button(ui, None, "Reset to defaults", BtnKind::Ghost, true).clicked() {
                        *settings = EmulatorSettings::default();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::button(ui, None, "Apply", BtnKind::Accent, true).clicked() {
                            close_clicked = true;
                        }
                        if icons::button(ui, None, "Cancel", BtnKind::Normal, true).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if close_clicked {
            *open = false;
        }
    }
}

fn tab_general(ui: &mut Ui, settings: &mut EmulatorSettings) {
    section(ui, "Interface");

    row(ui, "Language", Some("Restart to apply"), |ui| {
        egui::ComboBox::from_id_salt("language")
            .selected_text("English")
            .width(150.0)
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "English");
            });
    });

    row(ui, "Theme", Some("Pc4 dark is the only theme"), |ui| {
        egui::ComboBox::from_id_salt("theme")
            .selected_text("Pc4 dark")
            .width(150.0)
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "Pc4 dark");
            });
    });

    toggle_row(ui, "Start in fullscreen", None, &mut settings.start_fullscreen);
    toggle_row(
        ui,
        "Confirm before closing a running title",
        None,
        &mut settings.confirm_close,
    );

    section(ui, "Library");

    toggle_row(ui, "Show cover art", None, &mut settings.show_cover_art);
    toggle_row(
        ui,
        "Scan subfolders",
        Some("Include nested directories when adding a folder"),
        &mut settings.scan_subfolders,
    );
    toggle_row(ui, "Show file size", None, &mut settings.show_file_size);
}

fn tab_cpu(ui: &mut Ui, settings: &mut EmulatorSettings) {
    section(ui, "Execution");

    radio_row(
        ui,
        &mut settings.cpu_mode,
        CpuMode::Jit,
        "JIT compiler",
        "Translate blocks with LLVM. Fastest option.",
    );
    radio_row(
        ui,
        &mut settings.cpu_mode,
        CpuMode::Interpreter,
        "Interpreter",
        "Accurate fallback. Noticeably slower.",
    );

    section(ui, "Threading");

    row(ui, "CPU threads", None, |ui| {
        ui.add(egui::Slider::new(&mut settings.cpu_threads, 1..=8).suffix(" cores"));
    });
    toggle_row(
        ui,
        "Simultaneous multithreading",
        Some("Treat each Jaguar core as two hardware threads"),
        &mut settings.smt,
    );

    section(ui, "Compiler");

    toggle_row(
        ui,
        "Block linking",
        Some("Link translated blocks to skip dispatcher overhead"),
        &mut settings.jit_block_link,
    );
    toggle_row(
        ui,
        "Recompile on context switch",
        Some("Higher accuracy, lower performance"),
        &mut settings.jit_recompile_on_ctx,
    );
}

fn tab_gpu(ui: &mut Ui, settings: &mut EmulatorSettings, profile: &HardwareProfile) {
    section(ui, "Renderer");

    radio_row(
        ui,
        &mut settings.gpu_backend,
        GpuBackendSetting::Vulkan,
        "Vulkan",
        "Recommended. Full GCN feature coverage.",
    );
    radio_row(
        ui,
        &mut settings.gpu_backend,
        GpuBackendSetting::OpenGl,
        "OpenGL",
        "Fallback for drivers without Vulkan support.",
    );

    section(ui, "Performance");

    let plan = PerformancePlan::resolve(profile, perf::DEFAULT_OUTPUT, &settings.performance());
    plan_summary(ui, profile, &plan);

    ui.add_space(Spacing::SM);
    if icons::button(ui, Some(Icon::Activity), "Recommend for this PC", BtnKind::Ghost, true)
        .on_hover_text("Fills the settings below from the detected hardware")
        .clicked()
    {
        let recommended = PerformancePlan::recommend(profile, settings.target_fps);
        settings.set_performance(&recommended);
    }

    ui.add_space(Spacing::XS);

    row(ui, "Upscaler", None, |ui| {
        egui::ComboBox::from_id_salt("upscale_filter")
            .selected_text(settings.upscale_filter.label())
            .width(190.0)
            .show_ui(ui, |ui| {
                for filter in Filter::ALL {
                    ui.selectable_value(&mut settings.upscale_filter, filter, filter.label());
                }
            });
    });

    row(ui, "DLSS", Some(plan.dlss.short()), |ui| {
        let (text, color) = if plan.dlss.usable {
            ("Ready", Palette::TEXT_ACCENT)
        } else {
            ("Unavailable", Palette::TEXT_DISABLED)
        };
        ui.label(
            egui::RichText::new(text)
                .size(FontSize::TINY)
                .strong()
                .color(color),
        )
        .on_hover_text(&plan.dlss.note);
    });

    row(ui, "Scaling kernels", None, |ui| {
        let backend = perf::Backend::current();
        let color = match backend {
            perf::Backend::Native => Palette::TEXT_ACCENT,
            perf::Backend::Rust => Palette::TEXT_SECONDARY,
        };
        ui.label(
            egui::RichText::new(backend.label())
                .size(FontSize::TINY)
                .strong()
                .color(color),
        )
        .on_hover_text(
            "Both resampling passes and the sharpen run in C++ with AVX2 \
             intrinsics; Rust builds the tap tables and splits the frame across \
             threads. Without AVX2 the Rust kernels take over. Set \
             PC4_UPSCALE=rust to force the reference path.",
        );
    });

    row(ui, "Package AES", None, |ui| {
        let backend = crypto::Backend::detect();
        let color = match backend {
            crypto::Backend::Rust => Palette::TEXT_SECONDARY,
            _ => Palette::TEXT_ACCENT,
        };
        ui.label(
            egui::RichText::new(backend.label())
                .size(FontSize::TINY)
                .strong()
                .color(color),
        )
        .on_hover_text(
            "Self and Pkg payloads are decrypted with AES-CBC. C++ uses the \
             AES-NI instructions when the CPU has them and portable tables \
             otherwise; Rust keeps a reference implementation for the fallback \
             and for the tests. Set PC4_AES=rust to force it.",
        );
    });

    toggle_row(
        ui,
        "Preload assets",
        Some("Read maps, textures, shaders and audio before the game starts"),
        &mut settings.preload_enabled,
    );

    row(ui, "Preload budget", Some("Automatic uses an eighth of installed RAM"), |ui| {
        ui.add_enabled_ui(settings.preload_enabled, |ui| {
            egui::ComboBox::from_id_salt("preload_budget")
                .selected_text(budget_label(settings.preload_budget_mb))
                .width(132.0)
                .show_ui(ui, |ui| {
                    for (megabytes, name) in BUDGET_CHOICES {
                        ui.selectable_value(&mut settings.preload_budget_mb, megabytes, name);
                    }
                });
        });
    });

    row(ui, "Render scale", None, |ui| {
        let (width, height) = perf::scaled_size(perf::DEFAULT_OUTPUT, settings.render_scale);
        ui.label(
            egui::RichText::new(format!("{width}x{height}"))
                .monospace()
                .size(FontSize::TINY)
                .color(Palette::TEXT_MUTED),
        );
        ui.add_space(Spacing::SM);
        ui.label(
            egui::RichText::new(format!("{:.0}%", settings.render_scale * 100.0))
                .size(FontSize::SMALL)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        );
        ui.add_space(Spacing::SM);
        ui.spacing_mut().slider_width = 118.0;
        ui.add(
            egui::Slider::new(&mut settings.render_scale, 0.5..=1.0)
                .show_value(false)
                .step_by(0.01),
        );
    });

    row(ui, "Sharpness", None, |ui| {
        ui.label(
            egui::RichText::new(format!("{:.0}%", settings.sharpness * 100.0))
                .size(FontSize::SMALL)
                .strong()
                .color(Palette::TEXT_PRIMARY),
        );
        ui.add_space(Spacing::SM);
        ui.spacing_mut().slider_width = 150.0;
        ui.add(
            egui::Slider::new(&mut settings.sharpness, 0.0..=1.0)
                .show_value(false)
                .step_by(0.01),
        );
    });

    row(ui, "Frame target", None, |ui| {
        egui::ComboBox::from_id_salt("target_fps")
            .selected_text(target_label(settings.target_fps))
            .width(190.0)
            .show_ui(ui, |ui| {
                for value in [30u32, 60, 120, 0] {
                    ui.selectable_value(&mut settings.target_fps, value, target_label(value));
                }
            });
    });

    toggle_row(
        ui,
        "Dynamic resolution",
        Some("Drops the render scale when frames run late"),
        &mut settings.dynamic_resolution,
    );
    toggle_row(
        ui,
        "Compatibility mode",
        Some("Caps the scale at 75% and uses the cheapest filter"),
        &mut settings.compatibility_mode,
    );

    section(ui, "Output");

    toggle_row(ui, "VSync", None, &mut settings.vsync);
    toggle_row(ui, "FXAA", Some("Post-process anti-aliasing"), &mut settings.fxaa);
    toggle_row(ui, "Anisotropic filtering", Some("16x on all textures"), &mut settings.aniso_filter);

    section(ui, "Shaders");

    toggle_row(
        ui,
        "Pre-compile shaders",
        Some("Trade loading time for steadier frame pacing"),
        &mut settings.shader_precompile,
    );
    toggle_row(ui, "Asynchronous compilation", None, &mut settings.async_shaders);
    toggle_row(ui, "Persist shader cache", None, &mut settings.use_shader_cache);

    row(ui, "Cache folder", None, |ui| {
        let budget = (ui.available_width() / 7.0).floor() as usize;
        let shown = elide_path(&settings.shader_cache_path, budget);
        ui.label(
            egui::RichText::new(shown)
                .monospace()
                .size(FontSize::TINY + 0.5)
                .color(Palette::TEXT_MUTED),
        )
        .on_hover_text(&settings.shader_cache_path);
        icons::icon_button(ui, Icon::Folder, false, "Browse");
    });
}

/// Hardware summary and the plan that the settings above produce right now.
fn plan_summary(ui: &mut Ui, profile: &HardwareProfile, plan: &PerformancePlan) {
    egui::Frame::none()
        .fill(Palette::BG_DARK)
        .stroke(egui::Stroke::new(1.0_f32, Palette::BORDER_SUBTLE))
        .rounding(Radii::MD)
        .inner_margin(egui::Margin::same(Spacing::SM))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(profile.tier().label().to_uppercase())
                        .size(FontSize::TINY)
                        .strong()
                        .color(Palette::ACCENT),
                );
                ui.label(
                    egui::RichText::new(profile.summary())
                        .size(FontSize::TINY)
                        .color(Palette::TEXT_MUTED),
                );
            });

            ui.add_space(3.0);
            ui.label(
                egui::RichText::new(plan.describe())
                    .size(FontSize::SMALL)
                    .color(Palette::TEXT_PRIMARY),
            );

            ui.add_space(3.0);
            let dlss_color = if plan.dlss.usable {
                Palette::TEXT_ACCENT
            } else {
                Palette::TEXT_SECONDARY
            };
            ui.label(
                egui::RichText::new(format!("DLSS: {}", plan.dlss.short()))
                    .size(FontSize::TINY)
                    .color(dlss_color),
            )
            .on_hover_text(&plan.dlss.note);
        });
}

/// Shortens a path from the front, so the last components stay readable.
///
/// The cache path is long and the row has a fixed width; showing the tail with
/// a leading ellipsis keeps the interesting part visible and the row tidy.
fn elide_path(path: &str, max_chars: usize) -> String {
    let len = path.chars().count();
    if len <= max_chars.max(4) {
        return path.to_string();
    }

    let keep = max_chars.max(4) - 1;
    let tail: String = path.chars().skip(len - keep).collect();
    format!("…{tail}")
}

fn target_label(value: u32) -> &'static str {
    match value {
        30 => "30 fps",
        60 => "60 fps",
        120 => "120 fps",
        0 => "Unlimited",
        _ => "Custom",
    }
}

fn tab_audio(ui: &mut Ui, settings: &mut EmulatorSettings) {
    section(ui, "Output device");

    row(ui, "Device", None, |ui| {
        egui::ComboBox::from_id_salt("audio_device")
            .selected_text("System default")
            .width(190.0)
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "System default");
            });
    });

    row(ui, "Sample rate", None, |ui| {
        egui::ComboBox::from_id_salt("sample_rate")
            .selected_text("48 000 Hz")
            .width(150.0)
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "48 000 Hz");
                let _ = ui.selectable_label(false, "44 100 Hz");
            });
    });

    row(ui, "Master volume", None, |ui| {
        ui.add(
            egui::Slider::new(&mut settings.master_volume, 0..=100)
                .suffix(" %")
                .clamping(egui::SliderClamping::Always),
        );
    });

    toggle_row(ui, "Mute", None, &mut settings.mute);
    toggle_row(
        ui,
        "Time stretching",
        Some("Keep pitch when the game changes speed"),
        &mut settings.audio_stretch,
    );
}

fn tab_input(ui: &mut Ui, settings: &mut EmulatorSettings) {
    section(ui, "Controller");

    row(ui, "Handler", None, |ui| {
        egui::ComboBox::from_id_salt("input_handler")
            .selected_text("SDL2 gamepad")
            .width(170.0)
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "SDL2 gamepad");
                let _ = ui.selectable_label(false, "Keyboard");
            });
    });

    toggle_row(ui, "Rumble and haptics", None, &mut settings.rumble);

    row(ui, "Stick deadzone", Some("Ignored input below this radius"), |ui| {
        ui.add(
            egui::Slider::new(&mut settings.deadzone, 0.0..=0.5)
                .custom_formatter(|v, _| format!("{:.2}", v)),
        );
    });

    section(ui, "Bindings");

    ui.label(
        egui::RichText::new("Key and button remapping is not implemented yet.")
            .size(FontSize::SMALL)
            .color(Palette::TEXT_MUTED),
    );
}

fn tab_paths(ui: &mut Ui, settings: &mut EmulatorSettings) {
    section(ui, "Folders");

    folder_row(ui, "Game library", &mut settings.game_dir);
    folder_row(ui, "Save data", &mut settings.save_dir);
    folder_row(ui, "Screenshots", &mut settings.screenshot_dir);
    folder_row(ui, "Shader cache", &mut settings.shader_cache_path);

    ui.add_space(Spacing::MD);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
        icons::paint(ui.painter(), rect, Icon::Info, Palette::WARNING, 1.3);
        ui.add_space(Spacing::SM);
        ui.label(
            egui::RichText::new(
                "Never point these folders at Sony firmware or system files. \
                 Pc4 refuses to load them.",
            )
            .size(FontSize::TINY + 0.5)
            .color(Palette::TEXT_MUTED),
        );
    });
}

fn tab_advanced(ui: &mut Ui, settings: &mut EmulatorSettings) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
        icons::paint(ui.painter(), rect, Icon::Info, Palette::WARNING, 1.3);
        ui.add_space(Spacing::SM);
        ui.label(
            egui::RichText::new("These options can affect stability. Change them with care.")
                .size(FontSize::SMALL)
                .color(Palette::TEXT_MUTED),
        );
    });

    section(ui, "Diagnostics");

    toggle_row(ui, "Performance overlay", None, &mut settings.debug_overlay);
    toggle_row(ui, "Log syscalls", Some("Writes a trace file next to the title"), &mut settings.log_syscalls);
    toggle_row(ui, "GDB stub", Some("Listens on port 1234"), &mut settings.gdb_server);

    row(ui, "Log level", None, |ui| {
        egui::ComboBox::from_id_salt("log_level")
            .selected_text("Info")
            .width(130.0)
            .show_ui(ui, |ui| {
                for level in ["Trace", "Debug", "Info", "Warn", "Error"] {
                    let _ = ui.selectable_label(level == "Info", level);
                }
            });
    });

    section(ui, "Compatibility");

    toggle_row(
        ui,
        "Skip startup animation",
        Some("Always on: Pc4 has no BIOS to boot"),
        &mut settings.skip_bios,
    );
    ui.add_enabled_ui(false, |ui| {
        let mut forced = false;
        toggle_row(ui, "Force 60 fps", Some("Not available"), &mut forced);
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(Spacing::MD);
    ui.label(
        egui::RichText::new(title)
            .size(FontSize::BODY)
            .strong()
            .color(Palette::TEXT_PRIMARY),
    );
    ui.add_space(Spacing::XS);
    super::theme::hairline(ui);
    ui.add_space(2.0);
}

fn row(ui: &mut Ui, label: &str, hint: Option<&str>, widget: impl FnOnce(&mut Ui)) {
    let available = ui.available_width();
    let width = if available.is_finite() && available > 200.0 {
        available
    } else {
        480.0
    };
    let height = if hint.is_some() { 42.0 } else { 30.0 };

    let label_w = width * 0.56;
    let control_w = width - label_w;

    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(label_w);
                    ui.add_space(if hint.is_some() { 3.0 } else { 8.0 });
                    ui.label(
                        egui::RichText::new(label)
                            .size(FontSize::SMALL + 0.5)
                            .color(Palette::TEXT_PRIMARY),
                    );
                    if let Some(hint) = hint {
                        ui.label(
                            egui::RichText::new(hint)
                                .size(FontSize::TINY)
                                .color(Palette::TEXT_MUTED),
                        );
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(control_w, height),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.set_width(control_w);
                    widget(ui);
                },
            );
        },
    );
}

fn folder_row(ui: &mut Ui, label: &str, value: &mut String) {
    row(ui, label, None, |ui| {
        if icons::icon_button(ui, Icon::Folder, false, "Browse").clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                *value = dir.to_string_lossy().to_string();
            }
        }
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(300.0)
                .font(FontId::monospace(FontSize::TINY + 0.5)),
        );
    });
}

fn toggle_row(ui: &mut Ui, label: &str, hint: Option<&str>, value: &mut bool) {
    row(ui, label, hint, |ui| {
        switch(ui, value);
    });
}

fn radio_row<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: &mut T,
    value: T,
    label: &str,
    hint: &str,
) {
    let available = ui.available_width();
    let width = if available.is_finite() && available > 200.0 {
        available
    } else {
        480.0
    };
    let height = 42.0;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if resp.clicked() {
        *current = value;
    }
    let selected = *current == value;
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.left(), rect.top() + 3.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(FontSize::SMALL + 0.5),
        Palette::TEXT_PRIMARY,
    );
    painter.text(
        egui::pos2(rect.left(), rect.top() + 19.0),
        Align2::LEFT_TOP,
        hint,
        FontId::proportional(FontSize::TINY),
        Palette::TEXT_MUTED,
    );

    let center = egui::pos2(rect.right() - 9.0, rect.center().y);
    let ring = if selected {
        Palette::ACCENT
    } else {
        mix(Palette::BORDER_BRIGHT, Palette::TEXT_SECONDARY, hover)
    };
    painter.circle_stroke(center, 6.0, egui::Stroke::new(1.0_f32, ring));
    if selected {
        painter.circle_filled(center, 3.2, Palette::ACCENT);
    }
}

fn switch(ui: &mut Ui, value: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(34.0, 18.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let on = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("on"), *value, 0.12);

    let painter = ui.painter();
    painter.rect_filled(rect, Radii::PILL, mix(Palette::BG_ACTIVE, Palette::ACCENT, on));
    painter.rect_stroke(
        rect,
        Radii::PILL,
        egui::Stroke::new(1.0_f32, mix(Palette::BORDER_BRIGHT, Palette::ACCENT, on)),
    );
    let knob_x = rect.left() + 9.0 + on * (rect.width() - 18.0);
    painter.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        6.0,
        if *value {
            Color32::WHITE
        } else {
            Palette::TEXT_SECONDARY
        },
    );

    resp
}

fn tab_row(ui: &mut Ui, tab: SettingsTab, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 30.0),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);

    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, Radii::SM, Palette::BG_SELECTED);
    } else if hover > 0.0 {
        painter.rect_filled(rect, Radii::SM, mix(Color32::TRANSPARENT, Palette::BG_HOVER, hover));
    }

    let color = if selected {
        Palette::TEXT_PRIMARY
    } else {
        Palette::TEXT_SECONDARY
    };
    icons::paint(
        painter,
        Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            Vec2::splat(13.0),
        ),
        tab.icon(),
        if selected { Palette::ACCENT_BRIGHT } else { Palette::TEXT_MUTED },
        1.3,
    );
    painter.text(
        egui::pos2(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        tab.label(),
        FontId::proportional(FontSize::BODY - 0.5),
        color,
    );

    resp
}

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum CpuMode {
    Interpreter,
    Jit,
}

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum GpuBackendSetting {
    Vulkan,
    OpenGl,
}



#[cfg(test)]
mod tests {
    use super::elide_path;
    use super::{budget_label, BUDGET_CHOICES};

    #[test]
    fn every_offered_budget_round_trips_through_its_label() {
        for (megabytes, name) in BUDGET_CHOICES {
            assert_eq!(budget_label(megabytes), name);
        }
    }

    #[test]
    fn an_unlisted_budget_is_reported_as_custom() {
        assert_eq!(budget_label(0), "Automatic");
        assert_eq!(budget_label(768), "Custom");
        assert_eq!(budget_label(u32::MAX), "Custom");
    }

    #[test]
    fn a_path_that_fits_is_untouched() {
        assert_eq!(elide_path("cache/shaders", 40), "cache/shaders");
    }

    #[test]
    fn a_long_path_keeps_its_tail_and_an_ellipsis() {
        let long = "/home/someone/very/long/place/.config/pc4/cache/shader_cache";
        let shown = elide_path(long, 20);

        assert_eq!(shown.chars().count(), 20);
        assert!(shown.starts_with('…'));
        assert!(shown.ends_with("shader_cache"));
    }

    #[test]
    fn a_tiny_budget_still_produces_something_readable() {
        let shown = elide_path("/a/b/c", 4);
        assert_eq!(shown, "…b/c");
    }
}
