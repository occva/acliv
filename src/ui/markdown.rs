use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

use gpui_kit::component::text::{markdown_ast, MarkdownNode, MarkdownParseContext, TextView};
use gpui_kit::*;
use gpui_kit::component::ActiveTheme as _;

use crate::i18n;
use crate::OpenMermaid;

const MARKDOWN_T: &[(&str, &str)] = &[
    (
        "Mermaid 源码超过 {} KiB 限制",
        "Mermaid source exceeds the {} KiB limit",
    ),
    (
        "Mermaid 渲染失败，已回退为源码",
        "Mermaid rendering failed; showing source instead",
    ),
    ("正在渲染 Mermaid 图表…", "Rendering Mermaid diagram…"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(MARKDOWN_T, zh)
}

pub(crate) const MAX_MERMAID_SOURCE_BYTES: usize = 64 * 1024;
pub(crate) const MAX_MERMAID_CACHE: usize = 128;

static MERMAID_CACHE: LazyLock<Mutex<HashMap<String, Arc<Image>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static MERMAID_DIMENSIONS: LazyLock<Mutex<HashMap<String, (f32, f32)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static MERMAID_FAILED: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static MERMAID_PENDING: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn parse_svg_view_box(svg: &str) -> Option<(f32, f32)> {
    let lower = svg.to_ascii_lowercase();
    let index = lower.find("viewbox=")?;
    let rest = svg.get(index + "viewbox=".len()..)?;
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let end = rest[1..].find(quote)?;
    let values: Vec<f32> = rest[1..1 + end]
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<f32>().ok())
        .collect();
    if values.len() == 4 && values[2] > 0.0 && values[3] > 0.0 {
        Some((values[2], values[3]))
    } else {
        None
    }
}

pub(crate) fn mermaid_fit_scale(
    source: &str,
    viewport_width: f32,
    viewport_height: f32,
) -> f32 {
    let dimensions = MERMAID_DIMENSIONS
        .lock()
        .unwrap()
        .get(source)
        .copied()
        .or_else(|| {
            if cached_mermaid_image(source).is_err() {
                return None;
            }
            MERMAID_DIMENSIONS.lock().unwrap().get(source).copied()
        });
    let Some((width, height)) = dimensions else {
        return 1.0;
    };
    let height_at_full_width = viewport_width * height / width;
    if height_at_full_width <= 0.0 {
        return 1.0;
    }
    (viewport_height / height_at_full_width).clamp(0.5, 1.0)
}

/// Recognizes ```mermaid fences as a block plugin node while leaving every other
/// code block to the default highlighter.
pub(crate) fn parse_mermaid_block(
    node: &markdown_ast::Node,
    _: &MarkdownParseContext<'_>,
) -> Option<MarkdownNode> {
    let markdown_ast::Node::Code(code) = node else {
        return None;
    };
    if !code
        .lang
        .as_deref()
        .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
    {
        return None;
    }
    let source = code.value.clone();
    Some(
        MarkdownNode::new("mermaid", source.clone())
            .text(source.clone())
            .markdown(format!("```mermaid\n{source}\n```")),
    )
}

fn mermaid_is_failed(source: &str) -> bool {
    MERMAID_FAILED.lock().unwrap().contains(source)
}

fn cached_mermaid_image_ready(source: &str) -> Option<Arc<Image>> {
    MERMAID_CACHE.lock().unwrap().get(source).cloned()
}

pub(crate) fn cached_mermaid_image(source: &str) -> Result<Arc<Image>, ()> {
    if source.len() > MAX_MERMAID_SOURCE_BYTES {
        return Err(());
    }
    if let Some(image) = cached_mermaid_image_ready(source) {
        return Ok(image);
    }
    if mermaid_is_failed(source) {
        return Err(());
    }
    let Ok(svg) = mermaid_rs_renderer::render(source) else {
        let mut failed = MERMAID_FAILED.lock().unwrap();
        if failed.len() >= MAX_MERMAID_CACHE {
            failed.clear();
        }
        failed.insert(source.to_string());
        return Err(());
    };
    if let Some(dimensions) = parse_svg_view_box(&svg) {
        let mut dims = MERMAID_DIMENSIONS.lock().unwrap();
        if dims.len() >= MAX_MERMAID_CACHE {
            dims.clear();
        }
        dims.insert(source.to_string(), dimensions);
    }
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
    let mut cache = MERMAID_CACHE.lock().unwrap();
    if cache.len() >= MAX_MERMAID_CACHE {
        cache.clear();
    }
    cache.insert(source.to_string(), Arc::clone(&image));
    Ok(image)
}

fn request_mermaid_render(source: &str, cx: &mut App) {
    let mut pending = MERMAID_PENDING.lock().unwrap();
    if !pending.insert(source.to_string()) {
        return;
    }
    drop(pending);
    let source = source.to_string();
    let task = cx.spawn(async move |cx| {
        let source_for_render = source.clone();
        cx.background_spawn(async move {
            let _ = cached_mermaid_image(&source_for_render);
        })
        .await;
        MERMAID_PENDING.lock().unwrap().remove(&source);
        cx.update(|cx| cx.refresh_windows());
    });
    task.detach();
}

pub(crate) fn prewarm_mermaid_sources(sources: &[String]) {
    for source in sources {
        if source.len() <= MAX_MERMAID_SOURCE_BYTES {
            let _ = cached_mermaid_image(source);
        }
    }
}

fn extract_mermaid_sources_from_content(content: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let lines: Vec<&str> = content.lines().collect();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let indent = line.bytes().take_while(|byte| *byte == b' ').count();
        let rest = &line[indent..];
        let marker = rest.as_bytes().first().copied();
        let fence_len = rest
            .bytes()
            .take_while(|byte| Some(*byte) == marker)
            .count();
        if indent > 3
            || fence_len < 3
            || !matches!(marker, Some(b'`') | Some(b'~'))
        {
            index += 1;
            continue;
        }
        let info = rest[fence_len..].trim();
        if marker == Some(b'`') && info.contains('`') {
            index += 1;
            continue;
        }
        let lang = info.split_whitespace().next().unwrap_or("");
        let is_mermaid = lang.eq_ignore_ascii_case("mermaid");
        let marker = marker.unwrap();
        let mut cursor = index + 1;
        let mut content_lines: Vec<&str> = Vec::new();
        while cursor < lines.len() {
            let current = lines[cursor];
            let current_indent = current.bytes().take_while(|byte| *byte == b' ').count();
            let current_rest = &current[current_indent..];
            let closing_len = current_rest
                .bytes()
                .take_while(|byte| *byte == marker)
                .count();
            if current_indent <= 3
                && closing_len >= fence_len
                && current_rest[closing_len..].trim().is_empty()
            {
                cursor += 1;
                break;
            }
            let strip = current
                .bytes()
                .take_while(|byte| *byte == b' ')
                .count()
                .min(indent);
            content_lines.push(&current[strip..]);
            cursor += 1;
        }
        if is_mermaid {
            let source = content_lines.join("\n");
            if source.len() <= MAX_MERMAID_SOURCE_BYTES && seen.insert(source.clone()) {
                out.push(source);
            }
        }
        index = cursor;
    }
}

pub(crate) fn mermaid_sources_in_messages(
    messages: &[acliv_core::session_manager::SessionMessage],
) -> Vec<String> {
    let mut sources = Vec::new();
    let mut seen = HashSet::new();
    for message in messages {
        extract_mermaid_sources_from_content(&message.content, &mut sources, &mut seen);
    }
    sources
}

pub(crate) fn render_mermaid_block(node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> AnyElement {
    let source = node
        .data::<String>()
        .map(String::as_str)
        .unwrap_or(node.as_text());
    if source.len() > MAX_MERMAID_SOURCE_BYTES {
        return mermaid_fallback(
            node,
            i18n::format(
                MARKDOWN_T,
                "Mermaid 源码超过 {} KiB 限制",
                &[&(MAX_MERMAID_SOURCE_BYTES / 1024)],
            ),
            cx,
        );
    }
    let image = cached_mermaid_image_ready(source);
    if image.is_none() {
        if mermaid_is_failed(source) {
            return mermaid_fallback(
                node,
                t("Mermaid 渲染失败，已回退为源码").to_string(),
                cx,
            );
        }
        request_mermaid_render(source, cx);
        return mermaid_pending(node, cx);
    }
    let image = image.unwrap();
    let source_for_click = source.to_string();
    div()
        .id(("mermaid-diagram", source_hash(source)))
        .w_full()
        .min_w_0()
        .overflow_x_scroll()
        .overflow_x_hidden()
        .p_2()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            window.dispatch_action(
                Box::new(OpenMermaid {
                    source: source_for_click.clone().into(),
                }),
                cx,
            );
        })
        .child(img(image).max_w_full())
        .into_any_element()
}

pub(crate) fn mermaid_pending(node: &MarkdownNode, cx: &mut App) -> AnyElement {
    let source = node
        .data::<String>()
        .map(String::as_str)
        .unwrap_or("")
        .to_string();
    div()
        .id(("mermaid-loading", source_hash(&source)))
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .min_w_0()
        .p_2()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().secondary_foreground)
                .child(t("正在渲染 Mermaid 图表…")),
        )
        .child(
            TextView::markdown(
                ("mermaid-loading-source", source_hash(&source)),
                format!("```text\n{source}\n```"),
            )
            .selectable(true),
        )
        .into_any_element()
}

pub(crate) fn mermaid_fallback(node: &MarkdownNode, message: String, cx: &mut App) -> AnyElement {
    let source = node
        .data::<String>()
        .map(String::as_str)
        .unwrap_or("")
        .to_string();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .min_w_0()
        .p_2()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .child(div().text_xs().text_color(cx.theme().danger).child(message))
        .child(
            TextView::markdown(
                ("mermaid-fallback-source", source_hash(&source)),
                format!("```text\n{source}\n```"),
            )
            .selectable(true),
        )
        .into_any_element()
}

pub(crate) fn source_hash(source: &str) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}
