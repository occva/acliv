use super::*;
use crate::app::*;
use crate::theme;

const SEARCH_T: &[(&str, &str)] = &[
    ("最近会话", "Recent sessions"),
    ("搜索中…", "Searching…"),
    ("共 {} 条结果", "{} results"),
    ("搜索会话与消息", "Search sessions and messages"),
    ("当前项目", "Current project"),
    ("全部项目", "All projects"),
    ("没有找到匹配结果", "No matching results"),
    ("输入关键词以搜索", "Type a keyword to search"),
    ("导航", "Navigate"),
    ("打开", "Open"),
    ("相关度", "Relevance"),
    ("最近", "Recent"),
    ("搜索全部来源", "Search all sources"),
    ("仅搜索当前来源", "Search current source only"),
    ("当前已是全部来源", "Already searching all sources"),
    ("全部来源", "All sources"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(SEARCH_T, zh)
}

fn search_snippet_html(raw: &str) -> SharedString {
    let escaped = raw
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace(['\n', '\r'], " ")
        .replace("&lt;mark&gt;", "<mark>")
        .replace("&lt;/mark&gt;", "</mark>");
    SharedString::from(format!("<p>{escaped}</p>"))
}

fn search_menu_option(
    id: String,
    label: &'static str,
    selected: bool,
    p: theme::Palette,
) -> Stateful<Div> {
    div()
        .id(ElementId::Name(id.into()))
        .h(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(6.))
        .px(px(10.))
        .text_size(px(13.))
        .cursor_pointer()
        .when(selected, |row| {
            row.bg(p.selection)
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
        })
        .when(!selected, |row| {
            row.text_color(p.foreground)
                .hover(move |style| style.bg(p.muted))
        })
        .child(label)
}

fn search_kbd(p: theme::Palette, label: &str) -> AnyElement {
    div()
        .h(px(18.))
        .min_w(px(19.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(p.border)
        .bg(p.background)
        .text_size(px(12.))
        .line_height(px(18.))
        .child(label.to_string())
        .into_any_element()
}

impl PrototypeApp {
    pub(crate) fn render_search_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let query = self.search_query.trim().to_string();
        let entries = self.search_entries.clone();
        let has_entries = !entries.is_empty();
        let selection = self.search_selection;
        let pending = self.search_pending;
        let total = self.search_total_count;
        let overlay_alpha = if self.is_dark { 0.35 } else { 0.20 };
        let sort_menu_right = if self.selected_project.is_some() {
            124.
        } else {
            20.
        };
        let all_providers_active = self.search_all_providers || self.selected_source.is_none();
        let all_providers_tip = if self.selected_source.is_none() {
            t("当前已是全部来源")
        } else if all_providers_active {
            t("仅搜索当前来源")
        } else {
            t("搜索全部来源")
        };
        let entity = cx.entity().downgrade();

        let header_text = if query.is_empty() {
            t("最近会话").to_string()
        } else if pending {
            t("搜索中…").to_string()
        } else {
            i18n::format(SEARCH_T, "共 {} 条结果", &[&total])
        };

        let results_height = !query.is_empty() && (pending || !entries.is_empty());

        div()
            .id("search-overlay")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(72.))
            .px(px(20.))
            .bg(rgb(0x000000).opacity(overlay_alpha))
            .on_click(cx.listener(|this, _, window, cx| this.close_modal(window, cx)))
            .child(
                div()
                    .id("search-modal")
                    .occlude()
                    .relative()
                    .w(px(720.))
                    .max_w_full()
                    .max_h(px(584.))
                    .flex()
                    .flex_col()
                    .rounded(px(14.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.background)
                    .shadow(theme::shadow_lg())
                    .text_color(p.foreground)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if this.search_sort_menu_open || this.search_project_menu_open {
                                this.search_sort_menu_open = false;
                                this.search_project_menu_open = false;
                                cx.notify();
                            }
                        }),
                    )
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .key_context("AclivModal")
                    .on_key_down(cx.listener(Self::on_modal_key_down))
                    .child(
                        div()
                            .h(px(56.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_5()
                            .child(
                                Icon::new(UiIcon::Search)
                                    .with_size(px(19.))
                                    .text_color(p.secondary_foreground),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.search_input)
                                        .aria_label(t("搜索会话与消息"))
                                        .appearance(false)
                                        .bordered(false)
                                        .focus_bordered(false)
                                        .cleanable(false)
                                        .text_size(px(16.)),
                                ),
                            )
                            .when(!query.is_empty(), |row| {
                                row.child(
                                    div()
                                        .id("search-clear")
                                        .size(px(24.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .hover(move |style| style.bg(p.hover))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.refresh_search(Some(String::new()), window, cx);
                                        }))
                                        .child(
                                            Icon::new(UiIcon::X)
                                                .with_size(px(15.))
                                                .text_color(p.secondary_foreground),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id("search-close")
                                    .h(px(20.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(p.border)
                                    .px(px(6.))
                                    .text_size(px(11.))
                                    .line_height(px(20.))
                                    .text_color(p.secondary_foreground)
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style
                                            .bg(p.hover)
                                            .text_color(p.foreground)
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_modal(window, cx)
                                    }))
                                    .child("Esc"),
                            ),
                    )
                    .child(
                        div()
                            .min_h(px(40.))
                            .flex_none()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_x_3()
                            .border_b_1()
                            .border_color(p.border)
                            .px_5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_5()
                                    .children(
                                        [
                                            SearchRange::All,
                                            SearchRange::Days7,
                                            SearchRange::Days30,
                                            SearchRange::Days90,
                                        ]
                                        .into_iter()
                                        .map(|range| {
                                            let active = self.search_range == range;
                                            div()
                                                .id(ElementId::Name(
                                                    format!("search-range-{}", range.label()).into(),
                                                ))
                                                .relative()
                                                .h(px(40.))
                                                .flex_none()
                                                .flex()
                                                .items_center()
                                                .cursor_pointer()
                                                .text_size(px(13.))
                                                .when(active, |tab| {
                                                    tab.font_weight(FontWeight::MEDIUM)
                                                        .text_color(p.foreground)
                                                        .child(
                                                            div()
                                                                .absolute()
                                                                .left_0()
                                                                .right_0()
                                                                .bottom_0()
                                                                .h(px(2.))
                                                                .rounded_full()
                                                                .bg(p.primary),
                                                        )
                                                })
                                                .when(!active, |tab| {
                                                    tab.text_color(p.secondary_foreground)
                                                        .hover(move |style| {
                                                            style.text_color(p.foreground)
                                                        })
                                                })
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.set_search_range(range, window, cx);
                                                }))
                                                .child(range.label())
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .min_h(px(40.))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("search-all-providers")
                                            .ghost()
                                            .small()
                                            .size(px(28.))
                                            .rounded(px(6.))
                                            .icon(Icon::new(UiIcon::Layers).with_size(px(15.)))
                                            .tooltip(all_providers_tip)
                                            .accessibility_label(all_providers_tip)
                                            .aria_selected(all_providers_active)
                                            .when(all_providers_active, |button| {
                                                button
                                                    .bg(p.selection)
                                                    .text_color(p.foreground)
                                            })
                                            .on_click(cx.listener(
                                                |this, _, window, cx| {
                                                    this.toggle_search_all_providers(window, cx);
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("search-sort")
                                            .relative()
                                            .h(px(28.))
                                            .flex()
                                            .items_center()
                                            .rounded(px(6.))
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(p.secondary_foreground)
                                            .hover(move |style| {
                                                style
                                                    .bg(p.hover)
                                                    .text_color(p.foreground)
                                            })
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.search_sort_menu_open =
                                                    !this.search_sort_menu_open;
                                                this.search_project_menu_open = false;
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left(px(8.))
                                                    .child(
                                                        Icon::new(UiIcon::ArrowDownWideNarrow)
                                                            .with_size(px(14.)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .pl(px(28.))
                                                    .pr(px(24.))
                                                    .child(self.search_sort.label()),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .right(px(8.))
                                                    .child(
                                                        Icon::new(UiIcon::ChevronDown).with_size(px(12.)),
                                                    ),
                                            ),
                                    )
                                    .when(self.selected_project.is_some(), |row| {
                                        row.child(
                                            div()
                                                .id("search-project-only")
                                                .relative()
                                                .h(px(28.))
                                                .flex()
                                                .items_center()
                                                .rounded(px(6.))
                                                .cursor_pointer()
                                                .text_size(px(12.))
                                                .text_color(p.secondary_foreground)
                                                .hover(move |style| {
                                                    style
                                                        .bg(p.hover)
                                                        .text_color(p.foreground)
                                                })
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation()
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.search_project_menu_open =
                                                        !this.search_project_menu_open;
                                                    this.search_sort_menu_open = false;
                                                    cx.notify();
                                                }))
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(8.))
                                                        .child(
                                                            Icon::new(UiIcon::Folder)
                                                                .with_size(px(14.)),
                                                        ),
                                                )
                                                .child(
                                                    div().pl(px(28.)).pr(px(24.)).child(
                                                        if self.search_project_only {
                                                            t("当前项目")
                                                        } else {
                                                            t("全部项目")
                                                        },
                                                    ),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .right(px(8.))
                                                        .child(
                                                            Icon::new(UiIcon::ChevronDown)
                                                                .with_size(px(12.)),
                                                        ),
                                                ),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("search-results")
                            .flex_1()
                            .min_h_0()
                            .max_h(px(448.))
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .overflow_x_hidden()
                            .px_2()
                            .pb_2()
                            .when(results_height, |list| list.h(px(446.)))
                            .when(has_entries, |list| {
                                list.child(
                                    div()
                                        .flex_none()
                                        .px_3()
                                        .pt_3()
                                        .pb(px(6.))
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.secondary_foreground)
                                        .child(header_text.clone()),
                                )
                            })
                            .when(entries.is_empty(), |list| {
                                list.child(
                                    div()
                                        .flex_1()
                                        .min_h(px(112.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .gap_2()
                                        .text_size(px(13.))
                                        .text_color(p.secondary_foreground)
                                        .when(pending, |empty| {
                                            empty.child(
                                                Icon::new(UiIcon::LoaderCircle)
                                                    .with_size(px(15.))
                                                    .text_color(p.secondary_foreground),
                                            )
                                        })
                                        .child(if pending {
                                            t("搜索中…")
                                        } else if !query.is_empty() {
                                            t("没有找到匹配结果")
                                        } else {
                                            t("输入关键词以搜索")
                                        }),
                                )
                            })
                            .children(entries.into_iter().enumerate().map(|(index, entry)| {
                                let selected = selection == index;
                                let id = display_session_id(&entry.provider_id, &entry.session_id, &entry.source_path);
                                let title = conversation_title(
                                    entry.title,
                                    if self.show_session_ids { &id } else { "" },
                                    p.secondary_foreground,
                                );
                                let provider_id = entry.provider_id;
                                let project = if self.compact_project_paths {
                                    base_name(&entry.project)
                                        .unwrap_or(&entry.project)
                                        .to_string()
                                } else {
                                    entry.project.clone()
                                };
                                let date = format_search_time(entry.timestamp);
                                let snippet = entry.snippet.as_deref().map(search_snippet_html);
                                let hover_entity = entity.clone();
                                div()
                                    .id(("search-hit", index))
                                    .w_full()
                                    .flex_none()
                                    .flex()
                                    .flex_col()
                                    .rounded(px(8.))
                                    .px_3()
                                    .py(px(10.))
                                    .cursor_pointer()
                                    .when(selected, |row| row.bg(p.selection))
                                    .on_mouse_move(move |_, _, cx| {
                                        let _ = hover_entity.update(cx, |this, cx| {
                                            if this.search_selection != index {
                                                this.search_selection = index;
                                                cx.notify();
                                            }
                                        });
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.activate_search_entry(index, window, cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .child(if all_providers_active {
                                                source_icon(
                                                    Some(&provider_id),
                                                    self.is_dark,
                                                    16.,
                                                    p.secondary_foreground,
                                                )
                                            } else {
                                                Icon::new(UiIcon::MessageSquare)
                                                    .with_size(px(15.))
                                                    .flex_none()
                                                    .text_color(p.secondary_foreground)
                                                    .into_any_element()
                                            })
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .truncate()
                                                    .text_size(px(14.))
                                                    .line_height(px(20.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(relative(0.46))
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .text_size(px(12.))
                                                    .line_height(px(19.))
                                                    .text_color(p.secondary_foreground)
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .child(project),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_none()
                                                            .text_right()
                                                            .child(date),
                                                    ),
                                            ),
                                    )
                                    .when_some(snippet, |row, snippet| {
                                        row.child(
                                            div()
                                                .mt_1()
                                                .pl(px(25.))
                                                .max_w_full()
                                                .overflow_hidden()
                                                .text_size(px(13.))
                                                .line_height(px(20.))
                                                .text_color(p.secondary_foreground)
                                                .child(
                                                    TextView::html(
                                                        ("search-snippet", index),
                                                        snippet,
                                                    )
                                                    .selectable(false),
                                                ),
                                        )
                                    })
                            })),
                    )
                    .child(
                        div()
                            .h(px(40.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .rounded_b(px(14.))
                            .border_t_1()
                            .border_color(p.border)
                            .bg(p.muted)
                            .px_5()
                            .text_size(px(12.))
                            .text_color(p.secondary_foreground)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .overflow_hidden()
                                    .when(all_providers_active, |footer| {
                                        footer
                                            .child(
                                                Icon::new(UiIcon::Layers)
                                                    .with_size(px(16.))
                                                    .flex_none()
                                                    .text_color(p.secondary_foreground),
                                            )
                                            .child(
                                                div()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .child(t("全部来源")),
                                            )
                                    })
                                    .when(!all_providers_active, |footer| {
                                        footer
                                            .child(source_icon(
                                                self.selected_source.as_deref(),
                                                self.is_dark,
                                                16.,
                                                p.secondary_foreground,
                                            ))
                                            .child(
                                                div()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .child(
                                                        self.source_label(
                                                            self.selected_source.as_deref(),
                                                        ),
                                                    ),
                                            )
                                    }),
                            )
                            .when(has_entries, |footer| {
                                footer.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .whitespace_nowrap()
                                        .child(search_kbd(p, "↑"))
                                        .child(search_kbd(p, "↓"))
                                        .child(div().mx_1().child(t("导航")))
                                        .child(search_kbd(p, "↵"))
                                        .child(div().mx_1().child(t("打开"))),
                                )
                            })
                            .when(
                                self.search_sort_menu_open || self.search_project_menu_open,
                                |modal| {
                                    modal.child(
                                        div()
                                            .id("search-menu-backdrop")
                                            .occlude()
                                            .absolute()
                                            .inset_0()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.search_sort_menu_open = false;
                                                    this.search_project_menu_open = false;
                                                    cx.notify();
                                                }),
                                            )
                                            .on_click(|_, _, cx| cx.stop_propagation()),
                                    )
                                },
                            )
                            .when(self.search_sort_menu_open, |modal| {
                                modal.child(
                                    div()
                                        .id("search-sort-menu")
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .absolute()
                                        .top(px(100.))
                                        .right(px(sort_menu_right))
                                        .w(px(120.))
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(p.border)
                                        .bg(p.card)
                                        .p_1()
                                        .shadow(theme::shadow_md())
                                        .child(search_menu_option(
                                            "search-sort-relevance".into(),
                                            t("相关度"),
                                            self.search_sort == SearchSort::Relevance,
                                            p,
                                        ).on_click(cx.listener(|this, _, window, cx| {
                                            this.select_search_sort(
                                                SearchSort::Relevance,
                                                window,
                                                cx,
                                            );
                                        })))
                                        .child(search_menu_option(
                                            "search-sort-recent".into(),
                                            t("最近"),
                                            self.search_sort == SearchSort::Recent,
                                            p,
                                        ).on_click(cx.listener(|this, _, window, cx| {
                                            this.select_search_sort(
                                                SearchSort::Recent,
                                                window,
                                                cx,
                                            );
                                        }))),
                                )
                            })
                            .when(self.search_project_menu_open, |modal| {
                                modal.child(
                                    div()
                                        .id("search-project-menu")
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .absolute()
                                        .top(px(100.))
                                        .right(px(20.))
                                        .w(px(120.))
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(p.border)
                                        .bg(p.card)
                                        .p_1()
                                        .shadow(theme::shadow_md())
                                        .child(search_menu_option(
                                            "search-project-all".into(),
                                            t("全部项目"),
                                            !self.search_project_only,
                                            p,
                                        ).on_click(cx.listener(|this, _, window, cx| {
                                            this.select_search_project_only(false, window, cx);
                                        })))
                                        .child(search_menu_option(
                                            "search-project-current".into(),
                                            t("当前项目"),
                                            self.search_project_only,
                                            p,
                                        ).on_click(cx.listener(|this, _, window, cx| {
                                            this.select_search_project_only(true, window, cx);
                                        }))),
                                )
                            }),
                    ),
            )
    }
}
