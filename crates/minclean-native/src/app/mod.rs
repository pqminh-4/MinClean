mod actions;
mod analyzer_ctrl;
mod chrome;
mod cleaner_ctrl;
mod dedup_ctrl;
mod dev_ctrl;
mod types;
mod uninstaller_ctrl;
mod updater_ctrl;

pub use types::*;

use crate::i18n::Lang;
use crate::theme::{self, Palette, ThemeMode};
use iced::event::{self, Event, Status};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{operation, scrollable, Id};
use iced::{window, Element, Subscription, Task, Theme};
use minclean_core::audit::{self, AuditEntry};
use minclean_core::cleaner::{self, CleanerTargetDto, DevArtifactDto, GlobalDevCacheDto};
use minclean_core::dedup::{DedupProgress, DedupResultDto};
use minclean_core::platform::{self, DriveInfo, ElevationStatus};
use minclean_core::scanner::arena::{ExtensionStat, FileArena};
use minclean_core::scanner::ScanProgress;
use minclean_core::settings::{self, AppSettings};
use minclean_core::uninstaller::{self, InstalledAppDto, LeftoverScanReport, RegBackupInfo};
use minclean_core::updater::{self, InstallKind, UpdateDownloadProgress, UpdateInfo};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct MinCleanApp {
    pub lang: Lang,
    pub theme_mode: ThemeMode,
    pub system_light: bool,
    pub window_maximized: bool,
    pub active_tab: NavTab,
    pub elevation: ElevationStatus,
    pub drives: Vec<DriveInfo>,
    pub drives_loading: bool,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
    pub dry_run_report: Option<DryRunReport>,
    pub pending_confirm: Option<PendingConfirm>,
    pub busy_modal: bool,
    pub busy_label: String,
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    last_title_click: Option<Instant>,

    // Analyzer
    pub arena: Option<Arc<FileArena>>,
    pub current_node_id: u32,
    pub hovered_node_id: Option<u32>,
    pub context_node_id: Option<u32>,
    pub viz_mode: VizMode,
    pub analyzer_view_mode: AnalyzerViewMode,
    pub use_logical: bool,
    pub analyzer_sort: AnalyzerSort,
    pub analyzer_limit: usize,
    pub analyzer_filter: String,
    pub analyzer_selected: HashSet<u32>,
    pub analyzer_permanent: bool,
    pub cached_largest_files: Vec<u32>,
    pub cached_folders_order: Vec<(usize, u32, u64)>,
    pub cached_extension_stats: Vec<ExtensionStat>,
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
    pub dev_filter: String,
    pub dev_ecosystem_filter: Option<String>,
    pub dev_roots: Vec<String>,
    pub dev_artifacts: Vec<DevArtifactDto>,
    pub dev_global_caches: Vec<GlobalDevCacheDto>,
    pub dev_global_caches_loaded: bool,
    pub dev_global_caches_loading: bool,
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
    pub uninst_leftover_scanning: bool,
    pub uninst_batch_selected: HashSet<String>,
    pub uninst_batch_queue: Vec<InstalledAppDto>,
    pub uninst_search: String,
    pub uninst_sort: UninstSort,
    pub uninst_filter: UninstFilter,
    pub leftover_report: Option<LeftoverScanReport>,
    pub leftover_selected: HashSet<String>,

    // Settings & Audit
    pub custom_exclusions: Vec<String>,
    pub lifetime_reclaimed_bytes: u64,
    pub audit_entries: Vec<AuditEntry>,
    pub audit_limit: usize,
    pub reg_backups: Vec<RegBackupInfo>,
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
    pub qa_capture_path: Option<PathBuf>,
}

impl MinCleanApp {
    pub fn palette(&self) -> Palette {
        self.theme_mode.palette_with_system(self.system_light)
    }

    pub fn boot() -> (Self, Task<Message>) {
        let elevation = platform::get_elevation_status();
        let system_light = platform::detect_windows_light_theme();
        let saved = settings::load_settings();
        let audit_entries = audit::read_audit_history();
        let audit_sum: u64 = audit_entries.iter().map(|e| e.bytes_reclaimed).sum();
        let lifetime_reclaimed_bytes = saved.lifetime_reclaimed_bytes.max(audit_sum);
        let reg_backups = uninstaller::list_reg_backups();
        let install_kind = updater::detect_install_kind();
        let now_ts = unix_now_secs();
        let should_auto_check = updater::should_auto_check(&saved, now_ts);

        let (cli_scan_path, qa_capture_path, qa_theme_override, qa_tab_override) =
            parse_boot_cli_args();

        let theme_mode =
            qa_theme_override.unwrap_or_else(|| ThemeMode::from_setting(&saved.theme_mode));
        let active_tab = qa_tab_override.unwrap_or(NavTab::Analyzer);

        let mut app = Self {
            lang: Lang::from_code(&saved.lang),
            theme_mode,
            system_light,
            window_maximized: false,
            active_tab,
            elevation,
            drives: Vec::new(),
            drives_loading: true,
            toast: None,
            toast_seq: 0,
            dry_run_report: None,
            pending_confirm: None,
            busy_modal: false,
            busy_label: String::new(),
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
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
            analyzer_view_mode: AnalyzerViewMode::Folders,
            use_logical: saved.use_logical,
            analyzer_sort: AnalyzerSort::Size,
            analyzer_limit: 120,
            analyzer_filter: String::new(),
            analyzer_selected: HashSet::new(),
            analyzer_permanent: false,
            cached_largest_files: Vec::new(),
            cached_folders_order: Vec::new(),
            cached_extension_stats: Vec::new(),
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
            dev_filter: String::new(),
            dev_ecosystem_filter: None,
            dev_roots: saved.dev_roots,
            dev_artifacts: Vec::new(),
            dev_global_caches: Vec::new(),
            dev_global_caches_loaded: false,
            dev_global_caches_loading: false,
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
            uninst_leftover_scanning: false,
            uninst_batch_selected: HashSet::new(),
            uninst_batch_queue: Vec::new(),
            uninst_search: String::new(),
            uninst_sort: UninstSort::Size,
            uninst_filter: UninstFilter::All,
            leftover_report: None,
            leftover_selected: HashSet::new(),

            custom_exclusions: saved.custom_exclusions,
            lifetime_reclaimed_bytes,
            audit_entries,
            audit_limit: 40,
            reg_backups,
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
        let drives_task = Self::refresh_drives_task();
        let quick_junk_task = Task::perform(
            async {
                tokio::task::spawn_blocking(cleaner::scan_system_cleaner_targets)
                    .await
                    .unwrap_or_default()
            },
            Message::SystemJunkLoaded,
        );
        let cleanup_old_task = Task::perform(
            async {
                let _ = tokio::task::spawn_blocking(updater::cleanup_stale_update_artifacts).await;
            },
            |_| Message::ApplyWin11Chrome(None),
        );

        let mut boot_tasks = vec![chrome_task, drives_task, quick_junk_task, cleanup_old_task];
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

    pub(super) fn persist_settings(&mut self) {
        // Never overwrite user's persisted theme when running automated --qa-capture overrides.
        if self.qa_capture_path.is_some() {
            return;
        }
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
            theme_mode: self.theme_mode.as_setting().to_string(),
            lifetime_reclaimed_bytes: self.lifetime_reclaimed_bytes,
            blur_mode: self.blur_mode.clone(),
            backdrop_frost_pct: self.backdrop_frost_pct,
            menu_expanded_frost_pct: self.menu_expanded_frost_pct,
            dock_pinned: self.dock_pinned,
        };
        if let Err(e) = settings::save_settings(&s) {
            self.toast_seq = self.toast_seq.saturating_add(1);
            self.toast = Some(Toast {
                seq: self.toast_seq,
                is_error: false,
                is_warning: true,
                message: format!(
                    "{}: {}",
                    self.lang
                        .t("Không thể lưu cài đặt", "Could not save settings"),
                    crate::i18n::localize_core_error(self.lang, &e)
                ),
            });
        }
    }

    pub fn title(&self) -> String {
        "MinClean".to_string()
    }

    pub fn theme(&self) -> Theme {
        theme::studio_theme(self.theme_mode, self.system_light)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let key_sub = if self.palette_open {
            event::listen_with(handle_palette_key_event)
        } else {
            event::listen_with(handle_global_key_event)
        };

        let mut subs = vec![
            key_sub,
            window::close_requests().map(Message::WindowCloseRequested),
        ];
        if self.qa_capture_path.is_none() {
            subs.push(crate::ipc::ipc_subscription().map(Message::IpcHandoff));
        }
        if self.scanning || self.dedup_scanning || self.update_downloading {
            subs.push(iced::time::every(Duration::from_millis(65)).map(|_| Message::TickProgress));
        }
        // Periodic 6-hour auto-update cooldown check (evaluated every 30 min for sleep resilience)
        if self.auto_check_updates && self.qa_capture_path.is_none() {
            subs.push(
                iced::time::every(Duration::from_secs(30 * 60))
                    .map(|_| Message::PeriodicUpdateTick),
            );
        }
        Subscription::batch(subs)
    }

    pub(super) fn push_toast(
        &mut self,
        is_error: bool,
        is_warning: bool,
        msg: impl Into<String>,
    ) -> Task<Message> {
        let raw = msg.into();
        let message = if is_error || is_warning {
            crate::i18n::localize_core_error(self.lang, &raw)
        } else {
            raw
        };
        self.toast_seq = self.toast_seq.saturating_add(1);
        let seq = self.toast_seq;
        self.toast = Some(Toast {
            seq,
            is_error,
            is_warning,
            message,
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
            Message::ToggleMaximizeWindow => window::latest().and_then(|id| {
                Task::batch([
                    window::toggle_maximize(id),
                    window::is_maximized(id).map(Message::WindowMaximizedKnown),
                ])
            }),
            Message::WindowMaximizedKnown(maxed) => {
                self.window_maximized = maxed;
                Task::none()
            }
            Message::CloseWindow => {
                self.cancel_all_workers_and_persist();
                window::latest().and_then(window::close)
            }
            Message::WindowCloseRequested(id) => {
                self.cancel_all_workers_and_persist();
                window::close(id)
            }
            Message::ApplyWin11Chrome(Some(id)) => {
                let is_dark = self.theme_mode.is_dark_with_system(self.system_light);
                Task::batch([
                    window::run(id, move |win| {
                        chrome::apply_windows11_dwm_chrome(win, is_dark);
                    })
                    .discard(),
                    window::is_maximized(id).map(Message::WindowMaximizedKnown),
                ])
            }
            Message::ApplyWin11Chrome(None) => Task::none(),
            Message::FileDropped(path) => {
                let target_dir = if path.is_file() {
                    path.parent().map(PathBuf::from).unwrap_or(path)
                } else {
                    path
                };
                let path_str = target_dir.to_string_lossy().into_owned();
                match self.active_tab {
                    NavTab::Dev => {
                        if !self
                            .dev_roots
                            .iter()
                            .any(|x| x.to_lowercase() == path_str.to_lowercase())
                        {
                            self.dev_roots.push(path_str.clone());
                            self.persist_settings();
                        }
                        self.push_toast(
                            false,
                            false,
                            format!(
                                "{}: {path_str}",
                                self.lang.t("Đã thêm thư mục dự án", "Added project folder")
                            ),
                        )
                    }
                    NavTab::Dedup => {
                        if !self
                            .dedup_roots
                            .iter()
                            .any(|x| x.to_lowercase() == path_str.to_lowercase())
                        {
                            self.dedup_roots.push(path_str.clone());
                            self.persist_settings();
                        }
                        self.push_toast(
                            false,
                            false,
                            format!(
                                "{}: {path_str}",
                                self.lang
                                    .t("Đã thêm thư mục quét trùng", "Added dedup folder")
                            ),
                        )
                    }
                    _ => self.update(Message::StartScan(path_str)),
                }
            }
            Message::IpcHandoff(opt_scan) => {
                let focus_task = window::latest().and_then(|id| {
                    Task::batch([window::minimize(id, false), window::gain_focus(id)])
                });
                if let Some(raw_path) = opt_scan {
                    if let Some(clean) = normalize_cli_scan_path(&raw_path) {
                        return Task::batch([focus_task, self.update(Message::StartScan(clean))]);
                    }
                }
                focus_task
            }
            Message::KeyTab(reverse) => {
                if reverse {
                    operation::focus_previous()
                } else {
                    operation::focus_next()
                }
            }
            Message::KeyEscape => self.handle_key_escape(),
            Message::KeyZoomOut => {
                if self.active_tab == NavTab::Analyzer
                    && self.pending_confirm.is_none()
                    && self.dry_run_report.is_none()
                    && self.context_node_id.is_none()
                    && !self.palette_open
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
            Message::KeyFocusSearch => match self.active_tab {
                NavTab::Analyzer if self.arena.is_some() => {
                    operation::focus(Id::new(ANALYZER_SEARCH_ID))
                }
                NavTab::Dev => operation::focus(Id::new(DEV_SEARCH_ID)),
                NavTab::Uninstaller => operation::focus(Id::new(UNINST_SEARCH_ID)),
                _ => Task::none(),
            },
            Message::ToggleCommandPalette => {
                if self.busy_modal {
                    return Task::none();
                }
                self.palette_open = !self.palette_open;
                if self.palette_open {
                    self.palette_query.clear();
                    self.palette_selected = 0;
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
                let count = self.filtered_palette_commands().len();
                if count > 0 {
                    let next = (self.palette_selected as i32 + delta).rem_euclid(count as i32);
                    self.palette_selected = next as usize;
                    let rel_y = if count > 1 {
                        self.palette_selected as f32 / (count - 1) as f32
                    } else {
                        0.0
                    };
                    return operation::snap_to(
                        Id::new(PALETTE_SCROLL_ID),
                        scrollable::RelativeOffset { x: 0.0, y: rel_y },
                    );
                }
                Task::none()
            }
            Message::PaletteConfirmSelected => {
                if !self.palette_open {
                    return Task::none();
                }
                let cmds = self.filtered_palette_commands();
                if let Some(cmd) = cmds.get(self.palette_selected).cloned() {
                    return self.update(Message::ExecutePaletteAction(cmd.action));
                }
                Task::none()
            }
            Message::ExecutePaletteAction(act) => self.execute_palette_action(act),

            // === GLOBAL NAVIGATION & PREFS ===
            Message::SetTab(tab) => {
                self.active_tab = tab;
                self.context_node_id = None;
                match tab {
                    NavTab::Uninstaller
                        if self.installed_apps.is_empty() && !self.uninst_loading =>
                    {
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
            Message::SetThemeMode(mode) => {
                self.system_light = platform::detect_windows_light_theme();
                self.theme_mode = mode;
                self.persist_settings();
                window::latest().map(Message::ApplyWin11Chrome)
            }
            Message::ToggleThemeMode => {
                self.system_light = platform::detect_windows_light_theme();
                self.theme_mode = self.theme_mode.toggle_with_system(self.system_light);
                self.persist_settings();
                window::latest().map(Message::ApplyWin11Chrome)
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
            Message::CloseDryRunModal => {
                self.dry_run_report = None;
                Task::none()
            }
            Message::ProceedDryRun => {
                let proceed = self.dry_run_report.take().and_then(|r| r.proceed);
                match proceed {
                    Some(DryRunProceed::CleanSystem) => self.update(Message::RequestCleanSystem),
                    Some(DryRunProceed::DeleteAnalyzerSelection { permanent }) => {
                        self.analyzer_permanent = permanent;
                        self.update(Message::RequestDeleteSelectedNodes)
                    }
                    None => Task::none(),
                }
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
                    self.lang.t("Đã sao chép lệnh CLI", "Copied CLI command")
                );
                let toast_task = self.push_toast(false, false, msg);
                Task::batch([iced::clipboard::write(cmd), toast_task])
            }

            // === TICK PROGRESS ===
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

            // === ANALYZER ===
            msg @ (Message::StartScan(_)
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
            | Message::ZoomOut
            | Message::AnalyzerFilterChanged(_)
            | Message::ToggleAnalyzerSelect(_)
            | Message::ClearAnalyzerSelection
            | Message::ToggleAnalyzerPermanent
            | Message::PreviewAnalyzerSelection
            | Message::AnalyzerPreviewReady(_)
            | Message::RequestDeleteSelectedNodes
            | Message::VizHover(_)
            | Message::SunburstEvent(_)
            | Message::TreemapEvent(_)
            | Message::OpenNodeContext(_)
            | Message::CloseNodeContext
            | Message::RequestDeleteNode(_, _)
            | Message::JumpQuickClean
            | Message::ExportAnalyzerReport(_)
            | Message::ExportAnalyzerDone(_)) => self.handle_analyzer_message(msg),

            // === CLEANER ===
            msg @ (Message::ScanSystemJunk
            | Message::SystemJunkLoaded(_)
            | Message::ToggleCleanerTarget(_)
            | Message::ToggleSelectAllCleaner
            | Message::ToggleCleanerPermanent
            | Message::PreviewCleanSystem
            | Message::CleanerPreviewReady(_)
            | Message::RequestCleanSystem) => self.handle_cleaner_message(msg),

            // === DEV HYGIENE ===
            msg @ (Message::SetDevSubTab(_)
            | Message::DevFilterChanged(_)
            | Message::SetDevEcosystemFilter(_)
            | Message::PickDevRoot
            | Message::DevRootPicked(_)
            | Message::RemoveDevRoot(_)
            | Message::ScanDevProjects(_)
            | Message::DevProjectsLoaded(_)
            | Message::RefreshGlobalDevCaches
            | Message::DevGlobalCachesLoaded(_)
            | Message::SetDevStaleDays(_)
            | Message::ToggleDevPermanent
            | Message::ToggleDevSelect(_)
            | Message::ToggleSelectAllDev
            | Message::RequestCleanDev) => self.handle_dev_message(msg),

            // === BLAKE3 DEDUP ===
            msg @ (Message::PickDedupRoot
            | Message::DedupRootPicked(_)
            | Message::RemoveDedupRoot(_)
            | Message::SetDedupMinKb(_)
            | Message::ToggleDedupPermanent
            | Message::StartDedup
            | Message::CancelDedup
            | Message::DedupCompleted(_, _)
            | Message::SetDedupPolicy(_)
            | Message::ToggleDedupRemove(_, _)
            | Message::LoadMoreDedup
            | Message::RequestDedupTrash
            | Message::RequestDedupHardlink) => self.handle_dedup_message(msg),

            // === DEEP UNINSTALLER ===
            msg @ (Message::RefreshInstalledApps
            | Message::InstalledAppsLoaded(_)
            | Message::UninstSearchChanged(_)
            | Message::SetUninstSort(_)
            | Message::SetUninstFilter(_)
            | Message::RequestUninstallApp(_, _)
            | Message::LaunchAppUninstall(_, _)
            | Message::UninstallExited(_, _)
            | Message::ToggleUninstBatchSelect(_)
            | Message::ClearUninstBatchSelect
            | Message::RequestBatchUninstall
            | Message::ForceUninstallApp(_)
            | Message::ScanAppLeftovers(_, _)
            | Message::LeftoversLoaded(_)
            | Message::ToggleLeftoverSelect(_)
            | Message::ToggleSelectAllLeftovers
            | Message::CloseLeftoverModal
            | Message::ExecuteLeftoverClean) => self.handle_uninstaller_message(msg),

            // === CONFIRM MODAL & ACTION EXECUTION ===
            Message::CancelConfirm => {
                self.pending_confirm = None;
                Task::none()
            }
            Message::ConfirmExecute => self.handle_confirm_execute(),
            Message::ActionCompleted {
                module,
                deleted_node_ids,
                result,
            } => self.handle_action_completed(module, deleted_node_ids, result),

            // === SETTINGS & AUDIT ===
            Message::RestoreRegBackup(p) => {
                if let Err(e) = uninstaller::open_reg_backup_for_restore(&p) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::RequestDeleteRegBackup(p) => {
                self.pending_confirm = Some(PendingConfirm::DeleteRegBackup { path: p });
                Task::none()
            }
            Message::DeleteRegBackup(p) => match uninstaller::delete_reg_backup(&p) {
                Ok(()) => {
                    self.reg_backups = uninstaller::list_reg_backups();
                    self.push_toast(
                        false,
                        false,
                        self.lang
                            .t("Đã xóa bản sao lưu .reg.", "Deleted .reg backup."),
                    )
                }
                Err(e) => self.push_toast(true, false, e),
            },
            Message::OpenBackupFolder => {
                let dir = audit::backup_dir().to_string_lossy().into_owned();
                if let Err(e) = platform::open_in_explorer(&dir) {
                    return self.push_toast(true, false, e);
                }
                Task::none()
            }
            Message::LoadMoreAudit => {
                self.audit_limit = self.audit_limit.saturating_add(50);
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
                let dir_low = dir.to_lowercase();
                if !self
                    .custom_exclusions
                    .iter()
                    .any(|x| x.to_lowercase() == dir_low)
                {
                    self.custom_exclusions.push(dir);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::ExclusionFolderPicked(None) => Task::none(),
            Message::RemoveExclusionFolder(dir) => {
                let dir_low = dir.to_lowercase();
                self.custom_exclusions
                    .retain(|x| x.to_lowercase() != dir_low);
                self.persist_settings();
                Task::none()
            }

            // === AUTO-UPDATER ===
            msg @ (Message::ToggleAutoCheckUpdates
            | Message::ClearSkippedVersion
            | Message::PeriodicUpdateTick
            | Message::CheckForUpdates(_)
            | Message::UpdateCheckFinished { .. }
            | Message::OpenUpdateModal
            | Message::CloseUpdateModal
            | Message::SkipAvailableVersion
            | Message::OpenReleaseUrl(_)
            | Message::StartUpdateDownload
            | Message::CancelUpdateDownload
            | Message::UpdateDownloadFinished(_, _)) => self.handle_updater_message(msg),

            // === AUTOMATED QA SCREENSHOT ===
            Message::QaCaptureTrigger => window::latest()
                .and_then(|id| window::screenshot(id).map(Message::QaScreenshotCaptured)),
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
        self.render_shell()
    }

    fn cancel_all_workers_and_persist(&mut self) {
        self.scan_cancel
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.dedup_cancel
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.update_cancel
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.persist_settings();
    }

    fn handle_key_escape(&mut self) -> Task<Message> {
        if self.busy_modal {
            return Task::none();
        }
        if self.palette_open {
            self.palette_open = false;
        } else if self.update_modal_open && !self.update_downloading {
            self.update_modal_open = false;
        } else if self.pending_confirm.is_some() {
            self.pending_confirm = None;
        } else if self.dry_run_report.is_some() {
            self.dry_run_report = None;
        } else if self.leftover_report.is_some() {
            self.leftover_report = None;
            self.leftover_selected.clear();
        } else if self.context_node_id.is_some() {
            self.context_node_id = None;
        } else if !self.analyzer_selected.is_empty() && self.active_tab == NavTab::Analyzer {
            self.analyzer_selected.clear();
        } else if self.scanning {
            return self.update(Message::CancelScan);
        } else if self.dedup_scanning {
            return self.update(Message::CancelDedup);
        }
        Task::none()
    }

    fn execute_palette_action(&mut self, action: PaletteAction) -> Task<Message> {
        self.palette_open = false;
        match action {
            PaletteAction::SetTab(tab) => self.update(Message::SetTab(tab)),
            PaletteAction::StartScan(path) => self.update(Message::StartScan(path)),
            PaletteAction::PickScanFolder => self.update(Message::PickScanFolder),
            PaletteAction::SetVizMode(mode) => self.update(Message::SetVizMode(mode)),
            PaletteAction::SetAnalyzerViewMode(mode) => {
                self.active_tab = NavTab::Analyzer;
                self.update(Message::SetAnalyzerViewMode(mode))
            }
            PaletteAction::ToggleTheme => self.update(Message::ToggleThemeMode),
            PaletteAction::ToggleLang => self.update(Message::ToggleLang),
            PaletteAction::ScanSystemJunk => {
                self.active_tab = NavTab::Cleaner;
                self.update(Message::ScanSystemJunk)
            }
            PaletteAction::PreviewCleanSystem => {
                self.active_tab = NavTab::Cleaner;
                self.update(Message::PreviewCleanSystem)
            }
            PaletteAction::CheckForUpdates => self.update(Message::CheckForUpdates(true)),
            PaletteAction::OpenBackupFolder => self.update(Message::OpenBackupFolder),
            PaletteAction::TriggerElevate => self.update(Message::TriggerElevate),
        }
    }
}

fn handle_palette_key_event(ev: Event, status: Status, _win_id: window::Id) -> Option<Message> {
    if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ev {
        if matches!(key, Key::Named(Named::Escape)) {
            return Some(Message::KeyEscape);
        }
        if modifiers.command() {
            if let Key::Character(ref ch) = key {
                if ch.as_str().eq_ignore_ascii_case("k") {
                    return Some(Message::ToggleCommandPalette);
                }
            }
        }
        if matches!(key, Key::Named(Named::ArrowDown)) {
            return Some(Message::PaletteMoveSelection(1));
        }
        if matches!(key, Key::Named(Named::ArrowUp)) {
            return Some(Message::PaletteMoveSelection(-1));
        }
        // Only handle Enter when text_input's own `.on_submit` did not already capture it!
        if status == Status::Ignored && matches!(key, Key::Named(Named::Enter)) {
            return Some(Message::PaletteConfirmSelected);
        }
    }
    None
}

fn handle_global_key_event(ev: Event, status: Status, _win_id: window::Id) -> Option<Message> {
    if let Event::Window(window::Event::FileDropped(path)) = ev {
        return Some(Message::FileDropped(path));
    }
    if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ev {
        if matches!(key, Key::Named(Named::Escape)) {
            return Some(Message::KeyEscape);
        }
        if matches!(key, Key::Named(Named::Tab)) {
            return Some(Message::KeyTab(modifiers.shift()));
        }
        if modifiers.command() {
            if let Key::Character(ref ch) = key {
                match ch.as_str().to_ascii_lowercase().as_str() {
                    "k" => return Some(Message::ToggleCommandPalette),
                    "f" => return Some(Message::KeyFocusSearch),
                    "1" => return Some(Message::SetTab(NavTab::Analyzer)),
                    "2" => return Some(Message::SetTab(NavTab::Cleaner)),
                    "3" => return Some(Message::SetTab(NavTab::Dev)),
                    "4" => return Some(Message::SetTab(NavTab::Dedup)),
                    "5" => return Some(Message::SetTab(NavTab::Uninstaller)),
                    "6" => return Some(Message::SetTab(NavTab::Settings)),
                    _ => {}
                }
            }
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
}

pub(super) fn unix_now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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

fn parse_boot_cli_args() -> (
    Option<String>,
    Option<PathBuf>,
    Option<ThemeMode>,
    Option<NavTab>,
) {
    let mut args = std::env::args().skip(1);
    let mut target = None;
    let mut qa_path = None;
    let mut qa_theme = None;
    let mut qa_tab = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--scan" => target = args.next().and_then(|raw| normalize_cli_scan_path(&raw)),
            "--qa-capture" => qa_path = args.next().map(PathBuf::from),
            "--qa-theme" => {
                qa_theme = args.next().map(|v| ThemeMode::from_setting(&v));
            }
            "--qa-tab" => {
                qa_tab = args
                    .next()
                    .and_then(|v| match v.to_ascii_lowercase().as_str() {
                        "analyzer" => Some(NavTab::Analyzer),
                        "cleaner" => Some(NavTab::Cleaner),
                        "dev" => Some(NavTab::Dev),
                        "dedup" => Some(NavTab::Dedup),
                        "uninstaller" => Some(NavTab::Uninstaller),
                        "settings" => Some(NavTab::Settings),
                        _ => None,
                    });
            }
            _ => {}
        }
    }
    (target, qa_path, qa_theme, qa_tab)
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
        let (rb, others) = actions::split_cleaner_target_ids(&ids);
        assert_eq!(rb, vec!["win_recycle_bin"]);
        assert_eq!(others, vec!["win_user_temp", "gpu_nvidia"]);
    }

    #[test]
    fn theme_mode_roundtrips_and_handles_legacy_values() {
        assert_eq!(ThemeMode::from_setting("system"), ThemeMode::System);
        assert_eq!(ThemeMode::from_setting("dark"), ThemeMode::Dark);
        assert_eq!(ThemeMode::from_setting("light"), ThemeMode::Light);
        assert_eq!(
            ThemeMode::from_setting("vision_glass_light"),
            ThemeMode::Light
        );
        assert_eq!(ThemeMode::from_setting("vision_glass"), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.toggle_with_system(false), ThemeMode::Light);
        assert_eq!(ThemeMode::System.toggle_with_system(true), ThemeMode::Dark);
        assert_eq!(ThemeMode::Light.as_setting(), "light");
    }

    #[test]
    fn palette_confirm_is_guarded_when_closed_and_failed_uninstall_never_triggers_leftovers() {
        let (mut app, _) = MinCleanApp::boot();
        app.qa_capture_path = Some(PathBuf::from("test_no_persist.png"));
        // Guard against double-Enter execution once palette is closed
        app.palette_open = false;
        let orig_lang = app.lang;
        let _ = app.update(Message::PaletteConfirmSelected);
        assert_eq!(app.lang, orig_lang);

        // Failed uninstaller exit code (e.g. MSI 1603) MUST NEVER set pending leftover scan!
        let sample = InstalledAppDto {
            id: "test_app".into(),
            hive: "HKCU".into(),
            registry_path: String::new(),
            display_name: "Test App".into(),
            publisher: "Acme".into(),
            version: "1.0".into(),
            install_date: String::new(),
            install_location: r"C:\NonExistent\TestApp".into(),
            display_icon_raw: String::new(),
            uninstall_string: String::new(),
            quiet_uninstall_string: String::new(),
            estimated_size_bytes: 1024,
            is_msi: true,
            is_store_app: false,
            package_full_name: String::new(),
            icon: None,
        };
        let _ = app.update(Message::UninstallExited(sample, Ok(1603)));
        assert!(app.uninst_pending_leftover_app.is_none());
        assert!(app.toast.as_ref().is_some_and(|t| t.is_error));
    }
}
