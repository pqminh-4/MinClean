use super::types::{
    AnalyzerCacheKey, AnalyzerSort, AnalyzerViewMode, DryRunItem, DryRunReport, Message, NavTab,
    PendingConfirm, SortDir,
};
use super::MinCleanApp;
use crate::i18n::{format_bytes, format_duration};
use crate::viz::sunburst::SunburstEvent;
use crate::viz::treemap::TreemapEvent;
use iced::Task;
use minclean_core::cleaner::{self, DeleteMode};
use minclean_core::scanner;
use minclean_core::scanner::arena::FileArena;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

impl MinCleanApp {
    /// Returns cached `(rank_in_size_order, node_id, effective_bytes)` for the active Analyzer view
    /// (`Folders` or `LargestFiles`), recomputing only when arena/node/sort/filter/mode changes.
    pub fn analyzer_visible_rows(
        &self,
        arena: &Arc<FileArena>,
        cur_id: u32,
    ) -> Vec<(usize, u32, u64)> {
        let key = AnalyzerCacheKey {
            arena_ptr: Arc::as_ptr(arena) as usize,
            arena_gen: arena.generation,
            node_id: cur_id,
            use_logical: self.use_logical,
            sort: Some(self.analyzer_sort),
            sort_dir: Some(self.analyzer_sort_dir),
            filter: self.analyzer_filter.trim().to_ascii_lowercase(),
            view_mode: Some(self.analyzer_view_mode),
        };

        {
            let cache = self.analyzer_list_cache.borrow();
            if cache.key == key {
                return cache.items.clone();
            }
        }

        let items = match self.analyzer_view_mode {
            AnalyzerViewMode::Folders => {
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

                let mut visible: Vec<(usize, u32, u64)> = ranked
                    .into_iter()
                    .enumerate()
                    .filter(|&(_, (cid, _))| {
                        key.filter.is_empty()
                            || arena
                                .node_name(cid)
                                .to_ascii_lowercase()
                                .contains(&key.filter)
                    })
                    .map(|(rank, (cid, sz))| (rank, cid, sz))
                    .collect();

                let asc = self.analyzer_sort_dir == SortDir::Asc;
                match self.analyzer_sort {
                    AnalyzerSort::Size => {
                        if asc {
                            visible.sort_unstable_by_key(|a| a.2);
                        }
                    }
                    AnalyzerSort::Name => {
                        visible.sort_unstable_by(|a, b| {
                            let ord = arena
                                .node_name(a.1)
                                .to_ascii_lowercase()
                                .cmp(&arena.node_name(b.1).to_ascii_lowercase());
                            if asc {
                                ord
                            } else {
                                ord.reverse()
                            }
                        });
                    }
                    AnalyzerSort::Files => {
                        visible.sort_unstable_by(|a, b| {
                            let na = &arena.nodes[a.1 as usize];
                            let nb = &arena.nodes[b.1 as usize];
                            let ca = if na.is_dir() { na.desc_files } else { 1 };
                            let cb = if nb.is_dir() { nb.desc_files } else { 1 };
                            let ord = cb.cmp(&ca);
                            if asc {
                                ord.reverse()
                            } else {
                                ord
                            }
                        });
                    }
                }
                visible
            }
            AnalyzerViewMode::LargestFiles => {
                let top = arena.top_largest_files(cur_id, self.use_logical, 500);
                let mut visible: Vec<(usize, u32, u64)> = top
                    .into_iter()
                    .enumerate()
                    .filter(|&(_, fid)| {
                        key.filter.is_empty()
                            || arena
                                .node_name(fid)
                                .to_ascii_lowercase()
                                .contains(&key.filter)
                            || arena
                                .full_path(fid)
                                .to_ascii_lowercase()
                                .contains(&key.filter)
                    })
                    .map(|(rank, fid)| {
                        let sz = arena
                            .nodes
                            .get(fid as usize)
                            .map(|n| n.effective_size(self.use_logical))
                            .unwrap_or(0);
                        (rank, fid, sz)
                    })
                    .collect();

                let asc = self.analyzer_sort_dir == SortDir::Asc;
                match self.analyzer_sort {
                    AnalyzerSort::Size | AnalyzerSort::Files => {
                        if asc {
                            visible.sort_unstable_by_key(|a| a.2);
                        }
                    }
                    AnalyzerSort::Name => {
                        visible.sort_unstable_by(|a, b| {
                            let ord = arena
                                .node_name(a.1)
                                .to_ascii_lowercase()
                                .cmp(&arena.node_name(b.1).to_ascii_lowercase());
                            if asc {
                                ord
                            } else {
                                ord.reverse()
                            }
                        });
                    }
                }
                visible
            }
        };

        let mut cache = self.analyzer_list_cache.borrow_mut();
        cache.key = key;
        cache.items = items.clone();
        items
    }

    pub(super) fn handle_analyzer(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::StartScan(path) => {
                self.scan_cancel.store(true, Ordering::SeqCst);
                self.scan_gen = self.scan_gen.saturating_add(1);
                let gen = self.scan_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.scan_cancel = cancel.clone();

                // Allocate fresh per-run progress mutex so cancelled workers cannot overwrite new scan progress
                let prog_shared = Arc::new(Mutex::new(None));
                self.scan_progress_shared = prog_shared.clone();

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
                self.scan_gen = self.scan_gen.saturating_add(1);
                self.scan_progress_shared = Arc::new(Mutex::new(None));
                self.scanning = false;
                self.scan_progress = None;
                Task::none()
            }
            Message::ScanCompleted(gen, res) => {
                if gen != self.scan_gen {
                    return Task::none();
                }
                self.scanning = false;
                self.scan_progress = None;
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
                self.persist_settings_task()
            }
            Message::SetAnalyzerViewMode(mode) => {
                self.analyzer_view_mode = mode;
                self.analyzer_limit = 120;
                self.analyzer_selected.clear();
                Task::none()
            }
            Message::ToggleUseLogical => {
                self.use_logical = !self.use_logical;
                self.persist_settings_task()
            }
            Message::SetAnalyzerSort(sort) => {
                if self.analyzer_sort == sort {
                    self.analyzer_sort_dir = self.analyzer_sort_dir.toggle();
                } else {
                    self.analyzer_sort = sort;
                    self.analyzer_sort_dir = match sort {
                        AnalyzerSort::Name => SortDir::Asc,
                        AnalyzerSort::Size | AnalyzerSort::Files => SortDir::Desc,
                    };
                }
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
                }
                Task::none()
            }
            Message::GoHomeNode => {
                if self.arena.is_some() && self.current_node_id != 0 {
                    self.current_node_id = 0;
                    self.analyzer_limit = 120;
                    self.hovered_node_id = None;
                    self.context_node_id = None;
                    self.analyzer_selected.clear();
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
            Message::RequestDeleteNode(nid, permanent) => {
                self.context_node_id = None;
                if let Some(ref ar) = self.arena {
                    if let Some(n) = ar.nodes.get(nid as usize) {
                        self.pending_confirm = Some(PendingConfirm::DeleteAnalyzerNode {
                            node_id: nid,
                            name: ar.node_name(nid).to_string(),
                            path: ar.full_path(nid),
                            bytes: n.effective_size(self.use_logical),
                            permanent,
                        });
                    }
                }
                Task::none()
            }
            Message::RequestDeleteAnalyzerBatch(permanent) => {
                if let Some(ref ar) = self.arena {
                    let mut nodes = Vec::new();
                    let mut bytes = 0u64;
                    for &nid in &self.analyzer_selected {
                        if let Some(n) = ar.nodes.get(nid as usize) {
                            if !n.is_deleted() {
                                nodes.push((nid, ar.full_path(nid)));
                                bytes = bytes.saturating_add(n.effective_size(self.use_logical));
                            }
                        }
                    }
                    if !nodes.is_empty() {
                        self.pending_confirm = Some(PendingConfirm::DeleteAnalyzerBatch {
                            nodes,
                            bytes,
                            permanent,
                        });
                    }
                }
                Task::none()
            }
            Message::PreviewAnalyzerNodeDryRun(nid) => {
                self.context_node_id = None;
                let Some(ref ar) = self.arena else {
                    return Task::none();
                };
                if (nid as usize) >= ar.nodes.len() {
                    return Task::none();
                }
                let path = ar.full_path(nid);
                let name = ar.node_name(nid).to_string();
                self.spawn_paths_dry_run(
                    self.lang
                        .t(
                            "Mô phỏng Dry-Run — Disk Analyzer",
                            "Dry-Run Preview — Disk Analyzer",
                        )
                        .to_string(),
                    "analyzer".to_string(),
                    vec![(name, path)],
                    false,
                )
            }
            Message::PreviewAnalyzerBatchDryRun => {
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
                self.spawn_paths_dry_run(
                    self.lang
                        .t(
                            "Mô phỏng Dry-Run — Chọn hàng loạt",
                            "Dry-Run Preview — Batch Selection",
                        )
                        .to_string(),
                    "analyzer".to_string(),
                    targets,
                    false,
                )
            }
            Message::JumpQuickClean => {
                self.active_tab = NavTab::Cleaner;
                if self.cleaner_targets.is_empty() && !self.cleaner_scanning {
                    return self.update(Message::ScanSystemJunk);
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    pub(super) fn spawn_paths_dry_run(
        &mut self,
        title: String,
        module: String,
        targets: Vec<(String, String)>,
        contents_only: bool,
    ) -> Task<Message> {
        self.busy_modal = true;
        self.busy_label = self
            .lang
            .t(
                "Đang chạy mô phỏng Dry-Run an toàn...",
                "Running safe Dry-Run simulation...",
            )
            .to_string();

        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let mut total_items = 0u64;
                    let mut total_bytes = 0u64;
                    let mut skipped_locked = 0u64;
                    let mut errors = Vec::new();
                    let mut items = Vec::new();

                    for (label, path) in targets {
                        let res = if contents_only {
                            Ok(cleaner::clean_dev_paths(
                                std::slice::from_ref(&path),
                                DeleteMode::DryRun,
                                true,
                            ))
                        } else {
                            cleaner::delete_path_safe(Path::new(&path), DeleteMode::DryRun)
                        };
                        match res {
                            Ok(out) => {
                                total_items = total_items.saturating_add(out.items_removed);
                                total_bytes = total_bytes.saturating_add(out.bytes_reclaimed);
                                skipped_locked = skipped_locked.saturating_add(out.skipped_locked);
                                errors.extend(out.errors);
                                items.push(DryRunItem {
                                    label,
                                    path,
                                    bytes: out.bytes_reclaimed,
                                });
                            }
                            Err(e) => {
                                skipped_locked = skipped_locked.saturating_add(1);
                                errors.push(e);
                            }
                        }
                    }

                    DryRunReport {
                        title,
                        module,
                        total_items,
                        total_bytes,
                        skipped_locked,
                        errors,
                        items,
                    }
                })
                .await
                .unwrap_or_else(|e| DryRunReport {
                    title: "Dry-Run".to_string(),
                    module: String::new(),
                    total_items: 0,
                    total_bytes: 0,
                    skipped_locked: 0,
                    errors: vec![format!("Dry-Run worker failed: {e}")],
                    items: Vec::new(),
                })
            },
            Message::DryRunPreviewReady,
        )
    }
}
