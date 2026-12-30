//! Plot page and scene-dependency view.

use super::*;

impl NovelStudio {
    pub(crate) fn view_plot(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        // Board (drag-and-drop v0.5.0) + Outline (v0.4.0) + Deps graph.
        let corkboard_view = self.writing.plot_corkboard;
        let outline = self.plot_outline && !self.plot_deps && !self.plot_outliner && !corkboard_view;
        let deps_view = self.plot_deps && !self.plot_outliner && !corkboard_view;
        let outliner_view = self.plot_outliner && !corkboard_view;
        let mut page = div()
            .flex_1()
            .id("plot-board")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(crate::theme::scaled_text(text_size::LG)))
                            .text_color(t.text_primary)
                            .child(if corkboard_view { "Plot Corkboard 软木板" } else if outliner_view { "Plot Outliner 表格" } else if deps_view { "Plot 情节依赖图 Dependencies" } else if outline { "Plot 情节大纲 Outline" } else { "Plot 情节看板 Board" }),
                    )
                    .child(btn(t, "plot-view-board", "看板 Board", !outline && !deps_view && !outliner_view && !corkboard_view).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.plot_outline = false;
                            this.plot_deps = false;
                            this.plot_outliner = false;
                            this.writing.plot_corkboard = false;
                            cx.notify();
                        }),
                    ))
                    .child(btn(t, "plot-view-outline", "大纲 Outline", outline).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.plot_outline = true;
                            this.plot_deps = false;
                            this.plot_outliner = false;
                            this.writing.plot_corkboard = false;
                            cx.notify();
                        }),
                    ))
                    .child(btn(t, "plot-view-corkboard", "Corkboard 软木板", corkboard_view)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.writing.plot_corkboard = true;
                            cx.notify();
                        }))),
            )
            .child(fold_header(t, cx, "plot:more-views",
                self.section_open("plot:more-views") || deps_view || outliner_view,
                (deps_view || outliner_view).then(|| "当前视图在此区".to_string())))
            .when(self.section_open("plot:more-views") || deps_view || outliner_view, |d| d
                .child(div().flex().flex_wrap().gap(px(space::S2))
                    .child(btn(t, "plot-view-deps", "依赖图 Dependencies", deps_view).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.plot_deps = true;
                            this.plot_outliner = false;
                            this.writing.plot_corkboard = false;
                            cx.notify();
                        }),
                    ))
                    .child(btn(t, "plot-view-outliner", "Outliner 表格", outliner_view).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.plot_outliner = true;
                            this.writing.plot_corkboard = false;
                            cx.notify();
                        }),
                    ))
                .child(btn(t, "plot-scrivenings", "连续编辑当前章", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let chapter = this.sel_chapter.clone()
                            .or_else(|| this.project.as_ref()
                                .and_then(|p| p.chapters().first().map(|c| c.id.clone())))
                            .unwrap_or_default();
                        this.open_scrivenings(Vec::new(), &chapter, window, cx);
                    })))))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(if corkboard_view {
                        "Corkboard：每场景一张索引卡（标题/摘要/字数/状态/标签/POV）；网格拖拽改序同步正文/大纲/导出且可撤销，自由摆放提交后才写回。"
                    } else if outliner_view {
                        "Outliner：点列头排序、按列筛选/分组、列显隐与列宽记忆、行内编辑、多选批量修改、导出 CSV/Markdown、保存为智能集合。"
                    } else if deps_view {
                        "依赖图：箭头从前置场景指向后置场景；成环与顺序矛盾只报告。下方可增删结构化依赖。"
                    } else if outline {
                        "树状大纲：章 → 场景，显示 POV / 地点 / 冲突 / 状态 / 字数，点击场景跳转编辑。"
                    } else {
                        "场景卡片按章节分列；拖拽卡片到目标卡片/章节列即可改顺序（也可 ↑/↓）。点击卡片打开场景。"
                    }),
            );
        if self.struct_ai_open_for(Module::Plot) {
            page = page.child(self.struct_ai_panel_for(Module::Plot, t, cx));
        }
        page = page.child(
            btn(t, "plot-ai-check", "AI 情节逻辑检查（当前场景卡；也可右键场景卡）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    match this.sel_scene.clone() {
                        Some(sid) => this.open_struct_ai(
                            ai::StructAction::PlotCheck, "scene", &sid, cx),
                        None => {
                            this.status_msg = "请先选中一个场景卡".into();
                            cx.notify();
                        }
                    }
                })),
        );
        if corkboard_view {
            page = page.child(self.view_corkboard(t, cx));
        } else if outliner_view {
            page = page.child(self.view_outliner(t, cx));
        } else if deps_view {
            page = page.child(self.plot_deps_view(t, cx));
        } else if let Some(p) = &self.project {
            if outline {
                let mut tree = card(t);
                let all_chapters = p.chapters();
                let ch_page = self.list_pages.get("plot-chapters").copied().unwrap_or(0);
                let (ch_slice, ch_win) = crate::paging::page_slice(&all_chapters, ch_page, 10);
                for (ci_off, ch) in ch_slice.iter().enumerate() {
                    let ci = ch_win.start + ci_off;
                    let scenes = p.scenes(&ch.id);
                    let ch_words: usize = scenes.iter()
                        .map(|sc| count_words(&p.read_scene_body(&sc.id, "zh")))
                        .sum();
                    tree = tree.child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .items_center()
                            .pt(px(space::S2))
                            .child(div().text_color(t.accent).child("▾"))
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                    .text_color(t.text_primary)
                                    .child(format!("第{}章 {}", ci + 1, ch.title)),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted)
                                    .child(format!("{} 场景 · {} 字 · {}", scenes.len(), ch_words, ch.status)),
                            ),
                    );
                    if scenes.is_empty() {
                        tree = tree.child(
                            div().pl(px(28.0)).text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_muted).child("（暂无场景）"),
                        );
                    }
                    let sc_key = format!("outline-{}", ch.id);
                    let sc_page = self.list_pages.get(&sc_key).copied().unwrap_or(0);
                    let (sc_slice, sc_win) = crate::paging::page_slice(&scenes, sc_page, 20);
                    for (si_off, sc) in sc_slice.iter().enumerate() {
                        let si = sc_win.start + si_off;
                        let (cid, sid, title) = (ch.id.clone(), sc.id.clone(), sc.title.clone());
                        let (ctx_cid, ctx_sid, ctx_title) =
                            (ch.id.clone(), sc.id.clone(), sc.title.clone());
                        let words = count_words(&p.read_scene_body(&sc.id, "zh"));
                        tree = tree.child(
                            div()
                                .id(SharedString::from(format!("outline-scene-{}", sc.id)))
                                .flex()
                                .gap(px(space::S2))
                                .items_center()
                                .ml(px(20.0))
                                .px(px(space::S2))
                                .py(px(space::S1))
                                .rounded(px(radius::SM))
                                .border_l_1()
                                .border_color(t.border)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.bg_hover))
                                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.open_context_menu(ObjectKind::PlotCard, MenuTarget {
                                        id: ctx_sid.clone(), chapter_id: ctx_cid.clone(),
                                        title: ctx_title.clone(), lang: "zh".into(),
                                    }, event.position, window, cx);
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.module = Module::Manuscript;
                                    this.open_scene(cid.clone(), sid.clone(), title.clone(), window, cx);
                                    cx.notify();
                                }))
                                .child(div().text_color(t.text_muted)
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .child(format!("{}.{}", ci + 1, si + 1)))
                                .child(
                                    div().w(px(160.0))
                                        .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                        .text_color(t.text_primary)
                                        .child(sc.title.clone()),
                                )
                                .child(
                                    div().flex_1()
                                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                        .text_color(t.text_secondary)
                                        .child(format!(
                                            "POV {} · 地点 {} · 冲突 {}",
                                            if sc.pov.is_empty() { "—" } else { &sc.pov },
                                            if sc.location.is_empty() { "—" } else { &sc.location },
                                            if sc.conflict.is_empty() { "（未填写）" } else { &sc.conflict },
                                        )),
                                )
                                .child(
                                    div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                                        .text_color(t.text_muted)
                                        .child(format!("{} · {} 字", sc.status, words)),
                                ),
                        );
                    }
                    if sc_win.total_pages > 1 {
                        tree = tree.child(pager(t, cx, &sc_key, sc_win));
                    }
                }
                if ch_win.total_pages > 1 {
                    tree = tree.child(pager(t, cx, "plot-chapters", ch_win));
                }
                page = page.child(tree);
            } else {
                let mut board = div().flex().gap(px(space::S3)).items_start()
                    .id("plot-board-cols").overflow_x_scroll();
                let all_chapters = p.chapters();
                let ch_page = self.list_pages.get("plot-chapters").copied().unwrap_or(0);
                let (ch_slice, ch_win) = crate::paging::page_slice(&all_chapters, ch_page, 10);
                for (ci_off, ch) in ch_slice.iter().enumerate() {
                    let ci = ch_win.start + ci_off;
                    let col_chapter = ch.id.clone();
                    let col_count = p.scenes(&ch.id).len();
                    let mut col = div()
                        .id(SharedString::from(format!("plot-col-{}", ch.id)))
                        .w(px(240.0))
                        .flex()
                        .flex_col()
                        .gap(px(space::S2))
                        .on_drop(cx.listener(move |this, drag: &SceneDrag, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.move_scene_to(
                                    &drag.scene_id, &col_chapter, col_count) {
                                    Ok(()) => format!("已把「{}」拖到本章末尾", drag.title),
                                    Err(e) => format!("拖拽排序失败: {e}"),
                                };
                            }
                            this.drag_hover_scene = None;
                            cx.notify();
                        }))
                        .child(section_title(t, &format!("第{}章 {}", ci + 1, ch.title)));
                    let board_scenes = p.scenes(&ch.id);
                    let sc_key = format!("board-{}", ch.id);
                    let sc_page = self.list_pages.get(&sc_key).copied().unwrap_or(0);
                    let (sc_slice, sc_win) =
                        crate::paging::page_slice(&board_scenes, sc_page, 20);
                    for (si_off, sc) in sc_slice.iter().enumerate() {
                        let si = sc_win.start + si_off;
                        let (cid, sid, title) = (ch.id.clone(), sc.id.clone(), sc.title.clone());
                        let (cid2, sid2) = (ch.id.clone(), sc.id.clone());
                        let (cid3, sid3) = (ch.id.clone(), sc.id.clone());
                        let hovered = self.drag_hover_scene.as_deref() == Some(sc.id.as_str());
                        let (drop_chapter, drop_index) = (ch.id.clone(), si);
                        let hover_id = sc.id.clone();
                        let hover_id2 = sc.id.clone();
                        let (ctx_cid, ctx_sid, ctx_title) =
                            (ch.id.clone(), sc.id.clone(), sc.title.clone());
                        col = col.child(
                            card(t)
                                .id(SharedString::from(format!("plot-card-{}", sc.id)))
                                .cursor_pointer()
                                .when(hovered, |d| d.border_color(t.accent).bg(t.bg_hover))
                                .hover(|s| s.bg(t.bg_hover))
                                .on_drag(
                                    SceneDrag { scene_id: sc.id.clone(), title: sc.title.clone() },
                                    |drag: &SceneDrag, _, _, cx| cx.new(|_| drag.clone()),
                                )
                                .on_drag_move(cx.listener(move |this, _: &DragMoveEvent<SceneDrag>, _, cx| {
                                    if this.drag_hover_scene.as_deref() != Some(hover_id.as_str()) {
                                        this.drag_hover_scene = Some(hover_id.clone());
                                        cx.notify();
                                    }
                                }))
                                .on_drop(cx.listener(move |this, drag: &SceneDrag, _, cx| {
                                    if drag.scene_id != hover_id2 {
                                        if let Some(p) = this.project.as_mut() {
                                            this.status_msg = match p.move_scene_to(
                                                &drag.scene_id, &drop_chapter, drop_index) {
                                                Ok(()) => format!("已把「{}」拖到此处", drag.title),
                                                Err(e) => format!("拖拽排序失败: {e}"),
                                            };
                                        }
                                    }
                                    this.drag_hover_scene = None;
                                    cx.notify();
                                }))
                                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.open_context_menu(ObjectKind::PlotCard, MenuTarget {
                                        id: ctx_sid.clone(), chapter_id: ctx_cid.clone(),
                                        title: ctx_title.clone(), lang: "zh".into(),
                                    }, event.position, window, cx);
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.module = Module::Manuscript;
                                    this.open_scene(cid.clone(), sid.clone(), title.clone(), window, cx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .child(
                                            div().flex_1()
                                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                                .text_color(t.text_primary)
                                                .child(sc.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!("plot-up-{}", sc.id)))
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
                                                .id(SharedString::from(format!("plot-down-{}", sc.id)))
                                                .cursor_pointer()
                                                .text_color(t.text_muted)
                                                .hover(|s| s.text_color(t.accent))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if let Some(p) = this.project.as_mut() {
                                                        let _ = p.move_scene(&cid3, &sid3, 1);
                                                    }
                                                    cx.notify();
                                                }))
                                                .child("↓"),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                        .text_color(t.text_muted)
                                        .child(format!(
                                            "POV {} · 地点 {} · {}",
                                            if sc.pov.is_empty() { "—" } else { &sc.pov },
                                            if sc.location.is_empty() { "—" } else { &sc.location },
                                            sc.status
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                        .text_color(t.text_secondary)
                                        .child(if sc.conflict.is_empty() {
                                            "核心冲突：（未填写，在 Manuscript Inspector 填写）".to_string()
                                        } else {
                                            sc.conflict.clone()
                                        }),
                                ),
                        );
                    }
                    if sc_win.total_pages > 1 {
                        col = col.child(pager(t, cx, &sc_key, sc_win));
                    }
                    board = board.child(col);
                }
                page = page.child(board);
                if ch_win.total_pages > 1 {
                    page = page.child(pager(t, cx, "plot-chapters", ch_win));
                }
            }
        }
        page = page.child(fold_header(t, cx, "plot:beat",
            self.section_open("plot:beat"), None));
        if self.section_open("plot:beat") {
            page = page.child(self.beat_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "plot:structure",
            self.section_open("plot:structure"), None));
        if self.section_open("plot:structure") {
            page = page.child(self.structure_panel(t, cx));
        }
        page
    }

    /// Plot dependency graph + manager (v0.5.0; v0.7.0 zoom/pan/
    /// search/filter-by-scene-status/collapse-by-chapter, layered
    /// auto-layout by default): arrows prerequisite -> dependent;
    /// cycle/order problems are reported, never auto-fixed, and can
    /// be ignored via the check-feedback mechanism.
    pub(crate) fn plot_deps_view(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut col = div().flex().flex_col().gap(px(space::S3));
        let Some(p) = &self.project else { return col };
        let scenes = p.all_scenes();
        let deps = p.scene_deps();
        let chapter_title = |id: &str| p.chapters().iter()
            .find(|c| c.id == id).map(|c| c.title.clone())
            .unwrap_or_else(|| "未知章节".into());
        let nodes: Vec<crate::graph::GNode> = scenes.iter().enumerate()
            .map(|(i, sc)| crate::graph::GNode {
                id: sc.id.clone(),
                label: format!("{}. {}", i + 1, sc.title),
                filter_key: if sc.status.trim().is_empty() {
                    "未填状态".into()
                } else {
                    sc.status.clone()
                },
                group: chapter_title(&sc.chapter_id),
            }).collect();
        let edges: Vec<crate::graph::GEdge> = deps.iter().map(|d| {
            crate::graph::GEdge {
                from: d.from_scene.clone(),
                to: d.to_scene.clone(),
                label: d.kind.clone(),
            }
        }).collect();
        let (filter_keys, group_keys) = chip_keys(&nodes);
        let query = self.plot_graph_search.read(cx).value().to_string();
        let (view_w, view_h) = (760.0f32, 380.0f32);
        let prep = self.prepare_graph(
            "plot", nodes, edges, &query, 160.0, 44.0, view_w, view_h);
        let hit_count = if query.trim().is_empty() { None } else { Some(prep.hits.len()) };
        let idx = |id: &str| prep.nodes.iter().position(|n| n.id == id);
        let lines: Vec<((f32, f32), (f32, f32))> = prep.edges.iter()
            .filter_map(|e| Some((prep.screen_pos[idx(&e.from)?],
                                  prep.screen_pos[idx(&e.to)?])))
            .filter(|(a, b)| {
                crate::graph::in_viewport(a.0, a.1, view_w, view_h, 180.0)
                    || crate::graph::in_viewport(b.0, b.1, view_w, view_h, 180.0)
            })
            .collect();
        let line_color = t.amber;
        let mut graph = self.graph_pan_zoom(
            div().relative().w(px(view_w)).h(px(view_h)).overflow_hidden()
                .rounded(px(radius::LG)).bg(t.bg_panel)
                .border_1().border_color(t.border),
            "plot", cx, (view_w / 2.0, view_h / 2.0),
        )
        .child(gpui::canvas(
            move |bounds, _, _| (bounds, lines),
            move |_, (bounds, lines), window, _| {
                for ((x1, y1), (x2, y2)) in lines {
                    let mut builder = PathBuilder::stroke(px(1.5));
                    builder.move_to(point(bounds.origin.x + px(x1), bounds.origin.y + px(y1)));
                    builder.line_to(point(bounds.origin.x + px(x2), bounds.origin.y + px(y2)));
                    // arrow head at target
                    let ang = (y2 - y1).atan2(x2 - x1);
                    for da in [2.75f32, -2.75] {
                        builder.move_to(point(bounds.origin.x + px(x2), bounds.origin.y + px(y2)));
                        builder.line_to(point(
                            bounds.origin.x + px(x2 + 9.0 * (ang + da).cos()),
                            bounds.origin.y + px(y2 + 9.0 * (ang + da).sin())));
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, line_color);
                    }
                }
            },
        ).absolute().inset_0());
        let searching = !query.trim().is_empty();
        for (i, n) in prep.nodes.iter().enumerate() {
            let (x, y) = prep.screen_pos[i];
            if !crate::graph::in_viewport(x, y, view_w, view_h, 180.0) {
                continue;
            }
            let hit = prep.hits.contains(&n.id);
            let selected = !n.aggregate
                && self.plot_gv.selected.as_deref() == Some(n.id.as_str());
            let dragging = self.plot_gv.drag.as_ref()
                .is_some_and(|d| d.id == n.id && d.moved);
            let (node_id, group, aggregate) =
                (n.id.clone(), n.group.clone(), n.aggregate);
            let node_id_down = node_id.clone();
            let world = prep.world_pos[i];
            let zoom = prep.zoom;
            let scene = scenes.iter().find(|sc| sc.id == n.id);
            let (cid, title) = scene
                .map(|sc| (sc.chapter_id.clone(), sc.title.clone()))
                .unwrap_or_default();
            let w = (if aggregate { 150.0 } else { 160.0 }) * prep.zoom;
            let h = 44.0 * prep.zoom;
            graph = graph.child(
                div().id(SharedString::from(format!("dep-node-{}", n.id)))
                    .absolute().left(px(x - w / 2.0)).top(px(y - h / 2.0))
                    .w(px(w)).h(px(h))
                    .flex().items_center().justify_center()
                    .rounded(px(radius::MD))
                    .bg(if hit || selected { t.amber } else { t.bg_card })
                    .border(if hit || selected || dragging { px(2.0) } else { px(1.0) })
                    .border_color(if hit || selected || dragging { t.amber } else { t.border })
                    .when(searching && !hit, |d| d.opacity(0.35))
                    .when(dragging, |d| d.opacity(0.92).when(crate::theme::surface(crate::v3::SurfaceKind::Drag).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_lg()))
                    .text_size(px(crate::v3::canvas_label_px(text_size::SM, prep.zoom)))
                    .text_color(if hit || selected { t.bg_app } else { t.text_primary })
                    .cursor_grab().hover(|s| s.bg(t.bg_hover))
                    .on_mouse_down(MouseButton::Left, cx.listener(
                        move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if !aggregate {
                                this.graph_node_down(
                                    "plot", &node_id_down,
                                    (event.position.x.as_f32(),
                                     event.position.y.as_f32()),
                                    world, zoom);
                            }
                            cx.notify();
                        }))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if aggregate {
                            this.graph_state_mut("plot").toggle_collapsed(&group);
                        } else if this.graph_click_suppressed("plot", &node_id) {
                            // drag tail: do not jump to the scene
                        } else if event.click_count() >= 2 {
                            this.module = Module::Manuscript;
                            this.open_scene(cid.clone(), node_id.clone(),
                                            title.clone(), window, cx);
                        } else {
                            this.graph_state_mut("plot").selected =
                                Some(node_id.clone());
                            this.status_msg = "已选中场景节点，双击进正文".into();
                        }
                        cx.notify();
                    }))
                    .child(n.label.clone()),
            );
        }
        let raw_issues: Vec<CheckIssue> = p.scene_dep_issues().iter()
            .map(|m| crate::checks::dep_issue_to_check(m)).collect();
        let issues = p.visible_issues(raw_issues);
        let mut panel = card(t)
            .child(section_title(t, "情节依赖图 Dependency Graph（箭头：前置 → 后置，双击节点跳转，聚合节点点击展开）"))
            .child(self.graph_toolbar(
                t, cx, "plot", &self.plot_graph_search,
                "按场景状态筛选", &filter_keys, "按章节折叠", &group_keys, hit_count))
            .child(graph)
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!(
                    "共 {} 个场景 · 当前 {} 个节点（视口内渲染 {}）· {} 条依赖",
                    prep.total, prep.nodes.len(), prep.rendered, deps.len())));
        if issues.is_empty() {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.green)
                .child("未发现依赖成环或顺序矛盾（已忽略的不再报告）。"));
        } else {
            for (i, issue) in issues.iter().enumerate() {
                panel = panel.child(self.issue_row(t, cx, issue, &format!("dep-{i}")));
            }
        }
        col = col.child(panel);
        // manager: list + add (cycle from/to scene pickers)
        let title_of = |id: &str| scenes.iter().find(|s| s.id == id)
            .map(|s| s.title.clone()).unwrap_or_else(|| "（已删除）".into());
        let mut mgr = card(t).child(section_title(t, "依赖管理（结构化存储 scene_deps）"));
        if deps.is_empty() {
            mgr = mgr.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child("暂无依赖：在下方选择前置与后置场景添加，如「第一封信」前置于「旧档案」。"));
        }
        let dep_page = self.list_pages.get("scene-deps").copied().unwrap_or(0);
        let (dep_slice, dep_win) = crate::paging::page_slice(&deps, dep_page, 20);
        for d in dep_slice {
            let did = d.id.clone();
            mgr = mgr.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(format!("{} —{}→ {}{}", title_of(&d.from_scene), d.kind,
                            title_of(&d.to_scene),
                            if d.description.is_empty() { String::new() }
                            else { format!("：{}", d.description) })))
                    .child(btn(t, SharedString::from(format!("del-dep-{did}")), "删除依赖", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.delete_scene_dep(&did);
                                this.status_msg = "依赖已删除".into();
                            }
                            cx.notify();
                        }))),
            );
        }
        if dep_win.total_pages > 1 {
            mgr = mgr.child(pager(t, cx, "scene-deps", dep_win));
        }
        if scenes.len() >= 2 {
            let ids: Vec<String> = scenes.iter().map(|s| s.id.clone()).collect();
            let from_name = self.dep_from.as_ref()
                .map(|id| title_of(id)).unwrap_or_else(|| scenes[0].title.clone());
            let to_name = self.dep_to.as_ref()
                .map(|id| title_of(id)).unwrap_or_else(|| scenes[1].title.clone());
            let ids_from = ids.clone();
            let ids_to = ids.clone();
            mgr = mgr.child(
                div().flex().gap(px(space::S2)).items_center()
                    .child(btn(t, "dep-from-cycle", format!("前置：{from_name}（切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.dep_from.clone()
                                .and_then(|id| ids_from.iter().position(|x| *x == id)).unwrap_or(0);
                            this.dep_from = Some(ids_from[(cur + 1) % ids_from.len()].clone());
                            cx.notify();
                        })))
                    .child(div().text_color(t.text_muted).child("→"))
                    .child(btn(t, "dep-to-cycle", format!("后置：{to_name}（切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = this.dep_to.clone()
                                .and_then(|id| ids_to.iter().position(|x| *x == id)).unwrap_or(1);
                            this.dep_to = Some(ids_to[(cur + 1) % ids_to.len()].clone());
                            cx.notify();
                        })))
                    .child(div().w(px(150.0)).child(Input::new(&self.dep_kind)))
                    .child(div().flex_1().child(Input::new(&self.dep_desc)))
                    .child(btn(t, "dep-add", "添加依赖", true).on_click(cx.listener(
                        |this, _, _, cx| {
                            let kind = this.dep_kind.read(cx).value().to_string();
                            let desc = this.dep_desc.read(cx).value().to_string();
                            if let Some(p) = this.project.as_mut() {
                                let scenes = p.all_scenes();
                                let from = this.dep_from.clone()
                                    .unwrap_or_else(|| scenes[0].id.clone());
                                let to = this.dep_to.clone()
                                    .unwrap_or_else(|| scenes[1].id.clone());
                                this.status_msg = match p.add_scene_dep(&from, &to,
                                    kind.trim(), desc.trim()) {
                                    Ok(_) => "依赖已添加".into(),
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
