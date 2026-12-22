mod actions;
mod analyzer_ctrl;
mod chrome;
mod cleaner_ctrl;
mod dedup_ctrl;
mod dev_ctrl;
pub mod types;
mod uninstaller_ctrl;
mod updater_ctrl;

pub use types::{
    AnalyzerSort, AnalyzerViewMode, DevSubTab, DryRunReport, InstalledAppItem, KeepPolicy, Message,
    NavTab, PendingConfirm, SortDir, Toast, UninstFilter, UninstSort, VizMode, ANALYZER_SEARCH_ID,
    DEDUP_SEARCH_ID, DEV_SEARCH_ID, PALETTE_INPUT_ID, UNINST_SEARCH_ID,
};

use crate::i18n::Lang;
use crate::theme;
use crate::views;
use iced::event::{self, Event, Status};
use iced::keyboard::{self, key::Named, Key};
use iced::mouse;
use iced::widget::{operation, stack, Id};
use iced::{window, Element, Length, Size, Subscription, Task, Theme};
use minclean_core::audit::{self, AuditEntry};
use minclean_core::cleaner::{self, CleanerTargetDto, DevArtifactDto, GlobalDevCacheDto};
use minclean_core::dedup::{DedupProgress, DedupResultDto};
use minclean_core::platform::{self, DriveInfo, ElevationStatus};
use minclean_core::scanner::arena::FileArena;
use minclean_core::scanner::ScanProgress;
use minclean_core::settings::{self, AppSettings};
use minclean_core::uninstaller::{self, InstalledAppDto, LeftoverScanReport, RegBackupInfo};
use minclean_core::updater::{self, InstallKind, UpdateDownloadProgress, UpdateInfo};
use minstudio_ui::dock::{spatial_shell, FloatingDockState, SpatialShellProps};
use minstudio_ui::{
    apply_window_backdrop_with_blur, AppId, BackdropStatus, GlassSettings, StudioTheme, ThemeMode,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct MinCleanApp {
    pub lang: Lang,
    pub active_tab: NavTab,
    pub elevation: ElevationStatus,
    pub drives: Vec<DriveInfo>,
    pub drives_loading: bool,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
    pub pending_confirm: Option<PendingConfirm>,
    pub dry_run_report: Option<DryRunReport>,
    pub busy_modal: bool,
    pub busy_label: String,
    pub window_maximized: bool,
    last_title_click: Option<Instant>,

    // MinDesign v3.2 VisionOS Theme, DWM Backdrop, Glass Clarity & Floating Dock
    pub theme_mode: ThemeMode,
    pub backdrop: BackdropStatus,
    pub glass: GlassSettings,
    pub dock: FloatingDockState,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub phase: f32,
    cursor_norm: [f32; 2],
    pub window_size: Size,

    // Analyzer
    pub arena: Option<Arc<FileArena>>,
    pub current_node_id: u32,
    pub hovered_node_id: Option<u32>,
    pub context_node_id: Option<u32>,
    pub viz_mode: VizMode,
    pub analyzer_view_mode: AnalyzerViewMode,
    pub use_logical: bool,
    pub analyzer_sort: AnalyzerSort,
    pub analyzer_sort_dir: SortDir,
    pub analyzer_limit: usize,
    pub analyzer_filter: String,
    pub analyzer_selected: HashSet<u32>,
    pub(crate) analyzer_list_cache: RefCell<types::AnalyzerListCache>,
    pub scanning: bool,
    pub scan_gen: u64,
    pub scan_target: Option<String>,
    pub scan_cancel: Arc<AtomicBool>,
    pub scan_progress_shared: Arc<Mutex<Option<ScanProgress>>>,
    pub scan_progress: Option<ScanProgress>,

    // Cleaner
    pub cleaner_targets: Vec<CleanerTargetDto>,
    pub cleaner_selected: HashSet<String>,
    pub cleaner_expanded: HashSet<String>,
    pub cleaner_scanning: bool,
    pub cleaner_permanent: bool,

    // Dev Hygiene
    pub dev_subtab: DevSubTab,
    pub dev_roots: Vec<String>,
    pub dev_artifacts: Vec<DevArtifactDto>,
    pub dev_global_caches: Vec<GlobalDevCacheDto>,
    pub dev_global_scanning: bool,
    pub dev_selected: HashSet<String>,
    pub dev_stale_days: u64,
    pub dev_search: String,
    pub dev_eco_filter: Option<String>,
    pub dev_permanent: bool,
    pub dev_last_from_mft: bool,
    pub dev_scanning: bool,

    // BLAKE3 Dedup
    pub dedup_roots: Vec<String>,
    pub dedup_min_kb: u64,
    pub dedup_permanent: bool,
    pub dedup_search: String,
    pub dedup_scanning: bool,
    pub dedup_gen: u64,
    pub dedup_cancel: Arc<AtomicBool>,
    pub dedup_progress_shared: Arc<Mutex<Option<DedupProgress>>>,
    pub dedup_progress: Option<DedupProgress>,
    pub dedup_result: Option<DedupResultDto>,
    pub dedup_policy: KeepPolicy,
    pub dedup_remove_set: HashSet<String>,
    pub dedup_limit: usize,

    // Deep Uninstaller
    pub installed_apps: Vec<InstalledAppItem>,
    pub uninst_loading: bool,
    pub uninst_busy_id: Option<String>,
    pub uninst_pending_leftover_app: Option<InstalledAppDto>,
    pub uninst_leftover_scanning: bool,
    pub uninst_search: String,
    pub uninst_sort: UninstSort,
    pub uninst_sort_dir: SortDir,
    pub uninst_filter: UninstFilter,
    pub leftover_report: Option<LeftoverScanReport>,
    pub leftover_selected: HashSet<String>,

    // Settings & Audit
    pub custom_exclusions: Vec<String>,
    pub audit_entries: Vec<AuditEntry>,
    pub audit_limit: usize,
    pub reg_backups: Vec<RegBackupInfo>,

    // Auto-Updater
    pub install_kind: InstallKind,
    pub auto_check_updates: bool,
    pub last_update_check_ts: i64,
    pub skipped_version: Option<String>,
    pub update_checking: bool,
    pub update_available: Option<UpdateInfo>,
    pub update_modal_open: bool,
    pub update_downloading: bool,
    pub update_gen: u64,
    pub update_cancel: Arc<AtomicBool>,
    pub update_progress_shared: Arc<Mutex<Option<UpdateDownloadProgress>>>,
    pub update_progress: Option<UpdateDownloadProgress>,
    pub update_error: Option<String>,
}

impl MinCleanApp {
    pub fn boot() -> (Self, Task<Message>) {
        let elevation = platform::get_elevation_status();
        let saved = settings::load_settings();
        let install_kind = updater::detect_install_kind();
        let now_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let should_auto_check = updater::should_auto_check(&saved, now_ts);

        let cli_scan_path: Option<String> = {
            let mut args = std::env::args().skip(1);
            let mut target = None;
            while let Some(a) = args.next() {
                if a == "--scan" {
                    target = args.next().and_then(|raw| normalize_cli_scan_path(&raw));
                    break;
                }
            }
            target
        };

        let mut app = Self::from_settings(saved, elevation, install_kind);
        app.drives_loading = true;
        app.cleaner_scanning = true;
        app.dev_global_scanning = true;

        let backdrop_task = apply_window_backdrop_with_blur(
            app.theme_mode,
            app.glass.blur_mode,
            Message::BackdropUpdated,
        );
        let max_query_task = window::latest()
            .and_then(window::is_maximized)
            .map(Message::WindowMaximizedChanged);
        let drives_task = Self::refresh_drives_task();
        let audit_task = app.refresh_audit_and_backups_task();
        let quick_junk_task = Task::perform(
            async {
                tokio::task::spawn_blocking(cleaner::scan_system_cleaner_targets)
                    .await
                    .unwrap_or_default()
            },
            Message::SystemJunkLoaded,
        );
        let global_dev_task = Task::perform(
            async {
                tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                    .await
                    .unwrap_or_default()
            },
            Message::DevGlobalCachesLoaded,
        );
        let cleanup_old_task = Task::perform(
            async {
                let _ = tokio::task::spawn_blocking(updater::cleanup_stale_update_artifacts).await;
            },
            |_| Message::NoOp,
        );

        let mut boot_tasks = vec![
            backdrop_task,
            max_query_task,
            drives_task,
            audit_task,
            quick_junk_task,
            global_dev_task,
            cleanup_old_task,
        ];
        if should_auto_check {
            boot_tasks.push(app.update(Message::CheckForUpdates(false)));
        }
        if let Some(p) = cli_scan_path {
            boot_tasks.push(app.update(Message::StartScan(p)));
        }

        (app, Task::batch(boot_tasks))
    }

    /// Pure deterministic constructor used by both `boot()` and headless state-machine tests!
    pub fn from_settings(
        saved: AppSettings,
        elevation: ElevationStatus,
        install_kind: InstallKind,
    ) -> Self {
        let initial_mode = theme::parse_theme_mode(&saved.theme_mode);
        let initial_glass = GlassSettings {
            backdrop_frost: (saved.backdrop_frost_pct as f32 / 100.0).clamp(0.0, 1.0),
            menu_expanded_frost: (saved.menu_expanded_frost_pct as f32 / 100.0).clamp(0.65, 0.98),
            blur_mode: theme::parse_blur_mode(&saved.blur_mode),
        };
        let mut initial_dock = theme::LAYOUT_PRESET.initial_dock_state();
        if saved.dock_pinned && !initial_dock.pinned {
            initial_dock = FloatingDockState::new(true);
        }

        Self {
            lang: Lang::from_code(&saved.lang),
            active_tab: NavTab::Analyzer,
            elevation,
            drives: Vec::new(),
            drives_loading: false,
            toast: None,
            toast_seq: 0,
            pending_confirm: None,
            dry_run_report: None,
            busy_modal: false,
            busy_label: String::new(),
            window_maximized: false,
            last_title_click: None,

            theme_mode: initial_mode,
            backdrop: BackdropStatus::Disabled,
            glass: initial_glass,
            dock: initial_dock,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            phase: 0.0,
            cursor_norm: [-1.0, -1.0],
            window_size: Size::new(1360.0, 840.0),

            arena: None,
            current_node_id: 0,
            hovered_node_id: None,
            context_node_id: None,
            viz_mode: if saved.viz_mode.eq_ignore_ascii_case("treemap") {
                VizMode::Treemap
            } else {
                VizMode::Sunburst
            },
            analyzer_view_mode: AnalyzerViewMode::Folders,
            use_logical: saved.use_logical,
            analyzer_sort: AnalyzerSort::Size,
            analyzer_sort_dir: SortDir::Desc,
            analyzer_limit: 120,
            analyzer_filter: String::new(),
            analyzer_selected: HashSet::new(),
            analyzer_list_cache: RefCell::new(types::AnalyzerListCache::default()),
            scanning: false,
            scan_gen: 0,
            scan_target: None,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_progress_shared: Arc::new(Mutex::new(None)),
            scan_progress: None,

            cleaner_targets: Vec::new(),
            cleaner_selected: HashSet::new(),
            cleaner_expanded: HashSet::new(),
            cleaner_scanning: false,
            cleaner_permanent: saved.cleaner_permanent,

            dev_subtab: DevSubTab::Projects,
            dev_roots: saved.dev_roots,
            dev_artifacts: Vec::new(),
            dev_global_caches: Vec::new(),
            dev_global_scanning: false,
            dev_selected: HashSet::new(),
            dev_stale_days: 0,
            dev_search: String::new(),
            dev_eco_filter: None,
            dev_permanent: saved.dev_permanent,
            dev_last_from_mft: false,
            dev_scanning: false,

            dedup_roots: saved.dedup_roots,
            dedup_min_kb: saved.dedup_min_kb.max(10),
            dedup_permanent: saved.dedup_permanent,
            dedup_search: String::new(),
            dedup_scanning: false,
            dedup_gen: 0,
            dedup_cancel: Arc::new(AtomicBool::new(false)),
            dedup_progress_shared: Arc::new(Mutex::new(None)),
            dedup_progress: None,
            dedup_result: None,
            dedup_policy: KeepPolicy::Newest,
            dedup_remove_set: HashSet::new(),
            dedup_limit: 120,

            installed_apps: Vec::new(),
            uninst_loading: false,
            uninst_busy_id: None,
            uninst_pending_leftover_app: None,
            uninst_leftover_scanning: false,
            uninst_search: String::new(),
            uninst_sort: UninstSort::Size,
            uninst_sort_dir: SortDir::Desc,
            uninst_filter: UninstFilter::All,
            leftover_report: None,
            leftover_selected: HashSet::new(),

            custom_exclusions: saved.custom_exclusions,
            audit_entries: Vec::new(),
            audit_limit: 80,
            reg_backups: Vec::new(),

            install_kind,
            auto_check_updates: saved.auto_check_updates,
            last_update_check_ts: saved.last_update_check_ts,
            skipped_version: saved.skipped_version,
            update_checking: false,
            update_available: None,
            update_modal_open: false,
            update_downloading: false,
            update_gen: 0,
            update_cancel: Arc::new(AtomicBool::new(false)),
            update_progress_shared: Arc::new(Mutex::new(None)),
            update_progress: None,
            update_error: None,
        }
    }

    pub fn current_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinClean,
            self.theme_mode,
            None,
            self.backdrop,
            self.glass,
        )
    }

    fn build_settings_snapshot(&self) -> AppSettings {
        AppSettings {
            lang: self.lang.as_setting().to_string(),
            dev_roots: self.dev_roots.clone(),
            dedup_roots: self.dedup_roots.clone(),
            dedup_min_kb: self.dedup_min_kb,
            dedup_permanent: self.dedup_permanent,
            viz_mode: match self.viz_mode {
                VizMode::Sunburst => "sunburst".to_string(),
                VizMode::Treemap => "treemap".to_string(),
            },
            use_logical: self.use_logical,
            cleaner_permanent: self.cleaner_permanent,
            dev_permanent: self.dev_permanent,
            custom_exclusions: self.custom_exclusions.clone(),
            auto_check_updates: self.auto_check_updates,
            last_update_check_ts: self.last_update_check_ts,
            skipped_version: self.skipped_version.clone(),
            theme_mode: theme::theme_mode_key(self.theme_mode).to_string(),
            blur_mode: theme::blur_mode_key(self.glass.blur_mode).to_string(),
            backdrop_frost_pct: (self.glass.backdrop_frost * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8,
            menu_expanded_frost_pct: (self.glass.menu_expanded_frost * 100.0)
                .round()
                .clamp(65.0, 98.0) as u8,
            dock_pinned: self.dock.pinned,
        }
    }

    /// Synchronous save used only right before process exit (`CloseWindow`, `TriggerElevate`, update apply).
    pub(super) fn persist_settings_sync(&self) {
        let s = self.build_settings_snapshot();
        let _ = settings::save_settings(&s);
    }

    /// H6 FIX: Non-blocking settings persistence that surfaces write errors as a warning toast.
    pub(super) fn persist_settings_task(&self) -> Task<Message> {
        let s = self.build_settings_snapshot();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || settings::save_settings(&s))
                    .await
                    .map_err(|e| format!("Settings save task failed: {e}"))
                    .and_then(|r| r)
            },
            |res| match res {
                Ok(()) => Message::NoOp,
                Err(e) => Message::SettingsSaveFailed(e),
            },
        )
    }

    /// H6 FIX: Non-blocking load of Audit Log + Registry backups.
    pub(super) fn refresh_audit_and_backups_task(&self) -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    (audit::read_audit_history(), uninstaller::list_reg_backups())
                })
                .await
                .unwrap_or_default()
            },
            |(entries, backups)| Message::AuditAndBackupsLoaded(entries, backups),
        )
    }

    pub fn has_blocking_modal(&self) -> bool {
        self.busy_modal
            || self.pending_confirm.is_some()
            || self.dry_run_report.is_some()
            || self.update_modal_open
            || self.leftover_report.is_some()
            || self.context_node_id.is_some()
            || self.palette_open
    }

    pub fn title(&self) -> String {
        format!("MinClean — {}", self.theme_mode.short_label())
    }

    pub fn theme(&self) -> Theme {
        self.current_theme().iced_theme()
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        self.current_theme().application_style()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let is_lite = self.theme_mode.is_lite();
        let events = if is_lite {
            event::listen_with(listen_events_lite)
        } else {
            event::listen_with(listen_events_full)
        };

        // H6 FIX: ZERO idle CPU! Only tick when dock is animating or an active background task/spinner is running.
        let active_spinner_or_progress = self.scanning
            || self.dedup_scanning
            || self.update_downloading
            || self.busy_modal
            || self.uninst_leftover_scanning
            || self.cleaner_scanning
            || self.dev_scanning
            || self.uninst_loading;

        let timer = if self.dock.is_animating() {
            iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick(0.016))
        } else if active_spinner_or_progress {
            iced::time::every(Duration::from_millis(65)).map(|_| Message::Tick(0.065))
        } else {
            Subscription::none()
        };

        // Periodic background check every 30 min (triggers network call once 6h interval elapses)
        let update_timer = if self.auto_check_updates {
            iced::time::every(Duration::from_secs(30 * 60)).map(|_| Message::PeriodicUpdateCheck)
        } else {
            Subscription::none()
        };

        Subscription::batch([events, timer, update_timer])
    }

    pub(super) fn push_toast(
        &mut self,
        is_error: bool,
        is_warning: bool,
        msg: impl Into<String>,
    ) -> Task<Message> {
        self.toast_seq = self.toast_seq.saturating_add(1);
        let seq = self.toast_seq;
        self.toast = Some(Toast {
            seq,
            is_error,
            is_warning,
            message: msg.into(),
        });
        let timeout_secs = if is_error { 7 } else { 5 };
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_secs(timeout_secs)).await;
                seq
            },
            Message::DismissToastIf,
        )
    }

    pub(super) fn refresh_drives_task() -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(platform::list_drives)
                    .await
                    .unwrap_or_default()
            },
            Message::DrivesLoaded,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // === WINDOW CHROME & KEYBOARD ===
            Message::TitleBarPress => {
                let now = Instant::now();
                if let Some(prev) = self.last_title_click {
                    if now.duration_since(prev) <= Duration::from_millis(320) {
                        self.last_title_click = None;
                        return self.update(Message::ToggleMaximizeWindow);
                    }
                }
                self.last_title_click = Some(now);
                window::latest().and_then(window::drag)
            }
            Message::ResizeWindow(dir) => {
                window::latest().and_then(move |id| window::drag_resize(id, dir))
            }
            Message::MinimizeWindow => window::latest().and_then(|id| window::minimize(id, true)),
            Message::ToggleMaximizeWindow => Task::batch([
                window::latest().and_then(window::toggle_maximize),
                window::latest()
                    .and_then(window::is_maximized)
                    .map(Message::WindowMaximizedChanged),
            ]),
            Message::WindowMaximizedChanged(max) => {
                self.window_maximized = max;
                Task::none()
            }
            Message::CloseWindow => {
                self.persist_settings_sync();
                window::latest().and_then(window::close)
            }
            Message::BackdropUpdated(status) => {
                self.backdrop = status;
                Task::none()
            }
            Message::NoOp => Task::none(),
            Message::ToggleThemeMode => {
                self.theme_mode = self.theme_mode.next();
                let t1 = self.persist_settings_task();
                let t2 = apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                );
                Task::batch([t1, t2])
            }
            Message::SetThemeMode(mode) => {
                self.theme_mode = mode;
                let t1 = self.persist_settings_task();
                let t2 = apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                );
                Task::batch([t1, t2])
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.persist_settings_task()
            }
            Message::SetGlassPreset(preset) => {
                self.glass = preset;
                let t1 = self.persist_settings_task();
                let t2 = apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                );
                Task::batch([t1, t2])
            }
            Message::SetBackdropFrost(val) => {
                self.glass = self.glass.with_backdrop_frost(val);
                Task::none()
            }
            Message::SetMenuExpandedFrost(val) => {
                self.glass = self.glass.with_menu_expanded_frost(val);
                Task::none()
            }
            Message::SetBlurMode(blur_mode) => {
                self.glass.blur_mode = blur_mode;
                let t1 = self.persist_settings_task();
                let t2 = apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                );
                Task::batch([t1, t2])
            }
            Message::PersistSettings => self.persist_settings_task(),
            Message::SettingsSaveFailed(err) => self.push_toast(
                false,
                true,
                format!(
                    "{}: {err}",
                    self.lang
                        .t("Không thể lưu cài đặt", "Failed to save settings")
                ),
            ),
            Message::TogglePalette => {
                if self.busy_modal
                    || self.pending_confirm.is_some()
                    || self.dry_run_report.is_some()
                    || self.update_modal_open
                {
                    return Task::none();
                }
                self.palette_open = !self.palette_open;
                if self.palette_open {
                    self.palette_query.clear();
                    self.palette_selected = 0;
                    self.context_node_id = None;
                    return operation::focus(Id::new(PALETTE_INPUT_ID));
                }
                Task::none()
            }
            Message::PaletteQueryChanged(q) => {
                self.palette_query = q;
                self.palette_selected = 0;
                Task::none()
            }
            Message::PaletteMoveSelection(delta) => {
                if !self.palette_open {
                    return Task::none();
                }
                let len = self.filtered_palette_commands().len();
                if len == 0 {
                    self.palette_selected = 0;
                } else {
                    let cur = self.palette_selected.min(len - 1) as isize;
                    self.palette_selected = (cur + delta).rem_euclid(len as isize) as usize;
                }
                Task::none()
            }
            Message::PaletteExecuteSelected => {
                if !self.palette_open {
                    return Task::none();
                }
                let list = self.filtered_palette_commands();
                let idx = self.palette_selected.min(list.len().saturating_sub(1));
                if let Some(cmd) = list.into_iter().nth(idx) {
                    self.palette_open = false;
                    self.palette_query.clear();
                    return self.update(cmd.message);
                }
                Task::none()
            }
            Message::PaletteExecute(boxed) => {
                self.palette_open = false;
                self.palette_query.clear();
                self.update(*boxed)
            }
            Message::CursorMoved(pos) => {
                self.cursor_norm = [
                    (pos.x / self.window_size.width.max(1.0)).clamp(0.0, 1.0),
                    (pos.y / self.window_size.height.max(1.0)).clamp(0.0, 1.0),
                ];
                Task::none()
            }
            Message::CursorLeft => {
                self.cursor_norm = [-1.0, -1.0];
                Task::none()
            }
            Message::WindowResized(size) => {
                self.window_size = size;
                window::latest()
                    .and_then(window::is_maximized)
                    .map(Message::WindowMaximizedChanged)
            }
            Message::Tick(dt) => {
                self.dock.tick(dt);
                self.phase = (self.phase + dt) % (TAU * 100.0);
                if self.scanning {
                    if let Ok(g) = self.scan_progress_shared.lock() {
                        self.scan_progress = g.clone();
                    }
                }
                if self.dedup_scanning {
                    if let Ok(g) = self.dedup_progress_shared.lock() {
                        self.dedup_progress = g.clone();
                    }
                }
                if self.update_downloading {
                    if let Ok(g) = self.update_progress_shared.lock() {
                        self.update_progress = g.clone();
                    }
                }
                Task::none()
            }
            Message::KeyEscape => {
                if self.busy_modal {
                    return Task::none();
                }
                if self.pending_confirm.is_some() {
                    self.pending_confirm = None;
                } else if self.dry_run_report.is_some() {
                    self.dry_run_report = None;
                } else if self.palette_open {
                    self.palette_open = false;
                } else if self.update_modal_open && !self.update_downloading {
                    self.update_modal_open = false;
                } else if self.leftover_report.is_some() {
                    self.leftover_report = None;
                    self.leftover_selected.clear();
                } else if self.context_node_id.is_some() {
                    self.context_node_id = None;
                } else if self.scanning {
                    return self.update(Message::CancelScan);
                } else if self.dedup_scanning {
                    return self.update(Message::CancelDedup);
                }
                Task::none()
            }
            Message::KeyConfirm => {
                if self.busy_modal {
                    return Task::none();
                }
                if self.pending_confirm.is_some() {
                    return self.update(Message::ConfirmExecute);
                }
                if self.dry_run_report.is_some() {
                    self.dry_run_report = None;
                    return Task::none();
                }
                Task::none()
            }
            Message::KeyZoomOut => {
                if self.active_tab == NavTab::Analyzer && !self.has_blocking_modal() {
                    return self.update(Message::ZoomOut);
                }
                Task::none()
            }
            Message::KeyRefresh => {
                if self.has_blocking_modal() {
                    return Task::none();
                }
                match self.active_tab {
                    NavTab::Analyzer if !self.scanning => self.update(Message::RescanCurrent),
                    NavTab::Cleaner if !self.cleaner_scanning => {
                        self.update(Message::ScanSystemJunk)
                    }
                    NavTab::Dev if !self.dev_scanning => {
                        if self.dev_subtab == DevSubTab::GlobalCaches {
                            self.update(Message::RefreshGlobalDevCaches)
                        } else {
                            self.update(Message::ScanDevProjects(self.dev_last_from_mft))
                        }
                    }
                    NavTab::Uninstaller if !self.uninst_loading => {
                        self.update(Message::RefreshInstalledApps)
                    }
                    NavTab::Settings => self.refresh_audit_and_backups_task(),
                    _ => Task::none(),
                }
            }
            Message::KeyFocusSearch => {
                if self.has_blocking_modal() {
                    return Task::none();
                }
                match self.active_tab {
                    NavTab::Analyzer if self.arena.is_some() => {
                        operation::focus(Id::new(ANALYZER_SEARCH_ID))
                    }
                    NavTab::Dev => operation::focus(Id::new(DEV_SEARCH_ID)),
                    NavTab::Dedup if self.dedup_result.is_some() => {
                        operation::focus(Id::new(DEDUP_SEARCH_ID))
                    }
                    NavTab::Uninstaller => operation::focus(Id::new(UNINST_SEARCH_ID)),
                    _ => Task::none(),
                }
            }
            Message::KeySwitchTab(tab) => {
                if self.has_blocking_modal() {
                    return Task::none();
                }
                self.update(Message::SetTab(tab))
            }

            // === GLOBAL NAVIGATION ===
            Message::SetTab(tab) => {
                self.active_tab = tab;
                self.context_node_id = None;
                self.palette_open = false;
                match tab {
                    NavTab::Uninstaller
                        if self.installed_apps.is_empty() && !self.uninst_loading =>
                    {
                        return self.update(Message::RefreshInstalledApps);
                    }
                    NavTab::Settings => {
                        return self.refresh_audit_and_backups_task();
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::OpenDevGlobalCaches => {
                self.active_tab = NavTab::Dev;
                self.dev_subtab = DevSubTab::GlobalCaches;
                self.context_node_id = None;
                self.palette_open = false;
                if self.dev_global_caches.is_empty() && !self.dev_global_scanning {
                    return self.update(Message::RefreshGlobalDevCaches);
                }
                Task::none()
            }
            Message::SetLang(lang) => {
                self.lang = lang;
                self.persist_settings_task()
            }
            Message::ToggleLang => {
                self.lang = self.lang.toggle();
                self.persist_settings_task()
            }
            Message::TriggerElevate => {
                self.persist_settings_sync();
                let mut extra_args = Vec::new();
                if let Some(ref ar) = self.arena {
                    extra_args.push("--scan".to_string());
                    extra_args.push(ar.full_path(0));
                } else if let Some(ref target) = self.scan_target {
                    extra_args.push("--scan".to_string());
                    extra_args.push(target.clone());
                }
                match platform::relaunch_as_admin(&extra_args) {
                    Ok(()) => std::process::exit(0),
                    Err(e) => self.push_toast(true, false, e),
                }
            }
            Message::DrivesLoaded(drives) => {
                self.drives_loading = false;
                self.drives = drives;
                Task::none()
            }
            Message::AuditAndBackupsLoaded(entries, backups) => {
                self.audit_entries = entries;
                self.reg_backups = backups;
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::DismissToastIf(seq) => {
                if self.toast.as_ref().is_some_and(|t| t.seq == seq) {
                    self.toast = None;
                }
                Task::none()
            }
            Message::OpenInExplorer(p) => {
                self.context_node_id = None;
                if let Err(e) = platform::open_in_explorer(&p) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::OpenInTerminal(p) => {
                self.context_node_id = None;
                if let Err(e) = platform::open_in_terminal(&p) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::CopyPath(p) => {
                self.context_node_id = None;
                let msg = format!("{}: {p}", self.lang.t("Đã sao chép", "Copied"));
                let toast_task = self.push_toast(false, false, msg);
                Task::batch([iced::clipboard::write(p), toast_task])
            }
            Message::CopyCliCommand(cmd) => {
                let msg = format!(
                    "{}: {cmd}",
                    self.lang.t("Đã chép lệnh CLI", "Copied CLI command")
                );
                let toast_task = self.push_toast(false, false, msg);
                Task::batch([iced::clipboard::write(cmd), toast_task])
            }
            Message::DryRunPreviewReady(report) => {
                self.busy_modal = false;
                self.dry_run_report = Some(report);
                Task::none()
            }
            Message::CloseDryRunModal => {
                self.dry_run_report = None;
                Task::none()
            }

            // === SETTINGS & AUDIT ===
            Message::RestoreRegBackup(p) => {
                if let Err(e) = uninstaller::open_reg_backup_for_restore(&p) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::RequestDeleteRegBackup(path, filename) => {
                self.pending_confirm = Some(PendingConfirm::DeleteRegBackup { path, filename });
                Task::none()
            }
            Message::OpenBackupFolder => {
                let dir = audit::backup_dir().to_string_lossy().into_owned();
                if let Err(e) = platform::open_in_explorer(&dir) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::RequestClearAuditLog => {
                self.pending_confirm = Some(PendingConfirm::ClearAuditLog);
                Task::none()
            }
            Message::LoadMoreAudit => {
                self.audit_limit = self.audit_limit.saturating_add(120);
                Task::none()
            }
            Message::PickExclusionFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::ExclusionFolderPicked,
            ),
            Message::ExclusionFolderPicked(Some(dir)) => {
                if !self
                    .custom_exclusions
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&dir))
                {
                    self.custom_exclusions.push(dir);
                    return self.persist_settings_task();
                }
                Task::none()
            }
            Message::ExclusionFolderPicked(None) => Task::none(),
            Message::RemoveExclusionFolder(dir) => {
                self.custom_exclusions
                    .retain(|x| !x.eq_ignore_ascii_case(&dir));
                self.persist_settings_task()
            }

            // === DOMAIN CONTROLLERS ===
            m @ (Message::StartScan(_)
            | Message::RescanCurrent
            | Message::PickScanFolder
            | Message::ScanFolderPicked(_)
            | Message::CancelScan
            | Message::ScanCompleted(_, _)
            | Message::SetVizMode(_)
            | Message::SetAnalyzerViewMode(_)
            | Message::ToggleUseLogical
            | Message::SetAnalyzerSort(_)
            | Message::LoadMoreAnalyzer
            | Message::NavigateNode(_)
            | Message::GoHomeNode
            | Message::ZoomOut
            | Message::AnalyzerFilterChanged(_)
            | Message::VizHover(_)
            | Message::SunburstEvent(_)
            | Message::TreemapEvent(_)
            | Message::OpenNodeContext(_)
            | Message::CloseNodeContext
            | Message::ToggleAnalyzerSelect(_)
            | Message::ClearAnalyzerSelection
            | Message::RequestDeleteNode(_, _)
            | Message::RequestDeleteAnalyzerBatch(_)
            | Message::PreviewAnalyzerNodeDryRun(_)
            | Message::PreviewAnalyzerBatchDryRun
            | Message::JumpQuickClean) => self.handle_analyzer(m),

            m @ (Message::ScanSystemJunk
            | Message::SystemJunkLoaded(_)
            | Message::ToggleCleanerTarget(_)
            | Message::ToggleCleanerExpand(_)
            | Message::ToggleSelectAllCleaner
            | Message::ToggleCleanerPermanent
            | Message::PreviewCleanSystem
            | Message::RequestCleanSystem) => self.handle_cleaner(m),

            m @ (Message::SetDevSubTab(_)
            | Message::PickDevRoot
            | Message::DevRootPicked(_)
            | Message::RemoveDevRoot(_)
            | Message::ScanDevProjects(_)
            | Message::RefreshGlobalDevCaches
            | Message::DevProjectsLoaded(_)
            | Message::DevGlobalCachesLoaded(_)
            | Message::SetDevStaleDays(_)
            | Message::SetDevSearch(_)
            | Message::SetDevEcoFilter(_)
            | Message::ToggleDevPermanent
            | Message::ToggleDevSelect(_)
            | Message::ToggleSelectAllDev
            | Message::PreviewCleanDev
            | Message::RequestCleanDev) => self.handle_dev(m),

            m @ (Message::PickDedupRoot
            | Message::DedupRootPicked(_)
            | Message::RemoveDedupRoot(_)
            | Message::SetDedupMinKb(_)
            | Message::SetDedupSearch(_)
            | Message::ToggleDedupPermanent
            | Message::StartDedup
            | Message::CancelDedup
            | Message::DedupCompleted(_, _)
            | Message::SetDedupPolicy(_)
            | Message::ToggleDedupRemove(_, _)
            | Message::LoadMoreDedup
            | Message::PreviewDedupTrash
            | Message::RequestDedupTrash
            | Message::RequestDedupHardlink) => self.handle_dedup(m),

            m @ (Message::RefreshInstalledApps
            | Message::InstalledAppsLoaded(_)
            | Message::UninstSearchChanged(_)
            | Message::SetUninstSort(_)
            | Message::SetUninstFilter(_)
            | Message::LaunchAppUninstall(_, _)
            | Message::UninstallExited(_, _)
            | Message::ScanAppLeftovers(_, _)
            | Message::LeftoversLoaded(_)
            | Message::ToggleLeftoverSelect(_)
            | Message::ToggleSelectAllLeftovers
            | Message::CloseLeftoverModal
            | Message::RequestCleanLeftovers) => self.handle_uninstaller(m),

            m @ (Message::CancelConfirm
            | Message::ConfirmExecute
            | Message::ActionCompleted { .. }) => self.handle_confirm_and_actions(m),

            m @ (Message::ToggleAutoCheckUpdates
            | Message::ClearSkippedVersion
            | Message::CheckForUpdates(_)
            | Message::PeriodicUpdateCheck
            | Message::UpdateCheckFinished { .. }
            | Message::OpenUpdateModal
            | Message::CloseUpdateModal
            | Message::SkipAvailableVersion
            | Message::OpenReleaseUrl(_)
            | Message::StartUpdateDownload
            | Message::CancelUpdateDownload
            | Message::UpdateDownloadFinished(_, _)) => self.handle_updater(m),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let t = self.current_theme();
        let header = self.build_header(t);
        let left_dock = self.build_left_dock(t);
        let bottom_dock = Some(self.build_bottom_dock(t));

        let main_content: Element<'_, Message> = match self.active_tab {
            NavTab::Analyzer => {
                if self.arena.is_none() && !self.scanning {
                    views::home::view(self)
                } else {
                    views::analyzer::view(self)
                }
            }
            NavTab::Cleaner => views::cleaner::view(self),
            NavTab::Dev => views::dev_hygiene::view(self),
            NavTab::Dedup => views::dedup::view(self),
            NavTab::Uninstaller => views::uninstaller::view(self),
            NavTab::Settings => views::settings::view(self),
        };

        // Z3 Modal Stack (strict priority: context -> leftover -> update -> dry-run -> confirm -> palette -> busy -> toast)
        let mut overlay_layers: Vec<Element<'_, Message>> = Vec::new();

        if let Some(nid) = self.context_node_id {
            if let Some(modal) = self.view_context_node_modal(t, nid) {
                overlay_layers.push(modal);
            }
        }
        if let Some(modal) = views::uninstaller::leftover_modal(self) {
            overlay_layers.push(modal);
        }
        if let Some(modal) = views::update_modal::view(self) {
            overlay_layers.push(modal);
        }
        if let Some(ref report) = self.dry_run_report {
            overlay_layers.push(self.view_dry_run_modal(t, report));
        }
        if let Some(ref confirm) = self.pending_confirm {
            overlay_layers.push(self.view_confirm_modal(t, confirm));
        }
        if self.palette_open {
            overlay_layers.push(self.view_command_palette(t));
        }
        if self.busy_modal {
            overlay_layers.push(self.view_busy_modal(t));
        }
        if let Some(toast_el) = self.view_toast(t) {
            overlay_layers.push(toast_el);
        }

        let modal_overlay = if overlay_layers.is_empty() {
            None
        } else {
            Some(
                stack(overlay_layers)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
            )
        };

        let shell = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.phase,
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content,
            bottom_dock,
            modal_overlay,
        });

        stack![
            shell,
            chrome::build_frameless_resize_handles(t, self.window_maximized)
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

fn listen_events_full(ev: Event, status: Status, id: window::Id) -> Option<Message> {
    match ev {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(position))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CursorLeft),
        _ => listen_events_lite(ev, status, id),
    }
}

fn listen_events_lite(ev: Event, status: Status, _id: window::Id) -> Option<Message> {
    match ev {
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            ..
        }) => Some(Message::KeyEscape),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(ref c),
            modifiers,
            ..
        }) if modifiers.control() => match c.as_ref().to_ascii_lowercase().as_str() {
            "k" => Some(Message::TogglePalette),
            "f" => Some(Message::KeyFocusSearch),
            "1" => Some(Message::KeySwitchTab(NavTab::Analyzer)),
            "2" => Some(Message::KeySwitchTab(NavTab::Cleaner)),
            "3" => Some(Message::KeySwitchTab(NavTab::Dev)),
            "4" => Some(Message::KeySwitchTab(NavTab::Dedup)),
            "5" => Some(Message::KeySwitchTab(NavTab::Uninstaller)),
            "6" => Some(Message::KeySwitchTab(NavTab::Settings)),
            _ => None,
        },
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowLeft),
            modifiers,
            ..
        }) if modifiers.alt() => Some(Message::KeyZoomOut),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowDown),
            ..
        }) => Some(Message::PaletteMoveSelection(1)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::ArrowUp),
            ..
        }) => Some(Message::PaletteMoveSelection(-1)),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Enter),
            ..
        }) if status == Status::Ignored => Some(Message::KeyConfirm),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::F5),
            ..
        }) if status == Status::Ignored => Some(Message::KeyRefresh),
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Backspace),
            ..
        }) if status == Status::Ignored => Some(Message::KeyZoomOut),
        _ => None,
    }
}

pub fn format_media_label(mt: platform::MediaType) -> &'static str {
    match mt {
        platform::MediaType::Nvme => "NVMe",
        platform::MediaType::Ssd => "SSD",
        platform::MediaType::Hdd => "HDD",
        platform::MediaType::Removable => "USB",
        platform::MediaType::Network => "NET",
        platform::MediaType::Unknown => "DISK",
    }
}

/// Normalizes paths passed via `--scan`, including Windows Explorer context-menu quirks
/// where `"C:\"` expands to `C:"` because `\"` escapes the closing quote in argv parsing.
pub fn normalize_cli_scan_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace('/', "\\");
    if normalized.len() == 2 && normalized.as_bytes()[1] == b':' {
        Some(format!("{normalized}\\"))
    } else {
        Some(normalized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minclean_core::cleaner::{CleanerCategory, SafetyLevel};
    use minclean_core::dedup::{DuplicateFileDto, DuplicateGroupDto};
    use minclean_core::scanner::arena::{ScanMode, FLAG_DIR};

    fn test_app() -> MinCleanApp {
        MinCleanApp::from_settings(
            AppSettings::default(),
            ElevationStatus {
                is_elevated: false,
                can_read_mft: false,
                username: "tester".into(),
            },
            InstallKind::Portable {
                exe_path: std::path::PathBuf::from(r"D:\Tools\MinClean.exe"),
            },
        )
    }

    #[test]
    fn normalizes_explorer_context_menu_scan_paths() {
        assert_eq!(normalize_cli_scan_path(r#"C:""#).as_deref(), Some(r"C:\"));
        assert_eq!(normalize_cli_scan_path("D:").as_deref(), Some(r"D:\"));
        assert_eq!(
            normalize_cli_scan_path(r#""D:\My Projects\App""#).as_deref(),
            Some(r"D:\My Projects\App")
        );
        assert_eq!(normalize_cli_scan_path("   "), None);
    }

    #[test]
    fn c4_checking_recycle_bin_never_escalates_other_cleaner_targets_to_permanent() {
        let mut app = test_app();
        app.cleaner_permanent = false;
        app.cleaner_targets = vec![
            CleanerTargetDto {
                id: "win_recycle_bin".into(),
                category: CleanerCategory::Windows,
                name_vi: "Thùng rác".into(),
                name_en: "Recycle Bin".into(),
                description_vi: String::new(),
                description_en: String::new(),
                size_bytes: 1024,
                file_count: 1,
                paths: vec![],
                safety: SafetyLevel::Caution,
                requires_admin: false,
                access_denied: false,
                default_selected: false,
                is_recycle_bin: true,
            },
            CleanerTargetDto {
                id: "win_user_temp".into(),
                category: CleanerCategory::Windows,
                name_vi: "Temp".into(),
                name_en: "Temp".into(),
                description_vi: String::new(),
                description_en: String::new(),
                size_bytes: 2048,
                file_count: 2,
                paths: vec![r"C:\Temp".into()],
                safety: SafetyLevel::Safe,
                requires_admin: false,
                access_denied: false,
                default_selected: true,
                is_recycle_bin: false,
            },
        ];
        app.cleaner_selected.insert("win_recycle_bin".into());
        app.cleaner_selected.insert("win_user_temp".into());

        let _ = app.update(Message::RequestCleanSystem);
        match app.pending_confirm {
            Some(PendingConfirm::CleanSystem {
                permanent,
                has_recycle_bin,
                bytes,
                ..
            }) => {
                assert!(
                    !permanent,
                    "Recycle Bin must NEVER escalate other targets to Permanent!"
                );
                assert!(has_recycle_bin);
                assert_eq!(bytes, 3072);
            }
            other => panic!("Expected CleanSystem confirm, got {other:?}"),
        }
    }

    #[test]
    fn c3_uninstall_error_code_1603_skips_auto_leftover_selection() {
        let mut app = test_app();
        let dto = InstalledAppDto {
            id: "app1".into(),
            hive: "HKCU".into(),
            registry_path: "HKCU\\Software\\App1".into(),
            display_name: "Demo App".into(),
            publisher: "Demo".into(),
            version: "1.0".into(),
            install_date: "20260101".into(),
            install_location: String::new(),
            display_icon_raw: String::new(),
            uninstall_string: "msiexec /x {1}".into(),
            quiet_uninstall_string: String::new(),
            estimated_size_bytes: 1000,
            is_msi: true,
            is_store_app: false,
            package_full_name: String::new(),
            icon: None,
        };
        app.uninst_busy_id = Some("app1".into());
        let _ = app.update(Message::UninstallExited(dto, Ok(1603)));
        assert!(app.uninst_busy_id.is_none());
        assert!(app.uninst_pending_leftover_app.is_none());
        assert!(app.toast.as_ref().is_some_and(|t| t.is_error));
    }

    #[test]
    fn c3_request_clean_leftovers_opens_confirmation_modal_instead_of_immediate_delete() {
        let mut app = test_app();
        app.leftover_report = Some(LeftoverScanReport {
            app_name: "DemoApp".into(),
            publisher_protected: false,
            items: vec![minclean_core::uninstaller::LeftoverItemDto {
                id: "fs:1".into(),
                kind: minclean_core::uninstaller::LeftoverKind::Folder,
                path: r"C:\Users\tester\AppData\Roaming\DemoApp".into(),
                size_bytes: 4096,
                confidence: minclean_core::uninstaller::LeftoverConfidence::High,
                reason_vi: "t".into(),
                reason_en: "t".into(),
                default_selected: true,
            }],
        });
        app.leftover_selected.insert("fs:1".into());

        let _ = app.update(Message::RequestCleanLeftovers);
        match app.pending_confirm {
            Some(PendingConfirm::CleanLeftovers {
                app_name,
                items,
                bytes,
            }) => {
                assert_eq!(app_name, "DemoApp");
                assert_eq!(items.len(), 1);
                assert_eq!(bytes, 4096);
            }
            other => panic!("Expected CleanLeftovers confirm modal, got {other:?}"),
        }
    }

    #[test]
    fn c5_and_h9_cancel_scan_dedup_and_update_increment_generations_and_ignore_stale() {
        let mut app = test_app();

        // CancelScan increments scan_gen & ignores stale ScanCompleted
        app.scanning = true;
        let stale_scan_gen = app.scan_gen;
        let _ = app.update(Message::CancelScan);
        assert!(!app.scanning);
        assert!(app.scan_gen > stale_scan_gen);
        let dummy_arena = Arc::new(FileArena::with_capacity(
            "C:\\".into(),
            ScanMode::Win32Parallel,
            4,
        ));
        let _ = app.update(Message::ScanCompleted(stale_scan_gen, Ok(dummy_arena)));
        assert!(app.arena.is_none(), "Stale scan result must be ignored!");

        // CancelDedup increments dedup_gen & ignores stale DedupCompleted
        app.dedup_scanning = true;
        let stale_dedup_gen = app.dedup_gen;
        let _ = app.update(Message::CancelDedup);
        assert!(!app.dedup_scanning);
        assert!(app.dedup_gen > stale_dedup_gen);
        let _ = app.update(Message::DedupCompleted(
            stale_dedup_gen,
            Ok(DedupResultDto {
                elapsed_ms: 1,
                files_scanned: 1,
                size_candidates: 0,
                prehash_candidates: 0,
                total_wasted_bytes: 0,
                groups: vec![],
            }),
        ));
        assert!(
            app.dedup_result.is_none(),
            "Stale dedup result must be ignored!"
        );

        // CancelUpdateDownload increments update_gen & prevents stale verified path from applying
        app.update_downloading = true;
        let stale_upd_gen = app.update_gen;
        let _ = app.update(Message::CancelUpdateDownload);
        assert!(!app.update_downloading);
        assert!(app.update_gen > stale_upd_gen);
        let _ = app.update(Message::UpdateDownloadFinished(
            stale_upd_gen,
            Err("stale error".into()),
        ));
        assert!(
            app.update_error.is_none(),
            "Stale update result must be ignored!"
        );
    }

    #[test]
    fn h16_dedup_selection_pairs_same_volume_kept_and_guards_last_keep() {
        let mut app = test_app();
        app.dedup_result = Some(DedupResultDto {
            elapsed_ms: 10,
            files_scanned: 3,
            size_candidates: 3,
            prehash_candidates: 3,
            total_wasted_bytes: 2048,
            groups: vec![DuplicateGroupDto {
                hash: "abcdef1234567890".into(),
                file_size: 1024,
                wasted_bytes: 2048,
                files: vec![
                    DuplicateFileDto {
                        path: r"C:\a.bin".into(),
                        name: "a.bin".into(),
                        dir: r"C:\".into(),
                        modified_ts: 100,
                        volume_letter: "C:".into(),
                    },
                    DuplicateFileDto {
                        path: r"D:\b1.bin".into(),
                        name: "b1.bin".into(),
                        dir: r"D:\".into(),
                        modified_ts: 200,
                        volume_letter: "D:".into(),
                    },
                    DuplicateFileDto {
                        path: r"D:\b2.bin".into(),
                        name: "b2.bin".into(),
                        dir: r"D:\".into(),
                        modified_ts: 150,
                        volume_letter: "D:".into(),
                    },
                ],
            }],
        });

        // Keep BOTH C:\a.bin and D:\b1.bin; remove ONLY D:\b2.bin -> must hardlink D:\b2.bin to D:\b1.bin!
        app.dedup_remove_set.insert(r"D:\b2.bin".into());
        let (paths, trash_bytes, pairs, hl_bytes) = app.compute_dedup_selection();
        assert_eq!(paths, vec![r"D:\b2.bin"]);
        assert_eq!(trash_bytes, 1024);
        assert_eq!(
            pairs,
            vec![(r"D:\b1.bin".to_string(), r"D:\b2.bin".to_string())]
        );
        assert_eq!(hl_bytes, 1024);

        // Removing D:\b1.bin succeeds (C:\a.bin still kept), then trying to remove C:\a.bin MUST be blocked!
        let _ = app.update(Message::ToggleDedupRemove(
            "abcdef1234567890".into(),
            r"D:\b1.bin".into(),
        ));
        assert!(app.dedup_remove_set.contains(r"D:\b1.bin"));
        let _ = app.update(Message::ToggleDedupRemove(
            "abcdef1234567890".into(),
            r"C:\a.bin".into(),
        ));
        assert!(
            !app.dedup_remove_set.contains(r"C:\a.bin"),
            "Last KEEP copy must be protected!"
        );
    }

    #[test]
    fn h15_modal_shortcuts_blocked_and_palette_filters_commands() {
        let mut app = test_app();
        app.active_tab = NavTab::Analyzer;
        app.pending_confirm = Some(PendingConfirm::ClearAuditLog);
        assert!(app.has_blocking_modal());

        // Ctrl+2 tab switch must be blocked while Confirm modal is open
        let _ = app.update(Message::KeySwitchTab(NavTab::Cleaner));
        assert_eq!(app.active_tab, NavTab::Analyzer);

        // Esc closes Confirm modal
        let _ = app.update(Message::KeyEscape);
        assert!(app.pending_confirm.is_none());

        // Palette search narrows commands & navigation wraps cleanly
        app.palette_open = true;
        let _ = app.update(Message::PaletteQueryChanged("BLAKE3".into()));
        let matches = app.filtered_palette_commands();
        assert!(!matches.is_empty());
        assert!(matches
            .iter()
            .any(|c| matches!(c.message, Message::SetTab(NavTab::Dedup))));

        let _ = app.update(Message::PaletteExecuteSelected);
        assert!(!app.palette_open);
        assert_eq!(app.active_tab, NavTab::Dedup);
    }

    #[test]
    fn analyzer_largest_files_sort_toggle_and_batch_selection_work() {
        let mut app = test_app();
        let mut ar = FileArena::with_capacity("D:\\".into(), ScanMode::NtfsMft, 16);
        let dir = ar.add_node(0, "Work", FLAG_DIR, 0, 0, 100, 1);
        let f_big = ar.add_node(dir, "huge.iso", 0, 10_000, 10_000, 100, 1);
        let f_sm = ar.add_node(0, "small.txt", 0, 500, 500, 100, 1);
        ar.finalize(2);
        let ar = Arc::new(ar);
        app.arena = Some(ar.clone());

        // Default Folders view sorted descending by Size -> Work first
        let rows = app.analyzer_visible_rows(&ar, 0);
        assert_eq!(rows[0].1, dir);

        // Toggle sort direction to Asc -> small.txt first
        let _ = app.update(Message::SetAnalyzerSort(AnalyzerSort::Size));
        assert_eq!(app.analyzer_sort_dir, SortDir::Asc);
        let rows_asc = app.analyzer_visible_rows(&ar, 0);
        assert_eq!(rows_asc[0].1, f_sm);

        // Switch to LargestFiles -> huge.iso & small.txt
        let _ = app.update(Message::SetAnalyzerSort(AnalyzerSort::Size)); // back to Desc
        let _ = app.update(Message::SetAnalyzerViewMode(AnalyzerViewMode::LargestFiles));
        let top = app.analyzer_visible_rows(&ar, 0);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].1, f_big);

        // Multi-select batch delete opens DeleteAnalyzerBatch confirm modal
        let _ = app.update(Message::ToggleAnalyzerSelect(f_big));
        let _ = app.update(Message::ToggleAnalyzerSelect(f_sm));
        let _ = app.update(Message::RequestDeleteAnalyzerBatch(false));
        match app.pending_confirm {
            Some(PendingConfirm::DeleteAnalyzerBatch {
                nodes,
                bytes,
                permanent,
            }) => {
                assert_eq!(nodes.len(), 2);
                assert_eq!(bytes, 10_500);
                assert!(!permanent);
            }
            other => panic!("Expected DeleteAnalyzerBatch confirm, got {other:?}"),
        }
    }
}
