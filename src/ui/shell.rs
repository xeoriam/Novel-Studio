//! Chrome around the workspace: activity bar, tab bar, status bar,
//! explorer dispatch.

use super::*;

impl NovelStudio {
    pub(crate) fn activity_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let modules = Module::NAV;
        let mut bar = div()
            .w(px(layout::ACTIVITY_BAR_W))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .py(px(space::S2))
            .gap(px(space::S1))
            .bg(t.bg_sidebar)
            .border_r_1()
            .border_color(t.border);
        for m in modules {
            let active = self.module == m;
            let tip = m.label().to_string();
            bar = bar.child(
                div()
                    .id(SharedString::from(format!("nav-{}", m.label())))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .w(px(40.0))
                    .h(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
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
                        19.0,
                    ))
                    .child(
                        div()
                            .text_size(px(8.0))
                            .text_color(if active { t.accent } else { t.text_muted })
                            .child(m.label().chars().take(4).collect::<String>()),
                    ),
            );
        }
        bar = bar.child(div().flex_1());
        // theme toggle + settings at bottom
        let theme_label = match self.theme_pref {
            ThemePref::Auto => "Auto",
            ThemePref::Dark => "Dark",
            ThemePref::Light => "Light",
        };
        bar.child(
            div()
                .id("theme-toggle")
                .tooltip(|window, cx| Tooltip::new("主题 Auto / Dark / Light").build(window, cx))
                .w(px(44.0))
                .py(px(space::S1))
                .flex()
                .justify_center()
                .rounded(px(radius::MD))
                .cursor_pointer()
                .hover(|s| s.bg(t.bg_hover))
                .text_size(px(text_size::XS))
                .text_color(t.text_secondary)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.theme_pref = this.theme_pref.next();
                    this.sync_component_theme(window, cx);
                    cx.notify();
                }))
                .child(div().flex().items_center().gap(px(3.0))
                    .child(lucide(
                        match self.theme_pref {
                            ThemePref::Light => include_bytes!("../../assets/icons/sun.svg") as &[u8],
                            _ => include_bytes!("../../assets/icons/moon.svg") as &[u8],
                        },
                        t.text_secondary, 13.0))
                    .child(theme_label)),
        )
        .child(
            div()
                .id("nav-settings")
                .tooltip(|window, cx| Tooltip::new("Settings 设置 (Ctrl+,)").build(window, cx))
                .w(px(40.0))
                .h(px(40.0))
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
                    19.0,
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
                            .text_size(px(text_size::SM))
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
                            .text_size(px(text_size::SM))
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
                            .text_size(px(text_size::SM))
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
                    .text_size(px(text_size::SM))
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
                .text_size(px(text_size::SM))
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
            .text_size(px(text_size::XS))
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
            .child(div().flex_1().child(self.status_msg.clone()))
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
            .w(px(self.explorer_w))
            .h_full()
            .flex()
            .flex_col()
            .bg(t.bg_sidebar)
            .border_r_1()
            .border_color(t.border);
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
