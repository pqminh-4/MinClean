use super::types::Message;
use super::MinCleanApp;
use iced::Task;
use minclean_core::platform;
use minclean_core::updater::{self, UpdateDownloadProgress};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

impl MinCleanApp {
    pub(super) fn handle_updater(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::ToggleAutoCheckUpdates => {
                self.auto_check_updates = !self.auto_check_updates;
                self.persist_settings_task()
            }
            Message::ClearSkippedVersion => {
                self.skipped_version = None;
                self.persist_settings_task()
            }
            Message::PeriodicUpdateCheck => {
                if !self.auto_check_updates
                    || self.update_checking
                    || self.update_downloading
                    || self.busy_modal
                {
                    return Task::none();
                }
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                if now_ts.saturating_sub(self.last_update_check_ts)
                    >= updater::AUTO_CHECK_COOLDOWN_SECS
                {
                    return self.update(Message::CheckForUpdates(false));
                }
                Task::none()
            }
            Message::CheckForUpdates(manual) => {
                if self.update_checking || self.update_downloading {
                    return Task::none();
                }
                self.update_checking = true;
                self.update_error = None;
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            updater::check_for_updates(env!("CARGO_PKG_VERSION"))
                        })
                        .await
                        .map_err(|e| format!("Update check task failed: {e}"))
                        .and_then(|x| x);
                        (manual, res)
                    },
                    |(manual, result)| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.update_checking = false;
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                match result {
                    Ok(Some(info)) => {
                        self.last_update_check_ts = now_ts;
                        let is_skipped = !manual
                            && self
                                .skipped_version
                                .as_deref()
                                .is_some_and(|s| s == info.version);
                        if manual
                            && self
                                .skipped_version
                                .as_deref()
                                .is_some_and(|s| s == info.version)
                        {
                            // User manually checked and wants to see this update again -> clear skip
                            self.skipped_version = None;
                        }
                        if !is_skipped {
                            self.update_available = Some(info);
                            if manual {
                                self.update_modal_open = true;
                            }
                        }
                        self.persist_settings_task()
                    }
                    Ok(None) => {
                        self.last_update_check_ts = now_ts;
                        self.update_available = None;
                        let save_task = self.persist_settings_task();
                        if manual {
                            let msg = format!(
                                "{} (v{})",
                                self.lang.t(
                                    "Bạn đang dùng phiên bản mới nhất",
                                    "You are already on the latest version"
                                ),
                                env!("CARGO_PKG_VERSION")
                            );
                            let toast_task = self.push_toast(false, false, msg);
                            return Task::batch([save_task, toast_task]);
                        }
                        save_task
                    }
                    Err(err) => {
                        if manual {
                            let msg = format!(
                                "{}: {err}",
                                self.lang
                                    .t("Không thể kiểm tra cập nhật", "Update check failed")
                            );
                            return self.push_toast(true, false, msg);
                        }
                        Task::none()
                    }
                }
            }
            Message::OpenUpdateModal => {
                if self.update_available.is_some() {
                    self.update_error = None;
                    self.update_modal_open = true;
                }
                Task::none()
            }
            Message::CloseUpdateModal => {
                if !self.update_downloading {
                    self.update_modal_open = false;
                    self.update_error = None;
                }
                Task::none()
            }
            Message::SkipAvailableVersion => {
                if let Some(ref info) = self.update_available {
                    self.skipped_version = Some(info.version.clone());
                }
                self.update_available = None;
                self.update_modal_open = false;
                self.persist_settings_task()
            }
            Message::OpenReleaseUrl(url) => {
                // C5/H15 FIX: Use Win32 ShellExecuteW via `open_url_safe` instead of `cmd.exe /C start`
                if updater::verify::validate_download_url(&url, false).is_ok() {
                    if let Err(e) = platform::open_url_safe(&url) {
                        return self.push_toast(true, false, e);
                    }
                }
                Task::none()
            }
            Message::StartUpdateDownload => {
                if self.busy_modal {
                    let msg = self
                        .lang
                        .t(
                            "Đang có tiến trình dọn rác hoạt động — vui lòng đợi hoàn tất trước khi cập nhật.",
                            "Cleanup in progress — please wait before applying update.",
                        )
                        .to_string();
                    return self.push_toast(false, true, msg);
                }
                let Some(info) = self.update_available.clone() else {
                    return Task::none();
                };
                if self.update_downloading {
                    return Task::none();
                }

                // C5 FIX: Monotonic update_gen + fresh per-download progress mutex
                self.update_cancel.store(true, Ordering::SeqCst);
                self.update_gen = self.update_gen.saturating_add(1);
                let gen = self.update_gen;
                let cancel = Arc::new(AtomicBool::new(false));
                self.update_cancel = cancel.clone();

                let initial_prog = UpdateDownloadProgress {
                    downloaded_bytes: 0,
                    total_bytes: info.artifact.size_bytes,
                    bytes_per_sec: 0,
                    verifying: false,
                };
                let prog_shared = Arc::new(Mutex::new(Some(initial_prog.clone())));
                self.update_progress_shared = prog_shared.clone();

                self.update_downloading = true;
                self.update_error = None;
                self.update_progress = Some(initial_prog);

                let file_name = if info.install_kind.is_nsis() {
                    format!("MinClean_{}_Native_x64-setup.exe", info.version)
                } else {
                    format!("MinClean_{}.exe", info.version)
                };
                let dest_path = updater::updates_cache_dir().join(file_name);

                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            updater::download_update_artifact(
                                &info.artifact,
                                &dest_path,
                                &cancel,
                                false,
                                |p| {
                                    if let Ok(mut g) = prog_shared.lock() {
                                        *g = Some(p);
                                    }
                                },
                            )
                        })
                        .await
                        .map_err(|e| format!("Download worker panicked: {e}"))
                        .and_then(|x| x);
                        (gen, res)
                    },
                    |(g, r)| Message::UpdateDownloadFinished(g, r),
                )
            }
            Message::CancelUpdateDownload => {
                // C5 FIX: Increment `update_gen` so an already-verified in-flight worker can NEVER auto-apply!
                self.update_cancel.store(true, Ordering::SeqCst);
                self.update_gen = self.update_gen.saturating_add(1);
                self.update_progress_shared = Arc::new(Mutex::new(None));
                self.update_downloading = false;
                self.update_progress = None;
                Task::none()
            }
            Message::UpdateDownloadFinished(gen, res) => {
                if gen != self.update_gen {
                    return Task::none();
                }
                self.update_downloading = false;
                self.update_progress = None;
                match res {
                    Ok(verified_path) => {
                        if self.busy_modal {
                            self.update_error = Some(
                                self.lang
                                    .t(
                                        "Đã tải xong bản cập nhật, vui lòng đợi tiến trình dọn rác xong rồi thử lại.",
                                        "Update downloaded; wait for active cleanup to finish then retry.",
                                    )
                                    .to_string(),
                            );
                            return Task::none();
                        }
                        self.persist_settings_sync();
                        let kind = self
                            .update_available
                            .as_ref()
                            .map(|i| i.install_kind.clone())
                            .unwrap_or_else(|| self.install_kind.clone());
                        match updater::apply_verified_update(&kind, &verified_path) {
                            Ok(()) => std::process::exit(0),
                            Err(e) => {
                                self.update_error = Some(e);
                                Task::none()
                            }
                        }
                    }
                    Err(e) => {
                        if !e.contains("cancelled") {
                            self.update_error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
            _ => Task::none(),
        }
    }
}
