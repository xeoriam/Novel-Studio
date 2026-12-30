//! v3.1.0 command registry + context-menu / editing logic
//! (docs/V3.1.0-工程指导.md).
//!
//! One definition table feeds the context menus, the command
//! palette, the shortcut help and the selection toolbar, so a
//! command's label / shortcut hint / danger flag can never
//! drift between surfaces. Pure and testable: menu building,
//! menu geometry, keyboard navigation, in-scene find, auto
//! pairing, smart punctuation and text-drag offset maths all
//! live here; the UI layer only renders and executes.

use std::ops::Range;

// ---------------------------------------------------------- registry

/// One command definition. `shortcut` is the hint shown in
/// menus/palette ("" = none); configurable bindings still live
/// in layout.json and are resolved by the UI for global keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: &'static str,
    pub group: &'static str,
    pub danger: bool,
}

const fn c(
    id: &'static str,
    label: &'static str,
    shortcut: &'static str,
    group: &'static str,
) -> CommandSpec {
    CommandSpec { id, label, shortcut, group, danger: false }
}
const fn danger(id: &'static str, label: &'static str) -> CommandSpec {
    CommandSpec { id, label, shortcut: "", group: "danger", danger: true }
}

/// The registry. Order = palette display order within groups.
pub const COMMANDS: &[CommandSpec] = &[
    // Global (palette / shortcuts / toolbar share these).
    c("palette", "命令面板", "ctrl+k", "global"),
    c("search", "项目搜索 / 快速打开", "ctrl+p", "global"),
    c("find-in-scene", "当前场景查找", "ctrl+f", "global"),
    c("save", "保存快照", "ctrl+s", "global"),
    c("focus", "专注模式", "ctrl+shift+f", "global"),
    c("explorer", "显示/隐藏 Explorer", "ctrl+b", "global"),
    c("inspector", "显示/隐藏 Inspector", "ctrl+j", "global"),
    c("settings", "设置", "ctrl+,", "global"),
    c("help", "快捷键速查", "ctrl+/", "global"),
    c("goto-dashboard", "打开 Dashboard 书桌", "ctrl+1", "navigate"),
    c("goto-manuscript", "打开 Manuscript 正文", "ctrl+2", "navigate"),
    c("goto-characters", "打开 Characters 人物", "ctrl+3", "navigate"),
    c("goto-world", "打开 World 世界观", "ctrl+4", "navigate"),
    c("goto-plot", "打开 Plot 情节看板", "ctrl+5", "navigate"),
    c("goto-timeline", "打开 Timeline 时间线", "ctrl+6", "navigate"),
    c("goto-knowledge", "打开 Knowledge 知识库", "ctrl+7", "navigate"),
    c("goto-ai", "打开 AI Assistant", "ctrl+8", "navigate"),
    // Manuscript editing.
    c("edit-copy", "复制", "ctrl+c", "edit"),
    c("edit-cut", "剪切", "ctrl+x", "edit"),
    c("edit-paste", "粘贴", "ctrl+v", "edit"),
    c("edit-select-all", "全选", "ctrl+a", "edit"),
    c("ai-polish", "AI 润色（场景内）", "", "ai"),
    c("ai-expand", "AI 扩写（场景内）", "", "ai"),
    c("ai-consistency", "AI 查一致性（场景内）", "", "ai"),
    c("ai-continue", "AI 续写本段", "", "ai"),
    // v3.3.0 structure-scene AI (each page's own AI).
    c("ai-char-check", "AI 人物一致性检查", "", "ai"),
    c("ai-plot-check", "AI 情节逻辑检查", "", "ai"),
    c("ai-material-summary", "AI 素材摘要", "", "ai"),
    c("ai-world-check", "AI 设定冲突检查", "", "ai"),
    c("ai-timeline-check", "AI 时间线检查", "", "ai"),
    c("annotate", "加批注", "", "edit"),
    c("term-lookup", "查术语", "", "edit"),
    c("format-bold", "加粗 **", "", "format"),
    c("format-italic", "斜体 *", "", "format"),
    c("format-quote", "加「」", "", "format"),
    c("format-book", "加《》", "", "format"),
    // Object actions.
    c("obj-open", "打开", "", "object"),
    c("obj-rename", "重命名", "", "object"),
    c("obj-snapshot", "保存快照", "", "object"),
    c("obj-move-up", "上移", "", "object"),
    c("obj-move-down", "下移", "", "object"),
    c("obj-add-scene", "在本章新建场景", "", "object"),
    c("obj-open-first-scene", "打开本章首场景", "", "object"),
    c("obj-copy-title", "复制标题", "", "object"),
    c("obj-appearances", "出场统计", "", "object"),
    c("obj-cycle-status", "状态轮换", "", "object"),
    c("obj-new-character", "新建人物", "", "object"),
    c("obj-new-world", "新建设定", "", "object"),
    c("obj-new-event", "新建事件", "", "object"),
    c("obj-new-chapter", "新建章节", "", "object"),
    c("obj-new-research", "新建 Research 笔记", "", "object"),
    c("mat-open", "打开预览", "", "material"),
    c("mat-highlight", "高亮成卡", "", "material"),
    c("mat-insert-ref", "插入 @research 引用到当前场景", "", "material"),
    c("mat-compile-toggle", "加入/移出编译", "", "material"),
    c("tag-filter", "按此标签筛选", "", "material"),
    c("tag-clear", "清除标签/类型筛选", "", "material"),
    c("canvas-fit", "适应窗口", "", "canvas"),
    c("canvas-zoom-in", "放大", "", "canvas"),
    c("canvas-zoom-out", "缩小", "", "canvas"),
    c("tab-activate", "激活标签", "", "tab"),
    c("tab-pin", "固定/取消固定标签", "", "tab"),
    c("tab-close", "关闭标签", "", "tab"),
    c("tab-close-others", "关闭其他标签", "", "tab"),
    danger("obj-delete", "删除…"),
];

pub fn spec(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|s| s.id == id)
}

/// Global + navigation commands for the command palette,
/// filtered by a free-text query (label or id substring).
pub fn palette_commands(query: &str) -> Vec<&'static CommandSpec> {
    let q = query.trim().to_lowercase();
    COMMANDS
        .iter()
        .filter(|s| s.group == "global" || s.group == "navigate")
        .filter(|s| {
            q.is_empty()
                || s.label.to_lowercase().contains(&q)
                || s.id.contains(&q)
        })
        .collect()
}

// ---------------------------------------------------------- menus

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    ManuscriptSelection,
    Scene,
    Chapter,
    Character,
    WorldEntry,
    PlotCard,
    MaterialCard,
    TimelineEvent,
    Tag,
    ResearchItem,
    CanvasBlank,
    Tab,
}

impl ObjectKind {
    pub const ALL: [ObjectKind; 12] = [
        ObjectKind::ManuscriptSelection,
        ObjectKind::Scene,
        ObjectKind::Chapter,
        ObjectKind::Character,
        ObjectKind::WorldEntry,
        ObjectKind::PlotCard,
        ObjectKind::MaterialCard,
        ObjectKind::TimelineEvent,
        ObjectKind::Tag,
        ObjectKind::ResearchItem,
        ObjectKind::CanvasBlank,
        ObjectKind::Tab,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ObjectKind::ManuscriptSelection => "正文选区",
            ObjectKind::Scene => "场景",
            ObjectKind::Chapter => "章节",
            ObjectKind::Character => "人物卡",
            ObjectKind::WorldEntry => "世界观条目",
            ObjectKind::PlotCard => "情节卡",
            ObjectKind::MaterialCard => "素材卡",
            ObjectKind::TimelineEvent => "时间线事件",
            ObjectKind::Tag => "标签",
            ObjectKind::ResearchItem => "Research 条目",
            ObjectKind::CanvasBlank => "空白画布",
            ObjectKind::Tab => "标签页",
        }
    }
}

/// Context the menu builder needs (kept UI-free for tests).
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuCtx {
    pub has_selection: bool,
    pub selection_words: usize,
    pub selection_chars: usize,
    /// Manuscript language is Chinese (AI/annotate are zh-only).
    pub lang_zh: bool,
    pub compile_include: bool,
    pub pinned: bool,
    pub tag_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Command { spec: &'static CommandSpec, enabled: bool, label: String },
    Separator,
    /// Non-action information line (e.g. selection word count).
    Info(String),
}

impl MenuEntry {
    pub fn is_action(&self) -> bool {
        matches!(self, MenuEntry::Command { .. })
    }
    pub fn is_enabled(&self) -> bool {
        matches!(self, MenuEntry::Command { enabled: true, .. })
    }
}

fn cmd(id: &str) -> MenuEntry {
    let s = spec(id).expect("menu command must exist in registry");
    MenuEntry::Command { spec: s, enabled: true, label: s.label.to_string() }
}
fn cmd_if(id: &str, enabled: bool) -> MenuEntry {
    let s = spec(id).expect("menu command must exist in registry");
    MenuEntry::Command { spec: s, enabled, label: s.label.to_string() }
}
fn cmd_label(id: &str, label: String) -> MenuEntry {
    let s = spec(id).expect("menu command must exist in registry");
    MenuEntry::Command { spec: s, enabled: true, label }
}

/// Build the context menu for one object. Invariants (tested):
/// 5–9 actions, danger (delete) last when present, separators
/// never lead/trail/double.
pub fn menu_for(kind: ObjectKind, ctx: &MenuCtx) -> Vec<MenuEntry> {
    use MenuEntry::Separator as Sep;
    match kind {
        ObjectKind::ManuscriptSelection => {
            // v3.2: with a selection the three selection AI
            // actions; without one, paragraph continuation
            // (keeps the 5-9 action invariant).
            let ai_group: Vec<MenuEntry> = if ctx.has_selection {
                vec![
                    cmd_if("ai-polish", ctx.lang_zh),
                    cmd_if("ai-expand", ctx.lang_zh),
                    cmd_if("ai-consistency", ctx.lang_zh),
                ]
            } else {
                vec![cmd_if("ai-continue", ctx.lang_zh)]
            };
            let mut entries = vec![
                cmd_if("edit-copy", ctx.has_selection),
                cmd_if("edit-cut", ctx.has_selection),
                cmd("edit-paste"),
                cmd("edit-select-all"),
                Sep,
            ];
            entries.extend(ai_group);
            entries.extend([
                Sep,
                cmd_if("annotate", ctx.has_selection && ctx.lang_zh),
                cmd_if("term-lookup", ctx.has_selection),
                Sep,
                MenuEntry::Info(if ctx.has_selection {
                    format!("选区 {} 字 · {} 字符", ctx.selection_words, ctx.selection_chars)
                } else {
                    "未选中文字（Alt+点击加光标，Alt+Shift 拖拽列选）".to_string()
                }),
            ]);
            entries
        }
        ObjectKind::Scene => vec![
            cmd("obj-open"), cmd("obj-rename"), cmd("obj-snapshot"), Sep,
            cmd("obj-move-up"), cmd("obj-move-down"), cmd("obj-add-scene"), Sep,
            cmd("obj-copy-title"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::Chapter => vec![
            cmd("obj-open-first-scene"), cmd("obj-add-scene"),
            cmd("obj-rename"), Sep,
            cmd("obj-move-up"), cmd("obj-move-down"), Sep,
            cmd("obj-copy-title"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::Character => vec![
            cmd("obj-open"), cmd("obj-copy-title"), cmd("obj-appearances"),
            Sep, cmd("ai-char-check"), Sep,
            cmd("obj-new-character"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::WorldEntry => vec![
            cmd("obj-open"), cmd("obj-copy-title"), cmd("obj-cycle-status"),
            Sep, cmd("ai-world-check"), Sep,
            cmd("obj-new-world"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::PlotCard => vec![
            cmd("obj-open"), cmd("obj-snapshot"), Sep,
            cmd("obj-move-up"), cmd("obj-move-down"), Sep,
            cmd("ai-plot-check"), cmd("obj-copy-title"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::MaterialCard => vec![
            cmd("mat-open"), cmd("mat-highlight"), cmd("mat-insert-ref"),
            Sep, cmd("ai-material-summary"),
            cmd_label("mat-compile-toggle", if ctx.compile_include {
                "移出编译".into()
            } else {
                "加入编译".into()
            }),
            cmd("obj-copy-title"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::TimelineEvent => vec![
            cmd("obj-open"), cmd("obj-rename"), cmd("obj-copy-title"),
            Sep, cmd("ai-timeline-check"), Sep,
            cmd("obj-new-event"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::Tag => vec![
            cmd("tag-filter"), cmd("tag-clear"), Sep,
            cmd("obj-new-research"), cmd("canvas-fit"),
            cmd_label("obj-copy-title", "复制标签".into()), Sep,
            MenuEntry::Info(format!("共 {} 张素材卡", ctx.tag_count)),
        ],
        ObjectKind::ResearchItem => vec![
            cmd("mat-open"), cmd("mat-insert-ref"), Sep,
            cmd("ai-material-summary"),
            cmd_label("mat-compile-toggle", if ctx.compile_include {
                "移出编译".into()
            } else {
                "加入编译".into()
            }),
            cmd("obj-copy-title"), Sep, cmd("obj-delete"),
        ],
        ObjectKind::CanvasBlank => vec![
            cmd("obj-new-research"), cmd("tag-clear"), Sep,
            cmd("canvas-fit"), cmd("canvas-zoom-in"), cmd("canvas-zoom-out"),
        ],
        ObjectKind::Tab => vec![
            cmd("tab-activate"),
            cmd_label("tab-pin", if ctx.pinned {
                "取消固定标签".into()
            } else {
                "固定标签".into()
            }),
            Sep, cmd("obj-copy-title"), cmd("tab-close-others"),
            Sep, cmd("tab-close"),
        ],
    }
}

/// Clamp a menu's top-left so the whole menu stays inside the
/// window (8px margin). Pure geometry, tested.
pub fn clamp_menu_pos(
    x: f32, y: f32, menu_w: f32, menu_h: f32, win_w: f32, win_h: f32,
) -> (f32, f32) {
    let max_x = (win_w - menu_w - 8.0).max(8.0);
    let max_y = (win_h - menu_h - 8.0).max(8.0);
    (x.clamp(8.0, max_x), y.clamp(8.0, max_y))
}

/// Estimated menu size for clamping before first paint.
pub fn menu_size(entries: &[MenuEntry]) -> (f32, f32) {
    let h: f32 = entries
        .iter()
        .map(|e| match e {
            MenuEntry::Separator => 9.0,
            _ => 34.0,
        })
        .sum::<f32>()
        + 12.0;
    (264.0, h)
}

/// Keyboard navigation: move `delta` steps from `current`
/// (None = start from first/last), skipping separators, info
/// lines and disabled items; wraps around.
pub fn next_enabled(
    entries: &[MenuEntry], current: Option<usize>, delta: i32,
) -> Option<usize> {
    let enabled: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.is_enabled())
        .map(|(i, _)| i)
        .collect();
    if enabled.is_empty() {
        return None;
    }
    let pos = match current {
        None => {
            return Some(if delta >= 0 { enabled[0] } else { *enabled.last().unwrap() });
        }
        Some(cur) => enabled.iter().position(|&i| i == cur),
    };
    match pos {
        Some(p) => {
            let n = enabled.len() as i32;
            let next = (p as i32 + delta).rem_euclid(n) as usize;
            Some(enabled[next])
        }
        None => Some(enabled[0]),
    }
}

// ---------------------------------------------------------- find

/// Non-overlapping matches of `query` in `text` (byte ranges).
/// Case-insensitive (Unicode lowercase); empty query = no
/// matches. Overlapping occurrences are not double-counted.
pub fn find_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let q = query.trim();
    if q.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let hay = text.to_lowercase();
    let needle = q.to_lowercase();
    // Lowercasing can change byte lengths for a few codepoints;
    // when it does, fall back to exact matching so byte ranges
    // always index the original text.
    if hay.len() != text.len() || needle.len() != q.len() {
        return find_exact(text, q);
    }
    let mut out = Vec::new();
    let mut from = 0usize;
    while from < hay.len() {
        match hay[from..].find(&needle) {
            Some(rel) => {
                let start = from + rel;
                let end = start + needle.len();
                if text.is_char_boundary(start) && text.is_char_boundary(end) {
                    out.push(start..end);
                }
                from = end.max(start + 1);
            }
            None => break,
        }
    }
    out
}

fn find_exact(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0usize;
    while from < text.len() {
        match text[from..].find(query) {
            Some(rel) => {
                let start = from + rel;
                let end = start + query.len();
                out.push(start..end);
                from = end.max(start + 1);
            }
            None => break,
        }
    }
    out
}

/// Index of the next match at/after `cursor` (dir=+1) or
/// before `cursor` (dir=-1), wrapping around. None = no matches.
pub fn next_match_index(
    matches: &[Range<usize>], cursor: usize, dir: i32,
) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if dir >= 0 {
        Some(
            matches
                .iter()
                .position(|m| m.start >= cursor)
                .unwrap_or(0),
        )
    } else {
        Some(
            matches
                .iter()
                .rposition(|m| m.end <= cursor)
                .unwrap_or(matches.len() - 1),
        )
    }
}

// ---------------------------------------------------------- pairing / smart punct

/// Closing partner for auto-pairing (same table as
/// store::auto_pair_close, extended with straight quotes
/// handled by smart punctuation before this is consulted).
pub fn pair_close(open: char) -> Option<char> {
    match open {
        '「' => Some('」'),
        '『' => Some('』'),
        '《' => Some('》'),
        '〈' => Some('〉'),
        '【' => Some('】'),
        '（' => Some('）'),
        '“' => Some('”'),
        '‘' => Some('’'),
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

pub fn is_closer(c: char) -> bool {
    matches!(c, '」' | '』' | '》' | '〉' | '】' | '）' | '”' | '’' | ')' | ']' | '}')
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
        || ('\u{3400}'..='\u{4dbf}').contains(&c)
        || ('\u{f900}'..='\u{faff}').contains(&c)
}

/// What the editor should do with one typed character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypedAction {
    /// Let the engine handle it (IME composing, modifier keys,
    /// multi-char keys, feature off, ordinary character).
    PassThrough,
    /// Insert open+close (or wrap the selection), caret inside.
    InsertPair { open: char, close: char },
    /// Typed closer already sits at the caret: step over it.
    SkipCloser,
    /// Insert this replacement character instead of the typed one.
    ReplaceWith(char),
}

/// Decide the typed-character action. Conservative by design:
/// composing (IME), modifiers, or either feature off for its
/// class all pass through untouched.
#[allow(clippy::too_many_arguments)]
pub fn typed_action(
    typed: char,
    prev: Option<char>,
    next: Option<char>,
    composing: bool,
    has_modifiers: bool,
    auto_pair: bool,
    smart_punct: bool,
) -> TypedAction {
    if composing || has_modifiers {
        return TypedAction::PassThrough;
    }
    // Smart quotes first: direction from the previous char,
    // then pairing applies to the opening form.
    if smart_punct && (typed == '"' || typed == '\'') {
        let opening = match prev {
            None => true,
            Some(p) => p.is_whitespace() || pair_close(p).is_some() || "，。！？；：、".contains(p),
        };
        let (open, close) = if typed == '"' { ('“', '”') } else { ('‘', '’') };
        if opening {
            if auto_pair {
                return TypedAction::InsertPair { open, close };
            }
            return TypedAction::ReplaceWith(open);
        }
        if next == Some(close) {
            return TypedAction::SkipCloser;
        }
        return TypedAction::ReplaceWith(close);
    }
    // Half-width punctuation right after CJK -> full width
    // (same口径 as store::normalize_punctuation).
    if smart_punct && prev.is_some_and(is_cjk) {
        let full = match typed {
            ',' => Some('，'),
            '.' => Some('。'),
            '!' => Some('！'),
            '?' => Some('？'),
            ';' => Some('；'),
            ':' => Some('：'),
            _ => None,
        };
        if let Some(f) = full {
            return TypedAction::ReplaceWith(f);
        }
    }
    if auto_pair {
        if let Some(close) = pair_close(typed) {
            return TypedAction::InsertPair { open: typed, close };
        }
        if is_closer(typed) && next == Some(typed) {
            return TypedAction::SkipCloser;
        }
    }
    TypedAction::PassThrough
}

// ---------------------------------------------------------- text drag / wrap

/// Move (or copy) `text[sel]` to byte offset `target`.
/// Returns (new_text, new_range_of_moved_text). Dropping inside
/// the selection itself is a no-op for move; copy inserts a
/// duplicate at the drop point. Offsets must be char
/// boundaries (callers clip via the engine).
pub fn move_text(
    text: &str, sel: Range<usize>, target: usize, copy: bool,
) -> (String, Range<usize>) {
    let sel = sel.start.min(text.len())..sel.end.min(text.len());
    let target = target.min(text.len());
    if sel.is_empty() || !text.is_char_boundary(sel.start)
        || !text.is_char_boundary(sel.end) || !text.is_char_boundary(target)
    {
        return (text.to_string(), sel);
    }
    let piece = &text[sel.clone()];
    if copy {
        let mut out = String::with_capacity(text.len() + piece.len());
        out.push_str(&text[..target]);
        out.push_str(piece);
        out.push_str(&text[target..]);
        return (out, target..target + piece.len());
    }
    if sel.contains(&target) || target == sel.end {
        return (text.to_string(), sel);
    }
    let mut out = String::with_capacity(text.len());
    if target < sel.start {
        out.push_str(&text[..target]);
        out.push_str(piece);
        out.push_str(&text[target..sel.start]);
        out.push_str(&text[sel.end..]);
        (out, target..target + piece.len())
    } else {
        let adjusted = target - piece.len();
        out.push_str(&text[..sel.start]);
        out.push_str(&text[sel.end..target]);
        out.push_str(piece);
        out.push_str(&text[target..]);
        (out, adjusted..adjusted + piece.len())
    }
}

/// Wrap `text[range]` with prefix/suffix (format actions).
/// Returns (new_text, inner_range) so the selection can stay
/// on the wrapped content.
pub fn wrap_range(
    text: &str, range: Range<usize>, prefix: &str, suffix: &str,
) -> (String, Range<usize>) {
    let range = range.start.min(text.len())..range.end.min(text.len());
    if !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
        return (text.to_string(), range);
    }
    let mut out = String::with_capacity(text.len() + prefix.len() + suffix.len());
    out.push_str(&text[..range.start]);
    out.push_str(prefix);
    out.push_str(&text[range.clone()]);
    out.push_str(suffix);
    out.push_str(&text[range.end..]);
    let inner = range.start + prefix.len()..range.end + prefix.len();
    (out, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_unique_and_menus_well_formed() {
        let mut ids: Vec<&str> = COMMANDS.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COMMANDS.len(), "command ids must be unique");
        for kind in ObjectKind::ALL {
            for ctx in [
                MenuCtx::default(),
                MenuCtx {
                    has_selection: true,
                    selection_words: 12,
                    selection_chars: 20,
                    lang_zh: true,
                    compile_include: true,
                    pinned: true,
                    tag_count: 3,
                },
            ] {
                let menu = menu_for(kind, &ctx);
                let actions = menu.iter().filter(|e| e.is_action()).count();
                assert!(
                    (5..=9).contains(&actions),
                    "{} menu has {actions} actions (want 5-9)",
                    kind.label()
                );
                // No leading/trailing/double separators.
                assert!(!matches!(menu.first(), Some(MenuEntry::Separator)));
                assert!(!matches!(menu.last(), Some(MenuEntry::Separator)));
                for w in menu.windows(2) {
                    assert!(
                        !(matches!(w[0], MenuEntry::Separator)
                            && matches!(w[1], MenuEntry::Separator)),
                        "{} menu has double separator",
                        kind.label()
                    );
                }
                // Danger (delete) is the last action when present.
                if let Some(pos) = menu.iter().rposition(|e| {
                    matches!(e, MenuEntry::Command { spec, .. } if spec.danger)
                }) {
                    assert!(
                        menu[pos + 1..].iter().all(|e| !e.is_action()),
                        "{} menu: action after danger item",
                        kind.label()
                    );
                }
            }
        }
        // Palette reads the same registry (labels/shortcuts同源).
        let all = palette_commands("");
        assert!(all.iter().any(|s| s.id == "find-in-scene"
            && s.shortcut == "ctrl+f"));
        assert!(palette_commands("专注").iter().any(|s| s.id == "focus"));
        assert!(palette_commands("不存在的命令xyz").is_empty());
    }

    #[test]
    fn manuscript_menu_selection_states() {
        let no_sel = menu_for(ObjectKind::ManuscriptSelection, &MenuCtx {
            lang_zh: true, ..Default::default()
        });
        let enabled = |m: &[MenuEntry], id: &str| {
            m.iter().any(|e| matches!(e,
                MenuEntry::Command { spec, enabled: true, .. } if spec.id == id))
        };
        assert!(!enabled(&no_sel, "edit-copy"));
        assert!(enabled(&no_sel, "edit-paste"));
        assert!(!enabled(&no_sel, "ai-polish"));
        let sel = menu_for(ObjectKind::ManuscriptSelection, &MenuCtx {
            has_selection: true, selection_words: 5, selection_chars: 8,
            lang_zh: true, ..Default::default()
        });
        assert!(enabled(&sel, "edit-copy") && enabled(&sel, "ai-polish"));
        assert!(sel.iter().any(|e| matches!(e,
            MenuEntry::Info(s) if s.contains("5 字"))));
        // English body: AI/annotate disabled, copy still works.
        let en = menu_for(ObjectKind::ManuscriptSelection, &MenuCtx {
            has_selection: true, lang_zh: false, ..Default::default()
        });
        assert!(enabled(&en, "edit-copy") && !enabled(&en, "ai-polish"));
    }

    #[test]
    fn menu_geometry_and_keyboard_nav() {
        // Bottom-right corner clamps inside the window.
        let (x, y) = clamp_menu_pos(1400.0, 880.0, 264.0, 300.0, 1440.0, 900.0);
        assert!(x + 264.0 <= 1440.0 - 8.0 + 0.01 && y + 300.0 <= 900.0 - 8.0 + 0.01);
        assert_eq!(clamp_menu_pos(100.0, 100.0, 264.0, 300.0, 1440.0, 900.0),
                   (100.0, 100.0));
        assert_eq!(clamp_menu_pos(-50.0, -50.0, 264.0, 300.0, 1440.0, 900.0),
                   (8.0, 8.0));
        let menu = menu_for(ObjectKind::Scene, &MenuCtx::default());
        let first = next_enabled(&menu, None, 1).unwrap();
        assert_eq!(first, 0);
        let last = next_enabled(&menu, None, -1).unwrap();
        assert!(matches!(&menu[last],
            MenuEntry::Command { spec, .. } if spec.danger));
        // Wrap: down from last -> first; separators skipped.
        assert_eq!(next_enabled(&menu, Some(last), 1), Some(first));
        let mut cur = Some(first);
        for _ in 0..20 {
            cur = next_enabled(&menu, cur, 1);
            assert!(menu[cur.unwrap()].is_enabled());
        }
        // All-disabled menu (manuscript, no selection, paste off
        // is impossible; use a synthetic check via tag info).
        let tag = menu_for(ObjectKind::Tag, &MenuCtx::default());
        assert!(next_enabled(&tag, None, 1).is_some());
    }

    #[test]
    fn find_matches_and_cycling() {
        let text = "雾港的雾，Fog fog FOG。雾";
        let m = find_matches(text, "雾");
        assert_eq!(m.len(), 3);
        assert_eq!(&text[m[0].clone()], "雾");
        let f = find_matches(text, "fog");
        assert_eq!(f.len(), 3, "case-insensitive: {f:?}");
        assert!(find_matches(text, "").is_empty());
        assert!(find_matches(text, "不存在").is_empty());
        // Non-overlapping.
        assert_eq!(find_matches("aaaa", "aa").len(), 2);
        // Cycling from cursor, both directions, wraps.
        let m = find_matches("aXbXcX", "X");
        assert_eq!(next_match_index(&m, 0, 1), Some(0));
        assert_eq!(next_match_index(&m, 2, 1), Some(1));
        assert_eq!(next_match_index(&m, 6, 1), Some(0), "wraps forward");
        assert_eq!(next_match_index(&m, 6, -1), Some(2));
        assert_eq!(next_match_index(&m, 0, -1), Some(2), "wraps backward");
        assert_eq!(next_match_index(&[], 0, 1), None);
    }

    #[test]
    fn pairing_and_smart_punct() {
        let t = |typed, prev, next, pair, smart| {
            typed_action(typed, prev, next, false, false, pair, smart)
        };
        assert_eq!(t('「', None, None, true, true),
                   TypedAction::InsertPair { open: '「', close: '」' });
        assert_eq!(t('《', Some('读'), None, true, true),
                   TypedAction::InsertPair { open: '《', close: '》' });
        assert_eq!(t('」', Some('好'), Some('」'), true, true),
                   TypedAction::SkipCloser);
        assert_eq!(t('「', None, None, false, true), TypedAction::PassThrough);
        // Smart quotes: opening after space/start, closing after text.
        assert_eq!(t('"', None, None, true, true),
                   TypedAction::InsertPair { open: '“', close: '”' });
        assert_eq!(t('"', Some('好'), None, true, true),
                   TypedAction::ReplaceWith('”'));
        assert_eq!(t('"', Some('好'), Some('”'), true, true),
                   TypedAction::SkipCloser);
        // Half-width after CJK -> full width; after latin untouched.
        assert_eq!(t(',', Some('好'), None, true, true),
                   TypedAction::ReplaceWith('，'));
        assert_eq!(t(',', Some('a'), None, true, true), TypedAction::PassThrough);
        assert_eq!(t(',', Some('好'), None, true, false), TypedAction::PassThrough);
        // IME composing / modifiers always pass through.
        assert_eq!(typed_action('「', None, None, true, false, true, true),
                   TypedAction::PassThrough);
        assert_eq!(typed_action('「', None, None, false, true, true, true),
                   TypedAction::PassThrough);
        assert_eq!(t('好', None, None, true, true), TypedAction::PassThrough);
    }

    #[test]
    fn drag_move_copy_and_wrap() {
        // Move forward / backward / inside / copy (CJK offsets).
        let (out, r) = move_text("甲乙丙丁", 0..3, 12, false);
        assert_eq!(out, "乙丙丁甲");
        assert_eq!(&out[r], "甲");
        let (out, r) = move_text("甲乙丙丁", 9..12, 0, false);
        assert_eq!(out, "丁甲乙丙");
        assert_eq!(&out[r], "丁");
        let (out, _) = move_text("甲乙丙丁", 0..6, 3, false);
        assert_eq!(out, "甲乙丙丁", "drop inside selection = no-op");
        let (out, r) = move_text("甲乙丙", 0..3, 9, true);
        assert_eq!(out, "甲乙丙甲");
        assert_eq!(&out[r], "甲");
        let (out, r) = wrap_range("他说好", 6..9, "**", "**");
        assert_eq!(out, "他说**好**");
        assert_eq!(&out[r], "好");
        let (out, r) = wrap_range("雾港", 0..6, "「", "」");
        assert_eq!(out, "「雾港」");
        assert_eq!(&out[r], "雾港");
    }
}
