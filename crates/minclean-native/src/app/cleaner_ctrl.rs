use super::{DryRunLine, DryRunProceed, DryRunReport, Message, MinCleanApp, PendingConfirm};
use iced::Task;
use minclean_core::cleaner::{self, DeleteMode, SafetyLevel};

impl MinCleanApp {
    pub(super) fn handle_cleaner_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ScanSystemJunk => {
                if self.cleaner_scanning && !self.cleaner_targets.is_empty() {
                    return Task::none();
                }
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
                    .filter(|t| t.default_selected)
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
            Message::ToggleSelectAllCleaner => {
                let selectable: Vec<String> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| t.size_bytes > 0 && !t.access_denied)
                    .map(|t| t.id.clone())
                    .collect();
                if self.cleaner_selected.len() == selectable.len() && !selectable.is_empty() {
                    self.cleaner_selected.clear();
                } else {
                    self.cleaner_selected = selectable.into_iter().collect();
                }
                Task::none()
            }
            Message::ToggleCleanerPermanent => {
                self.cleaner_permanent = !self.cleaner_permanent;
                self.persist_settings();
                Task::none()
            }
            Message::PreviewCleanSystem => {
                let selected_targets: Vec<_> = self
                    .cleaner_targets
                    .iter()
                    .filter(|t| {
                        self.cleaner_selected.contains(&t.id)
                            && t.size_bytes > 0
                            && !t.access_denied
                    })
                    .cloned()
                    .collect();
                if selected_targets.is_empty() {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Hãy chọn ít nhất một nhóm rác để xem trước Dry-Run.",
                            "Select at least one cleaner target to run Dry-Run preview.",
                        ),
                    );
                }
                let lang = self.lang;
                self.busy_modal = true;
                self.busy_label = lang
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

                            for t in selected_targets {
                                let out = cleaner::clean_system_targets(
                                    std::slice::from_ref(&t.id),
                                    DeleteMode::DryRun,
                                );
                                total_items = total_items.saturating_add(out.items_removed);
                                total_bytes = total_bytes.saturating_add(out.bytes_reclaimed);
                                skipped_locked = skipped_locked.saturating_add(out.skipped_locked);
                                errors.extend(out.errors);
                                let label = match lang {
                                    crate::i18n::Lang::Vi => t.name_vi,
                                    crate::i18n::Lang::En => t.name_en,
                                };
                                let detail = if t.is_recycle_bin {
                                    lang.t(
                                        "Thùng rác Windows (dọn vĩnh viễn trước khi chuyển tệp khác)",
                                        "Windows Recycle Bin (emptied before moving other items)",
                                    )
                                    .to_string()
                                } else {
                                    let first = t
                                        .paths
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| t.id.clone());
                                    if t.paths.len() > 1 {
                                        format!(
                                            "{first} (+{} {})",
                                            t.paths.len() - 1,
                                            lang.t("thư mục khác", "more folders")
                                        )
                                    } else {
                                        first
                                    }
                                };
                                lines.push(DryRunLine {
                                    label,
                                    detail,
                                    items: out.items_removed,
                                    bytes: out.bytes_reclaimed,
                                    is_caution: t.safety == SafetyLevel::Caution
                                        || t.is_recycle_bin,
                                });
                            }
                            lines.sort_unstable_by_key(|l| std::cmp::Reverse(l.bytes));

                            DryRunReport {
                                title_vi: "Tóm tắt Dry-Run — Dọn rác Hệ thống & GPU".to_string(),
                                title_en: "Dry-Run Summary — System & GPU Cleaner".to_string(),
                                total_items,
                                total_bytes,
                                skipped_locked,
                                lines,
                                errors,
                                proceed: Some(DryRunProceed::CleanSystem),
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
                    Message::CleanerPreviewReady,
                )
            }
            Message::CleanerPreviewReady(report) => {
                self.busy_modal = false;
                self.dry_run_report = Some(report);
                Task::none()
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
                    let includes_recycle_bin = ids.iter().any(|i| i == "win_recycle_bin");
                    self.pending_confirm = Some(PendingConfirm::CleanSystem {
                        ids,
                        bytes,
                        permanent: self.cleaner_permanent,
                        includes_recycle_bin,
                    });
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }
}
