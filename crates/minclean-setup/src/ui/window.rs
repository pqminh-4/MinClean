#![cfg(windows)]

use crate::ops::config::InstallScope;
use crate::ops::win32_ops::{self, InstallStage, ProgressUpdate};
use crate::sfx::SfxTrailer;
use crate::ui::canvas::{Canvas, RenderAssets, UiRect};
use crate::ui::installer_view::{
    render_installer, InstallerHit, InstallerScreen, InstallerState, INSTALLER_H, INSTALLER_W,
};
use crate::ui::uninstaller_view::{
    render_uninstaller, UninstallerHit, UninstallerScreen, UninstallerState, UNINSTALLER_H,
    UNINSTALLER_W,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SetDIBitsToDevice,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    PAINTSTRUCT, RGBQUAD,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, KillTimer, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWLP_USERDATA, HTCAPTION, IDC_ARROW, IDC_HAND, MSG, SWP_NOZORDER,
    SW_MINIMIZE, SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_PAINT, WM_SETCURSOR, WM_TIMER,
    WNDCLASSEXW, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
};

const WM_WORKER_EVENT: u32 = WM_APP + 10;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_ANIM_ID: usize = 1;

enum WorkerEvent {
    InstallProgress(ProgressUpdate),
    InstallDone,
    InstallFailed(String),
    UninstallProgress(f32),
    UninstallDone,
    UninstallFailed(String),
}

enum WindowMode {
    Installer {
        state: InstallerState,
        hits: Vec<(UiRect, InstallerHit)>,
        trailer: SfxTrailer,
        self_exe: PathBuf,
        auto_start: bool,
        auto_launched: bool,
    },
    Uninstaller {
        state: UninstallerState,
        hits: Vec<(UiRect, UninstallerHit)>,
        is_worker_mode: bool,
        auto_start: bool,
    },
}

/// Deferred Win32 side effects executed AFTER releasing the `RefCell<WindowCtx>` borrow,
/// preventing Rust mutable-aliasing UB when modal Win32 APIs re-enter `wnd_proc`.
enum DeferredAction {
    None,
    Drag,
    Minimize,
    Close,
    BrowseFolder(String),
    RelaunchElevated(Vec<String>),
    CloseRunningAndInstall(PathBuf),
    LaunchAppAndClose(PathBuf),
}

struct WindowCtx {
    hwnd: HWND,
    logical_w: u32,
    logical_h: u32,
    scale: f32,
    canvas: Canvas,
    assets: RenderAssets,
    bgra_buf: Vec<u8>,
    tracking_leave: bool,
    timer_active: bool,
    mode: WindowMode,
    events: Arc<Mutex<Vec<WorkerEvent>>>,
}

impl WindowCtx {
    fn is_busy(&self) -> bool {
        match &self.mode {
            WindowMode::Installer { state, .. } => {
                matches!(state.screen, InstallerScreen::Installing { .. })
            }
            WindowMode::Uninstaller { state, .. } => {
                matches!(state.screen, UninstallerScreen::Removing { .. })
            }
        }
    }

    fn sync_anim_timer(&mut self) {
        let want = self.is_busy();
        if want && !self.timer_active {
            unsafe {
                SetTimer(self.hwnd, TIMER_ANIM_ID, 33, None);
            }
            self.timer_active = true;
        } else if !want && self.timer_active {
            unsafe {
                KillTimer(self.hwnd, TIMER_ANIM_ID);
            }
            self.timer_active = false;
        }
    }

    fn redraw(&mut self) {
        self.sync_anim_timer();
        self.canvas
            .resize_if_needed(self.logical_w, self.logical_h, self.scale);
        match &mut self.mode {
            WindowMode::Installer { state, hits, .. } => {
                *hits = render_installer(&mut self.canvas, &mut self.assets, state);
            }
            WindowMode::Uninstaller { state, hits, .. } => {
                *hits = render_uninstaller(&mut self.canvas, &mut self.assets, state);
            }
        }
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    fn blit_to_hdc(&mut self, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
        let pw = self.canvas.pixmap.width() as usize;
        let ph = self.canvas.pixmap.height() as usize;
        let src = self.canvas.pixmap.data();
        if self.bgra_buf.len() != src.len() {
            self.bgra_buf.resize(src.len(), 0);
        }
        for (s, d) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(self.bgra_buf.as_chunks_mut::<4>().0.iter_mut())
        {
            d[0] = s[2]; // B
            d[1] = s[1]; // G
            d[2] = s[0]; // R
            d[3] = 255;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: pw as i32,
                biHeight: -(ph as i32), // Top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };

        unsafe {
            SetDIBitsToDevice(
                hdc,
                0,
                0,
                pw as u32,
                ph as u32,
                0,
                0,
                0,
                ph as u32,
                self.bgra_buf.as_ptr() as *const _,
                &bmi,
                DIB_RGB_COLORS,
            );
        }
    }

    fn pointer_is_interactive(&self) -> bool {
        match &self.mode {
            WindowMode::Installer { state, .. } => {
                matches!(state.hovered, Some(h) if h != InstallerHit::DragBar)
            }
            WindowMode::Uninstaller { state, .. } => {
                matches!(state.hovered, Some(h) if h != UninstallerHit::DragBar)
            }
        }
    }

    fn start_install_worker(&mut self) -> DeferredAction {
        let WindowMode::Installer {
            state, auto_start, ..
        } = &mut self.mode
        else {
            return DeferredAction::None;
        };

        // Re-check disk space and UAC right before installing
        state.refresh_disk_and_uac();
        if !state.has_enough_space() {
            state.screen = InstallerScreen::Error(
                state
                    .opts
                    .lang
                    .t(
                        "Ổ đĩa đích không đủ dung lượng trống để cài đặt MinClean.",
                        "Insufficient free disk space on the target drive to install MinClean.",
                    )
                    .to_string(),
            );
            self.redraw();
            return DeferredAction::None;
        }
        if state.needs_uac {
            // Prevent infinite relaunch loop if launched with --elevated-install without admin token
            if *auto_start {
                *auto_start = false;
                state.screen = InstallerScreen::Error(
                    state
                        .opts
                        .lang
                        .t(
                            "Không thể nhận quyền Quản trị viên (UAC) để ghi vào thư mục đã chọn.",
                            "Administrator elevation (UAC) is required to write to the selected folder.",
                        )
                        .to_string(),
                );
                self.redraw();
                return DeferredAction::None;
            }
            let args = state.opts.to_elevated_args();
            return DeferredAction::RelaunchElevated(args);
        }

        // Check if MinClean.exe is running at target directory
        let target_exe = state.opts.install_dir.join("MinClean.exe");
        if target_exe.exists() && !win32_ops::find_running_minclean_pids(&target_exe).is_empty() {
            state.screen = InstallerScreen::RunningLock;
            self.redraw();
            return DeferredAction::None;
        }

        self.spawn_install_thread_unchecked();
        DeferredAction::None
    }

    fn spawn_install_thread_unchecked(&mut self) {
        let WindowMode::Installer {
            state,
            trailer,
            self_exe,
            ..
        } = &mut self.mode
        else {
            return;
        };

        state.screen = InstallerScreen::Installing {
            stage: InstallStage::Extracting,
            progress: 0.03,
        };
        let opts = state.opts.clone();
        let trailer_c = trailer.clone();
        let self_exe_c = self_exe.clone();
        let events = Arc::clone(&self.events);
        let hwnd_raw = self.hwnd as isize;

        self.redraw();

        thread::spawn(move || {
            let res = win32_ops::execute_install(&self_exe_c, &trailer_c, &opts, false, |upd| {
                if let Ok(mut q) = events.lock() {
                    q.push(WorkerEvent::InstallProgress(upd));
                }
                unsafe {
                    let _ = PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
                }
            });

            if let Ok(mut q) = events.lock() {
                match res {
                    Ok(()) => q.push(WorkerEvent::InstallDone),
                    Err(e) => q.push(WorkerEvent::InstallFailed(e)),
                }
            }
            unsafe {
                let _ = PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
            }
        });
    }

    fn start_uninstall_action(&mut self) -> DeferredAction {
        let WindowMode::Uninstaller {
            state,
            is_worker_mode,
            auto_start,
            ..
        } = &mut self.mode
        else {
            return DeferredAction::None;
        };

        // Elevate on demand if uninstalling All-Users (HKLM) while non-Admin
        if state.needs_uac {
            if *auto_start {
                *auto_start = false;
                state.screen = UninstallerScreen::Error(
                    state
                        .lang
                        .t(
                            "Cần quyền Quản trị viên (UAC) để gỡ cài đặt bản Mọi người dùng.",
                            "Administrator elevation (UAC) is required to uninstall All-Users setup.",
                        )
                        .to_string(),
                );
                self.redraw();
                return DeferredAction::None;
            }
            let args = vec![
                "--elevated-uninstall".to_string(),
                "--purge-data".to_string(),
                if state.purge_data { "1" } else { "0" }.to_string(),
                "--lang".to_string(),
                state.lang.code().to_string(),
            ];
            return DeferredAction::RelaunchElevated(args);
        }

        // If we are running directly from $INSTDIR\Uninstall.exe, hand off to a temp worker copy
        // so Uninstall.exe itself can be deleted without a Windows file lock!
        if !*is_worker_mode {
            match win32_ops::spawn_self_deleting_uninstall_worker(
                &state.install_dir,
                state.scope,
                state.purge_data,
                false,
                state.lang,
            ) {
                Ok(_child) => return DeferredAction::Close,
                Err(e) => {
                    state.screen = UninstallerScreen::Error(e);
                    self.redraw();
                    return DeferredAction::None;
                }
            }
        }

        // Already running in temp worker copy -> execute removal on background thread
        state.screen = UninstallerScreen::Removing { progress: 0.15 };
        let dir = state.install_dir.clone();
        let scope = state.scope;
        let purge = state.purge_data;
        let events = Arc::clone(&self.events);
        let hwnd_raw = self.hwnd as isize;
        self.redraw();

        thread::spawn(move || {
            if let Ok(mut q) = events.lock() {
                q.push(WorkerEvent::UninstallProgress(0.45));
            }
            unsafe {
                let _ = PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
            }
            let res = win32_ops::execute_uninstall_worker(&dir, scope, purge);
            if let Ok(mut q) = events.lock() {
                match res {
                    Ok(()) => q.push(WorkerEvent::UninstallDone),
                    Err(e) => q.push(WorkerEvent::UninstallFailed(e)),
                }
            }
            unsafe {
                let _ = PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
            }
        });
        DeferredAction::None
    }

    fn drain_worker_events(&mut self) {
        let drained: Vec<WorkerEvent> = {
            let Ok(mut q) = self.events.lock() else {
                return;
            };
            std::mem::take(&mut *q)
        };
        if drained.is_empty() {
            return;
        }
        for ev in drained {
            match (&mut self.mode, ev) {
                (WindowMode::Installer { state, .. }, WorkerEvent::InstallProgress(upd)) => {
                    state.screen = InstallerScreen::Installing {
                        stage: upd.stage,
                        progress: upd.fraction,
                    };
                }
                (
                    WindowMode::Installer {
                        state,
                        auto_launched,
                        ..
                    },
                    WorkerEvent::InstallDone,
                ) => {
                    state.screen = InstallerScreen::Done;
                    // Honor user's "Launch MinClean after setup" toggle automatically on completion!
                    if state.opts.launch_after && !*auto_launched {
                        *auto_launched = true;
                        let _ = win32_ops::launch_installed_app(&state.opts.install_dir);
                    }
                }
                (WindowMode::Installer { state, .. }, WorkerEvent::InstallFailed(e)) => {
                    state.screen = InstallerScreen::Error(e);
                }
                (WindowMode::Uninstaller { state, .. }, WorkerEvent::UninstallProgress(p)) => {
                    state.screen = UninstallerScreen::Removing { progress: p };
                }
                (WindowMode::Uninstaller { state, .. }, WorkerEvent::UninstallDone) => {
                    state.screen = UninstallerScreen::Done;
                }
                (WindowMode::Uninstaller { state, .. }, WorkerEvent::UninstallFailed(e)) => {
                    state.screen = UninstallerScreen::Error(e);
                }
                _ => {}
            }
        }
        self.redraw();
    }

    fn handle_mouse_move(&mut self, px: f32, py: f32) {
        let lx = px / self.scale;
        let ly = py / self.scale;
        let changed = match &mut self.mode {
            WindowMode::Installer { state, hits, .. } => {
                let hit = hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(lx, ly))
                    .map(|(_, h)| *h);
                if hit != state.hovered {
                    state.hovered = hit;
                    true
                } else {
                    false
                }
            }
            WindowMode::Uninstaller { state, hits, .. } => {
                let hit = hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(lx, ly))
                    .map(|(_, h)| *h);
                if hit != state.hovered {
                    state.hovered = hit;
                    true
                } else {
                    false
                }
            }
        };
        if changed {
            self.redraw();
        }
    }

    fn handle_click(&mut self, px: f32, py: f32) -> DeferredAction {
        let lx = px / self.scale;
        let ly = py / self.scale;

        let mut needs_redraw = false;
        let mut start_install = false;
        let mut start_uninstall = false;
        let mut deferred = DeferredAction::None;

        match &mut self.mode {
            WindowMode::Installer { state, hits, .. } => {
                if let Some((_, hit)) = hits.iter().rev().find(|(r, _)| r.contains(lx, ly)) {
                    match *hit {
                        InstallerHit::DragBar => deferred = DeferredAction::Drag,
                        InstallerHit::LangToggle => {
                            state.opts.lang = state.opts.lang.toggle();
                            needs_redraw = true;
                        }
                        InstallerHit::Minimize => deferred = DeferredAction::Minimize,
                        InstallerHit::Close | InstallerHit::Cancel => {
                            deferred = DeferredAction::Close;
                        }
                        InstallerHit::ScopeUser => {
                            if state.opts.scope != InstallScope::CurrentUser {
                                state.opts.scope = InstallScope::CurrentUser;
                                state.opts.install_dir =
                                    InstallScope::CurrentUser.default_install_dir();
                                state.refresh_disk_and_uac();
                                needs_redraw = true;
                            }
                        }
                        InstallerHit::ScopeAllUsers => {
                            if state.opts.scope != InstallScope::AllUsers {
                                state.opts.scope = InstallScope::AllUsers;
                                state.opts.install_dir =
                                    InstallScope::AllUsers.default_install_dir();
                                state.refresh_disk_and_uac();
                                needs_redraw = true;
                            }
                        }
                        InstallerHit::BrowseDir => {
                            let title = state
                                .opts
                                .lang
                                .t(
                                    "Chọn thư mục cài đặt MinClean",
                                    "Select MinClean Install Folder",
                                )
                                .to_string();
                            deferred = DeferredAction::BrowseFolder(title);
                        }
                        InstallerHit::ToggleDesktop => {
                            state.opts.desktop_shortcut = !state.opts.desktop_shortcut;
                            needs_redraw = true;
                        }
                        InstallerHit::ToggleStartMenu => {
                            state.opts.start_menu_shortcut = !state.opts.start_menu_shortcut;
                            needs_redraw = true;
                        }
                        InstallerHit::ToggleContextMenu => {
                            state.opts.context_menu = !state.opts.context_menu;
                            needs_redraw = true;
                        }
                        InstallerHit::ToggleLaunchAfter => {
                            state.opts.launch_after = !state.opts.launch_after;
                            needs_redraw = true;
                        }
                        InstallerHit::PrimaryAction => start_install = true,
                        InstallerHit::CloseRunningAndContinue => {
                            deferred = DeferredAction::CloseRunningAndInstall(
                                state.opts.install_dir.join("MinClean.exe"),
                            );
                        }
                        InstallerHit::BackToReady | InstallerHit::Retry => {
                            state.screen = InstallerScreen::Ready;
                            state.refresh_disk_and_uac();
                            needs_redraw = true;
                        }
                        InstallerHit::LaunchNow => {
                            deferred =
                                DeferredAction::LaunchAppAndClose(state.opts.install_dir.clone());
                        }
                    }
                }
            }
            WindowMode::Uninstaller { state, hits, .. } => {
                if let Some((_, hit)) = hits.iter().rev().find(|(r, _)| r.contains(lx, ly)) {
                    match *hit {
                        UninstallerHit::DragBar => deferred = DeferredAction::Drag,
                        UninstallerHit::LangToggle => {
                            state.lang = state.lang.toggle();
                            needs_redraw = true;
                        }
                        UninstallerHit::Minimize => deferred = DeferredAction::Minimize,
                        UninstallerHit::Close | UninstallerHit::Cancel | UninstallerHit::Finish => {
                            deferred = DeferredAction::Close
                        }
                        UninstallerHit::TogglePurgeData => {
                            state.purge_data = !state.purge_data;
                            needs_redraw = true;
                        }
                        UninstallerHit::ConfirmUninstall => start_uninstall = true,
                    }
                }
            }
        }

        if needs_redraw {
            self.redraw();
        }
        if start_install {
            return self.start_install_worker();
        }
        if start_uninstall {
            return self.start_uninstall_action();
        }
        deferred
    }

    fn handle_key_down(&mut self, vk: u16) -> DeferredAction {
        if vk == VK_ESCAPE {
            if !self.is_busy() {
                return DeferredAction::Close;
            }
        } else if vk == VK_RETURN {
            let mut start_install = false;
            let mut deferred = DeferredAction::None;
            match &self.mode {
                WindowMode::Installer {
                    state,
                    auto_launched,
                    ..
                } => match state.screen {
                    InstallerScreen::Ready if state.has_enough_space() => {
                        start_install = true;
                    }
                    InstallerScreen::Done => {
                        if state.opts.launch_after && !*auto_launched {
                            deferred =
                                DeferredAction::LaunchAppAndClose(state.opts.install_dir.clone());
                        } else {
                            deferred = DeferredAction::Close;
                        }
                    }
                    _ => {}
                },
                WindowMode::Uninstaller { state, .. } => {
                    if matches!(state.screen, UninstallerScreen::Done) {
                        deferred = DeferredAction::Close;
                    }
                }
            }
            if start_install {
                return self.start_install_worker();
            }
            return deferred;
        }
        DeferredAction::None
    }
}

fn run_deferred_action(hwnd: HWND, cell: &RefCell<WindowCtx>, action: DeferredAction) {
    match action {
        DeferredAction::None => {}
        DeferredAction::Drag => unsafe {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
        },
        DeferredAction::Minimize => unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        },
        DeferredAction::Close => unsafe {
            DestroyWindow(hwnd);
        },
        DeferredAction::BrowseFolder(title) => {
            if let Some(chosen) = win32_ops::pick_folder_dialog(hwnd as isize, &title) {
                let final_dir = if chosen
                    .file_name()
                    .map(|n| {
                        n.to_string_lossy()
                            .to_ascii_lowercase()
                            .contains("minclean")
                    })
                    .unwrap_or(false)
                {
                    chosen
                } else {
                    chosen.join("MinClean")
                };
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    if let WindowMode::Installer { state, .. } = &mut ctx.mode {
                        state.opts.install_dir = final_dir;
                        state.refresh_disk_and_uac();
                    }
                    ctx.redraw();
                }
            }
        }
        DeferredAction::RelaunchElevated(args) => match win32_ops::relaunch_elevated(&args) {
            Ok(()) => unsafe {
                DestroyWindow(hwnd);
            },
            Err(e) => {
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    match &mut ctx.mode {
                        WindowMode::Installer { state, .. } => {
                            state.screen = InstallerScreen::Error(e);
                        }
                        WindowMode::Uninstaller { state, .. } => {
                            state.screen = UninstallerScreen::Error(e);
                        }
                    }
                    ctx.redraw();
                }
            }
        },
        DeferredAction::CloseRunningAndInstall(target_exe) => {
            let _ = win32_ops::close_running_minclean(&target_exe);
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                ctx.spawn_install_thread_unchecked();
            }
        }
        DeferredAction::LaunchAppAndClose(install_dir) => {
            let _ = win32_ops::launch_installed_app(&install_dir);
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WindowCtx>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let cell = &*ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_CLOSE => {
            if let Ok(ctx) = cell.try_borrow() {
                if ctx.is_busy() {
                    // Block Alt+F4 / taskbar close while extracting or uninstalling!
                    return 0;
                }
            }
            DestroyWindow(hwnd);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                ctx.blit_to_hdc(hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                if !ctx.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    ctx.tracking_leave = true;
                }
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                ctx.handle_mouse_move(x, y);
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                ctx.tracking_leave = false;
                let changed = match &mut ctx.mode {
                    WindowMode::Installer { state, .. } => state.hovered.take().is_some(),
                    WindowMode::Uninstaller { state, .. } => state.hovered.take().is_some(),
                };
                if changed {
                    ctx.redraw();
                }
            }
            0
        }
        WM_SETCURSOR => {
            let interactive = cell
                .try_borrow()
                .map(|ctx| ctx.pointer_is_interactive())
                .unwrap_or(false);
            let cursor_id = if interactive { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(std::ptr::null_mut(), cursor_id));
            1
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let action = cell
                .try_borrow_mut()
                .map(|mut ctx| ctx.handle_click(x, y))
                .unwrap_or(DeferredAction::None);
            run_deferred_action(hwnd, cell, action);
            0
        }
        WM_LBUTTONUP => 0,
        WM_KEYDOWN => {
            let action = cell
                .try_borrow_mut()
                .map(|mut ctx| ctx.handle_key_down(wparam as u16))
                .unwrap_or(DeferredAction::None);
            run_deferred_action(hwnd, cell, action);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM_ID {
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    let dt = 0.033;
                    match &mut ctx.mode {
                        WindowMode::Installer { state, .. } => {
                            state.anim_time = (state.anim_time + dt) % 3600.0;
                        }
                        WindowMode::Uninstaller { state, .. } => {
                            state.anim_time = (state.anim_time + dt) % 3600.0;
                        }
                    }
                    ctx.redraw();
                }
            }
            0
        }
        WM_WORKER_EVENT => {
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                ctx.drain_worker_events();
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            if new_dpi >= 96 {
                let resize_dims = if let Ok(mut ctx) = cell.try_borrow_mut() {
                    ctx.scale = new_dpi as f32 / 96.0;
                    let pw = ((ctx.logical_w as f32) * ctx.scale).round() as i32;
                    let ph = ((ctx.logical_h as f32) * ctx.scale).round() as i32;
                    Some((pw, ph))
                } else {
                    None
                };
                if let Some((pw, ph)) = resize_dims {
                    let suggested = &*(lparam as *const RECT);
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        suggested.left,
                        suggested.top,
                        pw,
                        ph,
                        SWP_NOZORDER,
                    );
                    if let Ok(mut ctx) = cell.try_borrow_mut() {
                        ctx.redraw();
                    }
                }
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ANIM_ID);
            if let Ok(ctx) = cell.try_borrow() {
                if matches!(
                    ctx.mode,
                    WindowMode::Uninstaller {
                        is_worker_mode: true,
                        ..
                    }
                ) {
                    // Schedule temp uninstaller self-delete right as the Done window closes!
                    win32_ops::schedule_temp_self_delete();
                }
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn run_window_loop(title: &str, logical_w: u32, logical_h: u32, mode: WindowMode) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = win32_ops::wide_null("MinCleanStudioAuroraSetupWnd");
        let title_w = win32_ops::wide_null(title);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(hinstance, std::ptr::without_provenance::<u16>(1)),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: LoadIconW(hinstance, std::ptr::without_provenance::<u16>(1)),
        };
        RegisterClassExW(&wc);

        // Center on active cursor monitor
        let mut cursor_pt = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut cursor_pt);
        let hmon = MonitorFromPoint(cursor_pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let _ = GetMonitorInfoW(hmon, &mut mi);

        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            mi.rcWork.left,
            mi.rcWork.top,
            logical_w as i32,
            logical_h as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        // Compute true per-monitor DPI scale and center window cleanly
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };
        let phys_w = ((logical_w as f32) * scale).round() as i32;
        let phys_h = ((logical_h as f32) * scale).round() as i32;
        let cx = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - phys_w) / 2;
        let cy = mi.rcWork.top + ((mi.rcWork.bottom - mi.rcWork.top) - phys_h) / 2;
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            cx,
            cy,
            phys_w,
            phys_h,
            SWP_NOZORDER,
        );

        // Windows 11 DWM rounded corners + dark immersive frame + subtle dark border
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let round: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let border_bgr: u32 = 0x0032_241C; // Subtle Studio Aurora midnight-blue border
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let assets = RenderAssets::load();
        let canvas = Canvas::new(logical_w, logical_h, scale);

        let auto_start_install = matches!(
            &mode,
            WindowMode::Installer {
                auto_start: true,
                ..
            }
        );
        let auto_start_uninstall = matches!(
            &mode,
            WindowMode::Uninstaller {
                auto_start: true,
                ..
            }
        );

        let ctx_cell = Box::new(RefCell::new(WindowCtx {
            hwnd,
            logical_w,
            logical_h,
            scale,
            canvas,
            assets,
            bgra_buf: Vec::new(),
            tracking_leave: false,
            timer_active: false,
            mode,
            events: Arc::new(Mutex::new(Vec::new())),
        }));

        let cell_ptr: *const RefCell<WindowCtx> = &*ctx_cell;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell_ptr as isize);
        ctx_cell.borrow_mut().redraw();
        ShowWindow(hwnd, SW_SHOW);

        let initial_action = if auto_start_install {
            ctx_cell.borrow_mut().start_install_worker()
        } else if auto_start_uninstall {
            ctx_cell.borrow_mut().start_uninstall_action()
        } else {
            DeferredAction::None
        };
        run_deferred_action(hwnd, &ctx_cell, initial_action);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(ctx_cell);
    }
}

pub fn launch_installer_window(
    self_exe: PathBuf,
    trailer: SfxTrailer,
    state: InstallerState,
    auto_start: bool,
) {
    let title = format!("MinClean v{} Setup", trailer.version);
    run_window_loop(
        &title,
        INSTALLER_W,
        INSTALLER_H,
        WindowMode::Installer {
            state,
            hits: Vec::new(),
            trailer,
            self_exe,
            auto_start,
            auto_launched: false,
        },
    );
}

pub fn launch_uninstaller_window(state: UninstallerState, is_worker_mode: bool, auto_start: bool) {
    run_window_loop(
        "Uninstall MinClean",
        UNINSTALLER_W,
        UNINSTALLER_H,
        WindowMode::Uninstaller {
            state,
            hits: Vec::new(),
            is_worker_mode,
            auto_start,
        },
    );
}
