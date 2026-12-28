//! Writing-flow UI (v0.8.1): Corkboard, Scrivenings, focus/
//! typewriter, generalised split, templates, reports, data-safety
//! panels, notes/bookmarks and navigation history. Logic lives in
//! `store::writing`; this module is presentation + wiring only.

use super::*;

pub(crate) struct ScrivSegUi {
    pub(crate) scene_id: String,
    pub(crate) chapter_id: String,
    pub(crate) title: String,
    pub(crate) chapter_title: String,
    pub(crate) collapsed: bool,
    pub(crate) editor: Entity<TextareaState>,
}

pub(crate) struct WritingUi {
    // R-06 Corkboard
    pub(crate) plot_corkboard: bool,
    pub(crate) cork_freeform: bool,
    pub(crate) cork_density: usize, // 0 舒适 1 紧凑 2 迷你
    pub(crate) cork_status: String, // "" = all
    pub(crate) cork_collapsed: Vec<String>,
    pub(crate) freeform: Option<store::FreeformLayout>,
    pub(crate) cork_selected: Option<String>,
    // R-08 Scrivenings
    pub(crate) scriv_open: bool,
    pub(crate) scriv_readonly: bool,
    pub(crate) scriv_segments: Vec<ScrivSegUi>,
    pub(crate) scriv_results: Vec<String>,
    // R-12 focus
    pub(crate) focus: store::FocusSettings,
    pub(crate) focus_start_words: i64,
    pub(crate) focus_show_ref: bool,
    // R-13 split
    pub(crate) split_target: Option<store::SplitTarget>,
    pub(crate) split_ratio: f32,
    pub(crate) split_vertical: bool,
    pub(crate) split_locked: bool,
    pub(crate) split_follow: bool,
    pub(crate) split_dragging: bool,
    // R-05 templates / R-23 reports
    pub(crate) tpl_kind: usize, // 0 project 1 structure 2 card 3 custom
    pub(crate) tpl_selected: usize,
    pub(crate) report_kind: usize, // 0 character 1 location 2 scene 3 bilingual
    pub(crate) report_table: Option<store::ReportTable>,
    pub(crate) show_templates: bool,
    pub(crate) show_reports: bool,
    // R-17/R-35 nav
    pub(crate) nav: store::NavHistory,
    pub(crate) nav_suppress: bool,
    pub(crate) closed_tabs: Vec<(TabKind, String)>,
    pub(crate) note_loaded_for: String, // "kind:id" currently in editor
    // R-33
    pub(crate) backup_reminder_days: i64,
    pub(crate) drill_result: String,
    pub(crate) archive_armed: Option<String>,
    // inputs
    pub(crate) cork_filter: Entity<InputState>,
    pub(crate) tpl_name: Entity<InputState>,
    pub(crate) tpl_path: Entity<InputState>,
    pub(crate) report_person: Entity<InputState>,
    pub(crate) report_location: Entity<InputState>,
    pub(crate) report_status: Entity<InputState>,
    pub(crate) report_label: Entity<InputState>,
    pub(crate) note_editor: Entity<TextareaState>,
    pub(crate) bookmark_label: Entity<InputState>,
    pub(crate) backup_password: Entity<InputState>,
    pub(crate) session_goal: Entity<InputState>,
}

impl WritingUi {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NovelStudio>,
                      cfg: &LayoutConfig) -> Self {
        Self {
            plot_corkboard: false,
            cork_freeform: false,
            cork_density: 0,
            cork_status: String::new(),
            cork_collapsed: Vec::new(),
            freeform: None,
            cork_selected: None,
            scriv_open: false,
            scriv_readonly: false,
            scriv_segments: Vec::new(),
            scriv_results: Vec::new(),
            focus: store::FocusSettings::from_layout(cfg),
            focus_start_words: 0,
            focus_show_ref: false,
            split_target: None,
            split_ratio: cfg.split_ratio.clamp(0.2, 0.8),
            split_vertical: cfg.split_vertical,
            split_locked: cfg.split_locked,
            split_follow: cfg.split_follow,
            split_dragging: false,
            tpl_kind: 0,
            tpl_selected: 0,
            report_kind: 0,
            report_table: None,
            show_templates: false,
            show_reports: false,
            nav: store::NavHistory::default(),
            nav_suppress: false,
            closed_tabs: Vec::new(),
            note_loaded_for: String::new(),
            backup_reminder_days: cfg.backup_reminder_days,
            drill_result: String::new(),
            archive_armed: None,
            cork_filter: make_input(window, cx, "按标签过滤（留空全部）"),
            tpl_name: make_input(window, cx, "新项目名 / 自定义模板名"),
            tpl_path: make_input(window, cx, "模板文件路径（导入/导出 .json）"),
            report_person: make_input(window, cx, "人物筛选（留空全部）"),
            report_location: make_input(window, cx, "地点筛选"),
            report_status: make_input(window, cx, "状态筛选，如 Draft"),
            report_label: make_input(window, cx, "标签筛选"),
            note_editor: make_textarea(window, cx, "笔记（与正文分开，不进导出）…"),
            bookmark_label: make_input(window, cx, "书签名称（留空用引文）"),
            backup_password: make_input(window, cx, "加密备份密码（只在内存，不落盘）"),
            session_goal: make_input(window, cx, "会话字数目标，如 1000"),
        }
    }
}

impl NovelStudio {
    // ---- navigation history (R-17/R-35) ----
    pub(crate) fn nav_record(&mut self, module: &str, kind: &str,
                             chapter_id: &str, id: &str, title: &str) {
        if self.writing.nav_suppress { return; }
        self.writing.nav.push(store::NavEntry {
            module: module.into(), kind: kind.into(),
            chapter_id: chapter_id.into(), id: id.into(), title: title.into(),
        });
    }

    pub(crate) fn nav_go(&mut self, entry: store::NavEntry,
                         window: &mut Window, cx: &mut Context<Self>) {
        self.writing.nav_suppress = true;
        self.module = match entry.module.as_str() {
            "characters" => Module::Characters,
            "world" => Module::World,
            "plot" => Module::Plot,
            "timeline" => Module::Timeline,
            "knowledge" => Module::Knowledge,
            "ai" => Module::Ai,
            "settings" => Module::Settings,
            "dashboard" => Module::Dashboard,
            _ => Module::Manuscript,
        };
        match entry.kind.as_str() {
            "scene" => self.open_scene(entry.chapter_id.clone(), entry.id.clone(),
                entry.title.clone(), window, cx),
            "character" => self.open_character(entry.id.clone(), window, cx),
            "world" => self.open_world(entry.id.clone(), window, cx),
            "event" => self.open_event(entry.id.clone(), window, cx),
            _ => {}
        }
        self.writing.nav_suppress = false;
        self.status_msg = format!("已返回：{}", entry.title);
        cx.notify();
    }

    pub(crate) fn nav_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.writing.nav.back() {
            Some(entry) => self.nav_go(entry, window, cx),
            None => { self.status_msg = "没有更早的导航记录".into(); cx.notify(); }
        }
    }

    pub(crate) fn nav_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.writing.nav.forward() {
            Some(entry) => self.nav_go(entry, window, cx),
            None => { self.status_msg = "没有可前进的导航记录".into(); cx.notify(); }
        }
    }

    /// Breadcrumb for the current selection (R-17).
    pub(crate) fn breadcrumb_text(&self) -> String {
        match (&self.project, &self.sel_chapter, &self.sel_scene) {
            (Some(p), Some(ch), Some(sc)) => p.breadcrumb(ch, sc),
            (Some(p), _, _) => p.meta.name.clone(),
            _ => String::new(),
        }
    }

    // ---- Scrivenings (R-08) ----
    pub(crate) fn open_scrivenings(&mut self, scene_ids: Vec<String>,
                                   chapter_id: &str,
                                   window: &mut Window, cx: &mut Context<Self>) {
        self.flush_pending();
        let segments = match &self.project {
            Some(p) => p.scrivenings_open(&scene_ids, chapter_id),
            None => Vec::new(),
        };
        if segments.is_empty() {
            self.status_msg = "连续编辑：没有可打开的场景".into();
            cx.notify();
            return;
        }
        self.writing.scriv_segments = segments.iter().map(|seg| {
            let editor = make_textarea(window, cx, "场景正文…");
            editor.update(cx, |s, cx| s.set_value(seg.body.clone(), window, cx));
            ScrivSegUi {
                scene_id: seg.scene_id.clone(),
                chapter_id: seg.chapter_id.clone(),
                title: seg.title.clone(),
                chapter_title: seg.chapter_title.clone(),
                collapsed: false,
                editor,
            }
        }).collect();
        self.writing.scriv_open = true;
        self.writing.scriv_results.clear();
        self.module = Module::Manuscript;
        self.status_msg = format!(
            "连续编辑 Scrivenings：{} 个场景连贯显示，保存时按场景分别回写",
            self.writing.scriv_segments.len());
        cx.notify();
    }

    pub(crate) fn save_scrivenings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.scriv_readonly {
            self.status_msg = "连续编辑处于只读审阅模式，未保存任何修改".into();
            cx.notify();
            return;
        }
        let edits: Vec<(String, String)> = self.writing.scriv_segments.iter()
            .map(|seg| (seg.scene_id.clone(),
                        seg.editor.read(cx).value().to_string()))
            .collect();
        let results = match self.project.as_mut() {
            Some(p) => p.scrivenings_save(&edits),
            None => Vec::new(),
        };
        let failed: Vec<&store::ScrivenSaveItem> =
            results.iter().filter(|r| !r.ok).collect();
        self.writing.scriv_results = results.iter().map(|r| {
            if r.ok { format!("✓「{}」已保存（{} 字）", r.title, r.words) }
            else { format!("✗「{}」保存失败：{}", r.title, r.error) }
        }).collect();
        self.status_msg = if failed.is_empty() {
            format!("连续编辑已保存 {} 个场景（各自回写+快照）", results.len())
        } else {
            format!("连续编辑保存：{} 成功，{} 失败（{}）",
                results.len() - failed.len(), failed.len(),
                failed.iter().map(|r| r.title.clone()).collect::<Vec<_>>().join("、"))
        };
        // Refresh the single-scene editor if it shows a saved scene.
        if let Some(sid) = self.sel_scene.clone() {
            if let Some((_, body)) = edits.iter().find(|(id, _)| id == &sid) {
                let body = body.clone();
                self.body_zh.update(cx, |s, cx| s.set_value(body, window, cx));
            }
        }
        cx.notify();
    }

    // ---- split (R-13) ----
    pub(crate) fn set_split_scene(&mut self, chapter_id: String, scene_id: String,
                                  title: String, lang: &str,
                                  window: &mut Window, cx: &mut Context<Self>) {
        self.split_mode = true;
        self.split_scene = Some((chapter_id.clone(), scene_id.clone(), title.clone()));
        self.writing.split_target = Some(store::SplitTarget::Scene {
            chapter_id, scene_id: scene_id.clone(), title, lang: lang.to_string() });
        let body = self.project.as_ref()
            .map(|p| p.read_scene_body(&scene_id, lang)).unwrap_or_default();
        self.body_split.update(cx, |s, cx| s.set_value(body, window, cx));
        cx.notify();
    }

    pub(crate) fn set_split_target(&mut self, target: store::SplitTarget,
                                   window: &mut Window, cx: &mut Context<Self>) {
        self.split_mode = true;
        let text = self.project.as_ref()
            .map(|p| p.split_target_text(&target)).unwrap_or_default();
        if let store::SplitTarget::Scene { chapter_id, scene_id, title, .. } = &target {
            self.split_scene = Some((chapter_id.clone(), scene_id.clone(), title.clone()));
        }
        self.writing.split_target = Some(target);
        self.body_split.update(cx, |s, cx| s.set_value(text, window, cx));
        cx.notify();
    }

    /// Follow mode: reference pane tracks the current scene
    /// (same scene, other language or its notes).
    pub(crate) fn split_follow_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.writing.split_follow || !self.split_mode { return; }
        let (Some(ch), Some(sc)) = (self.sel_chapter.clone(), self.sel_scene.clone())
        else { return };
        let title = self.project.as_ref()
            .and_then(|p| p.all_scenes().into_iter().find(|s| s.id == sc)
                .map(|s| s.title)).unwrap_or_default();
        let notes_mode = matches!(self.writing.split_target,
            Some(store::SplitTarget::Notes { .. }));
        if notes_mode {
            self.set_split_target(store::SplitTarget::Notes {
                scene_id: sc, title: format!("{title} · 笔记") }, window, cx);
        } else {
            self.set_split_scene(ch, sc, title, "en", window, cx);
        }
    }

    // ---- quick commands (R-35 / prefix) ----
    pub(crate) fn run_quick_command(&mut self, id: &str,
                                    window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        match id {
            "corkboard" => {
                self.module = Module::Plot;
                self.writing.plot_corkboard = true;
                self.plot_outline = false; self.plot_deps = false;
                self.plot_outliner = false;
            }
            "scrivenings" => {
                let chapter = self.sel_chapter.clone().unwrap_or_default();
                self.open_scrivenings(Vec::new(), &chapter, window, cx);
                return;
            }
            "focus" => { self.enter_focus(); }
            "split" => {
                self.module = Module::Manuscript;
                self.split_mode = !self.split_mode;
            }
            "templates" => {
                self.module = Module::Dashboard;
                self.writing.show_templates = true;
                self.open_section("dashboard:templates");
            }
            "reports" => {
                self.module = Module::Dashboard;
                self.writing.show_reports = true;
                self.open_section("dashboard:reports");
            }
            "dashboard" => self.module = Module::Dashboard,
            "manuscript" => self.module = Module::Manuscript,
            "characters" => self.module = Module::Characters,
            "world" => self.module = Module::World,
            "plot" => self.module = Module::Plot,
            "timeline" => self.module = Module::Timeline,
            "knowledge" => self.module = Module::Knowledge,
            "settings" => self.module = Module::Settings,
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn enter_focus(&mut self) {
        self.focus_mode = true;
        self.module = Module::Manuscript;
        self.writing.focus_start_words = self.project.as_ref()
            .map(|p| p.stats().total_words as i64).unwrap_or(0);
    }

    pub(crate) fn session_words(&self) -> i64 {
        let now = self.project.as_ref()
            .map(|p| p.stats().total_words as i64).unwrap_or(0);
        (now - self.writing.focus_start_words).max(0)
    }
}

impl NovelStudio {
    /// R-06 Corkboard: chapter groups of scene index cards.
    /// Grid mode drags write order immediately (undoable);
    /// freeform mode only stages positions until 提交布局.
    pub(crate) fn view_corkboard(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut col = div().flex().flex_col().gap(px(space::S3));
        let Some(p) = &self.project else { return col };
        let statuses = p.status_list();
        let label_filter = self.writing.cork_filter.read(cx).value().to_string();
        let cards = p.corkboard_cards(&self.writing.cork_status, label_filter.trim());
        let chapters = p.chapters();
        let density = self.writing.cork_density;
        let (card_w, show_synopsis) = match density {
            1 => (200.0, true),
            2 => (150.0, false),
            _ => (260.0, true),
        };
        // Toolbar
        let mut bar = div().flex().flex_wrap().items_center().gap(px(space::S2))
            .child(btn(t, "cork-grid", "网格 Grid", !self.writing.cork_freeform)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.writing.cork_freeform = false;
                    cx.notify();
                })))
            .child(btn(t, "cork-free", "自由摆放 Freeform", self.writing.cork_freeform)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.writing.cork_freeform = true;
                    if this.writing.freeform.is_none() {
                        if let Some(p) = &this.project {
                            let ids: Vec<String> = p.all_scenes().iter()
                                .map(|s| s.id.clone()).collect();
                            let mut layout = store::FreeformLayout::from_order(&ids);
                            for (sid, x, y) in p.corkboard_saved_positions() {
                                layout.set_pos(&sid, x, y);
                            }
                            this.writing.freeform = Some(layout);
                        }
                    }
                    this.status_msg = "自由摆放：移动卡片不会改顺序，点「提交布局」才写回".into();
                    cx.notify();
                })))
            .child(btn(t, "cork-density",
                format!("卡面密度：{}", ["舒适", "紧凑", "迷你"][density]), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.writing.cork_density = (this.writing.cork_density + 1) % 3;
                    cx.notify();
                })))
            .child(btn(t, "cork-status-filter",
                format!("状态过滤：{}", if self.writing.cork_status.is_empty() {
                    "全部".into() } else { store::status_badge(&self.writing.cork_status) }),
                false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let list = this.project.as_ref()
                        .map(|p| p.status_list()).unwrap_or_default();
                    let cur = list.iter().position(|s| s == &this.writing.cork_status);
                    this.writing.cork_status = match cur {
                        None => list.first().cloned().unwrap_or_default(),
                        Some(i) if i + 1 < list.len() => list[i + 1].clone(),
                        _ => String::new(),
                    };
                    let _ = statuses;
                    cx.notify();
                })))
            .child(div().w(px(200.0)).child(Input::new(&self.writing.cork_filter)))
            .child(btn(t, "cork-undo", "撤销重排", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.undo_last_bulk() {
                            Ok(m) => m,
                            Err(e) => format!("撤销失败: {e}"),
                        };
                    }
                    cx.notify();
                })));
        if self.writing.cork_freeform {
            bar = bar
                .child(btn(t, "cork-commit", "提交布局（写回顺序）", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let (Some(layout), Some(p)) =
                            (this.writing.freeform.clone(), this.project.as_mut()) {
                            this.status_msg = match p.corkboard_commit_freeform(&layout) {
                                Ok(n) => format!("自由布局已提交：{n} 张卡按阅读顺序写回（可撤销）"),
                                Err(e) => format!("提交布局失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "cork-abandon", "放弃自由布局", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.writing.freeform = None;
                        this.writing.cork_freeform = false;
                        this.status_msg = "已放弃自由布局，顺序未改动".into();
                        cx.notify();
                    })));
        }
        col = col.child(bar).child(
            div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                "双击卡片进正文；卡片「分屏」在分屏打开；网格模式拖拽改序与正文树/大纲/导出同步且可撤销。状态以图标+文字标注，颜色不单独承载信息。"));
        if self.writing.cork_freeform {
            // Freeform board: absolutely positioned cards + nudge pad.
            let layout = self.writing.freeform.clone().unwrap_or_default();
            let pos_of: std::collections::HashMap<String, (f32, f32)> = layout.positions
                .iter().map(|(id, x, y)| (id.clone(), (*x, *y))).collect();
            let board_h = layout.positions.iter().map(|p| p.2).fold(320.0f32, f32::max) + 200.0;
            let mut board = div().relative().w_full().h(px(board_h.min(1400.0)))
                .rounded(px(radius::LG)).bg(t.bg_sidebar)
                .border_1().border_color(t.border);
            for card in &cards {
                let (x, y) = pos_of.get(&card.scene_id).copied().unwrap_or((0.0, 0.0));
                let sid = card.scene_id.clone();
                let sid_down = sid.clone();
                let selected = self.writing.cork_selected.as_deref() == Some(sid.as_str());
                board = board.child(
                    div().absolute().left(px(x)).top(px(y)).w(px(230.0))
                        .id(SharedString::from(format!("cork-free-{}", card.scene_id)))
                        .p(px(space::S2)).rounded(px(radius::MD))
                        .bg(t.bg_card).border_1()
                        .border_color(if selected { t.accent } else { t.border })
                        .cursor_grab()
                        .on_mouse_down(MouseButton::Left, cx.listener(
                            move |this, event: &MouseDownEvent, _, cx| {
                                // v2.0.0 true pixel drag (staged
                                // until 提交布局, semantics unchanged)
                                this.writing.cork_selected = Some(sid_down.clone());
                                this.freeform_drag = Some(crate::v2::CardDrag::new(
                                    sid_down.clone(),
                                    (event.position.x.as_f32(),
                                     event.position.y.as_f32()),
                                    (x, y)));
                                cx.notify();
                            }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.writing.cork_selected = Some(sid.clone());
                            cx.notify();
                        }))
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                            .child(card.title.clone()))
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                            .child(format!("{} · {} 字 · POV {}",
                                store::status_badge(&card.status), card.words,
                                if card.pov.is_empty() { "—" } else { &card.pov }))),
                );
            }
            col = col.child(board);
            // Nudge pad for the selected card (keyboard-friendly
            // alternative to pixel dragging; positions are staged).
            if let Some(sel) = self.writing.cork_selected.clone() {
                let title = cards.iter().find(|c| c.scene_id == sel)
                    .map(|c| c.title.clone()).unwrap_or_default();
                let mut pad = div().flex().items_center().gap(px(space::S2))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(format!("移动卡片「{title}」（拖拽或方向按钮，未提交不改顺序）：")));
                for (label, dx, dy) in [("←", -260.0, 0.0), ("→", 260.0, 0.0),
                                        ("↑", 0.0, -180.0), ("↓", 0.0, 180.0)] {
                    let sel2 = sel.clone();
                    pad = pad.child(btn(t,
                        SharedString::from(format!("cork-nudge-{label}")), label, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(layout) = this.writing.freeform.as_mut() {
                                layout.nudge(&sel2, dx, dy);
                            }
                            cx.notify();
                        })));
                }
                col = col.child(pad);
            } else {
                col = col.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                    .child("拖卡片自由摆放（未提交不改顺序），或点选后用方向按钮微移。"));
            }
            return col;
        }
        // Grid mode grouped by chapter (collapsible).
        for (ci, ch) in chapters.iter().enumerate() {
            let ch_cards: Vec<&store::CorkCard> = cards.iter()
                .filter(|c| c.chapter_id == ch.id).collect();
            let collapsed = self.writing.cork_collapsed.contains(&ch.id);
            let ch_id = ch.id.clone();
            let (ch_drag_id, ch_drop_idx) = (ch.id.clone(), ci);
            let mut group = div().flex().flex_col().gap(px(space::S2));
            group = group.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(btn(t, SharedString::from(format!("cork-collapse-{}", ch.id)),
                        if collapsed { "▸" } else { "▾" }, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.writing.cork_collapsed.contains(&ch_id) {
                                this.writing.cork_collapsed.retain(|c| c != &ch_id);
                            } else {
                                this.writing.cork_collapsed.push(ch_id.clone());
                            }
                            cx.notify();
                        })))
                    .child(div().id(SharedString::from(format!("cork-chapter-{}", ch.id)))
                        .cursor_pointer()
                        .on_drag(SceneDrag { scene_id: format!("chapter:{}", ch.id),
                            title: ch.title.clone() },
                            |drag: &SceneDrag, _, _, cx| cx.new(|_| drag.clone()))
                        .on_drop(cx.listener(move |this, drag: &SceneDrag, _, cx| {
                            if let Some(drag_ch) = drag.scene_id.strip_prefix("chapter:") {
                                if drag_ch != ch_drag_id {
                                    if let Some(p) = this.project.as_mut() {
                                        this.status_msg = match p.corkboard_move_chapter(
                                            drag_ch, ch_drop_idx) {
                                            Ok(()) => "章节卡顺序已调整（可撤销）".into(),
                                            Err(e) => format!("章节改序失败: {e}"),
                                        };
                                    }
                                }
                            } else if let Some(p) = this.project.as_mut() {
                                let count = p.scenes(&ch_drag_id).len();
                                this.status_msg = match p.corkboard_move_scene(
                                    &drag.scene_id, &ch_drag_id, count) {
                                    Ok(()) => format!("已把「{}」拖到本章末尾（可撤销）", drag.title),
                                    Err(e) => format!("拖拽改序失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))
                        .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary)
                        .child(format!("第{}章 {}（{} 张卡，拖章节标题改章序）",
                            ci + 1, ch.title, ch_cards.len()))),
            );
            if !collapsed {
                let mut grid = div().flex().flex_wrap().gap(px(space::S3));
                for card in ch_cards {
                    let (cid, sid, title) =
                        (card.chapter_id.clone(), card.scene_id.clone(), card.title.clone());
                    let (cid2, sid2, title2) = (cid.clone(), sid.clone(), title.clone());
                    let (drop_ch, drop_idx) = (card.chapter_id.clone(), card.scene_index);
                    let hover_id = card.scene_id.clone();
                    let hover_id2 = hover_id.clone();
                    let label_color = parse_hex_color(&card.label_color)
                        .unwrap_or(t.border);
                    let mut el = card_el(t).w(px(card_w))
                        .id(SharedString::from(format!("cork-card-{}", card.scene_id)))
                        .cursor_pointer()
                        .border_l_4().border_color(label_color)
                        .hover(|s| s.bg(t.bg_hover))
                        .on_drag(SceneDrag { scene_id: card.scene_id.clone(),
                            title: card.title.clone() },
                            |drag: &SceneDrag, _, _, cx| cx.new(|_| drag.clone()))
                        .on_drag_move(cx.listener(move |this, _: &DragMoveEvent<SceneDrag>, _, cx| {
                            if this.drag_hover_scene.as_deref() != Some(hover_id.as_str()) {
                                this.drag_hover_scene = Some(hover_id.clone());
                                cx.notify();
                            }
                        }))
                        .on_drop(cx.listener(move |this, drag: &SceneDrag, _, cx| {
                            if drag.scene_id != hover_id2
                                && !drag.scene_id.starts_with("chapter:")
                            {
                                if let Some(p) = this.project.as_mut() {
                                    this.status_msg = match p.corkboard_move_scene(
                                        &drag.scene_id, &drop_ch, drop_idx) {
                                        Ok(()) => format!(
                                            "已把「{}」拖到此处（正文/大纲/导出同步，可撤销）",
                                            drag.title),
                                        Err(e) => format!("拖拽改序失败: {e}"),
                                    };
                                }
                            }
                            this.drag_hover_scene = None;
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.click_count() >= 2 {
                                this.module = Module::Manuscript;
                                this.open_scene(cid.clone(), sid.clone(),
                                    title.clone(), window, cx);
                            } else {
                                this.writing.cork_selected = Some(sid.clone());
                            }
                            cx.notify();
                        }))
                        .child(div().flex().items_center().gap(px(space::S2))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary).child(card.title.clone()))
                            .child(btn(t,
                                SharedString::from(format!("cork-split-{}", card.scene_id)),
                                "分屏", false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.module = Module::Manuscript;
                                    this.set_split_scene(cid2.clone(), sid2.clone(),
                                        title2.clone(), "zh", window, cx);
                                }))));
                    if show_synopsis {
                        el = el.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary).child(
                                if card.synopsis.is_empty() {
                                    "（暂无摘要，在 Inspector 元数据填写）".to_string()
                                } else { card.synopsis.clone() }));
                    }
                    el = el.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted).child(format!(
                            "{} · {} 字 · POV {} · 标签 {}",
                            store::status_badge(&card.status), card.words,
                            if card.pov.is_empty() { "—" } else { &card.pov },
                            if card.label.is_empty() { "—" } else { &card.label })));
                    grid = grid.child(el);
                }
                group = group.child(grid);
            }
            col = col.child(group);
        }
        if cards.is_empty() {
            col = col.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child("没有符合过滤条件的场景卡。"));
        }
        col
    }

    /// R-08 Scrivenings continuous editor (replaces single editor).
    pub(crate) fn view_scrivenings(&self, t: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let total_words: usize = self.writing.scriv_segments.iter()
            .map(|s| count_words(&s.editor.read(cx).value())).sum();
        let mut col = div().flex_1().flex().flex_col().gap(px(space::S2))
            .id("scrivenings").overflow_y_scroll();
        col = col.child(
            div().flex().flex_wrap().items_center().gap(px(space::S2))
                .child(section_title(t, &format!(
                    "连续编辑 Scrivenings · {} 场景 · {} 字",
                    self.writing.scriv_segments.len(), total_words)))
                .child(btn(t, "scriv-save", "保存全部（按场景回写）", true)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_scrivenings(window, cx);
                    })))
                .child(btn(t, "scriv-readonly",
                    if self.writing.scriv_readonly { "只读审阅：开" } else { "只读审阅：关" },
                    self.writing.scriv_readonly)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.writing.scriv_readonly = !this.writing.scriv_readonly;
                        this.status_msg = if this.writing.scriv_readonly {
                            "只读审阅模式：编辑不会保存".into()
                        } else { "编辑模式：保存按场景分别提交".into() };
                        cx.notify();
                    })))
                .child(btn(t, "scriv-close", "关闭连续编辑", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.writing.scriv_open = false;
                        this.writing.scriv_segments.clear();
                        cx.notify();
                    }))),
        );
        for result in &self.writing.scriv_results {
            col = col.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(if result.starts_with('✓') { t.green } else { t.red })
                .child(result.clone()));
        }
        for (i, seg) in self.writing.scriv_segments.iter().enumerate() {
            let words = count_words(&seg.editor.read(cx).value());
            let (cid, sid, title) =
                (seg.chapter_id.clone(), seg.scene_id.clone(), seg.title.clone());
            let mut block = div().flex().flex_col().gap(px(space::S1));
            block = block.child(
                div().flex().items_center().gap(px(space::S2))
                    .px(px(space::S3)).py(px(space::S1))
                    .rounded(px(radius::SM)).bg(t.bg_sidebar)
                    .border_1().border_color(t.border)
                    .child(btn(t, SharedString::from(format!("scriv-fold-{i}")),
                        if seg.collapsed { "▸" } else { "▾" }, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.writing.scriv_segments.get_mut(i) {
                                s.collapsed = !s.collapsed;
                            }
                            cx.notify();
                        })))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary)
                        .child(format!("{} › {} · {} 字", seg.chapter_title, seg.title, words)))
                    .child(btn(t, SharedString::from(format!("scriv-open-{i}")),
                        "单独打开", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_scene(cid.clone(), sid.clone(),
                                title.clone(), window, cx);
                            cx.notify();
                        }))),
            );
            if !seg.collapsed {
                block = block.child(
                    div().h(px(220.0)).font_family(font::EDITOR_CJK)
                        .text_size(px(crate::theme::scaled_text(text_size::EDITOR)))
                        .child(Textarea::new(&seg.editor).h_full()),
                );
            }
            col = col.child(block);
        }
        col
    }
}

/// Card surface matching `card()` but chainable after width etc.
pub(crate) fn card_el(t: &Tokens) -> Div {
    card(t)
}

pub(crate) fn parse_hex_color(s: &str) -> Option<Hsla> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 { return None; }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(rgb(v).into())
}

impl NovelStudio {
    /// R-12 focus settings bar (shown in focus mode + manuscript).
    pub(crate) fn focus_settings_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let f = &self.writing.focus;
        let (done, goal, pct) = f.session_progress(self.session_words());
        let cycle = |this: &mut NovelStudio, what: &str| {
            match what {
                "typewriter" => {
                    this.writing.focus.typewriter = match this.writing.focus.typewriter.as_str() {
                        "center" => "third".into(),
                        "third" => "off".into(),
                        _ => "center".into(),
                    };
                }
                "theme" => {
                    this.writing.focus.theme = match this.writing.focus.theme.as_str() {
                        "warm" => "dark".into(),
                        "dark" => "green".into(),
                        "green" => "system".into(),
                        _ => "warm".into(),
                    };
                }
                "paper" => {
                    this.writing.focus.paper_w =
                        if this.writing.focus.paper_w >= 1000.0 { 620.0 }
                        else { this.writing.focus.paper_w + 120.0 };
                }
                "font" => {
                    this.writing.focus.font_size =
                        if this.writing.focus.font_size >= 21.0 { 14.0 }
                        else { this.writing.focus.font_size + 1.0 };
                }
                "line" => {
                    this.writing.focus.line_height =
                        if this.writing.focus.line_height >= 2.2 { 1.4 }
                        else { this.writing.focus.line_height + 0.2 };
                }
                _ => {}
            }
            this.persist_layout();
        };
        div().flex().flex_wrap().items_center().gap(px(space::S2))
            .child(btn(t, "focus-typewriter", format!("打字机滚动：{}", match f.typewriter.as_str() {
                "center" => "当前行居中", "third" => "当前行上 1/3", _ => "关" }), false)
                .on_click(cx.listener(move |this, _, _, cx| { cycle(this, "typewriter"); cx.notify(); })))
            .child(btn(t, "focus-line", format!("当前行聚焦：{}", if f.line_highlight { "开" } else { "关" }),
                f.line_highlight)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.writing.focus.line_highlight = !this.writing.focus.line_highlight;
                    this.persist_layout(); cx.notify();
                })))
            .child(btn(t, "focus-theme", format!("背景：{}", match f.theme.as_str() {
                "warm" => "暖纸", "dark" => "暗色", "green" => "深绿", _ => "跟随主题" }), false)
                .on_click(cx.listener(move |this, _, _, cx| { cycle(this, "theme"); cx.notify(); })))
            .child(btn(t, "focus-paper", format!("纸宽 {:.0}", f.paper_w), false)
                .on_click(cx.listener(move |this, _, _, cx| { cycle(this, "paper"); cx.notify(); })))
            .child(btn(t, "focus-font", format!("字号 {:.0}", f.font_size), false)
                .on_click(cx.listener(move |this, _, _, cx| { cycle(this, "font"); cx.notify(); })))
            .child(btn(t, "focus-line-h", format!("行距 {:.1}", f.line_height), false)
                .on_click(cx.listener(move |this, _, _, cx| { cycle(this, "line"); cx.notify(); })))
            .child(div().w(px(150.0)).child(Input::new(&self.writing.session_goal)))
            .child(btn(t, "focus-goal-set", "设会话目标", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Ok(v) = this.writing.session_goal.read(cx).value()
                        .trim().parse::<i64>() {
                        this.writing.focus.session_goal = v.max(0);
                        this.persist_layout();
                        this.status_msg = format!("会话字数目标已设为 {v}");
                    }
                    cx.notify();
                })))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!("本次会话 {done} / {goal} 字（{pct:.0}%）")))
            .child(btn(t, "focus-ref", if self.writing.focus_show_ref {
                "参考栏：开" } else { "参考栏：关" }, self.writing.focus_show_ref)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.writing.focus_show_ref = !this.writing.focus_show_ref;
                    cx.notify();
                })))
    }

    /// R-13 generalised split reference pane. Scene targets edit
    /// through body_split autosave unless locked; character/world/
    /// notes targets are read-only reference text.
    pub(crate) fn split_pane(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let target = self.writing.split_target.clone();
        let title = target.as_ref().map(|x| format!("{} · {}", x.kind_label(), x.title()))
            .unwrap_or_else(|| "（未选择分屏内容）".into());
        let editable_scene = matches!(target, Some(store::SplitTarget::Scene { .. }))
            && !self.writing.split_locked;
        let mut pane = div().flex_1().flex().flex_col().gap(px(space::S1))
            .child(div().flex().flex_wrap().items_center().gap(px(space::S2))
                .child(div().flex_1().child(field_label(t, &format!(
                    "分屏：{title}{}", if self.writing.split_locked { "（🔒只读参考）" } else { "" }))))
                .child(btn(t, "split-cycle-target", "切换内容", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.cycle_split_target(window, cx);
                    })))
                .child(btn(t, "split-lock",
                    if self.writing.split_locked { "🔒 已锁定" } else { "锁定只读" },
                    self.writing.split_locked)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.writing.split_locked = !this.writing.split_locked;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "split-follow",
                    if self.writing.split_follow { "跟随当前场景：开" } else { "跟随当前场景" },
                    self.writing.split_follow)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.writing.split_follow = !this.writing.split_follow;
                        this.persist_layout();
                        this.split_follow_current(window, cx);
                        cx.notify();
                    })))
                .child(btn(t, "split-orient",
                    if self.writing.split_vertical { "上下分屏" } else { "左右分屏" }, false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.writing.split_vertical = !this.writing.split_vertical;
                        this.persist_layout(); cx.notify();
                    })))
                .child(btn(t, "split-close", "关闭分屏", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.split_mode = false;
                        this.writing.split_target = None;
                        cx.notify();
                    }))));
        if editable_scene {
            // v1.2.0: split pane gets the same full-bleed paper.
            let ink = crate::nocturne::paper_spec(self.nocturne.paper_kind()).ink;
            pane = pane.child(
                div().flex_1().relative().overflow_hidden().w_full()
                    .font_family(font::EDITOR_CJK)
                    .text_size(px(crate::theme::scaled_text(text_size::EDITOR)))
                    .when(self.desk_enabled(), |d| {
                        d.bg(rgb(self.paper_bg())).rounded(px(radius::MD))
                            .border_1().border_color(t.border)
                            .text_color(rgb(ink))
                    })
                    .when(!self.desk_enabled(), |d| {
                        d.bg(t.bg_panel).rounded(px(radius::MD))
                            .border_1().border_color(t.border)
                    })
                    .child(self.paper_canvas())
                    .child(div().h_full().w_full().px(px(space::S4)).pt(px(space::S3))
                        .child(Textarea::new(&self.body_split).h_full())),
            );
        } else {
            let text = self.body_split.read(cx).value().to_string();
            pane = pane.child(div().flex_1().id("split-ref-scroll").overflow_y_scroll()
                .p(px(space::S3)).rounded(px(radius::MD)).bg(t.bg_sidebar)
                .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_secondary)
                .child(if text.is_empty() { "（空）".to_string() } else { text }));
        }
        pane
    }

    /// Cycle split target through scenes → characters → world →
    /// current-scene notes → same-scene English.
    pub(crate) fn cycle_split_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.project else { return };
        let mut options: Vec<store::SplitTarget> = Vec::new();
        for sc in p.all_scenes() {
            options.push(store::SplitTarget::Scene {
                chapter_id: sc.chapter_id.clone(), scene_id: sc.id.clone(),
                title: sc.title.clone(), lang: "zh".into() });
        }
        if let Some(sc) = &self.sel_scene {
            options.push(store::SplitTarget::Scene {
                chapter_id: self.sel_chapter.clone().unwrap_or_default(),
                scene_id: sc.clone(), title: "当前场景·英文".into(), lang: "en".into() });
            options.push(store::SplitTarget::Notes {
                scene_id: sc.clone(), title: "当前场景笔记".into() });
        }
        for c in p.characters() {
            options.push(store::SplitTarget::Character { id: c.id.clone(), title: c.name.clone() });
        }
        for e in p.world_entries() {
            options.push(store::SplitTarget::World { id: e.id.clone(), title: e.title.clone() });
        }
        if options.is_empty() { return; }
        let cur = self.writing.split_target.as_ref()
            .and_then(|t| options.iter().position(|o| o == t));
        let next = options[(cur.map(|i| i + 1).unwrap_or(0)) % options.len()].clone();
        self.set_split_target(next, window, cx);
    }

    /// R-05 template library panel (Dashboard).
    pub(crate) fn templates_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let kinds = ["项目模板", "结构模板", "卡模板", "自定义模板"];
        let templates: Vec<store::TemplateDef> = match self.writing.tpl_kind {
            1 => store::builtin_structure_templates(),
            2 => store::builtin_card_templates(),
            3 => store::list_custom_templates(&self.root),
            _ => store::builtin_project_templates(),
        };
        let selected = templates.get(self.writing.tpl_selected.min(
            templates.len().saturating_sub(1))).cloned();
        let mut panel = card(t)
            .child(section_title(t, "模板库 Templates（R-05）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                "项目模板一键建新项目（自动生成章节/场景/元数据/标签/卡片）；结构/卡模板应用到当前项目；可把当前项目结构存为自定义模板并导出/导入为版本化 JSON 文件。"));
        let mut kind_bar = div().flex().gap(px(space::S2));
        for (i, label) in kinds.iter().enumerate() {
            kind_bar = kind_bar.child(btn(t,
                SharedString::from(format!("tpl-kind-{i}")), *label,
                self.writing.tpl_kind == i)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.writing.tpl_kind = i;
                    this.writing.tpl_selected = 0;
                    cx.notify();
                })));
        }
        panel = panel.child(kind_bar);
        if templates.is_empty() {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child("暂无自定义模板：在下方命名后点「把当前项目结构存为模板」。"));
        }
        for (i, tpl) in templates.iter().enumerate() {
            panel = panel.child(
                div().id(SharedString::from(format!("tpl-{i}")))
                    .px(px(space::S2)).py(px(space::S1)).rounded(px(radius::SM))
                    .cursor_pointer().hover(|s| s.bg(t.bg_hover))
                    .bg(if i == self.writing.tpl_selected { t.bg_hover } else { t.bg_card })
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.writing.tpl_selected = i;
                        cx.notify();
                    }))
                    .child(format!("{} — {}（{} 章 {} 场景 {} 卡）",
                        tpl.name, tpl.description, tpl.chapters.len(),
                        tpl.scene_count(), tpl.cards.len())),
            );
        }
        panel = panel
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.writing.tpl_name))))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "tpl-create", "用所选模板建新项目", true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let templates = match this.writing.tpl_kind {
                            1 => store::builtin_structure_templates(),
                            2 => store::builtin_card_templates(),
                            3 => store::list_custom_templates(&this.root),
                            _ => store::builtin_project_templates(),
                        };
                        if let Some(tpl) = templates.get(this.writing.tpl_selected) {
                            let name = this.writing.tpl_name.read(cx).value().to_string();
                            let name = if name.trim().is_empty() {
                                format!("{}·新书", tpl.name)
                            } else { name.trim().to_string() };
                            match store::create_project_from_template(
                                &this.root.clone(), &name, tpl) {
                                Ok(info) => {
                                    this.refresh_projects();
                                    this.status_msg = format!(
                                        "已用模板「{}」创建项目《{}》", tpl.name, name);
                                    this.switch_project(info.dir, window, cx);
                                }
                                Err(e) => this.status_msg = format!("模板建项目失败: {e}"),
                            }
                        }
                        cx.notify();
                    })))
                .child(btn(t, "tpl-apply", "应用到当前项目", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let templates = match this.writing.tpl_kind {
                            1 => store::builtin_structure_templates(),
                            2 => store::builtin_card_templates(),
                            3 => store::list_custom_templates(&this.root),
                            _ => store::builtin_project_templates(),
                        };
                        if let (Some(tpl), Some(p)) = (
                            templates.get(this.writing.tpl_selected).cloned(),
                            this.project.as_mut()) {
                            this.status_msg = match p.apply_template(&tpl) {
                                Ok((nc, ns, nk)) => format!(
                                    "模板「{}」已应用：+{nc} 章 +{ns} 场景 +{nk} 卡", tpl.name),
                                Err(e) => format!("应用模板失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "tpl-save-custom", "把当前项目结构存为模板", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.writing.tpl_name.read(cx).value().to_string();
                        if name.trim().is_empty() {
                            this.status_msg = "请先填写自定义模板名".into();
                        } else if let Some(p) = &this.project {
                            let tpl = p.capture_as_template(name.trim());
                            this.status_msg = match store::save_custom_template(
                                &this.root.clone(), &tpl) {
                                Ok(path) => format!("自定义模板已保存: {}", path.display()),
                                Err(e) => format!("保存模板失败: {e}"),
                            };
                        }
                        cx.notify();
                    }))));
        panel = panel
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.writing.tpl_path))))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "tpl-export", "导出所选模板为文件", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let path = this.writing.tpl_path.read(cx).value().to_string();
                        let templates = match this.writing.tpl_kind {
                            1 => store::builtin_structure_templates(),
                            2 => store::builtin_card_templates(),
                            3 => store::list_custom_templates(&this.root),
                            _ => store::builtin_project_templates(),
                        };
                        if path.trim().is_empty() {
                            this.status_msg = "请填写导出文件路径（.json）".into();
                        } else if let Some(tpl) = templates.get(this.writing.tpl_selected) {
                            this.status_msg = match store::export_template_file(
                                tpl, std::path::Path::new(path.trim())) {
                                Ok(()) => format!("模板已导出: {}", path.trim()),
                                Err(e) => format!("导出模板失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "tpl-import", "从文件导入并应用", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.writing.tpl_path.read(cx).value().to_string();
                        match store::import_template_file(std::path::Path::new(path.trim())) {
                            Ok(tpl) => {
                                if let Some(p) = this.project.as_mut() {
                                    this.status_msg = match p.apply_template(&tpl) {
                                        Ok((nc, ns, nk)) => format!(
                                            "已导入模板「{}」并应用：+{nc} 章 +{ns} 场景 +{nk} 卡",
                                            tpl.name),
                                        Err(e) => format!("应用导入模板失败: {e}"),
                                    };
                                }
                            }
                            Err(e) => this.status_msg = format!("导入模板失败: {e}"),
                        }
                        cx.notify();
                    }))));
        let _ = selected;
        panel
    }

    /// R-23 report centre panel (Dashboard).
    pub(crate) fn reports_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let kinds = [("character", "角色出场"), ("location", "地点"),
                     ("scene", "场景清单"), ("bilingual", "双语进度")];
        let mut panel = card(t)
            .child(section_title(t, "报告中心 Reports（R-23，只读生成）"));
        let mut bar = div().flex().flex_wrap().gap(px(space::S2));
        for (i, (_, label)) in kinds.iter().enumerate() {
            bar = bar.child(btn(t, SharedString::from(format!("report-kind-{i}")),
                *label, self.writing.report_kind == i)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.writing.report_kind = i;
                    cx.notify();
                })));
        }
        panel = panel.child(bar)
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(div().w(px(160.0)).child(Input::new(&self.writing.report_person)))
                .child(div().w(px(140.0)).child(Input::new(&self.writing.report_location)))
                .child(div().w(px(140.0)).child(Input::new(&self.writing.report_status)))
                .child(div().w(px(140.0)).child(Input::new(&self.writing.report_label))))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "report-generate", "生成报告", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let kind = ["character", "location", "scene", "bilingual"]
                            [this.writing.report_kind.min(3)];
                        let filter = store::ReportFilter {
                            chapter_from: None, chapter_to: None,
                            status: this.writing.report_status.read(cx).value().trim().into(),
                            label: this.writing.report_label.read(cx).value().trim().into(),
                            person: this.writing.report_person.read(cx).value().trim().into(),
                            location: this.writing.report_location.read(cx).value().trim().into(),
                        };
                        if let Some(p) = &this.project {
                            let table = p.generate_report(kind, &filter);
                            this.status_msg = format!(
                                "报告已生成：{} 行（{} ms，只读）",
                                table.rows.len(), table.generated_ms);
                            this.writing.report_table = Some(table);
                        }
                        cx.notify();
                    })))
                .child(btn(t, "report-export-md", "导出 Markdown", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_current_report("md"); cx.notify();
                    })))
                .child(btn(t, "report-export-csv", "导出 CSV", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_current_report("csv"); cx.notify();
                    })))
                .child(btn(t, "report-export-pdf", "导出 PDF", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_current_report("pdf"); cx.notify();
                    }))));
        if let Some(table) = &self.writing.report_table {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_primary).child(table.title.clone()));
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted).child(table.headers.join(" | ")));
            for row in table.rows.iter().take(30) {
                panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary).child(row.join(" | ")));
            }
            if table.rows.len() > 30 {
                panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(format!("…共 {} 行，导出文件含全部", table.rows.len())));
            }
            for note in &table.notes {
                panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.amber).child(note.clone()));
            }
        }
        panel
    }

    pub(crate) fn export_current_report(&mut self, format: &str) {
        let Some(table) = self.writing.report_table.clone() else {
            self.status_msg = "请先生成报告再导出".into();
            return;
        };
        if let Some(p) = self.project.as_mut() {
            self.status_msg = match p.export_report(&table, format) {
                Ok(path) => format!("报告已导出: {}", path.display()),
                Err(e) => format!("导出报告失败: {e}"),
            };
        }
    }

    /// R-17 notes + bookmarks (Inspector section). `kind`/`id` are
    /// the current entity; the note editor loads on demand.
    pub(crate) fn notes_bookmarks_panel(&self, t: &Tokens, cx: &mut Context<Self>,
                                       kind: &str, id: &str) -> Div {
        let mut panel = div().flex().flex_col().gap(px(space::S2))
            .child(div().h(px(1.0)).bg(t.border))
            .child(section_title(t, "笔记 Notes（与正文分开，不进导出）"));
        let key = format!("{kind}:{id}");
        if self.writing.note_loaded_for != key {
            let (kind2, id2) = (kind.to_string(), id.to_string());
            panel = panel.child(btn(t, "note-load", "载入当前条目笔记", false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let note = this.project.as_ref()
                        .map(|p| p.entity_note(&kind2, &id2)).unwrap_or_default();
                    this.writing.note_editor.update(cx, |s, cx| {
                        s.set_value(note, window, cx) });
                    this.writing.note_loaded_for = format!("{kind2}:{id2}");
                    cx.notify();
                })));
        } else {
            let (kind2, id2) = (kind.to_string(), id.to_string());
            panel = panel
                .child(div().h(px(110.0)).child(Textarea::new(&self.writing.note_editor).h_full()))
                .child(btn(t, "note-save", "保存笔记", true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let body = this.writing.note_editor.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.set_entity_note(&kind2, &id2, &body) {
                                Ok(()) => "笔记已保存（不进正文/导出）".into(),
                                Err(e) => format!("保存笔记失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
        }
        if kind == "scene" {
            panel = panel.child(section_title(t, "书签 Bookmarks（选中正文添加）"))
                .child(Input::new(&self.writing.bookmark_label))
                .child(btn(t, "bookmark-add", "为选中文字加书签", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let range = this.body_zh.read(cx).selected_range();
                        let label = this.writing.bookmark_label.read(cx).value().to_string();
                        if range.start >= range.end {
                            this.status_msg = "请先在中文正文中选中一段文字再加书签".into();
                        } else if let (Some(sid), Some(p)) =
                            (this.sel_scene.clone(), this.project.as_mut()) {
                            this.status_msg = match p.add_bookmark(
                                &sid, "zh", range.start, range.end, &label) {
                                Ok(bm) => format!("书签已添加：「{}」", bm.label),
                                Err(e) => format!("添加书签失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
            if let Some(p) = &self.project {
                for bm in p.bookmarks(id) {
                    let (bid, start, end, stale) =
                        (bm.id.clone(), bm.start, bm.end, bm.stale);
                    panel = panel.child(
                        div().flex().items_center().gap(px(space::S2))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(if stale { t.amber } else { t.text_secondary })
                                .child(format!("🔖 {}{}", bm.label,
                                    if stale { "（⚠ 偏移失效）" } else { "" })))
                            .child(btn(t, SharedString::from(format!("bm-jump-{bid}")),
                                "跳转", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if stale {
                                        this.status_msg =
                                            "该书签偏移已失效（正文改动），无法跳转".into();
                                    } else {
                                        this.body_zh.update(cx, |s, cx| {
                                            s.set_selected_range(
                                                start as usize..end as usize, cx) });
                                        this.status_msg = "已跳转到书签位置".into();
                                    }
                                    cx.notify();
                                })))
                            .child(btn(t, SharedString::from(format!("bm-del-{bid}")),
                                "删除", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        let _ = p.delete_bookmark(&bid);
                                        this.status_msg = "书签已删除".into();
                                    }
                                    cx.notify();
                                }))),
                    );
                }
            }
        }
        panel
    }

    /// R-33 data-safety panel (Settings): encrypted backup, restore
    /// drill, reminder threshold, archive.
    pub(crate) fn data_safety_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let reminder = self.project.as_ref().and_then(|p|
            p.backup_reminder(self.writing.backup_reminder_days, store::now_secs_pub()));
        let mut panel = card(t)
            .child(section_title(t, "数据安全进阶（R-33）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                "加密备份：Argon2id 派生密钥 + ChaCha20-Poly1305 加密，密码只在内存、不落盘不入日志；错误密码/损坏包拒绝且不覆盖现有项目。恢复演练把最近备份解到临时目录校验+只读打开后自动清理。"));
        if let Some(msg) = reminder {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.amber).child(format!("⏰ {msg}")));
        }
        panel = panel
            .child(field_label(t, "加密备份密码（导出/恢复/演练共用输入框）"))
            .child(Input::new(&self.writing.backup_password))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "export-encrypted", "导出加密备份包", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let pw = this.writing.backup_password.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.export_encrypted_backup(&pw) {
                                Ok(path) => format!("加密备份包已导出: {}", path.display()),
                                Err(e) => format!("加密备份失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "restore-encrypted", "用密码恢复加密包（路径填上方备份包框）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let pw = this.writing.backup_password.read(cx).value().to_string();
                        let path = this.backup_path.read(cx).value().to_string();
                        if path.trim().is_empty() {
                            this.status_msg = "请先在上方填写加密备份包路径".into();
                        } else {
                            match store::restore_encrypted_backup(
                                &this.root.clone(), std::path::Path::new(path.trim()), &pw) {
                                Ok(info) => {
                                    this.refresh_projects();
                                    this.status_msg = format!(
                                        "加密备份已恢复为新项目《{}》", info.meta.name);
                                }
                                Err(e) => this.status_msg = format!("恢复加密包失败: {e}"),
                            }
                        }
                        cx.notify();
                    })))
                .child(btn(t, "restore-drill", "运行恢复演练（最近备份）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let pw = this.writing.backup_password.read(cx).value().to_string();
                        if let Some(p) = &this.project {
                            let pw_opt = if pw.is_empty() { None } else { Some(pw.as_str()) };
                            this.writing.drill_result = match p.restore_drill_latest(pw_opt) {
                                Ok(report) => report.describe(),
                                Err(e) => format!("恢复演练失败: {e}"),
                            };
                            this.status_msg = this.writing.drill_result.clone();
                        }
                        cx.notify();
                    }))));
        if !self.writing.drill_result.is_empty() {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_secondary).child(self.writing.drill_result.clone()));
        }
        // Archive list: every project can be archived/restored.
        panel = panel.child(section_title(t, "项目归档（归档而非删除，可恢复）"));
        for info in &self.projects {
            let dir = info.dir.clone();
            let archived = info.meta.archived;
            let is_current = self.project.as_ref().map(|p| p.dir == dir).unwrap_or(false);
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!("{}{}{}", info.meta.name,
                            if archived { "（已归档）" } else { "" },
                            if is_current { "（当前打开）" } else { "" })))
                    .child(btn(t, SharedString::from(format!(
                        "archive-{}", info.meta.id)),
                        if archived { "恢复归档" } else { "归档" }, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if is_current && !archived {
                                this.status_msg =
                                    "当前打开的项目不能归档，请先切换到其他项目".into();
                            } else {
                                this.status_msg = match store::set_project_archived(
                                    &dir, !archived) {
                                    Ok(meta) => format!("项目《{}》已{}",
                                        meta.name, if archived { "恢复" } else { "归档" }),
                                    Err(e) => format!("归档操作失败: {e}"),
                                };
                                this.refresh_projects();
                            }
                            cx.notify();
                        }))),
            );
        }
        panel
    }
}
