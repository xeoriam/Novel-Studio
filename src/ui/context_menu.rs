//! v3.1.0 context menus, selection toolbar, in-scene find,
//! text drag and typing assists (docs/V3.1.0-工程指导.md).
//!
//! All menu/palette/help definitions come from
//! `crate::commands` (single registry). Execution reuses the
//! existing store APIs, so read-only guard (`ensure_writable`
//! inside the store) and the delete-confirmation overlay keep
//! applying unchanged. v3.2.0: AI entries open the
//! scene-embedded panel (`scene_ai`) — context assembled and
//! shown, result confirmed in place, never auto-applied.

use super::*;
use crate::commands::{
    MenuCtx, MenuEntry, ObjectKind, TypedAction, clamp_menu_pos, find_matches,
    menu_for, menu_size, move_text, next_enabled, next_match_index, typed_action,
    wrap_range,
};

/// What a context menu acts on.
#[derive(Clone, Default)]
pub(crate) struct MenuTarget {
    pub(crate) id: String,
    pub(crate) chapter_id: String,
    pub(crate) title: String,
    /// Manuscript language for editor menus ("zh" / "en").
    pub(crate) lang: String,
}

pub(crate) struct ContextMenuState {
    pub(crate) kind: ObjectKind,
    pub(crate) target: MenuTarget,
    pub(crate) entries: Vec<MenuEntry>,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) highlight: Option<usize>,
}

/// In-progress text drag (selection pressed, threshold pending).
pub(crate) struct TextDragState {
    pub(crate) lang: String,
    pub(crate) sel: std::ops::Range<usize>,
    pub(crate) text: String,
    pub(crate) start_x: f32,
    pub(crate) start_y: f32,
    pub(crate) copy: bool,
    pub(crate) dragging: bool,
    pub(crate) click_offset: usize,
    /// v4.0.0 live drop offset for the insertion line.
    pub(crate) insert_offset: Option<usize>,
}

impl NovelStudio {
    pub(crate) fn body_entity(&self, lang: &str) -> Entity<TextareaState> {
        if lang == "en" { self.body_en.clone() } else { self.body_zh.clone() }
    }

    fn selection_info(&self, lang: &str, cx: &Context<Self>) -> (bool, usize, usize, String) {
        let body = self.body_entity(lang);
        let state = body.read(cx);
        let range = state.selected_range();
        let text = state.value().to_string();
        if range.start < range.end && range.end <= text.len()
            && text.is_char_boundary(range.start) && text.is_char_boundary(range.end)
        {
            let sel = text[range].to_string();
            (true, count_words(&sel), sel.chars().count(), sel)
        } else {
            (false, 0, 0, String::new())
        }
    }

    /// Open the context menu for `kind` at window position.
    pub(crate) fn open_context_menu(
        &mut self,
        kind: ObjectKind,
        target: MenuTarget,
        pos: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let mut mctx = MenuCtx { lang_zh: target.lang != "en", ..Default::default() };
        match kind {
            ObjectKind::ManuscriptSelection => {
                let (has, words, chars, _) =
                    self.selection_info(&target.lang.clone(), cx);
                mctx.has_selection = has;
                mctx.selection_words = words;
                mctx.selection_chars = chars;
            }
            ObjectKind::MaterialCard | ObjectKind::ResearchItem => {
                mctx.compile_include = self.project.as_ref()
                    .and_then(|p| p.research_item(&target.id))
                    .map(|i| i.compile_include)
                    .unwrap_or(false);
            }
            ObjectKind::Tab => {
                if let Ok(i) = target.id.parse::<usize>() {
                    mctx.pinned = self.tabs.get(i).map(|t| t.pinned).unwrap_or(false);
                }
            }
            ObjectKind::Tag => {
                mctx.tag_count = self.project.as_ref()
                    .map(|p| crate::canvas::tag_database(&p.material_cards())
                        .into_iter()
                        .find(|(t, _)| t == &target.id)
                        .map(|(_, n)| n)
                        .unwrap_or(0))
                    .unwrap_or(0);
            }
            _ => {}
        }
        let entries = menu_for(kind, &mctx);
        let (mw, mh) = menu_size(&entries);
        let vp = window.viewport_size();
        let (x, y) = clamp_menu_pos(
            pos.x.as_f32(), pos.y.as_f32(), mw, mh,
            vp.width.as_f32(), vp.height.as_f32(),
        );
        let highlight = next_enabled(&entries, None, 1);
        self.context_menu = Some(ContextMenuState {
            kind, target, entries, x, y, highlight,
        });
        cx.notify();
    }

    /// Right-click helper for object rows/cards: attach with
    /// `.on_mouse_down(MouseButton::Right, cx.listener(...))`
    /// via this constructor in each page module.
    pub(crate) fn context_menu_overlay(
        &self, t: &Tokens, cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(menu) = &self.context_menu else {
            return div().into_any_element();
        };
        let (x, y, highlight) = (menu.x, menu.y, menu.highlight);
        let mut panel = floating_surface(t)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(264.0))
            .flex()
            .flex_col()
            .p(px(space::S1))
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }));
        if !menu.target.title.is_empty() {
            panel = panel.child(
                div()
                    .px(px(space::S3))
                    .py(px(space::S1))
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_muted)
                    .child(format!("{} · {}", menu.kind.label(), menu.target.title)),
            );
        }
        for (i, entry) in menu.entries.iter().enumerate() {
            match entry {
                MenuEntry::Separator => {
                    panel = panel.child(
                        div().h(px(1.0)).mx(px(space::S2)).my(px(space::S1)).bg(t.border),
                    );
                }
                MenuEntry::Info(text) => {
                    panel = panel.child(
                        div()
                            .px(px(space::S3))
                            .py(px(space::S1))
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(text.clone()),
                    );
                }
                MenuEntry::Command { spec, enabled, label } => {
                    let (id, enabled, danger) = (spec.id, *enabled, spec.danger);
                    let shortcut = spec.shortcut;
                    let fg = if !enabled {
                        t.text_muted
                    } else if danger {
                        t.red
                    } else {
                        t.text_primary
                    };
                    panel = panel.child(
                        div()
                            .id(SharedString::from(format!("ctx-{i}-{id}")))
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .px(px(space::S3))
                            .py(px(space::S2))
                            .rounded(px(radius::SM))
                            .when(highlight == Some(i) && enabled, |d| d.bg(t.bg_hover))
                            .when(enabled, |d| d.cursor_pointer())
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if enabled {
                                    if let Some(m) = &mut this.context_menu {
                                        if m.highlight != Some(i) {
                                            m.highlight = Some(i);
                                            cx.notify();
                                        }
                                    }
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if enabled {
                                    this.run_menu_command(id, window, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                    .text_color(fg)
                                    .child(label.clone()),
                            )
                            .when(!shortcut.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                        .text_color(t.text_muted)
                                        .child(shortcut),
                                )
                            }),
                    );
                }
            }
        }
        div()
            .absolute()
            .inset_0()
            .id("context-menu-overlay")
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .child(panel)
            .into_any_element()
    }

    /// Keyboard control while the menu is open. Returns true
    /// when the key was consumed (capture phase at the root).
    pub(crate) fn context_menu_key(
        &mut self, key: &str, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = &mut self.context_menu else { return false };
        match key {
            "escape" => {
                self.context_menu = None;
                cx.notify();
                true
            }
            "down" | "up" => {
                let delta = if key == "down" { 1 } else { -1 };
                menu.highlight = next_enabled(&menu.entries, menu.highlight, delta);
                cx.notify();
                true
            }
            "enter" => {
                let id = menu.highlight.and_then(|i| match &menu.entries[i] {
                    MenuEntry::Command { spec, enabled: true, .. } => Some(spec.id),
                    _ => None,
                });
                if let Some(id) = id {
                    self.run_menu_command(id, window, cx);
                } else {
                    self.context_menu = None;
                    cx.notify();
                }
                true
            }
            _ => false,
        }
    }

    fn copy_to_clipboard(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        if text.is_empty() {
            self.status_msg = format!("{what}为空，未复制");
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.status_msg = format!("已复制{what}");
        }
        cx.notify();
    }

    /// Execute one registry command in the menu's context.
    pub(crate) fn run_menu_command(
        &mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.context_menu.take() else { return };
        let (kind, target) = (menu.kind, menu.target);
        self.run_command(kind, &target, id, window, cx);
    }

    pub(crate) fn run_command(
        &mut self,
        kind: ObjectKind,
        target: &MenuTarget,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lang = if target.lang.is_empty() { "zh" } else { target.lang.as_str() };
        match id {
            // ---- manuscript editing ----
            "edit-copy" => {
                let (_, _, _, sel) = self.selection_info(lang, cx);
                self.copy_to_clipboard(sel, "选区", cx);
            }
            "edit-cut" => {
                let (_, _, _, sel) = self.selection_info(lang, cx);
                if !sel.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(sel));
                    let body = self.body_entity(lang);
                    body.update(cx, |s, cx| s.replace("", window, cx));
                    self.status_msg = "已剪切选区".into();
                }
            }
            "edit-paste" => {
                match cx.read_from_clipboard().and_then(|i| i.text()) {
                    Some(text) if !text.is_empty() => {
                        let body = self.body_entity(lang);
                        body.update(cx, |s, cx| {
                            s.replace(text, window, cx);
                            s.focus(window, cx);
                        });
                        self.status_msg = "已粘贴".into();
                    }
                    _ => self.status_msg = "剪贴板为空或无文本".into(),
                }
            }
            "edit-select-all" => {
                let body = self.body_entity(lang);
                body.update(cx, |s, cx| {
                    s.select_all(window, cx);
                    s.focus(window, cx);
                });
            }
            "ai-polish" | "ai-expand" | "ai-consistency" | "ai-continue" => {
                if let Some(action) = ai::SceneAction::from_command(id) {
                    self.open_scene_ai(action, cx);
                }
            }
            "ai-char-check" | "ai-plot-check" | "ai-material-summary"
            | "ai-world-check" | "ai-timeline-check" => {
                // v3.3.0: structure AI opens on the object's own
                // page; PlotCard targets the scene card here
                // (Beat cards enter from the Beat editor button).
                if let Some(action) = ai::StructAction::from_command(id) {
                    let object_kind = match kind {
                        ObjectKind::Character => "character",
                        ObjectKind::PlotCard => "scene",
                        ObjectKind::MaterialCard | ObjectKind::ResearchItem => "material",
                        ObjectKind::WorldEntry => "world",
                        ObjectKind::TimelineEvent => "event",
                        _ => "",
                    };
                    if !object_kind.is_empty() {
                        self.open_struct_ai(action, object_kind, &target.id.clone(), cx);
                    }
                }
            }
            "annotate" => {
                self.module = Module::Manuscript;
                self.show_annotations = true;
                self.open_section("manuscript:more-tools");
                self.status_msg = "在批注面板填写批注内容后点「为选中文字加批注」".into();
            }
            "term-lookup" => self.term_lookup(lang, cx),
            "format-bold" => self.apply_wrap(lang, "**", "**", window, cx),
            "format-italic" => self.apply_wrap(lang, "*", "*", window, cx),
            "format-quote" => self.apply_wrap(lang, "「", "」", window, cx),
            "format-book" => self.apply_wrap(lang, "《", "》", window, cx),
            // ---- object actions ----
            "obj-open" => match kind {
                ObjectKind::Scene | ObjectKind::PlotCard => {
                    self.module = Module::Manuscript;
                    self.open_scene(target.chapter_id.clone(), target.id.clone(),
                                    target.title.clone(), window, cx);
                }
                ObjectKind::Character => {
                    self.module = Module::Characters;
                    self.open_character(target.id.clone(), window, cx);
                }
                ObjectKind::WorldEntry => {
                    self.module = Module::World;
                    self.open_world(target.id.clone(), window, cx);
                }
                ObjectKind::TimelineEvent => {
                    self.module = Module::Timeline;
                    self.open_event(target.id.clone(), window, cx);
                }
                _ => {}
            },
            "obj-open-first-scene" => {
                let first = self.project.as_ref()
                    .and_then(|p| p.scenes(&target.id).into_iter().next())
                    .map(|sc| (sc.id, sc.title));
                match first {
                    Some((sid, title)) => {
                        self.module = Module::Manuscript;
                        self.open_scene(target.id.clone(), sid, title, window, cx);
                    }
                    None => self.status_msg = "本章还没有场景，可右键「在本章新建场景」".into(),
                }
            }
            "obj-rename" => match kind {
                ObjectKind::Chapter => {
                    self.show_inspector = true;
                    self.open_section("inspector:chapter");
                    self.status_msg = "在右侧 Inspector「章节标题」区改名".into();
                    self.persist_layout();
                }
                ObjectKind::Scene | ObjectKind::PlotCard => {
                    self.module = Module::Manuscript;
                    self.open_scene(target.chapter_id.clone(), target.id.clone(),
                                    target.title.clone(), window, cx);
                    self.status_msg = "在正文标题栏改名后点「重命名场景」".into();
                }
                ObjectKind::Character => {
                    self.module = Module::Characters;
                    self.open_character(target.id.clone(), window, cx);
                    self.status_msg = "在人物详情姓名栏改名（自动保存）".into();
                }
                ObjectKind::WorldEntry => {
                    self.module = Module::World;
                    self.open_world(target.id.clone(), window, cx);
                    self.status_msg = "在设定详情标题栏改名（自动保存）".into();
                }
                ObjectKind::TimelineEvent => {
                    self.module = Module::Timeline;
                    self.open_event(target.id.clone(), window, cx);
                    self.status_msg = "在事件详情标题栏改名（自动保存）".into();
                }
                _ => {}
            },
            "obj-snapshot" => {
                self.flush_pending();
                if let Some(p) = self.project.as_mut() {
                    self.status_msg = match p.snapshot_scene(&target.id, "zh", "右键菜单快照") {
                        Ok(true) => "已保存快照".into(),
                        Ok(false) => "与最新快照相同，未重复保存".into(),
                        Err(e) => format!("快照失败: {e}"),
                    };
                }
            }
            "obj-move-up" | "obj-move-down" => {
                let delta = if id == "obj-move-up" { -1 } else { 1 };
                if let Some(p) = self.project.as_mut() {
                    let r = match kind {
                        ObjectKind::Chapter => p.move_chapter(&target.id, delta),
                        _ => p.move_scene(&target.chapter_id, &target.id, delta),
                    };
                    self.status_msg = match r {
                        Ok(()) => "已调整顺序".into(),
                        Err(e) => format!("调整顺序失败: {e}"),
                    };
                }
            }
            "obj-add-scene" => {
                let chapter = if kind == ObjectKind::Chapter {
                    target.id.clone()
                } else {
                    target.chapter_id.clone()
                };
                let created = self.project.as_mut()
                    .and_then(|p| p.add_scene(&chapter, "新场景").ok());
                match created {
                    Some(sc) => {
                        self.module = Module::Manuscript;
                        self.open_scene(chapter, sc.id, sc.title, window, cx);
                    }
                    None => self.status_msg = "新建场景失败（只读实例不能写）".into(),
                }
            }
            "obj-copy-title" => {
                let what = if kind == ObjectKind::Tag { "标签" } else { "标题" };
                self.copy_to_clipboard(target.title.clone(), what, cx);
            }
            "obj-appearances" => {
                let hits = self.project.as_ref()
                    .map(|p| p.character_appearances(&target.title))
                    .unwrap_or_default();
                self.status_msg = if hits.is_empty() {
                    format!("「{}」尚未在正文中出场", target.title)
                } else {
                    format!("「{}」出场于 {} 章：{}",
                            target.title, hits.len(), hits.join("、"))
                };
            }
            "obj-cycle-status" => {
                if let Some(p) = self.project.as_mut() {
                    if let Some(mut e) = p.world_entries().into_iter()
                        .find(|e| e.id == target.id)
                    {
                        e.status = match e.status.as_str() {
                            "Draft" => "Confirmed",
                            "Confirmed" => "Deprecated",
                            "Deprecated" => "Conflicted",
                            _ => "Draft",
                        }.into();
                        self.status_msg = match p.save_world_entry(&mut e) {
                            Ok(()) => format!("设定状态：{}", e.status),
                            Err(err) => format!("改状态失败: {err}"),
                        };
                    }
                }
            }
            "obj-new-character" => {
                let mut c = Character { name: "新人物".into(), ..Default::default() };
                if let Some(p) = self.project.as_mut() {
                    let _ = p.save_character(&mut c);
                }
                self.module = Module::Characters;
                self.open_character(c.id.clone(), window, cx);
            }
            "obj-new-world" => {
                let mut e = WorldEntry {
                    category: "Geography 地理".into(),
                    title: "新设定".into(),
                    status: "Draft".into(),
                    ..Default::default()
                };
                if let Some(p) = self.project.as_mut() {
                    let _ = p.save_world_entry(&mut e);
                }
                self.module = Module::World;
                self.open_world(e.id.clone(), window, cx);
            }
            "obj-new-event" => {
                let mut e = TimelineEvent {
                    title: "新事件".into(),
                    story_time: "未定".into(),
                    ..Default::default()
                };
                if let Some(p) = self.project.as_mut() {
                    let _ = p.save_timeline_event(&mut e);
                }
                self.module = Module::Timeline;
                self.open_event(e.id.clone(), window, cx);
            }
            "obj-new-chapter" => {
                let created = self.project.as_mut()
                    .and_then(|p| p.add_chapter("未命名章节").ok());
                self.status_msg = if created.is_some() {
                    "已新建章节".into()
                } else {
                    "新建章节失败（只读实例不能写）".into()
                };
            }
            "obj-new-research" => {
                self.module = Module::Knowledge;
                self.open_section("knowledge:research");
                self.status_msg = "在 Research 区填写标题与正文后点「保存为 Research 笔记」".into();
            }
            // ---- material / research / tag / canvas ----
            "mat-open" => {
                self.module = Module::Knowledge;
                self.sup.research_sel = Some(target.id.clone());
                self.sup.research_page = 1;
                self.open_section("knowledge:research");
                if let Some(item) = self.project.as_ref()
                    .and_then(|p| p.research_item(&target.id))
                {
                    self.sup.res_title.update(cx, |s, cx| s.set_value(item.title, window, cx));
                    self.sup.res_body.update(cx, |s, cx| s.set_value(item.body, window, cx));
                    self.sup.res_tags.update(cx, |s, cx| s.set_value(item.tags, window, cx));
                    self.sup.res_summary.update(cx, |s, cx| s.set_value(item.summary, window, cx));
                    self.sup.res_url.update(cx, |s, cx| s.set_value(item.url, window, cx));
                }
            }
            "mat-highlight" => {
                self.module = Module::Knowledge;
                self.sup.research_sel = Some(target.id.clone());
                self.open_section("knowledge:material-canvas");
                self.status_msg = "在画布下方输入高亮文字后点「高亮成卡（带出处）」".into();
            }
            "mat-insert-ref" => {
                match (self.sel_scene.clone(), self.project.as_mut()) {
                    (Some(scene), Some(p)) => {
                        self.status_msg = match p.insert_research_ref(&scene, "zh", &target.id) {
                            Ok(r) => format!("已插入引用 {r}（重开场景可见）"),
                            Err(e) => format!("插入失败: {e}"),
                        };
                    }
                    _ => self.status_msg = "请先在 Manuscript 选中一个场景".into(),
                }
            }
            "mat-compile-toggle" => {
                if let Some(p) = self.project.as_mut() {
                    let cur = p.research_item(&target.id)
                        .map(|i| i.compile_include).unwrap_or(false);
                    self.status_msg = match p.set_research_compile_include(&target.id, !cur) {
                        Ok(()) => if cur { "已移出编译".into() }
                                  else { "已显式加入编译（附录）".into() },
                        Err(e) => format!("失败: {e}"),
                    };
                }
            }
            "tag-filter" => {
                self.sup.mat_tag = Some(target.id.clone());
                self.status_msg = format!("素材画布按标签 #{} 筛选", target.id);
            }
            "tag-clear" => {
                self.sup.mat_tag = None;
                self.sup.mat_kind = None;
                self.status_msg = "已清除素材标签/类型筛选".into();
            }
            "canvas-fit" => self.sup.mat_viewport.reset(),
            "canvas-zoom-in" => self.sup.mat_viewport.zoom_by(1.18),
            "canvas-zoom-out" => self.sup.mat_viewport.zoom_by(0.85),
            // ---- tabs ----
            "tab-activate" => {
                if let Ok(i) = target.id.parse::<usize>() {
                    if i < self.tabs.len() {
                        self.active_tab = Some(i);
                        let (kind2, title) =
                            (self.tabs[i].kind.clone(), self.tabs[i].title.clone());
                        match kind2 {
                            TabKind::Scene { chapter_id, scene_id } => {
                                self.module = Module::Manuscript;
                                self.open_scene(chapter_id, scene_id, title, window, cx);
                            }
                            TabKind::Character { id: cid } => {
                                self.module = Module::Characters;
                                self.open_character(cid, window, cx);
                            }
                            TabKind::World { id: wid } => {
                                self.module = Module::World;
                                self.open_world(wid, window, cx);
                            }
                        }
                    }
                }
            }
            "tab-pin" => {
                if let Ok(i) = target.id.parse::<usize>() {
                    self.toggle_pin_tab(i);
                }
            }
            "tab-close" => {
                if let Ok(i) = target.id.parse::<usize>() {
                    if i < self.tabs.len() && !self.tabs[i].pinned {
                        let closed = self.tabs.remove(i);
                        self.writing.closed_tabs.retain(|(k, _)| k != &closed.kind);
                        self.writing.closed_tabs.insert(0, (closed.kind, closed.title));
                        self.writing.closed_tabs.truncate(12);
                        self.active_tab = if self.tabs.is_empty() {
                            None
                        } else {
                            Some(self.tabs.len() - 1)
                        };
                        self.persist_layout();
                    } else {
                        self.status_msg = "固定标签不可关闭（先取消固定）".into();
                    }
                }
            }
            "tab-close-others" => {
                if let Ok(i) = target.id.parse::<usize>() {
                    if i < self.tabs.len() {
                        let keep_key = self.tabs[i].kind.key();
                        let mut closed = Vec::new();
                        self.tabs.retain(|tab| {
                            let keep = tab.pinned || tab.kind.key() == keep_key;
                            if !keep {
                                closed.push((tab.kind.clone(), tab.title.clone()));
                            }
                            keep
                        });
                        for item in closed {
                            self.writing.closed_tabs.retain(|(k, _)| k != &item.0);
                            self.writing.closed_tabs.insert(0, item);
                        }
                        self.writing.closed_tabs.truncate(12);
                        self.active_tab = self.tabs.iter()
                            .position(|tab| tab.kind.key() == keep_key);
                        self.persist_layout();
                        self.status_msg = "已关闭其他标签（命令面板可恢复）".into();
                    }
                }
            }
            // ---- delete: always via the confirmation overlay ----
            "obj-delete" => {
                let prefix = match kind {
                    ObjectKind::Scene | ObjectKind::PlotCard => "scene",
                    ObjectKind::Chapter => "chapter",
                    ObjectKind::Character => "character",
                    ObjectKind::WorldEntry => "world",
                    ObjectKind::TimelineEvent => "event",
                    ObjectKind::MaterialCard | ObjectKind::ResearchItem => "research",
                    _ => "",
                };
                if !prefix.is_empty() {
                    self.confirm_delete = Some(format!("{prefix}:{}", target.id));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn term_lookup(&mut self, lang: &str, cx: &mut Context<Self>) {
        let (_, _, _, sel) = self.selection_info(lang, cx);
        let q = sel.trim().to_string();
        if q.is_empty() {
            self.status_msg = "请先选中要查的术语".into();
            cx.notify();
            return;
        }
        let mut hits: Vec<String> = Vec::new();
        if let Some(p) = &self.project {
            for term in p.terms() {
                if term.zh == q || term.en.eq_ignore_ascii_case(&q)
                    || term.zh.contains(&q) || q.contains(&term.zh)
                {
                    hits.push(format!("术语「{}」→ {}（{}）", term.zh, term.en, term.category));
                }
            }
            for c in p.characters() {
                if c.name == q || c.aliases.contains(&q) {
                    hits.push(format!("人物「{}」· {}", c.name, c.identity));
                }
            }
            for e in p.world_entries() {
                if e.title == q || e.title.contains(&q) {
                    hits.push(format!("设定「{}」· {} · {}", e.title, e.category, e.status));
                }
            }
        }
        self.status_msg = if hits.is_empty() {
            format!("「{q}」未收录于术语表/人物/设定（Knowledge 页可新建术语）")
        } else {
            hits.join("；")
        };
        cx.notify();
    }

    /// Wrap the current selection with format markers,
    /// keeping the selection on the wrapped content.
    pub(crate) fn apply_wrap(
        &mut self, lang: &str, prefix: &str, suffix: &str,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let body = self.body_entity(lang);
        let (text, range) = {
            let s = body.read(cx);
            (s.value().to_string(), s.selected_range())
        };
        if range.start >= range.end {
            self.status_msg = "请先选中文字再加格式".into();
            cx.notify();
            return;
        }
        let (new_text, inner) = wrap_range(&text, range, prefix, suffix);
        if new_text == text {
            return;
        }
        // replace() swaps the selection and records undo; feed
        // it the wrapped slice only, not the whole document.
        let wrapped = new_text[inner.start - prefix.len()..inner.end + suffix.len()]
            .to_string();
        body.update(cx, |s, cx| {
            s.replace(wrapped, window, cx);
            s.set_selected_range(inner, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    // ------------------------------------------------ selection toolbar

    /// Floating selection toolbar: format + scene AI
    /// (polish/expand/consistency, zh) + annotate. v4.0.0:
    /// follows the selection via engine geometry
    /// (`range_to_bounds`, window coords) + gpui `anchored`;
    /// falls back to top-centre when geometry is unavailable
    /// (not laid out yet / selection scrolled away) — stated,
    /// not faked. English gets format/annotate (AI stays
    /// zh-only, existing degradation).
    pub(crate) fn selection_toolbar(
        &self, t: &Tokens, lang: &str, cx: &mut Context<Self>,
    ) -> AnyElement {
        let (has, words, _, _) = self.selection_info(lang, cx);
        if !has || self.context_menu.is_some() {
            return div().into_any_element();
        }
        let mut bar = floating_surface(t)
            .flex()
            .items_center()
            .gap(px(space::S1))
            .px(px(space::S2))
            .py(px(space::S1));

        let lang_owned = lang.to_string();
        let item = |bar: Div, id: &'static str, label: &str, cx: &mut Context<Self>| {
            let lang_owned = lang_owned.clone();
            bar.child(
                div()
                    .id(id)
                    .px(px(space::S2))
                    .py(px(space::S1))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_hover))
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let target = MenuTarget {
                            lang: lang_owned.clone(), ..Default::default()
                        };
                        this.run_command(
                            ObjectKind::ManuscriptSelection, &target, id, window, cx);
                    }))
                    .child(label.to_string()),
            )
        };
        bar = item(bar, "format-bold", "B 加粗", cx);
        bar = item(bar, "format-italic", "I 斜体", cx);
        bar = item(bar, "format-quote", "「」", cx);
        bar = item(bar, "format-book", "《》", cx);
        if lang == "zh" {
            bar = bar.child(div().w(px(1.0)).h(px(18.0)).bg(t.border));
            bar = item(bar, "ai-polish", "AI 润色", cx);
            bar = item(bar, "ai-expand", "AI 扩写", cx);
            bar = item(bar, "ai-consistency", "AI 查一致性", cx);
        }
        bar = bar.child(div().w(px(1.0)).h(px(18.0)).bg(t.border));
        bar = item(bar, "annotate", "批注", cx);
        let bar = bar.child(
            div()
                .px(px(space::S1))
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(format!("{words} 字")),
        );
        // Follow the selection when geometry is available.
        let body = self.body_entity(lang);
        let range = body.read(cx).selected_range();
        if let Some(bounds) = body.read(cx).range_to_bounds(&range) {
            let (cx_centre, y, _above) = crate::editor_kernel::toolbar_anchor(
                bounds.origin.x.as_f32(), bounds.origin.y.as_f32(),
                bounds.size.width.as_f32(), bounds.size.height.as_f32(),
                38.0,
            );
            return deferred(
                anchored()
                    .position(point(px(cx_centre), px(y)))
                    .anchor(Anchor::TopCenter)
                    .child(bar),
            )
            .into_any_element();
        }
        div()
            .absolute()
            .top(px(space::S3))
            .left(px(0.0))
            .right(px(0.0))
            .flex()
            .justify_center()
            .child(bar)
            .into_any_element()
    }

    // ------------------------------------------------ in-scene find (Ctrl+F)

    pub(crate) fn open_find(
        &mut self, lang: &str, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.find_open = true;
        self.find_lang = lang.to_string();
        self.find_current = None;
        // Prefill with a short single-line selection, VS Code style.
        let (_, _, _, sel) = self.selection_info(lang, cx);
        if !sel.is_empty() && !sel.contains('\n') && sel.chars().count() <= 40 {
            let q = sel.trim().to_string();
            self.find_input.update(cx, |s, cx| s.set_value(q, window, cx));
        }
        self.find_input.update(cx, |s, cx| {
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.find_current = None;
        let body = self.body_entity(&self.find_lang.clone());
        body.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn find_matches_now(&self, cx: &Context<Self>) -> Vec<std::ops::Range<usize>> {
        let query = self.find_input.read(cx).value().to_string();
        let body = self.body_entity(&self.find_lang);
        let text = body.read(cx).value().to_string();
        find_matches(&text, &query)
    }

    pub(crate) fn find_jump(&mut self, dir: i32, cx: &mut Context<Self>) {
        let matches = self.find_matches_now(cx);
        if matches.is_empty() {
            self.find_current = None;
            self.status_msg = "当前场景无匹配（跨场景查找用 Ctrl+P）".into();
            cx.notify();
            return;
        }
        let body = self.body_entity(&self.find_lang.clone());
        let cursor = body.read(cx).selected_range();
        // Continue from the current match when stepping, else
        // from the caret.
        let from = match self.find_current.and_then(|i| matches.get(i)) {
            Some(m) if dir >= 0 => m.end,
            Some(m) => m.start,
            None => if dir >= 0 { cursor.start } else { cursor.end },
        };
        let idx = next_match_index(&matches, from, dir).unwrap_or(0);
        self.find_current = Some(idx);
        let range = matches[idx].clone();
        body.update(cx, |s, cx| s.set_selected_range(range, cx));
        cx.notify();
    }

    pub(crate) fn find_bar(
        &self, t: &Tokens, lang: &str, cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.find_open || self.find_lang != lang {
            return div().into_any_element();
        }
        let matches = self.find_matches_now(cx);
        let count_label = if matches.is_empty() {
            "0/0".to_string()
        } else {
            format!("{}/{}", self.find_current.map(|i| i + 1).unwrap_or(0), matches.len())
        };
        floating_surface(t)
            .absolute()
            .right(px(space::S3))
            .top(px(space::S3))
            .flex()
            .items_center()
            .gap(px(space::S2))
            .px(px(space::S2))
            .py(px(space::S1))
            .child(div().w(px(200.0)).child(Input::new(&self.find_input)))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(count_label),
            )
            .child(btn(t, "find-prev", "↑ 上一个", false).on_click(cx.listener(
                |this, _, window, cx| this.find_jump(-1, cx),
            )))
            .child(btn(t, "find-next", "↓ 下一个", false).on_click(cx.listener(
                |this, _, window, cx| this.find_jump(1, cx),
            )))
            .child(btn(t, "find-close", "关闭 Esc", false).on_click(cx.listener(
                |this, _, window, cx| this.close_find(window, cx),
            )))
            .into_any_element()
    }

    // ------------------------------------------------ typing assists + drag

    /// Capture-phase key handling for the manuscript editors:
    /// Ctrl+F (find), auto-pair and smart punctuation.
    /// Returns true when consumed. IME composition and
    /// modifier keys always pass through (red line).
    pub(crate) fn editor_capture_key(
        &mut self, lang: &str, event: &KeyDownEvent,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let ks = &event.keystroke;
        if pressed_binding(ks) == self.binding_for("find") {
            if self.find_open && self.find_lang == lang {
                self.find_jump(1, cx);
            } else {
                self.open_find(lang, window, cx);
            }
            return true;
        }
        if self.find_open && ks.key == "escape" {
            self.close_find(window, cx);
            return true;
        }
        if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
            return false;
        }
        let Some(key_char) = &ks.key_char else { return false };
        let mut chars = key_char.chars();
        let (Some(typed), None) = (chars.next(), chars.next()) else {
            return false;
        };
        if typed.is_control() {
            return false;
        }
        let body = self.body_entity(lang);
        let (composing, text, range) = {
            let s = body.read(cx);
            (s.is_composing(), s.value().to_string(), s.selected_range())
        };
        let prev = text[..range.start.min(text.len())].chars().last();
        let next = text[range.end.min(text.len())..].chars().next();
        let action = typed_action(
            typed, prev, next, composing, false,
            self.auto_pair, self.smart_punct,
        );
        match action {
            TypedAction::PassThrough => false,
            TypedAction::SkipCloser if range.start < range.end => false,
            TypedAction::SkipCloser => {
                let at = range.end + typed.len_utf8();
                body.update(cx, |s, cx| s.set_selected_range(at..at, cx));
                cx.notify();
                true
            }
            TypedAction::ReplaceWith(c) => {
                body.update(cx, |s, cx| s.replace(c.to_string(), window, cx));
                cx.notify();
                true
            }
            TypedAction::InsertPair { open, close } => {
                if range.start < range.end {
                    // Wrap the selection, keep it selected inside.
                    self.apply_wrap(lang, &open.to_string(), &close.to_string(),
                                    window, cx);
                } else {
                    let pair = format!("{open}{close}");
                    let caret = range.start + open.len_utf8();
                    body.update(cx, |s, cx| {
                        s.insert(pair, window, cx);
                        s.set_selected_range(caret..caret, cx);
                    });
                    cx.notify();
                }
                true
            }
        }
    }

    /// Capture-phase mouse-down on a manuscript editor:
    /// right-click opens our menu (suppressing the engine's
    /// native one); left-press inside a selection arms text
    /// drag. Alt/Shift/double-click pass through so engine
    /// multi-cursor, column select and word select keep working.
    pub(crate) fn editor_capture_mouse_down(
        &mut self, lang: &str, event: &MouseDownEvent,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let body = self.body_entity(lang);
        if event.button == MouseButton::Right {
            let (offset, _) = body.read(cx).index_for_mouse_position(event.position);
            let range = body.read(cx).selected_range();
            if !(range.start <= offset && offset <= range.end && range.start < range.end) {
                body.update(cx, |s, cx| {
                    s.set_selected_range(offset..offset, cx);
                    s.focus(window, cx);
                });
            }
            let target = MenuTarget { lang: lang.to_string(), ..Default::default() };
            self.open_context_menu(
                ObjectKind::ManuscriptSelection, target, event.position, window, cx);
            return true;
        }
        if event.button != MouseButton::Left
            || event.click_count != 1
            || event.modifiers.alt
            || event.modifiers.shift
        {
            return false;
        }
        let (offset, _) = body.read(cx).index_for_mouse_position(event.position);
        let (range, text) = {
            let s = body.read(cx);
            (s.selected_range(), s.value().to_string())
        };
        if range.start < range.end && range.start <= offset && offset < range.end
            && range.end <= text.len()
            && text.is_char_boundary(range.start) && text.is_char_boundary(range.end)
        {
            self.text_drag = Some(TextDragState {
                lang: lang.to_string(),
                sel: range.clone(),
                text: text[range].to_string(),
                start_x: event.position.x.as_f32(),
                start_y: event.position.y.as_f32(),
                copy: event.modifiers.control,
                dragging: false,
                click_offset: offset,
                insert_offset: None,
            });
            body.update(cx, |s, cx| s.focus(window, cx));
            return true;
        }
        false
    }

    pub(crate) fn editor_mouse_move(
        &mut self, event: &MouseMoveEvent, cx: &mut Context<Self>,
    ) {
        let Some(drag) = &mut self.text_drag else { return };
        let dx = event.position.x.as_f32() - drag.start_x;
        let dy = event.position.y.as_f32() - drag.start_y;
        if !drag.dragging && (dx * dx + dy * dy) > 16.0 {
            drag.dragging = true;
            self.status_msg = if drag.copy {
                "拖拽复制选中文字：松开落点".into()
            } else {
                "拖拽移动选中文字（Ctrl 拖动为复制）：松开落点".into()
            };
        }
        let dragging = drag.dragging;
        let lang = drag.lang.clone();
        if dragging {
            // v4.0.0 insertion line follows the drop offset.
            let body = self.body_entity(&lang);
            let (offset, _) = body.read(cx)
                .index_for_mouse_position(event.position);
            if let Some(drag) = &mut self.text_drag {
                if drag.insert_offset != Some(offset) {
                    drag.insert_offset = Some(offset);
                    cx.notify();
                }
            }
        }
    }

    /// v4.0.0 drag insertion line: a thin anchored bar at the
    /// drop offset's rendered bounds. Hidden when the drop
    /// point is inside the dragged selection (no-op drop).
    pub(crate) fn drag_insert_line(
        &self, t: &Tokens, lang: &str, cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(drag) = &self.text_drag else {
            return div().into_any_element();
        };
        if !drag.dragging || drag.lang != lang {
            return div().into_any_element();
        }
        let Some(offset) = drag.insert_offset else {
            return div().into_any_element();
        };
        if drag.sel.start < offset && offset < drag.sel.end {
            return div().into_any_element();
        }
        let body = self.body_entity(lang);
        let Some(bounds) = body.read(cx).range_to_bounds(&(offset..offset))
        else {
            return div().into_any_element();
        };
        deferred(
            anchored()
                .position(point(bounds.origin.x, bounds.origin.y))
                .anchor(Anchor::TopLeft)
                .child(
                    div()
                        .w(px(2.0))
                        .h(bounds.size.height)
                        .rounded(px(1.0))
                        .bg(t.accent),
                ),
        )
        .into_any_element()
    }

    /// v4.0.0 decoration sync: markdown marker weakening +
    /// true bold/italic, Ctrl+F all-match highlight, focus
    /// paragraph dim, fresh-ink. Signature-guarded so the
    /// observe -> set_decorations -> notify cycle terminates.
    pub(crate) fn sync_decorations(
        &mut self, lang: &str, cx: &mut Context<Self>,
    ) {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let body = self.body_entity(lang);
        let (text, caret, composing) = {
            let s = body.read(cx);
            (s.value().to_string(), s.selected_range().start, s.is_composing())
        };
        let find_query = if self.find_open && self.find_lang == lang {
            self.find_input.read(cx).value().to_string()
        } else {
            String::new()
        };
        let ink_range = match &self.ink {
            Some((l, r, at)) if l == lang
                && at.elapsed() < std::time::Duration::from_millis(550) =>
            {
                Some(r.clone())
            }
            _ => None,
        };
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        caret.hash(&mut h);
        self.focus_mode.hash(&mut h);
        find_query.hash(&mut h);
        self.find_current.hash(&mut h);
        ink_range.hash(&mut h);
        let sig = h.finish();
        let slot = if lang == "en" { &mut self.deco_sig_en } else { &mut self.deco_sig_zh };
        if *slot == sig {
            return;
        }
        *slot = sig;

        let tokens = if self.a11y.high_contrast {
            Tokens::appearance(crate::v2::Appearance::HighContrast)
        } else {
            Tokens::appearance(self.appearance)
        };
        let ink: Hsla = rgb(crate::nocturne::paper_spec(
            self.nocturne.paper_kind()).ink).into();
        let mut decos: Vec<TextDecoration> = Vec::new();
        // Focus dim first (later decorations win per property).
        if self.focus_mode && lang == "zh" {
            for r in crate::editor_kernel::dim_ranges(&text, caret) {
                decos.push(TextDecoration::new(r, HighlightStyle {
                    fade_out: Some(0.55),
                    ..Default::default()
                }));
            }
        }
        for d in crate::editor_kernel::markdown_decorations(&text) {
            use crate::editor_kernel::DecoKind as K;
            let style = match d.kind {
                K::Marker => HighlightStyle {
                    fade_out: Some(0.45),
                    ..Default::default()
                },
                K::Bold | K::Heading => HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
                K::Italic | K::Quote => HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
                K::Code => HighlightStyle {
                    background_color: Some(Hsla { a: 0.14, ..tokens.accent }),
                    ..Default::default()
                },
            };
            decos.push(TextDecoration::new(d.range, style));
        }
        if !find_query.is_empty() {
            let matches = find_matches(&text, &find_query);
            for (i, m) in matches.iter().enumerate() {
                let current = self.find_current == Some(i);
                decos.push(TextDecoration::new(m.clone(), HighlightStyle {
                    background_color: Some(Hsla {
                        a: if current { 0.55 } else { 0.28 },
                        ..tokens.amber
                    }),
                    ..Default::default()
                }));
            }
        }
        if let Some(r) = ink_range {
            if !composing && r.end <= text.len() {
                decos.push(TextDecoration::new(r, HighlightStyle {
                    color: Some(tokens.accent),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                }));
            }
        }
        let _ = ink;
        body.update(cx, |s, cx| s.set_decorations(decos, cx));
    }

    pub(crate) fn editor_mouse_up(
        &mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        let Some(drag) = self.text_drag.take() else { return };
        let body = self.body_entity(&drag.lang);
        if !drag.dragging {
            // Plain click inside the selection: restore normal
            // caret placement (muscle memory preserved).
            let at = drag.click_offset;
            body.update(cx, |s, cx| s.set_selected_range(at..at, cx));
            cx.notify();
            return;
        }
        let (target, _) = body.read(cx).index_for_mouse_position(event.position);
        let text = body.read(cx).value().to_string();
        // Verify the document did not change under the drag.
        if text.get(drag.sel.clone()) != Some(drag.text.as_str()) {
            self.status_msg = "正文已变化，拖拽取消".into();
            cx.notify();
            return;
        }
        let copy = drag.copy || event.modifiers.control;
        let (new_text, new_range) = move_text(&text, drag.sel.clone(), target, copy);
        if new_text == text {
            body.update(cx, |s, cx| s.set_selected_range(drag.sel.clone(), cx));
            self.status_msg = "落点在选区内，未移动".into();
            cx.notify();
            return;
        }
        // Apply with edit primitives (undo recorded, scroll kept):
        // copy = insert at target; move = delete then insert.
        if copy {
            let piece = drag.text.clone();
            body.update(cx, |s, cx| {
                s.set_selected_range(target..target, cx);
                s.insert(piece, window, cx);
                s.set_selected_range(new_range.clone(), cx);
                s.focus(window, cx);
            });
            self.status_msg = "已复制选中文字到落点".into();
        } else {
            let piece = drag.text.clone();
            let insert_at = new_range.start;
            body.update(cx, |s, cx| {
                s.set_selected_range(drag.sel.clone(), cx);
                s.replace("", window, cx);
                s.set_selected_range(insert_at..insert_at, cx);
                s.insert(piece, window, cx);
                s.set_selected_range(new_range.clone(), cx);
                s.focus(window, cx);
            });
            self.status_msg = "已移动选中文字到落点（Ctrl+Z 可撤销）".into();
        }
        cx.notify();
    }

    /// Execute a registry global/navigation command from the
    /// command palette (same definitions as the menus).
    pub(crate) fn run_palette_command(
        &mut self, id: &str, window: &mut Window, cx: &mut Context<Self>,
    ) {
        match id {
            "palette" | "search" => self.palette_open = true,
            "find-in-scene" => {
                self.module = Module::Manuscript;
                self.open_find("zh", window, cx);
            }
            "save" => {
                self.flush_pending();
                if let (Some(sid), Some(p)) =
                    (self.sel_scene.clone(), self.project.as_mut())
                {
                    let _ = p.snapshot_scene(&sid, "zh", "命令面板快照");
                }
                self.save_status = "Saved 已保存".into();
                self.status_msg = "已保存（防抖自动保存 + 原子写盘）".into();
            }
            "focus" => self.enter_focus(),
            "explorer" => {
                self.show_explorer = !self.show_explorer;
                self.persist_layout();
            }
            "inspector" => {
                self.show_inspector = !self.show_inspector;
                self.persist_layout();
            }
            "settings" => self.module = Module::Settings,
            "help" => self.help_open = true,
            "goto-dashboard" => self.module = Module::Dashboard,
            "goto-manuscript" => self.module = Module::Manuscript,
            "goto-characters" => self.module = Module::Characters,
            "goto-world" => self.module = Module::World,
            "goto-plot" => self.module = Module::Plot,
            "goto-timeline" => self.module = Module::Timeline,
            "goto-knowledge" => self.module = Module::Knowledge,
            "goto-ai" => self.module = Module::Ai,
            _ => {}
        }
        cx.notify();
    }
}
