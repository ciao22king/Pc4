//! Main application struct — ties all UI panels and emulator lifecycle together.

use eframe::{App, CreationContext, Frame};
use egui::Context;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use parking_lot::RwLock;

use crate::perf::{self, HardwareProfile, PerformanceSettings};
use crate::ui::{
    about::AboutWindow,
    icons::{self, Icon},
    game_card::FpsOverlay,
    game_library::{CompatStatus, GameEntry, GameLibrary, SidebarFilter, SortMode},
    log_panel::LogPanel,
    menu_bar::{MenuBar, ViewMode},
    properties::PropertiesWindow,
    settings::{CpuMode, GpuBackendSetting, SettingsWindow},
    status_bar::{EmuState, StatusBar},
    theme,
    theme::Spacing,
};
use crate::preload;
use crate::utils::log::{push_log, LogLevel};
use crate::{Emulator, EmulatorConfig, VideoBackend};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct EmulatorSettings {
    pub start_fullscreen:     bool,
    pub confirm_close:        bool,
    pub show_cover_art:       bool,
    pub scan_subfolders:      bool,
    pub show_file_size:       bool,
    pub cpu_mode:             CpuMode,
    pub cpu_threads:          u8,
    pub smt:                  bool,
    pub jit_block_link:       bool,
    pub jit_recompile_on_ctx: bool,
    pub gpu_backend:          GpuBackendSetting,
    pub render_scale:         f32,
    pub upscale_filter:       perf::Filter,
    pub sharpness:            f32,
    pub target_fps:           u32,
    pub dynamic_resolution:   bool,
    pub compatibility_mode:   bool,
    pub vsync:                bool,
    pub fxaa:                 bool,
    pub aniso_filter:         bool,
    pub shader_precompile:    bool,
    /// Read the game's assets into memory before the guest starts.
    pub preload_enabled:      bool,
    /// Megabyte cap for the preload cache. Zero derives it from installed RAM.
    pub preload_budget_mb:    u32,
    pub async_shaders:        bool,
    pub use_shader_cache:     bool,
    pub master_volume:        u8,
    pub mute:                 bool,
    pub audio_stretch:        bool,
    pub rumble:               bool,
    pub deadzone:             f32,
    pub game_dir:             String,
    pub save_dir:             String,
    pub screenshot_dir:       String,
    pub shader_cache_path:    String,
    pub debug_overlay:        bool,
    pub log_syscalls:         bool,
    pub gdb_server:           bool,
    pub skip_bios:            bool,
}

impl EmulatorSettings {
    /// Projection of the graphics settings onto the performance layer.
    pub fn performance(&self) -> PerformanceSettings {
        PerformanceSettings {
            render_scale: self.render_scale,
            filter: self.upscale_filter,
            sharpness: self.sharpness,
            target_fps: self.target_fps,
            dynamic_resolution: self.dynamic_resolution,
            compatibility_mode: self.compatibility_mode,
        }
    }

    /// Writes a plan back into the persisted settings.
    pub fn set_performance(&mut self, settings: &PerformanceSettings) {
        self.render_scale = settings.render_scale;
        self.upscale_filter = settings.filter;
        self.sharpness = settings.sharpness;
        self.target_fps = settings.target_fps;
        self.dynamic_resolution = settings.dynamic_resolution;
        self.compatibility_mode = settings.compatibility_mode;
    }
}

impl Default for EmulatorSettings {
    fn default() -> Self {
        Self {
            start_fullscreen:     false,
            confirm_close:        true,
            show_cover_art:       true,
            scan_subfolders:      true,
            show_file_size:       true,
            cpu_mode:             CpuMode::Jit,
            cpu_threads:          4,
            smt:                  false,
            jit_block_link:       true,
            jit_recompile_on_ctx: false,
            gpu_backend:          GpuBackendSetting::Vulkan,
            render_scale:         1.0,
            upscale_filter:       perf::Filter::CatmullRom,
            sharpness:            0.3,
            target_fps:           60,
            dynamic_resolution:   true,
            compatibility_mode:   false,
            vsync:                true,
            fxaa:                 true,
            aniso_filter:         true,
            shader_precompile:    true,
            preload_enabled:      true,
            preload_budget_mb:    0,
            async_shaders:        true,
            use_shader_cache:     true,
            master_volume:        80,
            mute:                 false,
            audio_stretch:        false,
            rumble:               true,
            deadzone:             0.1,
            game_dir:             String::new(),
            save_dir:             String::new(),
            screenshot_dir:       String::new(),
            shader_cache_path:    "cache/shaders".to_string(),
            debug_overlay:        false,
            log_syscalls:         false,
            gdb_server:           false,
            skip_bios:            true,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PersistedState {
    games: Vec<GameEntry>,
    view_mode: ViewMode,
    sort_mode: SortMode,
    card_size: f32,
    recent_games: Vec<String>,
    settings: EmulatorSettings,
}

pub struct Pc4App {
    pub games:              Vec<GameEntry>,
    pub selected_game:      Option<String>,
    pub properties_game_id: Option<String>,
    pub search_query:       String,
    pub view_mode:          ViewMode,
    pub sort_mode:          SortMode,
    pub sidebar_filter:     SidebarFilter,
    pub compat_filter:      Option<CompatStatus>,
    pub card_size:          f32,
    pub recent_games:       Vec<String>,

    pub show_settings:      bool,
    pub show_about:         bool,
    pub show_log_panel:     bool,
    pub show_fps_overlay:   bool,
    pub show_debug_info:    bool,
    pub show_shader_cache:  bool,
    pub show_patches:       bool,
    pub show_cheats:        bool,

    pub emu_state:          EmuState,
    pub running_game_title: Option<String>,
    pub status_banner:      Option<String>,
    pub fps:                f64,
    pub frame_time_ms:      f64,
    pub shaders_compiled:   u32,

    pub settings:           EmulatorSettings,
    /// Detected once at startup; the settings window reads it for its summary.
    pub profile:            HardwareProfile,
    pub central_rect:       egui::Rect,
    settings_win:           SettingsWindow,

    /// Control handle for the running emulator; see `Emulator::state_handle`.
    active_state:           Option<Arc<RwLock<crate::EmulatorState>>>,
    /// Live preload progress of the running title, for the loading screen.
    active_preload:         Option<Arc<preload::Progress>>,
    frame_counter:          u64,
    last_time:              std::time::Instant,
}

impl Default for Pc4App {
    fn default() -> Self {
        Self {
            games:              Vec::new(),
            selected_game:      None,
            properties_game_id: None,
            search_query:       String::new(),
            view_mode:          ViewMode::Grid,
            sort_mode:          SortMode::Title,
            sidebar_filter:     SidebarFilter::All,
            compat_filter:      None,
            card_size:          150.0,
            recent_games:       Vec::new(),
            show_settings:      false,
            show_about:         false,
            show_log_panel:     false,
            show_fps_overlay:   false,
            show_debug_info:    false,
            show_shader_cache:  false,
            show_patches:       false,
            show_cheats:        false,
            emu_state:          EmuState::Idle,
            running_game_title: None,
            status_banner:      None,
            fps:                0.0,
            frame_time_ms:      0.0,
            shaders_compiled:   0,
            settings:           EmulatorSettings::default(),
            profile:            HardwareProfile::detect(),
            central_rect:       egui::Rect::NOTHING,
            settings_win:       SettingsWindow::default(),
            active_state:       None,
            active_preload:     None,
            frame_counter:      0,
            last_time:          std::time::Instant::now(),
        }
    }
}

impl Pc4App {
    pub fn new(cc: &CreationContext<'_>, initial_game: Option<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);

        let mut app = Self::default();
        if let Some(storage) = cc.storage {
            if let Some(saved) = eframe::get_value::<PersistedState>(storage, "pc4_state") {
                app.games        = saved.games;
                app.view_mode    = saved.view_mode;
                app.sort_mode    = saved.sort_mode;
                app.card_size    = saved.card_size;
                app.recent_games = saved.recent_games;
                app.settings     = saved.settings;
            }
        }

        if let Some(path) = initial_game {
            app.load_game_path(path);
        }

        app
    }

    pub fn is_running(&self) -> bool {
        matches!(self.emu_state, EmuState::Running | EmuState::Paused)
    }

    pub fn action_start(&mut self) {
        if let Some(ref id) = self.selected_game.clone() {
            if let Some(g) = self.games.iter().find(|g| &g.title_id == id) {
                let path = g.path.clone();
                self.action_launch_game(&path);
            }
        }
    }

    pub fn action_pause_resume(&mut self) {
        match self.emu_state {
            EmuState::Running => {
                if let Some(state) = &self.active_state {
                    *state.write() = crate::EmulatorState::Paused;
                }
                self.emu_state = EmuState::Paused;
                push_log(LogLevel::Info, "emu", "Emulation paused");
            }
            EmuState::Paused => {
                if let Some(state) = &self.active_state {
                    *state.write() = crate::EmulatorState::Running;
                }
                self.emu_state = EmuState::Running;
                push_log(LogLevel::Info, "emu", "Emulation resumed");
            }
            _ => {}
        }
    }

    pub fn action_stop(&mut self) {
        if let Some(state) = &self.active_state {
            *state.write() = crate::EmulatorState::Stopped;
        }
        self.active_state = None;
        self.active_preload = None;
        self.emu_state = EmuState::Idle;
        self.running_game_title = None;
        push_log(LogLevel::Info, "emu", "Emulation stopped");
    }

    pub fn action_restart(&mut self) {
        if let Some(title) = self.running_game_title.clone() {
            self.action_stop();
            if let Some(g) = self.games.iter().find(|g| g.title == title).cloned() {
                self.action_launch_game(&g.path);
            }
        }
    }

    pub fn action_open_game(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open PS4 Executable / Package")
            .add_filter("PS4 Homebrew & Dumps", &["elf", "self", "bin", "pkg"])
            .pick_file()
        {
            self.register_game_file(&path);
            self.load_game_path(path);
        }
    }

    pub fn action_add_game_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Select PS4 Game Library Folder")
            .pick_folder()
        {
            self.settings.game_dir = folder.to_string_lossy().to_string();
            let added = self.scan_folder(&folder, self.settings.scan_subfolders);
            push_log(
                LogLevel::Info,
                "library",
                format!("Scanned {:?}: added {} title(s)", folder, added),
            );
        }
    }

    /// Progress of the running preload pass, for the loading screen.
    pub fn preload_progress(&self) -> Option<Arc<preload::Progress>> {
        self.active_preload.clone()
    }

    pub fn action_launch_game(&mut self, path_str: &str) {
        let path = PathBuf::from(path_str);
        let lower = path_str.to_lowercase();
        for forbidden in ["ps4update.pup", "bios.bin", "ps4_bios", "orbis_bios", "libsce", "sce_module"] {
            if lower.contains(forbidden) {
                let msg = format!("Rejected protected Sony file: {}", forbidden);
                push_log(LogLevel::Error, "legal", &msg);
                self.status_banner = Some(msg);
                self.show_log_panel = true;
                return;
            }
        }

        let title = self
            .games
            .iter()
            .find(|g| g.path == path_str)
            .map(|g| g.title.clone())
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "PS4 Title".to_string())
            });

        if !self.recent_games.contains(&path_str.to_string()) {
            self.recent_games.insert(0, path_str.to_string());
        }

        let cfg = EmulatorConfig {
            game_path: Some(path.clone()),
            video_backend: match self.settings.gpu_backend {
                GpuBackendSetting::Vulkan => VideoBackend::Vulkan,
                GpuBackendSetting::OpenGl => VideoBackend::OpenGL,
            },
            fullscreen: self.settings.start_fullscreen,
            enable_jit: self.settings.cpu_mode == CpuMode::Jit,
            cpu_threads: self.settings.cpu_threads as usize,
            shader_cache_path: PathBuf::from(&self.settings.shader_cache_path),
            performance: self.settings.performance(),
            output_size: perf::DEFAULT_OUTPUT,
            preload: preload::Settings {
                enabled: self.settings.preload_enabled,
                budget_mb: self.settings.preload_budget_mb,
            },
        };

        match Emulator::new(cfg) {
            Ok(mut emu) => {
                let state = emu.state_handle();
                self.active_state = Some(Arc::clone(&state));
                self.active_preload = Some(emu.preload_progress());
                self.emu_state = EmuState::Running;
                self.running_game_title = Some(title.clone());
                self.status_banner = None;
                push_log(LogLevel::Info, "emu", format!("Launching {} ({})", title, path_str));

                // The emulator moves into its thread: nothing else may hold its
                // lock, or the UI would freeze until the session ends.
                std::thread::spawn(move || {
                    if let Err(e) = emu.run() {
                        push_log(LogLevel::Error, "emu", format!("Execution stopped: {}", e));
                    }
                    *state.write() = crate::EmulatorState::Stopped;
                });
            }
            Err(e) => {
                push_log(LogLevel::Error, "emu", format!("Failed to initialize emulator: {}", e));
                self.show_log_panel = true;
            }
        }
    }

    pub fn action_open_file_location(&self, path_str: &str) {
        if let Some(parent) = Path::new(path_str).parent() {
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(parent).spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("explorer").arg(parent).spawn();
        }
    }

    pub fn action_screenshot(&mut self) {
        push_log(LogLevel::Info, "gpu", "Screenshot requested");
    }

    pub fn action_clear_shader_cache(&mut self) {
        self.shaders_compiled = 0;
        push_log(LogLevel::Info, "gpu", "Shader cache cleared");
    }

    pub fn load_game_path(&mut self, path: PathBuf) {
        self.action_launch_game(&path.to_string_lossy());
    }

    pub fn toggle_fullscreen(&mut self, ctx: &Context) {
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
    }

    fn scan_folder(&mut self, dir: &Path, recursive: bool) -> usize {
        let mut added = 0;
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && recursive {
                added += self.scan_folder(&p, true);
            } else if p.is_file() {
                let extension = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                let is_game = matches!(
                    extension.to_lowercase().as_str(),
                    "elf" | "self" | "bin" | "pkg"
                );
                if is_game && self.register_game_file(&p) {
                    added += 1;
                }
            }
        }
        added
    }

    fn register_game_file(&mut self, path: &Path) -> bool {
        let path_str = path.to_string_lossy().to_string();
        let lower = path_str.to_lowercase();
        if ["ps4update.pup", "bios.bin", "libsce", "sce_module"]
            .iter()
            .any(|p| lower.contains(p))
        {
            return false;
        }
        if self.games.iter().any(|g| g.path == path_str) {
            return false;
        }

        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        let format = path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| "BIN".to_string());
        let size_mb = std::fs::metadata(path).map(|m| m.len() / (1024 * 1024)).unwrap_or(0);
        let title_id = format!("PC4{:06}", (self.games.len() + 1) % 999_999);

        self.games.push(GameEntry {
            title,
            title_id,
            path: path_str,
            version: "1.00".to_string(),
            format,
            size_mb,
            compat: CompatStatus::Unknown,
            favorite: false,
            play_time_secs: 0,
            last_played: None,
        });
        true
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }

        use egui::Key;
        let (open, start, pause, stop, restart, fullscreen, screenshot) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(Key::O),
                i.key_pressed(Key::F5),
                i.key_pressed(Key::F6),
                i.key_pressed(Key::F7),
                i.key_pressed(Key::F8),
                i.key_pressed(Key::F11),
                i.key_pressed(Key::F12),
            )
        });

        if open {
            self.action_open_game();
        }
        if start {
            self.action_start();
        }
        if pause {
            self.action_pause_resume();
        }
        if stop {
            self.action_stop();
        }
        if restart {
            self.action_restart();
        }
        if fullscreen {
            self.toggle_fullscreen(ctx);
        }
        if screenshot {
            self.action_screenshot();
        }
    }

    fn tick(&mut self) {
        self.frame_counter += 1;
        let elapsed = self.last_time.elapsed().as_secs_f64();
        if elapsed >= 0.5 {
            let measured = self.frame_counter as f64 / elapsed;
            self.fps = if self.fps == 0.0 {
                measured
            } else {
                self.fps * 0.6 + measured * 0.4
            };
            self.frame_time_ms = if self.fps > 0.0 { 1000.0 / self.fps } else { 0.0 };
            self.frame_counter = 0;
            self.last_time = std::time::Instant::now();
        }
    }
}

impl App for Pc4App {
    fn update(&mut self, ctx: &Context, _frame: &mut Frame) {
        self.tick();
        self.handle_shortcuts(ctx);

        MenuBar::show(ctx, self);

        if let Some(message) = self.status_banner.clone() {
            show_banner(ctx, self, &message);
        }

        StatusBar::show(ctx, self);
        LogPanel::show(ctx, self);
        GameLibrary::show(ctx, self);
        FpsOverlay::show(ctx, self);
        PropertiesWindow::show(ctx, self);

        if super::loading::LoadingOverlay::show(ctx, self) {
            ctx.request_repaint();
        }

        if self.show_settings {
            let mut open = self.show_settings;
            self.settings_win
                .show(ctx, &mut open, &mut self.settings, &self.profile);
            self.show_settings = open;
        }

        if self.show_about {
            AboutWindow::show(ctx, &mut self.show_about);
        }

        if self.show_shader_cache {
            let mut open = self.show_shader_cache;
            let path = self.settings.shader_cache_path.clone();
            let compiled = self.shaders_compiled;
            let mut clear = false;
            info_window(ctx, &mut open, "Shader cache", |ui| {
                kv(ui, "Folder", &path);
                kv(ui, "Compiled shaders", &compiled.to_string());
                ui.add_space(Spacing::MD);
                if icons::button(ui, Some(Icon::Trash), "Clear cache", icons::BtnKind::Danger, true)
                    .clicked()
                {
                    clear = true;
                }
            });
            self.show_shader_cache = open;
            if clear {
                self.action_clear_shader_cache();
            }
        }

        if self.show_patches {
            let mut open = self.show_patches;
            info_window(ctx, &mut open, "Patches", |ui| {
                ui.label(
                    egui::RichText::new(
                        "Select a title in the library to manage community patches.",
                    )
                    .size(theme::FontSize::SMALL)
                    .color(theme::Palette::TEXT_SECONDARY),
                );
            });
            self.show_patches = open;
        }

        if self.show_cheats {
            let mut open = self.show_cheats;
            info_window(ctx, &mut open, "Cheat codes", |ui| {
                ui.label(
                    egui::RichText::new("No cheats loaded for the selected title.")
                        .size(theme::FontSize::SMALL)
                        .color(theme::Palette::TEXT_SECONDARY),
                );
            });
            self.show_cheats = open;
        }

        if self.emu_state == EmuState::Running {
            ctx.request_repaint();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let state = PersistedState {
            games: self.games.clone(),
            view_mode: self.view_mode,
            sort_mode: self.sort_mode,
            card_size: self.card_size,
            recent_games: self.recent_games.clone(),
            settings: self.settings.clone(),
        };
        eframe::set_value(storage, "pc4_state", &state);
    }
}

fn show_banner(ctx: &Context, app: &mut Pc4App, message: &str) {
    egui::TopBottomPanel::top("status_banner")
        .frame(
            egui::Frame::none()
                .fill(theme::Palette::ERROR.gamma_multiply(0.12))
                .stroke(egui::Stroke::new(1.0_f32, theme::Palette::ERROR.gamma_multiply(0.35)))
                .inner_margin(egui::Margin {
                    left: 12.0,
                    right: 12.0,
                    top: 6.0,
                    bottom: 6.0,
                }),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(message)
                        .size(theme::FontSize::SMALL)
                        .color(theme::Palette::ERROR),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_button(ui, Icon::Close, false, "Dismiss").clicked() {
                        app.status_banner = None;
                    }
                });
            });
        });
}

fn info_window(ctx: &Context, open: &mut bool, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Window::new(title)
        .open(open)
        .resizable(false)
        .collapsible(false)
        .fixed_size([380.0, 170.0])
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(theme::Palette::BG_PANEL)
                .rounding(theme::Radii::LG),
        )
        .show(ctx, body);
}

fn kv(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(theme::FontSize::SMALL)
                .color(theme::Palette::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .size(theme::FontSize::SMALL)
                    .monospace()
                    .color(theme::Palette::TEXT_PRIMARY),
            );
        });
    });
}

