mod cleanup;
mod conversations;
mod detail;
mod detail_blocks;
mod icons;
mod lucide;
mod markdown;
mod modals;
mod search;
mod sessions;
mod settings;
mod shell;
mod sidebar;
mod transcript_scroll;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use acliv_core::paths;
use acliv_core::search_index;

use chrono::{Datelike, Local, NaiveDate};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    resizable::{h_resizable, resizable_panel},
    text::TextView,
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::*;
use crate::i18n::{self, Locale};
use crate::theme;
use icons::{app_icon, source_icon, terminal_icon};
pub(crate) use detail_blocks::DetailRow;
pub(crate) use transcript_scroll::TranscriptScroll;
pub(crate) use markdown::{
    mermaid_fit_scale, mermaid_sources_in_messages, prewarm_mermaid_sources,
};
pub(crate) use lucide::UiIcon;

fn conversation_title(mut title: String, id: &str, color: Hsla) -> StyledText {
    if id.is_empty() {
        return StyledText::new(title);
    }
    let start = title.len();
    title.push_str(" (#");
    title.push_str(id);
    title.push(')');
    let end = title.len();
    StyledText::new(title).with_highlights([(
        start..end,
        HighlightStyle {
            color: Some(color),
            font_weight: Some(FontWeight::NORMAL),
            ..Default::default()
        },
    )])
}

const UI_T: &[(&str, &str)] = &[
    ("索引 + 本地", "Index + Local"),
    ("仅索引", "Index only"),
    ("仅本地", "Local only"),
    ("待确认", "Unconfirmed"),
    ("项目", "Projects"),
    ("会话", "Sessions"),
    ("消息", "Messages"),
    ("数据库大小", "Database size"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(UI_T, zh)
}

fn label_text(label: &str) -> &str {
    if i18n::is_english() {
        UI_T
            .iter()
            .find_map(|(zh, en)| (*zh == label).then_some(*en))
            .unwrap_or(label)
    } else {
        label
    }
}

pub(crate) fn action_button<F>(
    id: &'static str,
    icon: UiIcon,
    tip: impl Into<SharedString>,
    cx: &mut Context<PrototypeApp>,
    handler: F,
) -> Button
where
    F: Fn(&mut PrototypeApp, &mut Window, &mut Context<PrototypeApp>) + 'static,
{
    let tip = tip.into();
    Button::new(id)
        .ghost()
        .small()
        .size(px(28.))
        .rounded(px(8.))
        .icon(icon)
        .tooltip(tip.clone())
        .accessibility_label(tip)
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
}

pub(crate) fn modal_overlay(p: theme::Palette, cx: &mut Context<PrototypeApp>) -> Stateful<Div> {
    div()
        .id("modal-overlay")
        .occlude()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(px(16.))
        .bg(p.overlay)
        .on_click(cx.listener(|this, _, window, cx| this.close_modal(window, cx)))
}

pub(crate) fn category_label(category: &str) -> &'static str {
    match category {
        "both" => t("索引 + 本地"),
        "index_only" => t("仅索引"),
        "local_only" => t("仅本地"),
        _ => t("待确认"),
    }
}

pub(crate) fn stat_block(label: &str, value: String, p: theme::Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(15.4))
                .text_color(p.secondary_foreground)
                .child(label_text(label).to_string()),
        )
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(25.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
}

