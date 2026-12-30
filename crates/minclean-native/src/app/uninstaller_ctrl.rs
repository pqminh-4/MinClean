use super::{InstalledAppItem, Message, MinCleanApp, PendingConfirm};
use iced::widget::image;
use iced::Task;
use minclean_core::audit;
use minclean_core::cleaner::DeleteMode;
use minclean_core::uninstaller::{self, InstalledAppDto, LeftoverScanReport};

impl MinCleanApp {
    pub(super) fn handle_uninstaller_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::RefreshInstalledApps => {
                if self.uninst_loading {
                    return Task::none();
                }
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

                // Prune batch selection for removed apps
                self.uninst_batch_selected
                    .retain(|id| self.installed_apps.iter().any(|x| &x.app.id == id));

                // Continue queued Batch Uninstall if more apps remain
                if let Some(next_app) = self.uninst_batch_queue.pop() {
                    let prefer_quiet = !next_app.quiet_uninstall_string.trim().is_empty();
                    return self.update(Message::LaunchAppUninstall(next_app, prefer_quiet));
                }

                // P0-02 Guard: ONLY treat as `just_uninstalled = true` when the app actually disappeared!
                if let Some(target_app) = self.uninst_pending_leftover_app.take() {
                    let still_installed = self
                        .installed_apps
                        .iter()
                        .any(|x| x.app.id == target_app.id);
                    if still_installed {
                        return self.push_toast(
                            false,
                            true,
                            format!(
                                "{}: {}",
                                self.lang.t(
                                    "Ứng dụng vẫn còn trong danh sách (trình gỡ có thể đang chạy nền hoặc chưa hoàn tất). Hãy tải lại rồi dùng 'Quét tàn dư' sau khi gỡ xong",
                                    "App is still listed (uninstaller may still be running in background or did not finish). Refresh and scan leftovers once removal finishes"
                                ),
                                target_app.display_name
                            ),
                        );
                    }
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
            Message::ToggleUninstBatchSelect(id) => {
                if !self.uninst_batch_selected.remove(&id) {
                    self.uninst_batch_selected.insert(id);
                }
                Task::none()
            }
            Message::ClearUninstBatchSelect => {
                self.uninst_batch_selected.clear();
                Task::none()
            }
            Message::RequestBatchUninstall => {
                if self.uninst_busy_id.is_some() {
                    return Task::none();
                }
                let apps: Vec<InstalledAppDto> = self
                    .installed_apps
                    .iter()
                    .filter(|i| self.uninst_batch_selected.contains(&i.app.id))
                    .map(|i| i.app.clone())
                    .collect();
                if apps.is_empty() {
                    return Task::none();
                }
                self.pending_confirm = Some(PendingConfirm::BatchUninstallApps { apps });
                Task::none()
            }
            Message::ForceUninstallApp(app_dto) => {
                if !uninstaller::is_app_orphaned(&app_dto) {
                    return self.push_toast(
                        false,
                        true,
                        self.lang.t(
                            "Ứng dụng vẫn còn tệp cài đặt trên đĩa — hãy dùng trình gỡ chuẩn hoặc 'Quét tàn dư' thay vì Force Uninstall.",
                            "Application files still exist on disk — use standard Uninstall or Leftovers scan instead of Force Uninstall.",
                        ),
                    );
                }
                self.update(Message::ScanAppLeftovers(app_dto, true))
            }
            Message::RequestUninstallApp(app_dto, prefer_quiet) => {
                if self.uninst_busy_id.is_some() {
                    return Task::none();
                }
                // P1-15: Quiet Uninstall & Microsoft Store Removal bypass interactive vendor wizards,
                // so always require explicit MinClean confirmation first!
                if prefer_quiet || app_dto.is_store_app {
                    self.pending_confirm = Some(PendingConfirm::UninstallApp {
                        app: Box::new(app_dto),
                        prefer_quiet,
                    });
                    return Task::none();
                }
                self.update(Message::LaunchAppUninstall(app_dto, false))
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
                    Err(e) => {
                        self.uninst_batch_queue.clear();
                        self.push_toast(true, false, e)
                    }
                    Ok(code) if uninstaller::is_uninstall_cancelled_code(code) => {
                        self.uninst_batch_queue.clear();
                        self.push_toast(
                            false,
                            true,
                            self.lang.t(
                                "Trình gỡ cài đặt đã bị hủy bởi người dùng.",
                                "Uninstaller was cancelled by the user.",
                            ),
                        )
                    }
                    Ok(code) if uninstaller::is_uninstall_success_code(code) => {
                        if self.uninst_batch_queue.is_empty() {
                            self.uninst_pending_leftover_app = Some(app_dto);
                        }
                        self.update(Message::RefreshInstalledApps)
                    }
                    Ok(code) => {
                        self.uninst_batch_queue.clear();
                        self.push_toast(
                            true,
                            false,
                            format!(
                                "{} {} ({}: {code})",
                                self.lang.t(
                                    "Trình gỡ cài đặt kết thúc với lỗi cho",
                                    "Uninstaller failed for"
                                ),
                                app_dto.display_name,
                                self.lang.t("mã thoát", "exit code")
                            ),
                        )
                    }
                }
            }
            Message::ScanAppLeftovers(app_dto, just_uninstalled) => {
                if self.uninst_leftover_scanning {
                    return Task::none();
                }
                self.uninst_leftover_scanning = true;
                self.busy_modal = true;
                self.busy_label = format!(
                    "{} {}...",
                    self.lang
                        .t("Đang quét tàn dư của", "Scanning leftovers for"),
                    app_dto.display_name
                );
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
                self.uninst_leftover_scanning = false;
                self.busy_modal = false;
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
