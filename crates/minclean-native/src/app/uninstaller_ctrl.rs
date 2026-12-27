use super::{InstalledAppItem, Message, MinCleanApp};
use iced::widget::image;
use iced::Task;
use minclean_core::audit;
use minclean_core::cleaner::DeleteMode;
use minclean_core::uninstaller::{self, InstalledAppDto, LeftoverScanReport};

impl MinCleanApp {
    pub(super) fn handle_uninstaller_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::RefreshInstalledApps => {
                self.uninst_loading = true;
                let arena_opt = self.arena.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            uninstaller::list_installed_apps(arena_opt.as_deref())
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::InstalledAppsLoaded,
                )
            }
            Message::InstalledAppsLoaded(list) => {
                self.uninst_loading = false;
                self.installed_apps = list
                    .into_iter()
                    .map(|app| {
                        let icon_handle = app.icon.as_ref().map(|ic| {
                            image::Handle::from_rgba(ic.width, ic.height, ic.rgba.clone())
                        });
                        InstalledAppItem { app, icon_handle }
                    })
                    .collect();

                if let Some(target_app) = self.uninst_pending_leftover_app.take() {
                    return self.update(Message::ScanAppLeftovers(target_app, true));
                }
                Task::none()
            }
            Message::UninstSearchChanged(q) => {
                self.uninst_search = q;
                Task::none()
            }
            Message::SetUninstSort(s) => {
                self.uninst_sort = s;
                Task::none()
            }
            Message::SetUninstFilter(f) => {
                self.uninst_filter = f;
                Task::none()
            }
            Message::LaunchAppUninstall(app_dto, prefer_quiet) => {
                if self.uninst_busy_id.is_some() {
                    return Task::none();
                }
                self.uninst_busy_id = Some(app_dto.id.clone());
                let target = app_dto.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            uninstaller::run_native_uninstaller(&target, prefer_quiet)
                        })
                        .await
                        .map_err(|e| format!("{e}"))
                        .and_then(|x| x);
                        (app_dto, res)
                    },
                    |(a, r)| Message::UninstallExited(a, r),
                )
            }
            Message::UninstallExited(app_dto, res) => {
                self.uninst_busy_id = None;
                match res {
                    Err(e) => self.push_toast(true, false, e),
                    Ok(code) if uninstaller::is_uninstall_cancelled_code(code) => self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Trình gỡ cài đặt đã bị hủy bởi người dùng.",
                            "Uninstaller was cancelled by the user.",
                        ),
                    ),
                    Ok(_) => {
                        self.uninst_pending_leftover_app = Some(app_dto);
                        self.update(Message::RefreshInstalledApps)
                    }
                }
            }
            Message::ScanAppLeftovers(app_dto, just_uninstalled) => {
                let all_apps: Vec<InstalledAppDto> =
                    self.installed_apps.iter().map(|i| i.app.clone()).collect();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            uninstaller::scan_app_leftovers(&app_dto, &all_apps, just_uninstalled)
                        })
                        .await
                        .unwrap_or(LeftoverScanReport {
                            app_name: String::new(),
                            publisher_protected: false,
                            items: Vec::new(),
                        })
                    },
                    Message::LeftoversLoaded,
                )
            }
            Message::LeftoversLoaded(report) => {
                self.leftover_selected = report
                    .items
                    .iter()
                    .filter(|i| i.default_selected)
                    .map(|i| i.id.clone())
                    .collect();
                self.leftover_report = Some(report);
                Task::none()
            }
            Message::ToggleLeftoverSelect(id) => {
                if !self.leftover_selected.remove(&id) {
                    self.leftover_selected.insert(id);
                }
                Task::none()
            }
            Message::ToggleSelectAllLeftovers => {
                if let Some(ref rep) = self.leftover_report {
                    if self.leftover_selected.len() == rep.items.len() {
                        self.leftover_selected.clear();
                    } else {
                        self.leftover_selected = rep.items.iter().map(|i| i.id.clone()).collect();
                    }
                }
                Task::none()
            }
            Message::CloseLeftoverModal => {
                self.leftover_report = None;
                self.leftover_selected.clear();
                Task::none()
            }
            Message::ExecuteLeftoverClean => {
                let Some(report) = self.leftover_report.take() else {
                    return Task::none();
                };
                let chosen: Vec<_> = report
                    .items
                    .into_iter()
                    .filter(|i| self.leftover_selected.contains(&i.id))
                    .collect();
                let app_name = report.app_name;
                self.leftover_selected.clear();
                self.busy_modal = true;
                self.busy_label = self
                    .lang
                    .t(
                        "Đang sao lưu .reg & dọn tàn dư...",
                        "Backing up .reg & cleaning leftovers...",
                    )
                    .to_string();

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let (out, backup) = uninstaller::clean_selected_leftovers(
                                &app_name,
                                &chosen,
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
                    |result| Message::ActionCompleted {
                        module: "uninstaller".to_string(),
                        deleted_node_ids: Vec::new(),
                        result,
                    },
                )
            }
            _ => Task::none(),
        }
    }
}
