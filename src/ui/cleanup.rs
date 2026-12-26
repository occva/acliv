use super::*;
use crate::app::*;
use crate::theme;
use std::collections::HashSet;

const CLEANUP_T: &[(&str, &str)] = &[
    ("仅清理 ACLIV 索引", "ACLIV index only"),
    ("来源与项目", "Sources and projects"),
    ("清理方式", "Cleanup method"),
    ("已选 {} 个来源", "{} sources selected"),
    ("已选 {} 个项目", "{} projects selected"),
    ("同时删除本地文件", "Delete local files too"),
    (
        "删除本地会话文件后无法恢复。",
        "Deleted local session files cannot be restored.",
    ),
    ("当前模式不可选择", "Not selectable in the current mode"),
    ("取消选择 {}", "Deselect {}"),
    ("选择 {}", "Select {}"),
    ("已归档", "Archived"),
    ("{} 条消息", "{} messages"),
    ("文件 {} ({})", "{} files ({})"),
    (
        "依赖的父会话未选中",
        "Required parent conversation is not selected",
    ),
    ("收起 {} 详情", "Collapse details for {}"),
    ("展开 {} 详情", "Expand details for {}"),
    ("项目：{}", "Project: {}"),
    ("依赖：{}", "Dependencies: {}"),
    ("文件", "Files"),
    ("选择开始日期", "Select start date"),
    ("选择结束日期", "Select end date"),
    ("上个月", "Previous month"),
    ("下个月", "Next month"),
    ("选择日期 {}", "Select date {}"),
    ("已选日期 {}", "Selected date {}"),
    ("清除日期", "Clear date"),
    ("今天", "Today"),
    ("清理结果", "Cleanup result"),
    (
        "成功 {} · 失败 {} · 跳过 {}",
        "Completed {} · Failed {} · Skipped {}",
    ),
    (
        "删除索引会话 {} 个 · 删除消息 {} 条",
        "Deleted {} indexed conversations · {} messages",
    ),
    ("删除本地文件 {} 个（{}）", "Deleted {} local files ({})"),
    ("数据库大小：{} → {}", "Database size: {} → {}"),
    (
        "部分会话的本地文件已删除，索引记录待清理",
        "Some local files were deleted; index records are pending cleanup",
    ),
    ("完成", "Done"),
    ("扫描到 {} 个候选会话", "Found {} candidate conversations"),
    (
        "时间：{} · 时区偏移 {} 分钟 · 已检查 {} 个来源{}",
        "Range: {} · Timezone offset {} min · Checked {} sources{}",
    ),
    (" · 未能检查：{}", " · Failed to inspect: {}"),
    ("返回条件", "Back to filters"),
    ("扫描中…", "Scanning…"),
    ("正在加载项目…", "Loading projects…"),
    ("重新扫描", "Scan again"),
    ("全选", "Select all"),
    ("清空", "Clear"),
    ("仅看已选", "Selected only"),
    ("显示全部", "Show all"),
    ("已选 {} · 文件 {} · {}", "Selected {} · {} files · {}"),
    ("以下来源未能检查：{}", "Failed to inspect sources: {}"),
    ("没有符合条件的对话", "No eligible conversations"),
    (
        "删除本地文件后无法恢复",
        "Deleted local files cannot be restored",
    ),
    (
        "仅清理 ACLIV 索引，保留本地文件",
        "Clean only the ACLIV index, keeping local files",
    ),
    ("清理中…", "Cleaning…"),
    ("清理所选 ({})", "Clean selected ({})"),
    ("最后活跃时间", "Last active"),
    ("3 个月前", "3 months ago"),
    ("6 个月前", "6 months ago"),
    ("1 年前", "1 year ago"),
    ("自定义", "Custom range"),
    ("开始日期", "Start date"),
    ("结束日期", "End date"),
    ("来源", "Sources"),
    ("全部来源", "All sources"),
    ("项目", "Projects"),
    ("全部项目", "All projects"),
    ("扫描会话", "Scan conversations"),
    ("来源不可用，无法检查", "Source unavailable; cannot inspect"),
    (
        "文件路径不在允许的清理边界内",
        "File path is outside the allowed cleanup boundary",
    ),
    (
        "该来源当前无法完整检查",
        "This source cannot currently be fully inspected",
    ),
    ("缺少可信的最后活动时间", "No trusted last-active timestamp"),
    (
        "来源路径已变更或不在当前来源范围内",
        "Source path changed or is outside the current source scope",
    ),
    (
        "本地来源仍存在但未能完整扫描确认",
        "Local source still exists but could not be fully scanned",
    ),
    (
        "仅能确认创建时间或文件时间，无法判断最后活动",
        "Only creation or file time is available; last activity cannot be determined",
    ),
    (
        "不支持删除本地文件",
        "Deleting local files is not supported",
    ),
    (
        "包含未纳入本次筛选的关联对话",
        "Contains linked conversations excluded by this filter",
    ),
    (
        "来源位于不同挂载点，无法确认归属",
        "Source is on a different mount point; ownership cannot be confirmed",
    ),
    (
        "来源根目录当前不可用",
        "The source root is currently unavailable",
    ),
    (
        "本地会话已不存在",
        "The local conversation no longer exists",
    ),
    (
        "索引内容已变化，请重新扫描",
        "Index content changed; scan again",
    ),
    (
        "没有可删除的数据库记录或文件",
        "There are no index records or files to delete",
    ),
    (
        "部分会话的本地文件已删除，索引记录待清理",
        "Some local files were deleted; index records are pending cleanup",
    ),
];

/// Localizes common cleanup reasons returned by the shared Rust core.
fn localize_core_reason(reason: &str) -> String {
    if !i18n::is_english() {
        return reason.to_string();
    }
    if let Some(translated) = i18n::lookup(CLEANUP_T, reason) {
        return translated.to_string();
    }
    const PREFIXES: &[(&str, &str)] = &[
        ("无法读取会话内容: ", "Cannot read conversation content: "),
        ("无法检查本地来源: ", "Cannot inspect local source: "),
        (
            "无法读取 OMP 子代理记录: ",
            "Cannot read OMP subagent records: ",
        ),
        ("部分文件未能删除: ", "Some files could not be deleted: "),
        ("删除本地文件失败: ", "Failed to delete local files: "),
        ("删除索引记录失败: ", "Failed to delete index record: "),
        (
            "原文件已删除，数据库待清理: ",
            "Original file deleted; index record pending cleanup: ",
        ),
        (
            "原文件已删除，清理记录更新失败: ",
            "Original file deleted; failed to update cleanup record: ",
        ),
        (
            "原文件已删除，数据库待清理；请重新扫描",
            "Original file deleted; index record pending cleanup; scan again",
        ),
        ("部分文件未能删除", "Some files could not be deleted"),
        ("请重新扫描", "Please scan again"),
    ];
    for (source, target) in PREFIXES {
        if let Some(rest) = reason.strip_prefix(source) {
            if source.ends_with("请重新扫描") && source.starts_with("原文件") {
                return (*target).to_string();
            }
            return format!("{target}{rest}");
        }
    }
    reason.to_string()
}

fn t(zh: &'static str) -> &'static str {
    i18n::tr(CLEANUP_T, zh)
}

fn cleanup_heading(label: &'static str, p: theme::Palette) -> Div {
    div()
        .mb(px(8.))
        .px(px(4.))
        .text_size(px(12.))
        .line_height(px(17.4))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.secondary_foreground)
        .child(label)
}

fn cleanup_group(p: theme::Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .overflow_hidden()
        .border_1()
        .border_color(p.border)
        .bg(p.card)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Providers,
    Projects,
}

impl PrototypeApp {
    fn cleanup_scope(&self, scope: Scope, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let (id, title, all, count, selection, expanded) = match scope {
            Scope::Providers => (
                "cleanup-providers",
                t("来源"),
                t("全部来源"),
                "已选 {} 个来源",
                &self.cleanup_providers,
                self.cleanup_providers_open,
            ),
            Scope::Projects => (
                "cleanup-projects",
                t("项目"),
                t("全部项目"),
                "已选 {} 个项目",
                &self.cleanup_projects,
                self.cleanup_projects_open,
            ),
        };
        let summary = if scope == Scope::Projects && self.cleanup_projects_loading {
            t("正在加载项目…").to_owned()
        } else if selection.is_empty() {
            all.to_string()
        } else {
            i18n::format(CLEANUP_T, count, &[&selection.len()])
        };
        div()
            .flex()
            .flex_col()
            .when(scope == Scope::Projects, |row| {
                row.border_t_1().border_color(p.border)
            })
            .child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(title)
                    .aria_expanded(expanded)
                    .flex()
                    .min_h(px(44.))
                    .px(px(16.))
                    .py(px(8.))
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match scope {
                            Scope::Providers => this.cleanup_providers_open = !expanded,
                            Scope::Projects => this.cleanup_projects_open = !expanded,
                        }
                        cx.notify();
                    }))
                    .child(title)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .child(summary)
                            .child(
                                Icon::new(if expanded {
                                    UiIcon::ChevronUp
                                } else {
                                    UiIcon::ChevronDown
                                })
                                .with_size(px(13.)),
                            ),
                    ),
            )
            .when(expanded, |row| {
                let options = match scope {
                    Scope::Providers => self.provider_ids(),
                    Scope::Projects => self.all_project_keys(),
                };
                row.child(
                    div()
                        .id((id, 0usize))
                        .max_h(px(192.))
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .px(px(16.))
                        .pb(px(12.))
                        .children(
                            std::iter::once(None)
                                .chain(options.into_iter().map(Some))
                                .enumerate()
                                .map(|(i, value)| {
                                    let selected = value
                                        .as_ref()
                                        .map_or(selection.is_empty(), |v| selection.contains(v));
                                    let label = match (scope, value.as_deref()) {
                                        (_, None) => all.to_owned(),
                                        (Scope::Providers, Some(provider)) => {
                                            self.provider_name(provider)
                                        }
                                        (Scope::Projects, Some(path)) => {
                                            base_name(path).unwrap_or(path).to_owned()
                                        }
                                    };
                                    div()
                                        .id((id, i + 1))
                                        .role(Role::Button)
                                        .aria_label(label.clone())
                                        .aria_selected(selected)
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .h(px(28.))
                                        .px(px(8.))
                                        .max_w(px(220.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .text_size(px(12.))
                                        .line_height(px(17.4))
                                        .cursor_pointer()
                                        .when(selected, |chip| {
                                            chip.border_color(p.border)
                                                .bg(p.background)
                                                .font_weight(FontWeight::MEDIUM)
                                                .child(Icon::new(UiIcon::Check).with_size(px(11.)))
                                        })
                                        .when(!selected, |chip| {
                                            chip.border_color(transparent_black())
                                                .bg(p.muted.opacity(0.65))
                                                .text_color(p.secondary_foreground)
                                                .hover(move |s| {
                                                    s.bg(p.hover).text_color(p.foreground)
                                                })
                                        })
                                        .when(
                                            scope == Scope::Providers && value.is_some(),
                                            |chip| {
                                                chip.child(source_icon(
                                                    value.as_deref(),
                                                    self.is_dark,
                                                    14.,
                                                    p.secondary_foreground,
                                                ))
                                            },
                                        )
                                        .child(div().min_w_0().truncate().child(label))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let selected = match scope {
                                                Scope::Providers => &mut this.cleanup_providers,
                                                Scope::Projects => &mut this.cleanup_projects,
                                            };
                                            if let Some(key) = &value {
                                                if !selected.remove(key) {
                                                    selected.insert(key.clone());
                                                }
                                            } else {
                                                selected.clear();
                                            }
                                            this.reset_cleanup_preview();
                                            cx.notify();
                                        }))
                                }),
                        ),
                )
            })
    }

    fn cleanup_mode_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        div()
            .flex()
            .flex_col()
            .child(cleanup_heading(t("清理方式"), p))
            .child(cleanup_group(p).children([false, true].map(|files| {
                let selected = self.cleanup_delete_files == files;
                div()
                    .id(if files {
                        "cleanup-mode-files"
                    } else {
                        "cleanup-mode-index"
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_h(px(44.))
                    .px(px(16.))
                    .py(px(8.))
                    .when(files, |row| row.border_t_1().border_color(p.border))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.cleanup_delete_files != files {
                            this.cleanup_delete_files = files;
                            this.reset_cleanup_preview();
                            cx.notify();
                        }
                    }))
                    .child(if files {
                        t("同时删除本地文件")
                    } else {
                        t("仅清理 ACLIV 索引")
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .rounded_full()
                            .border_1()
                            .border_color(if selected { p.primary } else { p.border_light })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |dot| {
                                dot.child(div().size(px(8.)).rounded_full().bg(p.primary))
                            }),
                    )
            })))
            .when(self.cleanup_delete_files, |section| {
                section.child(
                    div()
                        .px(px(4.))
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .text_color(p.accent_red)
                        .child(t("删除本地会话文件后无法恢复。")),
                )
            })
    }

    fn render_cleanup_candidate(
        &self,
        candidate: &search_index::HistoryCleanupCandidate,
        selected: &HashSet<String>,
        p: theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let can_select = cleanup_can_select(candidate, self.cleanup_delete_files);
        let is_selected = selected.contains(&candidate.id);
        let is_expanded = self.cleanup_expanded.contains(&candidate.id);
        let missing_dependency = is_selected
            && candidate
                .dependencies
                .iter()
                .any(|dependency| !selected.contains(dependency));
        let id = candidate.id.clone();
        let expand_id = candidate.id.clone();
        let title = candidate
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| candidate.session_id.clone());
        let last = candidate
            .last_active_at
            .map(format_timestamp)
            .unwrap_or_default();
        let provider = self.provider_name(&candidate.provider_id);
        let skip_reason = candidate
            .skip_reason
            .as_deref()
            .map(localize_core_reason)
            .or_else(|| (!can_select).then(|| t("当前模式不可选择").to_string()));
        let project = if candidate.project_name.trim().is_empty() {
            candidate.project.clone()
        } else {
            candidate.project_name.clone()
        };

        let mut row = div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(p.divider)
            .child(
                div()
                    .id(ElementId::Name(format!("cleanup-candidate-{id}").into()))
                    .aria_label(if is_selected {
                        i18n::format(CLEANUP_T, "取消选择 {}", &[&title])
                    } else {
                        i18n::format(CLEANUP_T, "选择 {}", &[&title])
                    })
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(10.))
                    .when(is_selected, |row| row.bg(p.muted.opacity(0.55)))
                    .when(can_select, |row| {
                        row.cursor_pointer().hover(move |style| style.bg(p.hover))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_cleanup_candidate(id.clone(), cx);
                    }))
                    .child(
                        div()
                            .mt(px(2.))
                            .size(px(16.))
                            .flex_none()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if is_selected {
                                p.primary
                            } else {
                                p.border_light
                            })
                            .bg(if is_selected { p.primary } else { p.background })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(is_selected, |checkbox| {
                                checkbox.child(
                                    Icon::new(UiIcon::Check)
                                        .with_size(px(12.))
                                        .text_color(p.primary_foreground),
                                )
                            }),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .size(px(24.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .bg(p.muted)
                            .child(source_icon(
                                Some(&candidate.provider_id),
                                self.is_dark,
                                16.,
                                p.secondary_foreground,
                            )),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .child(title.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .rounded(px(4.))
                                            .bg(p.muted)
                                            .px(px(6.))
                                            .py(px(2.))
                                            .text_size(px(10.))
                                            .line_height(px(10.))
                                            .text_color(p.secondary_foreground)
                                            .child(category_label(&candidate.category)),
                                    )
                                    .when(candidate.archived, |row| {
                                        row.child(
                                            div()
                                                .flex_none()
                                                .rounded(px(4.))
                                                .bg(p.muted)
                                                .px(px(6.))
                                                .py(px(2.))
                                                .text_size(px(10.))
                                                .line_height(px(10.))
                                                .text_color(p.secondary_foreground)
                                                .child(t("已归档")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_x(px(4.))
                                    .gap_y(px(2.))
                                    .text_size(px(11.))
                                    .line_height(px(16.))
                                    .text_color(p.secondary_foreground)
                                    .child(provider)
                                    .child("·")
                                    .child(project)
                                    .child("·")
                                    .child(i18n::format(
                                        CLEANUP_T,
                                        "{} 条消息",
                                        &[&candidate.message_count],
                                    ))
                                    .child("·")
                                    .child(i18n::format(
                                        CLEANUP_T,
                                        "文件 {} ({})",
                                        &[
                                            &candidate.file_count,
                                            &format_bytes(candidate.file_size_bytes.max(0) as u64),
                                        ],
                                    ))
                                    .when(!last.is_empty(), |row| {
                                        row.child("·").child(last.clone())
                                    }),
                            )
                            .when_some(skip_reason, |row, reason| {
                                row.child(
                                    div()
                                        .flex()
                                        .items_start()
                                        .gap(px(4.))
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .text_color(p.accent_red)
                                        .child(reason),
                                )
                            })
                            .when(missing_dependency, |row| {
                                row.child(
                                    div()
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .text_color(p.accent_red)
                                        .child(t("依赖的父会话未选中")),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id(ElementId::Name(
                                format!("cleanup-expand-{expand_id}").into(),
                            ))
                            .aria_label(if is_expanded {
                                i18n::format(CLEANUP_T, "收起 {} 详情", &[&title])
                            } else {
                                i18n::format(CLEANUP_T, "展开 {} 详情", &[&title])
                            })
                            .aria_expanded(is_expanded)
                            .flex_none()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_color(p.secondary_foreground)
                            .hover(move |style| style.bg(p.hover).text_color(p.foreground))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_cleanup_expanded(expand_id.clone(), cx);
                            }))
                            .child(
                                Icon::new(if is_expanded {
                                    UiIcon::ChevronDown
                                } else {
                                    UiIcon::ChevronRight
                                })
                                .with_size(px(15.)),
                            ),
                    ),
            );

        if is_expanded {
            let project_text = if candidate.project.trim().is_empty() {
                "—"
            } else {
                candidate.project.as_str()
            };
            let mut details = div()
                .ml(px(46.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .border_t_1()
                .border_color(p.divider)
                .px(px(16.))
                .py(px(12.))
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(p.secondary_foreground)
                .child(div().child(i18n::format(CLEANUP_T, "项目：{}", &[&project_text])));
            if !candidate.dependencies.is_empty() {
                details = details.child(div().child(i18n::format(
                    CLEANUP_T,
                    "依赖：{}",
                    &[&candidate.dependencies.join(", ")],
                )));
            }
            if !candidate.files.is_empty() {
                details = details.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(t("文件"))
                        .children(candidate.files.iter().map(|file| {
                            div()
                                .rounded(px(5.))
                                .bg(p.muted)
                                .px(px(8.))
                                .py(px(4.))
                                .font_family("Menlo")
                                .text_size(px(10.))
                                .line_height(px(15.))
                                .text_color(p.foreground)
                                .child(format!(
                                    "{}  ({})",
                                    file.path,
                                    format_bytes(file.size_bytes.max(0) as u64)
                                ))
                        })),
                );
            }
            if !candidate.file_delete_supported {
                if let Some(reason) = candidate.file_delete_reason.as_deref() {
                    details = details.child(
                        div()
                            .text_color(p.accent_red)
                            .child(localize_core_reason(reason)),
                    );
                }
            }
            row = row.child(details);
        }
        row.into_any_element()
    }

    fn cleanup_date_field(&self, which: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let (input, label, action, id) = if which == 0 {
            (
                &self.cleanup_start_input,
                t("开始日期"),
                t("选择开始日期"),
                "cleanup-start-calendar",
            )
        } else {
            (
                &self.cleanup_end_input,
                t("结束日期"),
                t("选择结束日期"),
                "cleanup-end-calendar",
            )
        };
        let open = self.cleanup_picker == Some(which);
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .text_color(p.secondary_foreground)
            .child(div().flex_none().child(label))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .h(px(32.))
                    .pl(px(10.))
                    .pr(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if open { p.border_light } else { p.border })
                    .bg(if open { p.background } else { p.muted })
                    .hover(move |style| style.border_color(p.border_light))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(p.foreground)
                            .child(Input::new(input).appearance(false).aria_label(label)),
                    )
                    .child(
                        div()
                            .id(id)
                            .aria_label(action)
                            .aria_expanded(open)
                            .flex_none()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if open {
                                    this.close_cleanup_calendar(cx);
                                } else {
                                    this.open_cleanup_calendar(which, window, cx);
                                }
                            }))
                            .child(Icon::new(UiIcon::CalendarDays).with_size(px(14.))),
                    )
                    .when(open, |field| {
                        field.child(deferred(self.render_cleanup_calendar(cx)))
                    }),
            )
    }

    pub(crate) fn render_cleanup_calendar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::settings_palette(cx.theme().mode);
        let year = self.cleanup_calendar_year;
        let month = self.cleanup_calendar_month;
        let first =
            NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(|| Local::now().date_naive());
        let (next_year, next_month) = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        let next_first = NaiveDate::from_ymd_opt(next_year, next_month, 1).unwrap_or(first);
        let days_in_month = (next_first - first).num_days().max(1);
        let leading = first.weekday().num_days_from_sunday() as i64;
        let total = ((leading + days_in_month + 6) / 7) * 7;
        let grid_start = first - chrono::Duration::days(leading);
        let cells: Vec<NaiveDate> = (0..total)
            .filter_map(|offset| grid_start.checked_add_signed(chrono::Duration::days(offset)))
            .collect();
        let today = Local::now().date_naive();
        let selected_raw = if self.cleanup_picker == Some(0) {
            self.cleanup_start_input.read(cx).value().trim().to_string()
        } else {
            self.cleanup_end_input.read(cx).value().trim().to_string()
        };
        let selected = NaiveDate::parse_from_str(&selected_raw, "%Y-%m-%d").ok();
        let focused = self.cleanup_calendar_focus_date.unwrap_or(today);
        let english = i18n::is_english();
        let month_label = if english {
            first.format("%B %Y").to_string()
        } else {
            format!("{year} 年 {month} 月")
        };
        let weekdays: [&str; 7] = if english {
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        } else {
            ["日", "一", "二", "三", "四", "五", "六"]
        };

        div()
            .id("cleanup-calendar")
            .track_focus(&self.cleanup_calendar_focus)
            .aria_label(if self.cleanup_picker == Some(0) {
                t("选择开始日期")
            } else {
                t("选择结束日期")
            })
            .on_key_down(cx.listener(Self::on_cleanup_calendar_key_down))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .absolute()
            .top(px(36.))
            .when(self.cleanup_picker == Some(0), |calendar| calendar.left_0())
            .when(self.cleanup_picker == Some(1), |calendar| {
                calendar.right_0()
            })
            .occlude()
            .text_color(p.foreground)
            .p(px(12.))
            .w(px(264.))
            .rounded(px(10.))
            .border_1()
            .border_color(p.border)
            .bg(p.background)
            .shadow(theme::shadow_md())
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(action_button(
                        "calendar-prev",
                        UiIcon::ChevronLeft,
                        t("上个月"),
                        cx,
                        |this, _, cx| this.step_cleanup_calendar(-1, cx),
                    ))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(month_label),
                    )
                    .child(action_button(
                        "calendar-next",
                        UiIcon::ChevronRight,
                        t("下个月"),
                        cx,
                        |this, _, cx| this.step_cleanup_calendar(1, cx),
                    )),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .children(weekdays.into_iter().map(|weekday| {
                        div()
                            .w(px(34.))
                            .text_center()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(p.muted_foreground)
                            .child(weekday)
                    })),
            )
            .child(div().flex().flex_wrap().w(px(238.)).gap(px(2.)).children(
                cells.into_iter().map(|date| {
                    let is_today = date == today;
                    let is_selected = selected == Some(date);
                    let is_future = date > today;
                    let is_current_month = date.month() == month && date.year() == year;
                    let is_focused = date == focused;
                    let mut day = div()
                        .id(ElementId::Name(format!("cal-day-{date}").into()))
                        .aria_label(i18n::format(CLEANUP_T, "选择日期 {}", &[&date]))
                        .aria_selected(is_selected)
                        .size(px(32.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .text_size(px(12.))
                        .line_height(px(17.4))
                        .when(is_selected, |day| {
                            day.bg(p.primary)
                                .text_color(p.primary_foreground)
                                .font_weight(FontWeight::MEDIUM)
                        })
                        .when(!is_selected && is_today, |day| {
                            day.border_1().border_color(p.accent_blue)
                        })
                        .when(!is_selected && is_focused && !is_future, |day| {
                            day.border_1().border_color(p.border_light)
                        })
                        .when(!is_selected && is_future, |day| {
                            day.text_color(p.muted_foreground.opacity(0.35))
                        })
                        .when(!is_selected && !is_future && !is_current_month, |day| {
                            day.text_color(p.muted_foreground.opacity(0.6))
                        })
                        .when(!is_future, |day| {
                            day.cursor_pointer()
                                .hover(move |style| style.bg(p.hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.pick_cleanup_date(date, window, cx);
                                }))
                        })
                        .child(date.day().to_string());
                    if is_selected {
                        day = day.aria_label(i18n::format(CLEANUP_T, "已选日期 {}", &[&date]));
                    }
                    day.into_any_element()
                }),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(p.divider)
                    .child(
                        div()
                            .id("calendar-clear")
                            .aria_label(t("清除日期"))
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.hover).text_color(p.foreground))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.clear_cleanup_date(window, cx);
                            }))
                            .child(t("清除日期")),
                    )
                    .child(
                        div()
                            .id("calendar-today")
                            .aria_label(t("今天"))
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .text_size(px(12.))
                            .line_height(px(17.4))
                            .text_color(p.secondary_foreground)
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.hover).text_color(p.foreground))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.pick_cleanup_date(today, window, cx);
                            }))
                            .child(t("今天")),
                    ),
            )
    }

    pub(crate) fn render_settings_cleanup(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::settings_palette(cx.theme().mode);

        if self.cleanup_executing {
            return div().p_4().child(t("清理中…")).into_any_element();
        }

        if let Some(result) = &self.cleanup_result {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.))
                        .p(px(16.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.card)
                        .child(
                            div()
                                .size(px(32.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .when(result.failed_items > 0, |badge| {
                                    badge.bg(p.accent_red.opacity(0.1)).text_color(p.accent_red)
                                })
                                .when(result.failed_items == 0, |badge| {
                                    badge
                                        .bg(p.accent_blue.opacity(0.1))
                                        .text_color(p.accent_blue)
                                })
                                .child(
                                    Icon::new(if result.failed_items > 0 {
                                        UiIcon::CircleAlert
                                    } else {
                                        UiIcon::Check
                                    })
                                    .with_size(px(16.)),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(t("清理结果")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .line_height(px(17.4))
                                        .text_color(p.secondary_foreground)
                                        .child(i18n::format(
                                            CLEANUP_T,
                                            "成功 {} · 失败 {} · 跳过 {}",
                                            &[
                                                &result.completed_items,
                                                &result.failed_items,
                                                &result.skipped_items,
                                            ],
                                        )),
                                )
                                .child(
                                    div()
                                        .mt(px(4.))
                                        .pt(px(8.))
                                        .border_t_1()
                                        .border_color(p.border)
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .text_color(p.secondary_foreground)
                                        .when(
                                            result.deleted_db_sessions > 0
                                                || result.deleted_messages > 0,
                                            |details| {
                                                details.child(i18n::format(
                                                    CLEANUP_T,
                                                    "删除索引会话 {} 个 · 删除消息 {} 条",
                                                    &[
                                                        &result.deleted_db_sessions,
                                                        &result.deleted_messages,
                                                    ],
                                                ))
                                            },
                                        )
                                        .when(result.deleted_files > 0, |details| {
                                            details.child(i18n::format(
                                                CLEANUP_T,
                                                "删除本地文件 {} 个（{}）",
                                                &[
                                                    &result.deleted_files,
                                                    &format_bytes(
                                                        result.deleted_file_bytes.max(0) as u64
                                                    ),
                                                ],
                                            ))
                                        })
                                        .child(i18n::format(
                                            CLEANUP_T,
                                            "数据库大小：{} → {}",
                                            &[
                                                &format_bytes(result.db_size_before.max(0) as u64),
                                                &format_bytes(result.db_size_after.max(0) as u64),
                                            ],
                                        ))
                                        .when(
                                            result
                                                .items
                                                .iter()
                                                .any(|item| item.status == "pending_db"),
                                            |details| {
                                                details.child(div().text_color(p.accent_red).child(
                                                    t("部分会话的本地文件已删除，索引记录待清理"),
                                                ))
                                            },
                                        ),
                                ),
                        ),
                )
                .child(
                    div().flex().flex_col().gap(px(4.)).children(
                        result
                            .items
                            .iter()
                            .filter(|item| item.error.is_some())
                            .map(|item| {
                                let title = item
                                    .title
                                    .clone()
                                    .filter(|title| !title.trim().is_empty())
                                    .unwrap_or_else(|| item.session_id.clone());
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .px(px(12.))
                                    .py(px(8.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(p.border)
                                    .bg(p.card)
                                    .child(div().text_size(px(14.)).child(title))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .line_height(px(17.4))
                                            .text_color(p.accent_red)
                                            .child(localize_core_reason(
                                                item.error.as_deref().unwrap_or_default(),
                                            )),
                                    )
                            }),
                    ),
                )
                .child(
                    Button::new("cleanup-done")
                        .small()
                        .primary()
                        .label(t("完成"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cleanup_result = None;
                            cx.notify();
                        })),
                )
                .into_any_element();
        }

        if let Some(scan) = &self.cleanup_scan {
            let selected = &self.cleanup_selected;
            let selected_candidates: Vec<&search_index::HistoryCleanupCandidate> = scan
                .candidates
                .iter()
                .filter(|candidate| selected.contains(&candidate.id))
                .collect();
            let file_count: i64 = selected_candidates
                .iter()
                .map(|candidate| candidate.file_count)
                .sum();
            let file_size: i64 = selected_candidates
                .iter()
                .map(|candidate| candidate.file_size_bytes)
                .sum();
            let dependencies_ready = cleanup_dependency_ready(&scan.candidates, selected);
            let files_supported = selected_candidates.iter().all(|candidate| {
                !self.cleanup_delete_files
                    || !candidate.has_local
                    || candidate.file_delete_supported
            });
            let can_execute = !selected.is_empty()
                && dependencies_ready
                && files_supported
                && !self.cleanup_scanning;
            let visible: Vec<&search_index::HistoryCleanupCandidate> = scan
                .candidates
                .iter()
                .filter(|candidate| !self.cleanup_only_selected || selected.contains(&candidate.id))
                .collect();
            let range_label = scan
                .range_end_ms
                .or(scan.range_start_ms)
                .map(format_timestamp)
                .unwrap_or_else(|| "—".into());
            let failed_suffix = if scan.failed_providers.is_empty() {
                String::new()
            } else {
                i18n::format(
                    CLEANUP_T,
                    " · 未能检查：{}",
                    &[&scan.failed_providers.join(", ")],
                )
            };
            let scan_summary = i18n::format(
                CLEANUP_T,
                "时间：{} · 时区偏移 {} 分钟 · 已检查 {} 个来源{}",
                &[
                    &range_label,
                    &scan.timezone_offset_minutes,
                    &scan.checked_providers.len(),
                    &failed_suffix,
                ],
            );

            return div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .justify_between()
                        .gap(px(12.))
                        .p(px(12.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.card)
                        .child(
                            div()
                                .min_w(px(280.))
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(i18n::format(
                                            CLEANUP_T,
                                            "扫描到 {} 个候选会话",
                                            &[&scan.candidates.len()],
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .line_height(px(17.4))
                                        .text_color(p.secondary_foreground)
                                        .child(scan_summary),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Button::new("cleanup-back")
                                        .small()
                                        .label(t("返回条件"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reset_cleanup_preview();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("cleanup-rescan")
                                        .small()
                                        .label(t("重新扫描"))
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.scan_cleanup(cx)),
                                        ),
                                ),
                        ),
                )
                .child(self.cleanup_mode_row(cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            Button::new("cleanup-select-all")
                                .small()
                                .label(t("全选"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.cleanup_select_all(cx)),
                                ),
                        )
                        .child(
                            Button::new("cleanup-clear")
                                .small()
                                .label(t("清空"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.cleanup_clear_selection(cx)),
                                ),
                        )
                        .child(
                            Button::new("cleanup-only-selected")
                                .small()
                                .label(if self.cleanup_only_selected {
                                    t("仅看已选")
                                } else {
                                    t("显示全部")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cleanup_only_selected = !this.cleanup_only_selected;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .ml_auto()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(p.secondary_foreground)
                                .child(i18n::format(
                                    CLEANUP_T,
                                    "已选 {} · 文件 {} · {}",
                                    &[
                                        &selected_candidates.len(),
                                        &file_count,
                                        &format_bytes(file_size.max(0) as u64),
                                    ],
                                )),
                        ),
                )
                .when(!scan.failed_providers.is_empty(), |root| {
                    root.child(
                        div()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.accent_red.opacity(0.25))
                            .bg(p.accent_red.opacity(0.1))
                            .px(px(12.))
                            .py(px(8.))
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(p.accent_red)
                            .child(i18n::format(
                                CLEANUP_T,
                                "以下来源未能检查：{}",
                                &[&scan
                                    .failed_providers
                                    .iter()
                                    .map(|provider| self.provider_name(provider))
                                    .collect::<Vec<_>>()
                                    .join(", ")],
                            )),
                    )
                })
                .child(
                    div()
                        .id("cleanup-candidates")
                        .flex()
                        .flex_col()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.card)
                        .max_h(px(270.))
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .when(visible.is_empty(), |list| {
                            list.child(
                                div()
                                    .h(px(100.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(14.))
                                    .text_color(p.secondary_foreground)
                                    .child(t("没有符合条件的对话")),
                            )
                        })
                        .children(visible.into_iter().map(|candidate| {
                            self.render_cleanup_candidate(candidate, selected, p, cx)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.4))
                                .text_color(p.secondary_foreground)
                                .when(self.cleanup_delete_files, |text| {
                                    text.child(t("删除本地文件后无法恢复"))
                                })
                                .when(!self.cleanup_delete_files, |text| {
                                    text.child(t("仅清理 ACLIV 索引，保留本地文件"))
                                }),
                        )
                        .child(
                            Button::new("cleanup-execute")
                                .small()
                                .primary()
                                .when(!can_execute, |button| button.opacity(0.45))
                                .label(i18n::format(
                                    CLEANUP_T,
                                    "清理所选 ({})",
                                    &[&selected_candidates.len()],
                                ))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.request_cleanup_execute(cx)),
                                ),
                        ),
                )
                .into_any_element();
        }

        let presets = [
            ("3m", t("3 个月前")),
            ("6m", t("6 个月前")),
            ("1y", t("1 年前")),
            ("custom", t("自定义")),
        ];
        let time_range = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(16.))
            .gap_y(px(8.))
            .px(px(16.))
            .py(px(8.))
            .text_size(px(14.))
            .line_height(px(20.))
            .child(t("最后活跃时间"))
            .child(
                div()
                    .flex()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.muted)
                    .p(px(2.))
                    .children(presets.map(|(preset, label)| {
                        let active = self.cleanup_preset == preset;
                        div()
                            .id(format!("cleanup-preset-{preset}"))
                            .role(Role::Button)
                            .aria_label(label)
                            .aria_selected(active)
                            .h(px(30.))
                            .w(px(if self.locale == Locale::Zh { 72. } else { 112. }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(if active {
                                p.border
                            } else {
                                transparent_black()
                            })
                            .text_size(px(13.))
                            .cursor_pointer()
                            .when(active, |button| {
                                button.bg(p.background).font_weight(FontWeight::MEDIUM)
                            })
                            .when(!active, |button| {
                                button
                                    .text_color(p.secondary_foreground)
                                    .hover(move |style| style.text_color(p.foreground))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cleanup_preset = preset.to_owned();
                                this.cleanup_picker = None;
                                this.reset_cleanup_preview();
                                cx.notify();
                            }))
                            .child(label)
                    })),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(cleanup_group(p).child(time_range).when(
                self.cleanup_preset == "custom",
                |card| {
                    card.child(
                        div()
                            .border_t_1()
                            .border_color(p.border)
                            .px(px(16.))
                            .py(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(self.cleanup_date_field(0, cx))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(p.secondary_foreground)
                                    .child("→"),
                            )
                            .child(self.cleanup_date_field(1, cx)),
                    )
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(cleanup_heading(t("来源与项目"), p))
                    .child(
                        cleanup_group(p)
                            .child(self.cleanup_scope(Scope::Providers, cx))
                            .child(self.cleanup_scope(Scope::Projects, cx)),
                    ),
            )
            .child(self.cleanup_mode_row(cx))
            .when_some(self.cleanup_error.clone(), |body, error| {
                body.child(
                    div()
                        .text_size(px(14.))
                        .text_color(p.accent_red)
                        .child(localize_core_reason(&error)),
                )
            })
            .child(
                div().flex().child(
                    div()
                        .id("cleanup-scan")
                        .role(Role::Button)
                        .aria_label(if self.cleanup_scanning { t("扫描中…") } else { t("扫描会话") })
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(32.))
                        .rounded(px(6.))
                        .bg(p.foreground)
                        .text_color(p.background)
                        .px(px(12.))
                        .text_size(px(12.))
                        .line_height(px(17.4))
                        .font_weight(FontWeight::MEDIUM)
                        .when(self.cleanup_scanning, |button| button.opacity(0.45))
                        .when(!self.cleanup_scanning, |button| {
                            button
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| this.scan_cleanup(cx)))
                        })
                        .child(
                            Icon::new(if self.cleanup_scanning {
                                UiIcon::LoaderCircle
                            } else {
                                UiIcon::Search
                            })
                            .with_size(px(13.)),
                        )
                        .child(if self.cleanup_scanning {
                            t("扫描中…")
                        } else {
                            t("扫描会话")
                        }),
                ),
            )
            .into_any_element()
    }
}
