//! v2.0.0 logic layer (docs/V2.0.0-工程指导.md stages 0-5).
//!
//! Pure, testable mechanisms behind the V2 convergence:
//! one default appearance (day study) + night + high contrast
//! with legacy migration, material/semantic/density/motion/
//! typography tokens, view-position memory, empty states,
//! unified feedback, inspector context card, progressive
//! hints, SmartType-style completion, graph keyboard/double
//! click/large-graph folding, freeform drag, beat viewport,
//! compile-preview annotation, English term morphology and
//! background-job state. No project data lives here; persisted
//! preferences go to layout.json only.

use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------- appearance

/// V2 appearance: exactly three. The modern theme (v1.0
/// Auto/Dark/Light safety valve) and Moonlit Poetry retire;
/// `migrate_appearance` maps every legacy combination onto
/// one of these without dropping paper/lamp/sound/fold data
/// (those live in their own layout.json fields, untouched).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Appearance {
    DayStudy,
    NightStudy,
    HighContrast,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [
        Appearance::DayStudy,
        Appearance::NightStudy,
        Appearance::HighContrast,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Appearance::DayStudy => "day-study",
            Appearance::NightStudy => "night-study",
            Appearance::HighContrast => "high-contrast",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Appearance::DayStudy => "日间书房",
            Appearance::NightStudy => "夜间书房",
            Appearance::HighContrast => "高对比",
        }
    }
    pub fn from_id(s: &str) -> Option<Appearance> {
        match s {
            "day-study" => Some(Appearance::DayStudy),
            "night-study" => Some(Appearance::NightStudy),
            "high-contrast" => Some(Appearance::HighContrast),
            _ => None,
        }
    }
    pub fn next(self) -> Appearance {
        match self {
            Appearance::DayStudy => Appearance::NightStudy,
            Appearance::NightStudy => Appearance::HighContrast,
            Appearance::HighContrast => Appearance::DayStudy,
        }
    }
    /// Legacy layout.json `theme` value written alongside, so a
    /// downgrade to v1.3 still opens with a sane appearance.
    pub fn legacy_theme(self) -> &'static str {
        match self {
            Appearance::DayStudy => "light",
            Appearance::NightStudy | Appearance::HighContrast => "dark",
        }
    }
    /// Paper/lamp/sound bundle applied when the user picks the
    /// preset (preset-first; sliders stay in Studio advanced).
    pub fn bundle(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Appearance::DayStudy => ("onionskin", "focus", "mechanical"),
            Appearance::NightStudy => ("night", "desk", "night-study"),
            Appearance::HighContrast => ("onionskin", "focus", "soft"),
        }
    }
}

/// Map a legacy configuration onto a V2 appearance.
/// `legacy_theme`: layout.json theme (auto/dark/light);
/// `system_dark`: OS appearance for auto; `nocturne_enabled`:
/// false meant the modern safety valve; `desk_theme`: the
/// Nocturne theme id; `high_contrast`: a11y flag (wins).
pub fn migrate_appearance(
    saved: &str,
    legacy_theme: &str,
    system_dark: bool,
    nocturne_enabled: bool,
    desk_theme: &str,
    high_contrast: bool,
) -> Appearance {
    if let Some(a) = Appearance::from_id(saved) {
        return a;
    }
    if high_contrast {
        return Appearance::HighContrast;
    }
    if !nocturne_enabled {
        // Modern theme retires: light/auto-light -> day,
        // dark/auto-dark -> night.
        return match legacy_theme {
            "light" => Appearance::DayStudy,
            "dark" => Appearance::NightStudy,
            _ if system_dark => Appearance::NightStudy,
            _ => Appearance::DayStudy,
        };
    }
    match desk_theme {
        "midnight-study" | "moonlit-poetry" => Appearance::NightStudy,
        _ => Appearance::DayStudy, // paper-ink is the default lineage
    }
}

/// Material division, written down once: paper = content,
/// wood = containers, matte metal = structure, ink = text.
/// Semantic colours are the same four everywhere.
#[derive(Clone, Copy, Debug)]
pub struct MaterialTokens {
    pub paper: u32,
    pub wood: u32,
    pub metal: u32,
    pub ink: u32,
    pub confirm: u32,
    pub pending: u32,
    pub conflict: u32,
    pub ai: u32,
}

pub fn material_tokens(a: Appearance) -> MaterialTokens {
    match a {
        Appearance::DayStudy => MaterialTokens {
            paper: 0xfbf6e9, wood: 0xd9c9a8, metal: 0xa98f68, ink: 0x2b2118,
            confirm: 0x27602e, pending: 0x7a5200, conflict: 0x9c2d20, ai: 0x5b4bb0,
        },
        Appearance::NightStudy => MaterialTokens {
            paper: 0xf2ead8, wood: 0x241710, metal: 0x8e7448, ink: 0x2b2118,
            confirm: 0x8fce9b, pending: 0xe8b06a, conflict: 0xef9a8a, ai: 0xa894e8,
        },
        Appearance::HighContrast => MaterialTokens {
            paper: 0xffffff, wood: 0x111111, metal: 0x8a8a8a, ink: 0x000000,
            confirm: 0x7ee2a8, pending: 0xffc46b, conflict: 0xff8a80, ai: 0xbdb2ff,
        },
    }
}

/// Day-study chrome palette (raw hex, mirrors theme::Tokens).
pub struct DayPalette {
    pub bg_app: u32, pub bg_sidebar: u32, pub bg_panel: u32,
    pub bg_card: u32, pub bg_hover: u32, pub border: u32,
    pub text_primary: u32, pub text_secondary: u32,
    pub text_muted: u32, pub accent: u32, pub green: u32,
    pub amber: u32, pub red: u32, pub blue: u32, pub gray: u32,
}

pub const DAY_PALETTE: DayPalette = DayPalette {
    // v3.0.0 modern material: container (wood) deeper and less
    // saturated, paper brighter, accent deepened so every pair
    // still audits >= 4.5:1 (see day_audit_pairs).
    bg_app: 0xe8dfca, bg_sidebar: 0xd9c9a8, bg_panel: 0xf6efdd,
    bg_card: 0xfbf6e9, bg_hover: 0xeaddc2, border: 0xa98f68,
    text_primary: 0x2b2118, text_secondary: 0x4d3d2c,
    text_muted: 0x5d4b36, accent: 0x6e4b0e, green: 0x27602e,
    amber: 0x7a5200, red: 0x9c2d20, blue: 0x2f5d8a, gray: 0x5d4b36,
};

pub fn day_audit_pairs() -> Vec<(&'static str, u32, u32)> {
    let p = &DAY_PALETTE;
    vec![
        ("primary on app", p.text_primary, p.bg_app),
        ("primary on panel", p.text_primary, p.bg_panel),
        ("primary on card", p.text_primary, p.bg_card),
        ("secondary on app", p.text_secondary, p.bg_app),
        ("secondary on card", p.text_secondary, p.bg_card),
        ("muted on app", p.text_muted, p.bg_app),
        ("muted on sidebar", p.text_muted, p.bg_sidebar),
        ("muted on card", p.text_muted, p.bg_card),
        ("accent on app", p.accent, p.bg_app),
        ("accent on sidebar", p.accent, p.bg_sidebar),
        ("accent on card", p.accent, p.bg_card),
        ("confirm on card", p.green, p.bg_card),
        ("pending on card", p.amber, p.bg_card),
        ("conflict on card", p.red, p.bg_card),
        ("ai on card", 0x5b4bb0, p.bg_card),
        ("button label on accent", p.bg_app, p.accent),
    ]
}

// ---------------------------------------------------------- density / motion / type

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Density {
    Comfort,
    Standard,
    Compact,
}

impl Density {
    pub fn from_id(s: &str) -> Density {
        match s {
            "standard" => Density::Standard,
            "compact" => Density::Compact,
            _ => Density::Comfort,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Density::Comfort => "comfort",
            Density::Standard => "standard",
            Density::Compact => "compact",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Density::Comfort => "舒适",
            Density::Standard => "标准",
            Density::Compact => "紧凑",
        }
    }
    pub fn next(self) -> Density {
        match self {
            Density::Comfort => Density::Standard,
            Density::Standard => Density::Compact,
            Density::Compact => Density::Comfort,
        }
    }
    /// (card padding, card gap, button vertical padding, row height)
    /// v3.0.0: comfort default, click target >= 32px; type size
    /// is density-linked via v3::density_font_factor, manuscript
    /// body size never changes with density.
    pub fn metrics(self) -> (f32, f32, f32, f32) {
        match self {
            Density::Comfort => (14.0, 10.0, 7.0, 36.0),
            Density::Standard => (12.0, 8.0, 6.0, 32.0),
            Density::Compact => (10.0, 6.0, 5.0, 28.0),
        }
    }
}

/// Motion durations (ms): micro <=120, panel 180-240,
/// ceremony <=400. Reduced-motion tiers clamp via nocturne.
pub mod motion {
    pub const MICRO_MS: u32 = 110;
    pub const PANEL_MS: u32 = 210;
    pub const CEREMONY_MS: u32 = 380;
    pub fn within_budget(ms: u32, kind: &str) -> bool {
        match kind {
            "micro" => ms <= 120,
            "panel" => (180..=240).contains(&ms),
            "ceremony" => ms <= 400,
            _ => false,
        }
    }
}

/// Typography scale: body / title / meta / annotation.
pub mod typography {
    // v3.0.0 values mirror v3::type_scale.
    pub const BODY_PX: f32 = 17.0;
    pub const BODY_LINE_H: f32 = 1.8;
    pub const TITLE_PX: f32 = 20.0;
    pub const META_PX: f32 = 12.0;
    pub const ANNOTATION_PX: f32 = 13.5;
    pub const ANNOTATION_LINE_H: f32 = 1.6;
}

// ---------------------------------------------------------- view memory

/// Position memory across view switches (Scrivener mechanism):
/// selected scene plus per-view scroll offset and expanded set.
/// Persisted in layout.json; switching views never clears it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ViewMemory {
    #[serde(default)]
    pub selected_chapter: String,
    #[serde(default)]
    pub selected_scene: String,
    #[serde(default)]
    pub scroll: HashMap<String, f32>,
    #[serde(default)]
    pub expanded: HashMap<String, Vec<String>>,
}

impl ViewMemory {
    pub fn remember_selection(&mut self, chapter: &str, scene: &str) {
        self.selected_chapter = chapter.to_string();
        self.selected_scene = scene.to_string();
    }
    pub fn remember_scroll(&mut self, view: &str, offset: f32) {
        if offset.is_finite() && offset >= 0.0 {
            self.scroll.insert(view.to_string(), offset);
        }
    }
    pub fn scroll_for(&self, view: &str) -> f32 {
        self.scroll.get(view).copied().unwrap_or(0.0)
    }
    pub fn remember_expanded(&mut self, view: &str, ids: Vec<String>) {
        self.expanded.insert(view.to_string(), ids);
    }
    pub fn expanded_for(&self, view: &str) -> &[String] {
        self.expanded.get(view).map(|v| v.as_slice()).unwrap_or(&[])
    }
    /// Drop memory for views/scenes that no longer exist so
    /// stale state cannot resurrect a deleted selection.
    pub fn sanitize(&mut self, live_views: &[&str], scene_exists: bool) {
        self.scroll.retain(|k, _| live_views.contains(&k.as_str()));
        self.expanded.retain(|k, _| live_views.contains(&k.as_str()));
        if !scene_exists {
            self.selected_chapter.clear();
            self.selected_scene.clear();
        }
    }
}

// ---------------------------------------------------------- empty states

#[derive(Clone, Copy, Debug)]
pub struct EmptyState {
    pub key: &'static str,
    /// One human sentence, no internal terms or paths.
    pub message: &'static str,
    /// The single next action.
    pub action: &'static str,
}

pub const EMPTY_STATES: &[EmptyState] = &[
    EmptyState { key: "no-project", message: "还没有项目，先建一个，故事就从这里开始。", action: "新建项目" },
    EmptyState { key: "empty-chapter", message: "这一章还是空的，写下第一个场景吧。", action: "新建场景" },
    EmptyState { key: "no-characters", message: "还没有人物，给主角建一张卡。", action: "新建人物" },
    EmptyState { key: "no-world", message: "世界观还是空的，先记一个地点或规则。", action: "新建条目" },
    EmptyState { key: "no-check-issues", message: "没有发现问题，这一稿很干净。", action: "再检查一次" },
    EmptyState { key: "no-ai", message: "AI 还没连接，不连也能照常写作。", action: "连接本地模型" },
    EmptyState { key: "no-search", message: "没有找到匹配的内容，换个词试试。", action: "清空搜索" },
    EmptyState { key: "empty-timeline", message: "时间线还是空的，先记下第一个事件。", action: "新建事件" },
    EmptyState { key: "no-scenes", message: "还没有场景，先建一个开始写。", action: "新建场景" },
    EmptyState { key: "no-beats", message: "节拍板还是空的，先放第一个节拍。", action: "新建节拍" },
];

pub fn empty_state(key: &str) -> Option<&'static EmptyState> {
    EMPTY_STATES.iter().find(|e| e.key == key)
}

// ---------------------------------------------------------- feedback

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedbackKind {
    Success,
    Info,
    Warning,
    Error,
}

impl FeedbackKind {
    pub fn label(self) -> &'static str {
        match self {
            FeedbackKind::Success => "完成",
            FeedbackKind::Info => "提示",
            FeedbackKind::Warning => "注意",
            FeedbackKind::Error => "失败",
        }
    }
}

/// Classify a status message into the unified feedback language.
pub fn classify_feedback(msg: &str) -> FeedbackKind {
    let m = msg;
    if m.contains("失败") || m.contains("错误") || m.contains("无法")
        || m.contains("Save failed") || m.contains("被拒")
    {
        FeedbackKind::Error
    } else if m.contains("只读") || m.contains("提醒") || m.contains("冲突")
        || m.contains("未保存") || m.contains("注意") || m.contains("过期")
    {
        FeedbackKind::Warning
    } else if m.contains("已保存") || m.contains("已导出") || m.contains("完成")
        || m.contains("已打开") || m.contains("已恢复") || m.contains("已提交")
        || m.contains("Saved")
    {
        FeedbackKind::Success
    } else {
        FeedbackKind::Info
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub kind: FeedbackKind,
    pub message: String,
    pub pushed_at: i64,
    pub ttl_secs: i64,
}

/// Bounded toast queue: newest last, expired dropped, cap 3 so
/// ceremony feedback never buries the page.
#[derive(Clone, Debug, Default)]
pub struct ToastQueue {
    pub items: Vec<Toast>,
}

impl ToastQueue {
    pub fn push(&mut self, kind: FeedbackKind, message: impl Into<String>, now: i64) {
        self.items.push(Toast {
            kind,
            message: message.into(),
            pushed_at: now,
            ttl_secs: if kind == FeedbackKind::Error { 12 } else { 6 },
        });
        while self.items.len() > 3 {
            self.items.remove(0);
        }
    }
    pub fn visible(&self, now: i64) -> Vec<&Toast> {
        self.items
            .iter()
            .filter(|t| now - t.pushed_at < t.ttl_secs)
            .collect()
    }
    pub fn prune(&mut self, now: i64) {
        self.items.retain(|t| now - t.pushed_at < t.ttl_secs);
    }
}

// ---------------------------------------------------------- inspector context

#[derive(Clone, Debug, Default)]
pub struct SceneContext {
    pub pov: String,
    pub location: String,
    pub conflict: String,
    pub referenced_characters: Vec<String>,
    pub foreshadow: Vec<String>,
    pub annotation_count: usize,
    pub word_count: usize,
    pub target_words: i64,
}

/// Lines for the inspector context card (Scrite mechanism:
/// everything about the current scene on one card). Empty
/// fields are omitted, never shown as blank rows.
pub fn context_card_lines(ctx: &SceneContext) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if !ctx.pov.trim().is_empty() {
        out.push(("视角".into(), ctx.pov.clone()));
    }
    if !ctx.location.trim().is_empty() {
        out.push(("地点".into(), ctx.location.clone()));
    }
    if !ctx.conflict.trim().is_empty() {
        out.push(("冲突".into(), ctx.conflict.clone()));
    }
    if !ctx.referenced_characters.is_empty() {
        out.push(("出场人物".into(), ctx.referenced_characters.join("、")));
    }
    if !ctx.foreshadow.is_empty() {
        out.push(("伏笔".into(), ctx.foreshadow.join("、")));
    }
    if ctx.annotation_count > 0 {
        out.push(("批注".into(), format!("{} 条", ctx.annotation_count)));
    }
    if ctx.target_words > 0 {
        out.push((
            "进度".into(),
            format!("{} / {} 字", ctx.word_count, ctx.target_words),
        ));
    } else if ctx.word_count > 0 {
        out.push(("字数".into(), format!("{} 字", ctx.word_count)));
    }
    out
}

/// Ulysses-style goal progress, clamped for display.
pub fn goal_fraction(words: usize, target: i64) -> Option<f32> {
    if target <= 0 {
        None
    } else {
        Some((words as f32 / target as f32).clamp(0.0, 1.0))
    }
}

// ---------------------------------------------------------- progressive hints

#[derive(Clone, Copy, Debug, Default)]
pub struct Milestones {
    pub chapters: usize,
    pub scenes: usize,
    pub words: usize,
    pub exported_once: bool,
    pub restructured_once: bool,
    pub has_snapshot: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Hint {
    pub key: &'static str,
    pub text: &'static str,
}

/// The next hint the user has reached but not dismissed.
/// Hints appear when the work reaches that step, not upfront.
pub fn next_hint(m: &Milestones, dismissed: &HashSet<String>) -> Option<Hint> {
    let candidates = [
        (m.chapters >= 3 && !m.has_snapshot, Hint {
            key: "snapshot-at-ch3",
            text: "写到第 3 章了：给场景拍个快照，改坏了能回退。",
        }),
        (m.scenes >= 5 && !m.restructured_once, Hint {
            key: "restructure-at-5",
            text: "场景多了：结构重组可以先预览影响再批量移动。",
        }),
        (m.words >= 10_000 && !m.exported_once, Hint {
            key: "compile-at-10k",
            text: "过万字了：Compile 预设可以一键出投稿版/打印版。",
        }),
    ];
    candidates
        .into_iter()
        .find(|(reached, h)| *reached && !dismissed.contains(h.key))
        .map(|(_, h)| h)
}

// ---------------------------------------------------------- SmartType

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    /// Full candidate (character / location name).
    pub full: String,
    /// Suffix to append after what the user already typed.
    pub suffix: String,
    pub kind: &'static str, // 人物 / 地点
}

/// The trailing word fragment being typed: last run of
/// alphanumeric/CJK chars at the end of `text`. Returns None
/// when the text ends with punctuation/space (nothing to
/// complete) so the bar never nags after a finished word.
pub fn trailing_fragment(text: &str) -> Option<String> {
    let frag: String = text
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if frag.is_empty() {
        None
    } else {
        Some(frag)
    }
}

/// SmartType-style candidates: names (and aliases) that start
/// with the fragment but are longer than it. Exact full-name
/// matches are not offered (already typed). Case-insensitive
/// for Latin; CJK prefix match. Capped, characters first.
pub fn smart_completions(
    fragment: &str,
    characters: &[(String, Vec<String>)],
    locations: &[String],
) -> Vec<Completion> {
    let frag = fragment.trim();
    if frag.is_empty() {
        return Vec::new();
    }
    let frag_l = frag.to_lowercase();
    let mut out: Vec<Completion> = Vec::new();
    let mut consider = |name: &str, kind: &'static str, out: &mut Vec<Completion>| {
        let name = name.trim();
        if name.chars().count() < 2
            || out.iter().any(|c: &Completion| c.full == name)
        {
            return;
        }
        // CJK prose has no spaces: the fragment may be a whole
        // clause ending with the first char(s) of the name
        // (他走进雾 -> 雾港灯塔). Match the longest name prefix
        // that the fragment ends with, shorter than the name.
        let name_l = name.to_lowercase();
        if frag_l.ends_with(&name_l) {
            return; // full name already typed
        }
        let name_chars: Vec<char> = name.chars().collect();
        let mut matched = 0usize;
        for k in 1..name_chars.len() {
            let prefix: String = name_l.chars().take(k).collect();
            if frag_l.ends_with(&prefix) {
                matched = k;
            }
        }
        // A one-char Latin match is too noisy; CJK one char is
        // a real name start.
        if matched == 1 && frag_l.chars().last().is_some_and(|c| c.is_ascii()) {
            matched = 0;
        }
        if matched > 0 {
            let suffix: String = name_chars[matched..].iter().collect();
            if !suffix.is_empty() {
                out.push(Completion { full: name.to_string(), suffix, kind });
            }
        }
    };
    for (name, aliases) in characters {
        consider(name, "人物", &mut out);
        for a in aliases {
            consider(a, "人物", &mut out);
        }
    }
    for loc in locations {
        consider(loc, "地点", &mut out);
    }
    out.truncate(6);
    out
}

// ---------------------------------------------------------- graph keyboard etc.

/// Cycle selection through node ids (Tab / Shift+Tab).
pub fn cycle_selection(ids: &[String], current: Option<&str>, forward: bool) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let pos = current.and_then(|c| ids.iter().position(|i| i == c));
    let next = match pos {
        None => 0,
        Some(i) if forward => (i + 1) % ids.len(),
        Some(0) => ids.len() - 1,
        Some(i) => i - 1,
    };
    Some(ids[next].clone())
}

/// Alt+arrow nudge vector (world units); shift = coarse.
pub fn nudge_vector(key: &str, coarse: bool) -> Option<(f32, f32)> {
    let step = if coarse { 40.0 } else { 8.0 };
    match key {
        "left" => Some((-step, 0.0)),
        "right" => Some((step, 0.0)),
        "up" => Some((0.0, -step)),
        "down" => Some((0.0, step)),
        _ => None,
    }
}

/// Double-click detection: same node, within 400ms and 6px.
pub fn is_double_click(
    prev: Option<(&str, i64, f32, f32)>,
    id: &str,
    now_ms: i64,
    x: f32,
    y: f32,
) -> bool {
    match prev {
        Some((pid, t, px, py)) => {
            pid == id
                && now_ms - t <= 400
                && (x - px).abs() <= 6.0
                && (y - py).abs() <= 6.0
        }
        None => false,
    }
}

pub const LARGE_GRAPH_THRESHOLD: usize = 30;

/// Groups worth auto-folding on a large graph: groups with at
/// least 3 nodes, largest first. Empty when graph is small.
pub fn large_graph_fold_groups(
    total: usize,
    groups: &[(String, usize)],
) -> Vec<String> {
    if total <= LARGE_GRAPH_THRESHOLD {
        return Vec::new();
    }
    let mut big: Vec<&(String, usize)> =
        groups.iter().filter(|(_, n)| *n >= 3).collect();
    big.sort_by(|a, b| b.1.cmp(&a.1));
    big.into_iter().map(|(g, _)| g.clone()).collect()
}

// ---------------------------------------------------------- freeform / beat

/// Pixel drag state for a freeform card (1:1 follow, staged
/// until commit; positions clamp to the board's origin).
#[derive(Clone, Debug)]
pub struct CardDrag {
    pub id: String,
    pub start_mouse: (f32, f32),
    pub orig_pos: (f32, f32),
    pub moved: bool,
}

impl CardDrag {
    pub fn new(id: String, mouse: (f32, f32), orig_pos: (f32, f32)) -> Self {
        Self { id, start_mouse: mouse, orig_pos, moved: false }
    }
    pub fn update(&mut self, mouse: (f32, f32)) -> (f32, f32) {
        let dx = mouse.0 - self.start_mouse.0;
        let dy = mouse.1 - self.start_mouse.1;
        if dx.abs() > 2.0 || dy.abs() > 2.0 {
            self.moved = true;
        }
        (
            (self.orig_pos.0 + dx).max(0.0),
            (self.orig_pos.1 + dy).max(0.0),
        )
    }
}

/// Beat canvas viewport: pan + zoom 50%-200%, world<->screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasViewport {
    pub pan: (f32, f32),
    pub zoom: f32,
}

impl Default for CanvasViewport {
    fn default() -> Self {
        Self { pan: (0.0, 0.0), zoom: 1.0 }
    }
}

impl CanvasViewport {
    pub fn world_to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.zoom + self.pan.0, y * self.zoom + self.pan.1)
    }
    pub fn screen_delta_to_world(&self, dx: f32, dy: f32) -> (f32, f32) {
        (dx / self.zoom, dy / self.zoom)
    }
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan.0 += dx;
        self.pan.1 += dy;
    }
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.5, 2.0);
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn zoom_percent(&self) -> i32 {
        (self.zoom * 100.0).round() as i32
    }
}

// ---------------------------------------------------------- compile preview

/// Honest annotation lines for the compile preview: what the
/// structural preview does and does not promise per format.
pub fn compile_preview_notes(
    format: &str,
    chapters: usize,
    words: usize,
    toc: bool,
    header_footer: bool,
) -> Vec<String> {
    let est_pages = (words as f32 / 900.0).ceil().max(1.0) as usize;
    let mut out = vec![
        format!("结构示意（非像素级成品）：{chapters} 章 · 约 {words} 字 · 预计约 {est_pages} 页（估算）"),
    ];
    match format {
        "docx" => out.push(
            "DOCX：页眉随章名（STYLEREF 域）；目录含 PAGEREF 域，Word/LibreOffice 更新域后显示真页码。".into()),
        "odt" => out.push(
            "ODT：页眉引当前章名（chapter 域）；目录页码由阅读器更新域后生成。".into()),
        "pdf" => out.push("PDF：页眉/目录页码为真分页计算，所见接近成品。".into()),
        "epub" => out.push("EPUB：重排版式，页码由阅读器决定；目录为导航目录。".into()),
        _ => out.push("纯文本/Markdown：无页眉与页码，结构即成品。".into()),
    }
    if toc {
        out.push("目录：已开启（静态条目始终可读，不依赖更新域）。".into());
    }
    if header_footer {
        out.push("页眉页脚：已开启。".into());
    }
    out
}

// ---------------------------------------------------------- term morphology

/// English word-form variants of a term's head word, so
/// "lighthouse" matches "lighthouses" and "anchor" matches
/// "anchored/anchoring" without false-flagging. Conservative
/// suffix rules only; the full phrase must still match with
/// only its last word inflected.
pub fn english_variants(term: &str) -> Vec<String> {
    let term = term.trim().to_lowercase();
    if term.is_empty() {
        return Vec::new();
    }
    let (head, last) = match term.rsplit_once(' ') {
        Some((h, l)) => (format!("{h} "), l.to_string()),
        None => (String::new(), term.clone()),
    };
    let mut forms = vec![last.clone()];
    let w = &last;
    if w.ends_with('y') && w.len() > 2 && !"aeiou".contains(&w[w.len() - 2..w.len() - 1]) {
        forms.push(format!("{}ies", &w[..w.len() - 1]));
        forms.push(format!("{}ied", &w[..w.len() - 1]));
    }
    if w.ends_with('e') {
        forms.push(format!("{}d", w));
        forms.push(format!("{}ing", &w[..w.len() - 1]));
        forms.push(format!("{w}s"));
    } else {
        forms.push(format!("{w}s"));
        forms.push(format!("{w}es"));
        forms.push(format!("{w}ed"));
        forms.push(format!("{w}ing"));
    }
    forms.push(format!("{w}'s"));
    forms.push(format!("{w}s'"));
    forms.sort();
    forms.dedup();
    forms.into_iter().map(|f| format!("{head}{f}")).collect()
}

/// Does `haystack` (lowercased by caller or here) contain the
/// term in any accepted word form, on word boundaries?
pub fn term_present(haystack: &str, term_en: &str) -> bool {
    let hay = haystack.to_lowercase();
    for variant in english_variants(term_en) {
        let mut start = 0;
        while let Some(pos) = hay[start..].find(&variant) {
            let i = start + pos;
            let before_ok = i == 0
                || !hay[..i].chars().last().is_some_and(|c| c.is_alphanumeric());
            let after = i + variant.len();
            let after_ok = after >= hay.len()
                || !hay[after..].chars().next().is_some_and(|c| c.is_alphanumeric());
            if before_ok && after_ok {
                return true;
            }
            start = i + variant.len().max(1);
        }
    }
    false
}

// ---------------------------------------------------------- background jobs

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobPhase {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct JobState {
    pub label: String,
    pub phase: JobPhase,
    pub done: usize,
    pub total: usize,
    pub message: String,
}

impl JobState {
    pub fn new(label: impl Into<String>, total: usize) -> Self {
        Self {
            label: label.into(),
            phase: JobPhase::Queued,
            done: 0,
            total,
            message: String::new(),
        }
    }
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            if self.phase == JobPhase::Done { 1.0 } else { 0.0 }
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
    pub fn is_active(&self) -> bool {
        matches!(self.phase, JobPhase::Queued | JobPhase::Running)
    }
    pub fn status_line(&self) -> String {
        match self.phase {
            JobPhase::Queued => format!("{}：排队中", self.label),
            JobPhase::Running => format!(
                "{}：运行中 {}/{}（{:.0}%）",
                self.label, self.done, self.total, self.fraction() * 100.0
            ),
            JobPhase::Done => format!("{}：完成 {}", self.label, self.message),
            JobPhase::Failed => format!("{}：失败 {}", self.label, self.message),
            JobPhase::Cancelled => format!("{}：已取消", self.label),
        }
    }
}

// ---------------------------------------------------------- editor probe

/// Stage-3 editor probe conclusion, recorded as data so docs
/// and UI say the same thing. Conservative route: keep the
/// Textarea, enhance indicators; replacing the kernel waits
/// for real-device IME evidence and a user decision.
pub const EDITOR_PROBE: &[(&str, &str)] = &[
    ("逐字墨效", "指示级：字头+墨滴，Textarea 不暴露逐字绘制"),
    ("真光标", "指示级：内部光标不可替换，旁置墨滴/竖线指示"),
    ("当前行变暗", "呈现级：纸面聚焦呈现，非逐行变暗"),
    ("纸夹滚动条", "指示级：Textarea 滚动不暴露，拖动定位不可靠"),
    ("IME 组合态", "逻辑层近似：组合态不可观测，待 fcitx5 真机"),
    ("路线", "保留 Textarea + 指示增强 + SmartType 补全；换内核待真机后拍板"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_migration_covers_legacy() {
        // saved v2 id wins
        assert_eq!(migrate_appearance("night-study", "light", false, true, "paper-ink", false),
                   Appearance::NightStudy);
        // high contrast wins over legacy
        assert_eq!(migrate_appearance("", "light", false, true, "paper-ink", true),
                   Appearance::HighContrast);
        // modern retired
        assert_eq!(migrate_appearance("", "light", true, false, "paper-ink", false),
                   Appearance::DayStudy);
        assert_eq!(migrate_appearance("", "dark", false, false, "paper-ink", false),
                   Appearance::NightStudy);
        assert_eq!(migrate_appearance("", "auto", true, false, "paper-ink", false),
                   Appearance::NightStudy);
        assert_eq!(migrate_appearance("", "auto", false, false, "paper-ink", false),
                   Appearance::DayStudy);
        // desk themes
        assert_eq!(migrate_appearance("", "auto", true, true, "paper-ink", false),
                   Appearance::DayStudy);
        assert_eq!(migrate_appearance("", "auto", false, true, "midnight-study", false),
                   Appearance::NightStudy);
        assert_eq!(migrate_appearance("", "auto", false, true, "moonlit-poetry", false),
                   Appearance::NightStudy);
        // unknown garbage -> day default, never panics
        assert_eq!(migrate_appearance("junk", "junk", false, true, "junk", false),
                   Appearance::DayStudy);
    }

    #[test]
    fn day_palette_contrast_passes() {
        for (label, fg, bg) in day_audit_pairs() {
            let r = crate::a11y::contrast_ratio(fg, bg);
            assert!(r >= 4.5, "{label}: {r:.2} < 4.5");
        }
        // body ink on paper keeps the 7:1 floor
        let m = material_tokens(Appearance::DayStudy);
        assert!(crate::a11y::contrast_ratio(m.ink, m.paper) >= 7.0);
    }

    #[test]
    fn density_and_motion_tokens() {
        assert_eq!(Density::from_id("junk"), Density::Comfort);
        assert!(Density::Compact.metrics().0 < Density::Comfort.metrics().0);
        assert!(motion::within_budget(motion::MICRO_MS, "micro"));
        assert!(motion::within_budget(motion::PANEL_MS, "panel"));
        assert!(motion::within_budget(motion::CEREMONY_MS, "ceremony"));
        assert!(!motion::within_budget(500, "micro"));
    }

    #[test]
    fn view_memory_roundtrip_and_sanitize() {
        let mut v = ViewMemory::default();
        v.remember_selection("ch1", "sc1");
        v.remember_scroll("manuscript", 420.0);
        v.remember_scroll("plot", -5.0); // invalid ignored
        v.remember_expanded("plot", vec!["ch1".into()]);
        assert_eq!(v.scroll_for("manuscript"), 420.0);
        assert_eq!(v.scroll_for("plot"), 0.0);
        assert_eq!(v.expanded_for("plot"), ["ch1".to_string()].as_slice());
        v.sanitize(&["manuscript"], false);
        assert_eq!(v.scroll_for("manuscript"), 420.0);
        assert!(v.selected_scene.is_empty());
    }

    #[test]
    fn empty_states_are_human() {
        for e in EMPTY_STATES {
            assert!(!e.message.is_empty() && !e.action.is_empty());
            assert!(!e.message.contains('/') && !e.message.contains("layout"));
        }
        assert!(empty_state("no-project").is_some());
        assert!(empty_state("junk").is_none());
    }

    #[test]
    fn feedback_classify_and_toast_queue() {
        assert_eq!(classify_feedback("已导出 DOCX"), FeedbackKind::Success);
        assert_eq!(classify_feedback("导出失败: 磁盘满"), FeedbackKind::Error);
        assert_eq!(classify_feedback("只读打开"), FeedbackKind::Warning);
        assert_eq!(classify_feedback("工作区预设：writing"), FeedbackKind::Info);
        let mut q = ToastQueue::default();
        for i in 0..5 {
            q.push(FeedbackKind::Info, format!("m{i}"), 100);
        }
        assert_eq!(q.items.len(), 3);
        assert_eq!(q.visible(101).len(), 3);
        assert_eq!(q.visible(200).len(), 0);
        q.prune(200);
        assert!(q.items.is_empty());
    }

    #[test]
    fn context_card_omits_empty() {
        let ctx = SceneContext {
            pov: "林晚舟".into(), location: "雾港".into(),
            referenced_characters: vec!["林晚舟".into(), "沈遥".into()],
            annotation_count: 2, word_count: 800, target_words: 1000,
            ..Default::default()
        };
        let lines = context_card_lines(&ctx);
        assert!(lines.iter().any(|(k, v)| k == "视角" && v == "林晚舟"));
        assert!(lines.iter().any(|(k, _)| k == "进度"));
        assert!(!lines.iter().any(|(k, _)| k == "冲突"));
        assert_eq!(goal_fraction(1500, 1000), Some(1.0));
        assert_eq!(goal_fraction(10, 0), None);
    }

    #[test]
    fn progressive_hints_gate_and_dismiss() {
        let m = Milestones { chapters: 3, ..Default::default() };
        let none = HashSet::new();
        assert_eq!(next_hint(&m, &none).unwrap().key, "snapshot-at-ch3");
        let mut dismissed = HashSet::new();
        dismissed.insert("snapshot-at-ch3".to_string());
        assert!(next_hint(&m, &dismissed).is_none());
        let m2 = Milestones { chapters: 1, scenes: 2, words: 100, ..Default::default() };
        assert!(next_hint(&m2, &none).is_none());
    }

    #[test]
    fn smarttype_completions() {
        let chars = vec![
            ("林晚舟".to_string(), vec!["晚舟".to_string()]),
            ("沈遥".to_string(), vec![]),
        ];
        let locs = vec!["雾港灯塔".to_string()];
        let c = smart_completions("林", &chars, &locs);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].suffix, "晚舟");
        assert_eq!(c[0].kind, "人物");
        // exact name already typed: no nagging
        assert!(smart_completions("林晚舟", &chars, &locs).is_empty());
        assert_eq!(smart_completions("雾港", &chars, &locs)[0].kind, "地点");
        assert!(smart_completions("", &chars, &locs).is_empty());
        assert_eq!(trailing_fragment("他走进雾").as_deref(), Some("他走进雾"));
        // CJK clause ending in a name prefix still completes
        let c2 = smart_completions("他走进雾", &chars, &locs);
        assert_eq!(c2.len(), 1);
        assert_eq!(c2[0].suffix, "港灯塔");
        assert_eq!(trailing_fragment("他走了。"), None);
        assert_eq!(trailing_fragment(""), None);
    }

    #[test]
    fn graph_keyboard_doubleclick_large() {
        let ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(cycle_selection(&ids, None, true).as_deref(), Some("a"));
        assert_eq!(cycle_selection(&ids, Some("c"), true).as_deref(), Some("a"));
        assert_eq!(cycle_selection(&ids, Some("a"), false).as_deref(), Some("c"));
        assert_eq!(nudge_vector("right", false), Some((8.0, 0.0)));
        assert_eq!(nudge_vector("x", false), None);
        assert!(is_double_click(Some(("a", 1000, 10.0, 10.0)), "a", 1300, 12.0, 11.0));
        assert!(!is_double_click(Some(("a", 1000, 10.0, 10.0)), "a", 2000, 10.0, 10.0));
        assert!(!is_double_click(Some(("a", 1000, 10.0, 10.0)), "b", 1100, 10.0, 10.0));
        let groups = vec![("主角团".to_string(), 12), ("路人".to_string(), 2)];
        assert!(large_graph_fold_groups(20, &groups).is_empty());
        assert_eq!(large_graph_fold_groups(40, &groups), vec!["主角团".to_string()]);
    }

    #[test]
    fn card_drag_and_canvas_viewport() {
        let mut d = CardDrag::new("s1".into(), (100.0, 100.0), (50.0, 60.0));
        assert_eq!(d.update((130.0, 90.0)), (80.0, 50.0));
        assert!(d.moved);
        assert_eq!(d.update((0.0, 0.0)), (0.0, 0.0)); // clamped
        let mut vp = CanvasViewport::default();
        vp.zoom_by(10.0);
        assert_eq!(vp.zoom, 2.0);
        vp.zoom_by(0.01);
        assert_eq!(vp.zoom, 0.5);
        vp.pan_by(10.0, 20.0);
        assert_eq!(vp.world_to_screen(100.0, 100.0), (60.0, 70.0));
        assert_eq!(vp.screen_delta_to_world(10.0, 10.0), (20.0, 20.0));
    }

    #[test]
    fn compile_notes_and_term_morphology() {
        let notes = compile_preview_notes("docx", 12, 90_000, true, true);
        assert!(notes[0].contains("非像素级"));
        assert!(notes.iter().any(|n| n.contains("PAGEREF")));
        assert!(term_present("The lighthouses blinked.", "lighthouse"));
        assert!(term_present("Fog Harbors at dawn", "Fog Harbor"));
        assert!(term_present("he anchored the boat", "anchor"));
        assert!(term_present("the harbor's bell", "harbor"));
        assert!(!term_present("a lighthousekeeper", "lighthouse"));
        assert!(!term_present("nothing here", "lighthouse"));
    }

    #[test]
    fn job_state_lines() {
        let mut j = JobState::new("检查", 10);
        assert!(j.is_active());
        j.phase = JobPhase::Running;
        j.done = 5;
        assert_eq!(j.fraction(), 0.5);
        assert!(j.status_line().contains("50%"));
        j.phase = JobPhase::Done;
        assert!(!j.is_active());
    }
}
