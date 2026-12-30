use super::{DevSubTab, Message, MinCleanApp, PendingConfirm};
use crate::i18n::format_bytes;
use iced::Task;
use minclean_core::audit;
use minclean_core::cleaner::{self, CleanOutcome, DeleteMode};
use minclean_core::dedup;
use minclean_core::uninstaller;
use std::path::Path;
use std::sync::Arc;

/// Separates `win_recycle_bin` from other cleaner target IDs so emptying the Recycle Bin
/// never silently forces Temp/Cache targets into `DeleteMode::Permanent`.
pub(super) fn split_cleaner_target_ids(ids: &[String]) -> (Vec<String>, Vec<String>) {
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

impl MinCleanApp {
    pub(super) fn handle_confirm_execute(&mut self) -> Task<Message> {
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
                self.lang
                    .t("Đã xóa nhật ký Audit Log.", "Audit log cleared."),
            );
        }
        if let PendingConfirm::UninstallApp { app, prefer_quiet } = action {
            return self.update(Message::LaunchAppUninstall(*app, prefer_quiet));
        }
        if let PendingConfirm::BatchUninstallApps { mut apps } = action {
            self.uninst_batch_selected.clear();
            apps.reverse();
            if let Some(first) = apps.pop() {
                self.uninst_batch_queue = apps;
                let prefer_quiet = !first.quiet_uninstall_string.trim().is_empty();
                return self.update(Message::LaunchAppUninstall(first, prefer_quiet));
            }
            return Task::none();
        }
        if let PendingConfirm::DeleteRegBackup { path } = action {
            return self.update(Message::DeleteRegBackup(path));
        }

        self.busy_modal = true;
        self.busy_label = self
            .lang
            .t(
                "Đang thực thi dọn dẹp an toàn...",
                "Executing safe cleanup...",
            )
            .to_string();

        match action {
            PendingConfirm::DeleteAnalyzerNodes {
                nodes, permanent, ..
            } => {
                let mode = if permanent {
                    DeleteMode::Permanent
                } else {
                    DeleteMode::RecycleBin
                };
                Task::perform(
                    async move {
                        let (deleted_ids, res) = tokio::task::spawn_blocking(move || {
                            let mut combined = CleanOutcome::default();
                            let mut deleted_ids = Vec::new();
                            for (nid, _name, path, _bytes) in nodes {
                                match cleaner::delete_path_safe(Path::new(&path), mode) {
                                    Ok(out) => {
                                        if (out.items_removed > 0 && out.skipped_locked == 0)
                                            || !Path::new(&path).exists()
                                        {
                                            deleted_ids.push(nid);
                                        }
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
                                        combined.items_removed += out.items_removed;
                                        combined.bytes_reclaimed += out.bytes_reclaimed;
                                        combined.skipped_locked += out.skipped_locked;
                                        combined.errors.extend(out.errors);
                                    }
                                    Err(e) => {
                                        combined.skipped_locked += 1;
                                        combined.errors.push(e);
                                    }
                                }
                            }
                            (deleted_ids, Ok(combined))
                        })
                        .await
                        .unwrap_or_else(|e| (Vec::new(), Err(format!("{e}"))));
                        (deleted_ids, res)
                    },
                    |(deleted_node_ids, result)| Message::ActionCompleted {
                        module: "analyzer".to_string(),
                        deleted_node_ids,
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
                            let (recycle_ids, other_ids) = split_cleaner_target_ids(&ids);
                            let mut combined = CleanOutcome::default();

                            // Empty existing Recycle Bin FIRST so files moved to Recycle Bin
                            // by other targets in the same run remain safely recoverable.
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

                            if !other_ids.is_empty() {
                                let other_out =
                                    cleaner::clean_system_targets(&other_ids, non_recycle_mode);
                                if other_out.items_removed > 0 || other_out.bytes_reclaimed > 0 {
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
                        deleted_node_ids: Vec::new(),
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
                        deleted_node_ids: Vec::new(),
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
                        deleted_node_ids: Vec::new(),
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
                    deleted_node_ids: Vec::new(),
                    result,
                },
            ),
            PendingConfirm::ClearAuditLog
            | PendingConfirm::UninstallApp { .. }
            | PendingConfirm::BatchUninstallApps { .. }
            | PendingConfirm::DeleteRegBackup { .. } => Task::none(),
        }
    }

    pub(super) fn handle_action_completed(
        &mut self,
        module: String,
        deleted_node_ids: Vec<u32>,
        result: Result<CleanOutcome, String>,
    ) -> Task<Message> {
        self.busy_modal = false;
        self.audit_entries = audit::read_audit_history();
        self.reg_backups = uninstaller::list_reg_backups();

        let mut removed_any = false;
        let toast_task = match result {
            Ok(out) => {
                if out.bytes_reclaimed > 0 {
                    self.lifetime_reclaimed_bytes = self
                        .lifetime_reclaimed_bytes
                        .saturating_add(out.bytes_reclaimed);
                    self.persist_settings();
                }
                removed_any = out.items_removed > 0;
                if out.items_removed == 0 && (out.skipped_locked > 0 || !out.errors.is_empty()) {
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
            "cleaner" if removed_any => self.update(Message::ScanSystemJunk),
            "dev" if removed_any => {
                self.dev_selected.clear();
                if self.dev_subtab == DevSubTab::GlobalCaches {
                    self.update(Message::RefreshGlobalDevCaches)
                } else {
                    self.update(Message::ScanDevProjects(self.dev_last_from_mft))
                }
            }
            "dedup" if removed_any => self.update(Message::StartDedup),
            "uninstaller" if removed_any => self.update(Message::RefreshInstalledApps),
            "analyzer" => {
                for &nid in &deleted_node_ids {
                    self.analyzer_selected.remove(&nid);
                }
                if !deleted_node_ids.is_empty() {
                    let mut updated_in_place = false;
                    if let Some(ref mut ar_arc) = self.arena {
                        if let Some(ar_mut) = Arc::get_mut(ar_arc) {
                            for &nid in &deleted_node_ids {
                                if self.current_node_id == nid {
                                    let parent = ar_mut
                                        .nodes
                                        .get(nid as usize)
                                        .map(|n| n.parent)
                                        .unwrap_or(0);
                                    self.current_node_id =
                                        if parent == u32::MAX { 0 } else { parent };
                                }
                                ar_mut.mark_deleted(nid);
                            }
                            self.hovered_node_id = None;
                            updated_in_place = true;
                        }
                    }
                    if updated_in_place {
                        self.refresh_analyzer_caches();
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
}
