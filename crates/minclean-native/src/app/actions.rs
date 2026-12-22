use super::types::{DevSubTab, Message, PendingConfirm};
use super::MinCleanApp;
use crate::i18n::format_bytes;
use iced::Task;
use minclean_core::audit;
use minclean_core::cleaner::{self, CleanOutcome, DeleteMode};
use minclean_core::dedup;
use minclean_core::uninstaller::{self, LeftoverKind};
use std::path::Path;
use std::sync::Arc;

impl MinCleanApp {
    pub(super) fn handle_confirm_and_actions(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::CancelConfirm => {
                self.pending_confirm = None;
                Task::none()
            }
            Message::ConfirmExecute => {
                let Some(action) = self.pending_confirm.take() else {
                    return Task::none();
                };
                match action {
                    PendingConfirm::ClearAuditLog => {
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
                    PendingConfirm::DeleteRegBackup { path, filename } => {
                        let ok_msg = format!(
                            "{}: {filename}",
                            self.lang
                                .t("Đã xóa bản sao lưu .reg", "Deleted .reg backup")
                        );
                        return match uninstaller::delete_reg_backup(&path) {
                            Ok(()) => {
                                self.reg_backups.retain(|b| b.path != path);
                                let t1 = self.push_toast(false, false, ok_msg);
                                let t2 = self.refresh_audit_and_backups_task();
                                Task::batch([t1, t2])
                            }
                            Err(e) => self.push_toast(true, false, e),
                        };
                    }
                    _ => {}
                }

                self.busy_modal = true;
                self.busy_label = match &action {
                    PendingConfirm::CleanLeftovers { .. } => self
                        .lang
                        .t(
                            "Đang sao lưu .reg & dọn tàn dư...",
                            "Backing up .reg & cleaning leftovers...",
                        )
                        .to_string(),
                    _ => self
                        .lang
                        .t(
                            "Đang thực thi dọn dẹp an toàn...",
                            "Executing safe cleanup...",
                        )
                        .to_string(),
                };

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
                        let path_for_sync = path.clone();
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
                                deleted_node_ids: vec![node_id],
                                deleted_paths: vec![path_for_sync],
                                result,
                            },
                        )
                    }
                    PendingConfirm::DeleteAnalyzerBatch {
                        nodes, permanent, ..
                    } => {
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        let node_ids: Vec<u32> = nodes.iter().map(|(id, _)| *id).collect();
                        let paths: Vec<String> = nodes.iter().map(|(_, p)| p.clone()).collect();
                        let paths_sync = paths.clone();
                        self.analyzer_selected.clear();
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let mut out = CleanOutcome::default();
                                    for p in &paths {
                                        match cleaner::delete_path_safe(Path::new(p), mode) {
                                            Ok(part) => {
                                                out.items_removed += part.items_removed;
                                                out.bytes_reclaimed += part.bytes_reclaimed;
                                                out.skipped_locked += part.skipped_locked;
                                                out.errors.extend(part.errors);
                                            }
                                            Err(e) => {
                                                out.skipped_locked += 1;
                                                out.errors.push(e);
                                            }
                                        }
                                    }
                                    if out.items_removed > 0 {
                                        audit::record_audit(
                                            "analyzer",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            format!("Batch Delete ({} targets)", paths.len()),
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
                                deleted_node_ids: node_ids,
                                deleted_paths: paths_sync,
                                result,
                            },
                        )
                    }
                    PendingConfirm::CleanSystem { ids, permanent, .. } => {
                        // C4 FIX: Only use Permanent when user explicitly enabled Permanent mode!
                        // `minclean-core` runs `win_recycle_bin` FIRST before moving other targets to Recycle Bin.
                        let mode = if permanent {
                            DeleteMode::Permanent
                        } else {
                            DeleteMode::RecycleBin
                        };
                        let sync_paths: Vec<String> = self
                            .cleaner_targets
                            .iter()
                            .filter(|t| ids.contains(&t.id))
                            .flat_map(|t| t.paths.iter().cloned())
                            .collect();
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let out = cleaner::clean_system_targets(&ids, mode);
                                    if out.items_removed > 0 || out.bytes_reclaimed > 0 {
                                        audit::record_audit(
                                            "cleaner",
                                            if permanent {
                                                "permanent_delete"
                                            } else {
                                                "recycle_bin"
                                            },
                                            format!("System/GPU ({})", ids.join(", ")),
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
                                module: "cleaner".to_string(),
                                deleted_node_ids: Vec::new(),
                                deleted_paths: sync_paths,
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
                        let sync_paths = if contents_only {
                            Vec::new()
                        } else {
                            paths.clone()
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
                            move |result| Message::ActionCompleted {
                                module: "dev".to_string(),
                                deleted_node_ids: Vec::new(),
                                deleted_paths: sync_paths,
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
                        let sync_paths = paths.clone();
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
                            move |result| Message::ActionCompleted {
                                module: "dedup".to_string(),
                                deleted_node_ids: Vec::new(),
                                deleted_paths: sync_paths,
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
                                        format!(
                                            "NTFS Hardlink Merge ({} files)",
                                            out.items_removed
                                        ),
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
                            deleted_paths: Vec::new(),
                            result,
                        },
                    ),
                    PendingConfirm::CleanLeftovers {
                        app_name, items, ..
                    } => {
                        self.leftover_report = None;
                        self.leftover_selected.clear();
                        let sync_paths: Vec<String> = items
                            .iter()
                            .filter(|i| !matches!(i.kind, LeftoverKind::Registry))
                            .map(|i| i.path.clone())
                            .collect();
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let (out, backup) = uninstaller::clean_selected_leftovers(
                                        &app_name,
                                        &items,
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
                            move |result| Message::ActionCompleted {
                                module: "uninstaller".to_string(),
                                deleted_node_ids: Vec::new(),
                                deleted_paths: sync_paths,
                                result,
                            },
                        )
                    }
                    PendingConfirm::ClearAuditLog | PendingConfirm::DeleteRegBackup { .. } => {
                        Task::none()
                    }
                }
            }
            Message::ActionCompleted {
                module,
                deleted_node_ids,
                deleted_paths,
                result,
            } => {
                self.busy_modal = false;
                let audit_task = self.refresh_audit_and_backups_task();

                let mut items_removed = 0u64;
                let mut deleted_cleanly = false;
                let toast_task = match result {
                    Ok(out) => {
                        items_removed = out.items_removed;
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

                // H7 FIX: Sync in-memory `FileArena` for deletions coming from Dev / Dedup / Uninstaller
                if module != "analyzer" && deleted_cleanly && !deleted_paths.is_empty() {
                    if let Some(ref mut ar_arc) = self.arena {
                        if let Some(ar_mut) = Arc::get_mut(ar_arc) {
                            for p in &deleted_paths {
                                if let Some(nid) = ar_mut.find_node_by_path(p) {
                                    if nid != 0 {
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
                                }
                            }
                            self.hovered_node_id = None;
                        }
                    }
                }

                let followup = match module.as_str() {
                    "cleaner" => self.update(Message::ScanSystemJunk),
                    "dev" => {
                        self.dev_selected.clear();
                        if self.dev_subtab == DevSubTab::GlobalCaches {
                            self.update(Message::RefreshGlobalDevCaches)
                        } else {
                            self.update(Message::ScanDevProjects(self.dev_last_from_mft))
                        }
                    }
                    // H16 FIX: Only rescan Dedup if items were actually removed and roots are non-empty
                    "dedup" => {
                        if items_removed > 0 && !self.dedup_roots.is_empty() {
                            self.update(Message::StartDedup)
                        } else {
                            Task::none()
                        }
                    }
                    "uninstaller" => self.update(Message::RefreshInstalledApps),
                    "analyzer" => {
                        if items_removed == 0 {
                            Task::none()
                        } else if deleted_cleanly && !deleted_node_ids.is_empty() {
                            let mut updated_in_place = false;
                            if let Some(ref mut ar_arc) = self.arena {
                                if let Some(ar_mut) = Arc::get_mut(ar_arc) {
                                    for nid in deleted_node_ids {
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
                                Task::none()
                            } else if let Some(ref ar) = self.arena {
                                let root = ar.full_path(0);
                                self.update(Message::StartScan(root))
                            } else {
                                Task::none()
                            }
                        } else if let Some(ref ar) = self.arena {
                            // Partial delete (`items_removed > 0 && skipped_locked > 0`): rescan so sizes stay true!
                            let root = ar.full_path(0);
                            self.update(Message::StartScan(root))
                        } else {
                            Task::none()
                        }
                    }
                    _ => Task::none(),
                };

                Task::batch([toast_task, drives_task, audit_task, followup])
            }
            _ => Task::none(),
        }
    }
}
