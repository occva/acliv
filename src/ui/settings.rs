use super::*;
use crate::app::*;
use crate::config::PaneLayout;
use crate::theme;

pub(crate) const SETTINGS_T: &[(&str, &str)] = &[
    ("界面语言", "Interface language"),
    ("显示", "Display"),
    ("面板", "Panes"),
    ("舒适", "Comfortable"),
    ("紧凑", "Compact"),
    ("设置", "Settings"),
    ("关闭", "Close"),
    ("通用", "General"),
    ("AI 接入", "AI access"),
    ("让 AI 搜索和阅读本机历史对话，无法修改或删除。", "Give AI read-only access to your local conversation history."),
    ("连接 AI 工具", "Connect an AI tool"),
    ("将配置粘贴到 AI 工具的 MCP 设置中。", "Paste the configuration into your AI tool’s MCP settings."),
    ("复制配置", "Copy config"),
    ("已复制，请粘贴到 AI 工具的 MCP 设置中", "Copied. Paste into your AI tool’s MCP settings."),
    ("已生成连接配置", "Configuration created"),
    ("其他 AI 工具可复用已保存的配置。", "Use your saved configuration for other AI tools."),
    ("重置密钥…", "Reset key…"),
    ("重置访问密钥？", "Reset access key?"),
    ("旧配置将立即失效，所有工具都要换用新配置。", "The old configuration will stop working immediately. Update all connected tools."),
    ("取消", "Cancel"),
    ("重置并复制", "Reset and copy"),
    ("需要访问密钥", "Require access key"),
    ("密钥包含在配置中，请妥善保存。", "The configuration includes your key. Keep it private."),
    ("本机当前用户下的所有工具都能读取对话。", "Any tool running under your local account can read conversations."),
    ("索引", "Index"),
    ("历史清理", "History cleanup"),
    ("选择清理会话", "Select conversations"),
    ("会话", "Sessions"),
    ("数据来源", "Sources"),
    ("管理各个 CLI 在本机的会话文件夹。", "Manage the session folders each CLI uses on this device."),
    ("关于", "About"),
    ("设置分页 {}", "Settings tab {}"),
    ("简化项目路径", "Shorten project paths"),
    ("侧栏仅显示项目文件夹名称", "Show only folder names in the sidebar"),
    ("显示会话 ID", "Show session ID"),
    (
        "在会话列表和详情中显示 ID",
        "Show IDs in session lists and conversation details",
    ),
    ("隐藏工具调用", "Hide tool calls"),
    (
        "展开会话过程时隐藏工具调用和结果",
        "Omit calls and results when showing process details",
    ),
    ("当前版本 · v{}", "Current version · v{}"),
    ("运行模式", "Runtime"),
    ("GPUI 桌面端", "GPUI Desktop"),
    ("平台", "Platform"),
    ("渠道", "Channel"),
    ("正在检查…", "Checking…"),
    ("正在下载…", "Downloading…"),
    ("更新已就绪", "Update ready"),
    ("检查更新", "Check for updates"),
    ("重新检查", "Check again"),
    ("最新版本：v{}", "Latest version: v{}"),
    (
        "检查或安装更新失败，可重试或打开发布页",
        "Failed to check for or install updates. Retry or open the release page.",
    ),
    (
        "检查最新桌面端 Release。",
        "Check the latest desktop release.",
    ),
    ("版本更新", "Updates"),
    ("正在检查更新…", "Checking for updates…"),
    ("已是最新版本 v{}", "Already up to date: v{}"),
    ("发现新版本 v{}", "New version available: v{}"),
    ("发布时间：{}", "Published: {}"),
    ("更新到 v{}", "Update to v{}"),
    ("打开发布页", "Open release page"),
    ("正在下载 v{}… {} / {}（{}%）", "Downloading v{}… {} / {} ({}%)"),
    ("正在下载 v{}… {}", "Downloading v{}… {}"),
    ("正在下载更新", "Downloading update"),
    ("更新 v{} 已校验并就绪", "Update v{} verified and ready"),
    (
        "重启后替换完整应用包；若新版本启动失败会自动恢复上一版本。",
        "The full app bundle will be replaced after restart; if the new version fails to start, the previous version is restored automatically.",
    ),
    ("重启并更新", "Restart and update"),
    ("更新失败（{}）", "Update failed ({})"),
    ("重试", "Retry"),
    ("下载/校验", "Download / Verify"),
    ("安装", "Install"),
    ("数据库", "Database"),
    ("项目", "Projects"),
    ("消息", "Messages"),
    ("数据库大小", "Database size"),
    ("同步状态", "Sync status"),
    (
        "{} 个会话 · {} 个项目 · {} 条消息",
        "{} sessions · {} projects · {} messages",
    ),
    ("其他（{}）", "Other ({})"),
    ("同步中…", "Syncing…"),
    ("同步", "Sync"),
    ("重建中…", "Rebuilding…"),
    ("重建", "Rebuild"),
    ("环境变量", "Environment"),
    ("手动", "Manual"),
    ("默认", "Default"),
    ("不可用", "Unavailable"),
    ("复制路径", "Copy path"),
    ("已复制 Provider 路径", "Provider path copied"),
    ("在{}中打开", "Open in {}"),
    ("编辑路径", "Edit path"),
    ("重置为默认路径", "Reset to default path"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(SETTINGS_T, zh)
}

fn settings_action<F>(
    id: &'static str,
    label: &'static str,
    icon: Option<UiIcon>,
    enabled: bool,
    p: theme::Palette,
    cx: &mut Context<PrototypeApp>,
    handler: F,
) -> impl IntoElement
where
    F: Fn(&mut PrototypeApp, &mut Context<PrototypeApp>) + 'static,
{
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .h(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(6.))
        .border_1()
        .border_color(p.border)
        .bg(p.muted)
        .px(px(12.))
        .text_size(px(12.))
        .line_height(px(17.4))
        .text_color(p.foreground)
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.border_color(p.border_light))
        })
        .when(!enabled, |button| button.opacity(0.5))
        .on_click(cx.listener(move |this, _, _, cx| {
            if enabled {
                handler(this, cx);
            }
        }))
        .when_some(icon, |button, icon| button.child(Icon::new(icon).with_size(px(12.))))
        .child(label)
}

fn about_meta(label: &str, value: &str, p: theme::Palette) -> impl IntoElement {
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
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(20.8))
                .font_weight(FontWeight::MEDIUM)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(value.to_string()),
        )
}

fn settings_tab_icon(tab: SettingsTab) -> UiIcon {
    match tab {
        SettingsTab::General => UiIcon::Settings2,
        SettingsTab::Overview => UiIcon::HardDrive,
        SettingsTab::Cleanup => UiIcon::Trash2,
        SettingsTab::Sessions => UiIcon::MessageSquare,
        SettingsTab::Providers => UiIcon::FolderOpen,
        SettingsTab::Mcp => UiIcon::Sparkles,
        SettingsTab::About => UiIcon::Info,
    }
}

impl PrototypeApp {
    pub(crate) fn render_settings_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let tabs = [
            (SettingsTab::General, "通用"),
            (SettingsTab::Overview, "索引"),
            (SettingsTab::Cleanup, "历史清理"),
            (SettingsTab::Sessions, "会话"),
            (SettingsTab::Providers, "数据来源"),
            (SettingsTab::Mcp, "AI 接入"),
            (SettingsTab::About, "关于"),
        ];
        let current_title =
            if self.settings_tab == SettingsTab::Cleanup && self.cleanup_scan.is_some() {
                t("选择清理会话")
            } else {
                tabs.iter()
                    .find(|(tab, _)| *tab == self.settings_tab)
                    .map(|(_, title)| t(title))
                    .unwrap_or(t("设置"))
            };

        modal_overlay(p, cx).child(
            div()
                .id("settings-modal")
                .text_size(px(13.))
                .line_height(relative(1.6))
                .occlude()
                .w(px(960.))
                .max_w_full()
                .h(px(700.))
                .max_h_full()
                .flex()
                .rounded(px(14.))
                .border_1()
                .border_color(p.border)
                .bg(p.background)
                .text_color(p.foreground)
                .shadow(theme::shadow_lg())
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if this.cleanup_picker.is_some() {
                            this.close_cleanup_calendar(cx);
                        }
                        if this.library_provider_menu_open
                            || this.library_project_menu_open
                            || this.provider_path_menu_open.is_some()
                            || this.settings_locale_menu_open
                        {
                            this.library_provider_menu_open = false;
                            this.library_project_menu_open = false;
                            this.provider_path_menu_open = None;
                            this.settings_locale_menu_open = false;
                            cx.notify();
                        }
                    }),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
                .key_context("AclivModal")
                .on_key_down(cx.listener(Self::on_modal_key_down))
                .child(
                    div()
                        .w(px(200.))
                        .flex_none()
                        .h_full()
                        .flex()
                        .flex_col()
                        .rounded_l(px(14.))
                        .border_r_1()
                        .border_color(p.border)
                        .bg(p.background)
                        .child(
                            div()
                                .h(px(40.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .px(px(20.))
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(24.))
                                .child(t("设置")),
                        )
                        .child(
                            div()
                                .id("settings-nav")
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_h_0()
                                .gap(px(2.))
                                .overflow_y_scroll()
                                .px(px(10.))
                                .pb(px(10.))
                                .children(tabs.into_iter().map(|(tab, title)| {
                                    let active = self.settings_tab == tab;
                                    let tab_icon = settings_tab_icon(tab);
                                    div()
                                        .id(ElementId::Name(format!("settings-tab-{title}").into()))
                                        .role(Role::Button)
                                        .aria_selected(active)
                                        .aria_label(i18n::format(
                                            SETTINGS_T,
                                            "设置分页 {}",
                                            &[&t(title)],
                                        ))
                                        .h(px(32.))
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .gap(px(10.))
                                        .rounded(px(10.))
                                        .px(px(10.))
                                        .text_size(px(14.))
                                        .cursor_pointer()
                                        .line_height(px(20.))
                                        .when(tab == SettingsTab::About, |row| row.mt_auto())
                                        .when(active, |row| {
                                            row.bg(p.muted).font_weight(FontWeight::MEDIUM)
                                        })
                                        .hover(move |style| style.bg(p.muted))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_settings_tab(tab, cx);
                                        }))
                                        .child(
                                            Icon::new(tab_icon)
                                                .with_size(px(16.))
                                                .text_color(p.foreground),
                                        )
                                        .child(t(title))
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap(px(12.))
                                .px(px(24.))
                                .pt(px(24.))
                                .pb(px(16.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(18.))
                                                .line_height(px(24.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(current_title),
                                        )
                                        .when(
                                            self.settings_tab == SettingsTab::Providers,
                                            |header| {
                                                header.child(
                                                    div()
                                                        .mt(px(4.))
                                                        .text_size(px(12.))
                                                        .line_height(px(17.4))
                                                        .text_color(p.secondary_foreground)
                                                        .child(t(
                                                            "管理各个 CLI 在本机的会话文件夹。",
                                                        )),
                                                )
                                            },
                                        ),
                                )
                                .child(
                                    div()
                                        .id("settings-close")
                                        .aria_label(t("关闭"))
                                        .flex_none()
                                        .size(px(24.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .text_color(p.secondary_foreground)
                                        .hover(move |style| {
                                            style.bg(p.muted).text_color(p.foreground)
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_modal(window, cx);
                                        }))
                                        .child(Icon::new(UiIcon::X).with_size(px(15.))),
                                ),
                        )
                        .child(self.render_settings_body(cx)),
                ),
        )
    }

    pub(crate) fn render_settings_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::settings_palette(cx.theme().mode);
        let body = match self.settings_tab {
            SettingsTab::General => div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(
                    div()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.card)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .min_h(px(44.))
                        .px(px(16.))
                        .py(px(8.))
                        .text_size(px(14.))
                        .child(t("界面语言"))
                        .child(
                            div()
                                .relative()
                                .child(
                                    div()
                                        .id("settings-language")
                                        .aria_label(t("界面语言"))
                                        .h(px(28.))
                                        .w(px(112.))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(if self.settings_locale_menu_open {
                                            p.border_light
                                        } else {
                                            p.border
                                        })
                                        .bg(if self.settings_locale_menu_open {
                                            p.background
                                        } else {
                                            p.muted
                                        })
                                        .px(px(10.))
                                        .text_size(px(13.))
                                        .cursor_pointer()
                                        .hover(move |style| style.border_color(p.border_light))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.settings_locale_menu_open =
                                                !this.settings_locale_menu_open;
                                            this.library_provider_menu_open = false;
                                            this.library_project_menu_open = false;
                                            this.provider_path_menu_open = None;
                                            cx.notify();
                                        }))
                                        .child(self.locale.native_name())
                                        .child(
                                            Icon::new(if self.settings_locale_menu_open {
                                                UiIcon::ChevronUp
                                            } else {
                                                UiIcon::ChevronDown
                                            })
                                            .with_size(px(13.))
                                            .text_color(p.secondary_foreground),
                                        ),
                                )
                                .when(self.settings_locale_menu_open, |anchor| {
                                    anchor.child(deferred(
                                        div()
                                            .id("settings-language-menu")
                                            .occlude()
                                            .absolute()
                                            .top(px(32.))
                                            .right_0()
                                            .w(px(128.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(p.border)
                                            .bg(p.card)
                                            .p(px(4.))
                                            .shadow(theme::shadow_md())
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation()
                                            })
                                            .children(Locale::ALL.into_iter().map(|option| {
                                                let selected = self.locale == option;
                                                div()
                                                    .id(ElementId::Name(
                                                        format!(
                                                            "settings-language-{}",
                                                            option.code()
                                                        )
                                                        .into(),
                                                    ))
                                                    .min_h(px(32.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(8.))
                                                    .rounded(px(6.))
                                                    .px(px(8.))
                                                    .text_size(px(13.))
                                                    .cursor_pointer()
                                                    .when(selected, |row| {
                                                        row.bg(p.selection)
                                                            .font_weight(FontWeight::MEDIUM)
                                                    })
                                                    .when(!selected, |row| {
                                                        row.hover(move |style| style.bg(p.hover))
                                                    })
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.select_locale(option, window, cx);
                                                        },
                                                    ))
                                                    .child(option.native_name())
                                                    .when(selected, |row| {
                                                        row.child(
                                                            Icon::new(UiIcon::Check)
                                                                .with_size(px(14.))
                                                                .text_color(p.foreground),
                                                        )
                                                    })
                                            })),
                                    ))
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(px(8.))
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.secondary_foreground)
                                .child(t("显示")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_shrink_0()
                                .rounded(px(10.))
                                .border_1()
                                .border_color(p.border)
                                .bg(p.card)
                                .overflow_hidden()
                                .child(self.render_pane_layout_setting(cx))
                                .child(self.render_setting_switch(
                                    "compact-paths",
                                    t("简化项目路径"),
                                    t("侧栏仅显示项目文件夹名称"),
                                    self.compact_project_paths,
                                    |this, cx| {
                                        this.compact_project_paths = !this.compact_project_paths;
                                        this.save_ui();
                                        cx.notify();
                                    },
                                    cx,
                                ))
                                .child(self.render_setting_switch(
                                    "hide-tool-calls",
                                    t("隐藏工具调用"),
                                    t("展开会话过程时隐藏工具调用和结果"),
                                    self.hide_tool_calls,
                                    |this, cx| {
                                        this.toggle_hide_tool_calls(cx);
                                    },
                                    cx,
                                ))
                                .child(self.render_setting_switch(
                                    "show-session-ids",
                                    t("显示会话 ID"),
                                    t("在会话列表和详情中显示 ID"),
                                    self.show_session_ids,
                                    |this, cx| {
                                        this.show_session_ids = !this.show_session_ids;
                                        this.save_ui();
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                )
                .into_any_element(),
            SettingsTab::Overview => self.render_settings_overview(cx).into_any_element(),
            SettingsTab::Cleanup => self.render_settings_cleanup(cx).into_any_element(),
            SettingsTab::Sessions => return self.render_settings_sessions(cx).into_any_element(),
            SettingsTab::Providers => self.render_settings_providers(cx).into_any_element(),
            SettingsTab::Mcp => self.render_settings_mcp(cx).into_any_element(),
            SettingsTab::About => self.render_settings_about(cx),
        };
        div()
            .id(("settings-body", self.settings_tab as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .px(px(24.))
            .pb(px(24.))
            .child(body)
            .into_any_element()
    }

    fn render_settings_mcp(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let required = self.mcp_auth.required;
        let has_key = required && self.mcp_auth.configured();
        let confirming = has_key && self.confirm_mcp_reset;
        let (title, hint, action, icon) = if confirming {
            (
                t("重置访问密钥？"),
                t("旧配置将立即失效，所有工具都要换用新配置。"),
                t("重置并复制"),
                UiIcon::Copy,
            )
        } else if has_key {
            (
                t("已生成连接配置"),
                t("其他 AI 工具可复用已保存的配置。"),
                t("重置密钥…"),
                UiIcon::RotateCcw,
            )
        } else {
            (
                t("连接 AI 工具"),
                t("将配置粘贴到 AI 工具的 MCP 设置中。"),
                t("复制配置"),
                UiIcon::Copy,
            )
        };
        let note = |text| {
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(p.secondary_foreground)
                .child(text)
        };
        let connection = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .py(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(14.)).child(title))
                    .child(note(hint).when(confirming, |hint| hint.text_color(p.accent_red))),
            )
            .when(confirming, |row| {
                row.child(settings_action(
                    "mcp-cancel-reset",
                    t("取消"),
                    None,
                    true,
                    p,
                    cx,
                    |this, cx| {
                        this.confirm_mcp_reset = false;
                        cx.notify();
                    },
                ))
            })
            .child(settings_action(
                "mcp-copy-config",
                action,
                Some(icon),
                true,
                p,
                cx,
                move |this, cx| {
                    if has_key && !confirming {
                        this.confirm_mcp_reset = true;
                    } else {
                        match this.mcp_auth.client_config() {
                            Ok(config) => {
                                this.confirm_mcp_reset = false;
                                this.copy_text(config, t("已复制，请粘贴到 AI 工具的 MCP 设置中"), cx);
                            }
                            Err(error) => this.show_toast(format!("MCP: {error}"), true, cx),
                        }
                    }
                    cx.notify();
                },
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(note(t("让 AI 搜索和阅读本机历史对话，无法修改或删除。")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .child(connection)
                    .child(self.render_setting_switch(
                        "mcp-auth",
                        t("需要访问密钥"),
                        if required {
                            t("密钥包含在配置中，请妥善保存。")
                        } else {
                            t("本机当前用户下的所有工具都能读取对话。")
                        },
                        required,
                        |this, cx| {
                            this.confirm_mcp_reset = false;
                            if let Err(error) = this.mcp_auth.toggle() {
                                this.show_toast(format!("MCP: {error}"), true, cx);
                            }
                            cx.notify();
                        },
                        cx,
                    )),
            )
    }

    pub(crate) fn render_settings_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::settings_palette(cx.theme().mode);
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .p(px(16.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .relative()
                                    .size(px(48.))
                                    .flex_none()
                                    .child(div().absolute().inset(px(5.)).rounded(px(9.)).shadow(
                                        vec![BoxShadow::new(
                                                px(0.),
                                                px(1.),
                                                rgb(0).opacity(0.22).into(),
                                            )
                                            .blur_radius(px(6.))],
                                    ))
                                    .child(app_icon(48.)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(16.))
                                            .line_height(px(25.6))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("ACLIV"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .line_height(px(17.4))
                                            .text_color(p.secondary_foreground)
                                            .child(i18n::format(
                                                SETTINGS_T,
                                                "当前版本 · v{}",
                                                &[&env!("CARGO_PKG_VERSION")],
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .pt(px(12.))
                            .border_t_1()
                            .border_color(p.border)
                            .child(about_meta(t("运行模式"), t("GPUI 桌面端"), p))
                            .child(about_meta(
                                t("平台"),
                                &format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH),
                                p,
                            ))
                            .child(about_meta(t("渠道"), "desktop-release", p)),
                    ),
            )
            .child(self.render_update_card(cx))
            .into_any_element()
    }

    pub(crate) fn render_update_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::settings_palette(cx.theme().mode);
        let busy = matches!(
            self.update_state,
            UpdateUiState::Checking | UpdateUiState::Downloading(_, _) | UpdateUiState::Ready(_)
        );
        let button_label = match self.update_state {
            UpdateUiState::Checking => t("正在检查…"),
            UpdateUiState::Downloading(_, _) => t("正在下载…"),
            UpdateUiState::Ready(_) => t("更新已就绪"),
            UpdateUiState::Idle => t("检查更新"),
            _ => t("重新检查"),
        };
        let hint = match &self.update_state {
            UpdateUiState::Available(info) => {
                i18n::format(SETTINGS_T, "最新版本：v{}", &[&info.version])
            }
            UpdateUiState::Current(latest) => i18n::format(SETTINGS_T, "最新版本：v{}", &[latest]),
            UpdateUiState::Error { .. } => t("检查或安装更新失败，可重试或打开发布页").to_string(),
            _ => t("检查最新桌面端 Release。").to_string(),
        };

        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(10.))
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .line_height(px(20.3))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(t("版本更新")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(17.4))
                                    .text_color(p.secondary_foreground)
                                    .child(hint),
                            ),
                    )
                    .child(settings_action(
                        "update-check",
                        button_label,
                        Some(UiIcon::RotateCw),
                        !busy,
                        p,
                        cx,
                        Self::check_updates,
                    )),
            );

        let body: Option<AnyElement> = match &self.update_state {
            UpdateUiState::Idle => None,
            UpdateUiState::Checking => Some(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.accent_blue.opacity(0.3))
                    .bg(p.accent_blue.opacity(0.1))
                    .p(px(12.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(t("正在检查更新…")),
                    )
                    .into_any_element(),
            ),
            UpdateUiState::Current(latest) => Some(
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.accent_green.opacity(0.35))
                    .bg(p.accent_green.opacity(0.1))
                    .p(px(12.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::format(SETTINGS_T, "已是最新版本 v{}", &[latest])),
                    )
                    .into_any_element(),
            ),
            UpdateUiState::Available(info) => {
                let version = info.version.clone();
                let url = format!("https://github.com/occva/acliv/releases/tag/v{}", version);
                let notes = info
                    .notes
                    .as_deref()
                    .map(|v| v.trim().chars().take(600).collect::<String>())
                    .filter(|v| !v.is_empty());
                let mut box_ = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.accent_blue.opacity(0.35))
                    .bg(p.accent_blue.opacity(0.1))
                    .p(px(12.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::format(SETTINGS_T, "发现新版本 v{}", &[&version])),
                    );
                if let Some(date) = info.pub_date.as_deref().filter(|v| !v.trim().is_empty()) {
                    box_ = box_.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(i18n::format(SETTINGS_T, "发布时间：{}", &[&date.trim()])),
                    );
                }
                if let Some(notes) = notes {
                    box_ = box_.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(notes),
                    );
                }
                Some(
                    box_.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Button::new("update-install")
                                    .primary()
                                    .small()
                                    .label(i18n::format(SETTINGS_T, "更新到 v{}", &[&version]))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.install_update(cx)),
                                    ),
                            )
                            .child(
                                Button::new("update-open-release")
                                    .small()
                                    .label(t("打开发布页"))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.open_url(&url);
                                    })),
                            ),
                    )
                    .into_any_element(),
                )
            }
            UpdateUiState::Downloading(info, downloaded) => {
                let version = info.version.clone();
                let downloaded = *downloaded;
                let total = info.size.unwrap_or(0);
                let fraction = if total > 0 {
                    (downloaded as f32 / total as f32).clamp(0., 1.)
                } else {
                    0.
                };
                let progress_text = if total > 0 {
                    i18n::format(
                        SETTINGS_T,
                        "正在下载 v{}… {} / {}（{}%）",
                        &[
                            &version,
                            &format_bytes(downloaded),
                            &format_bytes(total),
                            &((fraction * 100.).round() as u32),
                        ],
                    )
                } else {
                    i18n::format(
                        SETTINGS_T,
                        "正在下载 v{}… {}",
                        &[&version, &format_bytes(downloaded)],
                    )
                };
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(p.accent_blue.opacity(0.35))
                        .bg(p.accent_blue.opacity(0.1))
                        .p(px(12.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t("正在下载更新")),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(p.secondary_foreground)
                                .child(progress_text),
                        )
                        .child(
                            div()
                                .w(px(360.))
                                .h(px(6.))
                                .rounded_full()
                                .bg(p.foreground.opacity(0.1))
                                .child(
                                    div()
                                        .h_full()
                                        .w(px(360. * fraction))
                                        .rounded_full()
                                        .bg(p.primary),
                                ),
                        )
                        .into_any_element(),
                )
            }
            UpdateUiState::Ready(staged) => {
                let version = staged.version.clone();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(p.accent_green.opacity(0.35))
                        .bg(p.accent_green.opacity(0.1))
                        .p(px(12.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(i18n::format(
                                    SETTINGS_T,
                                    "更新 v{} 已校验并就绪",
                                    &[&version],
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(p.secondary_foreground)
                                .child(t(
                                    "重启后替换完整应用包；若新版本启动失败会自动恢复上一版本。",
                                )),
                        )
                        .child(
                            Button::new("update-restart")
                                .primary()
                                .small()
                                .label(t("重启并更新"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.restart_for_update(cx)),
                                ),
                        )
                        .into_any_element(),
                )
            }
            UpdateUiState::Error {
                stage,
                message,
                retry,
            } => {
                let stage = *stage;
                let message = message.clone();
                let can_retry = retry.is_some();
                let mut box_ = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.accent_red.opacity(0.35))
                    .bg(p.accent_red.opacity(0.1))
                    .p(px(12.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::format(SETTINGS_T, "更新失败（{}）", &[&t(stage)])),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(message),
                    );
                if can_retry {
                    box_ = box_.child(
                        Button::new("update-retry")
                            .primary()
                            .small()
                            .label(t("重试"))
                            .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                    );
                }
                Some(box_.into_any_element())
            }
        };

        if let Some(body) = body {
            card = card.child(body);
        }
        card.into_any_element()
    }

    pub(crate) fn render_pane_layout_setting(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        div()
            .id("pane-layout-setting")
            .min_h(px(58.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .px(px(16.))
            .py(px(8.))
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .child(t("面板")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.muted)
                    .p(px(2.))
                    .children(
                        [PaneLayout::Comfortable, PaneLayout::Compact].map(|layout| {
                            let selected = self.pane_layout == layout;
                            let label = match layout {
                                PaneLayout::Comfortable => t("舒适"),
                                PaneLayout::Compact => t("紧凑"),
                            };
                            div()
                                .id(ElementId::Name(
                                    format!("pane-layout-{}", layout.code()).into(),
                                ))
                                .aria_label(label)
                                .aria_selected(selected)
                                .min_w(px(if self.locale == Locale::Zh { 52. } else { 106. }))
                                .text_center()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(if selected { p.border } else { p.muted })
                                .px(px(12.))
                                .py(px(4.))
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .cursor_pointer()
                                .when(selected, |option| {
                                    option
                                        .bg(p.background)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.foreground)
                                })
                                .when(!selected, |option| {
                                    option
                                        .text_color(p.secondary_foreground)
                                        .hover(move |style| style.text_color(p.foreground))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_pane_layout(layout, cx);
                                }))
                                .child(label)
                        }),
                    ),
            )
    }

    pub(crate) fn render_setting_switch(
        &self,
        id: &'static str,
        label: &'static str,
        hint: &'static str,
        checked: bool,
        toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        div()
            .id(id)
            .role(Role::Switch)
            .aria_label(label)
            .aria_toggled(if checked { Toggled::True } else { Toggled::False })
            .min_h(px(58.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .px(px(16.))
            .py(px(8.))
            .border_t_1()
            .border_color(p.border)
            .cursor_pointer()
            .hover(move |style| style.bg(p.hover))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(14.)).line_height(px(20.)).child(label))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(hint),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(34.))
                    .h(px(20.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .px(px(2.))
                    .when(checked, |switch| switch.justify_end().bg(p.primary))
                    .when(!checked, |switch| {
                        switch.justify_start().bg(p.foreground.opacity(0.2))
                    })
                    .child(
                        div()
                            .size(px(16.))
                            .shadow(vec![BoxShadow::new(
                                px(0.),
                                px(1.),
                                rgb(0).opacity(0.1).into(),
                            )
                            .blur_radius(px(2.))])
                            .rounded_full()
                            .bg(rgb(0xffffff)),
                    ),
            )
    }

    pub(crate) fn render_settings_overview(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let (sessions, messages, projects, db_size, db_path, status_sources) =
            match &self.index_status {
                Some(Ok(status)) => (
                    status.sessions_count,
                    status.messages_count,
                    status.projects_count,
                    status
                        .db_size_bytes
                        .max(0)
                        .try_into()
                        .map(format_bytes)
                        .unwrap_or_else(|_| "—".into()),
                    status.db_path.clone(),
                    status.sources.clone(),
                ),
                Some(Err(_)) | None => (
                    0,
                    0,
                    0,
                    "—".into(),
                    paths::get_search_db_path().display().to_string(),
                    Vec::new(),
                ),
            };
        let busy = self.index_busy.is_some();
        let has_sources = !status_sources.is_empty();
        let (primary_sources, other_sources): (Vec<_>, Vec<_>) =
            status_sources.into_iter().partition(|source| {
                self.provider_is_local(&source.provider_id)
                    || self.selected_source.as_deref() == Some(source.provider_id.as_str())
            });
        let show_other = self.overview_other_sources_expanded;

        let source_row = |source: search_index::types::SearchIndexSourceStat, divider: bool| {
            div()
                .when(divider, |row| row.border_t_1().border_color(p.border))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(px(12.))
                .gap_y(px(2.))
                .px(px(16.))
                .py(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(source_icon(
                            Some(&source.provider_id),
                            self.is_dark,
                            16.,
                            p.secondary_foreground,
                        ))
                        .child(self.provider_name(&source.provider_id)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(17.4))
                        .text_color(p.secondary_foreground)
                        .child(i18n::format(
                            SETTINGS_T,
                            "{} 个会话 · {} 个项目 · {} 条消息",
                            &[
                                &source.sessions_count,
                                &source.projects_count,
                                &source.messages_count,
                            ],
                        )),
                )
        };

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .p(px(16.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(17.4))
                                    .text_color(p.secondary_foreground)
                                    .child(t("数据库")),
                            )
                            .child(div().text_size(px(14.)).line_height(px(20.)).child(db_path)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(16.))
                            .pt(px(16.))
                            .border_t_1()
                            .border_color(p.border)
                            .child(stat_block(t("项目"), projects.to_string(), p))
                            .child(stat_block(t("会话"), sessions.to_string(), p))
                            .child(stat_block(t("消息"), messages.to_string(), p))
                            .child(stat_block(t("数据库大小"), db_size, p)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .px(px(16.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(t("同步状态")),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(self.sync_status.clone()),
                    ),
            )
            .when(has_sources, |body| {
                body.child(
                    div()
                        .flex()
                        .flex_col()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.card)
                        .overflow_hidden()
                        .children(
                            primary_sources
                                .into_iter()
                                .enumerate()
                                .map(|(index, source)| source_row(source, index > 0)),
                        )
                        .when(!other_sources.is_empty(), |group| {
                            group.child(
                                div()
                                    .id("overview-other-sources")
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .h(px(32.))
                                    .px(px(16.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .text_size(px(12.))
                                    .line_height(px(17.4))
                                    .text_color(p.secondary_foreground)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.muted).text_color(p.foreground))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.overview_other_sources_expanded =
                                            !this.overview_other_sources_expanded;
                                        cx.notify();
                                    }))
                                    .child(i18n::format(
                                        SETTINGS_T,
                                        "其他（{}）",
                                        &[&other_sources.len()],
                                    ))
                                    .child(
                                        Icon::new(if show_other {
                                            UiIcon::ChevronUp
                                        } else {
                                            UiIcon::ChevronDown
                                        })
                                        .with_size(px(13.))
                                        .text_color(p.secondary_foreground),
                                    ),
                            )
                        })
                        .when(show_other, |group| {
                            group.children(
                                other_sources
                                    .into_iter()
                                    .map(|source| source_row(source, true)),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(settings_action(
                        "refresh-index",
                        if self.index_busy.as_deref() == Some(app_t("正在增量同步…")) {
                            t("同步中…")
                        } else {
                            t("同步")
                        },
                        None,
                        !busy,
                        p,
                        cx,
                        |this, cx| this.run_index_action("refresh", cx),
                    ))
                    .child(settings_action(
                        "rebuild-index",
                        if self.index_busy.as_deref() == Some(app_t("正在重建索引…")) {
                            t("重建中…")
                        } else {
                            t("重建")
                        },
                        None,
                        !busy,
                        p,
                        cx,
                        |this, cx| this.run_index_action("rebuild", cx),
                    ))
                    .child(settings_action(
                        "open-cleanup-tab",
                        t("历史清理"),
                        None,
                        true,
                        p,
                        cx,
                        |this, cx| this.set_settings_tab(SettingsTab::Cleanup, cx),
                    ))
                    .when_some(self.index_action_message.clone(), |row, (ok, message)| {
                        row.child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(if ok { p.accent_green } else { p.accent_red })
                                .child(message),
                        )
                    }),
            )
    }

    pub(crate) fn render_settings_providers(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let (primary_paths, other_paths): (Vec<_>, Vec<_>) = self
            .provider_paths
            .iter()
            .partition(|path| path.exists && path.readable);
        let show_other = self.provider_paths_other_expanded;

        let mut render_row = |(index, path): (usize, &paths::ProviderPathInfo)| -> AnyElement {
            let source = match path.source.as_str() {
                "env" => t("环境变量"),
                "config" => t("手动"),
                _ => t("默认"),
            };
            let readable = path.exists && path.readable;
            let editable = path.source.as_str() != "env";
            let provider_id = path.provider_id.clone();
            let provider_name = path.name.clone();
            let provider_path = path.path.clone();
            let override_path = path.override_path.clone();
            let menu_open = self.provider_path_menu_open.as_deref() == Some(&provider_id);
            let row_id = format!("provider-row-{}", path.provider_id);

            let row = div()
                .id(row_id)
                .flex()
                .flex_col()
                .px(px(14.))
                .py(px(10.))
                .when(index > 0, |row| row.border_t_1().border_color(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(source_icon(
                            Some(&provider_id),
                            self.is_dark,
                            18.,
                            p.secondary_foreground,
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_x(px(8.))
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(provider_name.clone())
                                        .when(!readable, |title| {
                                            title.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.))
                                                    .text_size(px(12.))
                                                    .line_height(px(17.4))
                                                    .font_weight(FontWeight::NORMAL)
                                                    .text_color(p.accent_red)
                                                    .child(
                                                        Icon::new(UiIcon::CircleAlert)
                                                            .with_size(px(12.)),
                                                    )
                                                    .child(t("不可用")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .mt(px(2.))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.))
                                        .line_height(px(17.4))
                                        .text_color(p.secondary_foreground)
                                        .text_ellipsis()
                                        .child(provider_path.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(p.secondary_foreground)
                                .child(source),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    div()
                                        .id(format!("provider-actions-{}", path.provider_id))
                                        .size(px(28.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .text_color(if menu_open {
                                            p.foreground
                                        } else {
                                            p.secondary_foreground
                                        })
                                        .when(menu_open, |button| button.bg(p.muted))
                                        .hover(move |style| {
                                            style.bg(p.hover).text_color(p.foreground)
                                        })
                                        .on_click(cx.listener({
                                            let provider_id = provider_id.clone();
                                            move |this, _, _, cx| {
                                                this.provider_path_menu_open =
                                                    if this.provider_path_menu_open.as_deref()
                                                        == Some(provider_id.as_str())
                                                    {
                                                        None
                                                    } else {
                                                        Some(provider_id.clone())
                                                    };
                                                cx.notify();
                                            }
                                        }))
                                        .child(Icon::new(UiIcon::Ellipsis).with_size(px(17.))),
                                )
                                .when(menu_open, |anchor| {
                                    let copy_id = provider_path.clone();
                                    let open_path = provider_path.clone();
                                    let edit_id = provider_id.clone();
                                    let edit_name = provider_name.clone();
                                    let edit_path = override_path
                                        .clone()
                                        .unwrap_or_else(|| provider_path.clone());
                                    let reset_id = provider_id.clone();
                                    let reset_name = provider_name.clone();
                                    let can_reset = path.source.as_str() == "config";
                                    let menu_item =
                                        |id: &'static str,
                                         icon: UiIcon,
                                         label: String|
                                         -> Stateful<Div> {
                                            div()
                                                .id(id)
                                                .h(px(32.))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .rounded(px(6.))
                                                .px(px(10.))
                                                .text_size(px(13.))
                                                .cursor_pointer()
                                                .hover(move |style| style.bg(p.hover))
                                                .child(
                                                    Icon::new(icon)
                                                        .with_size(px(14.))
                                                        .text_color(p.secondary_foreground),
                                                )
                                                .child(label)
                                        };
                                    let menu =
                                        div()
                                            .id(format!("provider-menu-{}", provider_id))
                                            .occlude()
                                            .absolute()
                                            .top(px(32.))
                                            .right_0()
                                            .min_w(px(160.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(p.border)
                                            .bg(p.card)
                                            .shadow(theme::shadow_md())
                                            .p(px(4.))
                                            .child(
                                                menu_item(
                                                    "provider-copy-path",
                                                    UiIcon::Copy,
                                                    t("复制路径").to_string(),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.provider_path_menu_open = None;
                                                    this.copy_text(
                                                        copy_id.clone(),
                                                        t("已复制 Provider 路径"),
                                                        cx,
                                                    );
                                                })),
                                            )
                                            .child(
                                                menu_item(
                                                    "provider-open-folder",
                                                    UiIcon::FolderOpen,
                                                    i18n::format(
                                                        SETTINGS_T,
                                                        "在{}中打开",
                                                        &[&crate::platform::file_manager_name()],
                                                    ),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.provider_path_menu_open = None;
                                                    this.open_folder(open_path.clone(), cx);
                                                })),
                                            )
                                            .when(editable, |menu| {
                                                menu.child(
                                                    menu_item(
                                                        "edit-provider",
                                                        UiIcon::Pencil,
                                                        t("编辑路径").to_string(),
                                                    )
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.provider_path_menu_open = None;
                                                            this.open_provider_edit(
                                                                edit_id.clone(),
                                                                edit_name.clone(),
                                                                edit_path.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                            })
                                            .when(can_reset, |menu| {
                                                menu.child(
                                                    menu_item(
                                                        "reset-provider",
                                                        UiIcon::RotateCcw,
                                                        t("重置为默认路径").to_string(),
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.provider_path_menu_open = None;
                                                        this.reset_provider_path(
                                                            reset_id.clone(),
                                                            reset_name.clone(),
                                                            cx,
                                                        );
                                                    })),
                                                )
                                            });
                                    anchor.child(deferred(menu))
                                }),
                        ),
                );
            row.into_any_element()
        };
        let mut body = div().flex().flex_col().flex_shrink_0().gap(px(20.));
        let rows: Vec<AnyElement> = primary_paths
            .iter()
            .copied()
            .enumerate()
            .map(&mut render_row)
            .collect();
        if !rows.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .overflow_hidden()
                    .children(rows),
            );
        }
        if !other_paths.is_empty() {
            let other_rows: Vec<AnyElement> = if show_other {
                other_paths
                    .iter()
                    .copied()
                    .enumerate()
                    .map(&mut render_row)
                    .collect()
            } else {
                Vec::new()
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("other-provider-paths")
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .justify_start()
                            .gap(px(6.))
                            .rounded(px(6.))
                            .px(px(4.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.secondary_foreground)
                            .cursor_pointer()
                            .hover(move |style| style.text_color(p.foreground))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.provider_paths_other_expanded =
                                    !this.provider_paths_other_expanded;
                                this.provider_path_menu_open = None;
                                cx.notify();
                            }))
                            .child(
                                Icon::new(if show_other {
                                    UiIcon::ChevronDown
                                } else {
                                    UiIcon::ChevronRight
                                })
                                .with_size(px(13.)),
                            )
                            .child(i18n::format(
                                SETTINGS_T,
                                "其他（{}）",
                                &[&other_paths.len()],
                            )),
                    )
                    .when(show_other, |section| {
                        section.child(
                            div()
                                .flex()
                                .flex_col()
                                .rounded(px(10.))
                                .border_1()
                                .border_color(p.border)
                                .bg(p.card)
                                .overflow_hidden()
                                .children(other_rows),
                        )
                    }),
            );
        }
        body
    }
}
