pub mod drives;
pub mod elevation;

pub use drives::{list_drives, query_volume_cluster_size, DriveInfo, MediaType};
pub use elevation::{get_elevation_status, is_elevated, relaunch_as_admin, ElevationStatus};

pub fn open_in_explorer(path: &str) -> Result<(), String> {
    let cleaned = path.trim().replace('/', "\\");
    if cleaned.is_empty() {
        return Err("Cannot open empty path in Explorer".to_string());
    }
    let p = std::path::Path::new(&cleaned);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        if p.is_file() {
            // `explorer.exe` expects raw `/select,"C:\Path With Spaces\file.ext"`
            cmd.raw_arg(format!("/select,\"{cleaned}\""));
        } else {
            cmd.arg(&cleaned);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = p;
        Err("Explorer is only supported on Windows".to_string())
    }
}

pub fn open_in_terminal(path: &str) -> Result<(), String> {
    let cleaned = path.trim().replace('/', "\\");
    let target = std::path::Path::new(&cleaned);
    let mut dir = if target.is_file() {
        target
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| cleaned.clone())
    } else {
        cleaned
    };

    // Ensure drive roots like "C:" include backslash
    if dir.len() == 2 && dir.ends_with(':') {
        dir.push('\\');
    }

    // `wt.exe -d` handles drive root safely when passed as `C:\.` if needed, or clean path
    let wt_dir = if dir.len() == 3 && dir.ends_with(":\\") {
        format!("{dir}.")
    } else {
        dir.clone()
    };

    if std::process::Command::new("wt.exe")
        .args(["-d", &wt_dir])
        .spawn()
        .is_ok()
    {
        return Ok(());
    }
    std::process::Command::new("powershell.exe")
        .args([
            "-NoExit",
            "-Command",
            &format!("Set-Location -LiteralPath '{}'", dir.replace('\'', "''")),
        ])
        .spawn()
        .map_err(|e| format!("Failed to open terminal: {e}"))?;
    Ok(())
}
