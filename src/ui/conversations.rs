use super::*;
use crate::app::*;
use crate::perf;
use crate::theme;

const CONVERSATIONS_T: &[(&str, &str)] = &[
    ("暂无会话", "No conversations"),
    ("正在加载会话…", "Loading conversations…"),
    ("加载会话失败：{}", "Failed to load conversations: {}"),
    ("重试", "Retry"),
    ("重建索引", "Rebuild index"),
    ("加载更多会话", "Load more conversations"),
    ("打开会话 {}", "Open conversation {}"),
    ("{} 条消息", "{} messages"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(CONVERSATIONS_T, zh)
}

impl PrototypeApp {
    pub(crate) fn render_list_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let entries = self.filtered_session_indices();
        let count = entries.len();
        let visible_entries: Vec<usize> = entries
            .into_iter()
            .take(self.list_view_limit.max(LIST_VIEW_PAGE_SIZE))
            .collect();
        let has_more = count > visible_entries.len();
        let loading = self.list_loading;
        let error = self.list_error.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .w_full()
                    .px(px(12.))
                    .pt(px(8.))
                    .pb(px(12.))
                    .when(loading, |list| {
                        list.child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .p_6()
                                .gap_3()
                                .text_color(p.muted_foreground)
                                .child(
                                    Icon::new(UiIcon::LoaderCircle)
                                        .with_size(px(28.))
                                        .text_color(p.muted_foreground.opacity(0.7)),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .child(t("正在加载会话…")),
                                ),
                        )
                    })
                    .when(!loading && error.is_some(), |list| {
                        let message = error.clone().unwrap_or_default();
                        list.child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .p_6()
                                .gap_3()
                                .text_color(p.accent_red)
                                .child(
                                    Icon::new(UiIcon::CircleAlert)
                                        .with_size(px(32.))
                                        .text_color(p.accent_red.opacity(0.8)),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .text_center()
                                        .child(i18n::format(
                                            CONVERSATIONS_T,
                                            "加载会话失败：{}",
                                            &[&message],
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            Button::new("retry-conversation-list")
                                                .small()
                                                .label(t("重试"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.retry_list_load(cx);
                                                })),
                                        )
                                        .child(
                                            Button::new("rebuild-conversation-index")
                                                .small()
                                                .label(t("重建索引"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.run_index_action("rebuild", cx);
                                                })),
                                        ),
                                ),
                        )
                    })
                    .when(!loading && error.is_none() && count == 0, |list| {
                        list.child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .p_6()
                                .gap_2()
                                .text_color(p.muted_foreground)
                                .child(
                                    Icon::new(UiIcon::Inbox)
                                        .with_size(px(48.))
                                        .text_color(p.muted_foreground.opacity(0.5)),
                                )
                                .child(
                                    div()
                                        .text_size(px(18.))
                                        .line_height(px(22.))
                                        .child(t("暂无会话")),
                                ),
                        )
                    })
                    .when(!loading && count > 0, |list| {
                        list.child(
                            div()
                                .id("conversations-list")
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .overflow_x_hidden()
                                .children(visible_entries.into_iter().map(|index| {
                                    self.render_conversation_card(index, cx)
                                }))
                                .when(has_more, |list| {
                                    list.child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .justify_center()
                                            .py_4()
                                            .child(
                                                Button::new("load-more-conversations")
                                                    .small()
                                                    .label(t("加载更多会话"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.load_more_conversations(cx);
                                                    })),
                                            ),
                                    )
                                }),
                        )
                    }),
            )
    }

    pub(crate) fn render_conversation_card(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        perf::mark_once("first_conversation_card_built");
        let p = theme::palette(cx.theme().mode);
        let Some(meta) = self.sessions.get(index) else {
            return div().into_any_element();
        };
        let title = session_display_title(meta);
        let summary = if meta.provider_id == "hermes" {
            meta.summary
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(strip_mark_tags)
        } else {
            None
        };
        let date = meta
            .last_active_at
            .map(format_timestamp)
            .unwrap_or_default();
        let session_id = meta.session_id.clone();
        let provider_id = meta.provider_id.clone();
        let message_count = meta.message_count;
        let id = display_session_id(&provider_id, &session_id, &meta.source_path);
        let label = i18n::format(CONVERSATIONS_T, "打开会话 {}", &[&title]);
        let title_text = conversation_title(title, if self.show_session_ids { &id } else { "" }, p.muted_foreground);

        div()
            .id(ElementId::Name(
                format!("conversation-card-{provider_id}-{session_id}").into(),
            ))
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .mb(px(4.))
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(p.background.opacity(0.0))
            .bg(p.background.opacity(0.0))
            .px(px(16.))
            .py(px(12.))
            .cursor_pointer()
            .hover(move |style| style.bg(p.card).border_color(p.border))
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(index) = this.sessions.iter().position(|meta| {
                    meta.provider_id == provider_id && meta.session_id == session_id
                }) else {
                    return;
                };
                this.open_conversation(index, cx);
            }))
            .child(
                div()
                    .mb(px(8.))
                    .line_clamp(2)
                    .text_size(px(13.))
                    .line_height(px(20.8))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .child(title_text),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .overflow_hidden()
                    .text_size(px(13.))
                    .line_height(px(20.8))
                    .text_color(p.secondary_foreground)
                    .when_some(summary, |meta_row, summary| {
                        meta_row.child(
                            div()
                                .max_w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(summary),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .whitespace_nowrap()
                            .child(
                                Icon::new(UiIcon::MessageSquare)
                                    .with_size(px(12.))
                                    .text_color(p.secondary_foreground),
                            )
                            .child(i18n::format(
                                CONVERSATIONS_T,
                                "{} 条消息",
                                &[&message_count],
                            )),
                    )
                    .when(!date.is_empty(), |meta_row| {
                        meta_row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .whitespace_nowrap()
                                .text_color(p.muted_foreground)
                                .child(
                                    Icon::new(UiIcon::Clock)
                                        .with_size(px(12.))
                                        .text_color(p.muted_foreground),
                                )
                                .child(date),
                        )
                    }),
            )
            .into_any_element()
    }
}
