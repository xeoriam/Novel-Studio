//! Worldbuilding page and world graph.

use super::*;

impl NovelStudio {
    pub(crate) fn view_world(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("world-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                div().flex().items_center().gap(px(space::S3))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::LG)))
                        .text_color(t.text_primary).child("World 世界观"))
                    .child(btn(t, "world-view-detail", "详情 Detail", !self.world_graph)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.world_graph = false; cx.notify();
                        })))
                    .child(btn(t, "world-view-graph", "关系图谱 Graph", self.world_graph)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.world_graph = true; cx.notify();
                        }))),
            )
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child("分类树在左侧；选中条目后在此编辑，状态 Draft / Confirmed / Deprecated / Conflicted。右键条目或详情区按钮可做 AI 设定冲突检查（报告优先）。"));
        if self.struct_ai_open_for(Module::World) {
            page = page.child(self.struct_ai_panel_for(Module::World, t, cx));
        }
        if self.world_graph {
            page = page.child(self.world_graph_view(t, cx));
        }
        if self.sel_world.is_none() {
            return page.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(t.text_muted)
                    .child("在左侧分类树选择一个设定条目，或新建设定。"),
            );
        }
        let status = self
            .project
            .as_ref()
            .and_then(|p| {
                p.world_entries()
                    .into_iter()
                    .find(|e| Some(&e.id) == self.sel_world.as_ref())
            })
            .map(|e| e.status)
            .unwrap_or_else(|| "Draft".into());
        let ai_wid = self.sel_world.clone().unwrap_or_default();
        page = page.child(
            btn(t, "world-ai-check", "AI 设定冲突检查（条目之间及与正文）", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_struct_ai(
                        ai::StructAction::WorldCheck, "world", &ai_wid.clone(), cx);
                })),
        );
        page = page.child(
            card(t)
                .child(section_title(t, "设定详情（自动保存）"))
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
                                .child(field_label(t, "分类 Category"))
                                .child(Input::new(&self.world_category)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(field_label(t, "标题"))
                                .child(Input::new(&self.world_title)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(field_label(t, "标签"))
                                .child(Input::new(&self.world_tags)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S2))
                        .child(field_label(t, "状态"))
                        .child(
                            btn(
                                t,
                                "cycle-world-status",
                                format!("{status}（点击切换）"),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let (Some(id), Some(p)) =
                                    (this.sel_world.clone(), this.project.as_mut())
                                {
                                    if let Some(mut e) =
                                        p.world_entries().into_iter().find(|e| e.id == id)
                                    {
                                        e.status = match e.status.as_str() {
                                            "Draft" => "Confirmed".into(),
                                            "Confirmed" => "Deprecated".into(),
                                            "Deprecated" => "Conflicted".into(),
                                            _ => "Draft".into(),
                                        };
                                        let _ = p.save_world_entry(&mut e);
                                    }
                                }
                                cx.notify();
                            })),
                        ),
                )
                .child(field_label(t, "设定正文"))
                .child(
                    div()
                        .h(px(320.0))
                        .child(Textarea::new(&self.world_body).h_full()),
                )
                .child(
                    btn(t, "delete-world", "删除此设定", false).on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Some(id) = &this.sel_world {
                                this.confirm_delete = Some(format!("world:{id}"));
                            }
                            cx.notify();
                        },
                    )),
                ),
        );
        page = page.child(fold_header(t, cx, "world:entity",
            self.section_open("world:entity"), None));
        if self.section_open("world:entity") {
            page = page.child(self.entity_panel(t, cx));
        }
        page
    }

    /// Worldbuilding relation graph (v0.5.0; v0.7.0 zoom/pan/
    /// search/filter-by-category/collapse-by-category/auto-layout):
    /// nodes colored by category, stored links solid + body-mention
    /// links derived.
    pub(crate) fn world_graph_view(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut col = div().flex().flex_col().gap(px(space::S3));
        let Some(p) = &self.project else { return col };
        let entries = p.world_entries();
        let links = p.world_graph_links();
        let categories: Vec<String> = {
            let mut v: Vec<String> = Vec::new();
            for e in &entries {
                if !v.contains(&e.category) { v.push(e.category.clone()); }
            }
            v
        };
        let palette = [t.accent, t.green, t.amber, t.blue, t.red];
        let color_of = |cat: &str| {
            categories.iter().position(|c| c == cat)
                .map(|i| palette[i % palette.len()]).unwrap_or(t.accent)
        };
        let nodes: Vec<crate::graph::GNode> = entries.iter().map(|e| {
            crate::graph::GNode {
                id: e.id.clone(),
                label: e.title.clone(),
                filter_key: e.category.clone(),
                group: e.category.clone(),
            }
        }).collect();
        let edges: Vec<crate::graph::GEdge> = links.iter().map(|l| {
            crate::graph::GEdge {
                from: l.from_id.clone(),
                to: l.to_id.clone(),
                label: if l.derived { "提及".into() } else { l.kind.clone() },
            }
        }).collect();
        let (filter_keys, group_keys) = chip_keys(&nodes);
        let query = self.world_graph_search.read(cx).value().to_string();
        let (view_w, view_h) = (760.0f32, 380.0f32);
        let prep = self.prepare_graph(
            "world", nodes, edges, &query, 122.0, 44.0, view_w, view_h);
        let hit_count = if query.trim().is_empty() { None } else { Some(prep.hits.len()) };
        let derived_ids: Vec<(String, String)> = links.iter()
            .filter(|l| l.derived)
            .map(|l| (l.from_id.clone(), l.to_id.clone())).collect();
        let idx = |id: &str| prep.nodes.iter().position(|n| n.id == id);
        let selected_id = self.world_gv.selected.clone()
            .or_else(|| self.sel_world.clone());
        let lines: Vec<((f32, f32), (f32, f32), bool, f32)> = prep.edges.iter()
            .filter_map(|e| {
                let derived = derived_ids.iter()
                    .any(|(a, b)| a == &e.from && b == &e.to);
                let alpha = match &selected_id {
                    None => 0.8,
                    Some(sel) if &e.from == sel || &e.to == sel => 1.0,
                    Some(_) => 0.18,
                };
                Some((prep.screen_pos[idx(&e.from)?],
                      prep.screen_pos[idx(&e.to)?], derived, alpha))
            })
            .filter(|(a, b, _, _)| {
                crate::graph::in_viewport(a.0, a.1, view_w, view_h, 140.0)
                    || crate::graph::in_viewport(b.0, b.1, view_w, view_h, 140.0)
            })
            .collect();
        let (solid, derived_c) = (t.accent, t.text_muted);
        let mut graph = self.graph_pan_zoom(
            div().relative().w(px(view_w)).h(px(view_h)).overflow_hidden()
                .rounded(px(radius::LG)).bg(t.bg_panel)
                .border_1().border_color(t.border),
            "world", cx, (view_w / 2.0, view_h / 2.0),
        )
        .child(gpui::canvas(
            move |bounds, _, _| (bounds, lines),
            move |_, (bounds, lines), window, _| {
                for ((x1, y1), (x2, y2), derived, alpha) in lines {
                    let mut builder = PathBuilder::stroke(px(
                        if alpha >= 1.0 { 2.4 } else if derived { 1.0 } else { 1.8 }));
                    builder.move_to(point(bounds.origin.x + px(x1), bounds.origin.y + px(y1)));
                    builder.line_to(point(bounds.origin.x + px(x2), bounds.origin.y + px(y2)));
                    if let Ok(path) = builder.build() {
                        window.paint_path(path,
                            (if derived { derived_c } else { solid }).opacity(alpha));
                    }
                }
            },
        ).absolute().inset_0());
        // v1.2.0: edge labels as pills beside the line
        for e in &prep.edges {
            if e.label.is_empty() { continue; }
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
                        .child(e.label.clone()),
                );
            }
        }
        let searching = !query.trim().is_empty();
        for (i, n) in prep.nodes.iter().enumerate() {
            let (x, y) = prep.screen_pos[i];
            if !crate::graph::in_viewport(x, y, view_w, view_h, 140.0) {
                continue;
            }
            let hit = prep.hits.contains(&n.id);
            let selected = !n.aggregate
                && selected_id.as_deref() == Some(n.id.as_str());
            let dragging = self.world_gv.drag.as_ref()
                .is_some_and(|d| d.id == n.id && d.moved);
            let (node_id, group, aggregate) =
                (n.id.clone(), n.group.clone(), n.aggregate);
            let node_id_down = node_id.clone();
            let world = prep.world_pos[i];
            let zoom = prep.zoom;
            let w = (if aggregate { 132.0 } else { 120.0 }) * prep.zoom;
            let sub = if aggregate {
                format!("{} 条 · 点击展开", n.count)
            } else {
                n.group.clone()
            };
            let tip = format!("{}（{}）— 拖动移动，双击打开详情", n.label, sub);
            graph = graph.child(
                div().id(SharedString::from(format!("wgraph-node-{}", n.id)))
                    .absolute().left(px(x - w / 2.0)).top(px(y - 24.0 * prep.zoom))
                    .w(px(w)).py(px(space::S1 * prep.zoom))
                    .rounded(px(14.0))
                    .bg(if selected || hit { color_of(&n.group) } else { t.bg_card })
                    .border_2().border_color(
                        if dragging { t.amber } else { color_of(&n.group) })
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
                                    "world", &node_id_down,
                                    (event.position.x.as_f32(),
                                     event.position.y.as_f32()),
                                    world, zoom);
                            }
                            cx.notify();
                        }))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if aggregate {
                            this.graph_state_mut("world").toggle_collapsed(&group);
                        } else if this.graph_click_suppressed("world", &node_id) {
                            // drag tail: swallow
                        } else if event.click_count() >= 2 {
                            this.open_world(node_id.clone(), window, cx);
                        } else {
                            this.graph_state_mut("world").selected =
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
        let stored = links.iter().filter(|l| !l.derived).count();
        let derived = links.len() - stored;
        col = col.child(
            card(t)
                .child(section_title(t, "世界观关系图谱 World Graph（拖节点移动并保存 · 双击打开详情 · 聚合节点点击展开）"))
                .child(self.graph_toolbar(
                    t, cx, "world", &self.world_graph_search,
                    "按分类筛选", &filter_keys, "按分类折叠", &group_keys, hit_count))
                .child(graph)
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(format!(
                        "共 {} 个设定 · 当前 {} 个节点（视口内渲染 {}）· {stored} 条结构化关联（粗线）· {derived} 条正文提及推导（细线）",
                        prep.total, prep.nodes.len(), prep.rendered))),
        );
        // link manager
        let title_of = |id: &str| entries.iter().find(|e| e.id == id)
            .map(|e| e.title.clone()).unwrap_or_else(|| "（已删除）".into());
        let mut mgr = card(t).child(section_title(t, "关联管理（结构化存储 world_links）"));
        let stored_links: Vec<_> = links.iter().filter(|l| !l.derived).collect();
        let wl_page = self.list_pages.get("world-links").copied().unwrap_or(0);
        let (wl_slice, wl_win) = crate::paging::page_slice(&stored_links, wl_page, 20);
        for l in wl_slice {
            let lid = l.id.clone();
            mgr = mgr.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(format!("{} —{}→ {}{}", title_of(&l.from_id), l.kind,
                            title_of(&l.to_id),
                            if l.description.is_empty() { String::new() }
                            else { format!("：{}", l.description) })))
                    .child(btn(t, SharedString::from(format!("del-wlink-{lid}")), "删除关联", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.delete_world_link(&lid);
                                this.status_msg = "关联已删除".into();
                            }
                            cx.notify();
                        }))),
            );
        }
        if wl_win.total_pages > 1 {
            mgr = mgr.child(pager(t, cx, "world-links", wl_win));
        }
        if entries.len() >= 2 {
            let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
            let from_name = self.wlink_from.as_ref().map(|id| title_of(id))
                .unwrap_or_else(|| entries[0].title.clone());
            let to_name = self.wlink_to.as_ref().map(|id| title_of(id))
                .unwrap_or_else(|| entries[1].title.clone());
            let ids_from = ids.clone();
            let ids_to = ids.clone();
            mgr = mgr.child(
                div().flex().gap(px(space::S2)).items_center()
                    .child(btn(t, "wlink-from-cycle", format!("从：{from_name}（切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.wlink_from.clone()
                                .and_then(|id| ids_from.iter().position(|x| *x == id)).unwrap_or(0);
                            this.wlink_from = Some(ids_from[(cur + 1) % ids_from.len()].clone());
                            cx.notify();
                        })))
                    .child(div().text_color(t.text_muted).child("→"))
                    .child(btn(t, "wlink-to-cycle", format!("到：{to_name}（切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.wlink_to.clone()
                                .and_then(|id| ids_to.iter().position(|x| *x == id)).unwrap_or(1);
                            this.wlink_to = Some(ids_to[(cur + 1) % ids_to.len()].clone());
                            cx.notify();
                        })))
                    .child(div().w(px(150.0)).child(Input::new(&self.wlink_kind)))
                    .child(div().flex_1().child(Input::new(&self.wlink_desc)))
                    .child(btn(t, "wlink-add", "添加关联", true).on_click(cx.listener(
                        |this, _, _, cx| {
                            let kind = this.wlink_kind.read(cx).value().to_string();
                            let desc = this.wlink_desc.read(cx).value().to_string();
                            if let Some(p) = this.project.as_mut() {
                                let entries = p.world_entries();
                                let from = this.wlink_from.clone()
                                    .unwrap_or_else(|| entries[0].id.clone());
                                let to = this.wlink_to.clone()
                                    .unwrap_or_else(|| entries[1].id.clone());
                                this.status_msg = match p.add_world_link(&from, &to,
                                    kind.trim(), desc.trim()) {
                                    Ok(_) => "关联已添加".into(),
                                    Err(e) => format!("添加失败: {e}"),
                                };
                            }
                            cx.notify();
                        },
                    ))),
            );
        }
        col.child(mgr)
    }
}
