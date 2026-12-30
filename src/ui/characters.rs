//! Characters page, relation graph and relation manager.

use super::*;

impl NovelStudio {
    pub(crate) fn view_characters(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("characters-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(page_header(t, "Characters 人物", "人物卡与关系图；点卡片或双击节点打开详情。右键人物卡或详情区按钮可做 AI 一致性检查（报告优先）。"));
        if self.struct_ai_open_for(Module::Characters) {
            page = page.child(self.struct_ai_panel_for(Module::Characters, t, cx));
        }
        // relation graph (v0.3.0): canvas lines + absolutely positioned nodes
        if let Some(p) = &self.project {
            let chars = p.characters();
            let relations = p.relations();
            if chars.len() >= 2 {
                page = page.child(self.relation_graph(t, cx, &chars, &relations));
            } else if !chars.is_empty() {
                page = page.child(card(t)
                    .child(section_title(t, "人物关系图 Relation Graph"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child("至少需要 2 个人物才能显示关系图。")));
            }
        }
        // card grid (rows of cards)
        if let Some(p) = &self.project {
            let chars = p.characters();
            if chars.is_empty() {
                page = page.child(empty_state(t, cx, "no-characters",
                    |this, _, _| {
                        this.show_explorer = true;
                        this.status_msg = "在左侧 Explorer 填姓名新建人物".into();
                    }));
            }
            let char_page = self.list_pages.get("characters").copied().unwrap_or(0);
            let (char_slice, char_win) = crate::paging::page_slice(&chars, char_page, 12);
            for chunk in char_slice.chunks(3) {
                let mut row = div().flex().gap(px(space::S3));
                for c in chunk {
                    let id = c.id.clone();
                    let (ctx_id, ctx_title) = (c.id.clone(), c.name.clone());
                    let appearances = p.character_appearances(&c.name);
                    row = row.child(
                        card(t)
                            .flex_1()
                            .id(SharedString::from(format!("char-card-{}", c.id)))
                            .cursor_pointer()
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
                                    .text_size(px(crate::theme::scaled_text(text_size::LG)))
                                    .text_color(t.text_primary)
                                    .child(c.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_secondary)
                                    .child(format!("{} · {}", c.identity, c.status)),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_muted)
                                    .child(c.personality.chars().take(60).collect::<String>()),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted)
                                    .child(format!("出场章节：{}", appearances.join("、"))),
                            ),
                    );
                }
                page = page.child(row);
            }
            if char_win.total_pages > 1 {
                page = page.child(pager(t, cx, "characters", char_win));
            }
        }
        // detail editor
        if self.sel_character.is_some() {
            let ai_cid = self.sel_character.clone().unwrap_or_default();
            page = page.child(
                btn(t, "char-ai-check", "AI 人物一致性检查（档案 vs 出场/关系/设定）", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_struct_ai(
                            ai::StructAction::CharacterCheck, "character", &ai_cid.clone(), cx);
                    })),
            );
            page =
                page.child(
                    card(t)
                        .child(section_title(t, "人物详情（自动保存）"))
                        .child(
                            div()
                                .flex()
                                .gap(px(space::S3))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S1))
                                        .child(field_label(t, "姓名"))
                                        .child(Input::new(&self.char_name)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S1))
                                        .child(field_label(t, "别名"))
                                        .child(Input::new(&self.char_aliases)),
                                )
                                .child(
                                    div()
                                        .w(px(90.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S1))
                                        .child(field_label(t, "年龄"))
                                        .child(Input::new(&self.char_age)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(space::S3))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S1))
                                        .child(field_label(t, "身份 / 角色定位"))
                                        .child(Input::new(&self.char_identity)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S1))
                                        .child(field_label(t, "当前状态"))
                                        .child(Input::new(&self.char_status)),
                                ),
                        )
                        .child(field_label(t, "目标与动机"))
                        .child(Input::new(&self.char_goal))
                        .child(field_label(t, "性格"))
                        .child(
                            div()
                                .h(px(70.0))
                                .child(Textarea::new(&self.char_personality).h_full()),
                        ),
                );
            page = page.child(fold_header(t, cx, "characters:detail-more",
                self.section_open("characters:detail-more"), None));
            if self.section_open("characters:detail-more") {
                page = page.child(
                    card(t)
                        .child(field_label(t, "背景"))
                        .child(
                            div()
                                .h(px(90.0))
                                .child(Textarea::new(&self.char_background).h_full()),
                        )
                        .child(field_label(t, "人际关系"))
                        .child(
                            div()
                                .h(px(70.0))
                                .child(Textarea::new(&self.char_relationships).h_full()),
                        )
                        .child(field_label(t, "人物弧线 / 外貌 / 优点 / 缺点"))
                        .child(
                            div()
                                .h(px(90.0))
                                .child(Textarea::new(&self.char_arc).h_full()),
                        )
                        .child(self.relation_manager(t, cx))
                        .child(btn(t, "delete-character", "删除此人物", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                if let Some(id) = &this.sel_character {
                                    this.confirm_delete = Some(format!("character:{id}"));
                                }
                                cx.notify();
                            }),
                        )),
                );
            }
        }
        page = page.child(fold_header(t, cx, "characters:entity",
            self.section_open("characters:entity"), None));
        if self.section_open("characters:entity") {
            page = page.child(self.entity_panel(t, cx));
        }
        page
    }

    pub(crate) fn relation_graph(
        &self,
        t: &Tokens,
        cx: &mut Context<Self>,
        chars: &[Character],
        relations: &[store::Relation],
    ) -> impl IntoElement {
        // v0.7.0: zoom/pan/search/filter-by-identity/collapse-by-
        // identity/auto-layout via the shared graph engine.
        let nodes: Vec<crate::graph::GNode> = chars.iter().map(|c| {
            let identity = if c.identity.trim().is_empty() {
                "未填身份".to_string()
            } else {
                c.identity.trim().to_string()
            };
            crate::graph::GNode {
                id: c.id.clone(),
                label: c.name.clone(),
                filter_key: identity.clone(),
                group: identity,
            }
        }).collect();
        let edges: Vec<crate::graph::GEdge> = relations.iter().map(|r| {
            crate::graph::GEdge {
                from: r.from_id.clone(),
                to: r.to_id.clone(),
                label: r.kind.clone(),
            }
        }).collect();
        let (filter_keys, group_keys) = chip_keys(&nodes);
        let query = self.char_graph_search.read(cx).value().to_string();
        let (view_w, view_h) = (760.0f32, 380.0f32);
        let prep = self.prepare_graph(
            "characters", nodes, edges, &query, 118.0, 44.0, view_w, view_h);
        let hit_count = if query.trim().is_empty() { None } else { Some(prep.hits.len()) };
        let idx = |id: &str| prep.nodes.iter().position(|n| n.id == id);
        // v1.2.0 selection: connected edges highlighted, rest dimmed
        let selected_id = self.char_gv.selected.clone()
            .or_else(|| self.sel_character.clone());
        let lines: Vec<((f32, f32), (f32, f32), f32)> = prep.edges.iter()
            .filter_map(|e| {
                let alpha = match &selected_id {
                    None => 0.75,
                    Some(sel) if &e.from == sel || &e.to == sel => 1.0,
                    Some(_) => 0.18,
                };
                Some((prep.screen_pos[idx(&e.from)?],
                      prep.screen_pos[idx(&e.to)?], alpha))
            })
            .filter(|(a, b, _)| {
                crate::graph::in_viewport(a.0, a.1, view_w, view_h, 140.0)
                    || crate::graph::in_viewport(b.0, b.1, view_w, view_h, 140.0)
            })
            .collect();
        let line_color = t.accent;
        let mut graph = self.graph_pan_zoom(
            div().relative().w(px(view_w)).h(px(view_h)).overflow_hidden()
                .rounded(px(radius::LG)).bg(t.bg_panel)
                .border_1().border_color(t.border),
            "characters", cx, (view_w / 2.0, view_h / 2.0),
        )
        .child(
            gpui::canvas(
                move |bounds, _, _| (bounds, lines),
                move |_, (bounds, lines), window, _| {
                    for ((x1, y1), (x2, y2), alpha) in lines {
                        let mut builder = PathBuilder::stroke(
                            px(if alpha >= 1.0 { 2.2 } else { 1.5 }));
                        builder.move_to(point(bounds.origin.x + px(x1), bounds.origin.y + px(y1)));
                        builder.line_to(point(bounds.origin.x + px(x2), bounds.origin.y + px(y2)));
                        if let Ok(path) = builder.build() {
                            window.paint_path(path, line_color.opacity(alpha));
                        }
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
        // relation labels: pill with solid bg, offset beside the
        // line so text never sits on the stroke (doc 6.1/6.2)
        for e in &prep.edges {
            if let (Some(i), Some(j)) = (idx(&e.from), idx(&e.to)) {
                let (mx, my) = crate::graph::edge_label_pos(
                    prep.screen_pos[i], prep.screen_pos[j], 13.0);
                if !crate::graph::in_viewport(mx, my, view_w, view_h, 60.0) {
                    continue;
                }
                let dim = selected_id.as_ref().is_some_and(
                    |sel| &e.from != sel && &e.to != sel);
                graph = graph.child(
                    div().absolute().left(px(mx - 36.0)).top(px(my - 10.0))
                        .w(px(72.0)).text_center()
                        .px(px(4.0)).py(px(1.0)).rounded(px(8.0))
                        .bg(t.bg_panel).border_1().border_color(t.border)
                        .when(dim, |d| d.opacity(0.35))
                        .text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_secondary)
                        .child(if e.count > 1 {
                            format!("{}×{}", e.label, e.count)
                        } else {
                            e.label.clone()
                        }),
                );
            }
        }
        let searching = !query.trim().is_empty();
        for (i, n) in prep.nodes.iter().enumerate() {
            let (x, y) = prep.screen_pos[i];
            if !crate::graph::in_viewport(x, y, view_w, view_h, 140.0) {
                continue; // viewport culling: long graphs stay light
            }
            let hit = prep.hits.contains(&n.id);
            let selected = !n.aggregate
                && selected_id.as_deref() == Some(n.id.as_str());
            let dragging = self.char_gv.drag.as_ref()
                .is_some_and(|d| d.id == n.id && d.moved);
            let rel_count = relations.iter()
                .filter(|r| r.from_id == n.id || r.to_id == n.id).count();
            let (node_id, group, aggregate) =
                (n.id.clone(), n.group.clone(), n.aggregate);
            let world = prep.world_pos[i];
            let node_id_down = node_id.clone();
            let zoom = prep.zoom;
            let w = (if aggregate { 132.0 } else { 116.0 }) * prep.zoom;
            let sub = if aggregate {
                format!("{} 人 · 点击展开", n.count)
            } else {
                format!("{} · {} 条关系", n.group, rel_count)
            };
            let tip = format!("{}（{}）— 拖动移动，双击打开详情", n.label, sub);
            graph = graph.child(
                div()
                    .id(SharedString::from(format!("graph-node-{}", n.id)))
                    .absolute().left(px(x - w / 2.0)).top(px(y - 24.0 * prep.zoom))
                    .w(px(w)).py(px(space::S1 * prep.zoom))
                    .rounded(px(14.0))
                    .bg(if selected || hit { t.accent } else { t.bg_card })
                    .border(if selected || hit || dragging { px(2.0) } else { px(1.0) })
                    .border_color(if dragging { t.amber }
                                  else if selected { t.accent }
                                  else if hit { t.amber } else { t.border })
                    .when(searching && !hit, |d| d.opacity(0.35))
                    .when(dragging, |d| d.opacity(0.92).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg()))
                    .flex().flex_col().items_center()
                    .cursor_grab().hover(|s| s.bg(t.bg_hover))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_mouse_down(MouseButton::Left, cx.listener(
                        move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if !aggregate {
                                this.graph_node_down(
                                    "characters", &node_id_down,
                                    (event.position.x.as_f32(),
                                     event.position.y.as_f32()),
                                    world, zoom);
                            }
                            cx.notify();
                        }))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if aggregate {
                            this.graph_state_mut("characters").toggle_collapsed(&group);
                        } else if this.graph_click_suppressed("characters", &node_id) {
                            // drag tail: swallow
                        } else if event.click_count() >= 2 {
                            this.open_character(node_id.clone(), window, cx);
                        } else {
                            this.graph_state_mut("characters").selected =
                                Some(node_id.clone());
                            this.status_msg = "已选中节点，双击打开详情".into();
                        }
                        cx.notify();
                    }))
                    .child(div().text_center()
                        .text_size(px(crate::v3::canvas_label_px(text_size::SM, prep.zoom)))
                        .text_color(if selected || hit { t.bg_app } else { t.text_primary })
                        .child(n.label.clone()))
                    .child(div().text_center()
                        .text_size(px(crate::v3::canvas_label_px(text_size::XS, prep.zoom)))
                        .text_color(if selected || hit { t.bg_app } else { t.text_muted })
                        .child(sub)),
            );
        }
        card(t)
            .child(section_title(t, "人物关系图 Relation Graph（拖节点移动并保存 · 双击打开详情 · 聚合节点点击展开）"))
            .child(self.graph_toolbar(
                t, cx, "characters", &self.char_graph_search,
                "按身份筛选", &filter_keys, "按身份折叠", &group_keys, hit_count))
            .child(graph)
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!(
                    "共 {} 个人物 · 当前 {} 个节点（视口内渲染 {}）· {} 条结构化关系（在人物详情中增删）",
                    prep.total, prep.nodes.len(), prep.rendered, relations.len())))
    }

    pub(crate) fn relation_manager(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(px(space::S2))
            .child(field_label(t, "结构化关系（关系图数据源）"));
        let (Some(p), Some(sel)) = (&self.project, &self.sel_character) else {
            return col;
        };
        let chars = p.characters();
        let name_of = |id: &str| chars.iter().find(|c| c.id == id)
            .map(|c| c.name.clone()).unwrap_or_else(|| "（已删除）".into());
        let my_relations: Vec<_> = p.relations().into_iter()
            .filter(|r| &r.from_id == sel || &r.to_id == sel).collect();
        let rel_page = self.list_pages.get("relations").copied().unwrap_or(0);
        let (rel_slice, rel_win) = crate::paging::page_slice(&my_relations, rel_page, 20);
        for r in rel_slice {
            let rid = r.id.clone();
            col = col.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(format!("{} —{}→ {}{}", name_of(&r.from_id), r.kind, name_of(&r.to_id),
                            if r.description.is_empty() { String::new() } else { format!("：{}", r.description) })))
                    .child(btn(t, SharedString::from(format!("del-rel-{rid}")), "删除关系", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.delete_relation(&rid);
                                this.status_msg = "关系已删除".into();
                            }
                            cx.notify();
                        }))),
            );
        }
        if rel_win.total_pages > 1 {
            col = col.child(pager(t, cx, "relations", rel_win));
        }
        // add relation: cycle target + kind/description inputs
        let others: Vec<&Character> = chars.iter().filter(|c| &c.id != sel).collect();
        if !others.is_empty() {
            let target_name = self.rel_target.as_ref()
                .and_then(|id| others.iter().find(|c| &c.id == id))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| others[0].name.clone());
            let other_ids: Vec<String> = others.iter().map(|c| c.id.clone()).collect();
            col = col.child(
                div().flex().gap(px(space::S2)).items_center()
                    .child(btn(t, "rel-target-cycle", format!("对象：{target_name}（点击切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.rel_target.clone()
                                .and_then(|id| other_ids.iter().position(|x| *x == id))
                                .unwrap_or(0);
                            this.rel_target = Some(other_ids[(cur + 1) % other_ids.len()].clone());
                            cx.notify();
                        })))
                    .child(div().flex_1().child(Input::new(&self.rel_kind)))
                    .child(div().flex_1().child(Input::new(&self.rel_desc)))
                    .child(btn(t, "rel-add", "添加关系", true).on_click(cx.listener(
                        |this, _, _, cx| {
                            let kind = this.rel_kind.read(cx).value().to_string();
                            let desc = this.rel_desc.read(cx).value().to_string();
                            if let (Some(sel), Some(p)) = (this.sel_character.clone(), this.project.as_mut()) {
                                let target = this.rel_target.clone().or_else(|| {
                                    p.characters().into_iter().find(|c| c.id != sel).map(|c| c.id)
                                });
                                if let Some(target) = target {
                                    this.status_msg = match p.add_relation(&sel, &target,
                                        if kind.trim().is_empty() { "关系" } else { kind.trim() }, desc.trim()) {
                                        Ok(_) => "关系已添加".into(),
                                        Err(e) => format!("添加失败: {e}"),
                                    };
                                }
                            }
                            cx.notify();
                        },
                    ))),
            );
        }
        col
    }
}
