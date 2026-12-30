use super::{DevSubTab, Message, MinCleanApp, PendingConfirm};
use iced::Task;
use minclean_core::cleaner;
use std::collections::HashSet;

impl MinCleanApp {
    pub fn dev_artifact_matches_filters(&self, a: &cleaner::DevArtifactDto) -> bool {
        let stale_ok = self.dev_stale_days == 0
            || crate::i18n::days_since(a.last_touched_ts) >= self.dev_stale_days;
        if !stale_ok {
            return false;
        }
        if let Some(ref eco) = self.dev_ecosystem_filter {
            if !a.ecosystem.eq_ignore_ascii_case(eco) {
                return false;
            }
        }
        let q = self.dev_filter.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        a.project_name.to_lowercase().contains(&q)
            || a.artifact_kind.to_lowercase().contains(&q)
            || a.ecosystem.to_lowercase().contains(&q)
            || a.artifact_path.to_lowercase().contains(&q)
    }

    pub fn dev_cache_matches_filters(&self, c: &cleaner::GlobalDevCacheDto) -> bool {
        if let Some(ref eco) = self.dev_ecosystem_filter {
            if !c.ecosystem.eq_ignore_ascii_case(eco) {
                return false;
            }
        }
        let q = self.dev_filter.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        c.name.to_lowercase().contains(&q)
            || c.ecosystem.to_lowercase().contains(&q)
            || c.path.to_lowercase().contains(&q)
    }

    fn prune_hidden_dev_selections(&mut self) {
        let allowed: HashSet<String> = match self.dev_subtab {
            DevSubTab::Projects => self
                .dev_artifacts
                .iter()
                .filter(|a| self.dev_artifact_matches_filters(a))
                .map(|a| a.artifact_path.clone())
                .collect(),
            DevSubTab::GlobalCaches => self
                .dev_global_caches
                .iter()
                .filter(|c| !c.read_only_info && self.dev_cache_matches_filters(c))
                .map(|c| c.path.clone())
                .collect(),
        };
        self.dev_selected.retain(|p| allowed.contains(p));
    }

    pub(super) fn handle_dev_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SetDevSubTab(st) => {
                self.dev_subtab = st;
                self.dev_selected.clear();
                self.dev_ecosystem_filter = None;
                if st == DevSubTab::GlobalCaches
                    && !self.dev_global_caches_loaded
                    && !self.dev_global_caches_loading
                {
                    return self.update(Message::RefreshGlobalDevCaches);
                }
                Task::none()
            }
            Message::DevFilterChanged(q) => {
                self.dev_filter = q;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::SetDevEcosystemFilter(eco) => {
                self.dev_ecosystem_filter = eco;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::PickDevRoot => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_string_lossy().into_owned())
                },
                Message::DevRootPicked,
            ),
            Message::DevRootPicked(Some(s)) => {
                if !self.dev_roots.contains(&s) {
                    self.dev_roots.push(s);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::DevRootPicked(None) => Task::none(),
            Message::RemoveDevRoot(r) => {
                self.dev_roots.retain(|x| x != &r);
                self.persist_settings();
                Task::none()
            }
            Message::ScanDevProjects(use_mft) => {
                if self.dev_scanning {
                    return Task::none();
                }
                if !use_mft && self.dev_roots.is_empty() {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Hãy thêm ít nhất một thư mục mã nguồn hoặc quét tức thì từ MFT",
                            "Add at least one workspace folder or use Instant Scan from MFT",
                        ),
                    );
                }
                self.dev_scanning = true;
                self.dev_last_from_mft = use_mft;
                self.dev_selected.clear();
                let arena_opt = self.arena.clone();
                let roots = self.dev_roots.clone();
                let no_mft_err = self
                    .lang
                    .t("Chưa quét ổ đĩa MFT", "No scanned MFT drive arena yet")
                    .to_string();

                let t1 = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            if use_mft {
                                if let Some(ar) = arena_opt {
                                    return Ok(cleaner::scan_dev_artifacts_from_arena(&ar));
                                }
                                return Err(no_mft_err);
                            }
                            Ok(cleaner::scan_dev_artifacts_in_roots(&roots))
                        })
                        .await
                        .map_err(|e| format!("{e}"))?
                    },
                    Message::DevProjectsLoaded,
                );
                // Only refresh Global Package Caches on explicit disk scan if the user already visited that tab!
                if !use_mft && self.dev_global_caches_loaded && !self.dev_global_caches_loading {
                    return Task::batch([t1, self.update(Message::RefreshGlobalDevCaches)]);
                }
                t1
            }
            Message::RefreshGlobalDevCaches => {
                if self.dev_global_caches_loading {
                    return Task::none();
                }
                self.dev_global_caches_loading = true;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                            .await
                            .unwrap_or_default()
                    },
                    Message::DevGlobalCachesLoaded,
                )
            }
            Message::DevProjectsLoaded(res) => {
                self.dev_scanning = false;
                match res {
                    Ok(list) => {
                        self.dev_artifacts = list;
                        self.dev_ecosystem_filter = None;
                        Task::none()
                    }
                    Err(e) => self.push_toast(true, false, e),
                }
            }
            Message::DevGlobalCachesLoaded(list) => {
                self.dev_global_caches_loading = false;
                self.dev_global_caches_loaded = true;
                self.dev_global_caches = list;
                Task::none()
            }
            Message::SetDevStaleDays(d) => {
                self.dev_stale_days = d;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::ToggleDevPermanent => {
                self.dev_permanent = !self.dev_permanent;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleDevSelect(p) => {
                if !self.dev_selected.remove(&p) {
                    self.dev_selected.insert(p);
                }
                Task::none()
            }
            Message::ToggleSelectAllDev => {
                let all_visible: Vec<String> = match self.dev_subtab {
                    DevSubTab::Projects => self
                        .dev_artifacts
                        .iter()
                        .filter(|a| self.dev_artifact_matches_filters(a))
                        .map(|a| a.artifact_path.clone())
                        .collect(),
                    DevSubTab::GlobalCaches => self
                        .dev_global_caches
                        .iter()
                        .filter(|c| !c.read_only_info && self.dev_cache_matches_filters(c))
                        .map(|c| c.path.clone())
                        .collect(),
                };
                if self.dev_selected.len() == all_visible.len() && !all_visible.is_empty() {
                    self.dev_selected.clear();
                } else {
                    self.dev_selected = all_visible.into_iter().collect();
                }
                Task::none()
            }
            Message::RequestCleanDev => {
                let contents_only = self.dev_subtab == DevSubTab::GlobalCaches;
                let (paths, bytes): (Vec<String>, u64) = if contents_only {
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for c in &self.dev_global_caches {
                        if !c.read_only_info
                            && self.dev_cache_matches_filters(c)
                            && self.dev_selected.contains(&c.path)
                        {
                            p.push(c.path.clone());
                            b = b.saturating_add(c.size_bytes);
                        }
                    }
                    (p, b)
                } else {
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for a in &self.dev_artifacts {
                        if self.dev_artifact_matches_filters(a)
                            && self.dev_selected.contains(&a.artifact_path)
                        {
                            p.push(a.artifact_path.clone());
                            b = b.saturating_add(a.size_bytes);
                        }
                    }
                    (p, b)
                };
                if !paths.is_empty() {
                    self.pending_confirm = Some(PendingConfirm::CleanDev {
                        paths,
                        bytes,
                        contents_only,
                        permanent: self.dev_permanent,
                    });
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
