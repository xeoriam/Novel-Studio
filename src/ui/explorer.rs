//! Explorer panels per module, plus search-hit navigation.

use super::*;

impl NovelStudio {
    pub(crate) fn explorer_projects(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex_1()
            .id("explorer-projects")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S2));
        list = list.child(section_title(t, "Projects 项目"));
        for info in &self.projects {
            let dir = info.dir.clone();
            let active = self
                .project
                .as_ref()
                .map(|p| p.dir == info.dir)
                .unwrap_or(false);
            list = list.child(
                div()
                    .id(SharedString::from(format!("proj-{}", info.meta.id)))
                    .px(px(space::S2))
                    .py(px(space::S2))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .when(active, |d| d.bg(t.bg_hover))
                    .hover(|s| s.bg(t.bg_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_project(dir.clone(), window, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(if active { t.accent } else { t.text_primary })
                            .child(info.meta.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(format!(
                                "{} · {}",
                                info.meta.language,
                                format_time(info.meta.updated_at)
                            )),
                    ),
            );
        }
        list
    }

    pub(crate) fn explorer_manuscript(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex_1()
            .id("explorer-manuscript")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S2));
        list = list.child(Input::new(&self.search_input));
        if !self.search_results.is_empty() {
            list = list.child(section_title(t, "搜索结果"));
            let sr_page = self.list_pages.get("search-results").copied().unwrap_or(0);
            let (sr_slice, sr_win) =
                crate::paging::page_slice(&self.search_results, sr_page, 20);
            for (i, hit) in sr_slice.iter().enumerate() {
                let i = sr_win.start + i;
                let hit = hit.clone();
                let hit_title = hit.title.clone();
                let hit_snippet = hit.snippet.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("hit-{i}")))
                        .px(px(space::S2))
                        .py(px(space::S1))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.bg_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.goto_hit(&hit, window, cx);
                        }))
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_primary)
                                .child(hit_title),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                .text_color(t.text_muted)
                                .child(hit_snippet),
                        ),
                );
            }
            if sr_win.total_pages > 1 {
                list = list.child(pager(t, cx, "search-results", sr_win));
            }
            list = list.child(div().h(px(1.0)).bg(t.border));
        }
        if let Some(p) = &self.project {
            let all_chapters = p.chapters();
            let ch_page = self.list_pages.get("explorer-chapters").copied().unwrap_or(0);
            let (ch_slice, ch_win) =
                crate::paging::page_slice(&all_chapters, ch_page, 10);
            for (ci_off, ch) in ch_slice.iter().enumerate() {
                let ci = ch_win.start + ci_off;
                let ch_id = ch.id.clone();
                let ch_id_up = ch.id.clone();
                let ch_id_down = ch.id.clone();
                let ch_id_del = ch.id.clone();
                let ch_id_add = ch.id.clone();
                let (ch_ctx_id, ch_ctx_title) = (ch.id.clone(), ch.title.clone());
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .px(px(space::S2))
                        .pt(px(space::S2))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_context_menu(ObjectKind::Chapter, MenuTarget {
                                id: ch_ctx_id.clone(), chapter_id: String::new(),
                                title: ch_ctx_title.clone(), lang: "zh".into(),
                            }, event.position, window, cx);
                        }))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(format!("第{}章 {}", ci + 1, ch.title)),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("ch-up-{}", ch.id)))
                                .cursor_pointer()
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        let _ = p.move_chapter(&ch_id_up, -1);
                                    }
                                    cx.notify();
                                }))
                                .child("↑"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("ch-down-{}", ch.id)))
                                .cursor_pointer()
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        let _ = p.move_chapter(&ch_id_down, 1);
                                    }
                                    cx.notify();
                                }))
                                .child("↓"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("ch-add-scene-{}", ch.id)))
                                .cursor_pointer()
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.accent))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let name = {
                                        let v = this.create_input.read(cx).value().to_string();
                                        if v.trim().is_empty() {
                                            "新场景".to_string()
                                        } else {
                                            v
                                        }
                                    };
                                    let created = this
                                        .project
                                        .as_mut()
                                        .and_then(|p| p.add_scene(&ch_id_add, &name).ok());
                                    if let Some(sc) = created {
                                        this.open_scene(
                                            ch_id_add.clone(),
                                            sc.id,
                                            sc.title,
                                            window,
                                            cx,
                                        );
                                    }
                                    cx.notify();
                                }))
                                .child("+场景"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("ch-del-{}", ch.id)))
                                .cursor_pointer()
                                .text_color(t.text_muted)
                                .hover(|s| s.text_color(t.red))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.confirm_delete = Some(format!("chapter:{}", ch_id_del));
                                    cx.notify();
                                }))
                                .child("✕"),
                        ),
                );
                let chapter_scenes = p.scenes(&ch.id);
                let sc_key = format!("explorer-scenes-{}", ch.id);
                let sc_page = self.list_pages.get(&sc_key).copied().unwrap_or(0);
                let (sc_slice, sc_win) =
                    crate::paging::page_slice(&chapter_scenes, sc_page, 20);
                for sc in sc_slice {
                    let active = self.sel_scene.as_deref() == Some(sc.id.as_str());
                    let (cid, sid, title) = (ch_id.clone(), sc.id.clone(), sc.title.clone());
                    let (cid2, sid2) = (ch_id.clone(), sc.id.clone());
                    let sid_del = sc.id.clone();
                    let (sc_ctx_cid, sc_ctx_sid, sc_ctx_title) =
                        (ch_id.clone(), sc.id.clone(), sc.title.clone());
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("scene-{}", sc.id)))
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .ml(px(space::S4))
                            .px(px(space::S2))
                            .py(px(space::S1))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .when(active, |d| d.bg(t.bg_hover))
                            .hover(|s| s.bg(t.bg_hover))
                            .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                this.open_context_menu(ObjectKind::Scene, MenuTarget {
                                    id: sc_ctx_sid.clone(), chapter_id: sc_ctx_cid.clone(),
                                    title: sc_ctx_title.clone(), lang: "zh".into(),
                                }, event.position, window, cx);
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.module = Module::Manuscript;
                                this.open_scene(
                                    cid.clone(),
                                    sid.clone(),
                                    title.clone(),
                                    window,
                                    cx,
                                );
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(if active { t.accent } else { t.text_secondary })
                                    .child(sc.title.clone()),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("sc-up-{}", sc.id)))
                                    .cursor_pointer()
                                    .text_color(t.text_muted)
                                    .hover(|s| s.text_color(t.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(p) = this.project.as_mut() {
                                            let _ = p.move_scene(&cid2, &sid2, -1);
                                        }
                                        cx.notify();
                                    }))
                                    .child("↑"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("sc-del-{}", sc.id)))
                                    .cursor_pointer()
                                    .text_color(t.text_muted)
                                    .hover(|s| s.text_color(t.red))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.confirm_delete = Some(format!("scene:{}", sid_del));
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    );
                }
                if sc_win.total_pages > 1 {
                    list = list.child(pager(t, cx, &sc_key, sc_win));
                }
            }
            if ch_win.total_pages > 1 {
                list = list.child(pager(t, cx, "explorer-chapters", ch_win));
            }
        }
        list.child(div().h(px(space::S2)))
            .child(Input::new(&self.create_input))
            .child(
                btn(t, "add-chapter", "+ 新建章节", true).on_click(cx.listener(
                    |this, _, window, cx| {
                        let name = {
                            let v = this.create_input.read(cx).value().to_string();
                            if v.trim().is_empty() {
                                "未命名章节".to_string()
                            } else {
                                v
                            }
                        };
                        let created = this
                            .project
                            .as_mut()
                            .and_then(|p| p.add_chapter(&name).ok());
                        if let Some(ch) = created {
                            let sc = this
                                .project
                                .as_mut()
                                .and_then(|p| p.add_scene(&ch.id, "场景 1").ok());
                            if let Some(sc) = sc {
                                this.open_scene(ch.id.clone(), sc.id, sc.title, window, cx);
                            }
                        }
                        cx.notify();
                    },
                )),
            )
    }

    pub(crate) fn goto_hit(&mut self, hit: &SearchHit, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        match hit.kind.as_str() {
            "scene" => {
                self.module = Module::Manuscript;
                let title = hit.title.clone();
                self.open_scene(hit.chapter_id.clone(), hit.id.clone(), title, window, cx);
            }
            "character" => {
                self.module = Module::Characters;
                self.open_character(hit.id.clone(), window, cx);
            }
            "world" => {
                self.module = Module::World;
                self.open_world(hit.id.clone(), window, cx);
            }
            "timeline" => {
                self.module = Module::Timeline;
                self.open_event(hit.id.clone(), window, cx);
            }
            "term" => {
                self.module = Module::Knowledge;
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn explorer_characters(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex_1()
            .id("explorer-characters")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S2));
        if let Some(p) = &self.project {
            let all_chars = p.characters();
            let c_page = self.list_pages.get("explorer-characters").copied().unwrap_or(0);
            let (c_slice, c_win) = crate::paging::page_slice(&all_chars, c_page, 30);
            for c in c_slice {
                let active = self.sel_character.as_deref() == Some(c.id.as_str());
                let id = c.id.clone();
                let (ctx_id, ctx_title) = (c.id.clone(), c.name.clone());
                list = list.child(
                    div()
                        .id(SharedString::from(format!("char-{}", c.id)))
                        .px(px(space::S2))
                        .py(px(space::S2))
                        .rounded(px(radius::MD))
                        .cursor_pointer()
                        .when(active, |d| d.bg(t.bg_hover))
                        .hover(|s| s.bg(t.bg_hover))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_context_menu(ObjectKind::Character, MenuTarget {
                                id: ctx_id.clone(), chapter_id: String::new(),
                                title: ctx_title.clone(), lang: "zh".into(),
                            }, event.position, window, cx);
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_character(id.clone(), window, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(if active { t.accent } else { t.text_primary })
                                .child(c.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                .text_color(t.text_muted)
                                .child(c.identity.clone()),
                        ),
                );
            }
            if c_win.total_pages > 1 {
                list = list.child(pager(t, cx, "explorer-characters", c_win));
            }
        }
        list.child(Input::new(&self.create_input)).child(
            btn(t, "add-character", "+ 新建人物", true).on_click(cx.listener(
                |this, _, window, cx| {
                    let name = {
                        let v = this.create_input.read(cx).value().to_string();
                        if v.trim().is_empty() {
                            "新人物".to_string()
                        } else {
                            v
                        }
                    };
                    let mut c = Character {
                        name,
                        ..Default::default()
                    };
                    if let Some(p) = this.project.as_mut() {
                        let _ = p.save_character(&mut c);
                    }
                    let id = c.id.clone();
                    this.open_character(id, window, cx);
                    cx.notify();
                },
            )),
        )
    }

    pub(crate) fn explorer_world(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex_1()
            .id("explorer-world")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S2));
        if let Some(p) = &self.project {
            let mut last_cat = String::new();
            let all_world = p.world_entries();
            let w_page = self.list_pages.get("explorer-world").copied().unwrap_or(0);
            let (w_slice, w_win) = crate::paging::page_slice(&all_world, w_page, 30);
            for e in w_slice {
                if e.category != last_cat {
                    last_cat = e.category.clone();
                    list = list.child(div().pt(px(space::S2)).child(section_title(t, &e.category)));
                }
                let active = self.sel_world.as_deref() == Some(e.id.as_str());
                let id = e.id.clone();
                let (ctx_id, ctx_title) = (e.id.clone(), e.title.clone());
                let status_color = match e.status.as_str() {
                    "Confirmed" => t.green,
                    "Conflicted" => t.red,
                    "Deprecated" => t.gray,
                    _ => t.amber,
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("world-{}", e.id)))
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .px(px(space::S2))
                        .py(px(space::S1))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .when(active, |d| d.bg(t.bg_hover))
                        .hover(|s| s.bg(t.bg_hover))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_context_menu(ObjectKind::WorldEntry, MenuTarget {
                                id: ctx_id.clone(), chapter_id: String::new(),
                                title: ctx_title.clone(), lang: "zh".into(),
                            }, event.position, window, cx);
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_world(id.clone(), window, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(status_color),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(if active { t.accent } else { t.text_primary })
                                .child(e.title.clone()),
                        ),
                );
            }
            if w_win.total_pages > 1 {
                list = list.child(pager(t, cx, "explorer-world", w_win));
            }
        }
        list.child(Input::new(&self.create_input)).child(
            btn(t, "add-world", "+ 新建设定", true).on_click(cx.listener(|this, _, window, cx| {
                let title = {
                    let v = this.create_input.read(cx).value().to_string();
                    if v.trim().is_empty() {
                        "新设定".to_string()
                    } else {
                        v
                    }
                };
                let mut e = WorldEntry {
                    category: "Geography 地理".into(),
                    title,
                    status: "Draft".into(),
                    ..Default::default()
                };
                if let Some(p) = this.project.as_mut() {
                    let _ = p.save_world_entry(&mut e);
                }
                let id = e.id.clone();
                this.open_world(id, window, cx);
                cx.notify();
            })),
        )
    }

    pub(crate) fn explorer_timeline(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .flex_1()
            .id("explorer-timeline")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S2));
        list = list.child(
            div()
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child("按 Story Time 排序；Creation Time 见详情"),
        );
        if let Some(p) = &self.project {
            let all_events = p.timeline_events();
            let e_page = self.list_pages.get("explorer-timeline").copied().unwrap_or(0);
            let (e_slice, e_win) = crate::paging::page_slice(&all_events, e_page, 30);
            for e in e_slice {
                let active = self.sel_event.as_deref() == Some(e.id.as_str());
                let id = e.id.clone();
                let (ctx_id, ctx_title) = (e.id.clone(), e.title.clone());
                list = list.child(
                    div()
                        .id(SharedString::from(format!("evt-{}", e.id)))
                        .px(px(space::S2))
                        .py(px(space::S2))
                        .rounded(px(radius::MD))
                        .cursor_pointer()
                        .when(active, |d| d.bg(t.bg_hover))
                        .hover(|s| s.bg(t.bg_hover))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_context_menu(ObjectKind::TimelineEvent, MenuTarget {
                                id: ctx_id.clone(), chapter_id: String::new(),
                                title: ctx_title.clone(), lang: "zh".into(),
                            }, event.position, window, cx);
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_event(id.clone(), window, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                .text_color(t.accent)
                                .child(e.story_time.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(e.title.clone()),
                        ),
                );
            }
            if e_win.total_pages > 1 {
                list = list.child(pager(t, cx, "explorer-timeline", e_win));
            }
        }
        list.child(Input::new(&self.create_input)).child(
            btn(t, "add-event", "+ 新建事件", true).on_click(cx.listener(|this, _, window, cx| {
                let title = {
                    let v = this.create_input.read(cx).value().to_string();
                    if v.trim().is_empty() {
                        "新事件".to_string()
                    } else {
                        v
                    }
                };
                let mut e = TimelineEvent {
                    title,
                    story_time: "未定".into(),
                    ..Default::default()
                };
                if let Some(p) = this.project.as_mut() {
                    let _ = p.save_timeline_event(&mut e);
                }
                let id = e.id.clone();
                this.open_event(id, window, cx);
                cx.notify();
            })),
        )
    }
}
