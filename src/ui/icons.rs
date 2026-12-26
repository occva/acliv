use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::*;

use base64::Engine as _;

use super::UiIcon;

static BRAND_CACHE: LazyLock<Mutex<HashMap<&'static str, Arc<Image>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static TERMINAL_ICON_CACHE: LazyLock<Mutex<HashMap<String, Option<Arc<Image>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static APP_ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        crate::platform::APP_ICON_PNG.to_vec(),
    ))
});

fn normalized_source(source: &str) -> &'static str {
    let value = source.trim().to_ascii_lowercase();
    match value.as_str() {
        "claude" | "claude-code" | "claude_code" | "claudecode" => "claude",
        "codex" | "openai" => "codex",
        "gemini" => "gemini",
        "openclaw" => "openclaw",
        "opencode" | "open-code" => "opencode",
        "pi" => "pi",
        "omp" => "omp",
        "dsh" | "deepseek" => "dsh",
        "hermes" => "hermes",
        "zcode" | "z-code" => "zcode",
        _ => "",
    }
}

fn brand_asset(source: &str, dark: bool) -> (&'static str, &'static [u8]) {
    match normalized_source(source) {
        "claude" => (
            "brand-claude",
            include_bytes!("../../resources/brands/claude-code.png"),
        ),
        "codex" => (
            "brand-codex",
            include_bytes!("../../resources/brands/codex.png"),
        ),
        "gemini" => (
            "brand-gemini",
            include_bytes!("../../resources/brands/gemini.png"),
        ),
        "openclaw" => (
            "brand-openclaw",
            include_bytes!("../../resources/brands/openclaw.png"),
        ),
        "opencode" if dark => (
            "brand-opencode-dark",
            include_bytes!("../../resources/brands/opencode.png"),
        ),
        "opencode" => (
            "brand-opencode-light",
            include_bytes!("../../resources/brands/opencode-light.png"),
        ),
        "pi" if dark => (
            "brand-pi-dark",
            include_bytes!("../../resources/brands/pi.png"),
        ),
        "pi" => (
            "brand-pi-light",
            include_bytes!("../../resources/brands/pi-light.png"),
        ),
        "omp" => (
            "brand-omp",
            include_bytes!("../../resources/brands/omp.png"),
        ),
        "dsh" => (
            "brand-dsh",
            include_bytes!("../../resources/brands/deepseek.png"),
        ),
        "hermes" if dark => (
            "brand-hermes-dark",
            include_bytes!("../../resources/brands/hermes.png"),
        ),
        "hermes" => (
            "brand-hermes-light",
            include_bytes!("../../resources/brands/hermes-light.png"),
        ),
        "zcode" => (
            "brand-zcode",
            include_bytes!("../../resources/brands/zcode.png"),
        ),
        _ => (
            "brand-claude",
            include_bytes!("../../resources/brands/claude-code.png"),
        ),
    }
}

fn cached_brand_image(key: &'static str, bytes: &'static [u8]) -> Arc<Image> {
    if let Some(image) = BRAND_CACHE.lock().unwrap().get(key).cloned() {
        return image;
    }
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()));
    BRAND_CACHE
        .lock()
        .unwrap()
        .insert(key, Arc::clone(&image));
    image
}

pub(crate) fn provider_icon(source: &str, dark: bool, size: f32) -> AnyElement {
    let (key, bytes) = brand_asset(source, dark);
    let image = cached_brand_image(key, bytes);
    img(image)
        .object_fit(ObjectFit::Contain)
        .size(px(size))
        .flex_none()
        .into_any_element()
}

pub(crate) fn source_icon(
    source: Option<&str>,
    dark: bool,
    size: f32,
    _fallback_color: Hsla,
) -> AnyElement {
    match source {
        Some(id) if !id.trim().is_empty() => provider_icon(id, dark, size),
        _ => provider_icon("claude", dark, size),
    }
}

pub(crate) fn app_icon(size: f32) -> AnyElement {
    img(Arc::clone(&APP_ICON))
        .object_fit(ObjectFit::Contain)
        .size(px(size))
        .flex_none()
        .into_any_element()
}

pub(crate) fn terminal_icon(
    target: &acliv_core::terminal::Terminal,
    fallback_color: Hsla,
) -> AnyElement {
    let decoded = target.icon().and_then(|uri| {
        let mut cache = TERMINAL_ICON_CACHE.lock().unwrap();
        if let Some(cached) = cache.get(uri) {
            return cached.clone();
        }
        let data = uri
            .strip_prefix("data:image/png;base64,")
            .and_then(|payload| base64::engine::general_purpose::STANDARD.decode(payload).ok());
        let image = data.map(|bytes| {
            Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
        });
        cache.insert(uri.to_string(), image.clone());
        image
    });
    if let Some(image) = decoded {
        return img(image)
            .object_fit(ObjectFit::Contain)
            .size(px(18.))
            .flex_none()
            .into_any_element();
    }
    Icon::new(UiIcon::Terminal)
        .with_size(px(16.))
        .text_color(fallback_color)
        .into_any_element()
}
