use super::*;
use crate::app::*;
use crate::config::PaneLayout;
use crate::theme;
use std::collections::HashSet;

const SIDEBAR_T: &[(&str, &str)] = &[
    ("切换来源", "Switch source"),
    ("{} 个会话 · {} 条消息", "{} sessions · {} messages"),
    ("来源 {}", "Source {}"),
    ("其他来源（{}）", "Other sources ({})"),
    ("其他（{}）", "Other ({})"),
    ("来源", "Source"),
    ("项目", "Projects"),
    ("会话", "Sessions"),
    ("消息", "Messages"),
    ("设置", "Settings"),
    ("切换主题", "Toggle theme"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(SIDEBAR_T, zh)
}

impl PrototypeApp {
    pub(crate) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let project_groups = self.project_groups();

        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .bg(p.sidebar)
            .text_color(p.chrome_fg)
            .when(self.pane_layout == PaneLayout::Compact, |sidebar| {
                sidebar.border_r_1().border_color(p.divider)
            })
            .when(cfg!(target_os = "macos"), |sidebar| sidebar.pt(px(32.)))
            .child(
                div()
                    .id("projects-list")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .p(px(8.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.source_menu_open {
                                this.source_menu_open = false;
                                this.source_other_expanded = false;
                                cx.notify();
                            }
                        }),
                    )
                    .children(project_groups.into_iter().map(|(key, label, count)| {
                        let selected = self.selected_project.as_deref() == Some(key.as_str());
                        let click_key = key.clone();
                        div()
                            .id(ElementId::Name(format!("project-row-{key}").into()))
                            .h(px(42.))
                            .min_h(px(42.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.sidebar)
                            .px_2()
                            .cursor_pointer()
                            .when(selected, |row| {
                                row.bg(p.chrome_hover)
                                    .border_color(p.chrome_border)
                            })
                            .hover(move |style| style.bg(p.chrome_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_project(click_key.clone(), cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        Icon::new(UiIcon::FolderOpen)
                                            .with_size(px(15.))
                                            .text_color(p.chrome_secondary),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.chrome_fg)
                                            .child(label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.chrome_muted)
                                    .child(count.to_string()),
                            )
                    })),
            )
            .child(self.render_source_dock(cx))
    }

    pub(crate) fn source_stats(&self, source: Option<&str>) -> (i64, i64, i64) {
        let status = self
            .index_status
            .as_ref()
            .and_then(|result| result.as_ref().ok());
        let selected = source.or(self.selected_source.as_deref());
        match selected {
            Some(id) => {
                let stat = status.and_then(|status| {
                    status
                        .sources
                        .iter()
                        .find(|source| source.provider_id == id)
                });
                let source_sessions = self
                    .sessions
                    .iter()
                    .filter(|session| session.provider_id == id);
                let mut projects = HashSet::new();
                let mut sessions = 0i64;
                let mut messages = 0i64;
                for session in source_sessions {
                    sessions += 1;
                    messages = messages.saturating_add(session.message_count);
                    if let Some(project) = project_key(session) {
                        projects.insert(project);
                    }
                }
                (
                    if projects.is_empty() {
                        stat.map(|stat| stat.projects_count).unwrap_or(0)
                    } else {
                        projects.len() as i64
                    },
                    if sessions > 0 {
                        sessions
                    } else {
                        stat.map(|stat| stat.sessions_count).unwrap_or(0)
                    },
                    if sessions > 0 {
                        messages
                    } else {
                        stat.map(|stat| stat.messages_count).unwrap_or(0)
                    },
                )
            }
            None => {
                let has_status = status.is_some();
                let (projects, sessions, messages) = status
                    .map(|status| {
                        status.sources.iter().fold(
                            (0, 0, 0),
                            |(projects, sessions, messages), stat| {
                                (
                                    projects + stat.projects_count,
                                    sessions + stat.sessions_count,
                                    messages + stat.messages_count,
                                )
                            },
                        )
                    })
                    .unwrap_or((0, 0, 0));
                if has_status {
                    (projects, sessions, messages)
                } else {
                    let messages = self
                        .sessions
                        .iter()
                        .map(|session| session.message_count)
                        .sum();
                    (projects, self.sessions.len() as i64, messages)
                }
            }
        }
    }

    pub(crate) fn render_source_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let source_label = self.source_label(self.selected_source.as_deref());
        let (_, stat_sessions, stat_messages) =
            self.source_stats(self.selected_source.as_deref());

        div()
            .relative()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .child(
                div()
                    .id("source-selector")
                    .aria_label(t("切换来源"))
                    .min_h(px(52.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation()
                    })
                    .rounded(px(10.))
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .when(self.source_menu_open, |button| button.bg(p.chrome_hover))
                    .hover(move |style| style.bg(p.chrome_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.source_menu_open {
                            this.source_menu_open = false;
                            this.source_other_expanded = false;
                        } else {
                            this.source_menu_open = true;
                            this.source_other_expanded = false;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .flex_none()
                            .child(source_icon(
                                self.selected_source.as_deref(),
                                self.is_dark,
                                28.,
                                p.chrome_secondary,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.chrome_fg)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(source_label),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.chrome_muted)
                                    .child(i18n::format(
                                        SIDEBAR_T,
                                        "{} 个会话 · {} 条消息",
                                        &[&stat_sessions, &stat_messages],
                                    )),
                            ),
                    )
                    .child(
                        Icon::new(if self.source_menu_open {
                            UiIcon::ChevronUp
                        } else {
                            UiIcon::ChevronDown
                        })
                        .with_size(px(16.))
                        .text_color(p.chrome_secondary),
                    ),
            )
    }

    fn render_source_menu_row(
        &self,
        source_id: &str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(cx.theme().mode);
        let click_id = source_id.to_string();
        let name = self.provider_name(source_id);
        div()
            .id(ElementId::Name(format!("source-row-{source_id}").into()))
            .aria_label(i18n::format(SIDEBAR_T, "来源 {}", &[&name]))
            .min_h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(8.))
            .px_2()
            .py_1()
            .cursor_pointer()
            .when(selected, |row| row.bg(p.selection))
            .hover(move |style| style.bg(p.hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_source(click_id.clone(), cx);
            }))
            .child(source_icon(
                Some(source_id),
                self.is_dark,
                20.,
                p.secondary_foreground,
            ))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .text_color(p.chrome_fg)
                    .child(name),
            )
            .when(selected, |row| {
                row.child(
                    Icon::new(UiIcon::Check)
                        .with_size(px(14.))
                        .text_color(p.secondary_foreground),
                )
            })
            .into_any_element()
    }

    pub(crate) fn render_source_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let (primary_ids, other_ids) = self.source_options();
        let other_count = other_ids.len();
        let (stat_projects, stat_sessions, stat_messages) =
            self.source_stats(self.selected_source.as_deref());

        let mut list_children: Vec<AnyElement> = Vec::new();
        for source_id in &primary_ids {
            let selected = self.selected_source.as_deref() == Some(source_id.as_str());
            list_children.push(self.render_source_menu_row(source_id, selected, cx));
        }
        if other_count > 0 {
            list_children.push(
                div()
                    .id("source-other-toggle")
                    .aria_label(i18n::format(
                        SIDEBAR_T,
                        "其他来源（{}）",
                        &[&other_count],
                    ))
                    .min_h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(px(8.))
                    .px_2()
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.source_other_expanded = !this.source_other_expanded;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted_foreground)
                            .child(i18n::format(
                                SIDEBAR_T,
                                "其他（{}）",
                                &[&other_count],
                            )),
                    )
                    .child(
                        Icon::new(if self.source_other_expanded {
                            UiIcon::ChevronUp
                        } else {
                            UiIcon::ChevronDown
                        })
                        .with_size(px(16.))
                        .text_color(p.muted_foreground),
                    )
                    .into_any_element(),
            );
            if self.source_other_expanded {
                let mut other_rows = Vec::new();
                for source_id in &other_ids {
                    other_rows.push(self.render_source_menu_row(source_id, false, cx));
                }
                list_children.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .border_t_1()
                        .border_color(p.divider)
                        .pt_1()
                        .children(other_rows)
                        .into_any_element(),
                );
            }
        }

        div()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .absolute()
            .bottom(px(68.))
            .left(px(8.))
            .w(px(264.))
            .max_h(px(520.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.))
            .border_1()
            .border_color(p.border)
            .bg(p.background)
            .shadow(theme::shadow_lg())
            .text_color(p.foreground)
            .p_3()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pb_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .flex_none()
                            .child(source_icon(
                                self.selected_source.as_deref(),
                                self.is_dark,
                                32.,
                                p.secondary_foreground,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.chrome_fg)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(self.source_label(self.selected_source.as_deref())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(p.muted_foreground)
                                    .child(t("来源")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .grid()
                    .grid_cols(3)
                    .gap_2()
                    .children(
                        [
                            (stat_projects, t("项目")),
                            (stat_sessions, t("会话")),
                            (stat_messages, t("消息")),
                        ]
                        .into_iter()
                        .map(|(value, label)| {
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_0p5()
                                .rounded(px(8.))
                                .bg(p.muted)
                                .px_1()
                                .py_2()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.chrome_fg)
                                        .child(value.to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(p.muted_foreground)
                                        .child(label),
                                )
                        }),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted_foreground)
                    .px_2()
                    .pt_3()
                    .pb_2()
                    .child(t("来源")),
            )
            .child(
                div()
                    .id("source-menu-list")
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .flex_auto()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(list_children),
            )
            .child(
                div()
                    .flex_none()
                    .grid()
                    .grid_cols(2)
                    .gap_2()
                    .mt_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(p.divider)
                    .child(
                        Button::new("settings")
                            .small()
                            .flex_1()
                            .min_h(px(32.))
                            .rounded(px(10.))
                            .text_size(px(13.))
                            .accessibility_label(t("设置"))
                            .icon(UiIcon::Settings2)
                            .label(t("设置"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.source_menu_open = false;
                                this.source_other_expanded = false;
                                this.open_settings(cx);
                            })),
                    )
                    .child(
                        Button::new("theme")
                            .small()
                            .flex_1()
                            .min_h(px(32.))
                            .rounded(px(10.))
                            .text_size(px(13.))
                            .accessibility_label(t("切换主题"))
                            .icon(if self.is_dark {
                                UiIcon::Sun
                            } else {
                                UiIcon::Moon
                            })
                            .label(t("切换主题"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.source_menu_open = false;
                                this.source_other_expanded = false;
                                this.toggle_theme(window, cx);
                            })),
                    ),
            )
    }

    pub(crate) fn render_sidebar_element(&self, cx: &mut Context<Self>) -> AnyElement {
        self.render_sidebar(cx).into_any_element()
    }

}
