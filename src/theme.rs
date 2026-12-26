use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

/// Colours mirrored from `web/frontend/src/app.css` design tokens.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Hsla,
    pub card: Hsla,
    pub muted: Hsla,
    pub hover: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub foreground: Hsla,
    pub secondary_foreground: Hsla,
    pub muted_foreground: Hsla,
    pub border: Hsla,
    pub border_light: Hsla,
    pub divider: Hsla,
    pub accent_blue: Hsla,
    pub accent_green: Hsla,
    pub accent_yellow: Hsla,
    pub accent_red: Hsla,
    pub user_bg: Hsla,
    pub overlay: Hsla,
    pub selection: Hsla,
    pub sidebar: Hsla,
    pub chrome_fg: Hsla,
    pub chrome_secondary: Hsla,
    pub chrome_muted: Hsla,
    pub chrome_hover: Hsla,
    pub chrome_selected: Hsla,
    pub chrome_border: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn with_alpha(hex: u32, alpha: f32) -> Hsla {
    rgb(hex).opacity(alpha).into()
}

pub(crate) fn code_background(mode: ThemeMode) -> Hsla {
    c(if mode.is_dark() { 0x111110 } else { 0xf6f8fa })
}

pub fn palette(mode: ThemeMode) -> Palette {
    if mode.is_dark() {
        Palette {
            background: c(0x171716),
            card: c(0x1d1d1c),
            muted: c(0x262625),
            hover: c(0x2d2d2b),
            primary: c(0x52739f),
            primary_foreground: c(0xffffff),
            foreground: c(0xf3f3f1),
            secondary_foreground: c(0xaaa9a5),
            muted_foreground: c(0x797975),
            border: with_alpha(0xffffff, 0.08),
            border_light: with_alpha(0xffffff, 0.13),
            divider: with_alpha(0xffffff, 0.07),
            accent_blue: c(0x7d9fc9),
            accent_green: c(0x6fa47d),
            accent_yellow: c(0xb89a63),
            accent_red: c(0xc87373),
            user_bg: with_alpha(0xffffff, 0.07),
            overlay: with_alpha(0x0c0c0b, 0.48),
            selection: with_alpha(0xe4e4e7, 0.06),
            sidebar: c(0x212124),
            chrome_fg: c(0xe4e4e7),
            chrome_secondary: c(0xa1a1aa),
            chrome_muted: c(0x85858f),
            chrome_hover: with_alpha(0xe4e4e7, 0.05),
            chrome_selected: with_alpha(0xe4e4e7, 0.06),
            chrome_border: with_alpha(0xe4e4e7, 0.07),
        }
    } else {
        Palette {
            background: c(0xffffff),
            card: c(0xf7f8fa),
            muted: c(0xf0f2f5),
            hover: c(0xe8ebef),
            primary: c(0x4f73a1),
            primary_foreground: c(0xffffff),
            foreground: c(0x1f2328),
            secondary_foreground: c(0x59636e),
            muted_foreground: c(0x8c959f),
            border: with_alpha(0x1f2328, 0.11),
            border_light: with_alpha(0x1f2328, 0.17),
            divider: with_alpha(0x1f2328, 0.08),
            accent_blue: c(0x4f73a1),
            accent_green: c(0x4f7b5c),
            accent_yellow: c(0x876f47),
            accent_red: c(0xa55252),
            user_bg: c(0xf1f3f5),
            overlay: with_alpha(0x000000, 0.2),
            selection: with_alpha(0x28282c, 0.06),
            sidebar: c(0xf6f6f7),
            chrome_fg: c(0x28282c),
            chrome_secondary: c(0x686870),
            chrome_muted: c(0x81818a),
            chrome_hover: with_alpha(0x28282c, 0.05),
            chrome_selected: with_alpha(0x28282c, 0.06),
            chrome_border: with_alpha(0x28282c, 0.08),
        }
    }
}

/// Palette for the old `.chrome-scope.settings-scope` surfaces (sync dialog).
pub fn settings_palette(mode: ThemeMode) -> Palette {
    if mode.is_dark() {
        Palette {
            background: c(0x1b1b1e),
            card: c(0x1b1b1e),
            muted: c(0x27272a),
            hover: with_alpha(0xe4e4e7, 0.05),
            primary: c(0x2c9b8e),
            primary_foreground: c(0xffffff),
            foreground: c(0xe4e4e7),
            secondary_foreground: c(0xa1a1aa),
            muted_foreground: c(0x85858f),
            border: with_alpha(0xe4e4e7, 0.11),
            border_light: with_alpha(0xe4e4e7, 0.22),
            divider: with_alpha(0xe4e4e7, 0.05),
            accent_blue: c(0x2c9b8e),
            accent_green: c(0x6fa47d),
            accent_yellow: c(0xb89a63),
            accent_red: c(0xc87373),
            user_bg: with_alpha(0xffffff, 0.07),
            overlay: with_alpha(0x000000, 0.30),
            selection: c(0x343437),
            sidebar: c(0x232326),
            chrome_fg: c(0xe4e4e7),
            chrome_secondary: c(0xa1a1aa),
            chrome_muted: c(0x85858f),
            chrome_hover: with_alpha(0xe4e4e7, 0.05),
            chrome_selected: with_alpha(0xe4e4e7, 0.06),
            chrome_border: with_alpha(0xe4e4e7, 0.07),
        }
    } else {
        Palette {
            background: c(0xffffff),
            card: c(0xffffff),
            muted: c(0xf3f3f4),
            hover: with_alpha(0x28282c, 0.05),
            primary: c(0x118f83),
            primary_foreground: c(0xffffff),
            foreground: c(0x28282c),
            secondary_foreground: c(0x686870),
            muted_foreground: c(0x81818a),
            border: with_alpha(0x28282c, 0.11),
            border_light: with_alpha(0x28282c, 0.22),
            divider: with_alpha(0x28282c, 0.08),
            accent_blue: c(0x118f83),
            accent_green: c(0x4f7b5c),
            accent_yellow: c(0x876f47),
            accent_red: c(0xa55252),
            user_bg: c(0xf1f3f5),
            overlay: with_alpha(0x000000, 0.20),
            selection: c(0xe9e9ec),
            sidebar: c(0xf6f6f7),
            chrome_fg: c(0x28282c),
            chrome_secondary: c(0x686870),
            chrome_muted: c(0x81818a),
            chrome_hover: with_alpha(0x28282c, 0.05),
            chrome_selected: with_alpha(0x28282c, 0.06),
            chrome_border: with_alpha(0x28282c, 0.08),
        }
    }
}

pub fn shadow_md() -> Vec<BoxShadow> {
    vec![BoxShadow::new(
        px(0.),
        px(8.),
        with_alpha(0x000000, 0.14),
    )
    .blur_radius(px(24.))]
}

pub fn shadow_lg() -> Vec<BoxShadow> {
    vec![BoxShadow::new(
        px(0.),
        px(24.),
        with_alpha(0x000000, 0.22),
    )
    .blur_radius(px(64.))]
}

pub fn apply(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    let p = palette(mode);
    Theme::update(cx, |theme| {
        theme.font_family = ".SystemUIFont".into();
        theme.font_size = px(13.);
        theme.mono_font_family = if cfg!(target_os = "macos") {
            "Menlo".into()
        } else if cfg!(target_os = "windows") {
            "Consolas".into()
        } else {
            "monospace".into()
        };

        let colors = &mut theme.colors;
        colors.background = p.background;
        colors.foreground = p.foreground;
        colors.muted = p.muted;
        colors.muted_foreground = p.muted_foreground;
        colors.border = p.border;
        colors.input = p.background;
        colors.popover = p.card;
        colors.popover_foreground = p.foreground;
        colors.primary = p.primary;
        colors.primary_hover = p.primary.opacity(0.9);
        colors.primary_active = p.primary.opacity(0.82);
        colors.primary_foreground = c(0xffffff);
        colors.secondary = p.muted;
        colors.secondary_hover = p.hover;
        colors.secondary_active = p.hover;
        colors.secondary_foreground = p.secondary_foreground;
        colors.accent = p.hover;
        colors.accent_foreground = p.foreground;
        colors.selection = p.selection;
        colors.list = p.background;
        colors.list_hover = p.hover;
        colors.list_active = p.selection;
        colors.list_active_border = p.border_light;
        colors.list_even = p.background;
        colors.list_head = p.background;
        colors.sidebar = p.sidebar;
        colors.sidebar_foreground = p.chrome_fg;
        colors.sidebar_border = p.chrome_border;
        colors.sidebar_accent = p.chrome_selected;
        colors.sidebar_accent_foreground = p.chrome_fg;
        colors.sidebar_primary = p.primary;
        colors.sidebar_primary_foreground = c(0xffffff);
        colors.title_bar = p.sidebar;
        colors.title_bar_border = p.chrome_border;
        colors.status_bar = p.sidebar;
        colors.status_bar_border = p.chrome_border;
        colors.button = p.muted;
        colors.button_hover = p.hover;
        colors.button_active = p.hover;
        colors.button_foreground = p.foreground;
        colors.button_primary = p.primary;
        colors.button_primary_hover = p.primary.opacity(0.9);
        colors.button_primary_active = p.primary.opacity(0.82);
        colors.button_primary_foreground = c(0xffffff);
        colors.button_secondary = p.muted;
        colors.button_secondary_hover = p.hover;
        colors.button_secondary_active = p.hover;
        colors.button_secondary_foreground = p.secondary_foreground;
        colors.danger = p.accent_red;
        colors.danger_foreground = c(0xffffff);
        colors.warning = p.accent_yellow;
        colors.warning_foreground = p.foreground;
        colors.success = p.accent_green;
        colors.success_foreground = p.foreground;
        colors.info = p.accent_blue;
        colors.info_foreground = p.foreground;
        colors.ring = p.accent_blue;
        colors.link = p.accent_blue;
        colors.scrollbar = with_alpha(0x000000, 0.0);
        colors.scrollbar_thumb = p.border_light;
        colors.scrollbar_thumb_hover = p.secondary_foreground;
        colors.drop_target = p.accent_blue.opacity(0.2);
        colors.drag_border = p.accent_blue;
    });
}
