//! Shared graph interaction (v0.7.0, category 5): per-graph view
//! state (zoom/pan/filter/collapse/layout), the toolbar (search +
//! zoom buttons + filter/collapse chips + layout switch + reset),
//! layout caching, and blank-area drag-pan / wheel-zoom handlers.
//! All arithmetic lives in the pure `crate::graph` engine.

use super::*;
use crate::graph::{
    DisplayEdge, DisplayNode, GEdge, GNode, LaneOrder, LayoutMode, Viewport,
    apply_filter, collapse_groups, in_viewport, key_counts, layout, search_hits,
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
        let world_pos = {
            let mut cache = self.graph_cache.borrow_mut();
            match cache.get(which) {
                Some((sig, pos, _)) if *sig == signature => pos.clone(),
                _ => {
                    let (pos, canvas) = layout(state.mode, &disp, &dedges, node_w, node_h);
                    cache.insert(which.to_string(), (signature, pos.clone(), canvas));
                    pos
                }
            }
        };
        let screen_pos: Vec<(f32, f32)> = world_pos.iter()
            .map(|&(x, y)| state.viewport.world_to_screen(x, y)).collect();
        let rendered = screen_pos.iter()
            .filter(|&&(x, y)| in_viewport(x, y, view_w, view_h, 140.0)).count();
        PreparedGraph {
            hits: search_hits(&disp, query),
            nodes: disp,
            edges: dedges,
            screen_pos,
            total,
            rendered,
            zoom: state.viewport.zoom,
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
                        d.child(div().text_size(px(text_size::XS))
                            .text_color(t.accent).child(format!("命中 {n} 个节点")))
                    })
                    .child(btn(t, SharedString::from(format!("{which}-zoom-out")), "－", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.graph_state_mut(&w1).viewport.zoom_out();
                            cx.notify();
                        })))
                    .child(div().text_size(px(text_size::SM)).text_color(t.text_muted)
                        .child(format!("{}%", state.viewport.zoom_percent())))
                    .child(btn(t, SharedString::from(format!("{which}-zoom-in")), "＋", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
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
                    .child(btn(t, SharedString::from(format!("{which}-reset")), "重置视图/布局", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let st = this.graph_state_mut(&w4);
                            st.viewport.reset();
                            st.layout_epoch += 1;
                            this.graph_cache.borrow_mut().remove(&w4);
                            cx.notify();
                        })))
                    .child(div().text_size(px(text_size::XS)).text_color(t.text_muted)
                        .child("拖空白处平移 · 滚轮缩放（50%–200%）")),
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
                chips = chips.child(div().text_size(px(text_size::XS))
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
                    this.graph_state_mut(&w_down).pan_last =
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
}

/// Filter/collapse chip data for a node set.
pub(crate) fn chip_keys(nodes: &[GNode]) -> (Vec<(String, usize)>, Vec<(String, usize)>) {
    (
        key_counts(nodes.iter().map(|n| n.filter_key.as_str())),
        key_counts(nodes.iter().map(|n| n.group.as_str())),
    )
}
