use super::types::{InstalledAppItem, Message, PendingConfirm, SortDir, UninstSort};
use super::MinCleanApp;
use iced::widget::image;
use iced::Task;
use minclean_core::uninstaller::{self, InstalledAppDto, LeftoverKind};

impl MinCleanApp {
    fn find_installed_app(&self, app_id: &str) -> Option<InstalledAppDto> {
        self.installed_apps
            .iter()
            .find(|i| i.app.id == app_id)
            .map(|i| i.app.clone())
    }

    pub(super) fn handle_uninstaller(&mut self, msg: Message) -> Task<Message> {
        match msg {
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
                // H6 FIX: Move RGBA bytes into `image::Handle` and drop `app.icon` to halve RAM usage
                self.installed_apps = list
                    .into_iter()
                    .map(|mut app| {
                        let icon_handle = app
                            .icon
                            .take()
                            .map(|ic| image::Handle::from_rgba(ic.width, ic.height, ic.rgba));
                        InstalledAppItem { app, icon_handle }
                    })
                    .collect();

                // C3 FIX: Only mark `just_uninstalled = true` if the app actually disappeared
                // from the freshly refreshed installed-apps inventory!
                if let Some(target_app) = self.uninst_pending_leftover_app.take() {
                    let still_installed = self.installed_apps.iter().any(|i| {
                        i.app.id == target_app.id
                            || (!target_app.display_name.is_empty()
                                && i.app
                                    .display_name
                                    .eq_ignore_ascii_case(&target_app.display_name)
                                && i.app.hive == target_app.hive)
                    });
                    return self.spawn_leftover_scan(target_app, !still_installed);
                }
                Task::none()
            }
            Message::UninstSearchChanged(q) => {
                self.uninst_search = q;
                Task::none()
            }
            Message::SetUninstSort(s) => {
                if self.uninst_sort == s {
                    self.uninst_sort_dir = self.uninst_sort_dir.toggle();
                } else {
                    self.uninst_sort = s;
                    self.uninst_sort_dir = match s {
                        UninstSort::Name => SortDir::Asc,
                        UninstSort::Size | UninstSort::Date => SortDir::Desc,
                    };
                }
                Task::none()
            }
            Message::SetUninstFilter(f) => {
                self.uninst_filter = f;
                Task::none()
            }
            Message::LaunchAppUninstall(app_id, quiet) => {
                if self.uninst_busy_id.is_some() {
                    return Task::none();
                }
                let Some(app_dto) = self.find_installed_app(&app_id) else {
                    return Task::none();
                };
                self.uninst_busy_id = Some(app_dto.id.clone());
                let target = app_dto.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            uninstaller::run_native_uninstaller(&target, quiet)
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
                    // C3 FIX: Non-success exit codes (e.g. 1603 MSI error) must NEVER auto-select leftovers!
                    Ok(code) if !uninstaller::is_uninstall_success_code(code) => {
                        let msg = format!(
                            "{} (exit code {code})",
                            self.lang.t(
                                "Trình gỡ cài đặt kết thúc với mã lỗi — chưa tự động chọn tàn dư",
                                "Uninstaller exited with error — skipped auto leftover selection"
                            )
                        );
                        let t1 = self.push_toast(true, false, msg);
                        let t2 = self.update(Message::RefreshInstalledApps);
                        Task::batch([t1, t2])
                    }
                    Ok(_) => {
                        self.uninst_pending_leftover_app = Some(app_dto);
                        self.update(Message::RefreshInstalledApps)
                    }
                }
            }
            Message::ScanAppLeftovers(app_id, just_uninstalled) => {
                if self.uninst_leftover_scanning {
                    return Task::none();
                }
                let Some(app_dto) = self.find_installed_app(&app_id) else {
                    return Task::none();
                };
                self.spawn_leftover_scan(app_dto, just_uninstalled)
            }
            Message::LeftoversLoaded(res) => {
                self.uninst_leftover_scanning = false;
                match res {
                    Ok(report) => {
                        self.leftover_selected = report
                            .items
                            .iter()
                            .filter(|i| i.default_selected)
                            .map(|i| i.id.clone())
                            .collect();
                        self.leftover_report = Some(report);
                        Task::none()
                    }
                    Err(e) => self.push_toast(true, false, e),
                }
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
            // C3 FIX: Route leftover deletion through explicit Confirmation Modal with item count & bytes
            Message::RequestCleanLeftovers => {
                let Some(ref report) = self.leftover_report else {
                    return Task::none();
                };
                let chosen: Vec<_> = report
                    .items
                    .iter()
                    .filter(|i| self.leftover_selected.contains(&i.id))
                    .cloned()
                    .collect();
                if chosen.is_empty() {
                    return Task::none();
                }
                let bytes: u64 = chosen
                    .iter()
                    .filter(|i| !matches!(i.kind, LeftoverKind::Registry))
                    .map(|i| i.size_bytes)
                    .sum();
                self.pending_confirm = Some(PendingConfirm::CleanLeftovers {
                    app_name: report.app_name.clone(),
                    items: chosen,
                    bytes,
                });
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn spawn_leftover_scan(
        &mut self,
        app_dto: InstalledAppDto,
        just_uninstalled: bool,
    ) -> Task<Message> {
        self.uninst_leftover_scanning = true;
        let all_apps: Vec<InstalledAppDto> =
            self.installed_apps.iter().map(|i| i.app.clone()).collect();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    uninstaller::scan_app_leftovers(&app_dto, &all_apps, just_uninstalled)
                })
                .await
                .map_err(|e| format!("Leftover scan failed: {e}"))
            },
            Message::LeftoversLoaded,
        )
    }
}
