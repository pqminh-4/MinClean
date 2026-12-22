use crate::app::{Message, MinCleanApp};
use crate::i18n::{format_bytes, format_count};
use crate::icons;
use crate::theme::{
    self, bento_tile, cyan_graphic, cyan_text, violet_text, DISPLAY_BOLD, INTER_BOLD, INTER_MEDIUM,
    INTER_SEMIBOLD, MONO_MEDIUM,
};
use crate::viz::{OverviewRing, OverviewSunburst};
use iced::widget::{button, canvas, column, container, row, scrollable, space, text, Column};
use iced::{Alignment, Color, Element, Length, Padding};
use minclean_core::cleaner::{CleanerCategory, SafetyLevel};

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let t = app.current_theme();
    let check_ink = if t.is_dark {
        Color::from_rgb(0.02, 0.05, 0.08)
    } else {
        Color::WHITE
    };

    let mut win_bytes = 0u64;
    let mut gpu_bytes = 0u64;
    let mut browser_bytes = 0u64;
    let mut total_files = 0u64;
    let mut max_item_bytes = 1u64;

    for target in &app.cleaner_targets {
        total_files = total_files.saturating_add(target.file_count);
        max_item_bytes = max_item_bytes.max(target.size_bytes);
        match target.category {
            CleanerCategory::Windows => win_bytes = win_bytes.saturating_add(target.size_bytes),
            CleanerCategory::GpuShader => gpu_bytes = gpu_bytes.saturating_add(target.size_bytes),
            CleanerCategory::AppBrowser => {
                browser_bytes = browser_bytes.saturating_add(target.size_bytes)
            }
        }
    }

    // H8 FIX: Only include genuinely cleanable dev caches (`!c.read_only_info`)
    let dev_cache_bytes: u64 = app
        .dev_global_caches
        .iter()
        .filter(|c| !c.read_only_info)
        .map(|c| c.size_bytes)
        .sum();
    let total_reclaim = win_bytes
        .saturating_add(gpu_bytes)
        .saturating_add(browser_bytes);
    let selectable_count = app
        .cleaner_targets
        .iter()
        .filter(|x| x.size_bytes > 0 && !x.access_denied)
        .count();
    let selected_bytes: u64 = app
        .cleaner_targets
        .iter()
        .filter(|x| app.cleaner_selected.contains(&x.id) && x.size_bytes > 0 && !x.access_denied)
        .map(|x| x.size_bytes)
        .sum();
    let selected_count = app
        .cleaner_targets
        .iter()
        .filter(|x| app.cleaner_selected.contains(&x.id) && x.size_bytes > 0 && !x.access_denied)
        .count();
    let all_selected = selectable_count > 0 && selected_count == selectable_count;

    let primary_drive = app
        .drives
        .iter()
        .find(|d| d.is_system_drive)
        .or_else(|| app.drives.first());

    // === LEFT FOCAL BENTO HERO CARD ===
    let ring_max = win_bytes
        .max(gpu_bytes)
        .max(browser_bytes)
        .max(dev_cache_bytes)
        .max(1);
    let scale_ring = |b: u64| -> f32 {
        if b == 0 {
            0.0
        } else {
            (0.20 + 0.64 * (b as f64 / ring_max as f64) as f32).clamp(0.16, 0.84)
        }
    };

    let rings = vec![
        OverviewRing {
            fraction: scale_ring(dev_cache_bytes),
            start_turn: 0.04,
            color: t.accent_to,
        },
        OverviewRing {
            fraction: scale_ring(win_bytes),
            start_turn: 0.14,
            color: t.accent_from,
        },
        OverviewRing {
            fraction: scale_ring(gpu_bytes),
            start_turn: 0.56,
            color: cyan_graphic(t),
        },
        OverviewRing {
            fraction: scale_ring(browser_bytes),
            start_turn: 0.72,
            color: Color::from_rgb(0.176, 0.831, 0.749),
        },
    ];

    let hero_readout_bytes = if selected_bytes > 0 {
        selected_bytes
    } else {
        total_reclaim
    };
    let hero_label = if app.cleaner_scanning {
        l.t("ĐANG QUÉT", "SCANNING").to_string()
    } else if selected_count > 0 {
        l.t("ĐÃ CHỌN DỌN", "SELECTED").to_string()
    } else {
        l.t("CÓ THỂ DỌN", "RECLAIMABLE").to_string()
    };
    let hero_meta = if selected_count > 0 {
        Some(format!(
            "{} {} · {}",
            selected_count,
            l.t("nhóm", "groups"),
            if app.cleaner_permanent {
                l.t("Vĩnh viễn", "Permanent")
            } else {
                "Recycle Bin"
            }
        ))
    } else {
        Some(format!(
            "{} {}",
            format_count(total_files),
            l.t("tệp cache", "cache files")
        ))
    };

    let sunburst_canvas = canvas(OverviewSunburst::<Message> {
        rings,
        center_value: format_bytes(hero_readout_bytes),
        center_label: hero_label,
        center_meta: hero_meta,
        theme: t,
        on_press: None,
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let sub_tiles = row![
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
        container(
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
        .style(theme::bento_inset_tile_style(t)),
        container(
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
        .style(theme::bento_inset_tile_style(t)),
    ]
    .spacing(10);

    let mut hero_actions = row![button(
        row![
            icons::refresh(13.0, t.accent_text),
            text(if app.cleaner_scanning {
                l.t("Đang quét...", "Scanning...")
            } else {
                l.t("Quét lại", "Rescan")
            })
            .size(11.5)
            .font(INTER_MEDIUM),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
    )
    .padding([7, 13])
    .style(theme::ghost_pill_btn(t))
    .on_press_maybe((!app.cleaner_scanning).then_some(Message::ScanSystemJunk)),]
    .spacing(8)
    .align_y(Alignment::Center);

    if selectable_count > 0 {
        hero_actions = hero_actions.push(
            button(
                text(if all_selected {
                    l.t("Bỏ chọn tất cả", "Deselect All")
                } else {
                    l.t("Chọn tất cả", "Select All")
                })
                .size(11.5)
                .font(INTER_MEDIUM),
            )
            .padding([7, 13])
            .style(theme::ghost_pill_btn(t))
            .on_press(Message::ToggleSelectAllCleaner),
        );
    }
    if selected_count > 0 {
        hero_actions = hero_actions.push(space::horizontal()).push(
            button(
                text(l.t("Xem trước Dry-Run", "Dry-Run Preview"))
                    .size(11.5)
                    .font(INTER_SEMIBOLD),
            )
            .padding([7, 13])
            .style(theme::accent_soft_btn(t, t.accent_from, t.accent_text))
            .on_press(Message::PreviewCleanSystem),
        );
    }

    let left_hero = container(
        column![
            row![
                column![
                    text(l.t(
                        "DỌN RÁC HỆ THỐNG, GPU & TRÌNH DUYỆT",
                        "SYSTEM, GPU & BROWSER CLEANER"
                    ))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                    text(l.t(
                        "Sunburst 120-Vạch · Dọn Thông Minh",
                        "120-Tick Radial Sunburst · Smart Clean"
                    ))
                    .size(15.5)
                    .font(DISPLAY_BOLD)
                    .color(t.text_primary),
                ]
                .spacing(3),
                space::horizontal(),
                container(
                    text(format!(
                        "{} {}",
                        format_count(total_files),
                        l.t("tệp", "files")
                    ))
                    .size(10.5)
                    .font(MONO_MEDIUM)
                    .color(t.accent_text)
                )
                .padding([4, 10])
                .style(theme::pill_badge_style(t, t.accent_from)),
            ]
            .align_y(Alignment::Center),
            container(sunburst_canvas)
                .width(Length::Fill)
                .height(Length::Fill),
            sub_tiles,
            hero_actions,
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .width(Length::FillPortion(11))
    .height(Length::Fill)
    .padding(18)
    .style(theme::bento_hero_style(t));

    // === RIGHT COLUMN ===
    let reclaim_kpi = bento_tile(
        t,
        15,
        column![
            text(l.t("CÓ THỂ GIẢI PHÓNG", "RECLAIMABLE NOW"))
                .size(10.0)
                .font(MONO_MEDIUM)
                .color(t.text_muted),
            text(format_bytes(total_reclaim))
                .size(24.0)
                .font(MONO_MEDIUM)
                .color(t.ok_text),
            text(format!(
                "{} {}",
                format_count(total_files),
                l.t("tệp cache an toàn", "safe cache artifacts")
            ))
            .size(11.0)
            .color(t.text_secondary),
        ]
        .spacing(5),
    );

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
                    text(format!("{} {}", d.letter, format_bytes(d.free_bytes)))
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
        // P1 FIX: Do not show "Safe & recoverable" when Permanent mode is ON
        bento_tile(
            t,
            15,
            column![
                text(l.t("CHẾ ĐỘ XÓA", "CLEANUP MODE"))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(t.text_muted),
                text(if app.cleaner_permanent {
                    l.t("Vĩnh viễn", "Permanent")
                } else {
                    "Recycle Bin"
                })
                .size(20.0)
                .font(MONO_MEDIUM)
                .color(if app.cleaner_permanent {
                    t.danger_text
                } else {
                    t.ok_text
                }),
                text(if app.cleaner_permanent {
                    l.t("Xóa trực tiếp không qua Thùng rác", "Bypasses Recycle Bin")
                } else {
                    l.t("An toàn có thể khôi phục", "Safe & recoverable")
                })
                .size(11.0)
                .color(t.text_secondary),
            ]
            .spacing(5),
        )
    };

    let kpi_row = row![
        container(reclaim_kpi).width(Length::FillPortion(1)),
        container(drive_health_kpi).width(Length::FillPortion(1)),
    ]
    .spacing(12);

    let categories_header = row![
        text(if app.cleaner_permanent {
            l.t(
                "DANH MỤC DỌN DẸP (XÓA VĨNH VIỄN)",
                "CLEANUP CATEGORIES (PERMANENT)",
            )
        } else {
            l.t(
                "DANH MỤC DỌN DẸP (AN TOÀN RECYCLE)",
                "CLEANUP CATEGORIES (RECYCLE SAFE)",
            )
        })
        .size(10.5)
        .font(MONO_MEDIUM)
        .color(t.text_secondary),
        space::horizontal(),
        button(
            row![
                icons::shield(
                    11.5,
                    if app.cleaner_permanent {
                        t.danger_text
                    } else {
                        t.ok_text
                    }
                ),
                text(if app.cleaner_permanent {
                    l.t("Đổi sang Recycle Bin", "Switch to Recycle Bin")
                } else {
                    l.t(
                        "Recycle Bin · Bật Xóa vĩnh viễn",
                        "Recycle Safe · Permanent",
                    )
                })
                .size(10.5)
                .font(INTER_MEDIUM),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
        )
        .padding([4, 10])
        .style(theme::ghost_pill_btn(t))
        .on_press(Message::ToggleCleanerPermanent),
    ]
    .align_y(Alignment::Center);

    let categories_body: Element<'_, Message> = if app.cleaner_targets.is_empty() {
        container(
            column![
                icons::sparkles(36.0, t.ok),
                text(if app.cleaner_scanning {
                    l.t(
                        "Đang quét cache Windows, GPU Shader & các trình duyệt...",
                        "Scanning Windows, GPU Shader & browser caches...",
                    )
                } else {
                    l.t(
                        "Nhấn \"Quét lại\" để kiểm tra cache Windows & GPU Shader",
                        "Click \"Rescan\" to inspect Windows & GPU Shader caches",
                    )
                })
                .size(12.5)
                .color(t.text_secondary),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    } else {
        let mut sections = Column::new().spacing(14);
        for (cat, label_vi, label_en, heading_col, bar_from, bar_to) in [
            (
                CleanerCategory::Windows,
                "HỆ THỐNG WINDOWS",
                "WINDOWS SYSTEM",
                cyan_text(t),
                t.accent_from,
                cyan_graphic(t),
            ),
            (
                CleanerCategory::GpuShader,
                "BỘ NHỚ ĐỆM GPU SHADER",
                "GPU SHADER CACHES",
                t.ok_text,
                t.accent_from,
                t.accent_to,
            ),
            (
                CleanerCategory::AppBrowser,
                "TRÌNH DUYỆT & ỨNG DỤNG DEV",
                "BROWSERS & DEV APPS",
                violet_text(t),
                cyan_graphic(t),
                t.accent_to,
            ),
        ] {
            let group: Vec<_> = app
                .cleaner_targets
                .iter()
                .filter(|x| x.category == cat)
                .collect();
            if group.is_empty() {
                continue;
            }
            let mut sec_col = Column::new().spacing(7).push(
                text(l.t(label_vi, label_en))
                    .size(10.0)
                    .font(MONO_MEDIUM)
                    .color(heading_col),
            );
            for item in group {
                let checked = app.cleaner_selected.contains(&item.id)
                    && item.size_bytes > 0
                    && !item.access_denied;
                let expanded = app.cleaner_expanded.contains(&item.id);
                let check_box = container(if checked {
                    Element::from(icons::check(11.0, check_ink))
                } else {
                    space::horizontal().into()
                })
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .center_x(Length::Fixed(16.0))
                .center_y(Length::Fixed(16.0))
                .style(theme::checkbox_style(t, checked, t.ok));

                let name = match l {
                    crate::i18n::Lang::Vi => &item.name_vi,
                    crate::i18n::Lang::En => &item.name_en,
                };
                let desc = match l {
                    crate::i18n::Lang::Vi => &item.description_vi,
                    crate::i18n::Lang::En => &item.description_en,
                };

                let mut badges = row![text(name.clone())
                    .size(12.5)
                    .font(INTER_SEMIBOLD)
                    .color(t.text_primary)]
                .spacing(6)
                .align_y(Alignment::Center);

                if item.requires_admin {
                    badges = badges.push(
                        container(text("ADMIN").size(9.0).font(MONO_MEDIUM).color(t.warn_text))
                            .padding([1, 5])
                            .style(theme::pill_badge_style(t, t.warn)),
                    );
                }
                if item.safety == SafetyLevel::Caution {
                    badges = badges.push(
                        container(
                            text(l.t("CẨN TRỌNG", "CAUTION"))
                                .size(9.0)
                                .font(MONO_MEDIUM)
                                .color(t.danger_text),
                        )
                        .padding([1, 5])
                        .style(theme::pill_badge_style(t, t.danger)),
                    );
                }

                let size_el: Element<'_, Message> = if item.access_denied {
                    text(l.t("Cần Admin", "Needs Admin"))
                        .size(11.5)
                        .font(INTER_SEMIBOLD)
                        .color(t.warn_text)
                        .into()
                } else {
                    text(format_bytes(item.size_bytes))
                        .size(12.5)
                        .font(MONO_MEDIUM)
                        .color(if item.size_bytes > 0 {
                            heading_col
                        } else {
                            t.text_muted
                        })
                        .into()
                };

                let ratio = (item.size_bytes as f64 / max_item_bytes as f64).clamp(0.0, 1.0) as f32;
                let fill_p = if item.size_bytes > 0 {
                    ((ratio * 1000.0).round() as u16).max(18)
                } else {
                    0
                };
                let empty_p = 1000u16.saturating_sub(fill_p).max(1);
                let progress_bar = container(if fill_p > 0 {
                    row![
                        container(space::horizontal())
                            .width(Length::FillPortion(fill_p))
                            .height(Length::Fixed(4.5))
                            .style(theme::bento_progress_fill_style(bar_from, bar_to)),
                        space::horizontal().width(Length::FillPortion(empty_p)),
                    ]
                    .width(Length::Fill)
                } else {
                    row![space::horizontal().width(Length::Fill)]
                })
                .width(Length::Fill)
                .height(Length::Fixed(4.5))
                .style(theme::progress_track_style(t));

                let select_btn = button(
                    column![
                        row![check_box, badges, space::horizontal(), size_el]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        progress_bar,
                        row![
                            text(desc.clone())
                                .size(10.5)
                                .color(t.text_secondary)
                                .width(Length::Fill),
                            text(format!(
                                "{} {}",
                                format_count(item.file_count),
                                l.t("tệp", "files")
                            ))
                            .size(10.0)
                            .font(MONO_MEDIUM)
                            .color(t.text_muted),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding([10, 12])
                .style(move |_, _| button::Style {
                    background: None,
                    text_color: t.text_primary,
                    ..Default::default()
                })
                .on_press_maybe(
                    (item.size_bytes > 0 && !item.access_denied)
                        .then(|| Message::ToggleCleanerTarget(item.id.clone())),
                );

                let trailing_action: Element<'_, Message> = if item.access_denied {
                    button(text(l.t("Admin", "Elevate")).size(10.5).font(INTER_MEDIUM))
                        .padding([5, 9])
                        .style(theme::accent_soft_btn(t, t.warn, t.warn_text))
                        .on_press(Message::TriggerElevate)
                        .into()
                } else if item.paths.len() > 1 {
                    button(
                        text(format!(
                            "{} {}",
                            item.paths.len(),
                            if expanded { "▴" } else { "▾" }
                        ))
                        .size(10.5)
                        .font(MONO_MEDIUM),
                    )
                    .padding([5, 8])
                    .style(theme::ghost_pill_btn(t))
                    .on_press(Message::ToggleCleanerExpand(item.id.clone()))
                    .into()
                } else if let Some(first_path) = item.paths.first() {
                    button(icons::external(13.0, t.text_secondary))
                        .padding(6)
                        .style(theme::icon_action_btn(t, false))
                        .on_press(Message::OpenInExplorer(first_path.clone()))
                        .into()
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                };

                let mut card_inner = Column::new().push(
                    row![select_btn, trailing_action]
                        .spacing(4)
                        .padding(Padding {
                            top: 0.0,
                            right: 8.0,
                            bottom: 0.0,
                            left: 0.0,
                        })
                        .align_y(Alignment::Center),
                );

                // P3: Expandable multi-path list so user can inspect/open every folder in a target!
                if expanded && item.paths.len() > 1 {
                    let mut paths_col = Column::new().spacing(4).padding(Padding {
                        top: 0.0,
                        right: 12.0,
                        bottom: 10.0,
                        left: 36.0,
                    });
                    for p in &item.paths {
                        paths_col = paths_col.push(
                            row![
                                text(p.clone())
                                    .size(10.0)
                                    .font(MONO_MEDIUM)
                                    .color(t.text_muted)
                                    .width(Length::Fill),
                                button(icons::external(11.5, t.text_secondary))
                                    .padding(4)
                                    .style(theme::icon_action_btn(t, false))
                                    .on_press(Message::OpenInExplorer(p.clone())),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        );
                    }
                    card_inner = card_inner.push(paths_col);
                }

                let card = container(card_inner)
                    .width(Length::Fill)
                    .style(theme::selectable_card_style(t, checked, t.ok));

                sec_col = sec_col.push(card);
            }
            sections = sections.push(sec_col);
        }

        sections = sections.push(
            container(
                row![
                    icons::sparkles(13.0, t.accent_text),
                    text(l.t(
                        "Dọn GPU Shader Cache hoàn toàn an toàn; game có thể biên dịch lại shader nhẹ ở lần mở đầu tiên.",
                        "Clearing GPU shader caches is safe; games may briefly recompile shaders on next launch."
                    ))
                    .size(11.0)
                    .color(t.text_secondary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(theme::bento_inset_tile_style(t)),
        );

        scrollable(sections.padding([0, 4]))
            .height(Length::Fill)
            .style(theme::scrollable_style(t))
            .into()
    };

    let categories_card = container(
        column![categories_header, categories_body]
            .spacing(10)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .style(theme::card_style(t));

    // Bottom CTA Card
    let clean_cta: Element<'_, Message> = if selected_count > 0 {
        let label = format!(
            "{} {}",
            l.t("Dọn Thông Minh", "Smart Clean"),
            format_bytes(selected_bytes)
        );
        button(
            row![
                icons::sparkles(
                    14.5,
                    if app.cleaner_permanent {
                        Color::WHITE
                    } else {
                        t.text_on_accent
                    }
                ),
                text(label).size(12.5).font(INTER_BOLD),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([10, 20])
        .style(move |th, st| {
            if app.cleaner_permanent {
                theme::danger_cta_btn(t)(th, st)
            } else {
                theme::cta_btn(t)(th, st)
            }
        })
        .on_press(Message::RequestCleanSystem)
        .into()
    } else {
        button(
            row![
                icons::refresh(13.5, t.text_on_accent),
                text(l.t("Quét rác ngay", "Scan Now"))
                    .size(12.5)
                    .font(INTER_BOLD),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding([10, 20])
        .style(theme::cta_btn(t))
        .on_press_maybe((!app.cleaner_scanning).then_some(Message::ScanSystemJunk))
        .into()
    };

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
            clean_cta,
        ]
        .spacing(12)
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
