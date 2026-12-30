use super::{
    DryRunLine, DryRunProceed, DryRunReport, Message, MinCleanApp, NavTab, PendingConfirm,
};
use crate::i18n::{format_bytes, format_duration};
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::Task;
use minclean_core::cleaner::{self, DeleteMode};
use minclean_core::scanner;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

impl MinCleanApp {
    /// Recomputes cached Analyzer view lists (`Folders`, `LargestFiles`, `FileTypes`) outside
    /// `view()` so hovering/moving the mouse never walks the entire `FileArena` tree!
    pub(super) fn refresh_analyzer_caches(&mut self) {
        let Some(ref arena) = self.arena else {
            self.cached_largest_files.clear();
            self.cached_folders_order.clear();
            self.cached_extension_stats.clear();
            return;
        };
        let cur_id = self
            .current_node_id
            .min((arena.nodes.len().saturating_sub(1)) as u32);

        // 1. Folders sorted order
        let children = arena.children_of(cur_id);
        let mut ranked: Vec<(u32, u64)> = children
            .iter()
            .copied()
            .filter_map(|cid| {
                let cn = arena.nodes.get(cid as usize)?;
                if cn.is_deleted() {
                    return None;
                }
                Some((cid, cn.effective_size(self.use_logical)))
            })
            .collect();
        if self.use_logical {
            ranked.sort_unstable_by_key(|&(_, sz)| std::cmp::Reverse(sz));
        }
        let mut items: Vec<(usize, u32, u64)> = ranked
            .into_iter()
            .enumerate()
            .map(|(rank, (cid, sz))| (rank, cid, sz))
            .collect();
        match self.analyzer_sort {
            super::AnalyzerSort::Size => {}
            super::AnalyzerSort::Name => {
                items.sort_unstable_by(|a, b| {
                    arena
                        .node_name(a.1)
                        .to_lowercase()
                        .cmp(&arena.node_name(b.1).to_lowercase())
                });
            }
            super::AnalyzerSort::Files => {
                items.sort_unstable_by_key(|a| {
                    let n = &arena.nodes[a.1 as usize];
                    std::cmp::Reverse(if n.is_dir() { n.desc_files } else { 1 })
                });
            }
        }
        self.cached_folders_order = items;

        // 2. Largest Files (top 500) & Extension stats only when active or on demand
        if self.analyzer_view_mode == super::AnalyzerViewMode::LargestFiles {
            self.cached_largest_files = arena.top_largest_files(cur_id, self.use_logical, 500);
        } else {
            self.cached_largest_files.clear();
        }
        if self.analyzer_view_mode == super::AnalyzerViewMode::FileTypes {
            self.cached_extension_stats = arena.extension_stats(cur_id, self.use_logical);
        } else {
            self.cached_extension_stats.clear();
        }
    }

    pub(super) fn handle_analyzer_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::StartScan(path) => {
                self.scan_cancel.store(true, Ordering::SeqCst);
                self.scan_gen = self.scan_gen.saturating_add(1);
                let gen = self.scan_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.scan_cancel = cancel.clone();

                self.active_tab = NavTab::Analyzer;
                self.scanning = true;
                self.scan_target = Some(path.clone());
                self.arena = None;
                self.current_node_id = 0;
                self.hovered_node_id = None;
                self.context_node_id = None;
                self.analyzer_selected.clear();
                self.scan_progress = None;
                self.analyzer_limit = 120;
                if let Ok(mut g) = self.scan_progress_shared.lock() {
                    *g = None;
                }

                let prog_shared = self.scan_progress_shared.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            scanner::scan_target(&path, &cancel, |p| {
                                if let Ok(mut g) = prog_shared.lock() {
                                    *g = Some(p);
                                }
                            })
                            .map(Arc::new)
                        })
                        .await
                        .map_err(|e| format!("Scan panicked: {e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::ScanCompleted(g, r),
                )
            }
            Message::RescanCurrent => {
                if let Some(ref ar) = self.arena {
                    let root = ar.full_path(0);
                    return self.update(Message::StartScan(root));
                }
                Self::refresh_drives_task()
            }
            Message::PickScanFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::ScanFolderPicked,
            ),
            Message::ScanFolderPicked(Some(folder)) => self.update(Message::StartScan(folder)),
            Message::ScanFolderPicked(None) => Task::none(),
            Message::CancelScan => {
                self.scan_cancel.store(true, Ordering::SeqCst);
                self.scanning = false;
                Task::none()
            }
            Message::ScanCompleted(gen, res) => {
                if gen != self.scan_gen {
                    return Task::none();
                }
                self.scanning = false;
                match res {
                    Ok(ar) => {
                        let size_shown = ar.nodes[0].effective_size(self.use_logical);
                        let fallback_note = if let Some(ref reason) = ar.fallback_reason {
                            format!(
                                " ({}: {})",
                                self.lang.t("Chuyển Win32 do MFT", "Fallback Win32"),
                                reason
                            )
                        } else {
                            String::new()
                        };
                        let is_warn = ar.fallback_reason.is_some();
                        let msg = format!(
                            "{} {} · {}{fallback_note}",
                            self.lang.t("Quét hoàn tất trong", "Scan completed in"),
                            format_duration(ar.elapsed_ms),
                            format_bytes(size_shown)
                        );
                        self.arena = Some(ar);
                        self.current_node_id = 0;
                        self.analyzer_limit = 120;
                        self.analyzer_filter.clear();
                        self.analyzer_selected.clear();
                        self.refresh_analyzer_caches();
                        self.push_toast(false, is_warn, msg)
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            return self.push_toast(true, false, e);
                        }
                        Task::none()
                    }
                }
            }
            Message::SetVizMode(mode) => {
                self.viz_mode = mode;
                self.persist_settings();
                Task::none()
            }
            Message::SetAnalyzerViewMode(mode) => {
                self.analyzer_view_mode = mode;
                self.analyzer_limit = 120;
                self.analyzer_selected.clear();
                self.refresh_analyzer_caches();
                Task::none()
            }
            Message::ToggleUseLogical => {
                self.use_logical = !self.use_logical;
                self.persist_settings();
                self.refresh_analyzer_caches();
                Task::none()
            }
            Message::SetAnalyzerSort(sort) => {
                self.analyzer_sort = sort;
                self.refresh_analyzer_caches();
                Task::none()
            }
            Message::LoadMoreAnalyzer => {
                self.analyzer_limit = self.analyzer_limit.saturating_add(120);
                Task::none()
            }
            Message::NavigateNode(nid) => {
                if self
                    .arena
                    .as_ref()
                    .is_some_and(|ar| (nid as usize) < ar.nodes.len())
                {
                    self.current_node_id = nid;
                    self.analyzer_limit = 120;
                    self.hovered_node_id = None;
                    self.context_node_id = None;
                    self.analyzer_selected.clear();
                    self.refresh_analyzer_caches();
                }
                Task::none()
            }
            Message::ZoomOut => {
                if let Some(ref ar) = self.arena {
                    if let Some(node) = ar.nodes.get(self.current_node_id as usize) {
                        if node.parent != u32::MAX && (node.parent as usize) < ar.nodes.len() {
                            self.current_node_id = node.parent;
                            self.analyzer_limit = 120;
                            self.hovered_node_id = None;
                            self.analyzer_selected.clear();
                            self.refresh_analyzer_caches();
                        }
                    }
                }
                Task::none()
            }
            Message::AnalyzerFilterChanged(s) => {
                self.analyzer_filter = s;
                self.analyzer_limit = 120;
                Task::none()
            }
            Message::ToggleAnalyzerSelect(nid) => {
                if !self.analyzer_selected.remove(&nid) {
                    self.analyzer_selected.insert(nid);
                }
                Task::none()
            }
            Message::ClearAnalyzerSelection => {
                self.analyzer_selected.clear();
                Task::none()
            }
            Message::ToggleAnalyzerPermanent => {
                self.analyzer_permanent = !self.analyzer_permanent;
                Task::none()
            }
            Message::PreviewAnalyzerSelection => {
                let Some(ref ar) = self.arena else {
                    return Task::none();
                };
                let targets: Vec<(String, String)> = self
                    .analyzer_selected
                    .iter()
                    .filter_map(|&nid| {
                        let n = ar.nodes.get(nid as usize)?;
                        if n.is_deleted() {
                            return None;
                        }
                        Some((ar.node_name(nid).to_string(), ar.full_path(nid)))
                    })
                    .collect();
                if targets.is_empty() {
                    return Task::none();
                }
                let permanent = self.analyzer_permanent;
                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t("Đang mô phỏng (Dry-Run)...", "Running Dry-Run Preview...")
                    .to_string();

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut lines = Vec::new();
                            let mut errors = Vec::new();
                            let mut total_items = 0u64;
                            let mut total_bytes = 0u64;
                            let mut skipped_locked = 0u64;

                            for (name, path) in targets {
                                match cleaner::delete_path_safe(
                                    Path::new(&path),
                                    DeleteMode::DryRun,
                                ) {
                                    Ok(out) => {
                                        total_items = total_items.saturating_add(out.items_removed);
                                        total_bytes =
                                            total_bytes.saturating_add(out.bytes_reclaimed);
                                        skipped_locked =
                                            skipped_locked.saturating_add(out.skipped_locked);
                                        lines.push(DryRunLine {
                                            label: name,
                                            detail: path,
                                            items: out.items_removed,
                                            bytes: out.bytes_reclaimed,
                                            is_caution: permanent,
                                        });
                                    }
                                    Err(e) => {
                                        skipped_locked += 1;
                                        errors.push(e);
                                    }
                                }
                            }
                            lines.sort_unstable_by_key(|l| std::cmp::Reverse(l.bytes));

                            DryRunReport {
                                title_vi: "Tóm tắt Dry-Run — Mục đã chọn trong Analyzer"
                                    .to_string(),
                                title_en: "Dry-Run Summary — Selected Analyzer Items".to_string(),
                                total_items,
                                total_bytes,
                                skipped_locked,
                                lines,
                                errors,
                                proceed: Some(DryRunProceed::DeleteAnalyzerSelection { permanent }),
                            }
                        })
                        .await
                        .unwrap_or_else(|_| DryRunReport {
                            title_vi: "Dry-Run".to_string(),
                            title_en: "Dry-Run".to_string(),
                            total_items: 0,
                            total_bytes: 0,
                            skipped_locked: 0,
                            lines: Vec::new(),
                            errors: Vec::new(),
                            proceed: None,
                        })
                    },
                    Message::AnalyzerPreviewReady,
                )
            }
            Message::AnalyzerPreviewReady(report) => {
                self.busy_modal = false;
                self.dry_run_report = Some(report);
                Task::none()
            }
            Message::RequestDeleteSelectedNodes => {
                let Some(ref ar) = self.arena else {
                    return Task::none();
                };
                let mut nodes = Vec::new();
                let mut bytes = 0u64;
                for &nid in &self.analyzer_selected {
                    if let Some(n) = ar.nodes.get(nid as usize) {
                        if !n.is_deleted() {
                            let sz = n.effective_size(self.use_logical);
                            bytes = bytes.saturating_add(sz);
                            nodes.push((nid, ar.node_name(nid).to_string(), ar.full_path(nid), sz));
                        }
                    }
                }
                if !nodes.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::DeleteAnalyzerNodes {
                        nodes,
                        bytes,
                        permanent: self.analyzer_permanent,
                    });
                }
                Task::none()
            }
            Message::VizHover(id) => {
                self.hovered_node_id = id;
                Task::none()
            }
            Message::SunburstEvent(ev) => match ev {
                SunburstEvent::Hover(id) => {
                    self.hovered_node_id = id;
                    Task::none()
                }
                SunburstEvent::ClickFolder(id) => self.update(Message::NavigateNode(id)),
                SunburstEvent::ClickFile(id) | SunburstEvent::RightClick(id) => {
                    self.context_node_id = Some(id);
                    Task::none()
                }
                SunburstEvent::ClickCenterUp => self.update(Message::ZoomOut),
            },
            Message::TreemapEvent(ev) => match ev {
                TreemapEvent::Hover(id) => {
                    self.hovered_node_id = id;
                    Task::none()
                }
                TreemapEvent::ClickFolder(id) => self.update(Message::NavigateNode(id)),
                TreemapEvent::ClickFile(id) | TreemapEvent::RightClick(id) => {
                    self.context_node_id = Some(id);
                    Task::none()
                }
            },
            Message::OpenNodeContext(id) => {
                if self
                    .arena
                    .as_ref()
                    .is_some_and(|ar| (id as usize) < ar.nodes.len())
                {
                    self.context_node_id = Some(id);
                }
                Task::none()
            }
            Message::CloseNodeContext => {
                self.context_node_id = None;
                Task::none()
            }
            Message::RequestDeleteNode(nid, permanent) => {
                self.context_node_id = None;
                if let Some(ref ar) = self.arena {
                    if let Some(n) = ar.nodes.get(nid as usize) {
                        let sz = n.effective_size(self.use_logical);
                        self.pending_confirm = Some(PendingConfirm::DeleteAnalyzerNodes {
                            nodes: vec![(
                                nid,
                                ar.node_name(nid).to_string(),
                                ar.full_path(nid),
                                sz,
                            )],
                            bytes: sz,
                            permanent,
                        });
                    }
                }
                Task::none()
            }
            Message::JumpQuickClean => {
                self.active_tab = NavTab::Cleaner;
                if self.cleaner_targets.is_empty() && !self.cleaner_scanning {
                    return self.update(Message::ScanSystemJunk);
                }
                Task::none()
            }
            Message::ExportAnalyzerReport(is_csv) => {
                let Some(ar) = self.arena.clone() else {
                    return Task::none();
                };
                let cur_id = self
                    .current_node_id
                    .min((ar.nodes.len().saturating_sub(1)) as u32);
                let default_name = if is_csv {
                    "minclean_report.csv"
                } else {
                    "minclean_report.json"
                };
                let filter_name = if is_csv { "CSV" } else { "JSON" };
                let filter_ext = if is_csv { "csv" } else { "json" };

                Task::perform(
                    async move {
                        let Some(handle) = rfd::AsyncFileDialog::new()
                            .set_file_name(default_name)
                            .add_filter(filter_name, &[filter_ext])
                            .save_file()
                            .await
                        else {
                            return Ok((String::new(), 0));
                        };
                        let out_path = handle.path().to_path_buf();
                        let display = out_path.to_string_lossy().into_owned();
                        tokio::task::spawn_blocking(move || {
                            let rows = if is_csv {
                                ar.export_subtree_csv(cur_id, &out_path, None)?
                            } else {
                                ar.export_subtree_json(cur_id, &out_path, None)?
                            };
                            Ok((display, rows))
                        })
                        .await
                        .map_err(|e| format!("{e}"))?
                    },
                    Message::ExportAnalyzerDone,
                )
            }
            Message::ExportAnalyzerDone(res) => match res {
                Ok((path, _)) if path.is_empty() => Task::none(),
                Ok((path, rows)) => self.push_toast(
                    false,
                    false,
                    format!(
                        "{} {} {} → {path}",
                        self.lang.t("Đã xuất", "Exported"),
                        crate::i18n::format_count(rows as u64),
                        self.lang.t("dòng", "rows")
                    ),
                ),
                Err(e) => self.push_toast(true, false, e),
            },
            _ => Task::none(),
        }
    }
}
