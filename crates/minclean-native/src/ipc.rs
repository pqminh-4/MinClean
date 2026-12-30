use iced::futures::SinkExt;
use iced::Subscription;

#[cfg(windows)]
fn pipe_name() -> String {
    let raw_user = std::env::var("USERNAME").unwrap_or_else(|_| "user".to_string());
    let safe_user: String = raw_user
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(32)
        .collect();
    format!(r"\\.\pipe\MinClean_IPC_{safe_user}")
}

/// Attempts to hand off a `--scan <path>` (or window focus) request to an already-running
/// MinClean instance belonging to the current Windows user. Returns `true` if handed off
/// successfully so the newly launched process can exit cleanly without duplicating RAM.
#[cfg(windows)]
pub fn try_handoff_to_existing_instance(scan_path: Option<&str>) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING,
    };

    let pname = pipe_name();
    let wide: Vec<u16> = OsStr::new(&pname).encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return false;
    }

    let payload = match scan_path {
        Some(p) if !p.trim().is_empty() => format!("SCAN:{p}\n"),
        _ => "FOCUS\n".to_string(),
    };
    let bytes = payload.as_bytes();
    let mut written: u32 = 0;
    let ok = unsafe {
        WriteFile(
            handle,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    unsafe { CloseHandle(handle) };
    ok != 0 && written > 0
}

#[cfg(not(windows))]
pub fn try_handoff_to_existing_instance(_scan_path: Option<&str>) -> bool {
    false
}

/// Zero-polling background subscription listening on the per-user Win32 Named Pipe so Explorer
/// context-menu launches ("Scan with MinClean") route directly into the active window.
pub fn ipc_subscription() -> Subscription<Option<String>> {
    Subscription::run(ipc_stream)
}

fn ipc_stream() -> impl iced::futures::Stream<Item = Option<String>> {
    iced::stream::channel(
        8,
        |mut output: iced::futures::channel::mpsc::Sender<Option<String>>| async move {
            #[cfg(windows)]
            {
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Option<String>>();
                std::thread::Builder::new()
                    .name("minclean-ipc".to_string())
                    .spawn(move || run_win32_pipe_server(tx))
                    .ok();

                while let Some(item) = rx.recv().await {
                    if output.send(item).await.is_err() {
                        break;
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = &mut output;
                std::future::pending::<()>().await;
            }
        },
    )
}

#[cfg(windows)]
fn run_win32_pipe_server(tx: tokio::sync::mpsc::UnboundedSender<Option<String>>) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    let pname = pipe_name();
    let wide: Vec<u16> = OsStr::new(&pname).encode_wide().chain(Some(0)).collect();

    loop {
        let pipe = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                4,
                0,
                4096,
                0,
                std::ptr::null(),
            )
        };
        if pipe == INVALID_HANDLE_VALUE || pipe.is_null() {
            // Another instance already owns the pipe or pipe creation failed; sleep briefly and retry
            std::thread::sleep(std::time::Duration::from_secs(2));
            continue;
        }

        let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
        let last_err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
        if connected != 0 || last_err == ERROR_PIPE_CONNECTED {
            let mut buf = [0u8; 4096];
            let mut read: u32 = 0;
            let ok = unsafe {
                ReadFile(
                    pipe,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 && read > 0 {
                let raw = String::from_utf8_lossy(&buf[..read as usize])
                    .trim()
                    .to_string();
                let msg = raw
                    .strip_prefix("SCAN:")
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty());
                if tx.send(msg).is_err() {
                    unsafe {
                        DisconnectNamedPipe(pipe);
                        CloseHandle(pipe);
                    }
                    break;
                }
            }
            unsafe {
                DisconnectNamedPipe(pipe);
            }
        }
        unsafe {
            CloseHandle(pipe);
        }
    }
}
