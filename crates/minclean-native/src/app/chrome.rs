use super::{
    format_media_label, AnalyzerViewMode, Message, MinCleanApp, NavTab, PaletteAction,
    PaletteCommand, PendingConfirm, VizMode, PALETTE_INPUT_ID, PALETTE_SCROLL_ID,
};
use crate::i18n::{format_bytes, format_count, format_duration};
use crate::icons;
use crate::theme::{self, Palette, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use crate::views;
use iced::border;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, space, stack, text, text_input,
    tooltip, Column, Id,
};
use iced::{window, Alignment, Background, Border, Color, Element, Length};

type NavRailSpec = (
    NavTab,
    Color,
    fn(f32, Color) -> iced::widget::svg::Svg<'static>,
    &'static str,
    &'static str,
);

impl MinCleanApp {
    pub(super) fn filtered_palette_commands(&self) -> Vec<PaletteCommand> {
        let l = self.lang;
        let mut cmds = vec![
            PaletteCommand {
                title: l
                    .t("Phân tích Ổ đĩa ($MFT)", "Disk Analyzer ($MFT)")
                    .to_string(),
                subtitle: l
                    .t("Chuyển sang tab Phân tích", "Switch to Disk Analyzer")
                    .to_string(),
                shortcut: "Ctrl+1".to_string(),
                action: PaletteAction::SetTab(NavTab::Analyzer),
            },
            PaletteCommand {
                title: l
                    .t("Dọn rác Hệ thống & GPU", "System & GPU Cleaner")
                    .to_string(),
                subtitle: l
                    .t(
                        "Windows, Thùng rác, Shader & Trình duyệt",
                        "Windows, Recycle Bin, Shaders & Browsers",
                    )
                    .to_string(),
                shortcut: "Ctrl+2".to_string(),
                action: PaletteAction::SetTab(NavTab::Cleaner),
            },
            PaletteCommand {
                title: l
                    .t("Dọn Dự án Lập trình (Dev Hygiene)", "Developer Hygiene")
                    .to_string(),
                subtitle: "node_modules, target, .next, .venv & Global Caches".to_string(),
                shortcut: "Ctrl+3".to_string(),
                action: PaletteAction::SetTab(NavTab::Dev),
            },
            PaletteCommand {
                title: l
                    .t("Tìm File Trùng Lặp BLAKE3", "BLAKE3 Duplicate Finder")
                    .to_string(),
                subtitle: l
                    .t(
                        "Phễu 4 tầng & NTFS Hardlink",
                        "4-stage funnel & NTFS Hardlink",
                    )
                    .to_string(),
                shortcut: "Ctrl+4".to_string(),
                action: PaletteAction::SetTab(NavTab::Dedup),
            },
            PaletteCommand {
                title: l
                    .t("Gỡ Cài Đặt Sạch Tàn Dư", "Deep Uninstaller")
                    .to_string(),
                subtitle: l
                    .t(
                        "Win32/MSI, Microsoft Store & Quiet Uninstall",
                        "Win32/MSI, Store & Quiet Uninstall",
                    )
                    .to_string(),
                shortcut: "Ctrl+5".to_string(),
                action: PaletteAction::SetTab(NavTab::Uninstaller),
            },
            PaletteCommand {
                title: l
                    .t("Nhật ký An toàn & Cài đặt", "Safety Audit & Settings")
                    .to_string(),
                subtitle: l
                    .t(
                        "Safety Kernel, sao lưu .reg & Auto-Update",
                        "Safety Kernel, .reg backups & Auto-Update",
                    )
                    .to_string(),
                shortcut: "Ctrl+6".to_string(),
                action: PaletteAction::SetTab(NavTab::Settings),
            },
            PaletteCommand {
                title: l
                    .t("Quét thư mục tùy chọn...", "Scan Custom Folder...")
                    .to_string(),
                subtitle: l
                    .t(
                        "Mở hộp thoại chọn thư mục để phân tích",
                        "Pick any folder to analyze",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::PickScanFolder,
            },
            PaletteCommand {
                title: l
                    .t("Chế độ Biểu đồ: Sunburst", "Chart View: Sunburst")
                    .to_string(),
                subtitle: l
                    .t(
                        "Biểu đồ vòng đồng tâm 120 vạch chia",
                        "120-tick radial sunburst dial",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::SetVizMode(VizMode::Sunburst),
            },
            PaletteCommand {
                title: l
                    .t("Chế độ Biểu đồ: Treemap", "Chart View: Treemap")
                    .to_string(),
                subtitle: l
                    .t(
                        "Bản đồ khối tỷ lệ 2.5D",
                        "Proportional 2.5D cushion treemap",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::SetVizMode(VizMode::Treemap),
            },
            PaletteCommand {
                title: l
                    .t(
                        "Analyzer: Danh sách Tệp lớn nhất",
                        "Analyzer: Largest Files View",
                    )
                    .to_string(),
                subtitle: l
                    .t(
                        "Xếp hạng tệp nặng nhất tức thì trong RAM",
                        "Instant top largest files ranking",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::SetAnalyzerViewMode(AnalyzerViewMode::LargestFiles),
            },
            PaletteCommand {
                title: l
                    .t("Analyzer: Danh sách Thư mục", "Analyzer: Folders View")
                    .to_string(),
                subtitle: l
                    .t(
                        "Duyệt cấu trúc thư mục theo cấp",
                        "Browse directory hierarchy",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::SetAnalyzerViewMode(AnalyzerViewMode::Folders),
            },
            PaletteCommand {
                title: l
                    .t(
                        "Analyzer: Thống kê Đuôi tệp",
                        "Analyzer: File Types (Extensions)",
                    )
                    .to_string(),
                subtitle: l
                    .t(
                        "Phân bổ dung lượng theo từng phần mở rộng (.mp4, .iso, .dll...)",
                        "Disk usage breakdown by file extension",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::SetAnalyzerViewMode(AnalyzerViewMode::FileTypes),
            },
            PaletteCommand {
                title: if self.theme_mode.is_dark_with_system(self.system_light) {
                    l.t(
                        "Đổi giao diện Sáng (Warm Porcelain)",
                        "Switch to Warm Porcelain Light Mode",
                    )
                } else {
                    l.t(
                        "Đổi giao diện Tối (Slate Charcoal)",
                        "Switch to Slate Charcoal Dark Mode",
                    )
                }
                .to_string(),
                subtitle: l
                    .t(
                        "Chuyển đổi giao diện Sáng / Tối",
                        "Toggle Light / Dark theme",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::ToggleTheme,
            },
            PaletteCommand {
                title: l
                    .t("Đổi ngôn ngữ (VI / EN)", "Switch Language (VI / EN)")
                    .to_string(),
                subtitle: l
                    .t(
                        "Chuyển tức thì giữa Tiếng Việt và English",
                        "Toggle Vietnamese and English UI",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::ToggleLang,
            },
            PaletteCommand {
                title: l
                    .t("Quét rác Hệ thống & GPU ngay", "Scan System & GPU Junk Now")
                    .to_string(),
                subtitle: l
                    .t(
                        "Làm mới danh sách cache có thể thu hồi",
                        "Refresh reclaimable system targets",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::ScanSystemJunk,
            },
            PaletteCommand {
                title: l
                    .t(
                        "Xem trước Dry-Run Dọn rác Hệ thống",
                        "Dry-Run System Cleaner Preview",
                    )
                    .to_string(),
                subtitle: l
                    .t(
                        "Mô phỏng chi tiết trước khi xóa",
                        "Structured simulation without deleting",
                    )
                    .to_string(),
                shortcut: String::new(),
                action: PaletteAction::PreviewCleanSystem,
            },
            PaletteCommand {
                title: l
                    .t("Kiểm tra cập nhật phần mềm", "Check for Software Updates")
                    .to_string(),
                subtitle: "GitHub Releases · Ed25519 + BLAKE3".to_string(),
                shortcut: String::new(),
                action: PaletteAction::CheckForUpdates,
            },
            PaletteCommand {
                title: l
                    .t("Mở thư mục sao lưu .reg", "Open Registry Backup Folder")
                    .to_string(),
                subtitle: "%LOCALAPPDATA%\\MinClean\\backups".to_string(),
                shortcut: String::new(),
                action: PaletteAction::OpenBackupFolder,
            },
        ];

        if !self.elevation.is_elevated {
            cmds.push(PaletteCommand {
                title: l
                    .t(
                        "Bật MFT Turbo (Quyền Administrator)",
                        "Enable MFT Turbo (Administrator)",
                    )
                    .to_string(),
                subtitle: l
                    .t(
                        "Khởi chạy lại với UAC để quét NTFS $MFT 1 giây",
                        "Relaunch elevated for 1-second NTFS $MFT",
                    )
                    .to_string(),
                shortcut: "UAC".to_string(),
                action: PaletteAction::TriggerElevate,
            });
        }

        for d in &self.drives {
            cmds.push(PaletteCommand {
                title: format!(
                    "{} {} ({})",
                    l.t("Quét ổ đĩa", "Scan Drive"),
                    d.letter,
                    if d.label.is_empty() {
                        format_media_label(d.media_type)
                    } else {
                        d.label.as_str()
                    }
                ),
                subtitle: format!(
                    "{} / {} ({} {})",
                    format_bytes(d.used_bytes),
                    format_bytes(d.total_bytes),
                    format_bytes(d.free_bytes),
                    l.t("trống", "free")
                ),
                shortcut: format_media_label(d.media_type).to_string(),
                action: PaletteAction::StartScan(d.root_path.clone()),
            });
        }

        let q = self.palette_query.trim().to_lowercase();
        if q.is_empty() {
            cmds
        } else {
            cmds.into_iter()
                .filter(|c| {
                    c.title.to_lowercase().contains(&q)
                        || c.subtitle.to_lowercase().contains(&q)
                        || c.shortcut.to_lowercase().contains(&q)
                })
                .collect()
        }
    }

    pub(super) fn render_shell(&self) -> Element<'_, Message> {
        let l = self.lang;
        let p = self.palette();

        // === 1. ULTRA-SLIM TELEMETRY ICON RAIL (62px) WITH TOOLTIPS ===
        let nav_items: [NavRailSpec; 5] = [
            (
                NavTab::Analyzer,
                p.sage_jade,
                icons::drive,
                "Phân tích Ổ đĩa ($MFT) · Ctrl+1",
                "Disk Analyzer ($MFT) · Ctrl+1",
            ),
            (
                NavTab::Cleaner,
                p.mint_slate,
                icons::sparkles,
                "Dọn rác Hệ thống & GPU · Ctrl+2",
                "System & GPU Cleaner · Ctrl+2",
            ),
            (
                NavTab::Dev,
                p.warm_amber,
                icons::terminal,
                "Dọn Dự án Lập trình · Ctrl+3",
                "Developer Hygiene · Ctrl+3",
            ),
            (
                NavTab::Dedup,
                p.soft_violet,
                icons::dedup,
                "Tìm File Trùng BLAKE3 · Ctrl+4",
                "BLAKE3 Duplicate Finder · Ctrl+4",
            ),
            (
                NavTab::Uninstaller,
                p.muted_coral,
                icons::uninstall,
                "Gỡ Cài Đặt Sạch Tàn Dư · Ctrl+5",
                "Deep Uninstaller · Ctrl+5",
            ),
        ];

        let mut rail_icons = column![].spacing(10).align_x(Alignment::Center);
        for (tab, accent, icon_fn, tip_vi, tip_en) in nav_items {
            let active = self.active_tab == tab;
            let btn = tooltip(
                button(icon_fn(
                    19.0,
                    if active {
                        accent
                    } else {
                        theme::with_alpha(accent, if p.is_dark { 0.76 } else { 0.84 })
                    },
                ))
                .width(Length::Fixed(42.0))
                .height(Length::Fixed(42.0))
                .padding(11)
                .style(theme::nav_icon_btn(p, active, accent))
                .on_press(Message::SetTab(tab)),
                container(text(l.t(tip_vi, tip_en)).size(11.5).font(INTER_MEDIUM))
                    .padding([5, 10])
                    .style(theme::tooltip_style(p)),
                tooltip::Position::Right,
            )
            .gap(8.0);

            let indicator = container(space::horizontal())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(if active { 22.0 } else { 0.0 }))
                .style(move |_| container::Style {
                    background: Some(Background::Color(accent)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });

            rail_icons = rail_icons.push(
                row![
                    space::horizontal().width(Length::Fixed(10.0)),
                    btn,
                    space::horizontal(),
                    indicator
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
            );
        }

        let theme_btn = tooltip(
            button(if p.is_dark {
                icons::sun(17.0, p.warm_amber)
            } else {
                icons::moon(17.0, p.mint_slate)
            })
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(38.0))
            .padding(10)
            .style(theme::ghost_pill_btn(p))
            .on_press(Message::ToggleThemeMode),
            container(
                text(if p.is_dark {
                    l.t(
                        "Chuyển Chế độ Sáng (Warm Porcelain)",
                        "Switch to Warm Porcelain Light",
                    )
                } else {
                    l.t(
                        "Chuyển Chế độ Tối (Slate Charcoal)",
                        "Switch to Slate Charcoal Dark",
                    )
                })
                .size(11.5)
                .font(INTER_MEDIUM),
            )
            .padding([5, 10])
            .style(theme::tooltip_style(p)),
            tooltip::Position::Right,
        )
        .gap(8.0);

        let settings_btn = tooltip(
            button(icons::settings(
                19.0,
                if self.active_tab == NavTab::Settings {
                    p.sage_jade
                } else {
                    p.text_secondary
                },
            ))
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(42.0))
            .padding(11)
            .style(theme::nav_icon_btn(
                p,
                self.active_tab == NavTab::Settings,
                p.sage_jade,
            ))
            .on_press(Message::SetTab(NavTab::Settings)),
            container(
                text(l.t(
                    "Nhật ký An toàn & Cài đặt · Ctrl+6",
                    "Safety Audit & Settings · Ctrl+6",
                ))
                .size(11.5)
                .font(INTER_MEDIUM),
            )
            .padding([5, 10])
            .style(theme::tooltip_style(p)),
            tooltip::Position::Right,
        )
        .gap(8.0);

        let left_rail = container(
            column![
                container(text("•••").size(13).color(p.text_muted))
                    .padding([16, 0])
                    .center_x(Length::Fill),
                space::vertical(),
                rail_icons,
                space::vertical(),
                theme_btn,
                tooltip(
                    button(
                        text(l.code())
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(p.text_secondary)
                            .width(Length::Fill)
                            .align_x(Alignment::Center)
                    )
                    .width(Length::Fixed(42.0))
                    .padding([6, 0])
                    .style(theme::ghost_pill_btn(p))
                    .on_press(Message::ToggleLang),
                    container(
                        text(l.t("Đổi ngôn ngữ (VI/EN)", "Switch Language (VI/EN)"))
                            .size(11.5)
                            .font(INTER_MEDIUM),
                    )
                    .padding([5, 10])
                    .style(theme::tooltip_style(p)),
                    tooltip::Position::Right,
                )
                .gap(8.0),
                settings_btn,
            ]
            .spacing(8)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 14.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .height(Length::Fill),
        )
        .width(Length::Fixed(62.0))
        .height(Length::Fill)
        .style(theme::rail_style(p));

        // === 2. FLOATING ROUNDED TOP PILL HEADER ===
        let mut drive_pills = row![].spacing(6).align_y(Alignment::Center);
        for d in &self.drives {
            let is_active_drive = self
                .arena
                .as_ref()
                .map(|a| a.is_drive_root() && a.root_path.eq_ignore_ascii_case(&d.letter))
                .unwrap_or(false);
            let dot_col = if is_active_drive {
                p.sage_jade
            } else {
                p.text_muted
            };
            let dot = container(space::horizontal())
                .width(Length::Fixed(6.5))
                .height(Length::Fixed(6.5))
                .style(move |_| container::Style {
                    background: Some(Background::Color(dot_col)),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let pill = button(
                row![
                    dot,
                    text(format!("{} {}", d.letter, format_media_label(d.media_type)))
                        .size(11.5)
                        .font(INTER_MEDIUM)
                        .color(if is_active_drive {
                            p.text_primary
                        } else {
                            p.text_secondary
                        }),
                    text(format_bytes(d.total_bytes))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(theme::drive_pill_btn(p, is_active_drive))
            .on_press_maybe((!self.scanning).then(|| Message::StartScan(d.root_path.clone())));

            drive_pills = drive_pills.push(pill);
        }

        let drives_strip = scrollable(drive_pills)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(3).scroller_width(3),
            ))
            .style(theme::scrollable_style(p));

        let mft_pill: Element<'_, Message> = if self.elevation.is_elevated {
            let timing = self
                .arena
                .as_ref()
                .map(|a| format!(" · {}", format_duration(a.elapsed_ms)))
                .unwrap_or_default();
            container(
                row![
                    icons::zap(12.5, p.mint_slate),
                    text(format!("MFT TURBO{timing}"))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.mint_slate),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::pill_badge_style(p, p.mint_slate))
            .into()
        } else {
            button(
                row![
                    icons::shield(13.0, p.warm_amber),
                    text(l.t("MFT Admin", "MFT Admin"))
                        .size(11.5)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(theme::accent_soft_btn(p, p.warm_amber))
            .on_press(Message::TriggerElevate)
            .into()
        };

        let palette_trigger = tooltip(
            button(
                row![
                    icons::search(12.5, p.text_secondary),
                    text("Ctrl+K")
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_muted),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 9])
            .style(theme::ghost_pill_btn(p))
            .on_press(Message::ToggleCommandPalette),
            container(
                text(l.t("Bảng lệnh nhanh (Ctrl+K)", "Command Palette (Ctrl+K)"))
                    .size(11)
                    .font(INTER_MEDIUM),
            )
            .padding([4, 8])
            .style(theme::tooltip_style(p)),
            tooltip::Position::Bottom,
        );

        let update_pill: Element<'_, Message> = if let Some(ref info) = self.update_available {
            tooltip(
                button(
                    row![
                        icons::update_up(13.0, p.mint_slate),
                        text(format!("v{}", info.version))
                            .size(11.5)
                            .font(MONO_MEDIUM),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(theme::accent_soft_btn(p, p.mint_slate))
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
                .style(theme::tooltip_style(p)),
                tooltip::Position::Bottom,
            )
            .into()
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        };

        let header_content = row![
            mouse_area(
                row![
                    icons::brand_orb(26.0),
                    text("MinClean")
                        .size(15)
                        .font(INTER_BOLD)
                        .color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(Message::TitleBarPress),
            space::horizontal().width(Length::Fixed(4.0)),
            container(drives_strip).max_width(480.0),
            tooltip(
                button(icons::folder(14.0, p.text_secondary))
                    .padding([6, 8])
                    .style(theme::ghost_pill_btn(p))
                    .on_press_maybe((!self.scanning).then_some(Message::PickScanFolder)),
                container(text(l.t("Quét thư mục tùy chọn", "Scan Custom Folder")).size(11))
                    .padding([4, 8])
                    .style(theme::tooltip_style(p)),
                tooltip::Position::Bottom,
            ),
            palette_trigger,
            mft_pill,
            update_pill,
            mouse_area(
                space::horizontal()
                    .width(Length::Fill)
                    .height(Length::Fixed(36.0))
            )
            .on_press(Message::TitleBarPress),
            row![
                button(icons::minimize(13.0, p.text_secondary))
                    .padding([7, 9])
                    .style(theme::win_control_btn(p, false))
                    .on_press(Message::MinimizeWindow),
                button(icons::maximize(12.5, p.text_secondary))
                    .padding([7, 9])
                    .style(theme::win_control_btn(p, false))
                    .on_press(Message::ToggleMaximizeWindow),
                button(icons::close(13.0, p.text_secondary))
                    .padding([7, 9])
                    .style(theme::win_control_btn(p, true))
                    .on_press(Message::CloseWindow),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let top_header = container(header_content)
            .width(Length::Fill)
            .padding([7, 14])
            .style(theme::header_pill_bar_style(p));

        // === 3. ACTIVE WORKSPACE VIEW ===
        let body_view: Element<'_, Message> = match self.active_tab {
            NavTab::Analyzer => views::analyzer::view(self),
            NavTab::Cleaner => views::cleaner::view(self),
            NavTab::Dev => views::dev_hygiene::view(self),
            NavTab::Dedup => views::dedup::view(self),
            NavTab::Uninstaller => views::uninstaller::view(self),
            NavTab::Settings => views::settings::view(self),
        };

        let right_workspace = column![top_header, body_view]
            .spacing(16)
            .padding([12, 20])
            .width(Length::Fill)
            .height(Length::Fill);

        let base_shell = container(row![left_rail, right_workspace].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::root_bg_style(p));

        // === 4. LAYERED OVERLAYS (ALL OPAQUE SO CLICKS NEVER BLEED THROUGH) ===
        let mut layers: Vec<Element<'_, Message>> = vec![base_shell.into()];

        if let Some(modal) = self.view_node_context_modal(p) {
            layers.push(modal);
        }
        if let Some(modal) = views::uninstaller::leftover_modal(self) {
            layers.push(modal);
        }
        if let Some(modal) = views::update_modal::view(self) {
            layers.push(modal);
        }
        if let Some(modal) = self.view_dry_run_modal(p) {
            layers.push(modal);
        }
        if let Some(modal) = self.view_confirm_modal(p) {
            layers.push(modal);
        }
        if self.palette_open {
            layers.push(self.view_command_palette_modal(p));
        }
        if self.busy_modal {
            layers.push(self.view_busy_modal(p));
        }
        if let Some(toast_el) = self.view_toast(p) {
            layers.push(toast_el);
        }

        // === 5. 8-DIRECTION FRAMELESS WINDOW RESIZE HANDLES (disabled while maximized!) ===
        if !self.window_maximized {
            layers.push(build_frameless_resize_handles(p));
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_node_context_modal(&self, p: Palette) -> Option<Element<'_, Message>> {
        let nid = self.context_node_id?;
        let ar = self.arena.as_ref()?;
        let n = ar.nodes.get(nid as usize)?;
        let l = self.lang;
        let path = ar.full_path(nid);
        let name = ar.node_name(nid).to_string();
        let sz = n.effective_size(self.use_logical);

        let ctx_card = opaque(
            container(
                column![
                    row![
                        column![
                            text(name).size(15).font(INTER_BOLD).color(p.text_primary),
                            text(path.clone())
                                .size(11)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        text(format_bytes(sz))
                            .size(14)
                            .font(MONO_MEDIUM)
                            .color(p.sage_jade),
                        button(icons::close(14.0, p.text_secondary))
                            .padding(6)
                            .style(theme::win_control_btn(p, false))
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
                                .padding([8, 14])
                                .style(theme::accent_soft_btn(p, p.sage_jade))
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
                        .padding([8, 14])
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::OpenInExplorer(path.clone())),
                        button(
                            text(l.t("Mở Terminal", "Terminal"))
                                .size(12)
                                .font(INTER_MEDIUM),
                        )
                        .padding([8, 14])
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::OpenInTerminal(path.clone())),
                        button(
                            text(l.t("Sao chép đường dẫn", "Copy Path"))
                                .size(12)
                                .font(INTER_MEDIUM),
                        )
                        .padding([8, 14])
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::CopyPath(path)),
                        space::horizontal(),
                        button(
                            text(l.t("Thùng rác", "Recycle Bin"))
                                .size(12)
                                .font(INTER_SEMIBOLD),
                        )
                        .padding([8, 14])
                        .style(theme::accent_soft_btn(p, p.warm_amber))
                        .on_press(Message::RequestDeleteNode(nid, false)),
                        button(
                            text(l.t("Xóa vĩnh viễn", "Permanent"))
                                .size(12)
                                .font(INTER_SEMIBOLD),
                        )
                        .padding([8, 14])
                        .style(theme::danger_cta_btn(p))
                        .on_press(Message::RequestDeleteNode(nid, true)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                ]
                .spacing(16),
            )
            .max_width(700.0)
            .padding(20)
            .style(theme::modal_card_style(p)),
        );

        Some(opaque(
            mouse_area(
                container(ctx_card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(p)),
            )
            .on_press(Message::CloseNodeContext),
        ))
    }

    fn view_dry_run_modal(&self, p: Palette) -> Option<Element<'_, Message>> {
        let rep = self.dry_run_report.as_ref()?;
        let l = self.lang;

        let mut lines_col = Column::new().spacing(8);
        if rep.lines.is_empty() {
            lines_col = lines_col.push(
                text(l.t("Không có mục nào cần xử lý.", "No items to process."))
                    .size(12.5)
                    .color(p.text_muted),
            );
        } else {
            for line in &rep.lines {
                let badge_col = if line.is_caution {
                    p.warm_amber
                } else {
                    p.sage_jade
                };
                lines_col = lines_col.push(
                    container(
                        row![
                            column![
                                text(line.label.clone())
                                    .size(12.5)
                                    .font(INTER_SEMIBOLD)
                                    .color(p.text_primary),
                                text(line.detail.clone())
                                    .size(11)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_muted),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            column![
                                text(format_bytes(line.bytes))
                                    .size(12.5)
                                    .font(MONO_MEDIUM)
                                    .color(badge_col),
                                text(format!(
                                    "{} {}",
                                    format_count(line.items),
                                    l.t("mục", "items")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                            ]
                            .align_x(Alignment::End)
                            .spacing(2),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([10, 12])
                    .style(theme::card_style(p)),
                );
            }
        }

        if !rep.errors.is_empty() {
            let mut err_col = Column::new().spacing(4).push(
                text(l.t(
                    "Bị chặn bởi Safety Kernel hoặc khóa hệ thống:",
                    "Blocked by Safety Kernel or system locks:",
                ))
                .size(11.5)
                .font(INTER_SEMIBOLD)
                .color(p.muted_coral),
            );
            for err in rep.errors.iter().take(6) {
                err_col = err_col.push(
                    text(format!("• {err}"))
                        .size(11)
                        .font(MONO_MEDIUM)
                        .color(p.text_secondary),
                );
            }
            lines_col = lines_col.push(
                container(err_col)
                    .width(Length::Fill)
                    .padding([10, 12])
                    .style(theme::card_accent(p, p.muted_coral)),
            );
        }

        let summary_strip = container(
            row![
                icons::shield(15.0, p.mint_slate),
                column![
                    text(l.t(
                        "Mô phỏng Dry-Run an toàn — Chưa có tệp nào bị xóa khỏi ổ đĩa",
                        "Safe Dry-Run Simulation — Zero files have been modified on disk"
                    ))
                    .size(12)
                    .font(INTER_SEMIBOLD)
                    .color(p.mint_slate),
                    text(format!(
                        "{}: {} · {} {}{}",
                        l.t("Ước tính giải phóng", "Estimated reclaim"),
                        format_bytes(rep.total_bytes),
                        format_count(rep.total_items),
                        l.t("mục", "items"),
                        if rep.skipped_locked > 0 {
                            format!(
                                " · {} {}",
                                rep.skipped_locked,
                                l.t("bị khóa/chặn", "locked/blocked")
                            )
                        } else {
                            String::new()
                        }
                    ))
                    .size(11.5)
                    .font(MONO_MEDIUM)
                    .color(p.text_secondary),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 14])
        .style(theme::card_accent(p, p.mint_slate));

        let mut footer = row![
            space::horizontal(),
            button(text(l.t("Đóng", "Close")).size(12.5).font(INTER_MEDIUM))
                .padding([8, 16])
                .style(theme::ghost_pill_btn(p))
                .on_press(Message::CloseDryRunModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        if rep.proceed.is_some() && (rep.total_items > 0 || rep.total_bytes > 0) {
            footer = footer.push(
                button(
                    text(l.t("Tiếp tục dọn dẹp →", "Proceed to Clean →"))
                        .size(12.5)
                        .font(INTER_BOLD),
                )
                .padding([8, 18])
                .style(theme::primary_cta_btn(p))
                .on_press(Message::ProceedDryRun),
            );
        }

        let title_str = match l {
            crate::i18n::Lang::Vi => rep.title_vi.clone(),
            crate::i18n::Lang::En => rep.title_en.clone(),
        };

        let card = opaque(
            container(
                column![
                    row![
                        text(title_str)
                            .size(16)
                            .font(INTER_BOLD)
                            .color(p.text_primary)
                            .width(Length::Fill),
                        button(icons::close(14.0, p.text_secondary))
                            .padding(6)
                            .style(theme::win_control_btn(p, false))
                            .on_press(Message::CloseDryRunModal),
                    ]
                    .align_y(Alignment::Center),
                    summary_strip,
                    scrollable(lines_col)
                        .height(Length::Fixed(310.0))
                        .style(theme::scrollable_style(p)),
                    footer,
                ]
                .spacing(14),
            )
            .max_width(640.0)
            .padding(22)
            .style(theme::modal_card_style(p)),
        );

        Some(opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(p)),
            )
            .on_press(Message::CloseDryRunModal),
        ))
    }

    fn view_command_palette_modal(&self, p: Palette) -> Element<'_, Message> {
        let l = self.lang;
        let cmds = self.filtered_palette_commands();
        let selected_idx = self.palette_selected.min(cmds.len().saturating_sub(1));

        let mut list = Column::new().spacing(4);
        if cmds.is_empty() {
            list = list.push(
                container(
                    text(l.t(
                        "Không tìm thấy lệnh phù hợp.",
                        "No matching commands found.",
                    ))
                    .size(12.5)
                    .color(p.text_muted),
                )
                .width(Length::Fill)
                .padding(20)
                .center_x(Length::Fill),
            );
        } else {
            for (idx, cmd) in cmds.into_iter().enumerate() {
                let is_sel = idx == selected_idx;
                let mut row_el = row![column![
                    text(cmd.title)
                        .size(13)
                        .font(INTER_SEMIBOLD)
                        .color(p.text_primary),
                    text(cmd.subtitle).size(11).color(p.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),]
                .spacing(10)
                .align_y(Alignment::Center);

                if !cmd.shortcut.is_empty() {
                    row_el =
                        row_el.push(
                            container(text(cmd.shortcut).size(10).font(MONO_MEDIUM).color(
                                if is_sel {
                                    p.sage_jade
                                } else {
                                    p.text_secondary
                                },
                            ))
                            .padding([2, 7])
                            .style(theme::pill_badge_style(
                                p,
                                if is_sel { p.sage_jade } else { p.text_muted },
                            )),
                        );
                }

                list = list.push(
                    button(row_el)
                        .width(Length::Fill)
                        .padding([9, 12])
                        .style(theme::row_hover_btn(p, is_sel))
                        .on_press(Message::ExecutePaletteAction(cmd.action)),
                );
            }
        }

        let card = opaque(
            container(
                column![
                    row![
                        icons::search(15.0, p.sage_jade),
                        text_input(
                            l.t(
                                "Gõ lệnh, tên ổ đĩa, hoặc tính năng... (↑/↓ chọn, Enter chạy, Esc đóng)",
                                "Type a command, drive, or view... (↑/↓ select, Enter run, Esc close)",
                            ),
                            &self.palette_query,
                        )
                        .id(Id::new(PALETTE_INPUT_ID))
                        .on_input(Message::PaletteQueryChanged)
                        .on_submit(Message::PaletteConfirmSelected)
                        .padding([9, 12])
                        .size(13)
                        .style(theme::input_style(p))
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    scrollable(list)
                        .id(Id::new(PALETTE_SCROLL_ID))
                        .height(Length::Fixed(340.0))
                        .style(theme::scrollable_style(p)),
                ]
                .spacing(12),
            )
            .max_width(600.0)
            .padding(18)
            .style(theme::modal_card_style(p)),
        );

        opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Start)
                    .padding(iced::Padding {
                        top: 86.0,
                        right: 20.0,
                        bottom: 20.0,
                        left: 20.0,
                    })
                    .style(theme::modal_backdrop_style(p)),
            )
            .on_press(Message::ToggleCommandPalette),
        )
    }

    fn view_confirm_modal(&self, p: Palette) -> Option<Element<'_, Message>> {
        let confirm = self.pending_confirm.as_ref()?;
        let l = self.lang;

        let (title, detail, bytes, permanent, mixed_recycle_bin, only_recycle_bin) = match confirm {
            PendingConfirm::DeleteAnalyzerNodes {
                nodes,
                bytes,
                permanent,
            } => {
                if nodes.len() == 1 {
                    let (_, ref name, ref path, _) = nodes[0];
                    (name.clone(), path.clone(), *bytes, *permanent, false, false)
                } else {
                    (
                        l.t("Xác nhận xóa nhiều mục đã chọn", "Confirm Batch Deletion")
                            .to_string(),
                        format!(
                            "{} {} ({})",
                            nodes.len(),
                            l.t("mục trong Analyzer", "selected Analyzer items"),
                            nodes
                                .iter()
                                .take(3)
                                .map(|x| x.1.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        *bytes,
                        *permanent,
                        false,
                        false,
                    )
                }
            }
            PendingConfirm::CleanSystem {
                ids,
                bytes,
                permanent,
                includes_recycle_bin,
            } => (
                l.t(
                    "Xác nhận dọn Cache Hệ thống & GPU",
                    "Confirm System & GPU Cleanup",
                )
                .to_string(),
                format!("{} {}", ids.len(), l.t("nhóm đã chọn", "targets selected")),
                *bytes,
                *permanent,
                !*permanent && *includes_recycle_bin && ids.len() > 1,
                !*permanent && *includes_recycle_bin && ids.len() == 1,
            ),
            PendingConfirm::CleanDev {
                paths,
                bytes,
                permanent,
                ..
            } => (
                l.t(
                    "Xác nhận dọn thư mục Build Dev",
                    "Confirm Dev Artifact Cleanup",
                )
                .to_string(),
                format!("{} {}", paths.len(), l.t("thư mục", "folders")),
                *bytes,
                *permanent,
                false,
                false,
            ),
            PendingConfirm::DedupTrash {
                paths,
                bytes,
                permanent,
            } => (
                if *permanent {
                    l.t("Xóa vĩnh viễn tệp trùng lặp", "Permanently Delete Duplicates")
                } else {
                    l.t(
                        "Chuyển bản trùng vào Recycle Bin",
                        "Move Duplicates to Recycle Bin",
                    )
                }
                .to_string(),
                format!("{} {}", paths.len(), l.t("tệp", "files")),
                *bytes,
                *permanent,
                false,
                false,
            ),
            PendingConfirm::DedupHardlink { pairs, bytes } => (
                l.t(
                    "Hợp nhất bằng NTFS Hardlink (Pro)",
                    "Merge via NTFS Hardlink (Pro)",
                )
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
                false,
                false,
            ),
            PendingConfirm::ClearAuditLog => (
                l.t("Xóa toàn bộ Nhật ký Dọn dẹp?", "Clear Entire Audit Log?")
                    .to_string(),
                l.t(
                    "Thao tác này xóa lịch sử hiển thị trong Audit Log (không ảnh hưởng bản sao lưu .reg).",
                    "This removes recorded cleanup history (your .reg backup files stay intact).",
                )
                .to_string(),
                0,
                true,
                false,
                false,
            ),
            PendingConfirm::UninstallApp { app, prefer_quiet } => (
                if *prefer_quiet {
                    format!(
                        "{}: {}",
                        l.t("Xác nhận Gỡ im lặng", "Confirm Quiet Uninstall"),
                        app.display_name
                    )
                } else {
                    format!(
                        "{}: {}",
                        l.t("Xác nhận gỡ ứng dụng Store", "Confirm Store App Removal"),
                        app.display_name
                    )
                },
                if app.install_location.is_empty() {
                    app.publisher.clone()
                } else {
                    app.install_location.clone()
                },
                app.estimated_size_bytes,
                true,
                false,
                false,
            ),
            PendingConfirm::BatchUninstallApps { apps } => (
                format!(
                    "{} ({} {})",
                    l.t("Xác nhận Gỡ hàng loạt", "Confirm Batch Uninstall"),
                    apps.len(),
                    l.t("ứng dụng", "apps")
                ),
                apps.iter()
                    .take(4)
                    .map(|a| a.display_name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                apps.iter().map(|a| a.estimated_size_bytes).sum(),
                true,
                false,
                false,
            ),
            PendingConfirm::DeleteRegBackup { path } => (
                l.t("Xóa vĩnh viễn bản sao lưu .reg?", "Delete .reg Backup Permanently?")
                    .to_string(),
                path.clone(),
                0,
                true,
                false,
                false,
            ),
        };

        let is_destructive = permanent || only_recycle_bin;
        let warn_banner = if matches!(
            confirm,
            PendingConfirm::ClearAuditLog | PendingConfirm::DeleteRegBackup { .. }
        ) {
            l.t(
                "Thao tác này không thể hoàn tác",
                "This action cannot be undone",
            )
            .to_string()
        } else if matches!(
            confirm,
            PendingConfirm::UninstallApp { .. } | PendingConfirm::BatchUninstallApps { .. }
        ) {
            l.t(
                "Ứng dụng sẽ được gỡ bỏ ngay lập tức không hỏi thêm bước xác nhận ngoài",
                "Application(s) will be removed immediately via silent/Store uninstaller",
            )
            .to_string()
        } else if only_recycle_bin {
            format!(
                "{} · {}",
                l.t(
                    "Thùng rác Windows sẽ được làm trống vĩnh viễn (không thể hoàn tác)",
                    "Windows Recycle Bin will be permanently emptied (cannot be undone)"
                ),
                format_bytes(bytes)
            )
        } else if mixed_recycle_bin {
            format!(
                "{} · {}",
                l.t(
                    "Thùng rác hiện có sẽ dọn vĩnh viễn trước; các mục Temp/Cache khác vẫn chuyển an toàn vào Recycle Bin",
                    "Existing Recycle Bin will empty first; other Temp/Cache targets still move safely to Recycle Bin"
                ),
                format_bytes(bytes)
            )
        } else if permanent {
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
        };

        let banner_color = if is_destructive {
            p.muted_coral
        } else if mixed_recycle_bin {
            p.warm_amber
        } else {
            p.mint_slate
        };

        let confirm_btn: Element<'_, Message> = if is_destructive {
            button(text(l.t("Xác nhận", "Confirm")).size(12.5).font(INTER_BOLD))
                .padding([8, 20])
                .style(theme::danger_cta_btn(p))
                .on_press(Message::ConfirmExecute)
                .into()
        } else {
            button(text(l.t("Xác nhận", "Confirm")).size(12.5).font(INTER_BOLD))
                .padding([8, 20])
                .style(theme::primary_cta_btn(p))
                .on_press(Message::ConfirmExecute)
                .into()
        };

        let card = opaque(
            container(
                column![
                    text(title).size(15).font(INTER_BOLD).color(p.text_primary),
                    text(detail)
                        .size(12)
                        .font(MONO_MEDIUM)
                        .color(p.text_secondary),
                    container(text(warn_banner).size(12).color(banner_color))
                        .width(Length::Fill)
                        .padding([10, 14])
                        .style(theme::card_accent(p, banner_color)),
                    row![
                        space::horizontal(),
                        button(text(l.t("Hủy", "Cancel")).size(12.5).font(INTER_MEDIUM))
                            .padding([8, 16])
                            .style(theme::ghost_pill_btn(p))
                            .on_press(Message::CancelConfirm),
                        confirm_btn,
                    ]
                    .spacing(10),
                ]
                .spacing(14),
            )
            .max_width(520.0)
            .padding(22)
            .style(theme::modal_card_style(p)),
        );

        Some(opaque(
            mouse_area(
                container(card)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(theme::modal_backdrop_style(p)),
            )
            .on_press(Message::CancelConfirm),
        ))
    }

    fn view_busy_modal(&self, p: Palette) -> Element<'_, Message> {
        let l = self.lang;
        let busy_card = container(
            row![
                icons::brand_orb(28.0),
                column![
                    text(self.busy_label.clone())
                        .size(13.5)
                        .font(INTER_SEMIBOLD)
                        .color(p.text_primary),
                    text(l.t(
                        "Vui lòng đợi tác vụ hệ thống hoàn tất...",
                        "Please wait for filesystem operation to finish..."
                    ))
                    .size(11.5)
                    .color(p.text_secondary),
                ]
                .spacing(3),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .padding([18, 24])
        .style(theme::modal_card_style(p));

        opaque(
            container(busy_card)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::modal_backdrop_style(p)),
        )
    }

    fn view_toast(&self, p: Palette) -> Option<Element<'_, Message>> {
        let t_msg = self.toast.as_ref()?;
        let accent = if t_msg.is_error {
            p.muted_coral
        } else if t_msg.is_warning {
            p.warm_amber
        } else {
            p.mint_slate
        };
        let toast_pill = container(
            button(
                row![
                    icons::shield(14.0, accent),
                    text(t_msg.message.clone()).size(12).color(p.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 16])
            .style(theme::toast_btn_style(p, accent))
            .on_press(Message::DismissToast),
        )
        .max_width(520.0);

        Some(
            container(toast_pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .padding(22)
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

fn build_frameless_resize_handles<'a>(p: Palette) -> Element<'a, Message> {
    use iced::mouse::Interaction;
    use window::Direction;

    let t = 5.0;
    let c = 14.0;
    let grip_col = if p.is_dark {
        Color::from_rgba(1.0, 1.0, 1.0, 0.22)
    } else {
        Color::from_rgba(0.08, 0.15, 0.13, 0.28)
    };

    let left_edge = container(resize_edge(
        Direction::West,
        Interaction::ResizingHorizontally,
        Length::Fixed(t),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Start);

    let right_edge = container(resize_edge(
        Direction::East,
        Interaction::ResizingHorizontally,
        Length::Fixed(t),
        Length::Fill,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End);

    let top_row = row![
        resize_edge(
            Direction::NorthWest,
            Interaction::ResizingDiagonallyDown,
            Length::Fixed(c),
            Length::Fixed(c),
        ),
        resize_edge(
            Direction::North,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(t),
        ),
        resize_edge(
            Direction::NorthEast,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(6.0),
            Length::Fixed(6.0),
        ),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Start);

    let bottom_row = row![
        resize_edge(
            Direction::SouthWest,
            Interaction::ResizingDiagonallyUp,
            Length::Fixed(c),
            Length::Fixed(c),
        ),
        resize_edge(
            Direction::South,
            Interaction::ResizingVertically,
            Length::Fill,
            Length::Fixed(t),
        ),
        mouse_area(
            container(text("⌟").size(11).color(grip_col))
                .width(Length::Fixed(c))
                .height(Length::Fixed(c))
                .center_x(Length::Fixed(c))
                .center_y(Length::Fixed(c))
        )
        .interaction(Interaction::ResizingDiagonallyDown)
        .on_press(Message::ResizeWindow(Direction::SouthEast)),
    ]
    .width(Length::Fill)
    .align_y(Alignment::End);

    // Side edges underneath top/bottom rows so all 4 diagonal corners receive pointer priority.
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

/// Applies Windows 11 DWM rounded corners, dark/light immersive frame, Sage Slate border,
/// and installs an idempotent `WM_STYLECHANGING` subclass guard so Windows 11 never restores
/// a native `WS_CAPTION`/`WS_THICKFRAME` title bar on frameless resize or maximize transitions.
#[cfg(windows)]
pub(super) fn apply_windows11_dwm_chrome(window: &dyn window::Window, is_dark: bool) {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, STYLESTRUCT, WM_NCDESTROY, WM_STYLECHANGING, WS_BORDER, WS_CAPTION, WS_DLGFRAME,
        WS_THICKFRAME,
    };

    const FRAMELESS_GUARD_SUBCLASS_ID: usize = 0x4D43_4752;

    unsafe extern "system" fn frameless_style_guard_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> LRESULT {
        if msg == WM_STYLECHANGING && (wparam as i32) == GWL_STYLE && lparam != 0 {
            let ss = &mut *(lparam as *mut STYLESTRUCT);
            let forbidden = WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME;
            ss.styleNew &= !forbidden;
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(frameless_style_guard_proc), uid_subclass);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    if let Ok(handle) = window.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            let hwnd = win32.hwnd.get() as HWND;
            unsafe {
                let dark: i32 = i32::from(is_dark);
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    &dark as *const _ as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                let round: i32 = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    &round as *const _ as *const _,
                    std::mem::size_of::<i32>() as u32,
                );
                let border_bgr: u32 = if is_dark {
                    0x0030_3226 // Subtle dark Sage Slate (#263230 in 0x00BBGGRR)
                } else {
                    0x00D4_DDD9 // Subtle light Warm Porcelain Slate (#D9DDD4)
                };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_BORDER_COLOR as u32,
                    &border_bgr as *const _ as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
                // Idempotent: SetWindowSubclass replaces any existing entry with the same (proc, id).
                let _ = SetWindowSubclass(
                    hwnd,
                    Some(frameless_style_guard_proc),
                    FRAMELESS_GUARD_SUBCLASS_ID,
                    0,
                );
            }
        }
    }
}

#[cfg(not(windows))]
pub(super) fn apply_windows11_dwm_chrome(_window: &dyn window::Window, _is_dark: bool) {}
