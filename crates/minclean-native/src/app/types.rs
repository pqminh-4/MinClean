use crate::i18n::Lang;
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::widget::image;
use iced::{window, Point, Size};
use minclean_core::audit::AuditEntry;
use minclean_core::cleaner::{CleanOutcome, CleanerTargetDto, DevArtifactDto, GlobalDevCacheDto};
use minclean_core::dedup::DedupResultDto;
use minclean_core::platform::DriveInfo;
use minclean_core::scanner::arena::FileArena;
use minclean_core::uninstaller::{
    InstalledAppDto, LeftoverItemDto, LeftoverScanReport, RegBackupInfo,
};
use minclean_core::updater::UpdateInfo;
use minstudio_ui::{BackdropBlurMode, BackdropStatus, GlassSettings, ThemeMode};
use std::path::PathBuf;
use std::sync::Arc;

pub const PALETTE_INPUT_ID: &str = "minclean_palette_input";
pub const ANALYZER_SEARCH_ID: &str = "minclean_analyzer_search";
pub const DEV_SEARCH_ID: &str = "minclean_dev_search";
pub const DEDUP_SEARCH_ID: &str = "minclean_dedup_search";
pub const UNINST_SEARCH_ID: &str = "minclean_uninst_search";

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
pub enum AnalyzerViewMode {
    Folders,
    LargestFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyzerSort {
    Size,
    Name,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Desc,
    Asc,
}

impl SortDir {
    pub fn toggle(self) -> Self {
        match self {
            Self::Desc => Self::Asc,
            Self::Asc => Self::Desc,
        }
    }

    pub fn arrow(self) -> &'static str {
        match self {
            Self::Desc => "↓",
            Self::Asc => "↑",
        }
    }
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnalyzerCacheKey {
    pub arena_ptr: usize,
    pub arena_gen: u64,
    pub node_id: u32,
    pub use_logical: bool,
    pub sort: Option<AnalyzerSort>,
    pub sort_dir: Option<SortDir>,
    pub filter: String,
    pub view_mode: Option<AnalyzerViewMode>,
}

#[derive(Default)]
pub struct AnalyzerListCache {
    pub key: AnalyzerCacheKey,
    /// `(rank_in_size_order, node_id, effective_bytes)`
    pub items: Vec<(usize, u32, u64)>,
}

#[derive(Debug, Clone)]
pub struct DryRunItem {
    pub label: String,
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DryRunReport {
    pub title: String,
    pub module: String,
    pub total_items: u64,
    pub total_bytes: u64,
    pub skipped_locked: u64,
    pub errors: Vec<String>,
    pub items: Vec<DryRunItem>,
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
    DeleteAnalyzerBatch {
        nodes: Vec<(u32, String)>,
        bytes: u64,
        permanent: bool,
    },
    CleanSystem {
        ids: Vec<String>,
        bytes: u64,
        permanent: bool,
        has_recycle_bin: bool,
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
    CleanLeftovers {
        app_name: String,
        items: Vec<LeftoverItemDto>,
        bytes: u64,
    },
    DeleteRegBackup {
        path: String,
        filename: String,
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
pub struct PaletteCommand {
    pub title_vi: String,
    pub title_en: String,
    pub hint: String,
    pub category_vi: &'static str,
    pub category_en: &'static str,
    pub message: Message,
}

#[derive(Clone)]
pub enum Message {
    // Window chrome, VisionOS Glass & keyboard
    TitleBarPress,
    ResizeWindow(window::Direction),
    MinimizeWindow,
    ToggleMaximizeWindow,
    WindowMaximizedChanged(bool),
    CloseWindow,
    BackdropUpdated(BackdropStatus),
    NoOp,
    ToggleThemeMode,
    SetThemeMode(ThemeMode),
    DockHover(bool),
    ToggleDockPin,
    SetGlassPreset(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBlurMode(BackdropBlurMode),
    PersistSettings,
    SettingsSaveFailed(String),
    TogglePalette,
    PaletteQueryChanged(String),
    PaletteMoveSelection(isize),
    PaletteExecuteSelected,
    PaletteExecute(Box<Message>),
    CursorMoved(Point),
    CursorLeft,
    WindowResized(Size),
    Tick(f32),
    KeyEscape,
    KeyZoomOut,
    KeyRefresh,
    KeyConfirm,
    KeyFocusSearch,
    KeySwitchTab(NavTab),

    // Navigation & global
    SetTab(NavTab),
    OpenDevGlobalCaches,
    SetLang(Lang),
    ToggleLang,
    TriggerElevate,
    DrivesLoaded(Vec<DriveInfo>),
    AuditAndBackupsLoaded(Vec<AuditEntry>, Vec<RegBackupInfo>),
    DismissToast,
    DismissToastIf(u64),
    OpenInExplorer(String),
    OpenInTerminal(String),
    CopyPath(String),
    CopyCliCommand(String),
    CloseDryRunModal,
    DryRunPreviewReady(DryRunReport),

    // Analyzer
    StartScan(String),
    RescanCurrent,
    PickScanFolder,
    ScanFolderPicked(Option<String>),
    CancelScan,
    ScanCompleted(u64, Result<Arc<FileArena>, String>),
    SetVizMode(VizMode),
    SetAnalyzerViewMode(AnalyzerViewMode),
    ToggleUseLogical,
    SetAnalyzerSort(AnalyzerSort),
    LoadMoreAnalyzer,
    NavigateNode(u32),
    GoHomeNode,
    ZoomOut,
    AnalyzerFilterChanged(String),
    VizHover(Option<u32>),
    SunburstEvent(SunburstEvent),
    TreemapEvent(TreemapEvent),
    OpenNodeContext(u32),
    CloseNodeContext,
    ToggleAnalyzerSelect(u32),
    ClearAnalyzerSelection,
    RequestDeleteNode(u32, bool),
    RequestDeleteAnalyzerBatch(bool),
    PreviewAnalyzerNodeDryRun(u32),
    PreviewAnalyzerBatchDryRun,
    JumpQuickClean,

    // Cleaner
    ScanSystemJunk,
    SystemJunkLoaded(Vec<CleanerTargetDto>),
    ToggleCleanerTarget(String),
    ToggleCleanerExpand(String),
    ToggleSelectAllCleaner,
    ToggleCleanerPermanent,
    PreviewCleanSystem,
    RequestCleanSystem,

    // Dev Hygiene
    SetDevSubTab(DevSubTab),
    PickDevRoot,
    DevRootPicked(Option<String>),
    RemoveDevRoot(String),
    ScanDevProjects(bool),
    RefreshGlobalDevCaches,
    DevProjectsLoaded(Result<Vec<DevArtifactDto>, String>),
    DevGlobalCachesLoaded(Vec<GlobalDevCacheDto>),
    SetDevStaleDays(u64),
    SetDevSearch(String),
    SetDevEcoFilter(Option<String>),
    ToggleDevPermanent,
    ToggleDevSelect(String),
    ToggleSelectAllDev,
    PreviewCleanDev,
    RequestCleanDev,

    // BLAKE3 Dedup
    PickDedupRoot,
    DedupRootPicked(Option<String>),
    RemoveDedupRoot(String),
    SetDedupMinKb(u64),
    SetDedupSearch(String),
    ToggleDedupPermanent,
    StartDedup,
    CancelDedup,
    DedupCompleted(u64, Result<DedupResultDto, String>),
    SetDedupPolicy(KeepPolicy),
    ToggleDedupRemove(String, String),
    LoadMoreDedup,
    PreviewDedupTrash,
    RequestDedupTrash,
    RequestDedupHardlink,

    // Deep Uninstaller
    RefreshInstalledApps,
    InstalledAppsLoaded(Vec<InstalledAppDto>),
    UninstSearchChanged(String),
    SetUninstSort(UninstSort),
    SetUninstFilter(UninstFilter),
    LaunchAppUninstall(String, bool), // (app_id, quiet)
    UninstallExited(InstalledAppDto, Result<i32, String>),
    ScanAppLeftovers(String, bool), // (app_id, just_uninstalled)
    LeftoversLoaded(Result<LeftoverScanReport, String>),
    ToggleLeftoverSelect(String),
    ToggleSelectAllLeftovers,
    CloseLeftoverModal,
    RequestCleanLeftovers,

    // Confirm Modal Execution
    CancelConfirm,
    ConfirmExecute,
    ActionCompleted {
        module: String,
        deleted_node_ids: Vec<u32>,
        deleted_paths: Vec<String>,
        result: Result<CleanOutcome, String>,
    },

    // Settings & Audit
    RestoreRegBackup(String),
    RequestDeleteRegBackup(String, String),
    OpenBackupFolder,
    RequestClearAuditLog,
    LoadMoreAudit,
    PickExclusionFolder,
    ExclusionFolderPicked(Option<String>),
    RemoveExclusionFolder(String),

    // Auto-Updater (Ed25519 + BLAKE3 + Smart Hybrid)
    ToggleAutoCheckUpdates,
    ClearSkippedVersion,
    CheckForUpdates(bool),
    PeriodicUpdateCheck,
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
    UpdateDownloadFinished(u64, Result<PathBuf, String>),
}
