use super::types::{
    DryRunReport, Message, NavTab, PaletteCommand, PendingConfirm, PALETTE_INPUT_ID,
};
use super::{format_media_label, MinCleanApp};
use crate::i18n::{format_bytes, format_count, format_duration, format_unix_local, Lang};
use crate::icons;
use crate::theme::{self, DISPLAY_SEMIBOLD, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use crate::views::components::loading_spinner;
use iced::border;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, space, stack, text, text_input,
    tooltip, Column, Id,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length, Padding};
use minclean_core::scanner::arena::{FLAG_COMPRESSED, FLAG_DEV_ARTIFACT, FLAG_SPARSE};
use minstudio_ui::chrome::minstudio_logo;
use minstudio_ui::dock::{bottom_action_dock, left_floating_dock, DockItem};
use minstudio_ui::theme::{
    badge_pill_style, close_btn_style, ghost_btn_style, header_pill_style, topbar_style,
};
use minstudio_ui::widgets::{h_divider, keycap, v_divider};
use minstudio_ui::{BackdropBlurMode, StudioTheme, ThemeMode, DOCK_METRICS};

impl MinCleanApp {
    pub(super) fn build_header(&self, t: StudioTheme) -> Element<'_, Message> {
        let l = self.lang;
        let compact = self.window_size.width < 1140.0;

        let update_pill: Element<'_, Message> = if let Some(ref info) = self.update_available {
            tooltip(
                button(
                    row![
                        icons::update_up(12.5, t.ok),
                        text(format!("v{}", info.version))
                            .size(10.5)
                            .font(MONO_MEDIUM),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 8])
                .style(theme::accent_soft_btn(t, t.ok, t.ok_text))
                .on_press(Message::OpenUpdateModal),
                container(
                    text(format!(
                        "{} v{}",
                        l.t("Có phiên bản mới", "Update available"),
                        info.version
                    ))
                    .size(11),
                )
                .padding([4, 8])
                .style(theme::tooltip_style(t)),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        };

        let brand_pill = mouse_area(
            container(
                row![
                    minstudio_logo(20.0),
                    text("MinClean")
                        .font(DISPLAY_SEMIBOLD)
                        .size(13.0)
                        .color(t.text_primary),
                    container(
                        text(concat!("v", env!("CARGO_PKG_VERSION")))
                            .font(MONO_MEDIUM)
                            .size(9.5)
                            .color(t.accent_text)
                    )
                    .padding(Padding::from([2, 7]))
                    .style(badge_pill_style(
                        t.accent_soft,
                        t.accent_border,
                        t.accent_text
                    )),
                    update_pill,
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([5, 11]))
            .style(header_pill_style(t)),
        )
        .on_press(Message::TitleBarPress);

        let mut drive_pills = row![].spacing(5).align_y(Alignment::Center);
        for d in &self.drives {
            let is_active_drive = self
                .arena
                .as_ref()
                .map(|a| a.is_drive_root() && a.root_path.eq_ignore_ascii_case(&d.letter))
                .unwrap_or(false);
            let dot_col = if is_active_drive {
                t.accent_from
            } else {
                t.text_muted
            };
            let dot = container(space::horizontal())
                .width(Length::Fixed(6.0))
                .height(Length::Fixed(6.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(dot_col)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let vol_name = if compact || d.label.is_empty() {
                format_media_label(d.media_type).to_string()
            } else {
                let short_lbl: String = d.label.chars().take(9).collect();
                format!("{short_lbl} {}", format_media_label(d.media_type))
            };
            let pill = button(
                row![
                    dot,
                    text(format!("{} {vol_name}", d.letter))
                        .size(11.0)
                        .font(INTER_MEDIUM)
                        .color(if is_active_drive {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                    text(format_bytes(d.total_bytes))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(if is_active_drive {
                            t.accent_text
                        } else {
                            t.text_muted
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(theme::drive_pill_btn(t, is_active_drive))
            .on_press_maybe((!self.scanning).then(|| Message::StartScan(d.root_path.clone())));

            drive_pills = drive_pills.push(pill);
        }

        let drives_strip: Element<'_, Message> = if self.drives.is_empty() {
            text(l.t("Đang quét ổ đĩa...", "Scanning volumes..."))
                .size(10.5)
                .font(MONO_MEDIUM)
                .color(t.text_muted)
                .into()
        } else {
            scrollable(drive_pills)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(2).scroller_width(2),
                ))
                .style(theme::scrollable_style(t))
                .into()
        };

        let mft_header_pill: Element<'_, Message> = if self.elevation.is_elevated {
            let label = self
                .arena
                .as_ref()
                .map(|a| format!("{} MFT", format_duration(a.elapsed_ms)))
                .unwrap_or_else(|| "MFT 1s".to_string());
            row![
                icons::zap(11.5, t.ok),
                text(label).size(10.5).font(MONO_MEDIUM).color(t.ok_text),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            button(
                row![
                    icons::zap(11.5, t.warn),
                    text(l.t("MFT Admin", "Admin MFT"))
                        .size(10.5)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([3, 8])
            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
            .on_press(Message::TriggerElevate)
            .into()
        };

        // Responsive max width so header never clips at 1040px
        let drives_max_w = (self.window_size.width - 660.0).clamp(210.0, 470.0);

        let center_pill = container(
            row![
                container(drives_strip).max_width(drives_max_w),
                tooltip(
                    button(icons::folder(13.0, t.text_secondary))
                        .padding([4, 7])
                        .style(ghost_btn_style(t, false, 999.0))
                        .on_press_maybe((!self.scanning).then_some(Message::PickScanFolder)),
                    container(text(l.t("Quét thư mục tùy chọn", "Scan Custom Folder")).size(11))
                        .padding([4, 8])
                        .style(theme::tooltip_style(t)),
                    tooltip::Position::Bottom,
                ),
                v_divider(t, 16.0),
                mft_header_pill,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 10]))
        .style(header_pill_style(t));

        let safety_label = if compact {
            l.t("An toàn", "Safety")
        } else {
            l.t("An toàn ON", "Safety ON")
        };
        let max_glyph = if self.window_maximized { "❐" } else { "□" };

        let right_pill = container(
            row![
                button(
                    row![
                        icons::shield(12.0, t.ok),
                        text(safety_label).size(10.5).font(INTER_SEMIBOLD),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                )
                .padding(Padding::from([4, 8]))
                .style(theme::accent_soft_btn(t, t.ok, t.ok_text))
                .on_press(Message::SetTab(NavTab::Settings)),
                button(text(l.code()).font(MONO_MEDIUM).size(10.5))
                    .padding(Padding::from([4, 7]))
                    .style(ghost_btn_style(t, true, 999.0))
                    .on_press(Message::ToggleLang),
                v_divider(t, 15.0),
                button(text("–").font(INTER_MEDIUM).size(12.0))
                    .padding(Padding::from([3, 7]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::MinimizeWindow),
                button(text(max_glyph).font(INTER_MEDIUM).size(10.5))
                    .padding(Padding::from([4, 7]))
                    .style(ghost_btn_style(t, false, 999.0))
                    .on_press(Message::ToggleMaximizeWindow),
                button(text("✕").font(INTER_MEDIUM).size(11.0))
                    .padding(Padding::from([4, 7]))
                    .style(close_btn_style(t))
                    .on_press(Message::CloseWindow),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([4, 7]))
        .style(header_pill_style(t));

        let drag_left = mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
            .on_press(Message::TitleBarPress);
        let drag_right = mouse_area(space::horizontal().width(Length::Fill).height(Length::Fill))
            .on_press(Message::TitleBarPress);

        let header_height = DOCK_METRICS.header_height.max(t.palette.titlebar_height);
        container(
            row![brand_pill, drag_left, center_pill, drag_right, right_pill]
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(header_height))
        .padding(Padding {
            top: 10.0,
            right: 14.0,
            bottom: 4.0,
            left: 14.0,
        })
        .style(topbar_style(t))
        .into()
    }

    pub(super) fn build_left_dock(&self, t: StudioTheme) -> Element<'_, Message> {
        let l = self.lang;
        let is_vi = matches!(l, Lang::Vi);
        let cyan = theme::cyan_graphic(t);
        let violet = theme::violet_graphic(t);

        let dock_items = vec![
            DockItem {
                label: l.t("Phân tích ổ đĩa", "Disk Analyzer"),
                sublabel: Some(l.t("Quét $MFT 1s", "$MFT 1s Scan")),
                monogram: "AN",
                accent: t.accent_from,
                active: self.active_tab == NavTab::Analyzer,
                on_press: Message::SetTab(NavTab::Analyzer),
            },
            DockItem {
                label: l.t("Dọn rác hệ thống", "System Cleaner"),
                sublabel: Some(l.t("Cache & GPU", "Cache & GPU")),
                monogram: "CL",
                accent: t.ok,
                active: self.active_tab == NavTab::Cleaner,
                on_press: Message::SetTab(NavTab::Cleaner),
            },
            DockItem {
                label: l.t("Dọn dự án Dev", "Dev Hygiene"),
                sublabel: Some(l.t("Build & Gói", "Build & Caches")),
                monogram: "DV",
                accent: t.warn,
                active: self.active_tab == NavTab::Dev,
                on_press: Message::SetTab(NavTab::Dev),
            },
            DockItem {
                label: l.t("Chống trùng lặp", "BLAKE3 Dedupe"),
                sublabel: Some(l.t("Băm SIMD", "SIMD Hash")),
                monogram: "DD",
                accent: violet,
                active: self.active_tab == NavTab::Dedup,
                on_press: Message::SetTab(NavTab::Dedup),
            },
            DockItem {
                label: l.t("Gỡ cài đặt sạch", "Uninstaller"),
                sublabel: Some(l.t("Quét tàn dư", "Deep Leftovers")),
                monogram: "UN",
                accent: t.danger,
                active: self.active_tab == NavTab::Uninstaller,
                on_press: Message::SetTab(NavTab::Uninstaller),
            },
            DockItem {
                label: l.t("Cài đặt & Kính", "Settings & Glass"),
                sublabel: Some(l.t("Nhật ký & Kính", "Audit & Clarity")),
                monogram: "ST",
                accent: cyan,
                active: self.active_tab == NavTab::Settings,
                on_press: Message::SetTab(NavTab::Settings),
            },
        ];

        left_floating_dock(
            t,
            self.dock,
            dock_items,
            is_vi,
            Message::DockHover(true),
            Message::DockHover(false),
            Message::ToggleDockPin,
        )
    }

    pub(super) fn build_bottom_dock(&self, t: StudioTheme) -> Element<'_, Message> {
        let l = self.lang;
        let mft_dock_label = if let Some(ref ar) = self.arena {
            format!(
                "{} · {}",
                if ar.scan_mode == minclean_core::scanner::arena::ScanMode::NtfsMft {
                    "NTFS $MFT"
                } else {
                    "Win32 Fast"
                },
                format_duration(ar.elapsed_ms)
            )
        } else if self.elevation.is_elevated {
            "NTFS $MFT · 1s".to_string()
        } else {
            l.t("An toàn · Win32", "Safe · Win32").to_string()
        };

        let bottom_row = row![
            container(
                text(mft_dock_label)
                    .font(MONO_MEDIUM)
                    .size(10.5)
                    .color(t.accent_text)
            )
            .padding(Padding::from([4, 10]))
            .style(badge_pill_style(
                t.accent_soft,
                t.accent_border,
                t.accent_text
            )),
            v_divider(t, 18.0),
            button(text("Ctrl+K").font(MONO_MEDIUM).size(10.5))
                .padding(Padding::from([5, 10]))
                .style(theme::cta_btn(t))
                .on_press(Message::TogglePalette),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        bottom_action_dock(t, bottom_row)
    }

    pub fn palette_commands(&self) -> Vec<PaletteCommand> {
        let mut cmds = vec![
            PaletteCommand {
                title_vi: "Chuyển sang Phân tích ổ đĩa (Disk Analyzer)".into(),
                title_en: "Go to Disk Analyzer".into(),
                hint: "Ctrl+1".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Analyzer),
            },
            PaletteCommand {
                title_vi: "Chuyển sang Dọn rác hệ thống & GPU".into(),
                title_en: "Go to System & GPU Cleaner".into(),
                hint: "Ctrl+2".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Cleaner),
            },
            PaletteCommand {
                title_vi: "Chuyển sang Dọn Dự án Dev (Dev Hygiene)".into(),
                title_en: "Go to Developer Hygiene".into(),
                hint: "Ctrl+3".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Dev),
            },
            PaletteCommand {
                title_vi: "Chuyển sang Chống trùng lặp BLAKE3".into(),
                title_en: "Go to BLAKE3 Duplicate Finder".into(),
                hint: "Ctrl+4".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Dedup),
            },
            PaletteCommand {
                title_vi: "Chuyển sang Gỡ cài đặt sạch (Uninstaller)".into(),
                title_en: "Go to Deep Uninstaller".into(),
                hint: "Ctrl+5".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Uninstaller),
            },
            PaletteCommand {
                title_vi: "Chuyển sang Cài đặt, Kính mờ & Audit Log".into(),
                title_en: "Go to Settings, Glass & Audit Log".into(),
                hint: "Ctrl+6".into(),
                category_vi: "Điều hướng",
                category_en: "Navigation",
                message: Message::SetTab(NavTab::Settings),
            },
            PaletteCommand {
                title_vi: "Quét thư mục tùy chọn...".into(),
                title_en: "Scan Custom Folder...".into(),
                hint: "Analyzer".into(),
                category_vi: "Thao tác",
                category_en: "Actions",
                message: Message::PickScanFolder,
            },
            PaletteCommand {
                title_vi: "Quét lại rác Hệ thống & GPU ngay".into(),
                title_en: "Rescan System & GPU Junk".into(),
                hint: "Cleaner".into(),
                category_vi: "Thao tác",
                category_en: "Actions",
                message: Message::JumpQuickClean,
            },
            PaletteCommand {
                title_vi: "Làm mới Global Package Caches (Dev)".into(),
                title_en: "Refresh Global Package Caches (Dev)".into(),
                hint: "Dev".into(),
                category_vi: "Thao tác",
                category_en: "Actions",
                message: Message::OpenDevGlobalCaches,
            },
            PaletteCommand {
                title_vi: "Kiểm tra cập nhật phần mềm ngay".into(),
                title_en: "Check for Software Updates".into(),
                hint: "Ed25519".into(),
                category_vi: "Hệ thống",
                category_en: "System",
                message: Message::CheckForUpdates(true),
            },
            PaletteCommand {
                title_vi: "Chuyển đổi ngôn ngữ Tiếng Việt ↔ English".into(),
                title_en: "Toggle Language Vietnamese ↔ English".into(),
                hint: self.lang.code().into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::ToggleLang,
            },
            PaletteCommand {
                title_vi: "Chuyển nhanh chế độ Vật liệu giao diện".into(),
                title_en: "Cycle Material Theme Mode".into(),
                hint: self.theme_mode.short_label().into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::ToggleThemeMode,
            },
            PaletteCommand {
                title_vi: if self.dock.pinned {
                    "Bỏ ghim thanh Dock trái".into()
                } else {
                    "Ghim cố định thanh Dock trái".into()
                },
                title_en: if self.dock.pinned {
                    "Unpin Left Floating Dock".into()
                } else {
                    "Pin Left Floating Dock".into()
                },
                hint: "Dock".into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::ToggleDockPin,
            },
            PaletteCommand {
                title_vi: "Bật kính mờ Windows 11 Acrylic".into(),
                title_en: "Set Backdrop: Windows 11 Acrylic".into(),
                hint: "DWM".into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::SetBlurMode(BackdropBlurMode::Win11Acrylic),
            },
            PaletteCommand {
                title_vi: "Bật kính trong suốt không mờ (ClearGlass 0-Blur)".into(),
                title_en: "Set Backdrop: ClearGlass (0-Blur)".into(),
                hint: "DWM".into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::SetBlurMode(BackdropBlurMode::ClearGlass),
            },
        ];

        if !self.elevation.is_elevated {
            cmds.push(PaletteCommand {
                title_vi: "Khởi chạy lại với quyền Administrator (NTFS $MFT 1s)".into(),
                title_en: "Relaunch as Administrator (1s NTFS $MFT)".into(),
                hint: "UAC".into(),
                category_vi: "Hệ thống",
                category_en: "System",
                message: Message::TriggerElevate,
            });
        }

        for d in &self.drives {
            cmds.push(PaletteCommand {
                title_vi: format!(
                    "Quét ổ đĩa {} ({} · {} trống)",
                    d.letter,
                    format_media_label(d.media_type),
                    format_bytes(d.free_bytes)
                ),
                title_en: format!(
                    "Scan Drive {} ({} · {} free)",
                    d.letter,
                    format_media_label(d.media_type),
                    format_bytes(d.free_bytes)
                ),
                hint: "$MFT".into(),
                category_vi: "Quét ổ đĩa",
                category_en: "Scan Drive",
                message: Message::StartScan(d.root_path.clone()),
            });
        }

        for m in ThemeMode::ALL {
            cmds.push(PaletteCommand {
                title_vi: format!("Giao diện: {}", m.short_label()),
                title_en: format!("Theme: {}", m.short_label()),
                hint: if self.theme_mode == m { "ON" } else { "Theme" }.into(),
                category_vi: "Giao diện",
                category_en: "Appearance",
                message: Message::SetThemeMode(m),
            });
        }

        cmds
    }

    pub fn filtered_palette_commands(&self) -> Vec<PaletteCommand> {
        let q = self.palette_query.trim().to_ascii_lowercase();
        let all = self.palette_commands();
        if q.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|c| {
                c.title_vi.to_ascii_lowercase().contains(&q)
                    || c.title_en.to_ascii_lowercase().contains(&q)
                    || c.hint.to_ascii_lowercase().contains(&q)
                    || c.category_vi.to_ascii_lowercase().contains(&q)
                    || c.category_en.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    pub(super) fn view_command_palette(&self, t: StudioTheme) -> Element<'_, Message> {
        let l = self.lang;
        let is_vi = matches!(l, Lang::Vi);
        let filtered = self.filtered_palette_commands();
        let selected_idx = if filtered.is_empty() {
            0
        } else {
            self.palette_selected.min(filtered.len() - 1)
        };

        let mut list_col = Column::new().spacing(4);
        if filtered.is_empty() {
            list_col = list_col.push(
                container(
                    text(l.t(
                        "Không tìm thấy lệnh phù hợp.",
                        "No matching commands found.",
                    ))
                    .size(12.5)
                    .color(t.text_muted),
                )
                .width(Length::Fill)
                .padding(20)
                .center_x(Length::Fill),
            );
        } else {
            for (idx, cmd) in filtered.into_iter().enumerate() {
                let is_sel = idx == selected_idx;
                let title = if is_vi { cmd.title_vi } else { cmd.title_en };
                let cat = if is_vi {
                    cmd.category_vi
                } else {
                    cmd.category_en
                };
                list_col = list_col.push(
                    button(
                        row![
                            container(text(cat).size(9.5).font(MONO_MEDIUM).color(if is_sel {
                                t.accent_text
                            } else {
                                t.text_muted
                            }))
                            .padding([2, 7])
                            .style(theme::pill_badge_style(
                                t,
                                if is_sel { t.accent_from } else { t.text_muted }
                            )),
                            text(title)
                                .size(12.5)
                                .font(if is_sel { INTER_SEMIBOLD } else { INTER_MEDIUM })
                                .color(t.text_primary)
                                .width(Length::Fill),
                            container(
                                text(cmd.hint)
                                    .size(10.0)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_muted),
                            )
                            .padding([2, 7])
                            .style(theme::pill_badge_style(t, t.text_muted)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(theme::row_hover_btn(t, is_sel))
                    .on_press(Message::PaletteExecute(Box::new(cmd.message))),
                );
            }
        }

        let card = opaque(
            container(
                column![
                    row![
                        text(l.t("Bảng Lệnh Nhanh MinClean", "MinClean Command Palette"))
                            .font(DISPLAY_SEMIBOLD)
                            .size(14.5)
                            .color(t.text_primary),
                        space::horizontal(),
                        keycap(t, self.backdrop.label_localized(is_vi)),
                        button(text("Esc").font(MONO_MEDIUM).size(10.5))
                            .padding(Padding::from([4, 9]))
                            .style(ghost_btn_style(t, false, 999.0))
                            .on_press(Message::TogglePalette),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text_input(
                        l.t(
                            "Gõ lệnh, tên ổ đĩa, tab hoặc chế độ giao diện...",
                            "Type a command, drive, tab, or theme..."
                        ),
                        &self.palette_query,
                    )
                    .id(Id::new(PALETTE_INPUT_ID))
                    .on_input(Message::PaletteQueryChanged)
                    .on_submit(Message::PaletteExecuteSelected)
                    .padding([9, 13])
                    .size(13.0)
                    .style(theme::input_style(t))
                    .width(Length::Fill),
                    h_divider(t),
                    scrollable(list_col)
                        .height(Length::Fixed(310.0))
                        .style(theme::scrollable_style(t)),
                    row![
                        text(l.t(
                            "↑↓ di chuyển · Enter thực thi · Esc đóng",
                            "↑↓ navigate · Enter run · Esc close"
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                        space::horizontal(),
                        text("Ctrl+1..6 · Ctrl+F · Alt+←")
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(10),
            )
            .width(Length::Fixed(580.0))
            .padding(18)
            .style(theme::modal_card_style(t)),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            )
            .on_press(Message::TogglePalette),
        )
    }

    pub(super) fn view_context_node_modal(
        &self,
        t: StudioTheme,
        nid: u32,
    ) -> Option<Element<'_, Message>> {
        let ar = self.arena.as_ref()?;
        let n = ar.nodes.get(nid as usize)?;
        let l = self.lang;
        let cyan = theme::cyan_graphic(t);
        let path = ar.full_path(nid);
        let name = ar.node_name(nid).to_string();
        let sz = n.effective_size(self.use_logical);

        let mut meta_badges = row![].spacing(6).align_y(Alignment::Center);
        if (n.flags & FLAG_DEV_ARTIFACT) != 0 {
            meta_badges = meta_badges.push(
                container(text("DEV").size(9.5).font(MONO_MEDIUM).color(t.warn_text))
                    .padding([1, 6])
                    .style(theme::pill_badge_style(t, t.warn)),
            );
        }
        if (n.flags & FLAG_COMPRESSED) != 0 {
            meta_badges = meta_badges.push(
                container(
                    text("CompactOS / NTFS")
                        .size(9.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text),
                )
                .padding([1, 6])
                .style(theme::pill_badge_style(t, t.accent_from)),
            );
        }
        if (n.flags & FLAG_SPARSE) != 0 {
            meta_badges = meta_badges.push(
                container(
                    text("Sparse")
                        .size(9.5)
                        .font(MONO_MEDIUM)
                        .color(theme::cyan_text(t)),
                )
                .padding([1, 6])
                .style(theme::pill_badge_style(t, cyan)),
            );
        }
        if n.hardlink_count > 1 {
            meta_badges = meta_badges.push(
                container(
                    text(format!("Hardlink ×{}", n.hardlink_count))
                        .size(9.5)
                        .font(MONO_MEDIUM)
                        .color(theme::violet_text(t)),
                )
                .padding([1, 6])
                .style(theme::pill_badge_style(t, theme::violet_graphic(t))),
            );
        }

        let detail_stats = if n.is_dir() {
            format!(
                "{} {} · {} {} · {}: {}",
                format_count(n.desc_files as u64),
                l.t("tệp", "files"),
                format_count(n.desc_dirs as u64),
                l.t("thư mục con", "subfolders"),
                l.t("Sửa đổi", "Modified"),
                format_unix_local(n.modified_ts)
            )
        } else {
            format!(
                "{}: {} · {}: {} · {}: {}",
                l.t("Đĩa", "Allocated"),
                format_bytes(n.allocated_size),
                l.t("Gốc", "Logical"),
                format_bytes(n.logical_size),
                l.t("Sửa đổi", "Modified"),
                format_unix_local(n.modified_ts)
            )
        };

        let ctx_card = opaque(
            container(
                column![
                    row![
                        column![
                            row![
                                text(name).size(15).font(INTER_BOLD).color(t.text_primary),
                                meta_badges,
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                            text(path.clone())
                                .size(11)
                                .font(MONO_MEDIUM)
                                .color(t.text_muted),
                            text(detail_stats)
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(t.text_secondary),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        text(format_bytes(sz))
                            .size(14.5)
                            .font(MONO_MEDIUM)
                            .color(theme::cyan_text(t)),
                        button(icons::close(14.0, t.text_secondary))
                            .padding(6)
                            .style(theme::icon_action_btn(t, false))
                            .on_press(Message::CloseNodeContext),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                    row![
                        if n.is_dir() {
                            Element::from(
                                button(
                                    text(l.t("Phóng to", "Zoom In")).size(12).font(INTER_MEDIUM),
                                )
                                .padding([7, 13])
                                .style(theme::accent_soft_btn(t, cyan, theme::cyan_text(t)))
                                .on_press(Message::NavigateNode(nid)),
                            )
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        },
                        button(
                            text(l.t("Mở Explorer", "Open Explorer"))
                                .size(12)
                                .font(INTER_MEDIUM),
                        )
                        .padding([7, 12])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::OpenInExplorer(path.clone())),
                        button(
                            text(l.t("Mở Terminal", "Terminal"))
                                .size(12)
                                .font(INTER_MEDIUM),
                        )
                        .padding([7, 12])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::OpenInTerminal(path.clone())),
                        button(
                            text(l.t("Sao chép", "Copy Path"))
                                .size(12)
                                .font(INTER_MEDIUM),
                        )
                        .padding([7, 12])
                        .style(theme::ghost_pill_btn(t))
                        .on_press(Message::CopyPath(path)),
                        space::horizontal(),
                        button(text("Dry-Run").size(12).font(INTER_MEDIUM))
                            .padding([7, 12])
                            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
                            .on_press(Message::PreviewAnalyzerNodeDryRun(nid)),
                        button(text("Recycle Bin").size(12).font(INTER_SEMIBOLD))
                            .padding([7, 12])
                            .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
                            .on_press(Message::RequestDeleteNode(nid, false)),
                        button(
                            text(l.t("Xóa vĩnh viễn", "Permanent"))
                                .size(12)
                                .font(INTER_SEMIBOLD),
                        )
                        .padding([7, 12])
                        .style(theme::danger_cta_btn(t))
                        .on_press(Message::RequestDeleteNode(nid, true)),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                ]
                .spacing(15),
            )
            .max_width(740.0)
            .padding(20)
            .style(theme::modal_card_style(t)),
        );

        Some(opaque(
            mouse_area(
                container(ctx_card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            )
            .on_press(Message::CloseNodeContext),
        ))
    }

    pub(super) fn view_dry_run_modal(
        &self,
        t: StudioTheme,
        report: &DryRunReport,
    ) -> Element<'_, Message> {
        let l = self.lang;
        let mut items_col = Column::new().spacing(6);
        for it in report.items.iter().take(120) {
            items_col = items_col.push(
                container(
                    row![
                        column![
                            text(it.label.clone())
                                .size(12.0)
                                .font(INTER_SEMIBOLD)
                                .color(t.text_primary),
                            text(it.path.clone())
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(t.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        text(format_bytes(it.bytes))
                            .size(12.0)
                            .font(MONO_MEDIUM)
                            .color(t.ok_text),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([7, 11])
                .style(theme::bento_inset_tile_style(t)),
            );
        }
        for err in report.errors.iter().take(30) {
            items_col = items_col.push(
                container(text(err.clone()).size(11.0).color(t.warn_text))
                    .width(Length::Fill)
                    .padding([7, 11])
                    .style(theme::card_accent_style(t, t.warn)),
            );
        }

        let summary_line = format!(
            "{}: {} · {} {} · {} {}",
            l.t("Dự kiến giải phóng", "Estimated Reclaim"),
            format_bytes(report.total_bytes),
            format_count(report.total_items),
            l.t("mục", "items"),
            report.skipped_locked,
            l.t("bị chặn / khóa", "blocked / locked")
        );

        let card = opaque(
            container(
                column![
                    row![
                        icons::shield(16.0, t.accent_text),
                        text(report.title.clone())
                            .size(15.0)
                            .font(DISPLAY_SEMIBOLD)
                            .color(t.text_primary)
                            .width(Length::Fill),
                        if !report.module.is_empty() {
                            Element::from(
                                container(
                                    text(report.module.to_uppercase())
                                        .size(9.5)
                                        .font(MONO_MEDIUM)
                                        .color(t.accent_text),
                                )
                                .padding([2, 7])
                                .style(theme::pill_badge_style(t, t.accent_from)),
                            )
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        },
                        button(icons::close(14.0, t.text_secondary))
                            .padding(6)
                            .style(theme::icon_action_btn(t, false))
                            .on_press(Message::CloseDryRunModal),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    container(
                        column![
                            text(summary_line)
                                .size(12.5)
                                .font(MONO_MEDIUM)
                                .color(t.ok_text),
                            text(l.t(
                                "Mô phỏng an toàn (Dry-Run): KHÔNG có tệp nào bị xóa khỏi ổ đĩa.",
                                "Safe Dry-Run simulation: ZERO files were modified or deleted on disk."
                            ))
                            .size(11.0)
                            .color(t.text_secondary),
                        ]
                        .spacing(3)
                    )
                    .width(Length::Fill)
                    .padding([10, 14])
                    .style(theme::card_accent_style(t, t.accent_from)),
                    scrollable(items_col)
                        .height(Length::Fixed(280.0))
                        .style(theme::scrollable_style(t)),
                    row![
                        space::horizontal(),
                        button(text(l.t("Đóng", "Close")).size(12.5).font(INTER_SEMIBOLD))
                            .padding([8, 20])
                            .style(theme::cta_btn(t))
                            .on_press(Message::CloseDryRunModal),
                    ],
                ]
                .spacing(12),
            )
            .max_width(640.0)
            .padding(22)
            .style(theme::modal_card_style(t)),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            )
            .on_press(Message::CloseDryRunModal),
        )
    }

    pub(super) fn view_confirm_modal(
        &self,
        t: StudioTheme,
        confirm: &PendingConfirm,
    ) -> Element<'_, Message> {
        let l = self.lang;
        let (title, detail, bytes, permanent, warn_override) = match confirm {
            PendingConfirm::DeleteAnalyzerNode {
                name,
                path,
                bytes,
                permanent,
                ..
            } => (name.clone(), path.clone(), *bytes, *permanent, None),
            PendingConfirm::DeleteAnalyzerBatch {
                nodes,
                bytes,
                permanent,
            } => (
                l.t("Xác nhận xóa hàng loạt (Analyzer)", "Confirm Batch Delete (Analyzer)")
                    .to_string(),
                format!("{} {}", nodes.len(), l.t("mục đã chọn", "selected items")),
                *bytes,
                *permanent,
                None,
            ),
            PendingConfirm::CleanSystem {
                ids,
                bytes,
                permanent,
                has_recycle_bin,
            } => {
                let extra = if *has_recycle_bin && !*permanent {
                    Some(format!(
                        "{} · {}",
                        l.t(
                            "Thùng rác sẽ được dọn sạch trước; các mục còn lại chuyển an toàn vào Recycle Bin",
                            "Recycle Bin will be emptied first; other targets move safely to Recycle Bin"
                        ),
                        format_bytes(*bytes)
                    ))
                } else {
                    None
                };
                (
                    l.t("Xác nhận dọn Cache Hệ thống & GPU", "Confirm System & GPU Cleanup")
                        .to_string(),
                    format!("{} {}", ids.len(), l.t("nhóm đã chọn", "targets selected")),
                    *bytes,
                    *permanent,
                    extra,
                )
            }
            PendingConfirm::CleanDev {
                paths,
                bytes,
                permanent,
                ..
            } => (
                l.t("Xác nhận dọn thư mục Build Dev", "Confirm Dev Artifact Cleanup")
                    .to_string(),
                format!("{} {}", paths.len(), l.t("thư mục", "folders")),
                *bytes,
                *permanent,
                None,
            ),
            PendingConfirm::DedupTrash {
                paths,
                bytes,
                permanent,
            } => (
                if *permanent {
                    l.t("Xóa vĩnh viễn tệp trùng lặp", "Permanently Delete Duplicates")
                } else {
                    l.t("Chuyển bản trùng vào Recycle Bin", "Move Duplicates to Recycle Bin")
                }
                .to_string(),
                format!("{} {}", paths.len(), l.t("tệp", "files")),
                *bytes,
                *permanent,
                None,
            ),
            PendingConfirm::DedupHardlink { pairs, bytes } => (
                l.t("Hợp nhất bằng NTFS Hardlink (Pro)", "Merge via NTFS Hardlink (Pro)")
                    .to_string(),
                format!(
                    "{} {}",
                    pairs.len(),
                    l.t(
                        "tệp cùng phân vùng (xác thực lại BLAKE3 trước khi gộp)",
                        "same-volume files (re-verified with BLAKE3 before swap)"
                    )
                ),
                *bytes,
                false,
                None,
            ),
            PendingConfirm::CleanLeftovers {
                app_name,
                items,
                bytes,
            } => (
                format!(
                    "{} — {app_name}",
                    l.t("Xác nhận dọn tàn dư ứng dụng", "Confirm Leftover Cleanup")
                ),
                format!(
                    "{} {} ({})",
                    items.len(),
                    l.t("mục tàn dư đã chọn", "selected leftover items"),
                    format_bytes(*bytes)
                ),
                *bytes,
                false,
                Some(
                    l.t(
                        "Tệp sẽ chuyển vào Recycle Bin; khóa Registry được sao lưu tự động thành tệp .reg trước khi xóa.",
                        "Files move to Recycle Bin; each Registry key is automatically backed up to .reg before removal.",
                    )
                    .to_string(),
                ),
            ),
            PendingConfirm::DeleteRegBackup { filename, .. } => (
                l.t("Xóa tệp sao lưu Registry (.reg)?", "Delete Registry Backup (.reg)?")
                    .to_string(),
                filename.clone(),
                0,
                true,
                Some(
                    l.t(
                        "Thao tác này xóa vĩnh viễn tệp .reg khỏi thư mục backups.",
                        "This permanently deletes the .reg file from your backups folder.",
                    )
                    .to_string(),
                ),
            ),
            PendingConfirm::ClearAuditLog => (
                l.t("Xóa toàn bộ Nhật ký Dọn dẹp?", "Clear Entire Audit Log?")
                    .to_string(),
                l.t(
                    "Thao tác này xóa lịch sử thống kê dung lượng đã thu hồi (không ảnh hưởng bản sao lưu .reg).",
                    "This removes recorded cleanup history (your .reg backup files stay intact).",
                )
                .to_string(),
                0,
                true,
                Some(
                    l.t("Không thể hoàn tác thao tác xóa nhật ký", "This action cannot be undone")
                        .to_string(),
                ),
            ),
        };

        let warn_banner = warn_override.unwrap_or_else(|| {
            if permanent {
                format!(
                    "{} · {}",
                    l.t(
                        "Cảnh báo: XÓA VĨNH VIỄN không qua Recycle Bin",
                        "Warning: PERMANENT DELETE (bypasses Recycle Bin)"
                    ),
                    format_bytes(bytes)
                )
            } else {
                format!(
                    "{} · {}",
                    l.t("An toàn — có thể khôi phục", "Safe & recoverable"),
                    format_bytes(bytes)
                )
            }
        });

        let card = opaque(
            container(
                column![
                    text(title).size(15).font(INTER_BOLD).color(t.text_primary),
                    text(detail)
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(t.text_secondary),
                    container(text(warn_banner).size(12).color(if permanent {
                        t.danger_text
                    } else {
                        t.ok_text
                    }))
                    .width(Length::Fill)
                    .padding([10, 14])
                    .style(theme::card_accent_style(
                        t,
                        if permanent { t.danger } else { t.ok }
                    )),
                    row![
                        text("Enter · Esc")
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        space::horizontal(),
                        button(text(l.t("Hủy", "Cancel")).size(12.5).font(INTER_MEDIUM))
                            .padding([8, 16])
                            .style(theme::ghost_pill_btn(t))
                            .on_press(Message::CancelConfirm),
                        button(text(l.t("Xác nhận", "Confirm")).size(12.5).font(INTER_BOLD))
                            .padding([8, 20])
                            .style(move |th, st| {
                                if permanent {
                                    theme::danger_cta_btn(t)(th, st)
                                } else {
                                    theme::cta_btn(t)(th, st)
                                }
                            })
                            .on_press(Message::ConfirmExecute),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ]
                .spacing(14),
            )
            .max_width(520.0)
            .padding(22)
            .style(theme::modal_card_style(t)),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(t)),
            )
            .on_press(Message::CancelConfirm),
        )
    }

    pub(super) fn view_busy_modal(&self, t: StudioTheme) -> Element<'_, Message> {
        let l = self.lang;
        let busy_card = container(
            row![
                loading_spinner(32.0, self.phase, t),
                column![
                    text(self.busy_label.clone())
                        .size(13.5)
                        .font(INTER_SEMIBOLD)
                        .color(t.text_primary),
                    text(l.t(
                        "Vui lòng đợi tác vụ hệ thống hoàn tất...",
                        "Please wait for filesystem operation to finish..."
                    ))
                    .size(11.5)
                    .color(t.text_secondary),
                ]
                .spacing(3),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([18, 24])
        .style(theme::modal_card_style(t));

        opaque(
            container(busy_card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop_style(t)),
        )
    }

    pub(super) fn view_toast(&self, t: StudioTheme) -> Option<Element<'_, Message>> {
        let t_msg = self.toast.as_ref()?;
        let accent = if t_msg.is_error {
            t.danger
        } else if t_msg.is_warning {
            t.warn
        } else {
            t.ok
        };
        let toast_pill = button(
            row![
                icons::shield(14.0, accent),
                text(t_msg.message.clone()).size(12).color(t.text_primary),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([10, 16])
        .style(theme::toast_btn_style(t, accent))
        .on_press(Message::DismissToast);

        Some(
            container(toast_pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 22.0,
                    bottom: 84.0,
                    left: 22.0,
                })
                .into(),
        )
    }
}

fn resize_edge<'a>(
    dir: window::Direction,
    interaction: iced::mouse::Interaction,
    w: Length,
    h: Length,
) -> Element<'a, Message> {
    mouse_area(space::horizontal().width(w).height(h))
        .interaction(interaction)
        .on_press(Message::ResizeWindow(dir))
        .into()
}

/// H15 FIX: Corners are stacked ABOVE `left_edge`/`right_edge` so diagonal resize hits work reliably,
/// hidden cleanly when the window is maximized, and the `"⌟"` grip adapts to dark/light themes.
pub(super) fn build_frameless_resize_handles<'a>(
    t: StudioTheme,
    maximized: bool,
) -> Element<'a, Message> {
    if maximized {
        return space::horizontal().width(Length::Fixed(0.0)).into();
    }
    use iced::mouse::Interaction;
    use window::Direction;

    let thickness = 5.0;
    let corner = 14.0;
    let grip_col = if t.is_dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.24)
    } else {
        Color::from_rgba(0.06, 0.14, 0.28, 0.28)
    };

    let left_edge = container(resize_edge(
        Direction::West,
        Interaction::ResizingHorizontally,
        Length::Fixed(thickness),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Start);

    let right_edge = container(resize_edge(
        Direction::East,
        Interaction::ResizingHorizontally,
        Length::Fixed(thickness),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End);

    let top_row = row![
        resize_edge(
            Direction::NorthWest,
            Interaction::ResizingDiagonallyDown,
            Length::Fixed(corner),
            Length::Fixed(corner),
        ),
        resize_edge(
            Direction::North,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(thickness),
        ),
        resize_edge(
            Direction::NorthEast,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(corner),
            Length::Fixed(corner),
        ),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Start);

    let bottom_row = row![
        resize_edge(
            Direction::SouthWest,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(corner),
            Length::Fixed(corner),
        ),
        resize_edge(
            Direction::South,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(thickness),
        ),
        mouse_area(
            container(text("⌟").size(11).color(grip_col))
                .width(Length::Fixed(corner))
                .height(Length::Fixed(corner))
                .center_x(Length::Fixed(corner))
                .center_y(Length::Fixed(corner))
        )
        .interaction(Interaction::ResizingDiagonallyDown)
        .on_press(Message::ResizeWindow(Direction::SouthEast)),
    ]
    .width(Length::Fill)
    .align_y(Alignment::End);

    // Side edges underneath top/bottom rows so all 4 diagonal corners receive pointer priority!
    stack![
        left_edge,
        right_edge,
        container(top_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Start),
        container(bottom_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::End),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
