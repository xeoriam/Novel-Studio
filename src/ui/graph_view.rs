//! Shared graph interaction (v0.7.0, category 5): per-graph view
//! state (zoom/pan/filter/collapse/layout), the toolbar (search +
//! zoom buttons + filter/collapse chips + layout switch + reset),
//! layout caching, and blank-area drag-pan / wheel-zoom handlers.
//! All arithmetic lives in the pure `crate::graph` engine.

use super::*;
use crate::graph::{
    DisplayEdge, DisplayNode, GEdge, GNode, LaneOrder, LayoutMode, NodeDrag,
    PositionOverrides, Viewport, apply_filter, collapse_groups, fit_viewport,
    in_viewport, key_counts, layout, search_hits,
};

/// Interaction state for one graph surface. `which` keys:
/// "characters" / "plot" / "world" / "timeline".
#[derive(Clone)]
pub(crate) struct GraphViewState {
    pub(crate) viewport: Viewport,
    pub(crate) filter: Option<String>,
    pub(crate) collapsed: Vec<String>,
    pub(crate) mode: LayoutMode,
    pub(crate) lane_order: LaneOrder,
    /// Last mouse position while drag-panning blank canvas.
    pub(crate) pan_last: Option<(f32, f32)>,
    /// Bumped by 重置布局 to invalidate the cached layout.
    pub(crate) layout_epoch: u64,
    /// v1.2.0: user-dragged node positions (world coords, keyed by
    /// node id), layered over the automatic layout; persisted in
    /// layout.json, never in the project DB. Undoable.
    pub(crate) overrides: PositionOverrides,
    /// v1.2.0: selected node id (selection ring + edge highlight).
    pub(crate) selected: Option<String>,
    /// v1.2.0: in-progress node drag (4px click threshold).
    pub(crate) drag: Option<NodeDrag>,
    /// Node whose click must be swallowed because it just ended a
    /// drag (dragging must not also open the detail page).
    pub(crate) suppress_click: Option<String>,
    /// v2.0.0: last prepared world positions by node id, so
    /// keyboard nudging starts from where the node actually is.
    pub(crate) last_world: std::cell::RefCell<HashMap<String, (f32, f32)>>,
}

impl GraphViewState {
    pub(crate) fn new(mode: LayoutMode) -> Self {
        Self {
            viewport: Viewport::default(),
            filter: None,
            collapsed: Vec::new(),
            mode,
            lane_order: LaneOrder::FirstEvent,
            pan_last: None,
            layout_epoch: 0,
            overrides: PositionOverrides::default(),
            selected: None,
            drag: None,
            suppress_click: None,
            last_world: std::cell::RefCell::new(HashMap::new()),
        }
    }
    pub(crate) fn toggle_collapsed(&mut self, group: &str) {
        if let Some(pos) = self.collapsed.iter().position(|g| g == group) {
            self.collapsed.remove(pos);
        } else {
            self.collapsed.push(group.to_string());
        }
    }
}

/// Filtered + collapsed + laid-out graph ready to render. Only
/// nodes inside the viewport (+margin) should be turned into
/// elements — `rendered` counts them.
pub(crate) struct PreparedGraph {
    pub(crate) nodes: Vec<DisplayNode>,
    pub(crate) edges: Vec<DisplayEdge>,
    /// Screen-space centres, parallel to `nodes`.
    pub(crate) screen_pos: Vec<(f32, f32)>,
    /// World-space centres (automatic layout + manual overrides).
    pub(crate) world_pos: Vec<(f32, f32)>,
    /// Effective viewport (fit-to-view while state viewport is the
    /// untouched default, else the user's pan/zoom).
    pub(crate) viewport: Viewport,
    pub(crate) hits: Vec<String>,
    pub(crate) total: usize,
    pub(crate) rendered: usize,
    pub(crate) zoom: f32,
}

impl NovelStudio {
    pub(crate) fn graph_state(&self, which: &str) -> &GraphViewState {
        match which {
            "plot" => &self.plot_gv,
            "world" => &self.world_gv,
            "timeline" => &self.tl_gv,
            _ => &self.char_gv,
        }
    }
    pub(crate) fn graph_state_mut(&mut self, which: &str) -> &mut GraphViewState {
        match which {
            "plot" => &mut self.plot_gv,
            "world" => &mut self.world_gv,
            "timeline" => &mut self.tl_gv,
            _ => &mut self.char_gv,
        }
    }

    /// Filter -> collapse -> layout (cached by signature) -> screen
    /// transform. Layout is recomputed only when nodes/edges/filter/
    /// collapse/mode/epoch change, never per frame.
    pub(crate) fn prepare_graph(
        &self,
        which: &str,
        nodes: Vec<GNode>,
        edges: Vec<GEdge>,
        query: &str,
        node_w: f32,
        node_h: f32,
        view_w: f32,
        view_h: f32,
    ) -> PreparedGraph {
        let state = self.graph_state(which);
        let total = nodes.len();
        let filtered = apply_filter(&nodes, state.filter.as_deref());
        let (disp, dedges) = collapse_groups(&filtered, &edges, &state.collapsed);
        let signature = crate::checks::fingerprint(&[
            &state.layout_epoch.to_string(),
            state.mode.label(),
            &disp.iter().map(|n| n.id.as_str()).collect::<Vec<_>>().join(","),
            &dedges.iter().map(|e| format!("{}>{}", e.from, e.to))
                .collect::<Vec<_>>().join(","),
            &format!("{node_w}x{node_h}"),
        ]);
        let mut world_pos = {
            let mut cache = self.graph_cache.borrow_mut();
            match cache.get(which) {
                Some((sig, pos, _, _)) if *sig == signature => pos.clone(),
                _ => {
                    let (pos, canvas) = layout(state.mode, &disp, &dedges, node_w, node_h);
                    cache.insert(which.to_string(),
                                 (signature, pos.clone(), canvas, Viewport::default()));
                    pos
                }
            }
        };
        // v1.2.0: manual (dragged) positions win over auto layout.
        let ids: Vec<String> = disp.iter().map(|n| n.id.clone()).collect();
        state.overrides.apply(&ids, &mut world_pos);
        *state.last_world.borrow_mut() = ids.iter().cloned()
            .zip(world_pos.iter().copied()).collect();
        // Untouched viewport = fit whole graph with margin (no
        // clipped edge nodes); any pan/zoom materialises it first.
        let viewport = if state.viewport == Viewport::default() {
            fit_viewport(&world_pos, node_w, node_h, view_w, view_h, 24.0)
        } else {
            state.viewport
        };
        if let Some(entry) = self.graph_cache.borrow_mut().get_mut(which) {
            entry.3 = viewport;
        }
        let screen_pos: Vec<(f32, f32)> = world_pos.iter()
            .map(|&(x, y)| viewport.world_to_screen(x, y)).collect();
        let rendered = screen_pos.iter()
            .filter(|&&(x, y)| in_viewport(x, y, view_w, view_h, 140.0)).count();
        PreparedGraph {
            hits: search_hits(&disp, query),
            nodes: disp,
            edges: dedges,
            screen_pos,
            world_pos,
            viewport,
            total,
            rendered,
            zoom: viewport.zoom,
        }
    }

    /// Toolbar: search input + zoom －/%/＋ + layout switch + reset,
    /// then filter chips and collapse chips (top 20 keys each;
    /// rarer keys are reachable via search).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn graph_toolbar(
        &self,
        t: &Tokens,
        cx: &mut Context<Self>,
        which: &str,
        search_input: &Entity<InputState>,
        filter_label: &str,
        filter_keys: &[(String, usize)],
        group_label: &str,
        group_keys: &[(String, usize)],
        hit_count: Option<usize>,
    ) -> Div {
        let state = self.graph_state(which).clone();
        let w1 = which.to_string();
        let w2 = which.to_string();
        let w3 = which.to_string();
        let w4 = which.to_string();
        let effective_zoom = self.graph_cache.borrow().get(which)
            .map(|e| e.3.zoom).unwrap_or(state.viewport.zoom);
        let layout_label = if which == "timeline" {
            format!("泳道排序：{}（切换）", state.lane_order.label())
        } else {
            format!("自动布局：{}（切换）", state.mode.label())
        };
        let mut bar = div().flex().flex_col().gap(px(space::S2))
            .child(
                div().flex().items_center().gap(px(space::S2)).flex_wrap()
                    .child(div().w(px(200.0)).child(Input::new(search_input)))
                    .when_some(hit_count, |d, n| {
                        d.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.accent).child(format!("命中 {n} 个节点")))
                    })
                    .child(btn(t, SharedString::from(format!("{which}-zoom-out")), "－", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.materialize_graph_viewport(&w1);
                            this.graph_state_mut(&w1).viewport.zoom_out();
                            cx.notify();
                        })))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child(format!("{}%", (effective_zoom * 100.0).round() as i32)))
                    .child(btn(t, SharedString::from(format!("{which}-zoom-in")), "＋", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.materialize_graph_viewport(&w2);
                            this.graph_state_mut(&w2).viewport.zoom_in();
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("{which}-layout")), layout_label, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let st = this.graph_state_mut(&w3);
                            if w3 == "timeline" {
                                st.lane_order = st.lane_order.next();
                            } else {
                                st.mode = st.mode.next();
                                st.layout_epoch += 1;
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("{which}-fit")), "适应窗口", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            // back to untouched default = fit-to-view
                            this.graph_state_mut(&w4).viewport.reset();
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("{which}-undo-move")),
                               "撤销移动", state.overrides.can_undo())
                        .on_click(cx.listener({
                            let w = which.to_string();
                            move |this, _, _, cx| {
                                if this.graph_state_mut(&w).overrides.undo() {
                                    this.persist_layout();
                                    this.status_msg = "已撤销上一次节点移动".into();
                                }
                                cx.notify();
                            }
                        })))
                    .child(btn(t, SharedString::from(format!("{which}-reset")), "重置布局", false)
                        .on_click(cx.listener({
                            let w = which.to_string();
                            move |this, _, _, cx| {
                                let st = this.graph_state_mut(&w);
                                st.viewport.reset();
                                st.overrides.clear(); // undoable
                                st.selected = None;
                                st.layout_epoch += 1;
                                this.graph_cache.borrow_mut().remove(&w);
                                this.persist_layout();
                                this.status_msg =
                                    "图谱已回到自动布局（撤销移动可恢复手动位置）".into();
                                cx.notify();
                            }
                        })))
                    .child(btn(t, SharedString::from(format!("{which}-fold-large")),
                               "大图折叠", false)
                        .on_click(cx.listener({
                            let w = which.to_string();
                            let groups = group_keys.to_vec();
                            move |this, _, _, cx| {
                                let total: usize = groups.iter().map(|(_, n)| *n).sum();
                                let fold = crate::v2::large_graph_fold_groups(total, &groups);
                                if fold.is_empty() {
                                    this.status_msg = format!(
                                        "节点 {total} 个，未超过 {}，无需折叠",
                                        crate::v2::LARGE_GRAPH_THRESHOLD);
                                } else {
                                    let st = this.graph_state_mut(&w);
                                    for g in &fold {
                                        if !st.collapsed.contains(g) {
                                            st.collapsed.push(g.clone());
                                        }
                                    }
                                    this.status_msg = format!(
                                        "已折叠 {} 个大组（点聚合节点可展开）", fold.len());
                                }
                                cx.notify();
                            }
                        })))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child("拖节点移动 · 拖空白平移 · 滚轮缩放 · Tab 选节点 · Alt+方向键微移 · 双击打开")),
            );
        // filter chips
        if !filter_keys.is_empty() {
            let w = which.to_string();
            let mut chips = div().flex().items_center().gap(px(space::S2)).flex_wrap()
                .child(field_label(t, filter_label))
                .child(btn(t, SharedString::from(format!("{which}-filter-all")), "全部",
                           state.filter.is_none())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.graph_state_mut(&w).filter = None;
                        cx.notify();
                    })));
            for (key, count) in filter_keys.iter().take(20) {
                let (w, k) = (which.to_string(), key.clone());
                let active = state.filter.as_deref() == Some(key.as_str());
                chips = chips.child(
                    btn(t, SharedString::from(format!("{which}-filter-{key}")),
                        format!("{key}（{count}）"), active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let st = this.graph_state_mut(&w);
                        st.filter = if st.filter.as_deref() == Some(k.as_str()) {
                            None
                        } else {
                            Some(k.clone())
                        };
                        cx.notify();
                    })));
            }
            if filter_keys.len() > 20 {
                chips = chips.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(format!("等 {} 类（用搜索定位）", filter_keys.len())));
            }
            bar = bar.child(chips);
        }
        // collapse chips
        if !group_keys.is_empty() {
            let mut chips = div().flex().items_center().gap(px(space::S2)).flex_wrap()
                .child(field_label(t, group_label));
            for (key, count) in group_keys.iter().take(20) {
                if *count < 2 {
                    continue;
                }
                let (w, k) = (which.to_string(), key.clone());
                let collapsed = state.collapsed.iter().any(|g| g == key);
                chips = chips.child(
                    btn(t, SharedString::from(format!("{which}-collapse-{key}")),
                        format!("{} {key}（{count}）", if collapsed { "▸ 展开" } else { "▾ 折叠" }),
                        collapsed)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.graph_state_mut(&w).toggle_collapsed(&k);
                        cx.notify();
                    })));
            }
            bar = bar.child(chips);
        }
        bar
    }

    /// Attach blank-area drag-pan (mouse down here; movement handled
    /// at the root so dragging outside the canvas keeps panning)
    /// and wheel zoom around the canvas centre to a graph container.
    pub(crate) fn graph_pan_zoom(
        &self,
        div: Div,
        which: &str,
        cx: &mut Context<Self>,
        center: (f32, f32),
    ) -> Div {
        let w_down = which.to_string();
        let w_wheel = which.to_string();
        div.cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(
                move |this, event: &MouseDownEvent, _, cx| {
                    this.materialize_graph_viewport(&w_down);
                    let st = this.graph_state_mut(&w_down);
                    st.selected = None; // blank click clears selection
                    st.pan_last =
                        Some((event.position.x.as_f32(), event.position.y.as_f32()));
                    cx.notify();
                },
            ))
            .on_scroll(cx.listener(
                move |this, event: &ScrollEvent, _, cx| {
                    // GPUI: wheel up => positive delta.y (scroll
                    // offset increases toward 0). Zoom in on up.
                    let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
                    if dy.abs() > 0.01 {
                        let factor = (dy * 0.002).exp().clamp(0.8, 1.25);
                        this.materialize_graph_viewport(&w_wheel);
                        this.graph_state_mut(&w_wheel).viewport
                            .zoom_at(center.0, center.1, factor);
                        cx.stop_propagation();
                        cx.notify();
                    }
                },
            ))
    }

    /// Root mouse-move hook: continue any in-progress graph pan.
    /// Returns true when a pan consumed the move.
    pub(crate) fn graph_pan_move(&mut self, x: f32, y: f32) -> bool {
        for which in ["characters", "plot", "world", "timeline"] {
            let st = self.graph_state_mut(which);
            if let Some((lx, ly)) = st.pan_last {
                st.viewport.pan_by(x - lx, y - ly);
                st.pan_last = Some((x, y));
                return true;
            }
        }
        false
    }

    pub(crate) fn graph_pan_end(&mut self) {
        for which in ["characters", "plot", "world", "timeline"] {
            self.graph_state_mut(which).pan_last = None;
        }
    }

    /// Copy the effective (fit-to-view) viewport into state before
    /// the first pan/zoom/drag, so interaction starts from what the
    /// user actually sees instead of jumping to 100%.
    pub(crate) fn materialize_graph_viewport(&mut self, which: &str) {
        if self.graph_state(which).viewport == Viewport::default() {
            let eff = self.graph_cache.borrow().get(which).map(|e| e.3);
            if let Some(eff) = eff {
                if eff != Viewport::default() {
                    self.graph_state_mut(which).viewport = eff;
                }
            }
        }
    }

    /// Node mouse-down: select + arm a potential drag (click still
    /// opens the detail via on_click if movement stays < 4px).
    pub(crate) fn graph_node_down(
        &mut self,
        which: &str,
        id: &str,
        mouse: (f32, f32),
        orig_world: (f32, f32),
        zoom: f32,
    ) {
        self.materialize_graph_viewport(which);
        let st = self.graph_state_mut(which);
        st.selected = Some(id.to_string());
        st.pan_last = None;
        let before = st.overrides.map.get(id).copied();
        st.drag = Some(NodeDrag::new(id.to_string(), mouse, orig_world, before, zoom));
    }

    /// Root mouse-move hook: continue any in-progress node drag.
    /// Returns true when a drag consumed the move.
    pub(crate) fn graph_drag_move(&mut self, x: f32, y: f32) -> bool {
        for which in ["characters", "plot", "world", "timeline"] {
            let st = self.graph_state_mut(which);
            if let Some(drag) = &mut st.drag {
                if let Some(pos) = drag.update((x, y)) {
                    let id = drag.id.clone();
                    st.overrides.set_live(&id, pos);
                    return true;
                }
                return false; // armed but still a click candidate
            }
        }
        false
    }

    /// Root mouse-up hook: commit a finished drag (undoable +
    /// persisted to layout.json). Returns true if a node moved.
    pub(crate) fn graph_drag_end(&mut self) -> bool {
        let mut moved = false;
        for which in ["characters", "plot", "world", "timeline"] {
            let st = self.graph_state_mut(which);
            if let Some(drag) = st.drag.take() {
                if drag.moved {
                    st.overrides.commit(&drag.id, drag.before);
                    st.suppress_click = Some(drag.id.clone());
                    moved = true;
                }
            }
        }
        if moved {
            self.persist_layout();
            self.status_msg = "节点位置已保存（撤销移动可恢复）".into();
        }
        moved
    }

    /// v2.0.0 graph keyboard: Tab/Shift+Tab cycles selection,
    /// Alt+arrows nudges the selected node (Shift = coarse).
    /// Returns true when handled. Alt avoids IME candidate keys
    /// and plain arrows keep moving the text cursor elsewhere.
    pub(crate) fn graph_keyboard(
        &mut self,
        which: &str,
        ids: &[String],
        key: &str,
        shift: bool,
        alt: bool,
    ) -> bool {
        if key == "tab" && !alt {
            let cur = self.graph_state(which).selected.clone();
            let next = crate::v2::cycle_selection(ids, cur.as_deref(), !shift);
            self.graph_state_mut(which).selected = next;
            return true;
        }
        if alt {
            if let Some((dx, dy)) = crate::v2::nudge_vector(key, shift) {
                let st = self.graph_state_mut(which);
                if let Some(sel) = st.selected.clone() {
                    let base = st.overrides.map.get(&sel).copied()
                        .or_else(|| st.last_world.borrow().get(&sel).copied())
                        .unwrap_or((0.0, 0.0));
                    let before = st.overrides.map.get(&sel).copied();
                    st.overrides.set_live(&sel, (base.0 + dx, base.1 + dy));
                    st.overrides.commit(&sel, before);
                    self.persist_layout();
                    self.status_msg = "节点已微移（撤销移动可恢复）".into();
                    return true;
                }
            }
        }
        false
    }

    /// True (once) if this node's click is the tail of a drag.
    pub(crate) fn graph_click_suppressed(&mut self, which: &str, id: &str) -> bool {
        let st = self.graph_state_mut(which);
        if st.suppress_click.as_deref() == Some(id) {
            st.suppress_click = None;
            true
        } else {
            false
        }
    }
}

/// Filter/collapse chip data for a node set.
pub(crate) fn chip_keys(nodes: &[GNode]) -> (Vec<(String, usize)>, Vec<(String, usize)>) {
    (
        key_counts(nodes.iter().map(|n| n.filter_key.as_str())),
        key_counts(nodes.iter().map(|n| n.group.as_str())),
    )
}

/// Build a graph state with persisted manual positions restored.
pub(crate) fn graph_state_with_positions(
    mode: LayoutMode,
    saved: Option<&std::collections::HashMap<String, [f32; 2]>>,
) -> GraphViewState {
    let mut st = GraphViewState::new(mode);
    if let Some(saved) = saved {
        st.overrides.map = saved.iter()
            .filter(|(_, [x, y])| x.is_finite() && y.is_finite())
            .map(|(id, [x, y])| (id.clone(), (*x, *y)))
            .collect();
    }
    st
}
