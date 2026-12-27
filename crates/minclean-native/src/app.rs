use crate::i18n::{format_bytes, format_duration, Lang};
use crate::icons;
use crate::theme::{
    self, WARM_AMBER, MUTED_CORAL, SAGE_JADE, MINT_SLATE, SOFT_VIOLET, INTER_BOLD,
    INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::views;
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::border;
use iced::event::{self, Event, Status};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{
    button, column, container, image, mouse_area, opaque, row, scrollable, space, stack, text,
    tooltip,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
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
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type NavRailSpec = (
    NavTab,
    Color,
    fn(f32, Color) -> iced::widget::svg::Svg<'static>,
    &'static str,
    &'static str,
);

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
        includes_recycle_bin: bool,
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
    // Window chrome & keyboard
    TitleBarPress,
    ResizeWindow(window::Direction),
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
    ApplyWin11Chrome(Option<window::Id>),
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
    TickProgress,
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
    UpdateDownloadFinished(u64, Result<std::path::PathBuf, String>),

    // Optional automated visual QA screenshot capture (--qa-capture <path>)
    QaCaptureTrigger,
    QaScreenshotCaptured(window::Screenshot),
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

    // Settings & Audit (preserve extended AppSettings fields without clobbering)
    pub custom_exclusions: Vec<String>,
    pub audit_entries: Vec<AuditEntry>,
    pub reg_backups: Vec<RegBackupInfo>,
    theme_mode: String,
    blur_mode: String,
    backdrop_frost_pct: u8,
    menu_expanded_frost_pct: u8,
    dock_pinned: bool,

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
    pub qa_capture_path: Option<std::path::PathBuf>,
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

        let (cli_scan_path, qa_capture_path): (Option<String>, Option<std::path::PathBuf>) = {
            let mut args = std::env::args().skip(1);
            let mut target = None;
            let mut qa_path = None;
            while let Some(a) = args.next() {
                if a == "--scan" {
                    target = args.next().and_then(|raw| normalize_cli_scan_path(&raw));
                } else if a == "--qa-capture" {
                    qa_path = args.next().map(std::path::PathBuf::from);
                }
            }
            (target, qa_path)
        };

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
            dedup_permanent: saved.dedup_permanent,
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
            theme_mode: saved.theme_mode,
            blur_mode: saved.blur_mode,
            backdrop_frost_pct: saved.backdrop_frost_pct,
            menu_expanded_frost_pct: saved.menu_expanded_frost_pct,
            dock_pinned: saved.dock_pinned,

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
            qa_capture_path: qa_capture_path.clone(),
        };

        let chrome_task = window::latest().map(Message::ApplyWin11Chrome);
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
            |_| Message::ApplyWin11Chrome(None),
        );

        let mut boot_tasks = vec![
            chrome_task,
            drives_task,
            quick_junk_task,
            global_dev_task,
            cleanup_old_task,
        ];
        if should_auto_check && qa_capture_path.is_none() {
            boot_tasks.push(app.update(Message::CheckForUpdates(false)));
        }
        if let Some(p) = cli_scan_path {
            boot_tasks.push(app.update(Message::StartScan(p)));
        }
        if qa_capture_path.is_some() {
            boot_tasks.push(Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(1400)).await;
                },
                |_| Message::QaCaptureTrigger,
            ));
        }

        (app, Task::batch(boot_tasks))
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
            dedup_permanent: self.dedup_permanent,
            custom_exclusions: self.custom_exclusions.clone(),
            auto_check_updates: self.auto_check_updates,
            last_update_check_ts: self.last_update_check_ts,
            skipped_version: self.skipped_version.clone(),
            theme_mode: self.theme_mode.clone(),
            blur_mode: self.blur_mode.clone(),
            backdrop_frost_pct: self.backdrop_frost_pct,
            menu_expanded_frost_pct: self.menu_expanded_frost_pct,
            dock_pinned: self.dock_pinned,
        };
        let _ = settings::save_settings(&s);
    }

    pub fn title(&self) -> String {
        "MinClean".to_string()
    }

    pub fn theme(&self) -> Theme {
        theme::aurora_theme()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let key_sub = event::listen_with(|ev, status, _win_id| {
            if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ev {
                if matches!(key, Key::Named(Named::Escape)) {
                    return Some(Message::KeyEscape);
                }
                if status == Status::Ignored {
                    if matches!(key, Key::Named(Named::F5)) {
                        return Some(Message::KeyRefresh);
                    }
                    if matches!(key, Key::Named(Named::Backspace))
                        || (modifiers.alt() && matches!(key, Key::Named(Named::ArrowLeft)))
                    {
                        return Some(Message::KeyZoomOut);
                    }
                }
            }
            None
        });

        if self.scanning || self.dedup_scanning || self.update_downloading {
            Subscription::batch([
                key_sub,
                iced::time::every(Duration::from_millis(65)).map(|_| Message::TickProgress),
            ])
        } else {
            key_sub
        }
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
            for (i, cur) in g.files.iter().enumerate().skip(1) {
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
            Message::ApplyWin11Chrome(Some(id)) => window::run(id, |win| {
                apply_windows11_dwm_chrome(win);
            })
            .discard(),
            Message::ApplyWin11Chrome(None) => Task::none(),
            Message::KeyEscape => {
                if self.busy_modal {
                    return Task::none();
                }
                if self.update_modal_open && !self.update_downloading {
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
            Message::TickProgress => {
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
                    let includes_recycle_bin = ids.iter().any(|i| i == "win_recycle_bin");
                    self.pending_confirm = Some(PendingConfirm::CleanSystem {
                        ids,
                        bytes,
                        permanent: self.cleaner_permanent,
                        includes_recycle_bin,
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
                self.persist_settings();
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
                        let non_recycle_mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let (recycle_ids, other_ids) =
                                        split_cleaner_target_ids(&ids);
                                    let mut combined = CleanOutcome::default();

                                    // Always empty existing Recycle Bin FIRST so files moved to
                                    // Recycle Bin by other targets remain safely recoverable!
                                    if !recycle_ids.is_empty() {
                                        let rb_out = cleaner::clean_system_targets(
                                            &recycle_ids,
                                            DeleteMode::Permanent,
                                        );
                                        if rb_out.items_removed > 0 || rb_out.bytes_reclaimed > 0 {
                                            audit::record_audit(
                                                "cleaner",
                                                "empty_recycle_bin",
                                                "Windows Recycle Bin".to_string(),
                                                rb_out.items_removed,
                                                rb_out.bytes_reclaimed,
                                                rb_out.skipped_locked,
                                                None,
                                            );
                                        }
                                        combined.items_removed += rb_out.items_removed;
                                        combined.bytes_reclaimed += rb_out.bytes_reclaimed;
                                        combined.skipped_locked += rb_out.skipped_locked;
                                        combined.errors.extend(rb_out.errors);
                                    }

                                    // Clean all other selected targets strictly honoring `cleaner_permanent`.
                                    if !other_ids.is_empty() {
                                        let other_out = cleaner::clean_system_targets(
                                            &other_ids,
                                            non_recycle_mode,
                                        );
                                        if other_out.items_removed > 0
                                            || other_out.bytes_reclaimed > 0
                                        {
                                            audit::record_audit(
                                                "cleaner",
                                                if permanent {
                                                    "permanent_delete"
                                                } else {
                                                    "recycle_bin"
                                                },
                                                format!("System/GPU ({})", other_ids.join(", ")),
                                                other_out.items_removed,
                                                other_out.bytes_reclaimed,
                                                other_out.skipped_locked,
                                                None,
                                            );
                                        }
                                        combined.items_removed += other_out.items_removed;
                                        combined.bytes_reclaimed += other_out.bytes_reclaimed;
                                        combined.skipped_locked += other_out.skipped_locked;
                                        combined.errors.extend(other_out.errors);
                                    }

                                    Ok(combined)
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
                    if let Err(e) = platform::open_url_safe(&url) {
                        return self.push_toast(true, false, e);
                    }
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

                self.update_cancel.store(true, Ordering::SeqCst);
                self.update_gen = self.update_gen.saturating_add(1);
                let gen = self.update_gen;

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
                        let res = tokio::task::spawn_blocking(move || {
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
                        .map_err(|e| format!("Download worker panicked: {e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::UpdateDownloadFinished(g, r),
                )
            }
            Message::CancelUpdateDownload => {
                self.update_cancel.store(true, Ordering::SeqCst);
                self.update_gen = self.update_gen.saturating_add(1);
                self.update_downloading = false;
                self.update_progress = None;
                Task::none()
            }
            Message::UpdateDownloadFinished(gen, res) => {
                if gen != self.update_gen {
                    return Task::none();
                }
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
            Message::QaCaptureTrigger => window::latest().and_then(|id| {
                window::screenshot(id).map(Message::QaScreenshotCaptured)
            }),
            Message::QaScreenshotCaptured(shot) => {
                if let Some(ref out_path) = self.qa_capture_path {
                    if let Some(parent) = out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Ok(file) = std::fs::File::create(out_path) {
                        let w = std::io::BufWriter::new(file);
                        let mut enc = png::Encoder::new(w, shot.size.width, shot.size.height);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        if let Ok(mut writer) = enc.write_header() {
                            let _ = writer.write_image_data(&shot.rgba);
                        }
                    }
                }
                iced::exit()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let l = self.lang;

        // === 1. ULTRA-SLIM TELEMETRY ICON RAIL (62px) WITH TOOLTIPS ===
        let nav_items: [NavRailSpec; 5] = [
            (
                NavTab::Analyzer,
                SAGE_JADE,
                icons::drive,
                "Phân tích Ổ đĩa ($MFT)",
                "Disk Analyzer ($MFT)",
            ),
            (
                NavTab::Cleaner,
                MINT_SLATE,
                icons::sparkles,
                "Dọn rác Hệ thống & GPU",
                "System & GPU Cleaner",
            ),
            (
                NavTab::Dev,
                WARM_AMBER,
                icons::terminal,
                "Dọn Dự án Lập trình",
                "Developer Hygiene",
            ),
            (
                NavTab::Dedup,
                SOFT_VIOLET,
                icons::dedup,
                "Tìm File Trùng BLAKE3",
                "BLAKE3 Duplicate Finder",
            ),
            (
                NavTab::Uninstaller,
                MUTED_CORAL,
                icons::uninstall,
                "Gỡ Cài Đặt Sạch Tàn Dư",
                "Deep Uninstaller",
            ),
        ];

        let mut rail_icons = column![].spacing(10).align_x(Alignment::Center);
        for (tab, accent, icon_fn, tip_vi, tip_en) in nav_items {
            let active = self.active_tab == tab;
            let btn = tooltip(
                button(icon_fn(
                    19.0,
                    if active {
                        accent
                    } else {
                        theme::with_alpha(accent, 0.72)
                    },
                ))
                    .width(Length::Fixed(42.0))
                    .height(Length::Fixed(42.0))
                    .padding(11)
                    .style(theme::nav_icon_btn(active, accent))
                    .on_press(Message::SetTab(tab)),
                container(text(l.t(tip_vi, tip_en)).size(11.5).font(INTER_MEDIUM))
                    .padding([5, 10])
                    .style(theme::tooltip_style),
                tooltip::Position::Right,
            )
            .gap(8.0);

            let indicator = container(space::horizontal())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(if active { 22.0 } else { 0.0 }))
                .style(move |_| container::Style {
                    background: Some(Background::Color(accent)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            rail_icons = rail_icons.push(
                row![
                    space::horizontal().width(Length::Fixed(10.0)),
                    btn,
                    space::horizontal(),
                    indicator
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
            );
        }

        let settings_btn = tooltip(
            button(icons::settings(
                19.0,
                if self.active_tab == NavTab::Settings {
                    SAGE_JADE
                } else {
                    TEXT_SECONDARY
                },
            ))
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(42.0))
            .padding(11)
            .style(theme::nav_icon_btn(
                self.active_tab == NavTab::Settings,
                SAGE_JADE,
            ))
            .on_press(Message::SetTab(NavTab::Settings)),
            container(
                text(l.t("Nhật ký An toàn & Cài đặt", "Safety Audit & Settings"))
                    .size(11.5)
                    .font(INTER_MEDIUM),
            )
            .padding([5, 10])
            .style(theme::tooltip_style),
            tooltip::Position::Right,
        )
        .gap(8.0);

        let left_rail = container(
            column![
                container(text("•••").size(13).color(TEXT_MUTED))
                    .padding([16, 0])
                    .center_x(Length::Fill),
                space::vertical(),
                rail_icons,
                space::vertical(),
                tooltip(
                    button(
                        text(l.code())
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(TEXT_SECONDARY)
                            .width(Length::Fill)
                            .align_x(Alignment::Center)
                    )
                    .width(Length::Fixed(42.0))
                    .padding([6, 0])
                    .style(theme::ghost_pill_btn)
                    .on_press(Message::ToggleLang),
                    container(
                        text(l.t("Đổi ngôn ngữ (VI/EN)", "Switch Language (VI/EN)"))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 10])
                    .style(theme::tooltip_style),
                    tooltip::Position::Right,
                )
                .gap(8.0),
                settings_btn,
            ]
            .spacing(10)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 14.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .height(Length::Fill),
        )
        .width(Length::Fixed(62.0))
        .height(Length::Fill)
        .style(theme::rail_style);

        // === 2. FLOATING ROUNDED TOP PILL HEADER (SUPPORTS ALL DRIVES) ===
        let mut drive_pills = row![].spacing(6).align_y(Alignment::Center);
        for d in &self.drives {
            let is_active_drive = self
                .arena
                .as_ref()
                .map(|a| {
                    a.is_drive_root()
                        && a.root_path.eq_ignore_ascii_case(&d.letter)
                })
                .unwrap_or(false);
            let dot = container(space::horizontal())
                .width(Length::Fixed(6.5))
                .height(Length::Fixed(6.5))
                .style(move |_| container::Style {
                    background: Some(Background::Color(if is_active_drive {
                        SAGE_JADE
                    } else {
                        TEXT_MUTED
                    })),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let pill = button(
                row![
                    dot,
                    text(format!("{} {}", d.letter, format_media_label(d.media_type)))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                        .color(if is_active_drive {
                            TEXT_PRIMARY
                        } else {
                            TEXT_SECONDARY
                        }),
                    text(format_bytes(d.total_bytes))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(TEXT_MUTED),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(theme::drive_pill_btn(is_active_drive))
            .on_press_maybe((!self.scanning).then(|| Message::StartScan(d.root_path.clone())));

            drive_pills = drive_pills.push(pill);
        }

        let drives_strip = scrollable(drive_pills)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            ))
            .style(theme::aurora_scrollable_style);

        let mft_pill: Element<'_, Message> = if self.elevation.is_elevated {
            let timing = self
                .arena
                .as_ref()
                .map(|a| format!(" · {}", format_duration(a.elapsed_ms)))
                .unwrap_or_default();
            container(
                row![
                    icons::zap(12.5, MINT_SLATE),
                    text(format!("MFT TURBO{timing}"))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(MINT_SLATE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::pill_badge_style(MINT_SLATE))
            .into()
        } else {
            button(
                row![
                    icons::shield(13.0, WARM_AMBER),
                    text(l.t("Bật MFT Turbo (Admin)", "Enable MFT Turbo (Admin)"))
                        .size(11.5)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(WARM_AMBER))
            .on_press(Message::TriggerElevate)
            .into()
        };

        let update_pill: Element<'_, Message> = if let Some(ref info) = self.update_available {
            tooltip(
                button(
                    row![
                        icons::update_up(13.0, MINT_SLATE),
                        text(format!("v{}", info.version))
                            .size(11.5)
                            .font(MONO_MEDIUM),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(theme::accent_soft_btn(MINT_SLATE))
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
                .style(theme::tooltip_style),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        };

        let header_content = row![
            icons::brand_orb(26.0),
            text("MinClean")
                .size(15)
                .font(INTER_BOLD)
                .color(TEXT_PRIMARY),
            space::horizontal().width(Length::Fixed(6.0)),
            container(drives_strip).max_width(570.0),
            tooltip(
                button(icons::folder(14.0, TEXT_SECONDARY))
                    .padding([6, 8])
                    .style(theme::ghost_pill_btn)
                    .on_press_maybe((!self.scanning).then_some(Message::PickScanFolder)),
                container(text(l.t("Quét thư mục tùy chọn", "Scan Custom Folder")).size(11))
                    .padding([4, 8])
                    .style(theme::tooltip_style),
                tooltip::Position::Bottom,
            ),
            mft_pill,
            update_pill,
            mouse_area(
                space::horizontal()
                    .width(Length::Fill)
                    .height(Length::Fixed(36.0))
            )
            .on_press(Message::TitleBarPress),
            row![
                button(icons::minimize(13.0, TEXT_SECONDARY))
                    .padding([7, 9])
                    .style(theme::win_control_btn(false))
                    .on_press(Message::MinimizeWindow),
                button(icons::maximize(12.5, TEXT_SECONDARY))
                    .padding([7, 9])
                    .style(theme::win_control_btn(false))
                    .on_press(Message::ToggleMaximizeWindow),
                button(icons::close(13.0, TEXT_SECONDARY))
                    .padding([7, 9])
                    .style(theme::win_control_btn(true))
                    .on_press(Message::CloseWindow),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let top_header = container(header_content)
            .width(Length::Fill)
            .padding([7, 14])
            .style(theme::header_pill_bar_style);

        // === 3. ACTIVE WORKSPACE VIEW ===
        let body_view: Element<'_, Message> = match self.active_tab {
            NavTab::Analyzer => views::analyzer::view(self),
            NavTab::Cleaner => views::cleaner::view(self),
            NavTab::Dev => views::dev_hygiene::view(self),
            NavTab::Dedup => views::dedup::view(self),
            NavTab::Uninstaller => views::uninstaller::view(self),
            NavTab::Settings => views::settings::view(self),
        };

        let right_workspace = column![top_header, body_view]
            .spacing(16)
            .padding([12, 20])
            .width(Length::Fill)
            .height(Length::Fill);

        let base_shell = container(row![left_rail, right_workspace].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::root_bg_style);

        // === 4. LAYERED OVERLAYS (ALL OPAQUE SO CLICKS NEVER BLEED THROUGH!) ===
        let mut layers: Vec<Element<'_, Message>> = vec![base_shell.into()];

        if let Some(nid) = self.context_node_id {
            if let Some(ref ar) = self.arena {
                if let Some(n) = ar.nodes.get(nid as usize) {
                    let path = ar.full_path(nid);
                    let name = ar.node_name(nid).to_string();
                    let sz = n.effective_size(self.use_logical);
                    let ctx_card = opaque(
                        container(
                            column![
                                row![
                                    column![
                                        text(name).size(15).font(INTER_BOLD).color(TEXT_PRIMARY),
                                        text(path.clone())
                                            .size(11)
                                            .font(MONO_MEDIUM)
                                            .color(TEXT_MUTED),
                                    ]
                                    .spacing(3)
                                    .width(Length::Fill),
                                    text(format_bytes(sz))
                                        .size(14)
                                        .font(MONO_MEDIUM)
                                        .color(SAGE_JADE),
                                    button(icons::close(14.0, TEXT_SECONDARY))
                                        .padding(6)
                                        .style(theme::win_control_btn(false))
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
                                            .style(theme::accent_soft_btn(SAGE_JADE))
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
                                    .style(theme::ghost_pill_btn)
                                    .on_press(Message::OpenInExplorer(path.clone())),
                                    button(
                                        text(l.t("Mở Terminal", "Terminal"))
                                            .size(12)
                                            .font(INTER_MEDIUM),
                                    )
                                    .padding([8, 14])
                                    .style(theme::ghost_pill_btn)
                                    .on_press(Message::OpenInTerminal(path.clone())),
                                    button(
                                        text(l.t("Sao chép đường dẫn", "Copy Path"))
                                            .size(12)
                                            .font(INTER_MEDIUM),
                                    )
                                    .padding([8, 14])
                                    .style(theme::ghost_pill_btn)
                                    .on_press(Message::CopyPath(path)),
                                    space::horizontal(),
                                    button(text("Recycle Bin").size(12).font(INTER_SEMIBOLD))
                                        .padding([8, 14])
                                        .style(theme::accent_soft_btn(WARM_AMBER))
                                        .on_press(Message::RequestDeleteNode(nid, false)),
                                    button(
                                        text(l.t("Xóa vĩnh viễn", "Permanent"))
                                            .size(12)
                                            .font(INTER_SEMIBOLD),
                                    )
                                    .padding([8, 14])
                                    .style(theme::danger_cta_btn)
                                    .on_press(Message::RequestDeleteNode(nid, true)),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                            ]
                            .spacing(16),
                        )
                        .max_width(700.0)
                        .padding(20)
                        .style(theme::modal_card_style),
                    );

                    layers.push(
                        opaque(
                            mouse_area(
                                container(ctx_card)
                                    .width(Length::Fill)
                                    .height(Length::Fill)
                                    .center_x(Length::Fill)
                                    .center_y(Length::Fill)
                                    .style(theme::modal_backdrop_style),
                            )
                            .on_press(Message::CloseNodeContext),
                        ),
                    );
                }
            }
        }

        if let Some(modal) = views::uninstaller::leftover_modal(self) {
            layers.push(modal);
        }

        if let Some(modal) = views::update_modal::view(self) {
            layers.push(modal);
        }

        if let Some(ref confirm) = self.pending_confirm {
            let (title, detail, bytes, permanent, mixed_recycle_bin, only_recycle_bin) =
                match confirm {
                    PendingConfirm::DeleteAnalyzerNode {
                        name,
                        path,
                        bytes,
                        permanent,
                        ..
                    } => (name.clone(), path.clone(), *bytes, *permanent, false, false),
                    PendingConfirm::CleanSystem {
                        ids,
                        bytes,
                        permanent,
                        includes_recycle_bin,
                    } => (
                        l.t("Xác nhận dọn Cache Hệ thống & GPU", "Confirm System & GPU Cleanup")
                            .to_string(),
                        format!("{} {}", ids.len(), l.t("nhóm đã chọn", "targets selected")),
                        *bytes,
                        *permanent,
                        !*permanent && *includes_recycle_bin && ids.len() > 1,
                        !*permanent && *includes_recycle_bin && ids.len() == 1,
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
                        false,
                        false,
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
                        false,
                        false,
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
                        false,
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
                        false,
                        false,
                    ),
                };

            let is_destructive = permanent || only_recycle_bin;
            let warn_banner = if matches!(confirm, PendingConfirm::ClearAuditLog) {
                l.t("Không thể hoàn tác thao tác xóa nhật ký", "This action cannot be undone")
                    .to_string()
            } else if only_recycle_bin {
                format!(
                    "{} · {}",
                    l.t(
                        "Thùng rác Windows sẽ được làm trống vĩnh viễn (không thể hoàn tác)",
                        "Windows Recycle Bin will be permanently emptied (cannot be undone)"
                    ),
                    format_bytes(bytes)
                )
            } else if mixed_recycle_bin {
                format!(
                    "{} · {}",
                    l.t(
                        "Thùng rác hiện có sẽ dọn vĩnh viễn trước; các mục Temp/Cache khác vẫn chuyển an toàn vào Recycle Bin",
                        "Existing Recycle Bin will empty first; other Temp/Cache targets still move safely to Recycle Bin"
                    ),
                    format_bytes(bytes)
                )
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

            let banner_color = if is_destructive {
                MUTED_CORAL
            } else if mixed_recycle_bin {
                WARM_AMBER
            } else {
                MINT_SLATE
            };

            let card = opaque(
                container(
                    column![
                        text(title).size(15).font(INTER_BOLD).color(TEXT_PRIMARY),
                        text(detail).size(12).font(MONO_MEDIUM).color(TEXT_SECONDARY),
                        container(text(warn_banner).size(12).color(banner_color))
                            .width(Length::Fill)
                            .padding([10, 14])
                            .style(theme::aurora_card_accent(banner_color)),
                        row![
                            space::horizontal(),
                            button(text(l.t("Hủy", "Cancel")).size(12.5).font(INTER_MEDIUM))
                                .padding([8, 16])
                                .style(theme::ghost_pill_btn)
                                .on_press(Message::CancelConfirm),
                            button(text(l.t("Xác nhận", "Confirm")).size(12.5).font(INTER_BOLD))
                                .padding([8, 20])
                                .style(if is_destructive {
                                    theme::danger_cta_btn
                                        as fn(&Theme, button::Status) -> button::Style
                                } else {
                                    theme::aurora_cta_btn
                                })
                                .on_press(Message::ConfirmExecute),
                        ]
                        .spacing(10),
                    ]
                    .spacing(14),
                )
                .max_width(500.0)
                .padding(22)
                .style(theme::modal_card_style),
            );

            layers.push(opaque(
                mouse_area(
                    container(card)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .style(theme::modal_backdrop_style),
                )
                .on_press(Message::CancelConfirm),
            ));
        }

        // === BUSY EXECUTION OVERLAY (PREVENTS DOUBLE-EXECUTION & FREEZE ILLUSION) ===
        if self.busy_modal {
            let busy_card = container(
                row![
                    icons::brand_orb(28.0),
                    column![
                        text(self.busy_label.clone())
                            .size(13.5)
                            .font(INTER_SEMIBOLD)
                            .color(TEXT_PRIMARY),
                        text(l.t(
                            "Vui lòng đợi tác vụ hệ thống hoàn tất...",
                            "Please wait for filesystem operation to finish..."
                        ))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                    ]
                    .spacing(3),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
            )
            .padding([18, 24])
            .style(theme::modal_card_style);

            layers.push(opaque(
                container(busy_card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style),
            ));
        }

        if let Some(ref t_msg) = self.toast {
            let accent = if t_msg.is_error {
                MUTED_CORAL
            } else if t_msg.is_warning {
                WARM_AMBER
            } else {
                MINT_SLATE
            };
            let toast_pill = button(
                row![
                    icons::shield(14.0, accent),
                    text(t_msg.message.clone()).size(12).color(TEXT_PRIMARY),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 16])
            .style(move |_, _| button::Style {
                background: Some(Background::Color(Color::from_rgba(0.095, 0.122, 0.118, 0.96))),
                border: Border {
                    color: theme::with_alpha(accent, 0.52),
                    width: 1.0,
                    radius: border::Radius::from(12.0),
                },
                ..Default::default()
            })
            .on_press(Message::DismissToast);

            layers.push(
                container(toast_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End)
                    .padding(22)
                    .into(),
            );
        }

        // === 5. 8-DIRECTION FRAMELESS WINDOW RESIZE HANDLES ===
        layers.push(build_frameless_resize_handles());

        stack(layers).width(Length::Fill).height(Length::Fill).into()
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

/// Applies native Windows 11 DWM rounded corners & dark immersive chrome to the frameless Iced window.
#[cfg(windows)]
fn apply_windows11_dwm_chrome(window: &dyn window::Window) {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };

    if let Ok(handle) = window.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            let hwnd = win32.hwnd.get() as *mut std::ffi::c_void;
            unsafe {
                let dark: i32 = 1;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &dark as *const _ as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                let round: i32 = DWMWCP_ROUND;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &round as *const _ as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }
    }
}

#[cfg(not(windows))]
fn apply_windows11_dwm_chrome(_window: &dyn window::Window) {}

/// Separates `win_recycle_bin` from other cleaner target IDs so emptying the Recycle Bin
/// never silently forces Temp/Cache targets into `DeleteMode::Permanent`.
fn split_cleaner_target_ids(ids: &[String]) -> (Vec<String>, Vec<String>) {
    let mut recycle_ids = Vec::new();
    let mut other_ids = Vec::new();
    for id in ids {
        if id == "win_recycle_bin" {
            recycle_ids.push(id.clone());
        } else {
            other_ids.push(id.clone());
        }
    }
    (recycle_ids, other_ids)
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

    #[test]
    fn splits_recycle_bin_from_other_cleaner_targets() {
        let ids = vec![
            "win_user_temp".to_string(),
            "win_recycle_bin".to_string(),
            "gpu_nvidia".to_string(),
        ];
        let (rb, others) = split_cleaner_target_ids(&ids);
        assert_eq!(rb, vec!["win_recycle_bin"]);
        assert_eq!(others, vec!["win_user_temp", "gpu_nvidia"]);
    }
}
