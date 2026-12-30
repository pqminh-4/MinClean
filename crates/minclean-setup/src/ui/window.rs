#![cfg(windows)]

use crate::ops::config::{InstallScope, Lang};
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
    GetKeyState, ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN,
    VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, KillTimer, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, TranslateMessage, GWLP_USERDATA, HTCAPTION, IDC_ARROW, IDC_HAND,
    MSG, SWP_NOZORDER, SW_MINIMIZE, SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN,
    WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU,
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
        state: Box<InstallerState>,
        hits: Vec<(UiRect, InstallerHit)>,
        trailer: SfxTrailer,
        self_exe: PathBuf,
        auto_start: bool,
    },
    Uninstaller {
        state: UninstallerState,
        hits: Vec<(UiRect, UninstallerHit)>,
        is_worker_mode: bool,
        auto_start: bool,
    },
}

enum WindowCommand {
    None,
    Drag,
    Minimize,
    Close,
    BrowseFolder {
        title: &'static str,
    },
    ElevateAndClose {
        args: Vec<String>,
    },
    LaunchUninstallWorkerAndClose {
        install_dir: PathBuf,
        scope: InstallScope,
        purge_data: bool,
        lang: Lang,
    },
    LaunchAppAndClose {
        install_dir: PathBuf,
    },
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
    anim_timer_active: bool,
    mode: WindowMode,
    events: Arc<Mutex<Vec<WorkerEvent>>>,
}

impl WindowCtx {
    fn needs_animation(&self) -> bool {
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
        let want = self.needs_animation();
        if want && !self.anim_timer_active {
            unsafe {
                SetTimer(self.hwnd, TIMER_ANIM_ID, 33, None);
            }
            self.anim_timer_active = true;
        } else if !want && self.anim_timer_active {
            unsafe {
                KillTimer(self.hwnd, TIMER_ANIM_ID);
            }
            self.anim_timer_active = false;
        }
    }

    fn is_light_mode(&self) -> bool {
        match &self.mode {
            WindowMode::Installer { state, .. } => state.light_mode,
            WindowMode::Uninstaller { state, .. } => state.light_mode,
        }
    }

    fn apply_dwm_theme(&self) {
        apply_setup_dwm_chrome(self.hwnd, self.is_light_mode());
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

    fn start_install_worker(&mut self) -> WindowCommand {
        let WindowMode::Installer { state, .. } = &mut self.mode else {
            return WindowCommand::None;
        };

        // Check UAC first if All-Users or protected folder
        state.refresh_disk_and_uac();
        if state.needs_uac {
            let args = state.opts.to_elevated_args();
            return WindowCommand::ElevateAndClose { args };
        }

        // Check if MinClean.exe is running at target directory
        let target_exe = state.opts.install_dir.join("MinClean.exe");
        if target_exe.exists() && !win32_ops::find_running_minclean_pids(&target_exe).is_empty() {
            state.screen = InstallerScreen::RunningLock;
            self.redraw();
            return WindowCommand::None;
        }

        self.spawn_install_thread_unchecked(false);
        WindowCommand::None
    }

    fn spawn_install_thread_unchecked(&mut self, close_running_first: bool) {
        let WindowMode::Installer {
            state,
            trailer,
            self_exe,
            ..
        } = &mut self.mode
        else {
            return;
        };

        state.auto_launched = false;
        state.screen = InstallerScreen::Installing {
            stage: if close_running_first {
                InstallStage::ClosingRunning
            } else {
                InstallStage::Extracting
            },
            progress: 0.03,
        };
        let opts = state.opts.clone();
        let trailer_c = trailer.clone();
        let self_exe_c = self_exe.clone();
        let events = Arc::clone(&self.events);
        let hwnd_raw = self.hwnd as isize;

        self.redraw();

        thread::spawn(move || {
            if close_running_first {
                let target_exe = opts.install_dir.join("MinClean.exe");
                if !win32_ops::close_running_minclean(&target_exe) {
                    let msg = opts
                        .lang
                        .t(
                            "Không thể tự đóng MinClean.exe đang chạy (ứng dụng có thể đang chạy bằng quyền Administrator). Hãy đóng MinClean thủ công rồi thử lại.",
                            "Could not close running MinClean.exe (it may be running as Administrator). Please close MinClean manually and retry.",
                        )
                        .to_string();
                    if let Ok(mut q) = events.lock() {
                        q.push(WorkerEvent::InstallFailed(msg));
                    }
                    unsafe {
                        let _ = PostMessageW(hwnd_raw as HWND, WM_WORKER_EVENT, 0, 0);
                    }
                    return;
                }
            }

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

    fn start_uninstall_action(&mut self) -> WindowCommand {
        let WindowMode::Uninstaller {
            state,
            is_worker_mode,
            ..
        } = &mut self.mode
        else {
            return WindowCommand::None;
        };

        // Elevate on demand if uninstalling All-Users (HKLM) while non-Admin
        if state.needs_uac {
            let args = vec![
                "--elevated-uninstall".to_string(),
                "--purge-data".to_string(),
                if state.purge_data { "1" } else { "0" }.to_string(),
                "--lang".to_string(),
                state.lang.code().to_string(),
            ];
            return WindowCommand::ElevateAndClose { args };
        }

        // If we are running directly from $INSTDIR\Uninstall.exe, hand off to a temp worker copy
        // so Uninstall.exe itself can be deleted without a Windows file lock!
        if !*is_worker_mode {
            return WindowCommand::LaunchUninstallWorkerAndClose {
                install_dir: state.install_dir.clone(),
                scope: state.scope,
                purge_data: state.purge_data,
                lang: state.lang,
            };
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
        WindowCommand::None
    }

    fn set_error_screen(&mut self, err: String) {
        match &mut self.mode {
            WindowMode::Installer { state, .. } => state.screen = InstallerScreen::Error(err),
            WindowMode::Uninstaller { state, .. } => state.screen = UninstallerScreen::Error(err),
        }
        self.redraw();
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
                (WindowMode::Installer { state, .. }, WorkerEvent::InstallDone) => {
                    if state.opts.launch_after {
                        state.auto_launched =
                            win32_ops::launch_installed_app(&state.opts.install_dir).is_ok();
                    }
                    state.screen = InstallerScreen::Done;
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
                // Reverse search so top-most buttons win over DragBar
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

    fn sync_window_title(&self) {
        let title = match &self.mode {
            WindowMode::Installer { state, .. } => match state.opts.lang {
                Lang::Vi => format!("Cài đặt MinClean v{}", state.version),
                Lang::En => format!("MinClean v{} Setup", state.version),
            },
            WindowMode::Uninstaller { state, .. } => state
                .lang
                .t("Gỡ cài đặt MinClean", "Uninstall MinClean")
                .to_string(),
        };
        let title_w = win32_ops::wide_null(&title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, title_w.as_ptr());
        }
    }

    fn activate_installer_hit(&mut self, hit: InstallerHit) -> WindowCommand {
        let mut needs_redraw = false;
        let mut cmd = WindowCommand::None;
        let mut close_running_now = false;

        if let WindowMode::Installer { state, .. } = &mut self.mode {
            match hit {
                InstallerHit::DragBar => cmd = WindowCommand::Drag,
                InstallerHit::ThemeToggle => {
                    state.light_mode = !state.light_mode;
                    needs_redraw = true;
                }
                InstallerHit::LangToggle => {
                    state.opts.lang = state.opts.lang.toggle();
                    needs_redraw = true;
                }
                InstallerHit::Minimize => cmd = WindowCommand::Minimize,
                InstallerHit::Close | InstallerHit::Cancel => cmd = WindowCommand::Close,
                InstallerHit::ScopeUser => {
                    if state.opts.scope != InstallScope::CurrentUser {
                        state.opts.scope = InstallScope::CurrentUser;
                        state.opts.install_dir = InstallScope::CurrentUser.default_install_dir();
                        state.refresh_disk_and_uac();
                        needs_redraw = true;
                    }
                }
                InstallerHit::ScopeAllUsers => {
                    if state.opts.scope != InstallScope::AllUsers {
                        state.opts.scope = InstallScope::AllUsers;
                        state.opts.install_dir = InstallScope::AllUsers.default_install_dir();
                        state.refresh_disk_and_uac();
                        needs_redraw = true;
                    }
                }
                InstallerHit::BrowseDir => {
                    let title = state.opts.lang.t(
                        "Chọn thư mục cài đặt MinClean",
                        "Select MinClean Install Folder",
                    );
                    cmd = WindowCommand::BrowseFolder { title };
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
                InstallerHit::PrimaryAction => return self.start_install_worker(),
                InstallerHit::CloseRunningAndContinue => {
                    close_running_now = true;
                }
                InstallerHit::BackToReady | InstallerHit::Retry => {
                    state.screen = InstallerScreen::Ready;
                    state.refresh_disk_and_uac();
                    needs_redraw = true;
                }
                InstallerHit::LaunchNow => {
                    cmd = WindowCommand::LaunchAppAndClose {
                        install_dir: state.opts.install_dir.clone(),
                    };
                }
            }
        }

        if close_running_now {
            self.spawn_install_thread_unchecked(true);
            return WindowCommand::None;
        }
        if needs_redraw {
            self.apply_dwm_theme();
            self.sync_window_title();
            self.redraw();
        }
        cmd
    }

    fn activate_uninstaller_hit(&mut self, hit: UninstallerHit) -> WindowCommand {
        let mut needs_redraw = false;
        let mut cmd = WindowCommand::None;

        if let WindowMode::Uninstaller { state, .. } = &mut self.mode {
            match hit {
                UninstallerHit::DragBar => cmd = WindowCommand::Drag,
                UninstallerHit::ThemeToggle => {
                    state.light_mode = !state.light_mode;
                    needs_redraw = true;
                }
                UninstallerHit::LangToggle => {
                    state.lang = state.lang.toggle();
                    needs_redraw = true;
                }
                UninstallerHit::Minimize => cmd = WindowCommand::Minimize,
                UninstallerHit::Close | UninstallerHit::Cancel | UninstallerHit::Finish => {
                    cmd = WindowCommand::Close;
                }
                UninstallerHit::TogglePurgeData => {
                    state.purge_data = !state.purge_data;
                    needs_redraw = true;
                }
                UninstallerHit::ConfirmUninstall => return self.start_uninstall_action(),
            }
        }

        if needs_redraw {
            self.apply_dwm_theme();
            self.sync_window_title();
            self.redraw();
        }
        cmd
    }

    fn handle_click(&mut self, px: f32, py: f32) -> WindowCommand {
        let lx = px / self.scale;
        let ly = py / self.scale;

        match &mut self.mode {
            WindowMode::Installer { state, hits, .. } => {
                state.focused = None;
                if let Some((_, hit)) = hits.iter().rev().find(|(r, _)| r.contains(lx, ly)) {
                    let h = *hit;
                    return self.activate_installer_hit(h);
                }
            }
            WindowMode::Uninstaller { state, hits, .. } => {
                state.focused = None;
                if let Some((_, hit)) = hits.iter().rev().find(|(r, _)| r.contains(lx, ly)) {
                    let h = *hit;
                    return self.activate_uninstaller_hit(h);
                }
            }
        }
        WindowCommand::None
    }

    fn handle_key_down(&mut self, vk: u16) -> WindowCommand {
        if vk == VK_ESCAPE {
            if !self.needs_animation() {
                return WindowCommand::Close;
            }
        } else if vk == VK_TAB {
            let reverse = unsafe { (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 };
            match &mut self.mode {
                WindowMode::Installer { state, hits, .. } => {
                    let focusables: Vec<InstallerHit> = hits
                        .iter()
                        .map(|(_, h)| *h)
                        .filter(|h| !matches!(h, InstallerHit::DragBar))
                        .collect();
                    if !focusables.is_empty() {
                        let next_idx = match state
                            .focused
                            .and_then(|f| focusables.iter().position(|x| *x == f))
                        {
                            Some(i) if reverse => (i + focusables.len() - 1) % focusables.len(),
                            Some(i) => (i + 1) % focusables.len(),
                            None if reverse => focusables.len() - 1,
                            None => 0,
                        };
                        state.focused = Some(focusables[next_idx]);
                        state.hovered = state.focused;
                        self.redraw();
                    }
                }
                WindowMode::Uninstaller { state, hits, .. } => {
                    let focusables: Vec<UninstallerHit> = hits
                        .iter()
                        .map(|(_, h)| *h)
                        .filter(|h| !matches!(h, UninstallerHit::DragBar))
                        .collect();
                    if !focusables.is_empty() {
                        let next_idx = match state
                            .focused
                            .and_then(|f| focusables.iter().position(|x| *x == f))
                        {
                            Some(i) if reverse => (i + focusables.len() - 1) % focusables.len(),
                            Some(i) => (i + 1) % focusables.len(),
                            None if reverse => focusables.len() - 1,
                            None => 0,
                        };
                        state.focused = Some(focusables[next_idx]);
                        state.hovered = state.focused;
                        self.redraw();
                    }
                }
            }
        } else if vk == VK_SPACE {
            match &self.mode {
                WindowMode::Installer { state, .. } => {
                    if let Some(hit) = state.focused {
                        return self.activate_installer_hit(hit);
                    }
                }
                WindowMode::Uninstaller { state, .. } => {
                    if let Some(hit) = state.focused {
                        return self.activate_uninstaller_hit(hit);
                    }
                }
            }
        } else if vk == VK_RETURN {
            match &self.mode {
                WindowMode::Installer { state, .. } => {
                    if let Some(hit) = state.focused {
                        return self.activate_installer_hit(hit);
                    }
                    match state.screen {
                        InstallerScreen::Ready if state.has_enough_space() => {
                            return self.start_install_worker();
                        }
                        InstallerScreen::Done => {
                            return WindowCommand::Close;
                        }
                        _ => {}
                    }
                }
                WindowMode::Uninstaller { state, .. } => {
                    if let Some(hit) = state.focused {
                        return self.activate_uninstaller_hit(hit);
                    }
                    if matches!(state.screen, UninstallerScreen::Done) {
                        return WindowCommand::Close;
                    }
                }
            }
        }
        WindowCommand::None
    }
}

/// Executes potentially re-entrant Win32/COM/modal actions AFTER dropping any `RefCell` borrow
/// on `WindowCtx`, guaranteeing zero mutable aliasing UB when Windows dispatches nested messages.
fn execute_window_command(hwnd: HWND, cell: &RefCell<WindowCtx>, cmd: WindowCommand) {
    match cmd {
        WindowCommand::None => {}
        WindowCommand::Drag => unsafe {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
        },
        WindowCommand::Minimize => unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
        },
        WindowCommand::Close => unsafe {
            DestroyWindow(hwnd);
        },
        WindowCommand::BrowseFolder { title } => {
            if let Some(chosen) = win32_ops::pick_folder_dialog(hwnd as isize, title) {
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
        WindowCommand::ElevateAndClose { args } => match win32_ops::relaunch_elevated(&args) {
            Ok(()) => unsafe {
                DestroyWindow(hwnd);
            },
            Err(e) => {
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    ctx.set_error_screen(e);
                }
            }
        },
        WindowCommand::LaunchUninstallWorkerAndClose {
            install_dir,
            scope,
            purge_data,
            lang,
        } => match win32_ops::spawn_self_deleting_uninstall_worker(
            &install_dir,
            scope,
            purge_data,
            false,
            lang,
        ) {
            Ok(_child) => unsafe {
                DestroyWindow(hwnd);
            },
            Err(e) => {
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    ctx.set_error_screen(e);
                }
            }
        },
        WindowCommand::LaunchAppAndClose { install_dir } => {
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
    // Shared reference to RefCell is sound across re-entrant Win32 callbacks; mutable borrows
    // are strictly scoped and dropped before any re-entrant Win32/modal API call.
    let cell = &*ptr;

    match msg {
        WM_ERASEBKGND => 1,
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
                match &mut ctx.mode {
                    WindowMode::Installer { state, .. } => {
                        if state.hovered.take().is_some() {
                            ctx.redraw();
                        }
                    }
                    WindowMode::Uninstaller { state, .. } => {
                        if state.hovered.take().is_some() {
                            ctx.redraw();
                        }
                    }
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
            let cmd = match cell.try_borrow_mut() {
                Ok(mut ctx) => ctx.handle_click(x, y),
                Err(_) => WindowCommand::None,
            };
            execute_window_command(hwnd, cell, cmd);
            0
        }
        WM_LBUTTONUP => 0,
        WM_KEYDOWN => {
            let cmd = match cell.try_borrow_mut() {
                Ok(mut ctx) => ctx.handle_key_down(wparam as u16),
                Err(_) => WindowCommand::None,
            };
            execute_window_command(hwnd, cell, cmd);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM_ID {
                if let Ok(mut ctx) = cell.try_borrow_mut() {
                    if !ctx.needs_animation() {
                        ctx.sync_anim_timer();
                        return 0;
                    }
                    let dt = 0.033;
                    match &mut ctx.mode {
                        WindowMode::Installer { state, .. } => {
                            state.anim_time += dt;
                        }
                        WindowMode::Uninstaller { state, .. } => {
                            state.anim_time += dt;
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
                let resize_dims = cell.try_borrow_mut().ok().map(|mut ctx| {
                    ctx.scale = new_dpi as f32 / 96.0;
                    let pw = ((ctx.logical_w as f32) * ctx.scale).round() as i32;
                    let ph = ((ctx.logical_h as f32) * ctx.scale).round() as i32;
                    (pw, ph)
                });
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
        WM_CLOSE => {
            let busy = cell
                .try_borrow()
                .map(|ctx| ctx.needs_animation())
                .unwrap_or(false);
            if busy {
                0
            } else {
                DestroyWindow(hwnd);
                0
            }
        }
        WM_DESTROY => {
            if let Ok(mut ctx) = cell.try_borrow_mut() {
                ctx.anim_timer_active = false;
            }
            KillTimer(hwnd, TIMER_ANIM_ID);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn apply_setup_dwm_chrome(hwnd: HWND, light_mode: bool) {
    unsafe {
        let dark: i32 = i32::from(!light_mode);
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
        let border_bgr: u32 = if light_mode {
            0x00D4_DDD9 // Subtle Warm Porcelain Slate border
        } else {
            0x0030_3226 // Subtle Sage Slate border (#263230 in 0x00BBGGRR)
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn run_window_loop(title: &str, logical_w: u32, logical_h: u32, mode: WindowMode) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = win32_ops::wide_null("MinCleanSetupWnd");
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

        let initial_light = match &mode {
            WindowMode::Installer { state, .. } => state.light_mode,
            WindowMode::Uninstaller { state, .. } => state.light_mode,
        };
        apply_setup_dwm_chrome(hwnd, initial_light);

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

        let ctx = WindowCtx {
            hwnd,
            logical_w,
            logical_h,
            scale,
            canvas,
            assets,
            bgra_buf: Vec::new(),
            tracking_leave: false,
            anim_timer_active: false,
            mode,
            events: Arc::new(Mutex::new(Vec::new())),
        };
        let cell_ptr = Box::into_raw(Box::new(RefCell::new(ctx)));

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cell_ptr as isize);
        {
            (*cell_ptr).borrow_mut().redraw();
        }
        ShowWindow(hwnd, SW_SHOW);

        if auto_start_install {
            let cmd = (*cell_ptr).borrow_mut().start_install_worker();
            execute_window_command(hwnd, &*cell_ptr, cmd);
        } else if auto_start_uninstall {
            let cmd = (*cell_ptr).borrow_mut().start_uninstall_action();
            execute_window_command(hwnd, &*cell_ptr, cmd);
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(cell_ptr));
    }
}

pub fn launch_installer_window(
    self_exe: PathBuf,
    trailer: SfxTrailer,
    state: InstallerState,
    auto_start: bool,
) {
    let title = match state.opts.lang {
        Lang::Vi => format!("Cài đặt MinClean v{}", trailer.version),
        Lang::En => format!("MinClean v{} Setup", trailer.version),
    };
    run_window_loop(
        &title,
        INSTALLER_W,
        INSTALLER_H,
        WindowMode::Installer {
            state: Box::new(state),
            hits: Vec::new(),
            trailer,
            self_exe,
            auto_start,
        },
    );
}

pub fn launch_uninstaller_window(state: UninstallerState, is_worker_mode: bool, auto_start: bool) {
    let title = state.lang.t("Gỡ cài đặt MinClean", "Uninstall MinClean");
    run_window_loop(
        title,
        UNINSTALLER_W,
        UNINSTALLER_H,
        WindowMode::Uninstaller {
            state,
            hits: Vec::new(),
            is_worker_mode,
            auto_start,
        },
    );
    // Schedule temp worker self-deletion ONLY after the GUI window closes and releases the file lock!
    if is_worker_mode {
        win32_ops::schedule_temp_self_delete_on_exit();
    }
}
