use super::*;
use crate::app::*;
use crate::config;
use crate::theme;

const SHELL_T: &[(&str, &str)] = &[("搜索会话", "Search conversations")];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(SHELL_T, zh)
}

impl PrototypeApp {
    pub(crate) fn render_main(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let comfortable = self.pane_layout == config::PaneLayout::Comfortable;
        div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .when(comfortable, |outer| {
                outer
                    .pt(px(8.))
                    .pb(px(8.))
                    .pr(px(8.))
                    .pl(if self.sidebar_collapsed { px(8.) } else { px(0.) })
            })
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .when(
                        cfg!(target_os = "macos") && self.sidebar_collapsed,
                        |main| main.pl(px(64.)),
                    )
                    .when(comfortable, |main| {
                        main.rounded(px(12.)).border_1().border_color(p.border)
                    })
                    .overflow_hidden()
                    .bg(p.background)
                    .text_color(p.foreground)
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
                    .when(self.view == Screen::List, |main| {
                        main.child(self.render_list_view(cx))
                    })
                    .when(self.view == Screen::Detail, |main| {
                        main.child(self.render_detail(cx))
                    }),
            )
    }
}


impl Render for PrototypeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static SCHEDULED: AtomicBool = AtomicBool::new(false);
            if !SCHEDULED.swap(true, Ordering::Relaxed) {
                cx.on_next_frame(window, |_, _, _| {
                    crate::perf::mark_once("next_frame_ready");
                });
            }
        }
        crate::perf::on_render(
            self.list_loading,
            self.sessions.len(),
            self.view == Screen::Detail,
            self.loading,
            self.message_count,
        );
        let p = theme::palette(cx.theme().mode);
        let search_open = self.modal == Modal::Search;
        let settings_open = self.modal == Modal::Settings;
        let provider_edit_open = self.modal == Modal::ProviderEdit;
        let confirm_open = self.modal == Modal::Confirm;
        let mermaid_open = self.modal == Modal::Mermaid;
        let comfortable = self.pane_layout == config::PaneLayout::Comfortable;

        div()
            .id("acliv-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(".SystemUIFont")
            .bg(if comfortable { p.sidebar } else { p.background })
            .text_color(p.foreground)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_open_search_action))
            .on_action(cx.listener(Self::on_open_settings_action))
            .on_action(cx.listener(Self::on_close_modal_action))
            .on_action(cx.listener(Self::on_select_previous))
            .on_action(cx.listener(Self::on_select_next))
            .on_action(cx.listener(Self::on_toggle_sidebar_action))
            .on_action(cx.listener(Self::on_open_mermaid_action))
            .on_key_down(cx.listener(Self::on_root_key_down))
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
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .when(self.sidebar_collapsed, |row| {
                        row.child(self.render_main(cx))
                    })
                    .when(!self.sidebar_collapsed, |row| {
                        let this = cx.entity().downgrade();
                        let handle_padding = if comfortable { px(20.) } else { px(0.) };
                        row.child(
                            h_resizable("acliv-layout")
                                .with_handle_appearance(Rc::new(move |handle, _, cx| {
                                    let state = handle.state();
                                    if state == Default::default() {
                                        Some(
                                            div()
                                                .size_full()
                                                .into_any_element(),
                                        )
                                    } else {
                                        let p = theme::palette(cx.theme().mode);
                                        let color = if state.is_active() {
                                            p.accent_blue.opacity(0.85)
                                        } else {
                                            p.accent_blue.opacity(0.55)
                                        };
                                        Some(
                                            div()
                                                .size_full()
                                                .flex()
                                                .justify_center()
                                                .py(handle_padding)
                                                .child(
                                                    div()
                                                        .w(px(2.))
                                                        .h_full()
                                                        .rounded_full()
                                                        .bg(color),
                                                )
                                                .into_any_element(),
                                        )
                                    }
                                }))
                                .child(
                                    resizable_panel()
                                        .size(px(self.sidebar_width))
                                        .size_range(px(220.)..px(480.))
                                        .fixed()
                                        .child(self.render_sidebar_element(cx)),
                                )
                                .child(resizable_panel().child(self.render_main(cx)))
                                .on_resize(move |state, _window, cx| {
                                    let Some(width) = state.read(cx).sizes().first().copied()
                                    else {
                                        return;
                                    };
                                    this.update(cx, |this, cx| {
                                        this.sidebar_width = width.as_f32();
                                        this.save_ui();
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        )
                    }),
            )
            .when(cfg!(target_os = "macos") && !self.sidebar_collapsed, |root| {
                root.child(
                    div()
                        .id("titlebar-drag")
                        .occlude()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .w(px(self.sidebar_width))
                        .h(px(32.))
                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.start_window_move();
                        }),
                )
            })
            .child(
                div()
                    .id("open-search-button")
                    .aria_label(t("搜索会话"))
                    .occlude()
                    .absolute()
                    .right(px(24.))
                    .bottom(px(24.))
                    .size(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(p.border)
                    .bg(p.card)
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.hover).border_color(p.accent_blue))
                    .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx)))
                    .child(
                        Icon::new(UiIcon::Search)
                            .with_size(px(18.))
                            .text_color(p.foreground),
                    ),
            )
            .when(
                self.source_menu_open && self.modal == Modal::None && !self.sidebar_collapsed,
                |root| root.child(self.render_source_menu(cx)),
            )
            .child(self.render_toast(cx))
            .when(search_open, |root| root.child(self.render_search_modal(cx)))
            .when(settings_open, |root| {
                root.child(self.render_settings_modal(cx))
            })
            .when(provider_edit_open, |root| {
                root.child(self.render_provider_edit_modal(cx))
            })
            .when(confirm_open, |root| {
                root.child(self.render_confirm_modal(cx))
            })
            .when(mermaid_open, |root| {
                root.child(self.render_mermaid_modal(window, cx))
            })
    }
}
