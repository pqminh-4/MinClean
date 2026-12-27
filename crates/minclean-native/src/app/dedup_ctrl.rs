use super::{KeepPolicy, Message, MinCleanApp, PendingConfirm};
use iced::Task;
use minclean_core::dedup;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

impl MinCleanApp {
    pub(super) fn apply_dedup_policy(&mut self) {
        let Some(ref res) = self.dedup_result else {
            return;
        };
        let mut next = HashSet::new();
        for g in &res.groups {
            if g.files.len() < 2 {
                continue;
            }
            let mut keep_idx = 0usize;
            for (i, cur) in g.files.iter().enumerate().skip(1) {
                let best = &g.files[keep_idx];
                let better = match self.dedup_policy {
                    KeepPolicy::Newest => cur.modified_ts > best.modified_ts,
                    KeepPolicy::Oldest => cur.modified_ts < best.modified_ts,
                    KeepPolicy::Shortest => cur.path.len() < best.path.len(),
                };
                if better {
                    keep_idx = i;
                }
            }
            for (i, f) in g.files.iter().enumerate() {
                if i != keep_idx {
                    next.insert(f.path.clone());
                }
            }
        }
        self.dedup_remove_set = next;
    }

    /// Returns `(trash_paths, trash_bytes, hardlink_pairs, hardlink_bytes)` accurately separating
    /// same-volume hardlinkable bytes from total removable bytes.
    pub fn compute_dedup_selection(&self) -> (Vec<String>, u64, Vec<(String, String)>, u64) {
        let Some(ref res) = self.dedup_result else {
            return (Vec::new(), 0, Vec::new(), 0);
        };
        let mut paths = Vec::new();
        let mut trash_bytes = 0u64;
        let mut pairs = Vec::new();
        let mut hardlink_bytes = 0u64;

        for g in &res.groups {
            let Some(kept) = g
                .files
                .iter()
                .find(|f| !self.dedup_remove_set.contains(&f.path))
            else {
                continue;
            };
            for f in &g.files {
                if self.dedup_remove_set.contains(&f.path) {
                    paths.push(f.path.clone());
                    trash_bytes = trash_bytes.saturating_add(g.file_size);
                    if !f.volume_letter.is_empty() && f.volume_letter == kept.volume_letter {
                        pairs.push((kept.path.clone(), f.path.clone()));
                        hardlink_bytes = hardlink_bytes.saturating_add(g.file_size);
                    }
                }
            }
        }
        (paths, trash_bytes, pairs, hardlink_bytes)
    }

    pub(super) fn handle_dedup_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PickDedupRoot => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::DedupRootPicked,
            ),
            Message::DedupRootPicked(Some(s)) => {
                if !self.dedup_roots.contains(&s) {
                    self.dedup_roots.push(s);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::DedupRootPicked(None) => Task::none(),
            Message::RemoveDedupRoot(r) => {
                self.dedup_roots.retain(|x| x != &r);
                self.persist_settings();
                Task::none()
            }
            Message::SetDedupMinKb(kb) => {
                self.dedup_min_kb = kb;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleDedupPermanent => {
                self.dedup_permanent = !self.dedup_permanent;
                self.persist_settings();
                Task::none()
            }
            Message::StartDedup => {
                if self.dedup_roots.is_empty() {
                    return Task::none();
                }
                self.dedup_cancel.store(true, Ordering::SeqCst);
                self.dedup_gen = self.dedup_gen.saturating_add(1);
                let gen = self.dedup_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.dedup_cancel = cancel.clone();

                self.dedup_scanning = true;
                self.dedup_result = None;
                self.dedup_progress = None;
                self.dedup_limit = 120;
                if let Ok(mut g) = self.dedup_progress_shared.lock() {
                    *g = None;
                }

                let roots = self.dedup_roots.clone();
                let min_bytes = self.dedup_min_kb * 1024;
                let prog_shared = self.dedup_progress_shared.clone();

                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            dedup::scan_duplicates(&roots, min_bytes, &cancel, move |p| {
                                if let Ok(mut g) = prog_shared.lock() {
                                    *g = Some(p);
                                }
                            })
                        })
                        .await
                        .map_err(|e| format!("{e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::DedupCompleted(g, r),
                )
            }
            Message::CancelDedup => {
                self.dedup_cancel.store(true, Ordering::SeqCst);
                self.dedup_scanning = false;
                Task::none()
            }
            Message::DedupCompleted(gen, res) => {
                if gen != self.dedup_gen {
                    return Task::none();
                }
                self.dedup_scanning = false;
                match res {
                    Ok(data) => {
                        self.dedup_result = Some(data);
                        self.apply_dedup_policy();
                        Task::none()
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            return self.push_toast(true, false, e);
                        }
                        Task::none()
                    }
                }
            }
            Message::SetDedupPolicy(p) => {
                self.dedup_policy = p;
                self.apply_dedup_policy();
                Task::none()
            }
            Message::ToggleDedupRemove(group_hash, path) => {
                if self.dedup_remove_set.contains(&path) {
                    self.dedup_remove_set.remove(&path);
                    return Task::none();
                }
                // Guard: NEVER allow marking the LAST remaining `KEEP` copy in a group as REMOVE!
                let would_empty_group = self.dedup_result.as_ref().is_some_and(|res| {
                    res.groups
                        .iter()
                        .find(|g| g.hash == group_hash)
                        .is_some_and(|g| {
                            let kept_count = g
                                .files
                                .iter()
                                .filter(|f| !self.dedup_remove_set.contains(&f.path))
                                .count();
                            kept_count <= 1
                        })
                });
                if would_empty_group {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Phải giữ lại ít nhất 1 bản gốc (KEEP) trong mỗi nhóm trùng lặp!",
                            "At least 1 original copy (KEEP) must remain in each duplicate group!",
                        ),
                    );
                }
                self.dedup_remove_set.insert(path);
                Task::none()
            }
            Message::LoadMoreDedup => {
                self.dedup_limit = self.dedup_limit.saturating_add(120);
                Task::none()
            }
            Message::RequestDedupTrash => {
                let (paths, bytes, _, _) = self.compute_dedup_selection();
                if !paths.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::DedupTrash {
                        paths,
                        bytes,
                        permanent: self.dedup_permanent,
                    });
                }
                Task::none()
            }
            Message::RequestDedupHardlink => {
                let (_, _, pairs, hl_bytes) = self.compute_dedup_selection();
                if !pairs.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::DedupHardlink {
                        pairs,
                        bytes: hl_bytes,
                    });
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
