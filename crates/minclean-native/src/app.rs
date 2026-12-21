use crate::i18n::{format_bytes, format_duration, Lang};
use crate::icons;
use crate::theme::{
    self, DISPLAY_SEMIBOLD, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::views;
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::border;
use iced::event::{self, Event, Status};
use iced::keyboard::{self, key::Named, Key};
use iced::mouse;
use iced::widget::{
    button, column, container, image, mouse_area, opaque, row, scrollable, slider, space, stack,
    text, tooltip,
};
use iced::{
    window, Alignment, Background, Border, Color, Element, Length, Padding, Point, Size,
    Subscription, Task, Theme,
};
use minclean_core::audit::{self, AuditEntry};
use minclean_core::cleaner::{
    self, CleanOutcome, CleanerTargetDto, DeleteMode, DevArtifactDto, GlobalDevCacheDto,
};
use minclean_core::dedup::{self, DedupProgress, DedupResultDto};
use minclean_core::platform::{self, DriveInfo, ElevationStatus};
use minclean_core::scanner::arena::FileArena;
use minclean_core::scanner::{self, ScanProgress};
use minclean_core::settings::{self, AppSettings};
use minclean_core::uninstaller::{
    self, InstalledAppDto, LeftoverScanReport, RegBackupInfo,
};
use minclean_core::updater::{self, InstallKind, UpdateDownloadProgress, UpdateInfo};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::dock::{
    bottom_action_dock, left_floating_dock, spatial_shell, DockItem, FloatingDockState,
    SpatialShellProps,
};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, ghost_btn_style, header_pill_style, topbar_style,
};
use minstudio_ui::widgets::{h_divider, keycap, v_divider};
use minstudio_ui::{
    apply_window_backdrop_with_blur, AppId, BackdropBlurMode, BackdropStatus, GlassSettings,
    StudioTheme, ThemeMode, DOCK_METRICS,
};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Analyzer,
    Cleaner,
    Dev,
    Dedup,
    Uninstaller,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VizMode {
    Sunburst,
    Treemap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyzerSort {
    Size,
    Name,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevSubTab {
    Projects,
    GlobalCaches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepPolicy {
    Newest,
    Oldest,
    Shortest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstSort {
    Size,
    Name,
    Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstFilter {
    All,
    Win32,
    Store,
}

#[derive(Clone)]
pub struct InstalledAppItem {
    pub app: InstalledAppDto,
    pub icon_handle: Option<image::Handle>,
}

#[derive(Debug, Clone)]
pub enum PendingConfirm {
    DeleteAnalyzerNode {
        node_id: u32,
        name: String,
        path: String,
        bytes: u64,
        permanent: bool,
    },
    CleanSystem {
        ids: Vec<String>,
        bytes: u64,
        permanent: bool,
    },
    CleanDev {
        paths: Vec<String>,
        bytes: u64,
        contents_only: bool,
        permanent: bool,
    },
    DedupTrash {
        paths: Vec<String>,
        bytes: u64,
        permanent: bool,
    },
    DedupHardlink {
        pairs: Vec<(String, String)>,
        bytes: u64,
    },
    ClearAuditLog,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub seq: u64,
    pub is_error: bool,
    pub is_warning: bool,
    pub message: String,
}

#[derive(Clone)]
pub enum Message {
    // Window chrome, VisionOS Glass & keyboard
    TitleBarPress,
    ResizeWindow(window::Direction),
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
    BackdropUpdated(BackdropStatus),
    NoOp,
    ToggleThemeMode,
    SetThemeMode(ThemeMode),
    DockHover(bool),
    ToggleDockPin,
    ToggleGlassSettings,
    SetGlassPreset(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBlurMode(BackdropBlurMode),
    PersistSettings,
    TogglePalette,
    CursorMoved(Point),
    CursorLeft,
    WindowResized(Size),
    Tick(f32),
    KeyEscape,
    KeyZoomOut,
    KeyRefresh,

    // Navigation & global
    SetTab(NavTab),
    SetLang(Lang),
    ToggleLang,
    TriggerElevate,
    DrivesLoaded(Vec<DriveInfo>),
    DismissToast,
    DismissToastIf(u64),
    OpenInExplorer(String),
    OpenInTerminal(String),
    CopyPath(String),

    // Analyzer
    StartScan(String),
    RescanCurrent,
    PickScanFolder,
    ScanFolderPicked(Option<String>),
    CancelScan,
    ScanCompleted(u64, Result<Arc<FileArena>, String>),
    SetVizMode(VizMode),
    ToggleUseLogical,
    SetAnalyzerSort(AnalyzerSort),
    LoadMoreAnalyzer,
    NavigateNode(u32),
    ZoomOut,
    AnalyzerFilterChanged(String),
    VizHover(Option<u32>),
    SunburstEvent(SunburstEvent),
    TreemapEvent(TreemapEvent),
    OpenNodeContext(u32),
    CloseNodeContext,
    RequestDeleteNode(u32, bool),
    JumpQuickClean,

    // Cleaner
    ScanSystemJunk,
    SystemJunkLoaded(Vec<CleanerTargetDto>),
    ToggleCleanerTarget(String),
    ToggleSelectAllCleaner,
    ToggleCleanerPermanent,
    PreviewCleanSystem,
    CleanerPreviewReady(CleanOutcome),
    RequestCleanSystem,

    // Dev Hygiene
    SetDevSubTab(DevSubTab),
    PickDevRoot,
    DevRootPicked(Option<String>),
    RemoveDevRoot(String),
    ScanDevProjects(bool),
    DevProjectsLoaded(Result<Vec<DevArtifactDto>, String>),
    DevGlobalCachesLoaded(Vec<GlobalDevCacheDto>),
    SetDevStaleDays(u64),
    ToggleDevPermanent,
    ToggleDevSelect(String),
    ToggleSelectAllDev,
    RequestCleanDev,

    // BLAKE3 Dedup
    PickDedupRoot,
    DedupRootPicked(Option<String>),
    RemoveDedupRoot(String),
    SetDedupMinKb(u64),
    ToggleDedupPermanent,
    StartDedup,
    CancelDedup,
    DedupCompleted(u64, Result<DedupResultDto, String>),
    SetDedupPolicy(KeepPolicy),
    ToggleDedupRemove(String, String), // (group_hash, file_path)
    LoadMoreDedup,
    RequestDedupTrash,
    RequestDedupHardlink,

    // Deep Uninstaller
    RefreshInstalledApps,
    InstalledAppsLoaded(Vec<InstalledAppDto>),
    UninstSearchChanged(String),
    SetUninstSort(UninstSort),
    SetUninstFilter(UninstFilter),
    LaunchAppUninstall(InstalledAppDto),
    UninstallExited(InstalledAppDto, Result<i32, String>),
    ScanAppLeftovers(InstalledAppDto, bool),
    LeftoversLoaded(LeftoverScanReport),
    ToggleLeftoverSelect(String),
    ToggleSelectAllLeftovers,
    CloseLeftoverModal,
    ExecuteLeftoverClean,

    // Confirm Modal Execution
    CancelConfirm,
    ConfirmExecute,
    ActionCompleted {
        module: String,
        deleted_node_id: Option<u32>,
        result: Result<CleanOutcome, String>,
    },

    // Settings & Audit
    RestoreRegBackup(String),
    OpenBackupFolder,
    RequestClearAuditLog,
    PickExclusionFolder,
    ExclusionFolderPicked(Option<String>),
    RemoveExclusionFolder(String),

    // Auto-Updater (Ed25519 + BLAKE3 + Smart Hybrid)
    ToggleAutoCheckUpdates,
    ClearSkippedVersion,
    CheckForUpdates(bool), // true = manual user check, false = silent startup check
    UpdateCheckFinished {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    OpenUpdateModal,
    CloseUpdateModal,
    SkipAvailableVersion,
    OpenReleaseUrl(String),
    StartUpdateDownload,
    CancelUpdateDownload,
    UpdateDownloadFinished(Result<std::path::PathBuf, String>),
}

pub struct MinCleanApp {
    pub lang: Lang,
    pub active_tab: NavTab,
    pub elevation: ElevationStatus,
    pub drives: Vec<DriveInfo>,
    pub drives_loading: bool,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
    pub pending_confirm: Option<PendingConfirm>,
    pub busy_modal: bool,
    pub busy_label: String,
    last_title_click: Option<Instant>,

    // MinDesign v3.1 VisionOS Theme, DWM Backdrop, Glass Clarity & Floating Dock
    pub theme_mode: ThemeMode,
    pub backdrop: BackdropStatus,
    pub glass: GlassSettings,
    pub dock: FloatingDockState,
    pub glass_settings_open: bool,
    pub palette_open: bool,
    phase: f32,
    cursor_norm: [f32; 2],
    window_size: Size,

    // Analyzer
    pub arena: Option<Arc<FileArena>>,
    pub current_node_id: u32,
    pub hovered_node_id: Option<u32>,
    pub context_node_id: Option<u32>,
    pub viz_mode: VizMode,
    pub use_logical: bool,
    pub analyzer_sort: AnalyzerSort,
    pub analyzer_limit: usize,
    pub analyzer_filter: String,
    pub scanning: bool,
    pub scan_gen: u64,
    pub scan_target: Option<String>,
    pub scan_cancel: Arc<AtomicBool>,
    pub scan_progress_shared: Arc<Mutex<Option<ScanProgress>>>,
    pub scan_progress: Option<ScanProgress>,

    // Cleaner
    pub cleaner_targets: Vec<CleanerTargetDto>,
    pub cleaner_selected: HashSet<String>,
    pub cleaner_scanning: bool,
    pub cleaner_permanent: bool,

    // Dev Hygiene
    pub dev_subtab: DevSubTab,
    pub dev_roots: Vec<String>,
    pub dev_artifacts: Vec<DevArtifactDto>,
    pub dev_global_caches: Vec<GlobalDevCacheDto>,
    pub dev_selected: HashSet<String>,
    pub dev_stale_days: u64,
    pub dev_permanent: bool,
    pub dev_last_from_mft: bool,
    pub dev_scanning: bool,

    // BLAKE3 Dedup
    pub dedup_roots: Vec<String>,
    pub dedup_min_kb: u64,
    pub dedup_permanent: bool,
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
    pub uninst_search: String,
    pub uninst_sort: UninstSort,
    pub uninst_filter: UninstFilter,
    pub leftover_report: Option<LeftoverScanReport>,
    pub leftover_selected: HashSet<String>,

    // Settings & Audit
    pub custom_exclusions: Vec<String>,
    pub audit_entries: Vec<AuditEntry>,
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
    pub update_cancel: Arc<AtomicBool>,
    pub update_progress_shared: Arc<Mutex<Option<UpdateDownloadProgress>>>,
    pub update_progress: Option<UpdateDownloadProgress>,
    pub update_error: Option<String>,
}

impl MinCleanApp {
    pub fn boot() -> (Self, Task<Message>) {
        let elevation = platform::get_elevation_status();
        let saved = settings::load_settings();
        let audit_entries = audit::read_audit_history();
        let reg_backups = uninstaller::list_reg_backups();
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

        let mut app = Self {
            lang: Lang::from_code(&saved.lang),
            active_tab: NavTab::Analyzer,
            elevation,
            drives: Vec::new(),
            drives_loading: true,
            toast: None,
            toast_seq: 0,
            pending_confirm: None,
            busy_modal: false,
            busy_label: String::new(),
            last_title_click: None,

            theme_mode: initial_mode,
            backdrop: BackdropStatus::Disabled,
            glass: initial_glass,
            dock: initial_dock,
            glass_settings_open: false,
            palette_open: false,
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
            use_logical: saved.use_logical,
            analyzer_sort: AnalyzerSort::Size,
            analyzer_limit: 120,
            analyzer_filter: String::new(),
            scanning: false,
            scan_gen: 0,
            scan_target: None,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_progress_shared: Arc::new(Mutex::new(None)),
            scan_progress: None,

            cleaner_targets: Vec::new(),
            cleaner_selected: HashSet::new(),
            cleaner_scanning: true,
            cleaner_permanent: saved.cleaner_permanent,

            dev_subtab: DevSubTab::Projects,
            dev_roots: saved.dev_roots,
            dev_artifacts: Vec::new(),
            dev_global_caches: Vec::new(),
            dev_selected: HashSet::new(),
            dev_stale_days: 0,
            dev_permanent: saved.dev_permanent,
            dev_last_from_mft: false,
            dev_scanning: false,

            dedup_roots: saved.dedup_roots,
            dedup_min_kb: saved.dedup_min_kb.max(10),
            dedup_permanent: false,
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
            uninst_search: String::new(),
            uninst_sort: UninstSort::Size,
            uninst_filter: UninstFilter::All,
            leftover_report: None,
            leftover_selected: HashSet::new(),

            custom_exclusions: saved.custom_exclusions,
            audit_entries,
            reg_backups,

            install_kind,
            auto_check_updates: saved.auto_check_updates,
            last_update_check_ts: saved.last_update_check_ts,
            skipped_version: saved.skipped_version,
            update_checking: false,
            update_available: None,
            update_modal_open: false,
            update_downloading: false,
            update_cancel: Arc::new(AtomicBool::new(false)),
            update_progress_shared: Arc::new(Mutex::new(None)),
            update_progress: None,
            update_error: None,
        };

        let backdrop_task = apply_window_backdrop_with_blur(
            initial_mode,
            initial_glass.blur_mode,
            Message::BackdropUpdated,
        );
        let drives_task = Task::perform(
            async {
                tokio::task::spawn_blocking(platform::list_drives)
                    .await
                    .unwrap_or_default()
            },
            Message::DrivesLoaded,
        );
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

        // Clean up any leftover `MinClean.exe.old` from a Portable update & stale staged files
        let cleanup_old_task = Task::perform(
            async {
                let _ = tokio::task::spawn_blocking(updater::cleanup_stale_update_artifacts).await;
            },
            |_| Message::NoOp,
        );

        let mut boot_tasks = vec![
            backdrop_task,
            drives_task,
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

    pub fn current_theme(&self) -> StudioTheme {
        StudioTheme::with_glass(
            AppId::MinClean,
            self.theme_mode,
            None,
            self.backdrop,
            self.glass,
        )
    }

    fn persist_settings(&self) {
        let s = AppSettings {
            lang: self.lang.as_setting().to_string(),
            dev_roots: self.dev_roots.clone(),
            dedup_roots: self.dedup_roots.clone(),
            dedup_min_kb: self.dedup_min_kb,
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
            backdrop_frost_pct: (self.glass.backdrop_frost * 100.0).round().clamp(0.0, 100.0) as u8,
            menu_expanded_frost_pct: (self.glass.menu_expanded_frost * 100.0)
                .round()
                .clamp(65.0, 98.0) as u8,
            dock_pinned: self.dock.pinned,
        };
        let _ = settings::save_settings(&s);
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

        let needs_progress = self.scanning || self.dedup_scanning || self.update_downloading;
        let timer = if self.dock.is_animating() {
            iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick(0.016))
        } else if !is_lite {
            iced::time::every(Duration::from_millis(33)).map(|_| Message::Tick(0.033))
        } else if needs_progress {
            iced::time::every(Duration::from_millis(65)).map(|_| Message::Tick(0.065))
        } else {
            Subscription::none()
        };

        Subscription::batch([events, timer])
    }

    fn push_toast(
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

    fn apply_dedup_policy(&mut self) {
        let Some(ref res) = self.dedup_result else {
            return;
        };
        let mut next = HashSet::new();
        for g in &res.groups {
            if g.files.len() < 2 {
                continue;
            }
            let mut keep_idx = 0usize;
            for i in 1..g.files.len() {
                let cur = &g.files[i];
                let best = &g.files[keep_idx];
                let better = match self.dedup_policy {
                    KeepPolicy::Newest => cur.modified_ts > best.modified_ts,
                    KeepPolicy::Oldest => cur.modified_ts < best.modified_ts,
                    KeepPolicy::Shortest => cur.path.len() < best.path.len(),
                };
                if better {
                    keep_idx = i;
                }
            }
            for (i, f) in g.files.iter().enumerate() {
                if i != keep_idx {
                    next.insert(f.path.clone());
                }
            }
        }
        self.dedup_remove_set = next;
    }

    /// Returns `(trash_paths, trash_bytes, hardlink_pairs, hardlink_bytes)` accurately separating
    /// same-volume hardlinkable bytes from total removable bytes!
    pub fn compute_dedup_selection(&self) -> (Vec<String>, u64, Vec<(String, String)>, u64) {
        let Some(ref res) = self.dedup_result else {
            return (Vec::new(), 0, Vec::new(), 0);
        };
        let mut paths = Vec::new();
        let mut trash_bytes = 0u64;
        let mut pairs = Vec::new();
        let mut hardlink_bytes = 0u64;

        for g in &res.groups {
            let Some(kept) = g
                .files
                .iter()
                .find(|f| !self.dedup_remove_set.contains(&f.path))
            else {
                continue;
            };
            for f in &g.files {
                if self.dedup_remove_set.contains(&f.path) {
                    paths.push(f.path.clone());
                    trash_bytes = trash_bytes.saturating_add(g.file_size);
                    if !f.volume_letter.is_empty() && f.volume_letter == kept.volume_letter {
                        pairs.push((kept.path.clone(), f.path.clone()));
                        hardlink_bytes = hardlink_bytes.saturating_add(g.file_size);
                    }
                }
            }
        }
        (paths, trash_bytes, pairs, hardlink_bytes)
    }

    fn refresh_drives_task() -> Task<Message> {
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
                        return window::latest().and_then(window::toggle_maximize);
                    }
                }
                self.last_title_click = Some(now);
                window::latest().and_then(window::drag)
            }
            Message::ResizeWindow(dir) => {
                window::latest().and_then(move |id| window::drag_resize(id, dir))
            }
            Message::MinimizeWindow => window::latest().and_then(|id| window::minimize(id, true)),
            Message::ToggleMaximizeWindow => window::latest().and_then(window::toggle_maximize),
            Message::CloseWindow => {
                self.persist_settings();
                window::latest().and_then(window::close)
            }
            Message::BackdropUpdated(status) => {
                self.backdrop = status;
                Task::none()
            }
            Message::NoOp => Task::none(),
            Message::ToggleThemeMode => {
                self.theme_mode = self.theme_mode.next();
                self.persist_settings();
                apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                )
            }
            Message::SetThemeMode(mode) => {
                self.theme_mode = mode;
                self.persist_settings();
                apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                )
            }
            Message::DockHover(hovered) => {
                self.dock.set_hovered(hovered);
                Task::none()
            }
            Message::ToggleDockPin => {
                self.dock.toggle_pin();
                self.persist_settings();
                Task::none()
            }
            Message::ToggleGlassSettings => {
                // Appearance & Glass Effects live inside Settings tab
                self.glass_settings_open = false;
                self.palette_open = false;
                self.active_tab = NavTab::Settings;
                Task::none()
            }
            Message::SetGlassPreset(preset) => {
                self.glass = preset;
                self.persist_settings();
                apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                )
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
                self.persist_settings();
                apply_window_backdrop_with_blur(
                    self.theme_mode,
                    self.glass.blur_mode,
                    Message::BackdropUpdated,
                )
            }
            Message::PersistSettings => {
                self.persist_settings();
                Task::none()
            }
            Message::TogglePalette => {
                if self.busy_modal {
                    return Task::none();
                }
                self.palette_open = !self.palette_open;
                if self.palette_open {
                    self.glass_settings_open = false;
                }
                Task::none()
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
                Task::none()
            }
            Message::Tick(dt) => {
                self.dock.tick(dt);
                if !self.theme_mode.is_lite() {
                    self.phase += dt;
                }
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
                if self.palette_open {
                    self.palette_open = false;
                } else if self.glass_settings_open {
                    self.glass_settings_open = false;
                } else if self.update_modal_open && !self.update_downloading {
                    self.update_modal_open = false;
                } else if self.pending_confirm.is_some() {
                    self.pending_confirm = None;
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
            Message::KeyZoomOut => {
                if self.active_tab == NavTab::Analyzer
                    && self.pending_confirm.is_none()
                    && self.context_node_id.is_none()
                {
                    return self.update(Message::ZoomOut);
                }
                Task::none()
            }
            Message::KeyRefresh => match self.active_tab {
                NavTab::Analyzer if !self.scanning => self.update(Message::RescanCurrent),
                NavTab::Cleaner if !self.cleaner_scanning => self.update(Message::ScanSystemJunk),
                NavTab::Uninstaller if !self.uninst_loading => {
                    self.update(Message::RefreshInstalledApps)
                }
                _ => Task::none(),
            },

            // === GLOBAL NAVIGATION ===
            Message::SetTab(tab) => {
                self.active_tab = tab;
                self.context_node_id = None;
                self.palette_open = false;
                self.glass_settings_open = false;
                match tab {
                    NavTab::Uninstaller if self.installed_apps.is_empty() && !self.uninst_loading => {
                        return self.update(Message::RefreshInstalledApps);
                    }
                    NavTab::Settings => {
                        self.audit_entries = audit::read_audit_history();
                        self.reg_backups = uninstaller::list_reg_backups();
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::SetLang(lang) => {
                self.lang = lang;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleLang => {
                self.lang = self.lang.toggle();
                self.persist_settings();
                Task::none()
            }
            Message::TriggerElevate => {
                self.persist_settings();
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

            // === ANALYZER ===
            Message::StartScan(path) => {
                // Cancel any prior in-flight scan cleanly with its own dedicated AtomicBool
                self.scan_cancel.store(true, Ordering::SeqCst);
                self.scan_gen = self.scan_gen.saturating_add(1);
                let gen = self.scan_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.scan_cancel = cancel.clone();

                self.active_tab = NavTab::Analyzer;
                self.scanning = true;
                self.scan_target = Some(path.clone());
                self.arena = None;
                self.current_node_id = 0;
                self.hovered_node_id = None;
                self.context_node_id = None;
                self.scan_progress = None;
                self.analyzer_limit = 120;
                if let Ok(mut g) = self.scan_progress_shared.lock() {
                    *g = None;
                }

                let prog_shared = self.scan_progress_shared.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            scanner::scan_target(&path, &cancel, |p| {
                                if let Ok(mut g) = prog_shared.lock() {
                                    *g = Some(p);
                                }
                            })
                            .map(Arc::new)
                        })
                        .await
                        .map_err(|e| format!("Scan panicked: {e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::ScanCompleted(g, r),
                )
            }
            Message::RescanCurrent => {
                if let Some(ref ar) = self.arena {
                    let root = ar.full_path(0);
                    return self.update(Message::StartScan(root));
                }
                Self::refresh_drives_task()
            }
            Message::PickScanFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::ScanFolderPicked,
            ),
            Message::ScanFolderPicked(Some(folder)) => self.update(Message::StartScan(folder)),
            Message::ScanFolderPicked(None) => Task::none(),
            Message::CancelScan => {
                self.scan_cancel.store(true, Ordering::SeqCst);
                self.scanning = false;
                Task::none()
            }
            Message::ScanCompleted(gen, res) => {
                // Ignore stale results from cancelled/superseded scans!
                if gen != self.scan_gen {
                    return Task::none();
                }
                self.scanning = false;
                match res {
                    Ok(ar) => {
                        let size_shown = ar.nodes[0].effective_size(self.use_logical);
                        let fallback_note = if let Some(ref reason) = ar.fallback_reason {
                            format!(
                                " ({}: {})",
                                self.lang.t("Chuyển Win32 do MFT", "Fallback Win32"),
                                reason
                            )
                        } else {
                            String::new()
                        };
                        let is_warn = ar.fallback_reason.is_some();
                        let msg = format!(
                            "{} {} · {}{fallback_note}",
                            self.lang.t("Quét hoàn tất trong", "Scan completed in"),
                            format_duration(ar.elapsed_ms),
                            format_bytes(size_shown)
                        );
                        self.arena = Some(ar);
                        self.current_node_id = 0;
                        self.analyzer_limit = 120;
                        self.analyzer_filter.clear();
                        self.push_toast(false, is_warn, msg)
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            return self.push_toast(true, false, e);
                        }
                        Task::none()
                    }
                }
            }
            Message::SetVizMode(mode) => {
                self.viz_mode = mode;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleUseLogical => {
                self.use_logical = !self.use_logical;
                self.persist_settings();
                Task::none()
            }
            Message::SetAnalyzerSort(sort) => {
                self.analyzer_sort = sort;
                Task::none()
            }
            Message::LoadMoreAnalyzer => {
                self.analyzer_limit = self.analyzer_limit.saturating_add(120);
                Task::none()
            }
            Message::NavigateNode(nid) => {
                if self
                    .arena
                    .as_ref()
                    .is_some_and(|ar| (nid as usize) < ar.nodes.len())
                {
                    self.current_node_id = nid;
                    self.analyzer_limit = 120;
                    self.hovered_node_id = None;
                    self.context_node_id = None;
                }
                Task::none()
            }
            Message::ZoomOut => {
                if let Some(ref ar) = self.arena {
                    if let Some(node) = ar.nodes.get(self.current_node_id as usize) {
                        if node.parent != u32::MAX && (node.parent as usize) < ar.nodes.len() {
                            self.current_node_id = node.parent;
                            self.analyzer_limit = 120;
                            self.hovered_node_id = None;
                        }
                    }
                }
                Task::none()
            }
            Message::AnalyzerFilterChanged(s) => {
                self.analyzer_filter = s;
                self.analyzer_limit = 120;
                Task::none()
            }
            Message::VizHover(id) => {
                self.hovered_node_id = id;
                Task::none()
            }
            Message::SunburstEvent(ev) => match ev {
                SunburstEvent::Hover(id) => {
                    self.hovered_node_id = id;
                    Task::none()
                }
                SunburstEvent::ClickFolder(id) => self.update(Message::NavigateNode(id)),
                SunburstEvent::ClickFile(id) | SunburstEvent::RightClick(id) => {
                    self.context_node_id = Some(id);
                    Task::none()
                }
                SunburstEvent::ClickCenterUp => self.update(Message::ZoomOut),
            },
            Message::TreemapEvent(ev) => match ev {
                TreemapEvent::Hover(id) => {
                    self.hovered_node_id = id;
                    Task::none()
                }
                TreemapEvent::ClickFolder(id) => self.update(Message::NavigateNode(id)),
                TreemapEvent::ClickFile(id) | TreemapEvent::RightClick(id) => {
                    self.context_node_id = Some(id);
                    Task::none()
                }
            },
            Message::OpenNodeContext(id) => {
                if self
                    .arena
                    .as_ref()
                    .is_some_and(|ar| (id as usize) < ar.nodes.len())
                {
                    self.context_node_id = Some(id);
                }
                Task::none()
            }
            Message::CloseNodeContext => {
                self.context_node_id = None;
                Task::none()
            }
            Message::RequestDeleteNode(nid, permanent) => {
                self.context_node_id = None;
                if let Some(ref ar) = self.arena {
                    if let Some(n) = ar.nodes.get(nid as usize) {
                        self.pending_confirm = Some(PendingConfirm::DeleteAnalyzerNode {
                            node_id: nid,
                            name: ar.node_name(nid).to_string(),
                            path: ar.full_path(nid),
                            bytes: n.effective_size(self.use_logical),
                            permanent,
                        });
                    }
                }
                Task::none()
            }
            Message::JumpQuickClean => {
                self.active_tab = NavTab::Cleaner;
                if self.cleaner_targets.is_empty() && !self.cleaner_scanning {
                    return self.update(Message::ScanSystemJunk);
                }
                Task::none()
            }

            // === CLEANER ===
            Message::ScanSystemJunk => {
                self.cleaner_scanning = true;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_system_cleaner_targets)
                            .await
                            .unwrap_or_default()
                    },
                    Message::SystemJunkLoaded,
                )
            }
            Message::SystemJunkLoaded(list) => {
                self.cleaner_scanning = false;
                self.cleaner_selected = list
                    .iter()
                    .filter(|t| t.default_selected)
                    .map(|t| t.id.clone())
                    .collect();
                self.cleaner_targets = list;
                Task::none()
            }
            Message::ToggleCleanerTarget(id) => {
                if !self.cleaner_selected.remove(&id) {
                    self.cleaner_selected.insert(id);
                }
                Task::none()
            }
            Message::ToggleSelectAllCleaner => {
                let selectable: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| t.size_bytes > 0 && !t.access_denied)
                    .map(|t| t.id.clone())
                    .collect();
                if self.cleaner_selected.len() == selectable.len() && !selectable.is_empty() {
                    self.cleaner_selected.clear();
                } else {
                    self.cleaner_selected = selectable.into_iter().collect();
                }
                Task::none()
            }
            Message::ToggleCleanerPermanent => {
                self.cleaner_permanent = !self.cleaner_permanent;
                self.persist_settings();
                Task::none()
            }
            Message::PreviewCleanSystem => {
                let ids: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| self.cleaner_selected.contains(&t.id) && t.size_bytes > 0)
                    .map(|t| t.id.clone())
                    .collect();
                if ids.is_empty() {
                    return Task::none();
                }
                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t("Đang mô phỏng (Dry-Run)...", "Running Dry-Run Preview...")
                    .to_string();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            cleaner::clean_system_targets(&ids, DeleteMode::DryRun)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::CleanerPreviewReady,
                )
            }
            Message::CleanerPreviewReady(out) => {
                self.busy_modal = false;
                let msg = format!(
                    "{}: {} ({} {})",
                    self.lang.t("Xem trước Dry-Run sẽ giải phóng", "Dry-Run Preview would reclaim"),
                    format_bytes(out.bytes_reclaimed),
                    out.items_removed,
                    self.lang.t("mục", "items")
                );
                self.push_toast(false, false, msg)
            }
            Message::RequestCleanSystem => {
                let ids: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| self.cleaner_selected.contains(&t.id) && t.size_bytes > 0)
                    .map(|t| t.id.clone())
                    .collect();
                let bytes: u64 = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| self.cleaner_selected.contains(&t.id))
                    .map(|t| t.size_bytes)
                    .sum();
                if !ids.is_empty() {
                    let any_recycle_bin = ids.iter().any(|i| i == "win_recycle_bin");
                    self.pending_confirm = Some(PendingConfirm::CleanSystem {
                        ids,
                        bytes,
                        permanent: self.cleaner_permanent || any_recycle_bin,
                    });
                }
                Task::none()
            }

            // === DEV HYGIENE ===
            Message::SetDevSubTab(st) => {
                self.dev_subtab = st;
                self.dev_selected.clear();
                Task::none()
            }
            Message::PickDevRoot => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::DevRootPicked,
            ),
            Message::DevRootPicked(Some(s)) => {
                if !self.dev_roots.contains(&s) {
                    self.dev_roots.push(s);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::DevRootPicked(None) => Task::none(),
            Message::RemoveDevRoot(r) => {
                self.dev_roots.retain(|x| x != &r);
                self.persist_settings();
                Task::none()
            }
            Message::ScanDevProjects(use_mft) => {
                if !use_mft && self.dev_roots.is_empty() {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Hãy thêm ít nhất một thư mục mã nguồn hoặc quét tức thì từ MFT",
                            "Add at least one workspace folder or use Instant Scan from MFT",
                        ),
                    );
                }
                self.dev_scanning = true;
                self.dev_last_from_mft = use_mft;
                self.dev_selected.clear();
                let arena_opt = self.arena.clone();
                let roots = self.dev_roots.clone();
                let no_mft_err = self
                    .lang
                    .t("Chưa quét ổ đĩa MFT", "No scanned MFT drive arena yet")
                    .to_string();

                let t1 = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            if use_mft {
                                if let Some(ar) = arena_opt {
                                    return Ok(cleaner::scan_dev_artifacts_from_arena(&ar));
                                }
                                return Err(no_mft_err);
                            }
                            Ok(cleaner::scan_dev_artifacts_in_roots(&roots))
                        })
                        .await
                        .map_err(|e| format!("{e}"))?
                    },
                    Message::DevProjectsLoaded,
                );
                let t2 = Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                            .await
                            .unwrap_or_default()
                    },
                    Message::DevGlobalCachesLoaded,
                );
                Task::batch([t1, t2])
            }
            Message::DevProjectsLoaded(res) => {
                self.dev_scanning = false;
                match res {
                    Ok(list) => {
                        self.dev_artifacts = list;
                        Task::none()
                    }
                    Err(e) => self.push_toast(true, false, e),
                }
            }
            Message::DevGlobalCachesLoaded(list) => {
                self.dev_global_caches = list;
                Task::none()
            }
            Message::SetDevStaleDays(d) => {
                self.dev_stale_days = d;
                // Prune any selections that are now hidden by the stale filter (prevents accidental hidden deletes!)
                if d > 0 {
                    let allowed: HashSet<String> = self
                        .dev_artifacts
                        .iter()
                        .filter(|a| crate::i18n::days_since(a.last_touched_ts) >= d)
                        .map(|a| a.artifact_path.clone())
                        .collect();
                    self.dev_selected.retain(|p| allowed.contains(p));
                }
                Task::none()
            }
            Message::ToggleDevPermanent => {
                self.dev_permanent = !self.dev_permanent;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleDevSelect(p) => {
                if !self.dev_selected.remove(&p) {
                    self.dev_selected.insert(p);
                }
                Task::none()
            }
            Message::ToggleSelectAllDev => {
                let all_visible: Vec<String> = match self.dev_subtab {
                    DevSubTab::Projects => self
                        .dev_artifacts
                        .iter()
                        .filter(|a| {
                            self.dev_stale_days == 0
                                || crate::i18n::days_since(a.last_touched_ts)
                                    >= self.dev_stale_days
                        })
                        .map(|a| a.artifact_path.clone())
                        .collect(),
                    DevSubTab::GlobalCaches => self
                        .dev_global_caches
                        .iter()
                        .filter(|c| !c.read_only_info)
                        .map(|c| c.path.clone())
                        .collect(),
                };
                if self.dev_selected.len() == all_visible.len() && !all_visible.is_empty() {
                    self.dev_selected.clear();
                } else {
                    self.dev_selected = all_visible.into_iter().collect();
                }
                Task::none()
            }
            Message::RequestCleanDev => {
                let contents_only = self.dev_subtab == DevSubTab::GlobalCaches;
                let (paths, bytes): (Vec<String>, u64) = if contents_only {
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for c in &self.dev_global_caches {
                        if !c.read_only_info && self.dev_selected.contains(&c.path) {
                            p.push(c.path.clone());
                            b = b.saturating_add(c.size_bytes);
                        }
                    }
                    (p, b)
                } else {
                    // Strictly honor `dev_stale_days` filter so hidden artifacts are NEVER deleted!
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for a in &self.dev_artifacts {
                        let visible = self.dev_stale_days == 0
                            || crate::i18n::days_since(a.last_touched_ts) >= self.dev_stale_days;
                        if visible && self.dev_selected.contains(&a.artifact_path) {
                            p.push(a.artifact_path.clone());
                            b = b.saturating_add(a.size_bytes);
                        }
                    }
                    (p, b)
                };
                if !paths.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::CleanDev {
                        paths,
                        bytes,
                        contents_only,
                        permanent: self.dev_permanent,
                    });
                }
                Task::none()
            }

            // === BLAKE3 DEDUP ===
            Message::PickDedupRoot => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::DedupRootPicked,
            ),
            Message::DedupRootPicked(Some(s)) => {
                if !self.dedup_roots.contains(&s) {
                    self.dedup_roots.push(s);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::DedupRootPicked(None) => Task::none(),
            Message::RemoveDedupRoot(r) => {
                self.dedup_roots.retain(|x| x != &r);
                self.persist_settings();
                Task::none()
            }
            Message::SetDedupMinKb(kb) => {
                self.dedup_min_kb = kb;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleDedupPermanent => {
                self.dedup_permanent = !self.dedup_permanent;
                Task::none()
            }
            Message::StartDedup => {
                if self.dedup_roots.is_empty() {
                    return Task::none();
                }
                self.dedup_cancel.store(true, Ordering::SeqCst);
                self.dedup_gen = self.dedup_gen.saturating_add(1);
                let gen = self.dedup_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.dedup_cancel = cancel.clone();

                self.dedup_scanning = true;
                self.dedup_result = None;
                self.dedup_progress = None;
                self.dedup_limit = 120;
                if let Ok(mut g) = self.dedup_progress_shared.lock() {
                    *g = None;
                }

                let roots = self.dedup_roots.clone();
                let min_bytes = self.dedup_min_kb * 1024;
                let prog_shared = self.dedup_progress_shared.clone();

                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            dedup::scan_duplicates(&roots, min_bytes, &cancel, move |p| {
                                if let Ok(mut g) = prog_shared.lock() {
                                    *g = Some(p);
                                }
                            })
                        })
                        .await
                        .map_err(|e| format!("{e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::DedupCompleted(g, r),
                )
            }
            Message::CancelDedup => {
                self.dedup_cancel.store(true, Ordering::SeqCst);
                self.dedup_scanning = false;
                Task::none()
            }
            Message::DedupCompleted(gen, res) => {
                if gen != self.dedup_gen {
                    return Task::none();
                }
                self.dedup_scanning = false;
                match res {
                    Ok(data) => {
                        self.dedup_result = Some(data);
                        self.apply_dedup_policy();
                        Task::none()
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            return self.push_toast(true, false, e);
                        }
                        Task::none()
                    }
                }
            }
            Message::SetDedupPolicy(p) => {
                self.dedup_policy = p;
                self.apply_dedup_policy();
                Task::none()
            }
            Message::ToggleDedupRemove(group_hash, path) => {
                if self.dedup_remove_set.contains(&path) {
                    self.dedup_remove_set.remove(&path);
                    return Task::none();
                }
                // Guard: NEVER allow marking the LAST remaining `KEEP` copy in a duplicate group as REMOVE!
                let would_empty_group = self.dedup_result.as_ref().is_some_and(|res| {
                    res.groups
                        .iter()
                        .find(|g| g.hash == group_hash)
                        .is_some_and(|g| {
                            let kept_count = g
                                .files
                                .iter()
                                .filter(|f| !self.dedup_remove_set.contains(&f.path))
                                .count();
                            kept_count <= 1
                        })
                });
                if would_empty_group {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Phải giữ lại ít nhất 1 bản gốc (KEEP) trong mỗi nhóm trùng lặp!",
                            "At least 1 original copy (KEEP) must remain in each duplicate group!",
                        ),
                    );
                }
                self.dedup_remove_set.insert(path);
                Task::none()
            }
            Message::LoadMoreDedup => {
                self.dedup_limit = self.dedup_limit.saturating_add(120);
                Task::none()
            }
            Message::RequestDedupTrash => {
                let (paths, bytes, _, _) = self.compute_dedup_selection();
                if !paths.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::DedupTrash {
                        paths,
                        bytes,
                        permanent: self.dedup_permanent,
                    });
                }
                Task::none()
            }
            Message::RequestDedupHardlink => {
                let (_, _, pairs, hl_bytes) = self.compute_dedup_selection();
                if !pairs.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::DedupHardlink {
                        pairs,
                        bytes: hl_bytes,
                    });
                }
                Task::none()
            }

            // === DEEP UNINSTALLER ===
            Message::RefreshInstalledApps => {
                self.uninst_loading = true;
                let arena_opt = self.arena.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            uninstaller::list_installed_apps(arena_opt.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::InstalledAppsLoaded,
                )
            }
            Message::InstalledAppsLoaded(list) => {
                self.uninst_loading = false;
                self.installed_apps = list
                    .into_iter()
                    .map(|app| {
                        let icon_handle = app
                            .icon
                            .as_ref()
                            .map(|ic| image::Handle::from_rgba(ic.width, ic.height, ic.rgba.clone()));
                        InstalledAppItem { app, icon_handle }
                    })
                    .collect();

                // If an uninstall just completed, now scan leftovers against the FRESH app inventory!
                if let Some(target_app) = self.uninst_pending_leftover_app.take() {
                    return self.update(Message::ScanAppLeftovers(target_app, true));
                }
                Task::none()
            }
            Message::UninstSearchChanged(q) => {
                self.uninst_search = q;
                Task::none()
            }
            Message::SetUninstSort(s) => {
                self.uninst_sort = s;
                Task::none()
            }
            Message::SetUninstFilter(f) => {
                self.uninst_filter = f;
                Task::none()
            }
            Message::LaunchAppUninstall(app_dto) => {
                if self.uninst_busy_id.is_some() {
                    return Task::none();
                }
                self.uninst_busy_id = Some(app_dto.id.clone());
                let target = app_dto.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            uninstaller::run_native_uninstaller(&target, false)
                        })
                        .await
                        .map_err(|e| format!("{e}"))
                        .and_then(|x| x);
                        (app_dto, res)
                    },
                    |(a, r)| Message::UninstallExited(a, r),
                )
            }
            Message::UninstallExited(app_dto, res) => {
                self.uninst_busy_id = None;
                match res {
                    Err(e) => self.push_toast(true, false, e),
                    Ok(code) if uninstaller::is_uninstall_cancelled_code(code) => {
                        self.push_toast(
                            false,
                            true,
                            self.lang.t(
                                "Trình gỡ cài đặt đã bị hủy bởi người dùng.",
                                "Uninstaller was cancelled by the user.",
                            ),
                        )
                    }
                    Ok(_) => {
                        // Refresh inventory FIRST, then automatically scan leftovers using fresh inventory!
                        self.uninst_pending_leftover_app = Some(app_dto);
                        self.update(Message::RefreshInstalledApps)
                    }
                }
            }
            Message::ScanAppLeftovers(app_dto, just_uninstalled) => {
                let all_apps: Vec<InstalledAppDto> =
                    self.installed_apps.iter().map(|i| i.app.clone()).collect();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            uninstaller::scan_app_leftovers(&app_dto, &all_apps, just_uninstalled)
                        })
                        .await
                        .unwrap_or(LeftoverScanReport {
                            app_name: String::new(),
                            publisher_protected: false,
                            items: Vec::new(),
                        })
                    },
                    Message::LeftoversLoaded,
                )
            }
            Message::LeftoversLoaded(report) => {
                self.leftover_selected = report
                    .items
                    .iter()
                    .filter(|i| i.default_selected)
                    .map(|i| i.id.clone())
                    .collect();
                self.leftover_report = Some(report);
                Task::none()
            }
            Message::ToggleLeftoverSelect(id) => {
                if !self.leftover_selected.remove(&id) {
                    self.leftover_selected.insert(id);
                }
                Task::none()
            }
            Message::ToggleSelectAllLeftovers => {
                if let Some(ref rep) = self.leftover_report {
                    if self.leftover_selected.len() == rep.items.len() {
                        self.leftover_selected.clear();
                    } else {
                        self.leftover_selected = rep.items.iter().map(|i| i.id.clone()).collect();
                    }
                }
                Task::none()
            }
            Message::CloseLeftoverModal => {
                self.leftover_report = None;
                self.leftover_selected.clear();
                Task::none()
            }
            Message::ExecuteLeftoverClean => {
                let Some(report) = self.leftover_report.take() else {
                    return Task::none();
                };
                let chosen: Vec<_> = report
                    .items
                    .into_iter()
                    .filter(|i| self.leftover_selected.contains(&i.id))
                    .collect();
                let app_name = report.app_name;
                self.leftover_selected.clear();
                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t("Đang sao lưu .reg & dọn tàn dư...", "Backing up .reg & cleaning leftovers...")
                    .to_string();

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let (out, backup) = uninstaller::clean_selected_leftovers(
                                &app_name,
                                &chosen,
                                DeleteMode::RecycleBin,
                            );
                            if out.items_removed > 0 || out.bytes_reclaimed > 0 {
                                audit::record_audit(
                                    "uninstaller",
                                    if backup.is_some() {
                                        "registry_and_files"
                                    } else {
                                        "recycle_bin"
                                    },
                                    format!("Leftovers: {app_name}"),
                                    out.items_removed,
                                    out.bytes_reclaimed,
                                    out.skipped_locked,
                                    backup,
                                );
                            }
                            Ok(out)
                        })
                        .await
                        .map_err(|e| format!("{e}"))?
                    },
                    |result| Message::ActionCompleted {
                        module: "uninstaller".to_string(),
                        deleted_node_id: None,
                        result,
                    },
                )
            }

            // === CONFIRM MODAL EXECUTION ===
            Message::CancelConfirm => {
                self.pending_confirm = None;
                Task::none()
            }
            Message::ConfirmExecute => {
                let Some(action) = self.pending_confirm.take() else {
                    return Task::none();
                };
                if matches!(action, PendingConfirm::ClearAuditLog) {
                    if let Err(e) = audit::clear_audit_history() {
                        return self.push_toast(true, false, e);
                    }
                    self.audit_entries.clear();
                    return self.push_toast(
                        false,
                        false,
                        self.lang.t("Đã xóa nhật ký Audit Log.", "Audit log cleared."),
                    );
                }

                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t("Đang thực thi dọn dẹp an toàn...", "Executing safe cleanup...")
                    .to_string();

                match action {
                    PendingConfirm::DeleteAnalyzerNode {
                        node_id,
                        path,
                        permanent,
                        ..
                    } => {
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let out = cleaner::delete_path_safe(Path::new(&path), mode)?;
                                    if out.items_removed > 0 {
                                        audit::record_audit(
                                            "analyzer",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            path,
                                            out.items_removed,
                                            out.bytes_reclaimed,
                                            out.skipped_locked,
                                            None,
                                        );
                                    }
                                    Ok(out)
                                })
                                .await
                                .map_err(|e| format!("{e}"))?
                            },
                            move |result| Message::ActionCompleted {
                                module: "analyzer".to_string(),
                                deleted_node_id: Some(node_id),
                                result,
                            },
                        )
                    }
                    PendingConfirm::CleanSystem { ids, permanent, .. } => {
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let out = cleaner::clean_system_targets(&ids, mode);
                                    if out.items_removed > 0 || out.bytes_reclaimed > 0 {
                                        audit::record_audit(
                                            "cleaner",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            format!("System/GPU ({})", ids.join(", ")),
                                            out.items_removed,
                                            out.bytes_reclaimed,
                                            out.skipped_locked,
                                            None,
                                        );
                                    }
                                    Ok(out)
                                })
                                .await
                                .map_err(|e| format!("{e}"))?
                            },
                            |result| Message::ActionCompleted {
                                module: "cleaner".to_string(),
                                deleted_node_id: None,
                                result,
                            },
                        )
                    }
                    PendingConfirm::CleanDev {
                        paths,
                        contents_only,
                        permanent,
                        ..
                    } => {
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let cnt = paths.len();
                                    let out = cleaner::clean_dev_paths(&paths, mode, contents_only);
                                    if out.items_removed > 0 || out.bytes_reclaimed > 0 {
                                        audit::record_audit(
                                            "dev",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            format!("Dev Hygiene ({cnt} targets)"),
                                            out.items_removed,
                                            out.bytes_reclaimed,
                                            out.skipped_locked,
                                            None,
                                        );
                                    }
                                    Ok(out)
                                })
                                .await
                                .map_err(|e| format!("{e}"))?
                            },
                            |result| Message::ActionCompleted {
                                module: "dev".to_string(),
                                deleted_node_id: None,
                                result,
                            },
                        )
                    }
                    PendingConfirm::DedupTrash {
                        paths, permanent, ..
                    } => {
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let cnt = paths.len();
                                    let out = dedup::delete_duplicates(&paths, mode);
                                    if out.items_removed > 0 {
                                        audit::record_audit(
                                            "dedup",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            format!("BLAKE3 Deduplication ({cnt} files)"),
                                            out.items_removed,
                                            out.bytes_reclaimed,
                                            out.skipped_locked,
                                            None,
                                        );
                                    }
                                    Ok(out)
                                })
                                .await
                                .map_err(|e| format!("{e}"))?
                            },
                            |result| Message::ActionCompleted {
                                module: "dedup".to_string(),
                                deleted_node_id: None,
                                result,
                            },
                        )
                    }
                    PendingConfirm::DedupHardlink { pairs, .. } => Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let mut out = CleanOutcome::default();
                                for (keep, dup) in &pairs {
                                    match dedup::merge_duplicate_via_hardlink(
                                        Path::new(keep),
                                        Path::new(dup),
                                    ) {
                                        Ok(saved) => {
                                            if saved > 0 {
                                                out.items_removed += 1;
                                                out.bytes_reclaimed += saved;
                                            }
                                        }
                                        Err(e) => {
                                            out.skipped_locked += 1;
                                            out.errors.push(e);
                                        }
                                    }
                                }
                                if out.items_removed > 0 {
                                    audit::record_audit(
                                        "dedup",
                                        "hardlink",
                                        format!("NTFS Hardlink Merge ({} files)", out.items_removed),
                                        out.items_removed,
                                        out.bytes_reclaimed,
                                        out.skipped_locked,
                                        None,
                                    );
                                }
                                Ok(out)
                            })
                            .await
                            .map_err(|e| format!("{e}"))?
                        },
                        |result| Message::ActionCompleted {
                            module: "dedup".to_string(),
                            deleted_node_id: None,
                            result,
                        },
                    ),
                    PendingConfirm::ClearAuditLog => Task::none(),
                }
            }
            Message::ActionCompleted {
                module,
                deleted_node_id,
                result,
            } => {
                self.busy_modal = false;
                self.audit_entries = audit::read_audit_history();
                self.reg_backups = uninstaller::list_reg_backups();

                let mut deleted_cleanly = false;
                let toast_task = match result {
                    Ok(out) => {
                        deleted_cleanly = out.items_removed > 0 && out.skipped_locked == 0;
                        if out.items_removed == 0
                            && (out.skipped_locked > 0 || !out.errors.is_empty())
                        {
                            let detail = out.errors.first().cloned().unwrap_or_else(|| {
                                self.lang
                                    .t(
                                        "Tệp đang bị khóa hoặc cần quyền Administrator",
                                        "Files are locked or require Administrator rights",
                                    )
                                    .to_string()
                            });
                            self.push_toast(true, false, detail)
                        } else if out.skipped_locked > 0 || !out.errors.is_empty() {
                            self.push_toast(
                                false,
                                true,
                                format!(
                                    "{}: {} ({} {}) · {} {}",
                                    self.lang.t("Đã thu hồi", "Reclaimed"),
                                    format_bytes(out.bytes_reclaimed),
                                    out.items_removed,
                                    self.lang.t("mục", "items"),
                                    out.skipped_locked,
                                    self.lang.t("mục bị khóa", "locked/skipped")
                                ),
                            )
                        } else {
                            self.push_toast(
                                false,
                                false,
                                format!(
                                    "{}: {} ({} {})",
                                    self.lang.t("Đã thu hồi", "Reclaimed"),
                                    format_bytes(out.bytes_reclaimed),
                                    out.items_removed,
                                    self.lang.t("mục", "items")
                                ),
                            )
                        }
                    }
                    Err(e) => self.push_toast(true, false, e),
                };

                let drives_task = Self::refresh_drives_task();

                let followup = match module.as_str() {
                    "cleaner" => self.update(Message::ScanSystemJunk),
                    "dev" => {
                        self.dev_selected.clear();
                        if self.dev_subtab == DevSubTab::GlobalCaches {
                            Task::perform(
                                async {
                                    tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                                        .await
                                        .unwrap_or_default()
                                },
                                Message::DevGlobalCachesLoaded,
                            )
                        } else {
                            self.update(Message::ScanDevProjects(self.dev_last_from_mft))
                        }
                    }
                    "dedup" => self.update(Message::StartDedup),
                    "uninstaller" => self.update(Message::RefreshInstalledApps),
                    "analyzer" => {
                        if let (Some(nid), true) = (deleted_node_id, deleted_cleanly) {
                            // Zero-rescan O(depth) in-place update on FileArena!
                            let mut updated_in_place = false;
                            if let Some(ref mut ar_arc) = self.arena {
                                if let Some(ar_mut) = Arc::get_mut(ar_arc) {
                                    if self.current_node_id == nid {
                                        let parent = ar_mut
                                            .nodes
                                            .get(nid as usize)
                                            .map(|n| n.parent)
                                            .unwrap_or(0);
                                        self.current_node_id = if parent == u32::MAX { 0 } else { parent };
                                    }
                                    ar_mut.mark_deleted(nid);
                                    self.hovered_node_id = None;
                                    updated_in_place = true;
                                }
                            }
                            if updated_in_place {
                                Task::none()
                            } else if let Some(ref ar) = self.arena {
                                let root = ar.full_path(0);
                                self.update(Message::StartScan(root))
                            } else {
                                Task::none()
                            }
                        } else {
                            Task::none()
                        }
                    }
                    _ => Task::none(),
                };

                Task::batch([toast_task, drives_task, followup])
            }

            // === SETTINGS & AUDIT ===
            Message::RestoreRegBackup(p) => {
                if let Err(e) = uninstaller::open_reg_backup_for_restore(&p) {
                    return self.push_toast(true, false, e);
                }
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
                    self.persist_settings();
                }
                Task::none()
            }
            Message::ExclusionFolderPicked(None) => Task::none(),
            Message::RemoveExclusionFolder(dir) => {
                self.custom_exclusions
                    .retain(|x| !x.eq_ignore_ascii_case(&dir));
                self.persist_settings();
                Task::none()
            }

            // === AUTO-UPDATER (ED25519 + BLAKE3 + SMART HYBRID) ===
            Message::ToggleAutoCheckUpdates => {
                self.auto_check_updates = !self.auto_check_updates;
                self.persist_settings();
                Task::none()
            }
            Message::ClearSkippedVersion => {
                self.skipped_version = None;
                self.persist_settings();
                Task::none()
            }
            Message::CheckForUpdates(manual) => {
                if self.update_checking || self.update_downloading {
                    return Task::none();
                }
                self.update_checking = true;
                self.update_error = None;
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            updater::check_for_updates(env!("CARGO_PKG_VERSION"))
                        })
                        .await
                        .map_err(|e| format!("Update check task failed: {e}"))
                        .and_then(|x| x);
                        (manual, res)
                    },
                    |(manual, result)| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.update_checking = false;
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                match result {
                    Ok(Some(info)) => {
                        self.last_update_check_ts = now_ts;
                        self.persist_settings();
                        let is_skipped = !manual
                            && self
                                .skipped_version
                                .as_deref()
                                .is_some_and(|s| s == info.version);
                        if !is_skipped {
                            self.update_available = Some(info);
                            if manual {
                                self.update_modal_open = true;
                            }
                        }
                        Task::none()
                    }
                    Ok(None) => {
                        self.last_update_check_ts = now_ts;
                        self.update_available = None;
                        self.persist_settings();
                        if manual {
                            let msg = format!(
                                "{} (v{})",
                                self.lang.t(
                                    "Bạn đang dùng phiên bản mới nhất",
                                    "You are already on the latest version"
                                ),
                                env!("CARGO_PKG_VERSION")
                            );
                            return self.push_toast(false, false, msg);
                        }
                        Task::none()
                    }
                    Err(err) => {
                        if manual {
                            let msg = format!(
                                "{}: {err}",
                                self.lang.t("Không thể kiểm tra cập nhật", "Update check failed")
                            );
                            return self.push_toast(true, false, msg);
                        }
                        // Silent startup check never bothers the user if offline or before first signed release
                        Task::none()
                    }
                }
            }
            Message::OpenUpdateModal => {
                if self.update_available.is_some() {
                    self.update_error = None;
                    self.update_modal_open = true;
                }
                Task::none()
            }
            Message::CloseUpdateModal => {
                if !self.update_downloading {
                    self.update_modal_open = false;
                    self.update_error = None;
                }
                Task::none()
            }
            Message::SkipAvailableVersion => {
                if let Some(ref info) = self.update_available {
                    self.skipped_version = Some(info.version.clone());
                    self.persist_settings();
                }
                self.update_available = None;
                self.update_modal_open = false;
                Task::none()
            }
            Message::OpenReleaseUrl(url) => {
                if updater::verify::validate_download_url(&url, false).is_ok() {
                    let _ = std::process::Command::new("cmd.exe")
                        .args(["/C", "start", "", &url])
                        .spawn();
                }
                Task::none()
            }
            Message::StartUpdateDownload => {
                if self.busy_modal {
                    let msg = self
                        .lang
                        .t(
                            "Đang có tiến trình dọn rác hoạt động — vui lòng đợi hoàn tất trước khi cập nhật.",
                            "Cleanup in progress — please wait before applying update.",
                        )
                        .to_string();
                    return self.push_toast(false, true, msg);
                }
                let Some(info) = self.update_available.clone() else {
                    return Task::none();
                };
                if self.update_downloading {
                    return Task::none();
                }

                self.update_downloading = true;
                self.update_error = None;
                self.update_progress = Some(UpdateDownloadProgress {
                    downloaded_bytes: 0,
                    total_bytes: info.artifact.size_bytes,
                    bytes_per_sec: 0,
                    verifying: false,
                });
                let cancel = Arc::new(AtomicBool::new(false));
                self.update_cancel = cancel.clone();
                let prog_shared = self.update_progress_shared.clone();
                if let Ok(mut g) = prog_shared.lock() {
                    *g = self.update_progress.clone();
                }

                let file_name = if info.install_kind.is_nsis() {
                    format!("MinClean_{}_Native_x64-setup.exe", info.version)
                } else {
                    format!("MinClean_{}.exe", info.version)
                };
                let dest_path = updater::updates_cache_dir().join(file_name);

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            updater::download_update_artifact(
                                &info.artifact,
                                &dest_path,
                                &cancel,
                                false,
                                |p| {
                                    if let Ok(mut g) = prog_shared.lock() {
                                        *g = Some(p);
                                    }
                                },
                            )
                        })
                        .await
                        .map_err(|e| format!("Download worker panicked: {e}"))?
                    },
                    Message::UpdateDownloadFinished,
                )
            }
            Message::CancelUpdateDownload => {
                self.update_cancel.store(true, Ordering::SeqCst);
                self.update_downloading = false;
                self.update_progress = None;
                Task::none()
            }
            Message::UpdateDownloadFinished(res) => {
                self.update_downloading = false;
                self.update_progress = None;
                match res {
                    Ok(verified_path) => {
                        if self.busy_modal {
                            self.update_error = Some(
                                self.lang
                                    .t(
                                        "Đã tải xong bản cập nhật, vui lòng đợi tiến trình dọn rác xong rồi thử lại.",
                                        "Update downloaded; wait for active cleanup to finish then retry.",
                                    )
                                    .to_string(),
                            );
                            return Task::none();
                        }
                        self.persist_settings();
                        let kind = self
                            .update_available
                            .as_ref()
                            .map(|i| i.install_kind.clone())
                            .unwrap_or_else(|| self.install_kind.clone());
                        match updater::apply_verified_update(&kind, &verified_path) {
                            Ok(()) => std::process::exit(0),
                            Err(e) => {
                                self.update_error = Some(e);
                                Task::none()
                            }
                        }
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            self.update_error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let l = self.lang;
        let t = self.current_theme();
        let is_vi = matches!(l, Lang::Vi);
        let cyan = theme::cyan_graphic(t);
        let violet = theme::violet_graphic(t);

        // === 1. DETACHED BORDERLESS SPATIAL BENTO HEADER CAPSULES (MINDESIGN v3.2) ===
        let update_pill: Element<'_, Message> = if let Some(ref info) = self.update_available {
            tooltip(
                button(
                    row![
                        icons::update_up(12.5, t.ok),
                        text(format!("v{}", info.version))
                            .size(10.5)
                            .font(MONO_MEDIUM),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 8])
                .style(theme::accent_soft_btn(t, t.ok, t.ok_text))
                .on_press(Message::OpenUpdateModal),
                container(
                    text(format!(
                        "{} v{}",
                        l.t("Có phiên bản mới", "Update available"),
                        info.version
                    ))
                    .size(11),
                )
                .padding([4, 8])
                .style(theme::tooltip_style(t)),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        };

        // Cluster 1 (Left): Brand + Version Floating Capsule
        let brand_pill = mouse_area(
            container(
                row![
                    minstudio_logo(20.0),
                    text("MinClean")
                        .font(DISPLAY_SEMIBOLD)
                        .size(13.0)
                        .color(t.text_primary),
                    container(
                        text(concat!("v", env!("CARGO_PKG_VERSION")))
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.accent_text)
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text
                    )),
                    update_pill,
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(header_pill_style(t)),
        )
        .on_press(Message::TitleBarPress);

        // Cluster 2 (Center): Detached Floating Drive Volumes + Custom Folder + NTFS $MFT Pill
        let mut drive_pills = row![].spacing(5).align_y(Alignment::Center);
        for d in &self.drives {
            let is_active_drive = self
                .arena
                .as_ref()
                .map(|a| a.is_drive_root() && a.root_path.eq_ignore_ascii_case(&d.letter))
                .unwrap_or(false);
            let dot_col = if is_active_drive {
                t.accent_from
            } else {
                t.text_muted
            };
            let dot = container(space::horizontal())
                .width(Length::Fixed(6.0))
                .height(Length::Fixed(6.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(dot_col)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let vol_name = if d.label.is_empty() {
                format_media_label(d.media_type).to_string()
            } else {
                let short_lbl: String = d.label.chars().take(10).collect();
                format!("{short_lbl} {}", format_media_label(d.media_type))
            };
            let pill = button(
                row![
                    dot,
                    text(format!("{} {vol_name}", d.letter))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                        .color(if is_active_drive {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                    text(format_bytes(d.total_bytes))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(if is_active_drive {
                            t.accent_text
                        } else {
                            t.text_muted
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(theme::drive_pill_btn(t, is_active_drive))
            .on_press_maybe((!self.scanning).then(|| Message::StartScan(d.root_path.clone())));

            drive_pills = drive_pills.push(pill);
        }

        let drives_strip: Element<'_, Message> = if self.drives.is_empty() {
            text(l.t("Đang quét ổ đĩa...", "Scanning volumes..."))
                .size(10.5)
                .font(MONO_MEDIUM)
                .color(t.text_muted)
                .into()
        } else {
            scrollable(drive_pills)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(2).scroller_width(2),
                ))
                .style(theme::scrollable_style(t))
                .into()
        };

        let mft_header_pill: Element<'_, Message> = if self.elevation.is_elevated {
            let label = self
                .arena
                .as_ref()
                .map(|a| format!("{} MFT", format_duration(a.elapsed_ms)))
                .unwrap_or_else(|| "MFT 1s".to_string());
            row![
                icons::zap(11.5, t.ok),
                text(label).size(10.5).font(MONO_MEDIUM).color(t.ok_text),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            button(
                row![
                    icons::zap(11.5, t.warn),
                    text(l.t("MFT Admin", "Admin MFT"))
                        .size(10.5)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([3, 8])
            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
            .on_press(Message::TriggerElevate)
            .into()
        };

        let center_pill = container(
            row![
                container(drives_strip).max_width(470.0),
                tooltip(
                    button(icons::folder(13.0, t.text_secondary))
                        .padding([4, 7])
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press_maybe((!self.scanning).then_some(Message::PickScanFolder)),
                    container(text(l.t("Quét thư mục tùy chọn", "Scan Custom Folder")).size(11))
                        .padding([4, 8])
                        .style(theme::tooltip_style(t)),
                    tooltip::Position::Bottom,
                ),
                v_divider(t, 16.0),
                mft_header_pill,
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 10]))
        .style(header_pill_style(t));

        // Cluster 3 (Right): Safety Kernel ON + Lang + Glass + Window Controls Floating Capsule
        let right_pill = container(
            row![
                button(
                    row![
                        icons::shield(12.0, t.ok),
                        text(l.t("An toàn ON", "Safety Kernel ON"))
                            .size(10.5)
                            .font(INTER_SEMIBOLD),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center)
                )
                .padding(Padding::from([4, 9]))
                .style(theme::accent_soft_btn(t, t.ok, t.ok_text))
                .on_press(Message::SetTab(NavTab::Settings)),
                button(text(l.code()).font(MONO_MEDIUM).size(10.5))
                    .padding(Padding::from([4, 8]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::ToggleLang),
                v_divider(t, 15.0),
                button(text("–").font(INTER_MEDIUM).size(12.0))
                    .padding(Padding::from([3, 8]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::MinimizeWindow),
                button(text("□").font(INTER_MEDIUM).size(10.5))
                    .padding(Padding::from([4, 8]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::ToggleMaximizeWindow),
                button(text("✕").font(INTER_MEDIUM).size(11.0))
                    .padding(Padding::from([4, 8]))
                    .style(close_btn_style(t))
                    .on_press(Message::CloseWindow),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 7]))
        .style(header_pill_style(t));

        let drag_left = mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
            .on_press(Message::TitleBarPress);
        let drag_right = mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
            .on_press(Message::TitleBarPress);

        let header_height = DOCK_METRICS.header_height.max(t.palette.titlebar_height);
        let header: Element<'_, Message> = container(
            row![brand_pill, drag_left, center_pill, drag_right, right_pill]
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(header_height))
        .padding(Padding {
            top: 10.0,
            right: 14.0,
            bottom: 4.0,
            left: 14.0,
        })
        .style(topbar_style(t))
        .into();

        // === 2. VISIONOS LEFT HOVER-EXPAND FLOATING PILL DOCK (60px -> 208px + Dense Expanded Frost) ===
        let dock_items = vec![
            DockItem {
                label: l.t("Phân tích ổ đĩa", "Disk Analyzer"),
                sublabel: Some("$MFT 1s Scan"),
                monogram: "AN",
                accent: t.accent_from,
                active: self.active_tab == NavTab::Analyzer,
                on_press: Message::SetTab(NavTab::Analyzer),
            },
            DockItem {
                label: l.t("Dọn rác hệ thống", "System Cleaner"),
                sublabel: Some("Cache & GPU"),
                monogram: "CL",
                accent: t.ok,
                active: self.active_tab == NavTab::Cleaner,
                on_press: Message::SetTab(NavTab::Cleaner),
            },
            DockItem {
                label: l.t("Dọn dự án Dev", "Dev Hygiene"),
                sublabel: Some("node_modules / target"),
                monogram: "DV",
                accent: t.warn,
                active: self.active_tab == NavTab::Dev,
                on_press: Message::SetTab(NavTab::Dev),
            },
            DockItem {
                label: l.t("Chống trùng lặp", "BLAKE3 Dedupe"),
                sublabel: Some("SIMD Hash"),
                monogram: "DD",
                accent: violet,
                active: self.active_tab == NavTab::Dedup,
                on_press: Message::SetTab(NavTab::Dedup),
            },
            DockItem {
                label: l.t("Gỡ cài đặt sạch", "Uninstaller"),
                sublabel: Some("Deep Leftovers"),
                monogram: "UN",
                accent: t.danger,
                active: self.active_tab == NavTab::Uninstaller,
                on_press: Message::SetTab(NavTab::Uninstaller),
            },
            DockItem {
                label: l.t("Cài đặt & Kính", "Settings & Glass"),
                sublabel: Some("Audit & Clarity"),
                monogram: "ST",
                accent: cyan,
                active: self.active_tab == NavTab::Settings,
                on_press: Message::SetTab(NavTab::Settings),
            },
        ];

        let left_dock = left_floating_dock(
            t,
            self.dock,
            dock_items,
            is_vi,
            Message::DockHover(true),
            Message::DockHover(false),
            Message::ToggleDockPin,
        );

        // === 3. ACTIVE SPATIAL BENTO WORKSPACE VIEW ===
        let main_content: Element<'_, Message> = match self.active_tab {
            NavTab::Analyzer => views::analyzer::view(self),
            NavTab::Cleaner => views::cleaner::view(self),
            NavTab::Dev => views::dev_hygiene::view(self),
            NavTab::Dedup => views::dedup::view(self),
            NavTab::Uninstaller => views::uninstaller::view(self),
            NavTab::Settings => views::settings::view(self),
        };

        // === 4. BOTTOM FLOATING ACTION DOCK (MFT Status + 5 ThemeModes + Live Glass Settings + Ctrl+K) ===
        let mft_dock_label = if let Some(ref ar) = self.arena {
            format!(
                "{} · {}",
                if ar.scan_mode == minclean_core::scanner::arena::ScanMode::NtfsMft {
                    "NTFS $MFT"
                } else {
                    "Win32 Fast"
                },
                format_duration(ar.elapsed_ms)
            )
        } else if self.elevation.is_elevated {
            "NTFS $MFT · 1s".to_string()
        } else {
            l.t("An toàn · Win32", "Safe · Win32").to_string()
        };

        let bottom_row = row![
            container(
                text(mft_dock_label)
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text)
            )
            .padding(Padding::from([4, 10]))
            .style(badge_pill_style(
                t.accent_soft,
                t.accent_border,
                t.accent_text
            )),
            v_divider(t, 18.0),
            button(text("Ctrl+K").font(MONO_MEDIUM).size(10.5))
                .padding(Padding::from([5, 10]))
                .style(theme::cta_btn(t))
                .on_press(Message::TogglePalette),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let bottom_dock = Some(bottom_action_dock(t, bottom_row));

        // === 6. ELEVATED MODALS & POPOVERS (Z3 — Theme & Glass live inside Settings tab) ===
        let mut overlay_layers: Vec<Element<'_, Message>> = Vec::new();

        if self.palette_open {
            overlay_layers.push(self.view_command_palette(t));
        }

        if let Some(nid) = self.context_node_id {
            if let Some(ref ar) = self.arena {
                if let Some(n) = ar.nodes.get(nid as usize) {
                    let path = ar.full_path(nid);
                    let name = ar.node_name(nid).to_string();
                    let sz = n.effective_size(self.use_logical);
                    let ctx_card = opaque(
                        mouse_area(
                            container(
                                column![
                                    row![
                                        column![
                                            text(name)
                                                .size(15)
                                                .font(INTER_BOLD)
                                                .color(t.text_primary),
                                            text(path.clone())
                                                .size(11)
                                                .font(MONO_MEDIUM)
                                                .color(t.text_muted),
                                        ]
                                        .spacing(3)
                                        .width(Length::Fill),
                                        text(format_bytes(sz))
                                            .size(14)
                                            .font(MONO_MEDIUM)
                                            .color(theme::cyan_text(t)),
                                        button(icons::close(14.0, t.text_secondary))
                                            .padding(6)
                                            .style(theme::icon_action_btn(t, false))
                                            .on_press(Message::CloseNodeContext),
                                    ]
                                    .spacing(12)
                                    .align_y(Alignment::Center),
                                    row![
                                        if n.is_dir() {
                                            Element::from(
                                                button(
                                                    text(l.t("Phóng to", "Zoom In"))
                                                        .size(12)
                                                        .font(INTER_MEDIUM),
                                                )
                                                .padding([8, 14])
                                                .style(theme::accent_soft_btn(
                                                    t,
                                                    cyan,
                                                    theme::cyan_text(t),
                                                ))
                                                .on_press(Message::NavigateNode(nid)),
                                            )
                                        } else {
                                            space::horizontal().width(Length::Fixed(0.0)).into()
                                        },
                                        button(
                                            text(l.t("Mở Explorer", "Open Explorer"))
                                                .size(12)
                                                .font(INTER_MEDIUM),
                                        )
                                        .padding([8, 14])
                                        .style(theme::ghost_pill_btn(t))
                                        .on_press(Message::OpenInExplorer(path.clone())),
                                        button(
                                            text(l.t("Mở Terminal", "Terminal"))
                                                .size(12)
                                                .font(INTER_MEDIUM),
                                        )
                                        .padding([8, 14])
                                        .style(theme::ghost_pill_btn(t))
                                        .on_press(Message::OpenInTerminal(path.clone())),
                                        button(
                                            text(l.t("Sao chép đường dẫn", "Copy Path"))
                                                .size(12)
                                                .font(INTER_MEDIUM),
                                        )
                                        .padding([8, 14])
                                        .style(theme::ghost_pill_btn(t))
                                        .on_press(Message::CopyPath(path)),
                                        space::horizontal(),
                                        button(text("Recycle Bin").size(12).font(INTER_SEMIBOLD))
                                            .padding([8, 14])
                                            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
                                            .on_press(Message::RequestDeleteNode(nid, false)),
                                        button(
                                            text(l.t("Xóa vĩnh viễn", "Permanent"))
                                                .size(12)
                                                .font(INTER_SEMIBOLD),
                                        )
                                        .padding([8, 14])
                                        .style(theme::danger_cta_btn(t))
                                        .on_press(Message::RequestDeleteNode(nid, true)),
                                    ]
                                    .spacing(8)
                                    .align_y(Alignment::Center),
                                ]
                                .spacing(16),
                            )
                            .max_width(700.0)
                            .padding(20)
                            .style(theme::modal_card_style(t)),
                        )
                        .on_press(Message::NoOp),
                    );

                    overlay_layers.push(opaque(
                        mouse_area(
                            container(ctx_card)
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .center_x(Length::Fill)
                                .center_y(Length::Fill)
                                .style(theme::modal_backdrop_style(t)),
                        )
                        .on_press(Message::CloseNodeContext),
                    ));
                }
            }
        }

        if let Some(modal) = views::uninstaller::leftover_modal(self) {
            overlay_layers.push(modal);
        }

        if let Some(modal) = views::update_modal::view(self) {
            overlay_layers.push(modal);
        }

        if let Some(ref confirm) = self.pending_confirm {
            let (title, detail, bytes, permanent) = match confirm {
                PendingConfirm::DeleteAnalyzerNode {
                    name,
                    path,
                    bytes,
                    permanent,
                    ..
                } => (name.clone(), path.clone(), *bytes, *permanent),
                PendingConfirm::CleanSystem {
                    ids,
                    bytes,
                    permanent,
                } => (
                    l.t("Xác nhận dọn Cache Hệ thống & GPU", "Confirm System & GPU Cleanup")
                        .to_string(),
                    format!("{} {}", ids.len(), l.t("nhóm đã chọn", "targets selected")),
                    *bytes,
                    *permanent,
                ),
                PendingConfirm::CleanDev {
                    paths,
                    bytes,
                    permanent,
                    ..
                } => (
                    l.t("Xác nhận dọn thư mục Build Dev", "Confirm Dev Artifact Cleanup")
                        .to_string(),
                    format!("{} {}", paths.len(), l.t("thư mục", "folders")),
                    *bytes,
                    *permanent,
                ),
                PendingConfirm::DedupTrash {
                    paths,
                    bytes,
                    permanent,
                } => (
                    if *permanent {
                        l.t("Xóa vĩnh viễn tệp trùng lặp", "Permanently Delete Duplicates")
                    } else {
                        l.t("Chuyển bản trùng vào Recycle Bin", "Move Duplicates to Recycle Bin")
                    }
                    .to_string(),
                    format!("{} {}", paths.len(), l.t("tệp", "files")),
                    *bytes,
                    *permanent,
                ),
                PendingConfirm::DedupHardlink { pairs, bytes } => (
                    l.t("Hợp nhất bằng NTFS Hardlink (Pro)", "Merge via NTFS Hardlink (Pro)")
                        .to_string(),
                    format!(
                        "{} {}",
                        pairs.len(),
                        l.t(
                            "tệp cùng phân vùng (xác thực lại BLAKE3 trước khi gộp)",
                            "same-volume files (re-verified with BLAKE3 before swap)"
                        )
                    ),
                    *bytes,
                    false,
                ),
                PendingConfirm::ClearAuditLog => (
                    l.t("Xóa toàn bộ Nhật ký Dọn dẹp?", "Clear Entire Audit Log?")
                        .to_string(),
                    l.t(
                        "Thao tác này xóa lịch sử thống kê dung lượng đã thu hồi (không ảnh hưởng bản sao lưu .reg).",
                        "This removes recorded cleanup history (your .reg backup files stay intact).",
                    )
                    .to_string(),
                    0,
                    true,
                ),
            };

            let warn_banner = if matches!(confirm, PendingConfirm::ClearAuditLog) {
                l.t("Không thể hoàn tác thao tác xóa nhật ký", "This action cannot be undone")
                    .to_string()
            } else if permanent {
                format!(
                    "{} · {}",
                    l.t(
                        "Cảnh báo: XÓA VĨNH VIỄN không qua Recycle Bin",
                        "Warning: PERMANENT DELETE (bypasses Recycle Bin)"
                    ),
                    format_bytes(bytes)
                )
            } else {
                format!(
                    "{} · {}",
                    l.t("An toàn — có thể khôi phục", "Safe & recoverable"),
                    format_bytes(bytes)
                )
            };

            let card = opaque(
                mouse_area(
                    container(
                        column![
                            text(title).size(15).font(INTER_BOLD).color(t.text_primary),
                            text(detail).size(12).font(MONO_MEDIUM).color(t.text_secondary),
                            container(text(warn_banner).size(12).color(if permanent {
                                t.danger_text
                            } else {
                                t.ok_text
                            }))
                            .width(Length::Fill)
                            .padding([10, 14])
                            .style(theme::card_accent_style(
                                t,
                                if permanent { t.danger } else { t.ok }
                            )),
                            row![
                                space::horizontal(),
                                button(text(l.t("Hủy", "Cancel")).size(12.5).font(INTER_MEDIUM))
                                    .padding([8, 16])
                                    .style(theme::ghost_pill_btn(t))
                                    .on_press(Message::CancelConfirm),
                                button(text(l.t("Xác nhận", "Confirm")).size(12.5).font(INTER_BOLD))
                                    .padding([8, 20])
                                    .style(move |th, st| {
                                        if permanent {
                                            theme::danger_cta_btn(t)(th, st)
                                        } else {
                                            theme::cta_btn(t)(th, st)
                                        }
                                    })
                                    .on_press(Message::ConfirmExecute),
                            ]
                            .spacing(10),
                        ]
                        .spacing(14),
                    )
                    .max_width(500.0)
                    .padding(22)
                    .style(theme::modal_card_style(t)),
                )
                .on_press(Message::NoOp),
            );

            overlay_layers.push(opaque(
                mouse_area(
                    container(card)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .style(theme::modal_backdrop_style(t)),
                )
                .on_press(Message::CancelConfirm),
            ));
        }

        if self.busy_modal {
            let busy_card = container(
                row![
                    icons::brand_orb(28.0),
                    column![
                        text(self.busy_label.clone())
                            .size(13.5)
                            .font(INTER_SEMIBOLD)
                            .color(t.text_primary),
                        text(l.t(
                            "Vui lòng đợi tác vụ hệ thống hoàn tất...",
                            "Please wait for filesystem operation to finish..."
                        ))
                        .size(11.5)
                        .color(t.text_secondary),
                    ]
                    .spacing(3),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding([18, 24])
            .style(theme::modal_card_style(t));

            overlay_layers.push(opaque(
                container(busy_card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            ));
        }

        if let Some(ref t_msg) = self.toast {
            let accent = if t_msg.is_error {
                t.danger
            } else if t_msg.is_warning {
                t.warn
            } else {
                t.ok
            };
            let toast_pill = button(
                row![
                    icons::shield(14.0, accent),
                    text(t_msg.message.clone()).size(12).color(t.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 16])
            .style(theme::toast_btn_style(t, accent))
            .on_press(Message::DismissToast);

            overlay_layers.push(
                container(toast_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End)
                    .padding(Padding {
                        top: 0.0,
                        right: 22.0,
                        bottom: 84.0,
                        left: 22.0,
                    })
                    .into(),
            );
        }

        let modal_overlay = if overlay_layers.is_empty() {
            None
        } else {
            Some(stack(overlay_layers).width(Length::Fill).height(Length::Fill).into())
        };

        let shell = spatial_shell(SpatialShellProps {
            theme: t,
            time_sec: self.phase,
            cursor_norm: self.cursor_norm,
            dock_state: self.dock,
            header,
            left_dock,
            main_content: main_content.into(),
            bottom_dock,
            modal_overlay,
        });

        // Keep 8-direction frameless resize handles active on top of spatial shell
        stack![shell, build_frameless_resize_handles()]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    #[allow(dead_code)]
    fn view_glass_settings_panel(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_vi = matches!(self.lang, Lang::Vi);
        let frost_pct = (self.glass.backdrop_frost * 100.0).round() as u32;
        let menu_pct = (self.glass.menu_expanded_frost * 100.0).round() as u32;
        let clear_preset = GlassSettings::clear();
        let balanced_preset = GlassSettings::balanced();
        let frosted_preset = GlassSettings::frosted();

        let is_clear = (self.glass.backdrop_frost - clear_preset.backdrop_frost).abs() < 0.03
            && self.glass.blur_mode == clear_preset.blur_mode;
        let is_balanced = (self.glass.backdrop_frost - balanced_preset.backdrop_frost).abs() < 0.03
            && self.glass.blur_mode == balanced_preset.blur_mode;
        let is_frosted = (self.glass.backdrop_frost - frosted_preset.backdrop_frost).abs() < 0.03
            && self.glass.blur_mode == frosted_preset.blur_mode;

        let card = opaque(
            mouse_area(
                container(
                    column![
                        row![
                            text(if is_vi {
                                "Cài đặt Kính mờ & Độ xuyên thấu"
                            } else {
                                "Glass Clarity & Expanded Menu Frost"
                            })
                            .font(DISPLAY_SEMIBOLD)
                            .size(14.5)
                            .color(t.text_primary),
                            space::horizontal(),
                            keycap(t, self.backdrop.label()),
                            button(text("✕").font(MONO_MEDIUM).size(11.0))
                                .padding(Padding::from([4, 9]))
                                .style(minstudio_ui::theme::ghost_btn_style(t, false, 999.0))
                                .on_press(Message::ToggleGlassSettings),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        h_divider(t),
                        row![
                            button(
                                text(if is_vi { "Siêu trong" } else { "Ultra Clear" })
                                    .font(INTER_SEMIBOLD)
                                    .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(t, is_clear, 999.0))
                            .on_press(Message::SetGlassPreset(clear_preset)),
                            button(
                                text(if is_vi { "Cân bằng" } else { "Balanced" })
                                    .font(INTER_SEMIBOLD)
                                    .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(t, is_balanced, 999.0))
                            .on_press(Message::SetGlassPreset(balanced_preset)),
                            button(
                                text(if is_vi { "Mờ sâu" } else { "Deep Frosted" })
                                    .font(INTER_SEMIBOLD)
                                    .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(t, is_frosted, 999.0))
                            .on_press(Message::SetGlassPreset(frosted_preset)),
                        ]
                        .spacing(8),
                        row![
                            button(
                                text(if is_vi {
                                    BackdropBlurMode::Win11Acrylic.label_vi()
                                } else {
                                    BackdropBlurMode::Win11Acrylic.label_en()
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(
                                t,
                                self.glass.blur_mode == BackdropBlurMode::Win11Acrylic,
                                999.0
                            ))
                            .on_press(Message::SetBlurMode(BackdropBlurMode::Win11Acrylic)),
                            button(
                                text(if is_vi {
                                    BackdropBlurMode::ClearGlass.label_vi()
                                } else {
                                    BackdropBlurMode::ClearGlass.label_en()
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(
                                t,
                                self.glass.blur_mode == BackdropBlurMode::ClearGlass,
                                999.0
                            ))
                            .on_press(Message::SetBlurMode(BackdropBlurMode::ClearGlass)),
                        ]
                        .spacing(8),
                        column![
                            row![
                                text(if is_vi {
                                    "Độ mờ nền (thấp = nhìn rõ desktop & app sau)"
                                } else {
                                    "Backdrop Frost (lower = clearer desktop behind)"
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                                .color(t.text_primary),
                                space::horizontal(),
                                text(format!("{frost_pct}%"))
                                    .font(MONO_MEDIUM)
                                    .size(11.5)
                                    .color(t.accent_text),
                            ],
                            slider(
                                0.0..=1.0,
                                self.glass.backdrop_frost,
                                Message::SetBackdropFrost
                            )
                            .step(0.01_f32)
                            .on_release(Message::PersistSettings)
                            .style(minstudio_ui::theme::glass_slider_style(t)),
                        ]
                        .spacing(5),
                        column![
                            row![
                                text(if is_vi {
                                    "Độ mờ đục Menu khi mở rộng (cao = chữ sắc nét)"
                                } else {
                                    "Expanded Menu Frost (higher = crisper labels)"
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                                .color(t.text_primary),
                                space::horizontal(),
                                text(format!("{menu_pct}%"))
                                    .font(MONO_MEDIUM)
                                    .size(11.5)
                                    .color(t.accent_text),
                            ],
                            slider(
                                0.65..=0.98,
                                self.glass.menu_expanded_frost,
                                Message::SetMenuExpandedFrost
                            )
                            .step(0.01_f32)
                            .on_release(Message::PersistSettings)
                            .style(minstudio_ui::theme::glass_slider_style(t)),
                        ]
                        .spacing(5),
                    ]
                    .spacing(11),
                )
                .width(Length::Fixed(520.0))
                .padding(18)
                .style(theme::modal_card_style(t)),
            )
            .on_press(Message::NoOp),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::End)
                    .padding(Padding {
                        top: 0.0,
                        right: 16.0,
                        bottom: 84.0,
                        left: 16.0,
                    }),
            )
            .on_press(Message::ToggleGlassSettings),
        )
    }

    fn view_command_palette(&self, t: StudioTheme) -> Element<'_, Message> {
        let is_vi = matches!(self.lang, Lang::Vi);
        let mut modes_row = row![].spacing(6).align_y(Alignment::Center);
        for m in ThemeMode::ALL {
            modes_row = modes_row.push(
                button(text(m.short_label()).font(INTER_MEDIUM).size(11.5))
                    .padding(Padding::from([6, 10]))
                    .style(minstudio_ui::theme::ghost_btn_style(
                        t,
                        self.theme_mode == m,
                        999.0,
                    ))
                    .on_press(Message::SetThemeMode(m)),
            );
        }

        let card = opaque(
            mouse_area(
                container(
                    column![
                        row![
                            text(if is_vi {
                                "Bảng Lệnh Nhanh MinClean (Ctrl+K)"
                            } else {
                                "MinClean Command Palette (Ctrl+K)"
                            })
                            .font(DISPLAY_SEMIBOLD)
                            .size(15.0)
                            .color(t.text_primary),
                            space::horizontal(),
                            button(text("Esc").font(MONO_MEDIUM).size(11.0))
                                .padding(Padding::from([4, 9]))
                                .style(minstudio_ui::theme::ghost_btn_style(t, false, 999.0))
                                .on_press(Message::TogglePalette),
                        ]
                        .align_y(Alignment::Center),
                        h_divider(t),
                        modes_row,
                        row![
                            button(
                                text(if is_vi {
                                    "Đổi nhanh giao diện"
                                } else {
                                    "Cycle Theme Mode"
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(t, false, 999.0))
                            .on_press(Message::ToggleThemeMode),
                            button(
                                text(if is_vi {
                                    "Mở cài đặt Kính mờ"
                                } else {
                                    "Open Glass Settings"
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(t, false, 999.0))
                            .on_press(Message::ToggleGlassSettings),
                            button(
                                text(if self.dock.pinned {
                                    if is_vi { "Bỏ ghim Dock" } else { "Unpin Dock" }
                                } else if is_vi {
                                    "Ghim cố định Dock"
                                } else {
                                    "Pin Dock"
                                })
                                .font(INTER_MEDIUM)
                                .size(11.5)
                            )
                            .padding(Padding::from([6, 12]))
                            .style(minstudio_ui::theme::ghost_btn_style(
                                t,
                                self.dock.pinned,
                                999.0
                            ))
                            .on_press(Message::ToggleDockPin),
                            space::horizontal(),
                            keycap(t, self.backdrop.label()),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(12),
                )
                .width(Length::Fixed(560.0))
                .padding(20)
                .style(theme::modal_card_style(t)),
            )
            .on_press(Message::NoOp),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            )
            .on_press(Message::TogglePalette),
        )
    }
}

fn listen_events_full(ev: Event, status: Status, _id: window::Id) -> Option<Message> {
    match ev {
        Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(position))
        }
        Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CursorLeft),
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        _ => listen_events_lite(ev, status, _id),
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
        }) if modifiers.control() && c.as_ref().eq_ignore_ascii_case("k") => {
            Some(Message::TogglePalette)
        }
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

fn resize_edge<'a>(
    dir: window::Direction,
    interaction: iced::mouse::Interaction,
    w: Length,
    h: Length,
) -> Element<'a, Message> {
    mouse_area(space::horizontal().width(w).height(h))
        .interaction(interaction)
        .on_press(Message::ResizeWindow(dir))
        .into()
}

fn build_frameless_resize_handles<'a>() -> Element<'a, Message> {
    use iced::mouse::Interaction;
    use window::Direction;

    let t = 5.0;
    let c = 12.0;

    let top_row = row![
        resize_edge(
            Direction::NorthWest,
            Interaction::ResizingDiagonallyDown,
            Length::Fixed(c),
            Length::Fixed(t),
        ),
        resize_edge(
            Direction::North,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(t),
        ),
        resize_edge(
            Direction::NorthEast,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(c),
            Length::Fixed(t),
        ),
    ]
    .width(Length::Fill);

    let left_edge = container(resize_edge(
        Direction::West,
        Interaction::ResizingHorizontally,
        Length::Fixed(t),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Start);

    let right_edge = container(resize_edge(
        Direction::East,
        Interaction::ResizingHorizontally,
        Length::Fixed(t),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End);

    let bottom_row = row![
        resize_edge(
            Direction::SouthWest,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(c),
            Length::Fixed(t),
        ),
        resize_edge(
            Direction::South,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(t),
        ),
        mouse_area(
            container(
                text("⌟")
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.22))
            )
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0))
            .center_x(Length::Fixed(14.0))
            .center_y(Length::Fixed(14.0))
        )
        .interaction(Interaction::ResizingDiagonallyDown)
        .on_press(Message::ResizeWindow(Direction::SouthEast)),
    ]
    .width(Length::Fill)
    .align_y(Alignment::End);

    stack![
        container(top_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Start),
        container(bottom_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::End),
        left_edge,
        right_edge,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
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
fn normalize_cli_scan_path(raw: &str) -> Option<String> {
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
}
