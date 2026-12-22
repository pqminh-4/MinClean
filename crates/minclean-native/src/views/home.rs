use crate::app::{Message, MinCleanApp, NavTab};
use crate::i18n::{format_bytes, format_count};
use crate::icons;
use crate::theme::{
    self, bento_tile, cyan_graphic, cyan_text, violet_graphic, violet_text, DISPLAY_BOLD,
    INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::viz::{OverviewRing, OverviewSunburst};
use iced::widget::{button, canvas, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Color, Element, Length};
use minclean_core::cleaner::CleanerCategory;

/// Home Spatial Bento Command Deck (shown in the Disk Analyzer tab before a drive/folder scan is active).
pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();

    let mut win_bytes = 0u64;
    let mut gpu_bytes = 0u64;
    let mut browser_bytes = 0u64;
    let mut cleaner_files = 0u64;
    for target in &app.cleaner_targets {
        cleaner_files = cleaner_files.saturating_add(target.file_count);
        match target.category {
            CleanerCategory::Windows => win_bytes = win_bytes.saturating_add(target.size_bytes),
            CleanerCategory::GpuShader => gpu_bytes = gpu_bytes.saturating_add(target.size_bytes),
            CleanerCategory::AppBrowser => {
                browser_bytes = browser_bytes.saturating_add(target.size_bytes)
            }
        }
    }

    // H8 FIX: Only include genuinely cleanable dev caches (`!c.read_only_info`) in reclaimable totals!
    let dev_cache_bytes: u64 = app
        .dev_global_caches
        .iter()
        .filter(|c| !c.read_only_info)
        .map(|c| c.size_bytes)
        .sum();
    let dev_cache_files: u64 = app
        .dev_global_caches
        .iter()
        .filter(|c| !c.read_only_info)
        .map(|c| c.file_count)
        .sum();
    let total_reclaim = win_bytes
        .saturating_add(gpu_bytes)
        .saturating_add(browser_bytes)
        .saturating_add(dev_cache_bytes);
    let total_cache_files = cleaner_files.saturating_add(dev_cache_files);

    let primary_drive = app
        .drives
        .iter()
        .find(|d| d.is_system_drive)
        .or_else(|| app.drives.first());

    let primary_drive_title = primary_drive
        .map(|d| {
            format!(
                "{}\\ {}",
                d.letter,
                crate::app::format_media_label(d.media_type)
            )
        })
        .unwrap_or_else(|| l.t("Ổ đĩa hệ thống", "System Volume").to_string());

    let ring_max = dev_cache_bytes
        .max(win_bytes)
        .max(gpu_bytes)
        .max(browser_bytes)
        .max(1);
    let scale_ring = |b: u64| -> f32 {
        if b == 0 {
            0.0
        } else {
            (0.20 + 0.64 * (b as f64 / ring_max as f64) as f32).clamp(0.16, 0.84)
        }
    };

    let rings = if total_reclaim > 0 {
        vec![
            OverviewRing {
                fraction: scale_ring(dev_cache_bytes),
                start_turn: 0.03,
                color: t.accent_to,
            },
            OverviewRing {
                fraction: scale_ring(win_bytes),
                start_turn: 0.16,
                color: t.accent_from,
            },
            OverviewRing {
                fraction: scale_ring(gpu_bytes),
                start_turn: 0.52,
                color: cyan_graphic(t),
            },
            OverviewRing {
                fraction: scale_ring(browser_bytes),
                start_turn: 0.68,
                color: Color::from_rgb(0.176, 0.831, 0.749),
            },
        ]
    } else if let Some(d) = primary_drive {
        let used_f = (d.used_percent / 100.0).clamp(0.08, 0.94);
        vec![
            OverviewRing {
                fraction: used_f,
                start_turn: 0.0,
                color: t.accent_from,
            },
            OverviewRing {
                fraction: (1.0 - used_f).clamp(0.08, 0.92),
                start_turn: used_f + 0.03,
                color: t.accent_to,
            },
            OverviewRing {
                fraction: 0.48,
                start_turn: 0.25,
                color: cyan_graphic(t),
            },
        ]
    } else {
        vec![
            OverviewRing {
                fraction: 0.68,
                start_turn: 0.0,
                color: t.accent_from,
            },
            OverviewRing {
                fraction: 0.44,
                start_turn: 0.35,
                color: t.accent_to,
            },
        ]
    };

    let (center_val, center_lbl, center_meta) = if total_reclaim > 0 {
        (
            format_bytes(total_reclaim),
            l.t("CÓ THỂ DỌN", "RECLAIMABLE").to_string(),
            primary_drive.map(|d| {
                format!(
                    "{} {} {}",
                    l.t("Nhấn quét", "Click to scan"),
                    d.letter,
                    crate::app::format_media_label(d.media_type)
                )
            }),
        )
    } else if let Some(d) = primary_drive {
        (
            format_bytes(d.used_bytes),
            format!("{} {}", d.letter, l.t("ĐÃ DÙNG", "USED")),
            Some(format!(
                "{} {}",
                format_bytes(d.free_bytes),
                l.t("trống", "free")
            )),
        )
    } else {
        (
            "0 B".to_string(),
            l.t("SẴN SÀNG", "READY").to_string(),
            None,
        )
    };

    let sunburst_hero = canvas(OverviewSunburst {
        rings,
        center_value: center_val,
        center_label: center_lbl,
        center_meta,
        theme: t,
        on_press: primary_drive.map(|d| Message::StartScan(d.root_path.clone())),
    })
    .width(Length::Fill)
    .height(Length::Fill);

    // Bottom 3 Inset Bento Sub-Tiles inside the Left Focal Hero Card
    let hero_sub_tiles = row![
        button(
            column![
                text(l.t("Cache Dev", "Dev Caches"))
                    .size(11.0)
                    .font(INTER_MEDIUM)
                    .color(t.text_secondary),
                text(format_bytes(dev_cache_bytes))
                    .size(14.5)
                    .font(MONO_MEDIUM)
                    .color(t.ok_text),
            ]
            .spacing(4)
        )
        .width(Length::FillPortion(1))
        .padding([10, 12])
        .style(theme::bento_inset_btn_style(t, t.ok))
        .on_press(Message::OpenDevGlobalCaches),
        button(
            column![
                text(l.t("Tệp tạm Windows", "Windows Temp"))
                    .size(11.0)
                    .font(INTER_MEDIUM)
                    .color(t.text_secondary),
                text(format_bytes(win_bytes))
                    .size(14.5)
                    .font(MONO_MEDIUM)
                    .color(cyan_text(t)),
            ]
            .spacing(4)
        )
        .width(Length::FillPortion(1))
        .padding([10, 12])
        .style(theme::bento_inset_btn_style(t, cyan_graphic(t)))
        .on_press(Message::JumpQuickClean),
        button(
            column![
                text(l.t("Trình duyệt & GPU", "Browser & Shader"))
                    .size(11.0)
                    .font(INTER_MEDIUM)
                    .color(t.text_secondary),
                text(format_bytes(gpu_bytes.saturating_add(browser_bytes)))
                    .size(14.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text),
            ]
            .spacing(4)
        )
        .width(Length::FillPortion(1))
        .padding([10, 12])
        .style(theme::bento_inset_btn_style(t, t.accent_from))
        .on_press(Message::JumpQuickClean),
    ]
    .spacing(10);

    let left_hero = container(
        column![
            row![
                column![
                    text(l.t(
                        "PHÂN TÍCH Ổ ĐĨA 1 GIÂY NTFS $MFT",
                        "1-SECOND NTFS $MFT STORAGE INTELLIGENCE"
                    ))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                    text(format!(
                        "{} · {primary_drive_title}",
                        l.t("Sunburst 120-Vạch", "120-Tick Radial Sunburst")
                    ))
                    .size(15.5)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                ]
                .spacing(3),
                space::horizontal(),
                container(
                    text(if total_cache_files > 0 {
                        format!(
                            "{} {}",
                            format_count(total_cache_files),
                            l.t("tệp cache", "cache files")
                        )
                    } else if app.elevation.is_elevated {
                        l.t("Sẵn sàng MFT 1s", "MFT 1s Ready").to_string()
                    } else {
                        format!("{} {}", app.drives.len(), l.t("ổ đĩa", "drives"))
                    })
                    .size(10.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text)
                )
                .padding([4, 10])
                .style(theme::pill_badge_style(t, t.accent_from)),
            ]
            .align_y(Alignment::Center),
            container(sunburst_hero)
                .width(Length::Fill)
                .height(Length::Fill),
            hero_sub_tiles,
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .width(Length::FillPortion(11))
    .height(Length::Fill)
    .padding(18)
    .style(theme::bento_hero_style(t));

    // === RIGHT COLUMN ===
    let reclaim_kpi = button(
        column![
            text(l.t("CÓ THỂ GIẢI PHÓNG", "RECLAIMABLE NOW"))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
            text(format_bytes(total_reclaim))
                .size(24.0)
                .font(MONO_MEDIUM)
                .color(t.ok_text),
            text(if app.cleaner_scanning {
                l.t("Đang quét cache an toàn...", "Scanning safe caches...")
                    .to_string()
            } else {
                format!(
                    "{} {}",
                    format_count(total_cache_files),
                    l.t("tệp cache an toàn", "safe cache artifacts")
                )
            })
            .size(11.0)
            .color(t.text_secondary),
        ]
        .spacing(5),
    )
    .width(Length::FillPortion(1))
    .padding(15)
    .style(theme::drive_card_btn_style(t))
    .on_press(Message::JumpQuickClean);

    let drive_health_kpi: Element<'_, Message> = if let Some(d) = primary_drive {
        let free_pct = (100.0 - d.used_percent).clamp(0.0, 100.0);
        let fill_p = (free_pct.round() as u16).clamp(3, 100);
        let empty_p = 100u16.saturating_sub(fill_p).max(1);
        let bar_from = if free_pct < 12.0 {
            t.danger
        } else {
            t.accent_from
        };
        let bar_to = if free_pct < 12.0 { t.warn } else { t.accent_to };
        let health_bar = container(
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(5.5))
                    .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                space::horizontal().width(Length::FillPortion(empty_p)),
            ]
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fixed(5.5))
        .style(theme::progress_track_style(t));

        bento_tile(
            t,
            15,
            column![
                row![
                    text(l.t("SỨC KHỎE Ổ ĐĨA", "DRIVE HEALTH"))
                        .size(10.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_muted),
                    space::horizontal(),
                    text(format!("{} · {}", d.letter, format_bytes(d.free_bytes)))
                        .size(10.5)
                        .font(MONO_MEDIUM)
                        .color(t.accent_text),
                ]
                .align_y(Alignment::Center),
                row![
                    text(format!("{free_pct:.0}%"))
                        .size(24.0)
                        .font(MONO_MEDIUM)
                        .color(t.text_primary),
                    text(l.t("trống", "free"))
                        .size(12.5)
                        .font(INTER_MEDIUM)
                        .color(t.text_secondary),
                ]
                .spacing(7)
                .align_y(Alignment::End),
                health_bar,
            ]
            .spacing(6),
        )
    } else {
        bento_tile(
            t,
            15,
            column![
                text(l.t("SỨC KHỎE Ổ ĐĨA", "DRIVE HEALTH"))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                text(l.t("Đang quét...", "Probing..."))
                    .size(18.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_secondary),
            ]
            .spacing(5),
        )
    };

    let kpi_row = row![
        reclaim_kpi,
        container(drive_health_kpi).width(Length::FillPortion(1)),
    ]
    .spacing(12);

    let cat_max = dev_cache_bytes
        .max(win_bytes)
        .max(gpu_bytes)
        .max(browser_bytes)
        .max(1);

    let category_row_tile = |title: String,
                             bytes: u64,
                             bar_from: Color,
                             bar_to: Color,
                             val_col: Color,
                             msg: Message|
     -> Element<'_, Message> {
        let ratio = (bytes as f64 / cat_max as f64).clamp(0.0, 1.0) as f32;
        let fill_p = if bytes > 0 {
            ((ratio * 1000.0).round() as u16).max(24)
        } else {
            0
        };
        let empty_p = 1000u16.saturating_sub(fill_p).max(1);
        let bar = container(if fill_p > 0 {
            row![
                container(space::horizontal())
                    .width(Length::FillPortion(fill_p))
                    .height(Length::Fixed(5.0))
                    .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                space::horizontal().width(Length::FillPortion(empty_p)),
            ]
            .width(Length::Fill)
        } else {
            row![space::horizontal().width(Length::Fill)]
        })
        .width(Length::Fill)
        .height(Length::Fixed(5.0))
        .style(theme::progress_track_style(t));

        button(
            column![
                row![
                    text(title)
                        .size(12.0)
                        .font(INTER_SEMIBOLD)
                        .color(t.text_primary),
                    space::horizontal(),
                    text(format_bytes(bytes))
                        .size(12.0)
                        .font(MONO_MEDIUM)
                        .color(val_col),
                ]
                .align_y(Alignment::Center),
                bar,
            ]
            .spacing(7),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(theme::bento_inset_btn_style(t, bar_from))
        .on_press(msg)
        .into()
    };

    let mut mid_col = Column::new().spacing(8).push(
        row![
            text(l.t(
                "DANH MỤC DỌN DẸP (AN TOÀN RECYCLE)",
                "CLEANUP CATEGORIES (RECYCLE SAFE)"
            ))
            .size(10.0)
            .font(MONO_MEDIUM)
            .color(t.text_muted),
            space::horizontal(),
            button(
                row![
                    icons::dedup(11.5, violet_text(t)),
                    text(l.t("Radar Trùng Lặp", "Duplicate Radar"))
                        .size(10.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            )
            .padding([3, 9])
            .style(theme::accent_soft_btn(t, violet_graphic(t), violet_text(t)))
            .on_press(Message::SetTab(NavTab::Dedup)),
        ]
        .align_y(Alignment::Center),
    );

    mid_col = mid_col
        .push(category_row_tile(
            l.t(
                "Cache Gói Lập trình (Rust / Cargo, Node, Pip...)",
                "Dev Hygiene (Rust / Cargo & Node Global Caches)",
            )
            .to_string(),
            dev_cache_bytes,
            t.accent_from,
            t.accent_to,
            t.ok_text,
            Message::OpenDevGlobalCaches,
        ))
        .push(category_row_tile(
            l.t(
                "Tệp tạm Windows & Bộ nhớ đệm Cập nhật",
                "Windows Temp & Update Cache",
            )
            .to_string(),
            win_bytes,
            t.accent_from,
            cyan_graphic(t),
            cyan_text(t),
            Message::JumpQuickClean,
        ))
        .push(category_row_tile(
            l.t(
                "Bộ nhớ đệm GPU DirectX / NVIDIA / AMD",
                "GPU DirectX / NVIDIA / AMD Shaders",
            )
            .to_string(),
            gpu_bytes,
            cyan_graphic(t),
            t.accent_to,
            t.accent_text,
            Message::JumpQuickClean,
        ))
        .push(category_row_tile(
            l.t(
                "Bộ nhớ đệm Trình duyệt (Chrome / Edge / Brave)",
                "Chromium & Edge Browser Caches",
            )
            .to_string(),
            browser_bytes,
            t.accent_from,
            t.accent_to,
            t.accent_text,
            Message::JumpQuickClean,
        ));

    // 1-Click Storage Volumes Strip
    mid_col = mid_col.push(
        row![
            text(l.t(
                "QUÉT PHÂN VÙNG 1 GIÂY ($MFT)",
                "1-SECOND STORAGE VOLUMES ($MFT)"
            ))
            .size(10.0)
            .font(MONO_MEDIUM)
            .color(t.text_muted),
            space::horizontal(),
            button(
                row![
                    icons::folder(12.0, t.accent_text),
                    text(l.t("Chọn thư mục...", "Custom Folder..."))
                        .size(10.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            )
            .padding([3, 9])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::PickScanFolder),
        ]
        .padding([6, 0])
        .align_y(Alignment::Center),
    );

    if app.drives_loading && app.drives.is_empty() {
        mid_col = mid_col.push(
            text(l.t(
                "Đang nhận diện các phân vùng ổ đĩa...",
                "Detecting storage volumes...",
            ))
            .size(12.0)
            .color(t.text_muted),
        );
    } else {
        for chunk in app.drives.chunks(2) {
            let mut r = row![].spacing(8);
            for d in chunk {
                let pct = d.used_percent.clamp(0.0, 100.0);
                let fill_p = (pct as u16).max(3);
                let empty_p = 100u16.saturating_sub(fill_p).max(1);
                let bar_from = if pct > 88.0 { t.danger } else { t.accent_from };
                let bar_to = if pct > 88.0 { t.warn } else { cyan_graphic(t) };
                let pct_txt_col = if pct > 88.0 {
                    t.danger_text
                } else {
                    t.accent_text
                };
                let fallback_disk = l.t("Ổ đĩa cục bộ", "Local Disk");
                let vol_card = button(
                    column![
                        row![
                            icons::drive(14.0, cyan_graphic(t)),
                            text(format!(
                                "{} {}",
                                d.letter,
                                if d.label.is_empty() {
                                    fallback_disk
                                } else {
                                    &d.label
                                }
                            ))
                            .size(12.0)
                            .font(INTER_SEMIBOLD)
                            .color(t.text_primary),
                            space::horizontal(),
                            text(format!("{pct:.0}%"))
                                .size(11.0)
                                .font(MONO_MEDIUM)
                                .color(pct_txt_col),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        container(
                            row![
                                container(space::horizontal())
                                    .width(Length::FillPortion(fill_p))
                                    .height(Length::Fixed(4.0))
                                    .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                                space::horizontal().width(Length::FillPortion(empty_p)),
                            ]
                            .width(Length::Fill)
                        )
                        .width(Length::Fill)
                        .height(Length::Fixed(4.0))
                        .style(theme::progress_track_style(t)),
                        row![
                            text(format!(
                                "{} · {}",
                                d.file_system,
                                crate::app::format_media_label(d.media_type)
                            ))
                            .size(10.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                            space::horizontal(),
                            text(format!(
                                "{} {}",
                                format_bytes(d.free_bytes),
                                l.t("trống", "free")
                            ))
                            .size(10.5)
                            .font(MONO_MEDIUM)
                            .color(t.ok_text),
                        ],
                    ]
                    .spacing(6),
                )
                .width(Length::FillPortion(1))
                .padding([10, 12])
                .style(theme::bento_inset_btn_style(t, t.accent_from))
                .on_press(Message::StartScan(d.root_path.clone()));

                r = r.push(vol_card);
            }
            mid_col = mid_col.push(r);
        }
    }

    let categories_card = container(
        scrollable(mid_col.padding([0, 4]))
            .height(Length::Fill)
            .style(theme::scrollable_style(t)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .style(theme::card_style(t));

    // Bottom Modular Safety Kernel + Smart Clean Action Bento Card
    let mut action_btns = row![].spacing(8).align_y(Alignment::Center);
    if let Some(d) = primary_drive {
        action_btns = action_btns.push(
            button(
                row![
                    icons::zap(13.0, t.accent_text),
                    text(format!("{} {}", l.t("Quét", "Scan"), d.letter))
                        .size(11.5)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([9, 13])
            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
            .on_press(Message::StartScan(d.root_path.clone())),
        );
    }
    action_btns = action_btns.push(
        button(
            row![
                icons::sparkles(14.5, t.text_on_accent),
                text(if total_reclaim > 0 {
                    format!(
                        "{} {}",
                        l.t("Dọn Thông Minh", "Smart Clean"),
                        format_bytes(total_reclaim)
                    )
                } else {
                    l.t("Mở Dọn Rác", "Smart Clean").to_string()
                })
                .size(12.0)
                .font(INTER_BOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([9, 18])
        .style(theme::cta_btn(t))
        .on_press(Message::JumpQuickClean),
    );

    let safety_cta_card = container(
        row![
            column![
                row![
                    icons::shield(14.0, t.ok_text),
                    text(l.t(
                        "Lõi Bảo vệ Safety Kernel đang bật",
                        "Immutable Safety Kernel Active"
                    ))
                    .size(12.5)
                    .font(INTER_SEMIBOLD)
                    .color(t.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(l.t(
                    "System32, repo Git & tài liệu cá nhân được bảo vệ tuyệt đối",
                    "System32, Git repos & user docs strictly whitelisted"
                ))
                .size(10.5)
                .color(t.text_secondary),
            ]
            .spacing(3)
            .width(Length::Fill),
            action_btns,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(theme::bento_safety_card_style(t));

    let right_stack = column![kpi_row, categories_card, safety_cta_card]
        .spacing(12)
        .width(Length::FillPortion(10))
        .height(Length::Fill);

    row![left_hero, right_stack]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
