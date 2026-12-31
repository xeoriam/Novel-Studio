//! Chrome around the workspace: activity bar, tab bar, status bar,
//! explorer dispatch.

use super::*;

impl NovelStudio {
    pub(crate) fn activity_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let modules = Module::NAV;
        let mut bar = div()
            .relative()
            .w(px(layout::ACTIVITY_BAR_W))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(space::S2))
            .gap(px(space::S1))
            .bg(t.bg_sidebar)
            .border_r_1()
            .border_color(t.border)
            .child(self.container_grain_canvas(0xa11ce));
        for (i, m) in modules.into_iter().enumerate() {
            // v1.3.0 grouping: writing modules, then knowledge/AI/
            // editing/professional below a quiet separator.
            if i == 6 {
                bar = bar.child(div().w(px(24.0)).h(px(1.0)).bg(t.border)
                    .my(px(space::S1)));
            }
            let active = self.module == m;
            let tip = m.label().to_string();
            bar = bar.child(
                div()
                    .id(SharedString::from(format!("nav-{}", m.label())))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .w(px(48.0))
                    .h(px(46.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.0))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .when(active, |d| d.bg(t.bg_hover))
                    .hover(|s| s.bg(t.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.module = m;
                        cx.notify();
                    }))
                    .child(lucide(
                        m.icon(),
                        if active { t.accent } else { t.text_secondary },
                        20.0,
                    ))
                    .child(
                        // v3.0.0: 8px label dead; XS token, hierarchy
                        // by weight + ink, not by shrinking.
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active { t.accent } else { t.text_secondary })
                            .child(m.short_label()),
                    ),
            );
        }
        bar = bar.child(div().flex_1());
        // theme toggle + settings at bottom
        let theme_label = match self.appearance {
            crate::v2::Appearance::DayStudy => "日间",
            crate::v2::Appearance::NightStudy => "夜间",
            crate::v2::Appearance::HighContrast => "高对比",
        };
        bar.child(
            div()
                .id("theme-toggle")
                .tooltip(|window, cx| Tooltip::new("外观 日间书房 / 夜间书房 / 高对比").build(window, cx))
                .w(px(52.0))
                .py(px(space::S2))
                .flex()
                .justify_center()
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_hover))
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_secondary)
                .on_click(cx.listener(|this, _, window, cx| {
                    let next = this.appearance.next();
                    this.set_appearance(next);
                    this.sync_component_theme(window, cx);
                    cx.notify();
                }))
                .child(div().flex().items_center().gap(px(3.0))
                    .child(lucide(
                        match self.appearance {
                            crate::v2::Appearance::DayStudy => include_bytes!("../../assets/icons/sun.svg") as &[u8],
                            _ => include_bytes!("../../assets/icons/moon.svg") as &[u8],
                        },
                        t.text_secondary, 13.0))
                    .child(theme_label)),
        )
        .child(
            div()
                .id("nav-settings")
                .tooltip(|window, cx| Tooltip::new("Settings 设置 (Ctrl+,)").build(window, cx))
                .w(px(48.0))
                .h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::MD))
                .cursor_pointer()
                .when(self.module == Module::Settings, |d| d.bg(t.bg_hover))
                .hover(|s| s.bg(t.bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.module = Module::Settings;
                    this.refresh_git_log();
                    cx.notify();
                }))
                .child(lucide(
                    Module::Settings.icon(),
                    if self.module == Module::Settings { t.accent } else { t.text_secondary },
                    20.0,
                )),
        )
    }

    pub(crate) fn tab_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .h(px(layout::TAB_BAR_H))
            .flex()
            .items_center()
            .gap(px(space::S1))
            .px(px(space::S2))
            .bg(t.bg_sidebar)
            .border_b_1()
            .border_color(t.border)
            .id("tab-bar")
            .overflow_x_scroll();
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = self.active_tab == Some(i);
            let kind = tab.kind.clone();
            let pinned = tab.pinned;
            let (ctx_id, ctx_title) = (i.to_string(), tab.title.clone());
            bar = bar.child(
                div()
                    .id(SharedString::from(format!("tab-{i}")))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S3))
                    .py(px(space::S1))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .bg(if active { t.bg_card } else { t.bg_sidebar })
                    .border_1()
                    .border_color(if active { t.border } else { t.bg_sidebar })
                    .hover(|s| s.bg(t.bg_hover))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_context_menu(ObjectKind::Tab, MenuTarget {
                            id: ctx_id.clone(), chapter_id: String::new(),
                            title: ctx_title.clone(), lang: "zh".into(),
                        }, event.position, window, cx);
                    }))
                    .on_drag(
                        TabDrag { index: i, title: tab.title.clone() },
                        |drag: &TabDrag, _, _, cx| cx.new(|_| drag.clone()),
                    )
                    .on_drop(cx.listener(move |this, drag: &TabDrag, _, cx| {
                        // Drag-reorder tabs (v0.5.0), persisted via layout.json.
                        if drag.index != i && drag.index < this.tabs.len() && i < this.tabs.len() {
                            let moved = this.tabs.remove(drag.index);
                            this.tabs.insert(i, moved);
                            this.active_tab = Some(i);
                            this.persist_layout();
                            this.status_msg = "标签顺序已调整（拖拽排序，重启后恢复）".into();
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active_tab = Some(i);
                        match &kind {
                            TabKind::Scene {
                                chapter_id,
                                scene_id,
                            } => {
                                this.module = Module::Manuscript;
                                let title = this
                                    .tabs
                                    .get(i)
                                    .map(|t| t.title.clone())
                                    .unwrap_or_default();
                                this.open_scene(
                                    chapter_id.clone(),
                                    scene_id.clone(),
                                    title,
                                    window,
                                    cx,
                                );
                            }
                            TabKind::Character { id } => {
                                this.module = Module::Characters;
                                this.open_character(id.clone(), window, cx);
                            }
                            TabKind::World { id } => {
                                this.module = Module::World;
                                this.open_world(id.clone(), window, cx);
                            }
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(if active {
                                t.text_primary
                            } else {
                                t.text_secondary
                            })
                            .child(tab.title.clone()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("tab-pin-{i}")))
                            .tooltip(move |window, cx| Tooltip::new(
                                if pinned { "取消固定标签" } else { "固定标签（重启后恢复）" })
                                .build(window, cx))
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(if pinned { t.accent } else { t.text_muted })
                            .cursor_pointer()
                            .hover(|s| s.text_color(t.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_pin_tab(i);
                                cx.notify();
                            }))
                            .child(if pinned {
                                lucide(include_bytes!("../../assets/icons/pin.svg"),
                                    t.accent, 12.0).into_any_element()
                            } else {
                                div().child("◇").into_any_element()
                            }),
                    )
                    .when(!pinned, |d| d.child(
                        div()
                            .id(SharedString::from(format!("tab-close-{i}")))
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_muted)
                            .cursor_pointer()
                            .hover(|s| s.text_color(t.red))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if i < this.tabs.len() && !this.tabs[i].pinned {
                                    let closed = this.tabs.remove(i);
                                    this.writing.closed_tabs.retain(
                                        |(k, _)| k != &closed.kind);
                                    this.writing.closed_tabs.insert(
                                        0, (closed.kind, closed.title));
                                    this.writing.closed_tabs.truncate(12);
                                    this.active_tab = if this.tabs.is_empty() {
                                        None
                                    } else {
                                        Some(this.tabs.len() - 1)
                                    };
                                }
                                cx.notify();
                            }))
                            .child("×"),
                    )),
            );
        }
        if self.tabs.is_empty() {
            bar = bar.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("Novel Studio — 本地优先小说创作工作站"),
            );
        }
        bar.child(div().flex_1()).child(
            div()
                .id("tab-recent")
                .tooltip(|window, cx| Tooltip::new("最近访问（Ctrl+K）").build(window, cx))
                .px(px(space::S2))
                .py(px(space::S1))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_hover))
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_secondary)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.palette_open = true;
                    cx.notify();
                }))
                .child("最近访问"),
        )
    }

    pub(crate) fn status_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let (project_name, words) = match &self.project {
            Some(p) => (p.meta.name.clone(), p.stats().total_words),
            None => ("无项目".into(), 0),
        };
        // Degraded-mode label always visible in the status bar.
        let model = self.ai_mode().label();
        div()
            .h(px(layout::STATUS_BAR_H))
            .flex()
            .items_center()
            .gap(px(space::S4))
            .px(px(space::S3))
            .bg(t.bg_sidebar)
            .border_t_1()
            .border_color(t.border)
            .text_size(px(crate::theme::scaled_text(text_size::XS)))
            .text_color(t.text_secondary)
            .child(div().text_color(t.accent).child(project_name))
            .when(self.project.as_ref().is_some_and(|p| p.is_read_only()), |d| {
                d.child(div().text_color(t.amber).child("只读（另一实例持有锁）"))
            })
            .child(format!("总字数 {words}"))
            .when(self.project.as_ref().is_some_and(|p| {
                p.goal("daily", "").is_some() || p.goal("session", "").is_some()
            }), |d| {
                let label = self.project.as_ref().map(|p| {
                    let mut parts = Vec::new();
                    if let Some(g) = p.goal("daily", "") {
                        parts.push(format!("今日 {}/{} 字", p.today_words(), g.target));
                    }
                    if let Some(g) = p.goal("session", "") {
                        parts.push(format!("会话目标 {} 字", g.target));
                    }
                    parts.join(" · ")
                }).unwrap_or_default();
                d.child(div().text_color(t.accent).child(label))
            })
            .child(
                div()
                    .text_color(if self.save_status.starts_with("Saved") {
                        t.green
                    } else {
                        t.red
                    })
                    .child(self.save_status.clone()),
            )
            .child({
                // v2.0.0 unified feedback: kind dot + message, one
                // language for save/check/export/backup outcomes.
                let kind = crate::v2::classify_feedback(&self.status_msg);
                let dot = match kind {
                    crate::v2::FeedbackKind::Success => t.green,
                    crate::v2::FeedbackKind::Warning => t.amber,
                    crate::v2::FeedbackKind::Error => t.red,
                    crate::v2::FeedbackKind::Info => t.accent,
                };
                div().flex_1().flex().items_center().gap(px(space::S2))
                    .when(!self.status_msg.is_empty(), |d| d
                        .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(dot))
                        .child(self.status_msg.clone()))
                    .when_some(self.job.as_ref().filter(|j| j.is_active()), |d, job| {
                        d.child(div().text_color(t.accent).child(job.status_line()))
                    })
                    .when(self.job_cancel.is_some()
                        && self.job.as_ref().map(|j| j.is_active()).unwrap_or(false), |d| {
                        d.child(
                            div().id("job-cancel")
                                .px(px(space::S2)).rounded(px(radius::MD))
                                .bg(t.bg_hover).text_color(t.red)
                                .cursor_pointer()
                                .hover(|s| s.text_color(t.text_primary))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(cancel) = &this.job_cancel {
                                        cancel.cancel();
                                    }
                                    this.status_msg =
                                        "已请求取消（后台任务在分块间检查取消标志）".into();
                                    cx.notify();
                                }))
                                .child("取消任务"))
                    })
            })
            .when(self.last_deleted.is_some(), |d| {
                let title = self.last_deleted.as_ref().map(|(_, t)| t.clone()).unwrap_or_default();
                d.child(
                    div()
                        .id("undo-delete")
                        .px(px(space::S2))
                        .rounded(px(radius::MD))
                        .bg(t.bg_hover)
                        .text_color(t.accent)
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text_primary))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some((trash_id, _)) = this.last_deleted.take() {
                                let result = this.project.as_mut().map(|p| p.trash_restore(&trash_id));
                                this.status_msg = match result {
                                    Some(Ok(_)) => "已撤销删除，内容已恢复".into(),
                                    Some(Err(e)) => format!("撤销失败: {e}"),
                                    None => "无项目".into(),
                                };
                                this.select_first_scene(window, cx);
                            }
                            cx.notify();
                        }))
                        .child(format!("撤销删除「{title}」")),
                )
            })
            .when(self.project.as_ref().and_then(|p| p.backup_reminder(
                self.writing.backup_reminder_days, store::now_secs_pub())).is_some(), |d| {
                let msg = self.project.as_ref().and_then(|p| p.backup_reminder(
                    self.writing.backup_reminder_days, store::now_secs_pub()))
                    .unwrap_or_default();
                d.child(div().text_color(t.amber).child(format!("⏰ {msg}")))
            })
            .child(model)
            .when_some(self.update_available.clone(), |d, upd| {
                let url = upd.url.clone();
                let latest = upd.latest.clone();
                let latest2 = latest.clone();
                d.child(
                    div()
                        .id("update-open-download")
                        .px(px(space::S2))
                        .rounded(px(radius::MD))
                        .bg(t.bg_hover)
                        .text_color(t.accent)
                        .cursor_pointer()
                        .hover(|s| s.text_color(t.text_primary))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.status_msg = match crate::update::open_download_page(&url) {
                                Ok(()) => format!(
                                    "已打开下载页（新版本 {}）；下载后请核对 SHA256 再安装",
                                    latest2),
                                Err(e) => format!("打开下载页失败: {e}"),
                            };
                            cx.notify();
                        }))
                        .child(format!("⬆ 新版本 {latest} · 打开下载页")),
                )
            })
            .child(
                div()
                    .id("toggle-explorer")
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.text_primary))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_explorer = !this.show_explorer;
                        this.persist_layout();
                        cx.notify();
                    }))
                    .child(format!("Explorer {}", self.binding_for("explorer"))),
            )
            .child(
                div()
                    .id("toggle-inspector")
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.text_primary))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_inspector = !this.show_inspector;
                        this.persist_layout();
                        cx.notify();
                    }))
                    .child(format!("Inspector {}", self.binding_for("inspector"))),
            )
    }

    pub(crate) fn explorer(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div()
            .relative()
            .w(px(self.explorer_w))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.bg_sidebar)
            .border_r_1()
            .border_color(t.border)
            .child(self.container_grain_canvas(0xe9910));
        col = col.child(
            div()
                .px(px(space::S3))
                .py(px(space::S2))
                .flex()
                .items_center()
                .gap(px(space::S1))
                .child(section_title(t, self.module.label()))
                .child(div().flex_1())
                // v0.8.0 R-01: Explorer top toggle 模块 / Binder.
                .child(btn(t, "explorer-mode-module", "模块", !self.explorer_binder)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.explorer_binder = false;
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "explorer-mode-binder", "Binder", self.explorer_binder)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.explorer_binder = true;
                        this.persist_layout();
                        cx.notify();
                    }))),
        );
        let body: AnyElement = if self.explorer_binder {
            self.explorer_binder(t, cx).into_any_element()
        } else { match self.module {
            Module::Manuscript | Module::Plot => self.explorer_manuscript(t, cx).into_any_element(),
            Module::Characters => self.explorer_characters(t, cx).into_any_element(),
            Module::World => self.explorer_world(t, cx).into_any_element(),
            Module::Timeline => self.explorer_timeline(t, cx).into_any_element(),
            _ => self.explorer_projects(t, cx).into_any_element(),
        } };
        col.child(body)
    }
}

impl NovelStudio {
    /// v2.0.0 toast overlay: ceremony feedback (export/check
    /// completion) in one place, auto-expiring, never modal.
    pub(crate) fn toast_overlay(&self, t: &Tokens, _cx: &mut Context<Self>) -> Div {
        let now = store::now_secs_pub();
        let mut col = div()
            .absolute()
            .right(px(space::S4))
            .bottom(px(layout::STATUS_BAR_H + space::S3))
            .flex()
            .flex_col()
            .gap(px(space::S2));
        for toast in self.toasts.visible(now) {
            let dot = match toast.kind {
                crate::v2::FeedbackKind::Success => t.green,
                crate::v2::FeedbackKind::Warning => t.amber,
                crate::v2::FeedbackKind::Error => t.red,
                crate::v2::FeedbackKind::Info => t.accent,
            };
            col = col.child(
                floating_surface(t)
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S3))
                    .py(px(space::S2))
                    .child(div().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(dot))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_primary)
                            .child(toast.message.clone()),
                    ),
            );
        }
        col
    }

    /// v2.0.0 progressive hint banner (dashboard): appears when
    /// the work reaches the step, dismissible forever.
    pub(crate) fn hint_banner(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return div() };
        let stats = p.stats();
        let milestones = crate::v2::Milestones {
            chapters: stats.chapter_count,
            scenes: stats.scene_count,
            words: stats.total_words,
            exported_once: self.exported_once,
            restructured_once: self.restructured_once,
            has_snapshot: false,
        };
        let Some(hint) = crate::v2::next_hint(&milestones, &self.dismissed_hints)
        else {
            return div();
        };
        let key = hint.key.to_string();
        div()
            .flex()
            .items_center()
            .gap(px(space::S3))
            .px(px(space::S3))
            .py(px(space::S2))
            .rounded(px(radius::MD))
            .bg(t.bg_hover)
            .child(
                div()
                    .flex_1()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary)
                    .child(hint.text),
            )
            .child(btn(t, "hint-dismiss", "知道了", false).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.dismissed_hints.insert(key.clone());
                    this.persist_layout();
                    cx.notify();
                }),
            ))
    }
}
