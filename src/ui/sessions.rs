use super::*;
use crate::app::*;
use crate::theme;

pub(crate) const SESSIONS_T: &[(&str, &str)] = &[
    ("全部来源", "All sources"),
    ("全部项目", "All projects"),
    ("来源", "Source"),
    ("项目", "Project"),
    ("正在加载索引会话…", "Loading indexed sessions…"),
    ("加载失败：{}", "Failed to load: {}"),
    ("暂无索引会话", "No indexed sessions yet"),
    ("未命名会话", "Untitled session"),
    ("{} 条消息", "{} messages"),
    ("模型：{}", "Model: {}"),
    ("第 {} / {} 页 | 已加载 {} 条", "Page {} / {} | {} loaded"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(SESSIONS_T, zh)
}

impl PrototypeApp {
    pub(crate) fn render_settings_sessions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let provider_label = self
            .library_provider
            .as_deref()
            .map(|id| self.provider_name(id))
            .unwrap_or_else(|| t("全部来源").to_string());
        let project_label = self
            .library_project
            .as_deref()
            .map(|project| {
                base_name(project)
                    .map(str::to_string)
                    .unwrap_or_else(|| project.to_string())
            })
            .unwrap_or_else(|| t("全部项目").to_string());
        let total = self.library_total.max(0) as usize;
        let page_count = ((total + LIBRARY_PAGE_SIZE - 1) / LIBRARY_PAGE_SIZE).max(1);
        let page = self.library_offset / LIBRARY_PAGE_SIZE + 1;
        let can_prev = !self.library_loading && self.library_offset >= LIBRARY_PAGE_SIZE;
        let can_next = !self.library_loading && self.library_offset + LIBRARY_PAGE_SIZE < total;
        let mut provider_options: Vec<String> = match &self.index_status {
            Some(Ok(status)) => status
                .sources
                .iter()
                .filter(|source| source.sessions_count > 0)
                .map(|source| source.provider_id.clone())
                .collect(),
            _ => Vec::new(),
        };
        if provider_options.is_empty() {
            provider_options = self.source_ids();
        }
        let project_options = self.library_projects.clone();
        let option_style = |selected: bool, p: theme::Palette| {
            div()
                .h(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .rounded(px(6.))
                .px(px(10.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(selected, |row| {
                    row.bg(p.selection).font_weight(FontWeight::MEDIUM)
                })
                .when(!selected, |row| row.hover(move |style| style.bg(p.muted)))
        };

        let dropdown = |id: &'static str| {
            div()
                .id(id)
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .absolute()
                .top(px(36.))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .rounded(px(12.))
                .border_1()
                .border_color(p.border)
                .bg(p.card)
                .shadow(theme::shadow_md())
                .p(px(4.))
                .max_h(px(216.))
                .overflow_y_scroll()
                .overflow_x_hidden()
        };
        let provider_menu = self.library_provider_menu_open.then(|| {
            let mut menu = dropdown("library-provider-menu");
            menu = menu.child(
                option_style(self.library_provider.is_none(), p)
                    .id("library-provider-option-all")
                    .child(t("全部来源"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_library_provider(None, cx);
                    })),
            );
            for source in provider_options {
                let selected = self.library_provider.as_deref() == Some(source.as_str());
                let name = self.provider_name(&source);
                let value = Some(source.clone());
                menu = menu.child(
                    option_style(selected, p)
                        .id(ElementId::Name(
                            format!("library-provider-option-{source}").into(),
                        ))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_library_provider(value.clone(), cx);
                        })),
                );
            }
            menu.into_any_element()
        });

        let project_menu = self.library_project_menu_open.then(|| {
            let mut menu = dropdown("library-project-menu");
            menu = menu.child(
                option_style(self.library_project.is_none(), p)
                    .id("library-project-option-all")
                    .child(t("全部项目"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_library_project(None, cx);
                    })),
            );
            for project in project_options {
                let value = project.project.clone();
                let selected = self.library_project.as_deref() == Some(value.as_str());
                let label = if project.project_name.trim().is_empty() {
                    base_name(&value)
                        .map(str::to_string)
                        .unwrap_or_else(|| value.clone())
                } else {
                    project.project_name.clone()
                };
                menu = menu.child(
                    option_style(selected, p)
                        .id(ElementId::Name(
                            format!("library-project-option-{value}").into(),
                        ))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_library_project(Some(value.clone()), cx);
                        })),
                );
            }
            menu.into_any_element()
        });

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .px(px(24.))
                    .pb(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(div().flex_none().child(t("来源")))
                            .child(
                                div()
                                    .id("library-provider")
                                    .relative()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .h(px(32.))
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(if self.library_provider_menu_open {
                                        p.accent_blue
                                    } else {
                                        p.border
                                    })
                                    .bg(p.muted)
                                    .px(px(10.))
                                    .text_size(px(13.))
                                    .text_color(p.foreground)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.library_provider_menu_open =
                                            !this.library_provider_menu_open;
                                        this.library_project_menu_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_hidden()
                                            .truncate()
                                            .child(provider_label.clone()),
                                    )
                                    .child(
                                        Icon::new(if self.library_provider_menu_open {
                                            UiIcon::ChevronUp
                                        } else {
                                            UiIcon::ChevronDown
                                        })
                                        .with_size(px(13.))
                                        .flex_none()
                                        .text_color(p.secondary_foreground),
                                    )
                                    .when_some(provider_menu, |button, menu| {
                                        button.child(deferred(menu))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(div().flex_none().child(t("项目")))
                            .child(
                                div()
                                    .id("library-project")
                                    .relative()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .h(px(32.))
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(if self.library_project_menu_open {
                                        p.accent_blue
                                    } else {
                                        p.border
                                    })
                                    .bg(p.muted)
                                    .px(px(10.))
                                    .text_size(px(13.))
                                    .text_color(p.foreground)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.library_project_menu_open =
                                            !this.library_project_menu_open;
                                        this.library_provider_menu_open = false;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .overflow_hidden()
                                            .truncate()
                                            .child(project_label.clone()),
                                    )
                                    .child(
                                        Icon::new(if self.library_project_menu_open {
                                            UiIcon::ChevronUp
                                        } else {
                                            UiIcon::ChevronDown
                                        })
                                        .with_size(px(13.))
                                        .flex_none()
                                        .text_color(p.secondary_foreground),
                                    )
                                    .when_some(project_menu, |button, menu| {
                                        button.child(deferred(menu))
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .id("library-list")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .px(px(24.))
                    .pb(px(4.))
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .when(
                        self.library_loading
                            || self.library_error.is_some()
                            || self.library_items.is_empty(),
                        |list| {
                            list.child(
                                div()
                                    .rounded(px(12.))
                                    .border_dashed()
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.card)
                                    .px(px(16.))
                                    .py(px(32.))
                                    .text_center()
                                    .text_size(px(12.))
                                    .line_height(px(17.4))
                                    .text_color(if self.library_error.is_some() {
                                        p.accent_red
                                    } else {
                                        p.secondary_foreground
                                    })
                                    .child(if self.library_loading {
                                        t("正在加载索引会话…").to_string()
                                    } else if let Some(error) = &self.library_error {
                                        i18n::format(SESSIONS_T, "加载失败：{}", &[error])
                                    } else {
                                        t("暂无索引会话").to_string()
                                    }),
                            )
                        },
                    )
                    .children(self.library_items.iter().cloned().enumerate().map(
                        |(index, item)| {
                            let title = item
                                .title
                                .clone()
                                .filter(|title| !title.trim().is_empty())
                                .unwrap_or_else(|| t("未命名会话").to_string());
                            let project = item.project_name.clone();
                            let provider = self.provider_name(&item.provider_id);
                            let provider_id = item.provider_id.clone();
                            let date = item
                                .last_active_at
                                .map(format_timestamp)
                                .unwrap_or_default();
                            let message_count = item.message_count;
                            let model = item.model.clone();
                            let item_for_open = item.clone();
                            div()
                                .id(("library-row", index))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .px(px(8.))
                                .py(px(12.))
                                .when(index > 0, |row| row.border_t_1().border_color(p.border))
                                .cursor_pointer()
                                .hover(move |style| style.bg(p.hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_indexed_session(item_for_open.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_size(px(13.))
                                                .line_height(px(18.2))
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .flex_none()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .text_size(px(12.))
                                                .line_height(px(17.4))
                                                .text_color(p.secondary_foreground)
                                                .child(source_icon(
                                                    Some(&provider_id),
                                                    self.is_dark,
                                                    14.,
                                                    p.secondary_foreground,
                                                ))
                                                .child(provider),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x(px(12.))
                                        .gap_y(px(4.))
                                        .text_size(px(12.))
                                        .line_height(px(17.4))
                                        .text_color(p.secondary_foreground)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .child(Icon::new(UiIcon::Folder).with_size(px(12.)))
                                                .child(project),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .whitespace_nowrap()
                                                .child(
                                                    Icon::new(UiIcon::MessageSquare)
                                                        .with_size(px(12.)),
                                                )
                                                .child(i18n::format(
                                                    SESSIONS_T,
                                                    "{} 条消息",
                                                    &[&message_count],
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .whitespace_nowrap()
                                                .child(Icon::new(UiIcon::Clock).with_size(px(12.)))
                                                .child(date),
                                        ),
                                )
                                .when_some(model, |row, model| {
                                    row.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(p.secondary_foreground)
                                            .child(i18n::format(SESSIONS_T, "模型：{}", &[&model])),
                                    )
                                })
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(p.border)
                    .flex_none()
                    .px(px(24.))
                    .pt(px(10.))
                    .pb(px(16.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(i18n::format(
                                SESSIONS_T,
                                "第 {} / {} 页 | 已加载 {} 条",
                                &[&page, &page_count, &self.library_items.len()],
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id("library-prev")
                                    .size(px(28.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.muted)
                                    .text_color(p.foreground)
                                    .when(can_prev, |button| {
                                        button
                                            .cursor_pointer()
                                            .hover(move |style| style.bg(p.hover))
                                    })
                                    .when(!can_prev, |button| button.opacity(0.4))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if can_prev {
                                            this.library_previous_page(cx);
                                        }
                                    }))
                                    .child(Icon::new(UiIcon::ChevronLeft).with_size(px(14.))),
                            )
                            .child(
                                div()
                                    .id("library-next")
                                    .size(px(28.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.muted)
                                    .text_color(p.foreground)
                                    .when(can_next, |button| {
                                        button
                                            .cursor_pointer()
                                            .hover(move |style| style.bg(p.hover))
                                    })
                                    .when(!can_next, |button| button.opacity(0.4))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if can_next {
                                            this.library_next_page(cx);
                                        }
                                    }))
                                    .child(Icon::new(UiIcon::ChevronRight).with_size(px(14.))),
                            ),
                    ),
            )
    }
}
