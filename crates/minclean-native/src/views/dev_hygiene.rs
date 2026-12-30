use crate::app::{DevSubTab, Message, MinCleanApp, DEV_SEARCH_ID};
use crate::i18n::{days_since, format_bytes, format_count};
use crate::icons;
use crate::theme::{self, INTER_BOLD, INTER_MEDIUM, INTER_SEMIBOLD, MONO_MEDIUM};
use iced::border;
use iced::widget::{
    button, column, container, row, scrollable, space, text, text_input, Column, Id,
};
use iced::{Alignment, Background, Border, Color, Element, Length};
use minclean_core::cleaner::GlobalDevCacheDto;
use std::collections::BTreeSet;

/// Returns a safe, official 1-click CLI cleanup command for read-only or managed global dev caches.
fn recommended_cli_for_cache(c: &GlobalDevCacheDto) -> Option<String> {
    match c.id.as_str() {
        "cache_pnpm" | "info_pnpm" => Some("pnpm store prune".to_string()),
        "info_ollama" => Some("ollama list; ollama rm <model>".to_string()),
        "info_docker_wsl" => Some("docker system prune".to_string()),
        "cache_huggingface" => Some("hf cache scan".to_string()),
        "cache_npm" => Some("npm cache clean --force".to_string()),
        "cache_yarn" => Some("yarn cache clean".to_string()),
        "cache_bun" => Some("bun pm cache rm".to_string()),
        "cache_cargo_reg" | "cache_cargo_src" | "cache_cargo_git" => {
            Some("cargo clean".to_string())
        }
        "cache_pip" => Some("pip cache purge".to_string()),
        "cache_uv" => Some("uv cache clean".to_string()),
        "cache_nuget" => Some("dotnet nuget locals all --clear".to_string()),
        "cache_go" => Some("go clean -cache".to_string()),
        "cache_gomod" => Some("go clean -modcache".to_string()),
        _ => {
            // Fallback: extract inline backtick command from note if present
            let note = &c.note_en;
            let start = note.find('`')?;
            let rest = &note[start + 1..];
            let end = rest.find('`')?;
            Some(rest[..end].to_string())
        }
    }
}

pub fn view(app: &MinCleanApp) -> Element<'_, Message> {
    let l = app.lang;
    let p = app.palette();

    let mut action_row = row![].spacing(8).align_y(Alignment::Center);
    if app.arena.is_some() {
        action_row = action_row.push(
            button(
                row![
                    icons::zap(14.0, p.sage_jade),
                    text(l.t("Quét tức thì từ MFT", "Instant Scan from MFT"))
                        .size(12)
                        .font(INTER_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::accent_soft_btn(p, p.sage_jade))
            .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(true))),
        );
    }
    action_row = action_row.push(
        button(
            row![
                icons::refresh(14.0, p.warm_amber),
                text(if app.dev_scanning {
                    l.t("Đang quét...", "Scanning...")
                } else {
                    l.t("Quét dự án Dev", "Scan Dev Projects")
                })
                .size(12)
                .font(INTER_MEDIUM),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::ghost_pill_btn(p))
        .on_press_maybe((!app.dev_scanning).then_some(Message::ScanDevProjects(false))),
    );

    let header = row![
        column![
            text(l.t("Dọn Dự án Lập trình (Dev Hygiene)", "Developer Hygiene"))
                .size(18)
                .font(INTER_BOLD)
                .color(p.text_primary),
            text(l.t(
                "Xác thực Manifest cho node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & Global Caches",
                "Manifest-verified detection for node_modules, target/, .next, .venv, .mypy_cache, bin/obj, Flutter, CMake & global caches"
            ))
            .size(12.5)
            .color(p.text_secondary),
        ]
        .spacing(4)
        .width(Length::Fill),
        space::horizontal(),
        action_row,
    ]
    .align_y(Alignment::Center);

    let mut roots_row = row![text(l.t("Thư mục mã nguồn:", "Workspaces:"))
        .size(12)
        .color(p.text_secondary),]
    .spacing(8)
    .align_y(Alignment::Center);

    for r in &app.dev_roots {
        roots_row = roots_row.push(
            container(
                row![
                    text(r.clone())
                        .size(11.5)
                        .font(MONO_MEDIUM)
                        .color(p.text_primary),
                    button(text("×").size(12).color(p.text_muted))
                        .padding([0, 4])
                        .style(theme::win_control_btn(p, true))
                        .on_press(Message::RemoveDevRoot(r.clone())),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(theme::card_style(p)),
        );
    }

    let roots_bar = container(
        row![
            scrollable(roots_row)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(3).scroller_width(3),
                ))
                .width(Length::Fill)
                .style(theme::scrollable_style(p)),
            button(
                row![
                    icons::folder(13.0, p.warm_amber),
                    text(l.t("+ Thêm thư mục", "+ Add Folder"))
                        .size(11.5)
                        .font(INTER_MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::accent_soft_btn(p, p.warm_amber))
            .on_press(Message::PickDevRoot),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(theme::card_style(p));

    let filtered_artifacts: Vec<_> = app
        .dev_artifacts
        .iter()
        .filter(|a| app.dev_artifact_matches_filters(a))
        .collect();
    let filtered_caches: Vec<_> = app
        .dev_global_caches
        .iter()
        .filter(|c| app.dev_cache_matches_filters(c))
        .collect();

    let mut subbar = row![
        button(
            text(format!(
                "{} ({})",
                l.t("Thư mục Build Dự án", "Project Artifacts"),
                filtered_artifacts.len()
            ))
            .size(12)
            .font(INTER_MEDIUM)
        )
        .padding([7, 14])
        .style(theme::drive_pill_btn(
            p,
            app.dev_subtab == DevSubTab::Projects
        ))
        .on_press(Message::SetDevSubTab(DevSubTab::Projects)),
        button(
            text(format!(
                "{} ({})",
                l.t("Bộ đệm gói toàn cục", "Global Package Caches"),
                filtered_caches.len()
            ))
            .size(12)
            .font(INTER_MEDIUM)
        )
        .padding([7, 14])
        .style(theme::drive_pill_btn(
            p,
            app.dev_subtab == DevSubTab::GlobalCaches
        ))
        .on_press(Message::SetDevSubTab(DevSubTab::GlobalCaches)),
        space::horizontal(),
        button(
            text(if app.dev_permanent {
                l.t("Chế độ: Xóa vĩnh viễn", "Mode: Permanent")
            } else {
                l.t("Chế độ: Recycle Bin", "Mode: Recycle Bin")
            })
            .size(11)
            .font(INTER_MEDIUM)
            .color(if app.dev_permanent {
                p.muted_coral
            } else {
                p.mint_slate
            }),
        )
        .padding([5, 10])
        .style(theme::ghost_pill_btn(p))
        .on_press(Message::ToggleDevPermanent),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if app.dev_subtab == DevSubTab::Projects {
        for (days, vi, en) in [
            (0u64, "Tất cả", "All"),
            (7, "> 7 ngày", "> 7d"),
            (14, "> 14 ngày", "> 14d"),
            (30, "> 30 ngày", "> 30d"),
        ] {
            subbar = subbar.push(
                button(text(l.t(vi, en)).size(11.5).font(INTER_MEDIUM))
                    .padding([5, 10])
                    .style(theme::drive_pill_btn(p, app.dev_stale_days == days))
                    .on_press(Message::SetDevStaleDays(days)),
            );
        }
    }

    let has_selectable = match app.dev_subtab {
        DevSubTab::Projects => !filtered_artifacts.is_empty(),
        DevSubTab::GlobalCaches => filtered_caches.iter().any(|c| !c.read_only_info),
    };
    if has_selectable {
        subbar = subbar.push(
            button(
                text(l.t("Chọn tất cả", "Select All"))
                    .size(11.5)
                    .font(INTER_MEDIUM),
            )
            .padding([5, 11])
            .style(theme::ghost_pill_btn(p))
            .on_press(Message::ToggleSelectAllDev),
        );
    }

    // Search + Ecosystem Filter Row (P2)
    let ecosystems: BTreeSet<String> = match app.dev_subtab {
        DevSubTab::Projects => app
            .dev_artifacts
            .iter()
            .map(|a| a.ecosystem.clone())
            .collect(),
        DevSubTab::GlobalCaches => app
            .dev_global_caches
            .iter()
            .map(|c| c.ecosystem.clone())
            .collect(),
    };
    let mut eco_pills = row![button(
        text(l.t("Mọi hệ sinh thái", "All Stacks"))
            .size(11)
            .font(INTER_MEDIUM)
    )
    .padding([5, 10])
    .style(theme::drive_pill_btn(p, app.dev_ecosystem_filter.is_none()))
    .on_press(Message::SetDevEcosystemFilter(None))]
    .spacing(6)
    .align_y(Alignment::Center);
    for eco in ecosystems {
        let active = app
            .dev_ecosystem_filter
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case(&eco));
        eco_pills = eco_pills.push(
            button(text(eco.clone()).size(11).font(INTER_MEDIUM))
                .padding([5, 10])
                .style(theme::drive_pill_btn(p, active))
                .on_press(Message::SetDevEcosystemFilter(Some(eco))),
        );
    }

    let filter_bar = row![
        text_input(
            l.t(
                "Lọc theo tên dự án, loại build hoặc đường dẫn... (Ctrl+F)",
                "Filter by project, artifact type or path... (Ctrl+F)"
            ),
            &app.dev_filter,
        )
        .id(Id::new(DEV_SEARCH_ID))
        .on_input(Message::DevFilterChanged)
        .padding([7, 12])
        .size(12)
        .style(theme::input_style(p))
        .width(Length::Fixed(310.0)),
        scrollable(eco_pills)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(2).scroller_width(2),
            ))
            .width(Length::Fill)
            .style(theme::scrollable_style(p)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let (selected_count, selected_bytes) = match app.dev_subtab {
        DevSubTab::Projects => {
            let mut c = 0usize;
            let mut b = 0u64;
            for a in &filtered_artifacts {
                if app.dev_selected.contains(&a.artifact_path) {
                    c += 1;
                    b = b.saturating_add(a.size_bytes);
                }
            }
            (c, b)
        }
        DevSubTab::GlobalCaches => {
            let mut c = 0usize;
            let mut b = 0u64;
            for g in &filtered_caches {
                if !g.read_only_info && app.dev_selected.contains(&g.path) {
                    c += 1;
                    b = b.saturating_add(g.size_bytes);
                }
            }
            (c, b)
        }
    };

    let list_body: Element<'_, Message> = match app.dev_subtab {
        DevSubTab::Projects => {
            if filtered_artifacts.is_empty() {
                container(
                    column![
                        icons::terminal(42.0, p.warm_amber),
                        text(if app.dev_scanning {
                            l.t(
                                "Đang quét các thư mục build dự án...",
                                "Scanning project build artifacts..."
                            )
                        } else {
                            l.t(
                                "Chưa tìm thấy thư mục build thừa. Thêm thư mục mã nguồn hoặc dùng \"Quét tức thì từ MFT\".",
                                "No build artifacts found yet. Add workspace folders or click \"Instant Scan from MFT\"."
                            )
                        })
                        .size(13)
                        .color(p.text_secondary),
                    ]
                    .spacing(12)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
            } else {
                let mut col = Column::new().spacing(8);
                for art in filtered_artifacts {
                    let checked = app.dev_selected.contains(&art.artifact_path);
                    let age = days_since(art.last_touched_ts);
                    let age_txt = if age == 0 {
                        l.t("Hôm nay", "Today").to_string()
                    } else {
                        format!("{age} {}", l.t("ngày trước", "d ago"))
                    };

                    let check_box = container(if checked {
                        Element::from(icons::check(12.0, Color::from_rgb(0.08, 0.06, 0.02)))
                    } else {
                        space::horizontal().into()
                    })
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .center_x(Length::Fixed(18.0))
                    .center_y(Length::Fixed(18.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if checked {
                            p.warm_amber
                        } else {
                            p.bg_pill_idle
                        })),
                        border: Border {
                            color: if checked { p.warm_amber } else { p.border_soft },
                            width: 1.0,
                            radius: border::Radius::from(5.0),
                        },
                        ..Default::default()
                    });

                    let select_btn = button(
                        row![
                            check_box,
                            column![
                                row![
                                    text(art.project_name.clone())
                                        .size(13.5)
                                        .font(INTER_SEMIBOLD)
                                        .color(p.text_primary),
                                    container(
                                        text(art.artifact_kind.clone())
                                            .size(10.5)
                                            .font(MONO_MEDIUM)
                                            .color(p.warm_amber)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(p, p.warm_amber)),
                                    container(
                                        text(art.ecosystem.clone())
                                            .size(10)
                                            .font(INTER_MEDIUM)
                                            .color(p.text_secondary)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(p, p.text_muted)),
                                    row![
                                        icons::shield(11.0, p.mint_slate),
                                        text(art.manifest_file.clone())
                                            .size(10.5)
                                            .font(MONO_MEDIUM)
                                            .color(p.mint_slate),
                                    ]
                                    .spacing(4)
                                    .align_y(Alignment::Center),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(art.artifact_path.clone())
                                    .size(11)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_muted),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                            column![
                                text(age_txt).size(11).color(p.text_secondary),
                                text(format!(
                                    "{} {}",
                                    format_count(art.file_count),
                                    l.t("tệp", "files")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                            ]
                            .align_x(Alignment::End)
                            .spacing(2),
                            text(format_bytes(art.size_bytes))
                                .size(14)
                                .font(MONO_MEDIUM)
                                .color(p.warm_amber)
                                .width(Length::Fixed(86.0)),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([12, 14])
                    .style(move |_, _| button::Style {
                        background: None,
                        text_color: p.text_primary,
                        ..Default::default()
                    })
                    .on_press(Message::ToggleDevSelect(art.artifact_path.clone()));

                    let open_btn = button(icons::external(14.0, p.text_secondary))
                        .padding(7)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::OpenInExplorer(art.project_root.clone()));

                    let card = container(
                        row![select_btn, open_btn]
                            .spacing(6)
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if checked {
                            theme::with_alpha(p.warm_amber, 0.09)
                        } else {
                            p.bg_card
                        })),
                        border: Border {
                            color: if checked {
                                theme::with_alpha(p.warm_amber, 0.45)
                            } else {
                                p.border_subtle
                            },
                            width: 1.0,
                            radius: border::Radius::from(13.0),
                        },
                        ..Default::default()
                    });

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::scrollable_style(p))
                    .into()
            }
        }
        DevSubTab::GlobalCaches => {
            if app.dev_global_caches_loading && filtered_caches.is_empty() {
                container(
                    column![
                        icons::refresh(38.0, p.sage_jade),
                        text(l.t(
                            "Đang quét các bộ đệm gói toàn cục (Cargo, npm, NuGet, Gradle, Go, Docker...)...",
                            "Scanning global package caches (Cargo, npm, NuGet, Gradle, Go, Docker...)..."
                        ))
                        .size(13)
                        .color(p.text_secondary),
                    ]
                    .spacing(10)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into()
            } else if filtered_caches.is_empty() {
                container(
                    column![
                        icons::check(38.0, p.mint_slate),
                        text(l.t(
                            "Không phát hiện bộ đệm gói toàn cục phù hợp.",
                            "No matching global package caches detected."
                        ))
                        .size(13)
                        .color(p.text_secondary),
                        button(
                            text(l.t("Quét lại Global Caches", "Rescan Global Caches"))
                                .size(12)
                                .font(INTER_MEDIUM)
                        )
                        .padding([7, 14])
                        .style(theme::ghost_pill_btn(p))
                        .on_press(Message::RefreshGlobalDevCaches),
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
                let mut col = Column::new().spacing(8);
                for c in filtered_caches {
                    let checked = !c.read_only_info && app.dev_selected.contains(&c.path);
                    let note = match l {
                        crate::i18n::Lang::Vi => &c.note_vi,
                        crate::i18n::Lang::En => &c.note_en,
                    };
                    let check_el: Element<'_, Message> = if c.read_only_info {
                        icons::shield(16.0, p.sage_jade).into()
                    } else {
                        container(if checked {
                            Element::from(icons::check(12.0, Color::from_rgb(0.08, 0.06, 0.02)))
                        } else {
                            space::horizontal().into()
                        })
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0))
                        .center_x(Length::Fixed(18.0))
                        .center_y(Length::Fixed(18.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(if checked {
                                p.warm_amber
                            } else {
                                p.bg_pill_idle
                            })),
                            border: Border {
                                color: if checked { p.warm_amber } else { p.border_soft },
                                width: 1.0,
                                radius: border::Radius::from(5.0),
                            },
                            ..Default::default()
                        })
                        .into()
                    };

                    let select_btn = button(
                        row![
                            check_el,
                            column![
                                row![
                                    text(c.name.clone())
                                        .size(13.5)
                                        .font(INTER_SEMIBOLD)
                                        .color(p.text_primary),
                                    container(
                                        text(c.ecosystem.clone())
                                            .size(10)
                                            .font(INTER_MEDIUM)
                                            .color(p.sage_jade)
                                    )
                                    .padding([1, 7])
                                    .style(theme::pill_badge_style(p, p.sage_jade)),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center),
                                text(note.clone()).size(11.5).color(p.text_secondary),
                                text(c.path.clone())
                                    .size(10.5)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_muted),
                            ]
                            .spacing(3)
                            .width(Length::Fill),
                            column![
                                text(format_bytes(c.size_bytes))
                                    .size(14)
                                    .font(MONO_MEDIUM)
                                    .color(p.text_primary),
                                text(format!(
                                    "{} {}",
                                    format_count(c.file_count),
                                    l.t("tệp", "files")
                                ))
                                .size(10.5)
                                .font(MONO_MEDIUM)
                                .color(p.text_muted),
                            ]
                            .align_x(Alignment::End),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([12, 14])
                    .style(move |_, _| button::Style {
                        background: None,
                        text_color: p.text_primary,
                        ..Default::default()
                    })
                    .on_press_maybe(
                        (!c.read_only_info).then(|| Message::ToggleDevSelect(c.path.clone())),
                    );

                    let cli_btn: Element<'_, Message> =
                        if let Some(cli) = recommended_cli_for_cache(c) {
                            button(
                                row![
                                    icons::copy(12.5, p.sage_jade),
                                    text(l.t("Chép CLI", "Copy CLI")).size(11).font(MONO_MEDIUM),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 9])
                            .style(theme::accent_soft_btn(p, p.sage_jade))
                            .on_press(Message::CopyCliCommand(cli))
                            .into()
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        };

                    let open_btn = button(icons::external(14.0, p.text_secondary))
                        .padding(7)
                        .style(theme::win_control_btn(p, false))
                        .on_press(Message::OpenInExplorer(c.path.clone()));

                    let card = container(
                        row![select_btn, cli_btn, open_btn]
                            .spacing(6)
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 0.0,
                                left: 0.0,
                            })
                            .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if checked {
                            theme::with_alpha(p.warm_amber, 0.09)
                        } else {
                            p.bg_card
                        })),
                        border: Border {
                            color: if checked {
                                theme::with_alpha(p.warm_amber, 0.45)
                            } else {
                                p.border_subtle
                            },
                            width: 1.0,
                            radius: border::Radius::from(13.0),
                        },
                        ..Default::default()
                    });

                    col = col.push(card);
                }
                scrollable(col.padding([0, 4]))
                    .height(Length::Fill)
                    .style(theme::scrollable_style(p))
                    .into()
            }
        }
    };

    let mut page = column![header, roots_bar, subbar, filter_bar, list_body]
        .spacing(10)
        .height(Length::Fill);

    if selected_count > 0 {
        let dock = container(
            row![
                text(format!(
                    "{} {} · {}",
                    selected_count,
                    l.t("mục đã chọn", "selected"),
                    format_bytes(selected_bytes)
                ))
                .size(12.5)
                .font(MONO_MEDIUM)
                .color(p.text_secondary),
                button(
                    row![
                        icons::sparkles(15.0, p.text_on_cta),
                        text(format!(
                            "{} ({})",
                            l.t("Dọn thư mục đã chọn", "Clean Artifacts"),
                            format_bytes(selected_bytes)
                        ))
                        .size(12.5)
                        .font(INTER_BOLD),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                )
                .padding([9, 20])
                .style(theme::primary_cta_btn(p))
                .on_press(Message::RequestCleanDev),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::floating_dock_style(p));

        page = page.push(container(dock).width(Length::Fill).center_x(Length::Fill));
    }

    page.into()
}
