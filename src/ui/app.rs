//! Main application struct — ties all UI panels and emulator lifecycle together.

use eframe::{App, CreationContext, Frame};
use egui::Context;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use parking_lot::RwLock;

use crate::ui::{
    about::AboutWindow,
    game_card::FpsOverlay,
    game_library::{CompatStatus, GameEntry, GameLibrary, SidebarFilter, SortMode},
    log_panel::LogPanel,
    menu_bar::{MenuBar, ViewMode},
    properties::PropertiesWindow,
    settings::{CpuMode, GpuBackendSetting, ResolutionScale, SettingsWindow},
    status_bar::{EmuState, StatusBar},
    theme,
};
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
    pub resolution:           ResolutionScale,
    pub vsync:                bool,
    pub fxaa:                 bool,
    pub aniso_filter:         bool,
    pub shader_precompile:    bool,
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
            resolution:           ResolutionScale::Native,
            vsync:                true,
            fxaa:                 true,
            aniso_filter:         true,
            shader_precompile:    true,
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
    pub cpu_usage:          f64,
    pub gpu_usage:          f64,
    pub ram_usage_mb:       u64,
    pub shaders_compiled:   u32,

    pub settings:           EmulatorSettings,
    settings_win:           SettingsWindow,

    active_emulator:        Option<Arc<RwLock<Emulator>>>,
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
            show_fps_overlay:   true,
            show_debug_info:    false,
            show_shader_cache:  false,
            show_patches:       false,
            show_cheats:        false,
            emu_state:          EmuState::Idle,
            running_game_title: None,
            status_banner:      None,
            fps:                0.0,
            cpu_usage:          0.0,
            gpu_usage:          0.0,
            ram_usage_mb:       0,
            shaders_compiled:   0,
            settings:           EmulatorSettings::default(),
            settings_win:       SettingsWindow::default(),
            active_emulator:    None,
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
                if let Some(ref emu) = self.active_emulator {
                    emu.write().pause();
                }
                self.emu_state = EmuState::Paused;
                push_log(LogLevel::Info, "emu", "Emulation paused");
            }
            EmuState::Paused => {
                if let Some(ref emu) = self.active_emulator {
                    emu.write().resume();
                }
                self.emu_state = EmuState::Running;
                push_log(LogLevel::Info, "emu", "Emulation resumed");
            }
            _ => {}
        }
    }

    pub fn action_stop(&mut self) {
        if let Some(ref emu) = self.active_emulator {
            emu.write().stop();
        }
        self.active_emulator = None;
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
        };

        match Emulator::new(cfg) {
            Ok(emu) => {
                let emu_arc = Arc::new(RwLock::new(emu));
                self.active_emulator = Some(Arc::clone(&emu_arc));
                self.emu_state = EmuState::Running;
                self.running_game_title = Some(title.clone());
                self.status_banner = None;
                push_log(LogLevel::Info, "emu", format!("Launching {} ({})", title, path_str));

                std::thread::spawn(move || {
                    if let Err(e) = emu_arc.write().run() {
                        push_log(LogLevel::Error, "emu", format!("Execution stopped: {}", e));
                    }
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
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    let ext_lower = ext.to_lowercase();
                    if matches!(ext_lower.as_str(), "elf" | "self" | "bin" | "pkg") {
                        if self.register_game_file(&p) {
                            added += 1;
                        }
                    }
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

    fn tick(&mut self) {
        self.frame_counter += 1;
        let elapsed = self.last_time.elapsed().as_secs_f64();
        if elapsed >= 0.5 {
            self.fps = self.frame_counter as f64 / elapsed;
            self.frame_counter = 0;
            self.last_time = std::time::Instant::now();

            if self.emu_state == EmuState::Running {
                self.cpu_usage = 12.0 + (self.fps * 0.08) % 10.0;
                self.gpu_usage = 24.0 + (self.fps * 0.04) % 15.0;
                self.ram_usage_mb = 256 + (self.frame_counter % 128);
            }
        }
    }
}

impl App for Pc4App {
    fn update(&mut self, ctx: &Context, _frame: &mut Frame) {
        self.tick();

        MenuBar::show(ctx, self);
        StatusBar::show(ctx, self);
        LogPanel::show(ctx, self);
        GameLibrary::show(ctx, self);
        FpsOverlay::show(ctx, self);
        PropertiesWindow::show(ctx, self);

        if self.show_settings {
            let mut open = self.show_settings;
            self.settings_win.show(ctx, &mut open, &mut self.settings);
            self.show_settings = open;
        }

        if self.show_about {
            AboutWindow::show(ctx, &mut self.show_about);
        }

        if self.show_shader_cache {
            egui::Window::new("Shader Cache")
                .open(&mut self.show_shader_cache)
                .resizable(false)
                .fixed_size([360.0, 160.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!("Cache Path: {}", self.settings.shader_cache_path));
                    ui.label(format!("Compiled Shaders: {}", self.shaders_compiled));
                    ui.add_space(12.0);
                    if ui.button("Clear Cache").clicked() {
                        self.shaders_compiled = 0;
                    }
                });
        }

        if self.show_patches {
            egui::Window::new("Patches")
                .open(&mut self.show_patches)
                .resizable(false)
                .fixed_size([380.0, 180.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Select a game in the library to manage community patches.");
                });
        }

        if self.show_cheats {
            egui::Window::new("Cheat Codes")
                .open(&mut self.show_cheats)
                .resizable(false)
                .fixed_size([380.0, 180.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("No active cheats loaded for the selected title.");
                });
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
