use super::types::{DryRunItem, DryRunReport, Message, PendingConfirm};
use super::MinCleanApp;
use iced::Task;
use minclean_core::cleaner::{self, DeleteMode};

impl MinCleanApp {
    pub(super) fn handle_cleaner(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::ScanSystemJunk => {
                self.cleaner_scanning = true;
                Task::perform(
                    async {
                        tokio::task::spawn_blocking(cleaner::scan_system_cleaner_targets)
                            .await
                            .unwrap_or_default()
                    },
                    Message::SystemJunkLoaded,
                )
            }
            Message::SystemJunkLoaded(list) => {
                self.cleaner_scanning = false;
                self.cleaner_selected = list
                    .iter()
                    .filter(|t| t.default_selected && t.size_bytes > 0 && !t.access_denied)
                    .map(|t| t.id.clone())
                    .collect();
                self.cleaner_targets = list;
                Task::none()
            }
            Message::ToggleCleanerTarget(id) => {
                if !self.cleaner_selected.remove(&id) {
                    self.cleaner_selected.insert(id);
                }
                Task::none()
            }
            Message::ToggleCleanerExpand(id) => {
                if !self.cleaner_expanded.remove(&id) {
                    self.cleaner_expanded.insert(id);
                }
                Task::none()
            }
            Message::ToggleSelectAllCleaner => {
                let selectable: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| t.size_bytes > 0 && !t.access_denied)
                    .map(|t| t.id.clone())
                    .collect();
                let all_selected = !selectable.is_empty()
                    && selectable
                        .iter()
                        .all(|id| self.cleaner_selected.contains(id));
                if all_selected {
                    self.cleaner_selected.clear();
                } else {
                    self.cleaner_selected = selectable.into_iter().collect();
                }
                Task::none()
            }
            Message::ToggleCleanerPermanent => {
                self.cleaner_permanent = !self.cleaner_permanent;
                self.persist_settings_task()
            }
            Message::PreviewCleanSystem => {
                let chosen: Vec<(String, String, u64)> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| {
                        self.cleaner_selected.contains(&t.id)
                            && t.size_bytes > 0
                            && !t.access_denied
                    })
                    .map(|t| {
                        let name = match self.lang {
                            crate::i18n::Lang::Vi => t.name_vi.clone(),
                            crate::i18n::Lang::En => t.name_en.clone(),
                        };
                        (t.id.clone(), name, t.size_bytes)
                    })
                    .collect();
                if chosen.is_empty() {
                    return Task::none();
                }
                let ids: Vec<String> = chosen.iter().map(|c| c.0.clone()).collect();
                let items: Vec<DryRunItem> = chosen
                    .iter()
                    .map(|(id, name, bytes)| {
                        let path = self
                            .cleaner_targets
                            .iter()
                            .find(|t| &t.id == id)
                            .and_then(|t| t.paths.first().cloned())
                            .unwrap_or_else(|| id.clone());
                        DryRunItem {
                            label: name.clone(),
                            path,
                            bytes: *bytes,
                        }
                    })
                    .collect();

                let title = self
                    .lang
                    .t(
                        "Mô phỏng Dry-Run — Dọn rác Hệ thống & GPU",
                        "Dry-Run Preview — System & GPU Cleaner",
                    )
                    .to_string();
                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t("Đang mô phỏng (Dry-Run)...", "Running Dry-Run Preview...")
                    .to_string();
                Task::perform(
                    async move {
                        let out = tokio::task::spawn_blocking(move || {
                            cleaner::clean_system_targets(&ids, DeleteMode::DryRun)
                        })
                        .await
                        .unwrap_or_default();
                        DryRunReport {
                            title,
                            module: "cleaner".to_string(),
                            total_items: out.items_removed,
                            total_bytes: out.bytes_reclaimed,
                            skipped_locked: out.skipped_locked,
                            errors: out.errors,
                            items,
                        }
                    },
                    Message::DryRunPreviewReady,
                )
            }
            Message::RequestCleanSystem => {
                let ids: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| {
                        self.cleaner_selected.contains(&t.id)
                            && t.size_bytes > 0
                            && !t.access_denied
                    })
                    .map(|t| t.id.clone())
                    .collect();
                let bytes: u64 = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| {
                        self.cleaner_selected.contains(&t.id)
                            && t.size_bytes > 0
                            && !t.access_denied
                    })
                    .map(|t| t.size_bytes)
                    .sum();
                if !ids.is_empty() {
                    // C4 FIX: Checking Recycle Bin must NEVER escalate other targets to Permanent!
                    let has_recycle_bin = ids.iter().any(|i| i == "win_recycle_bin");
                    self.pending_confirm = Some(PendingConfirm::CleanSystem {
                        ids,
                        bytes,
                        permanent: self.cleaner_permanent,
                        has_recycle_bin,
                    });
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
