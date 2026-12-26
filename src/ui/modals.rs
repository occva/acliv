use super::*;
use super::markdown::cached_mermaid_image;
use crate::app::*;
use crate::theme;

const MODALS_T: &[(&str, &str)] = &[
    ("编辑 {} 路径", "Edit {} path"),
    ("关闭", "Close"),
    ("目录路径", "Directory path"),
    ("Provider 路径", "Provider path"),
    ("选择文件夹", "Choose folder"),
    ("取消", "Cancel"),
    ("保存", "Save"),
    ("删除会话", "Delete conversation"),
    ("该操作会删除 ACLIV 保留的索引副本，无法恢复。", "This permanently deletes the indexed copy retained by ACLIV."),
    (
        "该操作会删除本地会话文件并清理索引，无法恢复。",
        "This will delete the local session file and clean its index, and cannot be undone.",
    ),
    (
        "同时删除本地文件：{} 个文件（{}）",
        "Also delete local files: {} files ({})",
    ),
    ("仅清理 ACLIV 索引", "ACLIV index only"),
    ("确认清理历史对话", "Confirm history cleanup"),
    (
        "清理后将无法恢复；会再次校验候选会话。",
        "Cleanup cannot be undone; candidate conversations will be verified again.",
    ),
    ("已选 {} 个会话 · {}", "{} conversations selected · {}"),
    ("确认删除", "Confirm delete"),
    ("Mermaid 图表渲染失败", "Mermaid diagram failed to render"),
    ("关闭 Mermaid 图表", "Close Mermaid diagram"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(MODALS_T, zh)
}

impl PrototypeApp {
    pub(crate) fn render_provider_edit_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        modal_overlay(p, cx).child(
            div()
                .id("provider-edit-modal")
                .occlude()
                .w(px(560.))
                .flex()
                .flex_col()
                .gap_4()
                .rounded(px(14.))
                .border_1()
                .border_color(p.border)
                .bg(p.background)
                .shadow(theme::shadow_lg())
                .text_color(p.foreground)
                .p_6()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .key_context("AclivModal")
                .on_key_down(cx.listener(Self::on_modal_key_down))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(i18n::format(
                                    MODALS_T,
                                    "编辑 {} 路径",
                                    &[&self.edit_provider_name],
                                )),
                        )
                        .child(action_button(
                            "provider-edit-close",
                            UiIcon::X,
                            t("关闭"),
                            cx,
                            |this, window, cx| this.close_modal(window, cx),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(p.secondary_foreground)
                                .child(t("目录路径")),
                        )
                        .child(
                            Input::new(&self.edit_path_input).aria_label(t("Provider 路径")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            Button::new("provider-choose-folder")
                                .small()
                                .icon(UiIcon::FolderOpen)
                                .label(t("选择文件夹"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.choose_provider_folder(window, cx);
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("provider-cancel")
                                        .small()
                                        .label(t("取消"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_modal(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("provider-save")
                                        .small()
                                        .primary()
                                        .label(t("保存"))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.save_provider_edit(window, cx);
                                        })),
                                ),
                        ),
                ),
        )
    }

    pub(crate) fn render_confirm_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::settings_palette(cx.theme().mode);
        let (title, subtitle, body) = match &self.confirm_action {
            Some(ConfirmAction::DeleteSession { target, title, project, index_only }) => {
                let provider = self.provider_name(target.provider_id());
                let summary = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().line_clamp(2).font_weight(FontWeight::MEDIUM).child(title.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(p.secondary_foreground)
                            .child(source_icon(Some(target.provider_id()), self.is_dark, 14., p.secondary_foreground))
                            .child(provider)
                            .when(!project.is_empty(), |row| {
                                row.child("/").child(div().min_w_0().truncate().child(project.clone()))
                            }),
                    )
                    .when(self.show_session_ids, |card| {
                        card.child(
                            div()
                                .font_family("Menlo")
                                .text_size(px(12.))
                                .text_color(p.secondary_foreground)
                                .child(format!("ID: {}", target.display_id())),
                        )
                    });
                (
                    t("删除会话").to_string(),
                    if *index_only {
                        t("该操作会删除 ACLIV 保留的索引副本，无法恢复。")
                    } else {
                        t("该操作会删除本地会话文件并清理索引，无法恢复。")
                    }.to_string(),
                    summary.into_any_element(),
                )
            }
            Some(ConfirmAction::Cleanup) => {
                let scan = self.cleanup_scan.as_ref();
                let selected: Vec<&search_index::HistoryCleanupCandidate> = scan
                    .map(|scan| {
                        scan.candidates
                            .iter()
                            .filter(|candidate| self.cleanup_selected.contains(&candidate.id))
                            .collect()
                    })
                    .unwrap_or_default();
                let files: i64 = selected.iter().map(|candidate| candidate.file_count).sum();
                let size: i64 = selected
                    .iter()
                    .map(|candidate| candidate.file_size_bytes)
                    .sum();
                let mode = if self.cleanup_delete_files {
                    i18n::format(
                        MODALS_T,
                        "同时删除本地文件：{} 个文件（{}）",
                        &[&files, &format_bytes(size.max(0) as u64)],
                    )
                } else {
                    t("仅清理 ACLIV 索引").to_string()
                };
                (
                    t("确认清理历史对话").to_string(),
                    t("清理后将无法恢复；会再次校验候选会话。").to_string(),
                    div().child(i18n::format(MODALS_T, "已选 {} 个会话 · {}", &[&selected.len(), &mode])).into_any_element(),
                )
            }
            None => return div().into_any_element(),
        };

        modal_overlay(p, cx)
            .child(
                div()
                    .id("confirm-modal")
                    .occlude()
                    .w(px(420.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .rounded(px(14.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.background)
                    .shadow(theme::shadow_lg())
                    .text_color(p.foreground)
                    .p(px(20.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .key_context("AclivModal")
                    .on_key_down(cx.listener(Self::on_modal_key_down))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(relative(1.6))
                            .text_color(p.secondary_foreground)
                            .child(subtitle),
                    )
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(8.))
                            .bg(p.muted)
                            .border_1()
                            .border_color(p.border)
                            .text_size(px(13.))
                            .child(body),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("confirm-cancel")
                                    .small()
                                    .label(t("取消"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_confirm(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("confirm-ok")
                                    .small()
                                    .danger()
                                    .icon(UiIcon::Trash2)
                                    .label(t("确认删除"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_current_action(window, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_mermaid_modal(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette(cx.theme().mode);
        let Some(zoom) = &self.mermaid_zoom else {
            return div().into_any_element();
        };
        let scale = zoom.scale.clamp(0.1, 3.0);
        let window_size = window.viewport_size();
        let viewport_width = (window_size.width.as_f32() * 0.90).min(1400.0);
        let viewport_height = (window_size.height.as_f32() * 0.78).min(820.0);
        let stage_width = (viewport_width * scale).max(1.);
        let image = cached_mermaid_image(&zoom.source).ok();
        let viewer = match image {
            Some(image) => div()
                .id("mermaid-zoom-scroll")
                .flex()
                .items_start()
                .h(px(viewport_height))
                .max_h_full()
                .w(px(viewport_width))
                .max_w_full()
                .overflow_y_scroll()
                .overflow_x_scroll()
                .bg(p.background)
                .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                    if !event.modifiers.control && !event.modifiers.platform {
                        return;
                    }
                    let delta_y = match event.delta {
                        ScrollDelta::Pixels(delta) => delta.y.as_f32(),
                        ScrollDelta::Lines(delta) => delta.y * 12.,
                    };
                    if let Some(zoom) = &mut this.mermaid_zoom {
                        let factor = (-delta_y * 0.01).exp();
                        zoom.scale = (zoom.scale * factor).clamp(0.1, 3.0);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .flex_none()
                        .mx_auto()
                        .w(px(stage_width))
                        .child(img(image).w_full()),
                )
                .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(viewport_height))
                .w(px(viewport_width))
                .text_size(px(12.))
                .text_color(p.accent_red)
                .child(t("Mermaid 图表渲染失败"))
                .into_any_element(),
        };
        div()
            .id("mermaid-overlay")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(rgb(0).opacity(0.72))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_modal(window, cx);
            }))
            .child(
                div()
                    .id("mermaid-modal")
                    .occlude()
                    .relative()
                    .max_h_full()
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.background)
                    .shadow(theme::shadow_lg())
                    .p_4()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .key_context("AclivModal")
                    .on_key_down(cx.listener(Self::on_modal_key_down))
                    .child(viewer)
                    .child(
                        div()
                            .id("mermaid-close")
                            .aria_label(t("关闭 Mermaid 图表"))
                            .occlude()
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .size(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(p.border)
                            .bg(p.card)
                            .text_size(px(20.))
                            .line_height(px(20.))
                            .text_color(p.foreground)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close_modal(window, cx);
                            }))
                            .child("×"),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_toast(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx.theme().mode);
        let Some(toast) = &self.toast else {
            return div().into_any_element();
        };
        div()
            .id("toast")
            .occlude()
            .absolute()
            .right(px(84.))
            .bottom(px(24.))
            .max_w(px(420.))
            .rounded(px(10.))
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .shadow(theme::shadow_md())
            .text_color(if toast.is_error {
                p.accent_red
            } else {
                p.foreground
            })
            .px_4()
            .py_3()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .child(toast.message.clone())
            .into_any_element()
    }

}
