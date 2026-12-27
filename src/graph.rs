//! Pure graph engine (v0.7.0, category 5): viewport transform
//! (zoom/pan), node search / type filter / group collapse, and
//! automatic layout. No GPUI, no DB — every function is unit-tested.
//!
//! Layout algorithms:
//! - `Force`: Fruchterman–Reingold force-directed layout (all-pairs
//!   repulsion `k²/d`, edge attraction `d²/k`, linear cooling,
//!   deterministic circle seeding — same input, same output), then a
//!   box-overlap resolution pass so node rectangles do not overlap.
//! - `Layered`: longest-path layering for dependency DAGs (Kahn
//!   topological order; nodes left in cycles are appended in later
//!   layers instead of looping forever), barycenter ordering sweeps
//!   inside each layer to reduce edge crossings.
//! - `Circle`: nodes on an ellipse; the cheap deterministic reset.

use std::collections::HashMap;

/// One graph node as fed by a page. `filter_key` is the type used by
/// the filter chips (character identity / world category / scene
/// status); `group` is the collapse key (identity / category /
/// chapter title).
#[derive(Clone, Debug, PartialEq)]
pub struct GNode {
    pub id: String,
    pub label: String,
    pub filter_key: String,
    pub group: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GEdge {
    pub from: String,
    pub to: String,
    pub label: String,
}

/// A node after filtering + collapsing. Collapsed groups become one
/// aggregate node (`aggregate = true`, `count` = member count).
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayNode {
    pub id: String,
    pub label: String,
    pub filter_key: String,
    pub group: String,
    pub count: usize,
    pub aggregate: bool,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayEdge {
    pub from: String,
    pub to: String,
    pub label: String,
    /// How many original edges this display edge stands for.
    pub count: usize,
}

// ---- viewport transform -------------------------------------------------

pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 2.0;
/// Button zoom steps: 50% … 200%.
pub const ZOOM_LEVELS: [f32; 7] = [0.5, 0.65, 0.8, 1.0, 1.25, 1.6, 2.0];

/// Screen = world * zoom + pan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { zoom: 1.0, pan_x: 0.0, pan_y: 0.0 }
    }
}

impl Viewport {
    pub fn world_to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.zoom + self.pan_x, y * self.zoom + self.pan_y)
    }
    pub fn screen_to_world(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.pan_x) / self.zoom, (y - self.pan_y) / self.zoom)
    }
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
    }
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
    }
    /// Next discrete level above the current zoom (button ＋).
    pub fn zoom_in(&mut self) {
        let next = ZOOM_LEVELS.iter().copied()
            .find(|l| *l > self.zoom + 0.001).unwrap_or(ZOOM_MAX);
        self.set_zoom(next);
    }
    /// Next discrete level below the current zoom (button －).
    pub fn zoom_out(&mut self) {
        let next = ZOOM_LEVELS.iter().rev().copied()
            .find(|l| *l < self.zoom - 0.001).unwrap_or(ZOOM_MIN);
        self.set_zoom(next);
    }
    /// Zoom by `factor` keeping the world point under the screen
    /// anchor fixed (mouse-wheel zoom around the cursor/centre).
    pub fn zoom_at(&mut self, anchor_x: f32, anchor_y: f32, factor: f32) {
        let (wx, wy) = self.screen_to_world(anchor_x, anchor_y);
        self.set_zoom(self.zoom * factor);
        self.pan_x = anchor_x - wx * self.zoom;
        self.pan_y = anchor_y - wy * self.zoom;
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn zoom_percent(&self) -> i32 {
        (self.zoom * 100.0).round() as i32
    }
}

/// Viewport culling: is a screen-space point inside the visible box
/// (plus margin)? Long graphs only render nodes passing this test.
pub fn in_viewport(x: f32, y: f32, w: f32, h: f32, margin: f32) -> bool {
    x >= -margin && y >= -margin && x <= w + margin && y <= h + margin
}

// ---- search / filter / collapse ------------------------------------------

/// Distinct keys with counts, most frequent first (ties keep first
/// appearance order). Used for filter/collapse chips.
pub fn key_counts<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for k in keys {
        match out.iter_mut().find(|(name, _)| name == k) {
            Some((_, n)) => *n += 1,
            None => out.push((k.to_string(), 1)),
        }
    }
    out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    out
}

/// Keep only nodes whose filter_key equals `filter` (None = all).
pub fn apply_filter(nodes: &[GNode], filter: Option<&str>) -> Vec<GNode> {
    match filter {
        None => nodes.to_vec(),
        Some(f) => nodes.iter().filter(|n| n.filter_key == f).cloned().collect(),
    }
}

/// Collapse every group named in `collapsed` (with at least 2
/// members) into one aggregate node; edges are remapped to the
/// aggregate, self-loops dropped, parallel edges merged with a
/// count. Group order follows first appearance.
pub fn collapse_groups(
    nodes: &[GNode],
    edges: &[GEdge],
    collapsed: &[String],
) -> (Vec<DisplayNode>, Vec<DisplayEdge>) {
    let mut group_members: HashMap<&str, Vec<&GNode>> = HashMap::new();
    for n in nodes {
        group_members.entry(n.group.as_str()).or_default().push(n);
    }
    let is_collapsed = |g: &str| {
        collapsed.iter().any(|c| c == g)
            && group_members.get(g).map(|v| v.len()).unwrap_or(0) >= 2
    };
    let mut display: Vec<DisplayNode> = Vec::new();
    let mut id_map: HashMap<&str, String> = HashMap::new();
    for n in nodes {
        if is_collapsed(&n.group) {
            let agg_id = format!("group:{}", n.group);
            id_map.insert(n.id.as_str(), agg_id.clone());
            if !display.iter().any(|d| d.id == agg_id) {
                let members = &group_members[n.group.as_str()];
                display.push(DisplayNode {
                    id: agg_id,
                    label: format!("{}（{}）", n.group, members.len()),
                    filter_key: n.filter_key.clone(),
                    group: n.group.clone(),
                    count: members.len(),
                    aggregate: true,
                    members: members.iter().map(|m| m.id.clone()).collect(),
                });
            }
        } else {
            id_map.insert(n.id.as_str(), n.id.clone());
            display.push(DisplayNode {
                id: n.id.clone(),
                label: n.label.clone(),
                filter_key: n.filter_key.clone(),
                group: n.group.clone(),
                count: 1,
                aggregate: false,
                members: vec![n.id.clone()],
            });
        }
    }
    let mut out_edges: Vec<DisplayEdge> = Vec::new();
    for e in edges {
        let (Some(from), Some(to)) =
            (id_map.get(e.from.as_str()), id_map.get(e.to.as_str()))
        else {
            continue; // endpoint filtered out
        };
        if from == to {
            continue; // self-loop inside a collapsed group
        }
        match out_edges.iter_mut().find(|d| &d.from == from && &d.to == to) {
            Some(d) => d.count += 1,
            None => out_edges.push(DisplayEdge {
                from: from.clone(),
                to: to.clone(),
                label: e.label.clone(),
                count: 1,
            }),
        }
    }
    (display, out_edges)
}

/// Case-insensitive substring search over label / group / filter key.
/// Empty query = no highlight (empty result), not "everything".
pub fn search_hits(nodes: &[DisplayNode], query: &str) -> Vec<String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    nodes.iter()
        .filter(|n| {
            n.label.to_lowercase().contains(&q)
                || n.group.to_lowercase().contains(&q)
                || n.filter_key.to_lowercase().contains(&q)
        })
        .map(|n| n.id.clone())
        .collect()
}

// ---- layout ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    Force,
    Layered,
    Circle,
}

impl LayoutMode {
    pub fn label(&self) -> &'static str {
        match self {
            LayoutMode::Force => "力导向",
            LayoutMode::Layered => "分层",
            LayoutMode::Circle => "环形",
        }
    }
    pub fn next(&self) -> Self {
        match self {
            LayoutMode::Force => LayoutMode::Layered,
            LayoutMode::Layered => LayoutMode::Circle,
            LayoutMode::Circle => LayoutMode::Force,
        }
    }
}

/// World-canvas size for `n` nodes of `node_w`×`node_h`: grows with
/// √n so the overlap-resolution pass always has room to separate
/// node boxes (area per node ≈ 1.7× the minimum box pitch).
pub fn canvas_size(n: usize, node_w: f32, node_h: f32) -> (f32, f32) {
    let n = n.max(1) as f32;
    let pitch_x = node_w + 46.0;
    let pitch_y = node_h + 46.0;
    let cols = (n * pitch_x / pitch_y).sqrt().ceil().max(1.0);
    let rows = (n / cols).ceil().max(1.0);
    (
        (cols * pitch_x * 1.3).max(760.0),
        (rows * pitch_y * 1.3).max(360.0),
    )
}

/// Lay out display nodes; returns centre positions plus the world
/// canvas size actually used (layered layout sizes itself).
pub fn layout(
    mode: LayoutMode,
    nodes: &[DisplayNode],
    edges: &[DisplayEdge],
    node_w: f32,
    node_h: f32,
) -> (Vec<(f32, f32)>, (f32, f32)) {
    let idx: HashMap<&str, usize> =
        nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let pairs: Vec<(usize, usize)> = edges.iter()
        .filter_map(|e| Some((*idx.get(e.from.as_str())?, *idx.get(e.to.as_str())?)))
        .collect();
    match mode {
        LayoutMode::Layered => layered_layout(nodes.len(), &pairs, node_w, node_h),
        LayoutMode::Circle => {
            let (w, h) = canvas_size(nodes.len(), node_w, node_h);
            let mut pos = circle_layout(nodes.len(), w, h);
            resolve_overlaps(&mut pos, node_w + 14.0, node_h + 14.0, w, h);
            (pos, (w, h))
        }
        LayoutMode::Force => {
            let (w, h) = canvas_size(nodes.len(), node_w, node_h);
            // Iteration budget shrinks for very large graphs so a
            // one-off layout stays interactive; result is cached by
            // the UI, never recomputed per frame.
            let iters = if nodes.len() > 200 { 60 } else if nodes.len() > 80 { 120 } else { 220 };
            let mut pos = force_layout(nodes.len(), &pairs, w, h, iters);
            resolve_overlaps(&mut pos, node_w + 14.0, node_h + 14.0, w, h);
            (pos, (w, h))
        }
    }
}

pub fn circle_layout(n: usize, w: f32, h: f32) -> Vec<(f32, f32)> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![(w / 2.0, h / 2.0)];
    }
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (rx, ry) = ((w / 2.0 - 70.0).max(40.0), (h / 2.0 - 50.0).max(40.0));
    (0..n).map(|i| {
        let a = std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
        (cx + rx * a.cos(), cy + ry * a.sin())
    }).collect()
}

/// Fruchterman–Reingold force-directed layout. Deterministic:
/// circle seeding, no randomness — identical input gives identical
/// output (asserted in tests).
pub fn force_layout(
    n: usize,
    edges: &[(usize, usize)],
    w: f32,
    h: f32,
    iterations: usize,
) -> Vec<(f32, f32)> {
    if n == 0 {
        return Vec::new();
    }
    let mut pos = circle_layout(n, w, h);
    if n == 1 {
        return pos;
    }
    let k = ((w * h) / n as f32).sqrt().max(30.0);
    let (cx, cy) = (w / 2.0, h / 2.0);
    for iter in 0..iterations {
        // Linear cooling: large moves first, settle at the end.
        let temp = (w.max(h) / 10.0) * (1.0 - iter as f32 / iterations.max(1) as f32) + 1.0;
        let mut disp = vec![(0.0f32, 0.0f32); n];
        // Repulsion between every pair: f = k²/d.
        for i in 0..n {
            for j in (i + 1)..n {
                let (mut dx, mut dy) = (pos[i].0 - pos[j].0, pos[i].1 - pos[j].1);
                let mut d2 = dx * dx + dy * dy;
                if d2 < 0.01 {
                    // Coincident nodes: deterministic nudge by index.
                    let a = (i * 37 + j * 17) as f32;
                    dx = a.cos();
                    dy = a.sin();
                    d2 = 1.0;
                }
                let d = d2.sqrt();
                let f = k * k / d;
                let (ux, uy) = (dx / d, dy / d);
                disp[i].0 += ux * f;
                disp[i].1 += uy * f;
                disp[j].0 -= ux * f;
                disp[j].1 -= uy * f;
            }
        }
        // Attraction along edges: f = d²/k.
        for &(a, b) in edges {
            if a >= n || b >= n || a == b {
                continue;
            }
            let (dx, dy) = (pos[a].0 - pos[b].0, pos[a].1 - pos[b].1);
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = d * d / k;
            let (ux, uy) = (dx / d, dy / d);
            disp[a].0 -= ux * f;
            disp[a].1 -= uy * f;
            disp[b].0 += ux * f;
            disp[b].1 += uy * f;
        }
        // Weak gravity keeps disconnected components on canvas.
        for i in 0..n {
            disp[i].0 += (cx - pos[i].0) * 0.02 * k / 10.0;
            disp[i].1 += (cy - pos[i].1) * 0.02 * k / 10.0;
            let d = (disp[i].0 * disp[i].0 + disp[i].1 * disp[i].1).sqrt().max(0.01);
            let step = d.min(temp);
            pos[i].0 = (pos[i].0 + disp[i].0 / d * step).clamp(50.0, (w - 50.0).max(50.0));
            pos[i].1 = (pos[i].1 + disp[i].1 / d * step).clamp(36.0, (h - 36.0).max(36.0));
        }
    }
    pos
}

/// Longest-path layered layout for dependency graphs: a prerequisite
/// always sits in an earlier (left) layer than its dependent. Nodes
/// trapped in cycles (Kahn leftovers) are placed in trailing layers
/// in input order — layout never hangs on a cyclic graph.
pub fn layered_layout(
    n: usize,
    edges: &[(usize, usize)],
    node_w: f32,
    node_h: f32,
) -> (Vec<(f32, f32)>, (f32, f32)) {
    if n == 0 {
        return (Vec::new(), (760.0, 360.0));
    }
    let mut layer = vec![0usize; n];
    let mut indeg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a < n && b < n && a != b {
            adj[a].push(b);
            indeg[b] += 1;
        }
    }
    // Kahn topological sweep with longest-path layer assignment.
    let mut queue: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut done = vec![false; n];
    let mut head = 0;
    while head < queue.len() {
        let a = queue[head];
        head += 1;
        done[a] = true;
        for &b in &adj[a] {
            if layer[b] < layer[a] + 1 {
                layer[b] = layer[a] + 1;
            }
            indeg[b] -= 1;
            if indeg[b] == 0 {
                queue.push(b);
            }
        }
    }
    // Cycle leftovers: one trailing layer each, input order.
    let mut next_layer = layer.iter().max().copied().unwrap_or(0) + 1;
    for i in 0..n {
        if !done[i] {
            layer[i] = next_layer;
            next_layer += 1;
        }
    }
    let layers = layer.iter().max().copied().unwrap_or(0) + 1;
    // Order inside each layer: input order, then barycenter sweeps
    // (average neighbour position) to reduce crossings.
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); layers];
    for i in 0..n {
        order[layer[i]].push(i);
    }
    let mut rank = vec![0usize; n];
    let refresh_rank = |order: &[Vec<usize>], rank: &mut [usize]| {
        for col in order {
            for (r, &node) in col.iter().enumerate() {
                rank[node] = r;
            }
        }
    };
    refresh_rank(&order, &mut rank);
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a < n && b < n && a != b {
            neighbours[a].push(b);
            neighbours[b].push(a);
        }
    }
    for _ in 0..2 {
        for col in order.iter_mut() {
            col.sort_by(|&a, &b| {
                let bary = |node: usize| -> f32 {
                    if neighbours[node].is_empty() {
                        rank[node] as f32
                    } else {
                        neighbours[node].iter().map(|&m| rank[m] as f32).sum::<f32>()
                            / neighbours[node].len() as f32
                    }
                };
                bary(a).partial_cmp(&bary(b)).unwrap_or(std::cmp::Ordering::Equal)
            });
            // refresh ranks of this column before the next
            let snapshot: Vec<usize> = col.clone();
            for (r, node) in snapshot.into_iter().enumerate() {
                rank[node] = r;
            }
        }
    }
    let max_col = order.iter().map(|c| c.len()).max().unwrap_or(1);
    let pitch_x = node_w + 76.0;
    let pitch_y = node_h + 40.0;
    let w = (layers as f32 * pitch_x + 40.0).max(760.0);
    let h = (max_col as f32 * pitch_y + 40.0).max(360.0);
    let mut pos = vec![(0.0f32, 0.0f32); n];
    for (l, col) in order.iter().enumerate() {
        // Centre shorter columns vertically.
        let y_off = (h - col.len() as f32 * pitch_y) / 2.0;
        for (r, &node) in col.iter().enumerate() {
            pos[node] = (
                40.0 + l as f32 * pitch_x + node_w / 2.0,
                y_off + r as f32 * pitch_y + node_h / 2.0,
            );
        }
    }
    (pos, (w, h))
}

/// Push node centres apart until no two node boxes
/// (`min_dx` × `min_dy` pitch) overlap, staying inside the canvas.
/// Bounded passes; with `canvas_size` headroom it converges.
pub fn resolve_overlaps(
    pos: &mut [(f32, f32)],
    min_dx: f32,
    min_dy: f32,
    w: f32,
    h: f32,
) {
    let n = pos.len();
    for _ in 0..300 {
        let mut moved = false;
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = pos[j].0 - pos[i].0;
                let dy = pos[j].1 - pos[i].1;
                if dx.abs() < min_dx && dy.abs() < min_dy {
                    moved = true;
                    // Separate along the axis of least penetration.
                    let pen_x = min_dx - dx.abs();
                    let pen_y = min_dy - dy.abs();
                    if pen_x < pen_y {
                        let push = pen_x / 2.0 + 0.5;
                        let s = if dx >= 0.0 { 1.0 } else { -1.0 };
                        pos[i].0 -= s * push;
                        pos[j].0 += s * push;
                    } else {
                        let push = pen_y / 2.0 + 0.5;
                        let s = if dy >= 0.0 { 1.0 } else { -1.0 };
                        pos[i].1 -= s * push;
                        pos[j].1 += s * push;
                    }
                }
            }
        }
        for p in pos.iter_mut() {
            p.0 = p.0.clamp(min_dx / 2.0, (w - min_dx / 2.0).max(min_dx / 2.0));
            p.1 = p.1.clamp(min_dy / 2.0, (h - min_dy / 2.0).max(min_dy / 2.0));
        }
        if !moved {
            break;
        }
    }
}


// ---- v1.2.0 interactive graph: fit, manual positions, drag ---------------

/// Fit-to-view viewport: whole graph visible with `margin` px spare
/// on every side (doc 6.2: edge nodes never clipped, margin >= 24).
/// Zoom is clamped to the usual 50%-200% and never above 100% for
/// fit (small graphs keep natural node size, centred).
pub fn fit_viewport(
    pos: &[(f32, f32)],
    node_w: f32,
    node_h: f32,
    view_w: f32,
    view_h: f32,
    margin: f32,
) -> Viewport {
    if pos.is_empty() || view_w <= 0.0 || view_h <= 0.0 {
        return Viewport::default();
    }
    let (mut min_x, mut min_y) = (f32::MAX, f32::MAX);
    let (mut max_x, mut max_y) = (f32::MIN, f32::MIN);
    for &(x, y) in pos {
        min_x = min_x.min(x - node_w / 2.0);
        max_x = max_x.max(x + node_w / 2.0);
        min_y = min_y.min(y - node_h / 2.0);
        max_y = max_y.max(y + node_h / 2.0);
    }
    let (cw, ch) = ((max_x - min_x).max(1.0), (max_y - min_y).max(1.0));
    let avail_w = (view_w - margin * 2.0).max(50.0);
    let avail_h = (view_h - margin * 2.0).max(50.0);
    let zoom = (avail_w / cw).min(avail_h / ch).clamp(ZOOM_MIN, 1.0);
    Viewport {
        zoom,
        pan_x: view_w / 2.0 - (min_x + max_x) / 2.0 * zoom,
        pan_y: view_h / 2.0 - (min_y + max_y) / 2.0 * zoom,
    }
}

/// Manual node positions (user-dragged), layered over the automatic
/// layout. Every committed change is undoable; `clear` (reset to
/// automatic layout) is itself one undoable action. Persisted by the
/// UI in layout.json keyed by node id — never in the project DB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PositionOverrides {
    pub map: HashMap<String, (f32, f32)>,
    /// Undo stack: each action is (node id, previous position).
    pub undo_stack: Vec<Vec<(String, Option<(f32, f32)>)>>,
}

impl PositionOverrides {
    /// Live drag update: moves the node without touching undo.
    pub fn set_live(&mut self, id: &str, pos: (f32, f32)) {
        self.map.insert(id.to_string(), pos);
    }
    /// Commit a finished drag: `before` is the position (or None =
    /// automatic layout) the node had when the drag started.
    pub fn commit(&mut self, id: &str, before: Option<(f32, f32)>) {
        self.undo_stack.push(vec![(id.to_string(), before)]);
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
    }
    /// Remove every manual position (back to automatic layout);
    /// undoable as a single action. No-op when already automatic.
    pub fn clear(&mut self) {
        if self.map.is_empty() {
            return;
        }
        let action: Vec<(String, Option<(f32, f32)>)> =
            self.map.drain().map(|(id, pos)| (id, Some(pos))).collect();
        self.undo_stack.push(action);
    }
    /// Undo the last committed drag/reset. Returns true if applied.
    pub fn undo(&mut self) -> bool {
        let Some(action) = self.undo_stack.pop() else { return false };
        for (id, before) in action {
            match before {
                Some(pos) => { self.map.insert(id, pos); }
                None => { self.map.remove(&id); }
            }
        }
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    /// Apply overrides over automatic layout positions (parallel to
    /// `ids`); unknown ids are ignored, missing nodes keep layout.
    pub fn apply(&self, ids: &[String], pos: &mut [(f32, f32)]) {
        for (i, id) in ids.iter().enumerate() {
            if let (Some(p), Some(slot)) = (self.map.get(id), pos.get_mut(i)) {
                *slot = *p;
            }
        }
    }
}

/// One in-progress node drag. Click vs drag is decided by the 4px
/// movement threshold (doc 6.2) so plain clicks still open details.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeDrag {
    pub id: String,
    pub start_mouse: (f32, f32),
    /// World position of the node when the drag started.
    pub orig_world: (f32, f32),
    /// Override that existed before the drag (for undo commit).
    pub before: Option<(f32, f32)>,
    pub zoom: f32,
    pub moved: bool,
}

pub const DRAG_THRESHOLD_PX: f32 = 4.0;

impl NodeDrag {
    pub fn new(id: String, mouse: (f32, f32), orig_world: (f32, f32),
               before: Option<(f32, f32)>, zoom: f32) -> Self {
        Self { id, start_mouse: mouse, orig_world, before,
               zoom: zoom.clamp(ZOOM_MIN, ZOOM_MAX), moved: false }
    }
    /// World position for the current mouse, or None while still
    /// under the click threshold.
    pub fn update(&mut self, mouse: (f32, f32)) -> Option<(f32, f32)> {
        let (dx, dy) = (mouse.0 - self.start_mouse.0, mouse.1 - self.start_mouse.1);
        if !self.moved && (dx * dx + dy * dy).sqrt() < DRAG_THRESHOLD_PX {
            return None;
        }
        self.moved = true;
        Some((self.orig_world.0 + dx / self.zoom,
              self.orig_world.1 + dy / self.zoom))
    }
}

/// Edge-label anchor: midpoint pushed perpendicular to the edge so
/// the label pill sits beside the line instead of on it (doc 6.1).
pub fn edge_label_pos(a: (f32, f32), b: (f32, f32), offset: f32) -> (f32, f32) {
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(0.01);
    (mx - dy / len * offset, my + dx / len * offset)
}

// ---- timeline lanes --------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneOrder {
    /// By each lane's earliest event (story order).
    FirstEvent,
    /// Busiest lane first.
    CountDesc,
    Name,
}

impl LaneOrder {
    pub fn label(&self) -> &'static str {
        match self {
            LaneOrder::FirstEvent => "按首事件",
            LaneOrder::CountDesc => "按事件数",
            LaneOrder::Name => "按名称",
        }
    }
    pub fn next(&self) -> Self {
        match self {
            LaneOrder::FirstEvent => LaneOrder::CountDesc,
            LaneOrder::CountDesc => LaneOrder::Name,
            LaneOrder::Name => LaneOrder::FirstEvent,
        }
    }
}

/// Lane indices in display order (the swimlane "auto layout").
pub fn lane_order_indices(
    names: &[String],
    counts: &[usize],
    first_sort: &[f64],
    order: LaneOrder,
) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..names.len()).collect();
    match order {
        LaneOrder::FirstEvent => idx.sort_by(|&a, &b| {
            first_sort[a].partial_cmp(&first_sort[b])
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        LaneOrder::CountDesc => {
            idx.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
        }
        LaneOrder::Name => idx.sort_by(|&a, &b| names[a].cmp(&names[b])),
    }
    idx
}

/// Lane indices passing the person filter and/or the search query
/// (query matches the lane name or any of its event titles, passed
/// in `haystacks`).
pub fn visible_lane_indices(
    names: &[String],
    haystacks: &[String],
    filter: Option<&str>,
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    (0..names.len())
        .filter(|&i| filter.is_none_or(|f| names[i] == f))
        .filter(|&i| {
            q.is_empty()
                || names[i].to_lowercase().contains(&q)
                || haystacks.get(i).is_some_and(|h| h.to_lowercase().contains(&q))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, label: &str, filter: &str, group: &str) -> GNode {
        GNode { id: id.into(), label: label.into(),
                filter_key: filter.into(), group: group.into() }
    }
    fn edge(a: &str, b: &str) -> GEdge {
        GEdge { from: a.into(), to: b.into(), label: "关系".into() }
    }

    #[test]
    fn viewport_transform_roundtrip_and_pan() {
        let mut v = Viewport { zoom: 1.6, pan_x: 30.0, pan_y: -12.0 };
        let (sx, sy) = v.world_to_screen(100.0, 50.0);
        assert_eq!((sx, sy), (190.0, 68.0));
        let (wx, wy) = v.screen_to_world(sx, sy);
        assert!((wx - 100.0).abs() < 1e-4 && (wy - 50.0).abs() < 1e-4);
        v.pan_by(10.0, 5.0);
        assert_eq!(v.world_to_screen(100.0, 50.0), (200.0, 73.0));
        v.reset();
        assert_eq!(v, Viewport::default());
    }

    #[test]
    fn zoom_levels_clamp_50_to_200_percent() {
        let mut v = Viewport::default();
        assert_eq!(v.zoom_percent(), 100);
        v.zoom_in();
        assert_eq!(v.zoom_percent(), 125);
        v.zoom_in();
        v.zoom_in();
        assert_eq!(v.zoom_percent(), 200);
        v.zoom_in(); // already at max
        assert_eq!(v.zoom_percent(), 200);
        for _ in 0..10 {
            v.zoom_out();
        }
        assert_eq!(v.zoom_percent(), 50);
        v.set_zoom(99.0);
        assert_eq!(v.zoom, ZOOM_MAX);
        v.set_zoom(0.01);
        assert_eq!(v.zoom, ZOOM_MIN);
    }

    #[test]
    fn zoom_at_keeps_anchor_world_point_fixed() {
        let mut v = Viewport { zoom: 1.0, pan_x: 20.0, pan_y: 10.0 };
        let before = v.screen_to_world(300.0, 200.0);
        v.zoom_at(300.0, 200.0, 1.5);
        let after = v.screen_to_world(300.0, 200.0);
        assert!((before.0 - after.0).abs() < 1e-3, "{before:?} vs {after:?}");
        assert!((before.1 - after.1).abs() < 1e-3);
        assert!((v.zoom - 1.5).abs() < 1e-6);
        // wheel zoom also clamps
        v.zoom_at(300.0, 200.0, 100.0);
        assert_eq!(v.zoom, ZOOM_MAX);
    }

    #[test]
    fn search_filter_collapse_counts() {
        let nodes = vec![
            node("c1", "林晚舟", "主角", "主角"),
            node("c2", "老陈", "配角", "配角"),
            node("c3", "阿雾", "配角", "配角"),
            node("c4", "船长", "配角", "配角"),
        ];
        let edges = vec![edge("c1", "c2"), edge("c1", "c3"), edge("c2", "c3"), edge("c4", "c1")];
        // filter by identity
        assert_eq!(apply_filter(&nodes, Some("配角")).len(), 3);
        assert_eq!(apply_filter(&nodes, None).len(), 4);
        assert_eq!(key_counts(nodes.iter().map(|n| n.filter_key.as_str())),
                   vec![("配角".to_string(), 3), ("主角".to_string(), 1)]);
        // collapse 配角 into one aggregate node
        let (disp, dedges) = collapse_groups(&nodes, &edges, &["配角".into()]);
        assert_eq!(disp.len(), 2);
        let agg = disp.iter().find(|d| d.aggregate).unwrap();
        assert_eq!(agg.count, 3);
        assert_eq!(agg.label, "配角（3）");
        assert_eq!(agg.members.len(), 3);
        // c1->agg merges two edges (count 2), c2->c3 self-loop dropped,
        // agg->c1 remains
        assert_eq!(dedges.len(), 2);
        assert_eq!(dedges.iter().find(|e| e.from == "c1").unwrap().count, 2);
        // collapsing a singleton group is a no-op
        let (disp2, _) = collapse_groups(&nodes, &edges, &["主角".into()]);
        assert_eq!(disp2.len(), 4);
        // search: label / group hits, empty query highlights nothing
        assert_eq!(search_hits(&disp, "晚舟"), vec!["c1".to_string()]);
        assert_eq!(search_hits(&disp, "配角").len(), 1); // aggregate label
        assert!(search_hits(&disp, "").is_empty());
        assert!(search_hits(&disp, "不存在").is_empty());
    }

    fn assert_no_box_overlap(pos: &[(f32, f32)], min_dx: f32, min_dy: f32) {
        for i in 0..pos.len() {
            assert!(pos[i].0.is_finite() && pos[i].1.is_finite());
            for j in (i + 1)..pos.len() {
                let dx = (pos[i].0 - pos[j].0).abs();
                let dy = (pos[i].1 - pos[j].1).abs();
                assert!(dx >= min_dx - 1.0 || dy >= min_dy - 1.0,
                    "nodes {i} {j} overlap: dx={dx} dy={dy}");
            }
        }
    }

    #[test]
    fn force_layout_deterministic_and_non_overlapping() {
        // 60 nodes: chain + deterministic cross edges
        let nodes: Vec<DisplayNode> = (0..60).map(|i| DisplayNode {
            id: format!("n{i}"), label: format!("节点{i}"),
            filter_key: "x".into(), group: "x".into(),
            count: 1, aggregate: false, members: vec![format!("n{i}")],
        }).collect();
        let mut edges = Vec::new();
        for i in 0..59 {
            edges.push(DisplayEdge { from: format!("n{i}"), to: format!("n{}", i + 1),
                                     label: String::new(), count: 1 });
        }
        for i in (0..60).step_by(7) {
            edges.push(DisplayEdge { from: format!("n{i}"), to: format!("n{}", (i + 13) % 60),
                                     label: String::new(), count: 1 });
        }
        let (pos1, (w, h)) = layout(LayoutMode::Force, &nodes, &edges, 104.0, 44.0);
        let (pos2, _) = layout(LayoutMode::Force, &nodes, &edges, 104.0, 44.0);
        assert_eq!(pos1, pos2, "force layout must be deterministic");
        assert_eq!(pos1.len(), 60);
        for &(x, y) in &pos1 {
            assert!((0.0..=w).contains(&x) && (0.0..=h).contains(&y), "({x},{y}) in {w}x{h}");
        }
        assert_no_box_overlap(&pos1, 118.0, 58.0);
        // connected nodes end up closer than the canvas diagonal
        let d = ((pos1[0].0 - pos1[1].0).powi(2) + (pos1[0].1 - pos1[1].1).powi(2)).sqrt();
        assert!(d < w, "edge neighbours should be pulled together, d={d}");
    }

    #[test]
    fn layered_layout_respects_dependency_order_and_cycles() {
        // 0 -> 1 -> 3, 0 -> 2 -> 3 (diamond), 4 isolated
        let (pos, (w, _)) = layered_layout(5, &[(0, 1), (1, 3), (0, 2), (2, 3)], 160.0, 44.0);
        assert!(pos[0].0 < pos[1].0 && pos[1].0 < pos[3].0);
        assert!(pos[0].0 < pos[2].0 && pos[2].0 < pos[3].0);
        assert!(w >= 760.0);
        assert_no_box_overlap(&pos, 160.0, 44.0);
        // cycle 0->1->2->0 must terminate with finite positions
        let (pos, _) = layered_layout(3, &[(0, 1), (1, 2), (2, 0)], 160.0, 44.0);
        assert_eq!(pos.len(), 3);
        assert!(pos.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        // 200-scene chain: layers increase monotonically, no overlap
        let edges: Vec<(usize, usize)> = (0..199).map(|i| (i, i + 1)).collect();
        let (pos, _) = layered_layout(200, &edges, 160.0, 44.0);
        for i in 0..199 {
            assert!(pos[i].0 < pos[i + 1].0);
        }
    }

    #[test]
    fn circle_layout_and_culling() {
        assert!(circle_layout(0, 760.0, 360.0).is_empty());
        assert_eq!(circle_layout(1, 760.0, 360.0), vec![(380.0, 180.0)]);
        let pos = circle_layout(8, 760.0, 360.0);
        assert_eq!(pos.len(), 8);
        assert!(in_viewport(100.0, 100.0, 760.0, 380.0, 80.0));
        assert!(!in_viewport(2000.0, 100.0, 760.0, 380.0, 80.0));
        assert!(!in_viewport(-500.0, 100.0, 760.0, 380.0, 80.0));
    }

    #[test]
    fn v120_fit_viewport_keeps_all_nodes_inside() {
        // wide graph, left node near x=0 (the clipped-node bug)
        let pos = vec![(60.0, 100.0), (700.0, 300.0), (380.0, 60.0)];
        let v = fit_viewport(&pos, 118.0, 44.0, 760.0, 380.0, 24.0);
        for &(x, y) in &pos {
            let (sx, sy) = v.world_to_screen(x, y);
            assert!(sx - 59.0 * v.zoom >= 23.0 && sx + 59.0 * v.zoom <= 737.0,
                "x clipped: {sx} zoom {}", v.zoom);
            assert!(sy - 22.0 * v.zoom >= 23.0 && sy + 22.0 * v.zoom <= 357.0,
                "y clipped: {sy}");
        }
        // small graph: zoom capped at 100%, centred
        let v = fit_viewport(&[(100.0, 100.0), (200.0, 100.0)],
                             118.0, 44.0, 760.0, 380.0, 24.0);
        assert_eq!(v.zoom, 1.0);
        assert!((v.world_to_screen(150.0, 100.0).0 - 380.0).abs() < 0.01);
        assert_eq!(fit_viewport(&[], 118.0, 44.0, 760.0, 380.0, 24.0),
                   Viewport::default());
    }

    #[test]
    fn v120_position_overrides_drag_undo_reset() {
        let mut o = PositionOverrides::default();
        let ids = vec!["a".to_string(), "b".to_string()];
        let mut pos = vec![(0.0, 0.0), (100.0, 0.0)];
        o.set_live("a", (50.0, 60.0));
        o.commit("a", None);
        o.apply(&ids, &mut pos);
        assert_eq!(pos[0], (50.0, 60.0));
        assert_eq!(pos[1], (100.0, 0.0), "untouched node keeps layout");
        assert!(o.can_undo());
        assert!(o.undo());
        assert!(o.map.is_empty(), "undo of first drag = automatic again");
        // reset is one undoable action restoring every manual pos
        o.set_live("a", (1.0, 2.0));
        o.set_live("b", (3.0, 4.0));
        o.clear();
        assert!(o.map.is_empty());
        assert!(o.undo());
        assert_eq!(o.map.get("a"), Some(&(1.0, 2.0)));
        assert_eq!(o.map.get("b"), Some(&(3.0, 4.0)));
        assert!(!PositionOverrides::default().undo());
    }

    #[test]
    fn v120_node_drag_threshold_and_zoom_scaling() {
        let mut d = NodeDrag::new("a".into(), (100.0, 100.0),
                                  (200.0, 50.0), None, 2.0);
        assert_eq!(d.update((102.0, 101.0)), None, "under 4px = click");
        assert!(!d.moved);
        // 40px screen at 200% zoom = 20 world units, 1:1 tracking
        assert_eq!(d.update((140.0, 120.0)), Some((220.0, 60.0)));
        assert!(d.moved);
        // label sits beside the line, not on it
        let (lx, ly) = edge_label_pos((0.0, 0.0), (100.0, 0.0), 12.0);
        assert_eq!((lx, ly), (50.0, 12.0));
    }

    #[test]
    fn lane_order_filter_search() {
        let names = vec!["林晚舟".to_string(), "老陈".to_string(), "未关联人物".to_string()];
        let counts = vec![3usize, 5, 1];
        let firsts = vec![2.0f64, 1.0, 9.0];
        assert_eq!(lane_order_indices(&names, &counts, &firsts, LaneOrder::FirstEvent),
                   vec![1, 0, 2]);
        assert_eq!(lane_order_indices(&names, &counts, &firsts, LaneOrder::CountDesc),
                   vec![1, 0, 2]);
        assert_eq!(lane_order_indices(&names, &counts, &firsts, LaneOrder::Name).len(), 3);
        let hay = vec!["抵达 登塔".to_string(), "旧事".to_string(), "无名".to_string()];
        assert_eq!(visible_lane_indices(&names, &hay, Some("老陈"), ""), vec![1]);
        assert_eq!(visible_lane_indices(&names, &hay, None, "登塔"), vec![0]);
        assert_eq!(visible_lane_indices(&names, &hay, None, "").len(), 3);
        assert!(visible_lane_indices(&names, &hay, None, "不存在").is_empty());
    }
}
