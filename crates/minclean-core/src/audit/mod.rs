use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;

static AUDIT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub timestamp: String,
    pub module: String,
    pub action: String,
    pub summary: String,
    pub items_removed: u64,
    pub bytes_reclaimed: u64,
    pub skipped_locked: u64,
    pub backup_path: Option<String>,
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("MinClean");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn backup_dir() -> PathBuf {
    let dir = app_data_dir().join("backups");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn audit_log_path() -> PathBuf {
    app_data_dir().join("audit.jsonl")
}

const MAX_AUDIT_LINES: usize = 2_000;
const ROTATE_TRIGGER_LINES: usize = 2_500;

fn rotate_audit_log_if_needed(path: &PathBuf) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() <= ROTATE_TRIGGER_LINES {
        return;
    }
    let keep = &lines[lines.len() - MAX_AUDIT_LINES..];
    let tmp = path.with_extension("jsonl.tmp");
    if let Ok(mut f) = fs::File::create(&tmp) {
        for line in keep {
            let _ = writeln!(f, "{line}");
        }
        let _ = f.flush();
        drop(f);
        for attempt in 0..4 {
            if fs::rename(&tmp, path).is_ok() {
                break;
            }
            if attempt < 3 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

pub fn record_audit(
    module: &str,
    action: &str,
    summary: String,
    items_removed: u64,
    bytes_reclaimed: u64,
    skipped_locked: u64,
    backup_path: Option<String>,
) -> AuditEntry {
    let now = Utc::now();
    let entry = AuditEntry {
        id: format!("{}", now.timestamp_micros()),
        timestamp: now.to_rfc3339(),
        module: module.to_string(),
        action: action.to_string(),
        summary,
        items_removed,
        bytes_reclaimed,
        skipped_locked,
        backup_path,
    };

    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = audit_log_path();
    if let Ok(line) = serde_json::to_string(&entry) {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(file, "{line}");
        }
    }
    rotate_audit_log_if_needed(&path);
    entry
}

pub fn read_audit_history() -> Vec<AuditEntry> {
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = audit_log_path();
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut entries: Vec<AuditEntry> = reader
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<AuditEntry>(&line).ok())
        .collect();
    entries.reverse(); // Newest first
    entries
}

pub fn clear_audit_history() -> Result<(), String> {
    let _guard = AUDIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = audit_log_path();
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("Failed to clear audit log: {e}"))?;
    }
    Ok(())
}
