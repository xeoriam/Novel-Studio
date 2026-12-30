//! Timeline page and swimlane view.

use super::*;

impl NovelStudio {
    pub(crate) fn view_timeline(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("timeline-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                div().flex().items_center().gap(px(space::S3))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::LG)))
                        .text_color(t.text_primary).child("Timeline 时间线"))
                    .child(btn(t, "tl-view-list", "列表 List", !self.timeline_graph)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.timeline_graph = false; cx.notify();
                        })))
                    .child(btn(t, "tl-view-graph", "泳道 Swimlanes", self.timeline_graph)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.timeline_graph = true; cx.notify();
                        }))),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("按故事内时间检查事件顺序；冲突只报告，不自动改。右键事件卡或详情区按钮可做 AI 时间线检查（报告优先）。"),
            );
        if self.struct_ai_open_for(Module::Timeline) {
            page = page.child(self.struct_ai_panel_for(Module::Timeline, t, cx));
        }
        // conflict check (report-only) + per-character lanes
        if let Some(p) = &self.project {
            let raw_issues: Vec<CheckIssue> = p.timeline_issues().iter()
                .map(crate::checks::timeline_issue_to_check).collect();
            let issues = p.visible_issues(raw_issues);
            let mut check = card(t).child(section_title(t, &format!("时间线冲突检查（{} 处，只报告）", issues.len())));
            if issues.is_empty() {
                check = check.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.green)
                    .child("未发现冲突：排序值、时间标签、关联人物均自洽（已忽略的不再报告）。"));
            } else {
                let tl_page = self.list_pages.get("tl-issues").copied().unwrap_or(0);
                let (slice, win) = crate::paging::page_slice(&issues, tl_page, 20);
                for (i, issue) in slice.iter().enumerate() {
                    check = check.child(self.issue_row(
                        t, cx, issue, &format!("tl-{}", win.start + i)));
                }
                if win.total_pages > 1 {
                    check = check.child(pager(t, cx, "tl-issues", win));
                }
            }
            page = page.child(check);
            if self.timeline_graph {
                page = page.child(self.timeline_swimlanes(t, cx));
            }
            let lanes = p.timeline_lanes();
            if lanes.len() > 1 {
                page = page.child(fold_header(t, cx, "timeline:lanes",
                    self.section_open("timeline:lanes"), None));
            }
            if lanes.len() > 1 && self.section_open("timeline:lanes") {
                let mut lane_card = card(t).child(section_title(t, "按人物分组（泳道列表）"));
                let ls_page = self.list_pages.get("tl-lane-summary").copied().unwrap_or(0);
                let (ls_slice, ls_win) = crate::paging::page_slice(&lanes, ls_page, 15);
                for (name, events) in ls_slice {
                    let titles: Vec<String> = events.iter()
                        .map(|e| format!("{} {}", e.story_time, e.title)).collect();
                    lane_card = lane_card.child(
                        div().flex().gap(px(space::S3)).text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .child(div().w(px(110.0)).text_color(t.accent).child(name.clone()))
                            .child(div().flex_1().text_color(t.text_secondary).child(titles.join(" → "))),
                    );
                }
                if ls_win.total_pages > 1 {
                    lane_card = lane_card.child(pager(t, cx, "tl-lane-summary", ls_win));
                }
                page = page.child(lane_card);
            }
        }
        // event list as horizontal-ish rows
        if let Some(p) = &self.project {
            let all_events = p.timeline_events();
            let ev_page = self.list_pages.get("tl-events").copied().unwrap_or(0);
            let (ev_slice, ev_win) = crate::paging::page_slice(&all_events, ev_page, 20);
            for e in ev_slice {
                let id = e.id.clone();
                let (ctx_id, ctx_title) = (e.id.clone(), e.title.clone());
                page = page.child(
                    card(t)
                        .id(SharedString::from(format!("evt-card-{}", e.id)))
                        .cursor_pointer()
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
                                .flex()
                                .gap(px(space::S3))
                                .child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                        .text_color(t.accent)
                                        .child(e.story_time.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                        .text_color(t.text_primary)
                                        .child(e.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                        .text_color(t.text_muted)
                                        .child(format!(
                                            "人物 {} · 地点 {}",
                                            e.characters,
                                            e.location
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(e.description.clone()),
                        ),
                );
            }
            if ev_win.total_pages > 1 {
                page = page.child(pager(t, cx, "tl-events", ev_win));
            }
        }
        if self.sel_event.is_some() {
            let ai_eid = self.sel_event.clone().unwrap_or_default();
            page = page.child(
                btn(t, "evt-ai-check", "AI 时间线检查（顺序/时长/人物地点）", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_struct_ai(
                            ai::StructAction::TimelineCheck, "event", &ai_eid.clone(), cx);
                    })),
            );
            page = page.child(
                card(t)
                    .child(section_title(t, "事件详情（自动保存）"))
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
                                    .child(field_label(t, "标题"))
                                    .child(Input::new(&self.evt_title)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S1))
                                    .child(field_label(t, "Story Time 故事时间"))
                                    .child(Input::new(&self.evt_story_time)),
                            )
                            .child(
                                div()
                                    .w(px(110.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S1))
                                    .child(field_label(t, "排序值"))
                                    .child(Input::new(&self.evt_sort)),
                            ),
                    )
            );
            page = page.child(fold_header(t, cx, "timeline:event-more",
                self.section_open("timeline:event-more"), None));
            if self.section_open("timeline:event-more") {
            page = page.child(
                card(t)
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
                                    .child(field_label(t, "持续时间"))
                                    .child(Input::new(&self.evt_duration)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S1))
                                    .child(field_label(t, "关联人物"))
                                    .child(Input::new(&self.evt_characters)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(space::S1))
                                    .child(field_label(t, "地点"))
                                    .child(Input::new(&self.evt_location)),
                            ),
                    )
                    .child(field_label(t, "描述"))
                    .child(
                        div()
                            .h(px(90.0))
                            .child(Textarea::new(&self.evt_desc).h_full()),
                    )
                    .child(
                        btn(t, "delete-event", "删除此事件", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                if let Some(id) = &this.sel_event {
                                    this.confirm_delete = Some(format!("event:{id}"));
                                }
                                cx.notify();
                            },
                        )),
                    ),
            );
            }
        }
        page
    }

    /// Graphical swimlanes (v0.5.0; v0.7.0 zoom 50%–200% + drag-pan
    /// + search highlight + filter/collapse by character + lane
    /// auto-ordering + lane paging): one lane per character, x axis
    /// is story_sort; dragging an event chip along the axis rewrites
    /// its story_sort and persists it.
    pub(crate) fn timeline_swimlanes(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "图形泳道 Swimlanes（横轴 = 故事时间排序值，拖动事件可改时间，拖空白处平移）"));
        let Some(p) = &self.project else { return panel };
        let events = p.timeline_events();
        if events.is_empty() {
            return panel.child(empty_state(t, cx, "empty-timeline",
                |this, _, _| {
                    this.show_explorer = true;
                    this.status_msg = "在左侧 Explorer 新建第一个事件".into();
                }));
        }
        let lanes = p.timeline_lanes();
        let names: Vec<String> = lanes.iter().map(|(n, _)| n.clone()).collect();
        let counts: Vec<usize> = lanes.iter().map(|(_, e)| e.len()).collect();
        let firsts: Vec<f64> = lanes.iter()
            .map(|(_, e)| e.iter().map(|x| x.story_sort)
                .fold(f64::MAX, f64::min)).collect();
        let haystacks: Vec<String> = lanes.iter()
            .map(|(_, e)| e.iter().map(|x| x.title.as_str())
                .collect::<Vec<_>>().join(" ")).collect();
        let query = self.tl_search.read(cx).value().to_string();
        let state = self.tl_gv.clone();
        let visible = crate::graph::visible_lane_indices(
            &names, &haystacks, state.filter.as_deref(), &query);
        let order = crate::graph::lane_order_indices(
            &names, &counts, &firsts, state.lane_order);
        let ordered: Vec<usize> = order.into_iter()
            .filter(|i| visible.contains(i)).collect();
        let hit_events = if query.trim().is_empty() {
            None
        } else {
            let q = query.trim().to_lowercase();
            Some(events.iter()
                .filter(|e| e.title.to_lowercase().contains(&q)
                    || e.characters.to_lowercase().contains(&q))
                .count())
        };
        let lane_keys: Vec<(String, usize)> =
            names.iter().cloned().zip(counts.iter().copied()).collect();
        panel = panel.child(self.graph_toolbar(
            t, cx, "timeline", &self.tl_search,
            "按人物筛选", &lane_keys, "按人物折叠泳道", &lane_keys, hit_events));
        let (mut min, mut max) = (f64::MAX, f64::MIN);
        for e in &events {
            min = min.min(e.story_sort);
            max = max.max(e.story_sort);
        }
        if (max - min).abs() < f64::EPSILON {
            min -= 1.0;
            max += 1.0;
        }
        let axis_w = 720.0 * state.viewport.zoom;
        let pan_x = state.viewport.pan_x;
        let frac = |sort: f64| ((sort - min) / (max - min)) as f32;
        panel = panel.child(
            div().flex().pl(px(112.0)).w(px(760.0))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(format!("← 故事时间 {min:.1}")))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(format!("{max:.1} →"))),
        );
        // lane paging: only one page of lanes is rendered
        let lane_page = self.list_pages.get("tl-lanes").copied().unwrap_or(0);
        let (lane_slice, lane_win) =
            crate::paging::page_slice(&ordered, lane_page, 15);
        let searching = !query.trim().is_empty();
        let q_lower = query.trim().to_lowercase();
        let mut lanes_col = self.graph_pan_zoom(
            div().flex().flex_col().gap(px(space::S2)).overflow_hidden(),
            "timeline", cx, (380.0, 100.0),
        );
        let mut rendered_chips = 0usize;
        for &li in lane_slice {
            let (name, lane_events) = &lanes[li];
            let collapsed = state.collapsed.iter().any(|g| g == name);
            let lane_name = name.clone();
            let header = div().w(px(100.0))
                .id(SharedString::from(format!("tl-lane-head-{name}")))
                .cursor_pointer()
                .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.accent)
                .on_mouse_down(MouseButton::Left, cx.listener(
                    |_, _, _, cx| cx.stop_propagation()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.graph_state_mut("timeline").toggle_collapsed(&lane_name);
                    cx.notify();
                }))
                .child(format!("{} {}（{}）",
                    if collapsed { "▸" } else { "▾" }, name, lane_events.len()));
            if collapsed {
                lanes_col = lanes_col.child(
                    div().flex().items_center().gap(px(space::S2)).child(header)
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted).child("已折叠，点击展开")));
                continue;
            }
            let mut lane = div().flex().items_center().gap(px(space::S2))
                .child(header);
            let mut track = div().relative().w(px(720.0)).h(px(46.0))
                .overflow_hidden()
                .rounded(px(radius::MD)).bg(t.bg_panel)
                .border_1().border_color(t.border)
                .id(SharedString::from(format!("tl-track-{name}")))
                .on_drag_move(cx.listener(|this, ev: &DragMoveEvent<EventDrag>, _, cx| {
                    // Undo pan/zoom so the drop maps to story time.
                    let x = (ev.event.position.x - ev.bounds.origin.x).as_f32();
                    let w = ev.bounds.size.width.as_f32().max(1.0);
                    let zoom = this.tl_gv.viewport.zoom;
                    let pan = this.tl_gv.viewport.pan_x;
                    this.tl_drag_frac =
                        Some(((x - pan) / (w * zoom)).clamp(0.0, 1.0));
                    cx.notify();
                }))
                .on_drop(cx.listener(move |this, drag: &EventDrag, _, cx| {
                    if let (Some(f), Some(p)) = (this.tl_drag_frac, this.project.as_mut()) {
                        let events = p.timeline_events();
                        let (mut mn, mut mx) = (f64::MAX, f64::MIN);
                        for e in &events {
                            mn = mn.min(e.story_sort);
                            mx = mx.max(e.story_sort);
                        }
                        if (mx - mn).abs() < f64::EPSILON { mn -= 1.0; mx += 1.0; }
                        let new_sort = mn + f as f64 * (mx - mn);
                        if let Some(mut e) = events.into_iter().find(|e| e.id == drag.event_id) {
                            e.story_sort = (new_sort * 10.0).round() / 10.0;
                            let title = e.title.clone();
                            let sort = e.story_sort;
                            this.status_msg = match p.save_timeline_event(&mut e) {
                                Ok(()) => format!("已把事件「{title}」拖到故事时间排序值 {sort:.1}"),
                                Err(err) => format!("拖动事件失败: {err}"),
                            };
                        }
                    }
                    this.tl_drag_frac = None;
                    cx.notify();
                }));
            for e in lane_events {
                let x = frac(e.story_sort) * axis_w + pan_x;
                if !(-160.0..=880.0).contains(&x) {
                    continue; // chip culled outside the visible axis
                }
                rendered_chips += 1;
                let id = e.id.clone();
                let hit = searching
                    && (e.title.to_lowercase().contains(&q_lower)
                        || name.to_lowercase().contains(&q_lower));
                track = track.child(
                    div().id(SharedString::from(format!("tl-chip-{}-{}", name, e.id)))
                        .absolute().left(px(x.clamp(-140.0, 720.0 - 20.0))).top(px(7.0))
                        .w(px(130.0)).px(px(space::S2)).py(px(space::S1))
                        .rounded(px(14.0))
                        .bg(if hit { t.amber } else { t.accent })
                        .when(searching && !hit, |d| d.opacity(0.35))
                        .text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.bg_app)
                        .cursor_pointer().overflow_hidden()
                        .on_mouse_down(MouseButton::Left, cx.listener(
                            |_, _, _, cx| cx.stop_propagation()))
                        .on_drag(
                            EventDrag { event_id: e.id.clone(), title: e.title.clone() },
                            |drag: &EventDrag, _, _, cx| cx.new(|_| drag.clone()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_event(id.clone(), window, cx);
                            cx.notify();
                        }))
                        .child(format!("{} {}", e.story_time, e.title)),
                );
            }
            lane = lane.child(track);
            lanes_col = lanes_col.child(lane);
        }
        panel = panel.child(lanes_col);
        if lane_win.total_pages > 1 {
            panel = panel.child(pager(t, cx, "tl-lanes", lane_win));
        }
        panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
            .child(format!(
                "共 {} 条泳道 · 当前显示 {} 条（本页渲染事件块 {rendered_chips}）· 拖动事件块左右移动修改 Story Time 排序值并落盘；冲突检查见上方（只报告）。",
                lanes.len(), ordered.len())))
    }
}
