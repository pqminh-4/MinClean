use super::types::{DevSubTab, Message, PendingConfirm};
use super::MinCleanApp;
use crate::i18n::days_since;
use iced::Task;
use minclean_core::cleaner::{self, DevArtifactDto, GlobalDevCacheDto};
use std::collections::HashSet;

impl MinCleanApp {
    pub fn filtered_dev_artifacts(&self) -> Vec<&DevArtifactDto> {
        let q = self.dev_search.trim().to_ascii_lowercase();
        let eco = self.dev_eco_filter.as_deref();
        self.dev_artifacts
            .iter()
            .filter(|a| {
                let pass_age = self.dev_stale_days == 0
                    || days_since(a.last_touched_ts) >= self.dev_stale_days;
                let pass_eco = eco.is_none_or(|e| a.ecosystem.eq_ignore_ascii_case(e));
                let pass_q = q.is_empty()
                    || a.project_name.to_ascii_lowercase().contains(&q)
                    || a.artifact_path.to_ascii_lowercase().contains(&q)
                    || a.artifact_kind.to_ascii_lowercase().contains(&q)
                    || a.ecosystem.to_ascii_lowercase().contains(&q);
                pass_age && pass_eco && pass_q
            })
            .collect()
    }

    pub fn filtered_dev_global_caches(&self) -> Vec<&GlobalDevCacheDto> {
        let q = self.dev_search.trim().to_ascii_lowercase();
        let eco = self.dev_eco_filter.as_deref();
        self.dev_global_caches
            .iter()
            .filter(|c| {
                let pass_eco = eco.is_none_or(|e| c.ecosystem.eq_ignore_ascii_case(e));
                let pass_q = q.is_empty()
                    || c.name.to_ascii_lowercase().contains(&q)
                    || c.path.to_ascii_lowercase().contains(&q)
                    || c.ecosystem.to_ascii_lowercase().contains(&q);
                pass_eco && pass_q
            })
            .collect()
    }

    fn prune_hidden_dev_selections(&mut self) {
        let allowed: HashSet<String> = match self.dev_subtab {
            DevSubTab::Projects => self
                .filtered_dev_artifacts()
                .into_iter()
                .map(|a| a.artifact_path.clone())
                .collect(),
            DevSubTab::GlobalCaches => self
                .filtered_dev_global_caches()
                .into_iter()
                .filter(|c| !c.read_only_info)
                .map(|c| c.path.clone())
                .collect(),
        };
        self.dev_selected.retain(|p| allowed.contains(p));
    }

    pub(super) fn handle_dev(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::SetDevSubTab(st) => {
                self.dev_subtab = st;
                self.dev_selected.clear();
                self.dev_eco_filter = None;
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
                if !self.dev_roots.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
                    self.dev_roots.push(s);
                    return self.persist_settings_task();
                }
                Task::none()
            }
            Message::DevRootPicked(None) => Task::none(),
            Message::RemoveDevRoot(r) => {
                self.dev_roots.retain(|x| x != &r);
                self.persist_settings_task()
            }
            Message::RefreshGlobalDevCaches => {
                if self.dev_global_scanning {
                    return Task::none();
                }
                self.dev_global_scanning = true;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                            .await
                            .unwrap_or_default()
                    },
                    Message::DevGlobalCachesLoaded,
                )
            }
            Message::ScanDevProjects(use_mft) => {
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
                self.dev_global_scanning = true;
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
                let t2 = Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_global_dev_caches)
                            .await
                            .unwrap_or_default()
                    },
                    Message::DevGlobalCachesLoaded,
                );
                Task::batch([t1, t2])
            }
            Message::DevProjectsLoaded(res) => {
                self.dev_scanning = false;
                match res {
                    Ok(list) => {
                        self.dev_artifacts = list;
                        Task::none()
                    }
                    Err(e) => self.push_toast(true, false, e),
                }
            }
            Message::DevGlobalCachesLoaded(list) => {
                self.dev_global_scanning = false;
                self.dev_global_caches = list;
                Task::none()
            }
            Message::SetDevStaleDays(d) => {
                self.dev_stale_days = d;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::SetDevSearch(q) => {
                self.dev_search = q;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::SetDevEcoFilter(eco) => {
                self.dev_eco_filter = eco;
                self.prune_hidden_dev_selections();
                Task::none()
            }
            Message::ToggleDevPermanent => {
                self.dev_permanent = !self.dev_permanent;
                self.persist_settings_task()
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
                        .filtered_dev_artifacts()
                        .into_iter()
                        .map(|a| a.artifact_path.clone())
                        .collect(),
                    DevSubTab::GlobalCaches => self
                        .filtered_dev_global_caches()
                        .into_iter()
                        .filter(|c| !c.read_only_info)
                        .map(|c| c.path.clone())
                        .collect(),
                };
                let all_selected = !all_visible.is_empty()
                    && all_visible.iter().all(|p| self.dev_selected.contains(p));
                if all_selected {
                    self.dev_selected.clear();
                } else {
                    self.dev_selected = all_visible.into_iter().collect();
                }
                Task::none()
            }
            Message::PreviewCleanDev => {
                let contents_only = self.dev_subtab == DevSubTab::GlobalCaches;
                let targets: Vec<(String, String)> = if contents_only {
                    self.filtered_dev_global_caches()
                        .into_iter()
                        .filter(|c| !c.read_only_info && self.dev_selected.contains(&c.path))
                        .map(|c| (c.name.clone(), c.path.clone()))
                        .collect()
                } else {
                    self.filtered_dev_artifacts()
                        .into_iter()
                        .filter(|a| self.dev_selected.contains(&a.artifact_path))
                        .map(|a| {
                            (
                                format!("{} ({})", a.project_name, a.artifact_kind),
                                a.artifact_path.clone(),
                            )
                        })
                        .collect()
                };
                if targets.is_empty() {
                    return Task::none();
                }
                self.spawn_paths_dry_run(
                    self.lang
                        .t(
                            "Mô phỏng Dry-Run — Dev Hygiene",
                            "Dry-Run Preview — Dev Hygiene",
                        )
                        .to_string(),
                    "dev".to_string(),
                    targets,
                    contents_only,
                )
            }
            Message::RequestCleanDev => {
                let contents_only = self.dev_subtab == DevSubTab::GlobalCaches;
                let (paths, bytes): (Vec<String>, u64) = if contents_only {
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for c in self.filtered_dev_global_caches() {
                        if !c.read_only_info && self.dev_selected.contains(&c.path) {
                            p.push(c.path.clone());
                            b = b.saturating_add(c.size_bytes);
                        }
                    }
                    (p, b)
                } else {
                    let mut p = Vec::new();
                    let mut b = 0u64;
                    for a in self.filtered_dev_artifacts() {
                        if self.dev_selected.contains(&a.artifact_path) {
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
