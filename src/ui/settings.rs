//! Settings window — CPU, GPU, Audio, Input, Paths, Advanced

use egui::{Context, Window, Ui, ScrollArea};
use crate::ui::{icons, theme::{Palette, Radii, Spacing, FontSize}};

#[derive(PartialEq, Clone, Copy)]
enum SettingsTab { General, Cpu, Gpu, Audio, Input, Paths, Advanced }

impl SettingsTab {
    const ALL: [Self; 7] = [
        Self::General, Self::Cpu, Self::Gpu,
        Self::Audio, Self::Input, Self::Paths, Self::Advanced,
    ];
    fn label(&self) -> &'static str {
        match self {
            Self::General  => "General",
            Self::Cpu      => "CPU",
            Self::Gpu      => "GPU",
            Self::Audio    => "Audio",
            Self::Input    => "Input",
            Self::Paths    => "Paths",
            Self::Advanced => "Advanced",
        }
    }
    fn icon(&self) -> &'static str {
        use crate::ui::icons::*;
        match self {
            Self::General  => SETTINGS,
            Self::Cpu      => CPU,
            Self::Gpu      => GPU,
            Self::Audio    => AUDIO,
            Self::Input    => CONTROLLER,
            Self::Paths    => FOLDER,
            Self::Advanced => SETTINGS_ADV,
        }
    }
}

pub struct SettingsWindow {
    tab: SettingsTab,
}

impl Default for SettingsWindow {
    fn default() -> Self { Self { tab: SettingsTab::General } }
}

impl SettingsWindow {
    pub fn show(&mut self, ctx: &Context, open: &mut bool, settings: &mut super::app::EmulatorSettings) {
        let mut close_clicked = false;
        Window::new(format!("{}  Settings", icons::SETTINGS))
            .open(open)
            .resizable(true)
            .min_size([640.0, 460.0])
            .default_size([760.0, 520.0])
            .frame(egui::Frame::window(&ctx.style()).fill(Palette::BG_PANEL))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // ── Left tab strip ────────────────────────────────────
                    egui::Frame::none()
                        .fill(Palette::BG_DARK)
                        .inner_margin(egui::Margin::same(Spacing::SM))
                        .rounding(Radii::MD)
                        .show(ui, |ui| {
                            ui.set_min_width(130.0);
                            ui.set_max_width(130.0);
                            ui.vertical(|ui| {
                                for tab in SettingsTab::ALL {
                                    let selected = self.tab == tab;
                                    let fill = if selected { Palette::BG_SELECTED } else { egui::Color32::TRANSPARENT };
                                    let col  = if selected { Palette::TEXT_PRIMARY } else { Palette::TEXT_SECONDARY };
                                    if ui.add_sized(
                                        [120.0, 32.0],
                                        egui::Button::new(
                                            egui::RichText::new(format!("{}  {}", tab.icon(), tab.label())).color(col).size(FontSize::BODY)
                                        ).fill(fill).rounding(Radii::SM)
                                    ).clicked() {
                                        self.tab = tab;
                                    }
                                }
                            });
                        });

                    ui.separator();

                    // ── Right content ─────────────────────────────────────
                    ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                        ui.set_min_width(400.0);
                        match self.tab {
                            SettingsTab::General  => self.tab_general(ui, settings),
                            SettingsTab::Cpu      => self.tab_cpu(ui, settings),
                            SettingsTab::Gpu      => self.tab_gpu(ui, settings),
                            SettingsTab::Audio    => self.tab_audio(ui, settings),
                            SettingsTab::Input    => self.tab_input(ui, settings),
                            SettingsTab::Paths    => self.tab_paths(ui, settings),
                            SettingsTab::Advanced => self.tab_advanced(ui, settings),
                        }
                    });
                });

                ui.separator();

                // Bottom bar
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new("  Apply  ").fill(Palette::ACCENT).rounding(Radii::SM)).clicked() {
                            close_clicked = true;
                        }
                        if ui.button("Cancel").clicked() { close_clicked = true; }
                        if ui.button("Reset to Defaults").clicked() {
                            *settings = crate::ui::app::EmulatorSettings::default();
                        }
                    });
                });
            });

        if close_clicked {
            *open = false;
        }
    }

    // ── Tab: General ──────────────────────────────────────────────────────────

    fn tab_general(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Interface");
        setting_row(ui, "Language", |ui| {
            egui::ComboBox::from_id_salt("lang").selected_text("English").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "English");
            });
        });
        setting_row(ui, "Theme", |ui| {
            egui::ComboBox::from_id_salt("theme").selected_text("Dark (Pc4)").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "Dark (Pc4)");
            });
        });
        setting_toggle(ui, "Start in fullscreen", &mut settings.start_fullscreen);
        setting_toggle(ui, "Confirm before closing a running game", &mut settings.confirm_close);
        setting_toggle(ui, "Show game cover art", &mut settings.show_cover_art);

        Self::section(ui, "Library");
        setting_toggle(ui, "Scan subfolders for games", &mut settings.scan_subfolders);
        setting_toggle(ui, "Show game file size", &mut settings.show_file_size);
    }

    // ── Tab: CPU ──────────────────────────────────────────────────────────────

    fn tab_cpu(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Execution Mode");

        ui.horizontal(|ui| {
            ui.radio_value(&mut settings.cpu_mode, CpuMode::Interpreter, "Interpreter");
            ui.label(egui::RichText::new("Accurate but slow").color(Palette::TEXT_MUTED).size(FontSize::SMALL));
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut settings.cpu_mode, CpuMode::Jit, "JIT (LLVM)");
            ui.label(egui::RichText::new("Fast — requires LLVM").color(Palette::TEXT_MUTED).size(FontSize::SMALL));
        });

        Self::section(ui, "Threading");
        setting_row(ui, "CPU threads", |ui| {
            ui.add(egui::Slider::new(&mut settings.cpu_threads, 1..=8).suffix(" cores"));
        });
        setting_toggle(ui, "Enable SMT (Simultaneous Multi-Threading)", &mut settings.smt);

        Self::section(ui, "JIT Options");
        setting_toggle(ui, "Block linking optimisation", &mut settings.jit_block_link);
        setting_toggle(ui, "Recompile on context switch", &mut settings.jit_recompile_on_ctx);
    }

    // ── Tab: GPU ──────────────────────────────────────────────────────────────

    fn tab_gpu(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Renderer");

        ui.horizontal(|ui| {
            ui.radio_value(&mut settings.gpu_backend, GpuBackendSetting::Vulkan, "Vulkan");
            ui.label(egui::RichText::new("Recommended").color(Palette::SUCCESS).size(FontSize::SMALL));
        });
        ui.radio_value(&mut settings.gpu_backend, GpuBackendSetting::OpenGl, "OpenGL");

        Self::section(ui, "Resolution");
        setting_row(ui, "Internal resolution", |ui| {
            egui::ComboBox::from_id_salt("res")
                .selected_text(settings.resolution.label())
                .show_ui(ui, |ui| {
                    for r in ResolutionScale::ALL {
                        ui.selectable_value(&mut settings.resolution, r, r.label());
                    }
                });
        });

        Self::section(ui, "Rendering Options");
        setting_toggle(ui, "VSync", &mut settings.vsync);
        setting_toggle(ui, "FXAA anti-aliasing", &mut settings.fxaa);
        setting_toggle(ui, "Anisotropic filtering (16x)", &mut settings.aniso_filter);
        setting_toggle(ui, "Shader pre-compilation", &mut settings.shader_precompile);
        setting_toggle(ui, "Async shader compilation", &mut settings.async_shaders);

        Self::section(ui, "Shader Cache");
        setting_toggle(ui, "Use shader cache", &mut settings.use_shader_cache);
        setting_row(ui, "Cache location", |ui| {
            ui.label(egui::RichText::new(&settings.shader_cache_path).color(Palette::TEXT_MUTED).size(FontSize::SMALL));
            if ui.small_button(icons::FOLDER_OPEN).clicked() {}
        });
    }

    // ── Tab: Audio ────────────────────────────────────────────────────────────

    fn tab_audio(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Audio Output");
        setting_row(ui, "Output device", |ui| {
            egui::ComboBox::from_id_salt("audio_dev").selected_text("Default").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "Default");
            });
        });
        setting_row(ui, "Sample rate", |ui| {
            egui::ComboBox::from_id_salt("sample_rate").selected_text("48000 Hz").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "48000 Hz");
                let _ = ui.selectable_label(false, "44100 Hz");
            });
        });
        setting_row(ui, "Master volume", |ui| {
            ui.add(egui::Slider::new(&mut settings.master_volume, 0..=100).suffix("%"));
        });
        setting_toggle(ui, "Mute audio", &mut settings.mute);
        setting_toggle(ui, "Enable audio stretching", &mut settings.audio_stretch);
    }

    // ── Tab: Input ────────────────────────────────────────────────────────────

    fn tab_input(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Controller");
        setting_row(ui, "Handler", |ui| {
            egui::ComboBox::from_id_salt("input_handler").selected_text("SDL2 Gamepad").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "SDL2 Gamepad");
                let _ = ui.selectable_label(false, "Keyboard");
            });
        });
        setting_toggle(ui, "Enable rumble / haptics", &mut settings.rumble);
        setting_row(ui, "Deadzone", |ui| {
            ui.add(egui::Slider::new(&mut settings.deadzone, 0.0..=0.5f32).custom_formatter(|v, _| format!("{:.2}", v)));
        });

        Self::section(ui, "Keyboard Bindings");
        ui.label(egui::RichText::new("Full key remapping coming soon.").color(Palette::TEXT_MUTED));
    }

    // ── Tab: Paths ────────────────────────────────────────────────────────────

    fn tab_paths(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        Self::section(ui, "Directories");
        for (label, path) in [
            ("Game library",   &mut settings.game_dir),
            ("Save data",      &mut settings.save_dir),
            ("Screenshots",    &mut settings.screenshot_dir),
            ("Shader cache",   &mut settings.shader_cache_path),
        ] {
            setting_row(ui, label, |ui| {
                ui.add(egui::TextEdit::singleline(path).desired_width(240.0));
                if ui.small_button(icons::FOLDER_OPEN).clicked() {}
            });
        }

        ui.add_space(Spacing::MD);
        ui.colored_label(Palette::WARNING,
            format!("{} Note: Never point paths at Sony firmware or system files.", icons::WARNING));
    }

    // ── Tab: Advanced ─────────────────────────────────────────────────────────

    fn tab_advanced(&mut self, ui: &mut Ui, settings: &mut super::app::EmulatorSettings) {
        ui.colored_label(Palette::WARNING,
            format!("{} These settings can affect stability. Change with caution.", icons::WARNING));
        ui.add_space(Spacing::MD);

        Self::section(ui, "Debug");
        setting_toggle(ui, "Enable debug overlay", &mut settings.debug_overlay);
        setting_toggle(ui, "Log syscalls to file",  &mut settings.log_syscalls);
        setting_toggle(ui, "GDB server (port 1234)", &mut settings.gdb_server);
        setting_row(ui, "Log level", |ui| {
            egui::ComboBox::from_id_salt("log_level").selected_text("Info").show_ui(ui, |ui| {
                for l in ["Trace", "Debug", "Info", "Warn", "Error"] {
                    let _ = ui.selectable_label(l == "Info", l);
                }
            });
        });

        Self::section(ui, "Hacks");
        setting_toggle(ui, "Skip BIOS intro (always on — no BIOS needed)", &mut settings.skip_bios);
        ui.add_enabled_ui(false, |ui| {
            setting_toggle(ui, "Force 60 FPS", &mut false);
        });
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    fn section(ui: &mut Ui, title: &str) {
        ui.add_space(Spacing::MD);
        ui.label(egui::RichText::new(title).color(Palette::TEXT_ACCENT).size(FontSize::MEDIUM).strong());
        ui.add(egui::Separator::default().horizontal());
        ui.add_space(Spacing::XS);
    }
}

fn setting_row(ui: &mut Ui, label: &str, widget: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(egui::RichText::new(label).color(Palette::TEXT_SECONDARY).size(FontSize::BODY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), widget);
    });
    ui.add_space(2.0);
}

fn setting_toggle(ui: &mut Ui, label: &str, val: &mut bool) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(egui::RichText::new(label).color(Palette::TEXT_SECONDARY).size(FontSize::BODY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(val, "");
        });
    });
    ui.add_space(2.0);
}

// ── Settings data model ───────────────────────────────────────────────────────

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum CpuMode { Interpreter, Jit }

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum GpuBackendSetting { Vulkan, OpenGl }

#[derive(PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum ResolutionScale { Native, X2, X4, X8 }
impl ResolutionScale {
    const ALL: [Self; 4] = [Self::Native, Self::X2, Self::X4, Self::X8];
    pub fn label(&self) -> &'static str {
        match self {
            Self::Native => "Native (1920×1080)",
            Self::X2     => "2× (3840×2160)",
            Self::X4     => "4× Upscale",
            Self::X8     => "8× Upscale",
        }
    }
}
