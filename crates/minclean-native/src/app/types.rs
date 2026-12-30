use crate::i18n::Lang;
use crate::theme::ThemeMode;
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::widget::image;
use iced::window;
use minclean_core::cleaner::{CleanOutcome, CleanerTargetDto, DevArtifactDto, GlobalDevCacheDto};
use minclean_core::dedup::DedupResultDto;
use minclean_core::platform::DriveInfo;
use minclean_core::scanner::arena::FileArena;
use minclean_core::uninstaller::{InstalledAppDto, LeftoverScanReport};
use minclean_core::updater::UpdateInfo;
use std::path::PathBuf;
use std::sync::Arc;

pub const PALETTE_INPUT_ID: &str = "minclean_palette_input";
pub const PALETTE_SCROLL_ID: &str = "minclean_palette_scroll";
pub const ANALYZER_SEARCH_ID: &str = "minclean_analyzer_search";
pub const DEV_SEARCH_ID: &str = "minclean_dev_search";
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
    FileTypes,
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
pub struct DryRunLine {
    pub label: String,
    pub detail: String,
    pub items: u64,
    pub bytes: u64,
    pub is_caution: bool,
}

#[derive(Debug, Clone)]
pub enum DryRunProceed {
    CleanSystem,
    DeleteAnalyzerSelection { permanent: bool },
}

#[derive(Debug, Clone)]
pub struct DryRunReport {
    pub title_vi: String,
    pub title_en: String,
    pub total_items: u64,
    pub total_bytes: u64,
    pub skipped_locked: u64,
    pub lines: Vec<DryRunLine>,
    pub errors: Vec<String>,
    pub proceed: Option<DryRunProceed>,
}

#[derive(Debug, Clone)]
pub struct PaletteCommand {
    pub title: String,
    pub subtitle: String,
    pub shortcut: String,
    pub action: PaletteAction,
}

#[derive(Debug, Clone)]
pub enum PaletteAction {
    SetTab(NavTab),
    StartScan(String),
    PickScanFolder,
    SetVizMode(VizMode),
    SetAnalyzerViewMode(AnalyzerViewMode),
    ToggleTheme,
    ToggleLang,
    ScanSystemJunk,
    PreviewCleanSystem,
    CheckForUpdates,
    OpenBackupFolder,
    TriggerElevate,
}

#[derive(Debug, Clone)]
pub enum PendingConfirm {
    DeleteAnalyzerNodes {
        nodes: Vec<(u32, String, String, u64)>,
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
    UninstallApp {
        app: Box<InstalledAppDto>,
        prefer_quiet: bool,
    },
    BatchUninstallApps {
        apps: Vec<InstalledAppDto>,
    },
    DeleteRegBackup {
        path: String,
    },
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
    WindowMaximizedKnown(bool),
    CloseWindow,
    WindowCloseRequested(window::Id),
    ApplyWin11Chrome(Option<window::Id>),
    FileDropped(PathBuf),
    IpcHandoff(Option<String>),
    KeyTab(bool),
    KeyEscape,
    KeyZoomOut,
    KeyRefresh,
    KeyFocusSearch,
    ToggleCommandPalette,
    PaletteQueryChanged(String),
    PaletteMoveSelection(i32),
    PaletteConfirmSelected,
    ExecutePaletteAction(PaletteAction),

    // Navigation & global
    SetTab(NavTab),
    SetLang(Lang),
    ToggleLang,
    SetThemeMode(ThemeMode),
    ToggleThemeMode,
    TriggerElevate,
    DrivesLoaded(Vec<DriveInfo>),
    DismissToast,
    DismissToastIf(u64),
    CloseDryRunModal,
    ProceedDryRun,
    OpenInExplorer(String),
    OpenInTerminal(String),
    CopyPath(String),
    CopyCliCommand(String),

    // Analyzer
    StartScan(String),
    RescanCurrent,
    PickScanFolder,
    ScanFolderPicked(Option<String>),
    CancelScan,
    TickProgress,
    ScanCompleted(u64, Result<Arc<FileArena>, String>),
    SetVizMode(VizMode),
    SetAnalyzerViewMode(AnalyzerViewMode),
    ToggleUseLogical,
    SetAnalyzerSort(AnalyzerSort),
    LoadMoreAnalyzer,
    NavigateNode(u32),
    ZoomOut,
    AnalyzerFilterChanged(String),
    ToggleAnalyzerSelect(u32),
    ClearAnalyzerSelection,
    ToggleAnalyzerPermanent,
    PreviewAnalyzerSelection,
    AnalyzerPreviewReady(DryRunReport),
    RequestDeleteSelectedNodes,
    VizHover(Option<u32>),
    SunburstEvent(SunburstEvent),
    TreemapEvent(TreemapEvent),
    OpenNodeContext(u32),
    CloseNodeContext,
    RequestDeleteNode(u32, bool),
    JumpQuickClean,
    ExportAnalyzerReport(bool), // true = CSV, false = JSON
    ExportAnalyzerDone(Result<(String, usize), String>),

    // Cleaner
    ScanSystemJunk,
    SystemJunkLoaded(Vec<CleanerTargetDto>),
    ToggleCleanerTarget(String),
    ToggleSelectAllCleaner,
    ToggleCleanerPermanent,
    PreviewCleanSystem,
    CleanerPreviewReady(DryRunReport),
    RequestCleanSystem,

    // Dev Hygiene
    SetDevSubTab(DevSubTab),
    DevFilterChanged(String),
    SetDevEcosystemFilter(Option<String>),
    PickDevRoot,
    DevRootPicked(Option<String>),
    RemoveDevRoot(String),
    ScanDevProjects(bool),
    DevProjectsLoaded(Result<Vec<DevArtifactDto>, String>),
    RefreshGlobalDevCaches,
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
    ToggleDedupRemove(String, String),
    LoadMoreDedup,
    RequestDedupTrash,
    RequestDedupHardlink,

    // Deep Uninstaller
    RefreshInstalledApps,
    InstalledAppsLoaded(Vec<InstalledAppDto>),
    UninstSearchChanged(String),
    SetUninstSort(UninstSort),
    SetUninstFilter(UninstFilter),
    RequestUninstallApp(InstalledAppDto, bool), // confirms quiet / store uninstalls
    LaunchAppUninstall(InstalledAppDto, bool),  // (app, prefer_quiet)
    UninstallExited(InstalledAppDto, Result<i32, String>),
    ToggleUninstBatchSelect(String),
    ClearUninstBatchSelect,
    RequestBatchUninstall,
    ForceUninstallApp(InstalledAppDto),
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
        deleted_node_ids: Vec<u32>,
        result: Result<CleanOutcome, String>,
    },

    // Settings & Audit
    RestoreRegBackup(String),
    RequestDeleteRegBackup(String),
    DeleteRegBackup(String),
    OpenBackupFolder,
    LoadMoreAudit,
    RequestClearAuditLog,
    PickExclusionFolder,
    ExclusionFolderPicked(Option<String>),
    RemoveExclusionFolder(String),

    // Auto-Updater (Ed25519 + BLAKE3 + Smart Hybrid)
    ToggleAutoCheckUpdates,
    ClearSkippedVersion,
    PeriodicUpdateTick,
    CheckForUpdates(bool),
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

    // Optional automated visual QA screenshot capture (--qa-capture <path>)
    QaCaptureTrigger,
    QaScreenshotCaptured(window::Screenshot),
}
