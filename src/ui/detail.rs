use super::detail_blocks::{
    build_detail_rows, render_collapsible, render_group, render_message, DetailRow, RowContext,
};
use super::*;
use acliv_core::session_manager::SessionMessage;
use gpui_kit::component::{scroll::ScrollableElement as _, IconName};
use crate::app::*;
use crate::theme;

const DETAIL_T: &[(&str, &str)] = &[
    ("未选择会话", "No session selected"),
    ("展开侧栏 (⌘/)", "Expand sidebar (⌘/)"),
    ("返回列表", "Back to list"),
    ("来源缺失", "Missing source"),
    ("隐藏过程详情", "Hide process details"),
    ("显示过程详情", "Show process details"),
    ("过程详情", "Process details"),
    ("刷新当前会话", "Refresh current session"),
    ("删除会话", "Delete session"),
    ("项目操作：{}", "Project actions: {}"),
    ("已复制项目路径", "Project path copied"),
    ("复制路径", "Copy path"),
    ("在{}打开", "Open in {}"),
    ("复制恢复命令", "Copy resume command"),
    ("已复制恢复命令", "Resume command copied"),
    ("在 {} 中打开", "Open in {}"),
    ("选择打开方式", "Choose how to open"),
    ("正在加载会话内容…", "Loading session content…"),
    ("该会话没有消息", "This session has no messages"),
    ("当前筛选条件下没有可见消息", "No messages match the current filters"),
    ("跳到最新", "Jump to latest"),
    ("跳到消息 {}", "Jump to message {}"),
];

fn t(zh: &'static str) -> &'static str {
    i18n::tr(DETAIL_T, zh)
}

impl PrototypeApp {
    pub(crate) fn clear_detail_cache(&mut self) {
        self.detail_rows = Arc::new(Vec::new());
        self.detail_contents = Arc::new(Vec::new());
        self.detail_rail_indices.clear();
    }

    pub(crate) fn rebuild_detail_transcript(&mut self) {
        let messages = Arc::clone(&self.messages);
        let guard = messages.lock().unwrap();
        self.detail_contents = Arc::new(
            guard
                .iter()
                .map(|message| SharedString::from(message.content.clone()))
                .collect(),
        );
        self.rebuild_detail_rows_from(&guard);
    }

    pub(crate) fn rebuild_detail_rows_cache(&mut self) {
        let messages = Arc::clone(&self.messages);
        let guard = messages.lock().unwrap();
        self.rebuild_detail_rows_from(&guard);
    }

    fn rebuild_detail_rows_from(&mut self, messages: &[SessionMessage]) {
        let rows = build_detail_rows(messages, self.show_process_details, self.hide_tool_calls);
        let rail_indices = rows
            .iter()
            .filter_map(|row| match row {
                DetailRow::Message(index) => {
                    let message = messages.get(*index)?;
                    let role = message.role.to_ascii_lowercase();
                    (matches!(role.as_str(), "user" | "human")
                        && !message.content.trim().is_empty())
                    .then_some(*index)
                }
                _ => None,
            })
            .collect();
        self.detail_rail_indices = rail_indices;
        self.detail_rows = Arc::new(rows);
    }

    pub(crate) fn render_detail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        let selected = self
            .selected_session
            .and_then(|index| self.sessions.get(index));
        let title = selected
            .map(session_display_title)
            .unwrap_or_else(|| t("未选择会话").into());
        let source_missing = selected.is_some_and(|meta| meta.source_missing);
        let can_delete = selected.is_some_and(can_delete_session);

        let mut header = div()
            .relative()
            .h(px(44.))
            .flex()
            .items_center()
            .gap_2()
            .px(px(12.))
            .rounded_t(px(12.))
            .border_b_1()
            .border_color(p.foreground.opacity(0.05))
            .bg(p.background)
            .when(self.sidebar_collapsed, |row| {
                row.child(action_button(
                    "show-sidebar",
                    UiIcon::PanelLeft,
                    t("展开侧栏 (⌘/)"),
                    cx,
                    |this, _, cx| this.toggle_sidebar(cx),
                ))
            })
            .child(action_button(
                "back-to-list",
                UiIcon::ArrowLeft,
                t("返回列表"),
                cx,
                |this, window, cx| this.go_back(window, cx),
            ))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(title),
            )
            .when(source_missing, |row| {
                row.child(
                    div()
                        .rounded(px(4.))
                        .bg(p.muted)
                        .px(px(6.))
                        .py(px(2.))
                        .text_size(px(10.))
                        .line_height(px(10.))
                        .text_color(p.secondary_foreground)
                        .child(t("来源缺失")),
                )
            });

        if selected.is_some() {
            let process_tip = if self.show_process_details {
                t("隐藏过程详情")
            } else {
                t("显示过程详情")
            };
            header = header.child(
                Button::new("toggle-process-details")
                    .ghost()
                    .small()
                    .size(px(28.))
                    .rounded(px(8.))
                    .icon(Icon::new(UiIcon::ListFilter).with_size(px(16.)))
                    .tooltip(process_tip)
                    .accessibility_label(t("过程详情"))
                    .when(self.show_process_details, |button| {
                        button
                            .bg(p.foreground.opacity(0.07))
                            .text_color(p.foreground)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_process_details(cx))),
            );
            header = header.child(action_button(
                "refresh-session",
                UiIcon::RotateCw,
                t("刷新当前会话"),
                cx,
                |this, _, cx| this.revert_selection(cx),
            ));
            if can_delete {
                header = header.child(
                Button::new("delete-session")
                    .ghost()
                    .small()
                    .size(px(28.))
                    .rounded(px(8.))
                        .icon(UiIcon::Trash2)
                        .tooltip(t("删除会话"))
                        .accessibility_label(t("删除会话"))
                        .on_click(cx.listener(|this, _, _, cx| this.request_delete(cx))),
                );
            }
        }

        let root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col_reverse()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.terminal_menu_open || this.project_menu_open {
                        this.terminal_menu_open = false;
                        this.project_menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_detail_body(cx)),
            )
            .child(header);
        root
    }

    fn render_conversation_info(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette(cx.theme().mode);
        let Some(meta) = self
            .selected_session
            .and_then(|index| self.sessions.get(index))
        else {
            return div().into_any_element();
        };
        let provider = self.provider_name(&meta.provider_id);
        let workspace = project_key(meta);
        let workspace_label = workspace
            .as_deref()
            .and_then(base_name)
            .map(str::to_string)
            .or_else(|| workspace.clone());
        let date = meta
            .last_active_at
            .map(format_timestamp)
            .unwrap_or_default();

        let mut left = div()
            .min_w_0()
            .max_w(px(320.))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .child(source_icon(
                        Some(&meta.provider_id),
                        self.is_dark,
                        16.,
                        p.secondary_foreground,
                    ))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.foreground)
                            .child(provider),
                    ),
            );

        if let (Some(workspace_path), Some(label)) = (workspace, workspace_label) {
            let trigger_path = workspace_path.clone();
            let mut project_box = div()
                .relative()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("project-menu-button")
                        .aria_label(i18n::format(
                            DETAIL_T,
                            "项目操作：{}",
                            &[&trigger_path],
                        ))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .mx(px(-6.))
                        .px(px(6.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.foreground)
                        .hover(move |style| style.bg(p.hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.project_menu_open = !this.project_menu_open;
                            this.terminal_menu_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(label),
                        )
                        .child(
                            Icon::new(UiIcon::ChevronDown)
                                .with_size(px(12.))
                                .text_color(p.secondary_foreground),
                        ),
                );
            if self.project_menu_open {
                let copy_path = workspace_path.clone();
                let open_path = workspace_path;
                let copy_item = div()
                    .id("project-copy-path")
                    .min_h(px(32.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(6.))
                    .px_2()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(p.foreground)
                    .hover(move |style| style.bg(p.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.project_menu_open = false;
                        this.copy_text(
                            copy_path.clone(),
                            t("已复制项目路径"),
                            cx,
                        );
                    }))
                    .child(
                        Icon::new(UiIcon::Copy)
                            .with_size(px(14.))
                            .text_color(p.secondary_foreground),
                    )
                    .child(t("复制路径"));
                let open_item = div()
                    .id("project-open-folder")
                    .min_h(px(32.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(6.))
                    .px_2()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(p.foreground)
                    .hover(move |style| style.bg(p.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.project_menu_open = false;
                        this.open_folder(open_path.clone(), cx);
                    }))
                    .child(
                        Icon::new(UiIcon::FolderOpen)
                            .with_size(px(14.))
                            .text_color(p.secondary_foreground),
                    )
                    .child(i18n::format(
                        DETAIL_T,
                        "在{}打开",
                        &[&crate::platform::file_manager_name()],
                    ));
                project_box = project_box.child(
                    div()
                        .id("project-menu-popup")
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .absolute()
                        .top(px(32.))
                        .left_0()
                        .min_w(px(172.))
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.background)
                        .shadow(theme::shadow_md())
                        .p_1()
                        .child(copy_item)
                        .child(open_item),
                );
            }
            left = left
                .child(div().flex_none().text_color(p.muted_foreground).child("/"))
                .child(project_box);
        }

        let mut center = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(4.));
        if !date.is_empty() {
            center = center.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Icon::new(UiIcon::Clock)
                            .with_size(px(12.))
                            .text_color(p.secondary_foreground),
                    )
                    .child(date),
            );
        }
        if self.show_session_ids {
            center = center.child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family("Menlo")
                    .text_size(px(11.))
                    .text_color(p.muted_foreground)
                    .child(format!(
                        "ID: {}",
                        display_session_id(&meta.provider_id, &meta.session_id, &meta.source_path)
                    )),
            );
        }

        let mut right_actions = div()
            .ml_auto()
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5();
        let mut has_right_actions = false;
        if let Some(command_text) = meta.resume_command.as_ref().filter(|_| !meta.source_missing).cloned() {
            let tooltip_text = command_text.clone();
            right_actions = right_actions.child(
                Button::new("copy-resume")
                    .ghost()
                    .small()
                    .size(px(28.))
                    .rounded(px(6.))
                    .icon(
                        Icon::new(UiIcon::Copy)
                            .with_size(px(15.))
                            .text_color(p.secondary_foreground),
                    )
                    .tooltip(tooltip_text)
                    .accessibility_label(t("复制恢复命令"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_text(
                            command_text.clone(),
                            t("已复制恢复命令"),
                            cx,
                        );
                    })),
            );
            has_right_actions = true;
        }
        if let Some(target) = self.selected_terminal {
            let target_id = target.id().to_string();
            let target_name = target.name().to_string();
            let ink: Hsla = rgb(0x343438).into();
            let pill = div()
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(0x000000).opacity(0.10))
                .bg(rgb(0xf2f2f5))
                .text_color(ink)
                .when(self.terminal_launching, |pill| pill.opacity(0.5))
                .child(
                    div()
                        .id("launch-terminal")
                        .role(Role::Button)
                        .aria_label(i18n::format(
                            DETAIL_T,
                            "在 {} 中打开",
                            &[&target_name],
                        ))
                        .w(px(32.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded_l(px(6.))
                        .hover(move |style| style.bg(rgb(0x000000).opacity(0.06)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.launch_terminal(target_id.clone(), false, cx);
                        }))
                        .child(terminal_icon(target, ink)),
                )
                .child(
                    div()
                        .w(px(1.))
                        .h(px(14.))
                        .bg(rgb(0x000000).opacity(0.15)),
                )
                .child(
                    div()
                        .id("terminal-menu")
                        .aria_label(t("选择打开方式"))
                        .w(px(22.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded_r(px(6.))
                        .hover(move |style| style.bg(rgb(0x000000).opacity(0.06)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.terminal_menu_open = !this.terminal_menu_open;
                            this.project_menu_open = false;
                            cx.notify();
                        }))
                        .child(
                            Icon::new(UiIcon::ChevronDown)
                                .with_size(px(12.))
                                .text_color(ink),
                        ),
                );
            let mut terminal_box = div()
                .relative()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(pill);
            if self.terminal_menu_open {
                let menu = div()
                    .id("terminal-menu-popup")
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .absolute()
                    .top(px(32.))
                    .right_0()
                    .min_w(px(172.))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.background)
                    .shadow(theme::shadow_md())
                    .p_1()
                    .children(self.resume_targets.iter().copied().map(|target| {
                        let target_id = target.id().to_string();
                        let selected = self
                            .selected_terminal
                            .is_some_and(|current| current.id() == target.id());
                        div()
                            .id(ElementId::Name(
                                format!("terminal-choice-{}", target.id()).into(),
                            ))
                            .min_h(px(32.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(6.))
                            .px_2()
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(p.foreground)
                            .hover(move |style| style.bg(p.hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.launch_terminal(target_id.clone(), true, cx);
                            }))
                            .child(terminal_icon(target, p.foreground))
                            .child(div().flex_1().min_w_0().child(target.name()))
                            .when(selected, |row| {
                                row.child(
                                    Icon::new(UiIcon::Check)
                                        .with_size(px(14.))
                                        .text_color(p.foreground),
                                )
                            })
                    }));
                terminal_box = terminal_box.child(menu);
            }
            right_actions = right_actions.child(terminal_box);
            has_right_actions = true;
        }

        let row = div()
            .w_full()
            .max_w(px(860.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .text_size(px(12.))
            .text_color(p.secondary_foreground)
            .child(left)
            .child(center)
            .when(has_right_actions, |row| row.child(right_actions));
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(24.))
            .pt(px(12.))
            .pb(px(20.))
            .child(row)
            .into_any_element()
    }

    pub(crate) fn render_detail_body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx.theme().mode);
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted_foreground)
                        .child(t("正在加载会话内容…")),
                );
        }
        if let Some(error) = &self.error {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.accent_red)
                        .child(error.clone()),
                );
        }
        if self.detail_rows.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(p.muted_foreground)
                        .child(if self.message_count == 0 {
                            t("该会话没有消息")
                        } else {
                            t("当前筛选条件下没有可见消息")
                        }),
                );
        }

        let messages = Arc::clone(&self.messages);
        let hit_marker = Arc::clone(&self.hit_marker);
        let rows = Arc::clone(&self.detail_rows);
        let contents = Arc::clone(&self.detail_contents);
        let rail_indices = self.detail_rail_indices.clone();
        let has_rail = !rail_indices.is_empty();
        let info_row = self.render_conversation_info(cx);
        let expanded = Arc::new(self.expanded_detail_blocks.clone());
        let entity = cx.entity().downgrade();

        let scroll = self.scroller.clone();
        let list = list(
            self.scroller.list.clone(),
            move |index, window, cx| {
                let row = &rows[index];
                let hit = hit_marker.load(Ordering::Relaxed);
                let hit = (hit != usize::MAX).then_some(hit);
                let palette = theme::palette(cx.theme().mode);
                let mut ctx = RowContext {
                    p: palette,
                    expanded: expanded.as_ref(),
                    entity: &entity,
                    hit,
                    markdown: &mut |message| {
                        let code = StyleRefinement::default()
                            .bg(theme::code_background(cx.theme().mode))
                            .border_1()
                            .border_color(palette.border)
                            .rounded(px(8.))
                            .px(px(12.))
                            .pt(px(44.))
                            .pb(px(10.))
                            .text_size(px(13.));
                        scroll
                            .markdown(index, message, &contents[message], window, cx)
                            .style(gpui_kit::component::text::TextViewStyle::default().code_block(code))
                    },
                };
                let rendered = match row {
                    DetailRow::Message(message_index) => {
                        let guard = messages.lock().unwrap();
                        match guard.get(*message_index) {
                            Some(message) => {
                                render_message(*message_index, message, &mut ctx)
                            }
                            None => div().h(px(0.)).into_any_element(),
                        }
                    }
                    DetailRow::Group { key, parts } => {
                        let guard = messages.lock().unwrap();
                        let parts: Vec<(usize, &SessionMessage)> = parts
                            .iter()
                            .filter_map(|part| guard.get(*part).map(|message| (*part, message)))
                            .collect();
                        if parts.is_empty() {
                            div().h(px(0.)).into_any_element()
                        } else {
                            render_group(key, &parts, &mut ctx)
                        }
                    }
                    DetailRow::Block {
                        key,
                        index: message_index,
                        label,
                        icon,
                        preview,
                    } => {
                        let guard = messages.lock().unwrap();
                        match guard.get(*message_index) {
                            Some(message) => render_collapsible(
                                key,
                                *message_index,
                                message,
                                label.clone(),
                                *icon,
                                preview.clone(),
                                &mut ctx,
                            ),
                            None => div().h(px(0.)).into_any_element(),
                        }
                    }
                };
                div()
                    .w_full()
                    .px(px(24.))
                    .flex()
                    .justify_center()
                    .child(div().w_full().max_w(px(860.)).px(px(4.)).child(rendered))
                    .into_any_element()
            },
        )
        .size_full();
        let scroll = self.scroller.clone();
        let scroller = div()
            .id("session-messages")
            .role(Role::Log)
            .relative()
            .overflow_hidden()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(
                canvas(
                    move |bounds, window, cx| scroll.prepare(bounds.size.width, window, cx),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(base::ScrollBounce::new("transcript-bounce", &self.scroller, list))
            .vertical_scrollbar(&self.scroller.list)
            .when(!self.scroller.list.is_following_tail(), |view| {
                view.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_4()
                        .flex()
                        .justify_center()
                        .child(
                            Button::new("jump-to-latest")
                                .secondary()
                                .icon(IconName::ArrowDown)
                                .tooltip(t("跳到最新"))
                                .rounded_full()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.scroller.follow_tail();
                                    cx.notify();
                                })),
                        ),
                )
            });

        let rail_height = (rail_indices.len() as f32 * 12.).max(48.);
        let rail = div()
            .id("progress-rail")
            .occlude()
            .absolute()
            .left(px(4.))
            .top(px(88.))
            .w(px(16.))
            .h(px(rail_height))
            .flex()
            .flex_col()
            .items_start()
            .justify_between()
            .py_1p5()
            .children(rail_indices.into_iter().map(move |message_index| {
                div()
                    .id(ElementId::Name(
                        format!("rail-marker-{message_index}").into(),
                    ))
                    .aria_label(i18n::format(
                        DETAIL_T,
                        "跳到消息 {}",
                        &[&(message_index + 1)],
                    ))
                    .flex_1()
                    .min_h(px(4.))
                    .max_h(px(14.))
                    .w_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .opacity(0.48)
                    .hover(move |style| style.opacity(1.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.jump_to_message(message_index, cx);
                    }))
                    .child(
                        div()
                            .w(px(8.))
                            .h(px(2.))
                            .rounded_full()
                            .bg(p.muted_foreground),
                    )
            }));

        let mut container = div()
            .relative()
            .size_full()
            .flex()
            .flex_col_reverse()
            .child(scroller)
            .child(info_row);
        if has_rail {
            container = container.child(rail);
        }
        container
    }
}
