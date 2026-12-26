use super::*;
use crate::app::*;
use crate::theme;
use acliv_core::session_manager::SessionMessage;
use std::collections::HashSet;
use super::markdown::{parse_mermaid_block, render_mermaid_block};

const DETAIL_BLOCKS_T: &[(&str, &str)] = &[
    ("读取", "Read"),
    ("运行", "Run"),
    ("编辑", "Edit"),
    ("写入", "Write"),
    ("搜索", "Search"),
    ("派出子代理", "Delegate"),
    ("思考", "Thinking"),
    ("结果", "Result"),
    ("工具", "Tool"),
    ("系统提示词", "System prompt"),
    ("工作区指令", "Workspace instructions"),
    ("运行时上下文", "Runtime context"),
    ("技能列表", "Skill catalog"),
    ("时间上下文", "Time context"),
    ("后台任务", "Background tasks"),
    ("初始指令", "Initial instructions"),
    ("压缩摘要", "Compacted summary"),
    ("系统备注", "System note"),
    ("开发者", "Developer"),
    ("助手", "Assistant"),
    ("消息", "Message"),
    ("复制代码", "Copy code"),
    ("已截断", "Truncated"),
    ("调用 ID: {}", "Call ID: {}"),
    ("{} 次工具调用", "{} tool calls"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(DETAIL_BLOCKS_T, zh)
}

pub(crate) enum DetailRow {
    Message(usize),
    Group { key: String, parts: Vec<usize> },
    Block {
        key: String,
        index: usize,
        label: SharedString,
        icon: UiIcon,
        preview: SharedString,
    },
}

impl DetailRow {
    pub(crate) fn first_message(&self) -> usize {
        match self {
            Self::Message(index) | Self::Block { index, .. } => *index,
            Self::Group { parts, .. } => parts[0],
        }
    }

    /// Search hits and saved positions use original message indices. A hidden
    /// hit resolves to the next visible row, or the last row at the end.
    pub(crate) fn row_for_message(rows: &[Self], message: usize) -> Option<usize> {
        let next = rows.partition_point(|row| row.first_message() < message);
        if let Some(previous) = next.checked_sub(1) {
            if let Self::Group { parts, .. } = &rows[previous] {
                if parts.binary_search(&message).is_ok() {
                    return Some(previous);
                }
            }
        }
        Some(next.min(rows.len().checked_sub(1)?))
    }
}

pub(crate) struct RowContext<'a> {
    pub p: theme::Palette,
    pub expanded: &'a HashSet<String>,
    pub entity: &'a WeakEntity<PrototypeApp>,
    pub hit: Option<usize>,
    pub markdown: &'a mut dyn FnMut(usize) -> TextView,
}

fn normalized_kind(message: &SessionMessage) -> &str {
    let kind = message.kind.trim();
    if kind.is_empty() {
        "message"
    } else {
        kind
    }
}

fn is_tool_call_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_call" | "tool_use" | "custom_tool_call" | "local_shell_call"
    )
}

fn is_tool_result_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_call_output" | "custom_tool_call_output" | "tool_result"
    )
}

fn is_tool_block(kind: &str) -> bool {
    is_tool_call_kind(kind) || is_tool_result_kind(kind)
}

fn is_tool_message(message: &SessionMessage) -> bool {
    is_tool_block(normalized_kind(message))
        || message.role.eq_ignore_ascii_case("tool")
}

fn is_process_message(message: &SessionMessage) -> bool {
    normalized_kind(message) == "thinking" || is_tool_message(message)
}

fn is_instruction_context(message: &SessionMessage) -> bool {
    if normalized_kind(message) != "message" {
        return false;
    }
    let content = message.content.trim();
    if content.is_empty() {
        return false;
    }
    content.starts_with("# AGENTS.md instructions")
        || content.starts_with("# CLAUDE.md instructions")
        || content.starts_with("# AGENT.md instructions")
        || content.starts_with("# INSTRUCTIONS")
        || (content.contains("<INSTRUCTIONS>")
            && (content.contains("## Skills")
                || content.contains("## Plugins")
                || content.contains("AGENTS.md")))
}

fn is_final_answer(message: &SessionMessage) -> bool {
    if normalized_kind(message) != "message" || is_instruction_context(message) {
        return false;
    }
    let role = message.role.to_ascii_lowercase();
    matches!(role.as_str(), "user" | "human" | "assistant")
}

pub(crate) fn build_detail_rows(
    messages: &[SessionMessage],
    show_process: bool,
    hide_tools: bool,
) -> Vec<DetailRow> {
    let mut rows = Vec::new();
    let mut index = 0;
    while index < messages.len() {
        let message = &messages[index];
        if !show_process {
            if is_final_answer(message) {
                rows.push(DetailRow::Message(index));
            }
            index += 1;
            continue;
        }
        if is_process_message(message) {
            if hide_tools && is_tool_message(message) {
                index += 1;
                continue;
            }
            let start = index;
            let mut parts = Vec::new();
            while index < messages.len() {
                let next = &messages[index];
                if hide_tools && is_tool_message(next) {
                    index += 1;
                    continue;
                }
                if is_process_message(next) {
                    parts.push(index);
                    index += 1;
                } else {
                    break;
                }
            }
            if !parts.is_empty() {
                rows.push(DetailRow::Group {
                    key: format!("group-{start}"),
                    parts,
                });
            }
            continue;
        }
        if is_final_answer(message) {
            rows.push(DetailRow::Message(index));
        } else {
            let (label, icon) = block_view(message);
            rows.push(DetailRow::Block {
                key: format!("block-{index}"),
                index,
                label: label.into(),
                icon,
                preview: block_preview(message).into(),
            });
        }
        index += 1;
    }
    rows
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn char_preview(value: &str, limit: usize) -> String {
    let collapsed = collapse_whitespace(value);
    let mut preview: String = collapsed.chars().take(limit).collect();
    if collapsed.chars().count() > limit {
        preview.push('…');
    }
    preview
}

fn tool_argument_preview(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(trimmed) {
            for key in [
                "command",
                "cmd",
                "pattern",
                "query",
                "file_path",
                "filePath",
                "path",
                "url",
                "description",
                "prompt",
            ] {
                if let Some(value) = map.get(key) {
                    if let Some(text) = value.as_str() {
                        return char_preview(text, 160);
                    }
                    if let Some(items) = value.as_array() {
                        let joined = items
                            .iter()
                            .filter_map(|item| item.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !joined.is_empty() {
                            return char_preview(&joined, 160);
                        }
                    }
                }
            }
            return char_preview(trimmed, 160);
        }
    }
    char_preview(trimmed, 160)
}

fn block_preview(message: &SessionMessage) -> String {
    let raw = message
        .content
        .replace("<system-reminder>", " ")
        .replace("</system-reminder>", " ");
    if is_tool_call_kind(normalized_kind(message)) {
        tool_argument_preview(&raw)
    } else {
        char_preview(&raw, 160)
    }
}

fn tool_action(message: &SessionMessage) -> &'static str {
    let kind = normalized_kind(message);
    if kind == "thinking" {
        return "thinking";
    }
    if !is_tool_call_kind(kind) {
        return "output";
    }
    match message
        .name
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "read" | "read_file" => "read",
        "bash" | "shell" | "shell_command" | "exec" | "exec_command" | "terminal" => "run",
        "edit" | "multiedit" | "edit_file" | "apply_patch" => "edit",
        "write" | "write_file" => "write",
        "glob" | "grep" | "search" | "web_search" | "websearch" => "search",
        "task" | "agent" | "spawn_agent" | "subagent" => "delegate",
        _ => "tool",
    }
}

fn action_label(action: &str) -> &'static str {
    match action {
        "read" => t("读取"),
        "run" => t("运行"),
        "edit" => t("编辑"),
        "write" => t("写入"),
        "search" => t("搜索"),
        "delegate" => t("派出子代理"),
        "thinking" => t("思考"),
        "output" => t("结果"),
        _ => t("工具"),
    }
}

fn action_icon(action: &str) -> UiIcon {
    match action {
        "read" => UiIcon::File,
        "run" => UiIcon::Terminal,
        "edit" => UiIcon::FilePen,
        "write" => UiIcon::FilePlus,
        "search" => UiIcon::Search,
        "delegate" => UiIcon::GitFork,
        "thinking" => UiIcon::Brain,
        "output" => UiIcon::TextQuote,
        _ => UiIcon::Wrench,
    }
}

fn block_view(message: &SessionMessage) -> (String, UiIcon) {
    let label = message.name.as_deref().unwrap_or_default().trim();
    let context = match label.to_ascii_lowercase().as_str() {
        "system-prompt" => Some((t("系统提示词"), UiIcon::ScrollText)),
        "agent-instructions" => Some((t("工作区指令"), UiIcon::BookOpen)),
        "runtime-context" => Some((t("运行时上下文"), UiIcon::Monitor)),
        "skill-catalog" => Some((t("技能列表"), UiIcon::Sparkles)),
        "time-context" => Some((t("时间上下文"), UiIcon::Clock)),
        "tool-jobs" => Some((t("后台任务"), UiIcon::SquareTerminal)),
        _ => None,
    };
    if let Some((label, icon)) = context {
        return (label.to_string(), icon);
    }
    if !label.is_empty() {
        return (label.to_string(), UiIcon::Info);
    }
    if is_instruction_context(message) {
        return (t("初始指令").to_string(), UiIcon::BookOpen);
    }
    match normalized_kind(message) {
        "compact_summary" => (t("压缩摘要").to_string(), UiIcon::ListTree),
        "meta" => (t("系统备注").to_string(), UiIcon::ScrollText),
        _ => match message.role.to_ascii_lowercase().as_str() {
            "developer" => (t("开发者").to_string(), UiIcon::Info),
            "system" => (t("系统备注").to_string(), UiIcon::ScrollText),
            "assistant" => (t("助手").to_string(), UiIcon::MessageSquare),
            "tool" => (t("工具").to_string(), UiIcon::Terminal),
            _ => (t("消息").to_string(), UiIcon::Info),
        },
    }
}

fn detail_markdown(prefix: &'static str, index: usize, view: TextView) -> TextView {
    view.selectable(true)
        .markdown_block_parser(parse_mermaid_block)
        .markdown_block_renderer("mermaid", render_mermaid_block)
        .code_block_actions(move |block, _, cx| {
            let code = block.code().to_string();
            let mut hasher = DefaultHasher::new();
            code.hash(&mut hasher);
            let id = ElementId::Name(
                format!("detail-copy-{prefix}-{index}-{:x}", hasher.finish()).into(),
            );
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .when_some(block.lang(), |row, lang| {
                    row.child(div().max_w(px(120.)).truncate().child(lang.to_uppercase()))
                })
                .child(
                    Button::new(id)
                        .ghost()
                        .small()
                        .icon(UiIcon::Copy)
                        .tooltip(t("复制代码"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                        }),
                )
        })
}

fn icon(name: UiIcon, size: f32, color: Hsla) -> Icon {
    Icon::new(name)
        .with_size(px(size))
        .text_color(color)
}

fn toggle_handler(
    entity: &WeakEntity<PrototypeApp>,
    key: String,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = entity.clone();
    move |_, _, cx| {
        let key = key.clone();
        entity
            .update(cx, |this, cx| this.toggle_detail_block(key, cx))
            .ok();
    }
}

fn chevron(open: bool, color: Hsla) -> Icon {
    icon(
        if open {
            UiIcon::ChevronDown
        } else {
            UiIcon::ChevronRight
        },
        13.,
        color,
    )
}

fn render_tool_part(
    index: usize,
    message: &SessionMessage,
    ctx: &mut RowContext<'_>,
    is_last: bool,
) -> AnyElement {
    let p = ctx.p;
    let key = format!("part-{index}");
    let open = ctx.expanded.contains(&key);
    let action = tool_action(message);
    let preview = block_preview(message);
    let label = action_label(action);
    let mut summary = div()
        .id(ElementId::Name(format!("detail-part-head-{index}").into()))
        .h(px(35.))
        .flex()
        .items_center()
        .gap_2()
        .px(px(14.))
        .cursor_pointer()
        .hover(move |style| style.bg(p.hover))
        .on_click(toggle_handler(ctx.entity, key.clone()))
        .when(is_last, |head| head.rounded_b(px(10.)))
        .child(icon(action_icon(action), 14., p.secondary_foreground))
        .child(
            div()
                .flex_none()
                .max_w(px(220.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .text_color(p.foreground)
                .child(preview),
        );
    if message.is_error {
        summary = summary.child(icon(UiIcon::CircleAlert, 14., p.accent_red));
    }
    if message.truncated {
        summary = summary.child(
            div()
                .flex_none()
                .text_size(px(11.))
                .text_color(p.muted_foreground)
                .child(t("已截断")),
        );
    }
    summary = summary.child(chevron(open, p.secondary_foreground));

    let mut row = div().w_full().min_w_0().child(summary);
    if open {
        let mut expanded = div()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(p.divider)
            .when(is_last, |body| body.rounded_b(px(10.)))
            .bg(p.card)
            .px(px(14.))
            .py(px(12.))
            .text_size(px(12.))
            .text_color(p.secondary_foreground);
        let mut heading = div().flex().items_baseline().gap_2();
        if let Some(name) = message.name.as_deref().filter(|name| !name.trim().is_empty()) {
            heading = heading.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .child(name.to_string()),
            );
        }
        if let Some(call_id) = message.call_id.as_deref().filter(|id| !id.trim().is_empty()) {
            heading = heading.child(
                div()
                    .text_size(px(11.))
                    .child(i18n::format(
                        DETAIL_BLOCKS_T,
                        "调用 ID: {}",
                        &[&call_id],
                    )),
            );
        }
        if let Some(ts) = message.ts {
            heading = heading.child(
                div()
                    .ml_auto()
                    .text_size(px(11.))
                    .text_color(p.muted_foreground)
                    .child(format_timestamp(ts)),
            );
        }
        expanded = expanded.child(heading);
        let content = detail_markdown("part-body", index, (ctx.markdown)(index));
        if action == "thinking" {
            expanded = expanded.child(div().w_full().min_w_0().text_size(px(13.)).text_color(p.foreground).child(content));
        } else {
            expanded = expanded.child(
                div()
                    .w_full()
                    .min_w_0()
                    .rounded(px(6.))
                    .bg(p.muted.opacity(0.7))
                    .p_2()
                    .text_size(px(12.))
                    .child(content),
            );
        }
        row = row.child(expanded);
    }
    row.into_any_element()
}

pub(crate) fn render_group(
    key: &str,
    parts: &[(usize, &SessionMessage)],
    ctx: &mut RowContext<'_>,
) -> AnyElement {
    let p = ctx.p;
    let open = ctx.expanded.contains(key);
    let hit = parts
        .iter()
        .any(|(index, _)| ctx.hit == Some(*index));
    let mut actions: Vec<&'static str> = Vec::new();
    let mut tool_count = 0usize;
    let mut failed = false;
    for (_, message) in parts {
        let message = *message;
        failed |= message.is_error;
        if !is_tool_call_kind(normalized_kind(message)) {
            continue;
        }
        tool_count += 1;
        let action = tool_action(message);
        if actions.len() < 3 && !actions.contains(&action) {
            actions.push(action);
        }
    }
    let label = if tool_count > 0 {
        i18n::format(DETAIL_BLOCKS_T, "{} 次工具调用", &[&tool_count])
    } else {
        t("思考").to_string()
    };
    let mut summary = div()
        .id(ElementId::Name(format!("detail-group-head-{key}").into()))
        .aria_label(label.clone())
        .h(px(35.))
        .flex()
        .items_center()
        .gap_1p5()
        .rounded_t(px(10.))
        .bg(p.muted.opacity(0.75))
        .px(px(14.))
        .text_size(px(13.))
        .text_color(p.secondary_foreground)
        .cursor_pointer()
        .hover(move |style| style.bg(p.muted))
        .on_click(toggle_handler(ctx.entity, key.to_string()));
    if actions.is_empty() {
        summary = summary
            .child(icon(UiIcon::Brain, 14., p.secondary_foreground))
            .child(
                div()
                    .flex_none()
                    .max_w(px(220.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .child(label.clone()),
            );
    } else {
        for action in &actions {
            summary = summary.child(icon(action_icon(action), 14., p.secondary_foreground));
        }
        if tool_count > actions.len() {
            summary = summary.child(
                div()
                    .text_size(px(12.))
                    .child(format!("+{}", tool_count - actions.len())),
            );
        }
    }
    if failed {
        summary = summary.child(icon(UiIcon::CircleAlert, 14., p.accent_red));
    }
    summary = summary
        .child(            div().ml_auto())
        .child(chevron(open, p.secondary_foreground));
    if !open {
        summary = summary.rounded_b(px(10.));
    }

    let mut card = div()
        .id(ElementId::Name(format!("detail-group-{key}").into()))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(10.))
        .border_1()
        .border_color(if hit {
            p.accent_yellow
        } else {
            p.border
        })
        .bg(p.background)
        .when(hit, |card| card.bg(p.accent_yellow.opacity(0.06)))
        .child(summary);
    if open {
        let list = div()
            .border_t_1()
            .border_color(p.divider)
            .flex()
            .flex_col()
            .children(parts.iter().enumerate().map(|(position, (index, message))| {
                div()
                    .border_t_1()
                    .when(position == 0, |row| row.border_t_0())
                    .border_color(p.divider)
                    .child(render_tool_part(
                        *index,
                        message,
                        ctx,
                        position + 1 == parts.len(),
                    ))
            }));
        card = card.child(list);
    }
    card.into_any_element()
}

pub(crate) fn render_collapsible(
    key: &str,
    index: usize,
    message: &SessionMessage,
    label: SharedString,
    block_icon: UiIcon,
    preview: SharedString,
    ctx: &mut RowContext<'_>,
) -> AnyElement {
    let p = ctx.p;
    let open = ctx.expanded.contains(key);
    let hit = ctx.hit == Some(index);
    let mut summary = div()
        .id(ElementId::Name(format!("detail-block-head-{index}").into()))
        .aria_label(label.clone())
        .h(px(35.))
        .flex()
        .items_center()
        .gap_2()
        .rounded_t(px(10.))
        .bg(p.muted.opacity(0.75))
        .px(px(14.))
        .text_size(px(13.))
        .text_color(p.secondary_foreground)
        .cursor_pointer()
        .hover(move |style| style.bg(p.muted))
        .on_click(toggle_handler(ctx.entity, key.to_string()))
        .child(icon(block_icon, 14., p.secondary_foreground))
        .child(
            div()
                .flex_none()
                .max_w(px(260.))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.foreground)
                .child(label.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(preview),
        );
    if message.is_error {
        summary = summary.child(icon(UiIcon::CircleAlert, 14., p.accent_red));
    }
    summary = summary.child(chevron(open, p.secondary_foreground));
    if !open {
        summary = summary.rounded_b(px(10.));
    }

    let mut card = div()
        .id(ElementId::Name(format!("detail-block-{index}").into()))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(10.))
        .border_1()
        .border_color(if hit {
            p.accent_yellow
        } else if message.is_error {
            p.accent_red.opacity(0.35)
        } else {
            p.border
        })
        .bg(p.background)
        .when(hit, |card| card.bg(p.accent_yellow.opacity(0.06)))
        .child(summary);
    if open {
        card = card.child(
            div()
                .rounded_b(px(10.))
                .border_t_1()
                .border_color(p.border)
                .bg(p.card)
                .px(px(14.))
                .py(px(12.))
                .child(detail_markdown("block-body", index, (ctx.markdown)(index))),
        );
    }
    card.into_any_element()
}

pub(crate) fn render_message(
    index: usize,
    message: &SessionMessage,
    ctx: &mut RowContext<'_>,
) -> AnyElement {
    let p = ctx.p;
    let hit = ctx.hit == Some(index);
    let is_user = message.role.eq_ignore_ascii_case("user")
        || message.role.eq_ignore_ascii_case("human");
    let body = detail_markdown("message-body", index, (ctx.markdown)(index))
        .text_size(px(if cfg!(target_os = "macos") { 14. } else { 15. }))
        .line_height(relative(1.6));
    if is_user {
        div()
            .id(("message-row", index))
            .w_full()
            .min_w_0()
            .flex()
            .justify_end()
            .pb(px(8.))
            .when(hit, |row| {
                row.bg(p.accent_yellow.opacity(0.08))
                    .rounded(px(8.))
                    .p_1()
            })
            .child(
                div()
                    .max_w(relative(0.82))
                    .rounded(px(14.))
                    .bg(if message.is_error {
                        p.accent_red.opacity(0.08)
                    } else {
                        p.user_bg
                    })
                    .when(message.is_error, |bubble| {
                        bubble
                            .border_1()
                            .border_color(p.accent_red.opacity(0.35))
                    })
                    .px(px(16.))
                    .py(px(12.))
                    .child(body),
            )
            .into_any_element()
    } else {
        div()
            .id(("message-row", index))
            .w_full()
            .min_w_0()
            .pb(px(16.))
            .px(px(2.))
            .when(hit, |row| {
                row.bg(p.accent_yellow.opacity(0.08))
                    .rounded(px(8.))
                    .p_2()
            })
            .when(message.is_error, |row| {
                row.rounded(px(8.))
                    .border_1()
                    .border_color(p.accent_red.opacity(0.35))
                    .bg(p.accent_red.opacity(0.06))
                    .p_3()
            })
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{build_detail_rows, DetailRow, SessionMessage};

    #[test]
    fn anchors_stay_on_the_same_message_across_hidden_and_grouped_rows() {
        let question = SessionMessage::plain("user".into(), "Question".into(), None);
        let answer = SessionMessage::plain("assistant".into(), "Answer".into(), None);
        let mut thought = SessionMessage::plain("assistant".into(), "Thinking".into(), None);
        thought.kind = "thinking".into();
        let tool = SessionMessage::plain("tool".into(), "Result".into(), None);
        let messages = [question, thought, tool, answer];
        let filtered = build_detail_rows(&messages, false, false);
        let expanded = build_detail_rows(&messages, true, false);
        let saved = filtered[1].first_message();
        assert_eq!(saved, 3);
        assert_eq!(DetailRow::row_for_message(&expanded, saved), Some(2));
        assert_eq!(DetailRow::row_for_message(&expanded, 2), Some(1));
        assert_eq!(DetailRow::row_for_message(&filtered, 2), Some(1));
        assert_eq!(DetailRow::row_for_message(&filtered, 3), Some(1));
        let hidden = build_detail_rows(&messages[1..3], false, false);
        assert_eq!(DetailRow::row_for_message(&hidden, 0), None);
    }
}
