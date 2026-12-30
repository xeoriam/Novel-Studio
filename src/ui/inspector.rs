//! Inspector panel and modal overlays (command palette, restore
//! confirmation, delete confirmation).

use super::*;

impl NovelStudio {
    pub(crate) fn inspector(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div()
            .w(px(self.inspector_w))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .p(px(space::S3))
            .bg(t.bg_panel)
            .border_l_1()
            .border_color(t.border)
            .id("inspector")
            .overflow_y_scroll();
        col = col.child(section_title(t, "Inspector"));
        // v2.0.0 context card: everything about the current
        // scene on one card (POV/location/conflict/cast/
        // annotations/progress); editing stays below.
        if matches!(self.module, Module::Manuscript | Module::Plot) {
            if let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) {
                let refs = p.scene_entity_refs(sid);
                let cast: Vec<String> = refs.iter()
                    .filter(|r| r.kind == "character")
                    .map(|r| r.name.clone()).collect();
                let ctx = crate::v2::SceneContext {
                    pov: self.scene_pov.read(cx).value().to_string(),
                    location: self.scene_location.read(cx).value().to_string(),
                    conflict: self.scene_conflict.read(cx).value().to_string(),
                    referenced_characters: cast,
                    foreshadow: Vec::new(),
                    annotation_count: p.annotations(sid).len(),
                    word_count: count_words(&self.body_zh.read(cx).value()),
                    target_words: 0,
                };
                let lines = crate::v2::context_card_lines(&ctx);
                if !lines.is_empty() {
                    let mut card_el = card(t)
                        .child(section_title(t, "当前场景"));
                    for (k, v) in lines {
                        card_el = card_el.child(
                            div().flex().gap(px(space::S2))
                                .child(div().w(px(56.0))
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted).child(k))
                                .child(div().flex_1()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_primary).child(v)),
                        );
                    }
                    col = col.child(card_el);
                }
            }
        }
        match self.module {
            Module::Manuscript | Module::Plot => {
                col = col.child(fold_header(t, cx, "inspector:chapter",
                    self.section_open("inspector:chapter"), None));
                if self.section_open("inspector:chapter") {
                col = col
                    .child(field_label(t, "章节标题（选中场景所属章）"))
                    .child(Input::new(&self.chapter_title))
                    .child(
                        btn(t, "rename-chapter", "重命名章节", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                let title = this.chapter_title.read(cx).value().to_string();
                                if let (Some(cid), Some(p)) =
                                    (this.sel_chapter.clone(), this.project.as_mut())
                                {
                                    if !title.trim().is_empty() {
                                        let _ = p.rename_chapter(&cid, title.trim());
                                        this.status_msg = "章节已重命名".into();
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(div().h(px(1.0)).bg(t.border));
                }
                let words_zh = count_words(&self.body_zh.read(cx).value());
                let total = self
                    .project
                    .as_ref()
                    .map(|p| p.stats().total_words)
                    .unwrap_or(0);
                col = col
                    .child(field_label(t, "场景 POV 人物"))
                    .child(Input::new(&self.scene_pov))
                    .child(field_label(t, "场景地点"))
                    .child(Input::new(&self.scene_location))
                    .child(field_label(t, "核心冲突"))
                    .child(Input::new(&self.scene_conflict))
                    .child(
                        btn(t, "save-scene-meta", "保存场景信息", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                if let (Some(cid), Some(sid), Some(p)) = (
                                    this.sel_chapter.clone(),
                                    this.sel_scene.clone(),
                                    this.project.as_mut(),
                                ) {
                                    if let Some(mut sc) =
                                        p.scenes(&cid).into_iter().find(|s| s.id == sid)
                                    {
                                        sc.pov = this.scene_pov.read(cx).value().to_string();
                                        sc.location =
                                            this.scene_location.read(cx).value().to_string();
                                        sc.conflict =
                                            this.scene_conflict.read(cx).value().to_string();
                                        let _ = p.update_scene_meta(&sc);
                                        this.status_msg = "场景信息已保存".into();
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(div().h(px(1.0)).bg(t.border))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .child(format!("本场景 {words_zh} 字 · 全书 {total} 字")),
                    )
                    .child(div().h(px(1.0)).bg(t.border))
                    .child(section_title(t, "本场景引用 Entity References"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child("正文中写 @人物名 / #设定名 为显式引用；已有人物/设定名出现也会自动识别计数。点击跳转。"));
                if let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) {
                    let refs = p.scene_entity_refs(sid);
                    if refs.is_empty() {
                        col = col.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                            .child("本场景尚未引用人物/设定/地点/事件。"));
                    }
                    for r in refs {
                        let (kind, rid) = (r.kind.clone(), r.id.clone());
                        let label = format!("{} {} ×{}{}",
                            match r.kind.as_str() {
                                "character" => "@人物",
                                "location" => "⌖地点",
                                "event" => "◷事件",
                                _ => "#设定",
                            },
                            r.name, r.count,
                            if r.explicit > 0 { format!("（显式 {}）", r.explicit) } else { String::new() });
                        col = col.child(
                            div().id(SharedString::from(format!("ref-{}-{}", r.kind, r.id)))
                                .px(px(space::S2)).py(px(space::S1)).rounded(px(radius::SM))
                                .cursor_pointer().hover(|s| s.bg(t.bg_hover))
                                .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    match kind.as_str() {
                                        "character" => {
                                            this.module = Module::Characters;
                                            this.open_character(rid.clone(), window, cx);
                                        }
                                        "event" => {
                                            this.module = Module::Timeline;
                                            this.open_event(rid.clone(), window, cx);
                                        }
                                        _ => {
                                            this.module = Module::World;
                                            this.open_world(rid.clone(), window, cx);
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child(label),
                        );
                    }
                }
            }
            Module::Characters => {
                if let (Some(p), Some(id)) = (&self.project, &self.sel_character) {
                    if let Some(c) = p.characters().into_iter().find(|c| &c.id == id) {
                        let appearances = p.character_appearances(&c.name);
                        col = col
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::LG)))
                                    .text_color(t.text_primary)
                                    .child(c.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_secondary)
                                    .child(format!("出场章节：{}", appearances.join("、"))),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted)
                                    .child("关系图在 Characters 页顶部；结构化关系在人物详情中增删。"),
                            );
                    }
                }
            }
            Module::Ai => {
                col = col.child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child("上下文：当前场景。AI 输出区分事实/推导/建议，重要事实须标注来源；生成内容不会自动成为正式设定。引用在 Citation Panel 溯源列出。"),
                );
            }
            _ => {
                if let Some(p) = &self.project {
                    let stats = p.stats();
                    col = col
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(p.meta.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "{} 字 · {} 章 · {} 人物 · {} 设定",
                                    stats.total_words,
                                    stats.chapter_count,
                                    stats.character_count,
                                    stats.world_count
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                .text_color(t.text_muted)
                                .child(format!("最后编辑 {}", format_time(stats.last_edited))),
                        );
                }
            }
        }
        // v0.8.0 R-03 metadata, folded by default (v1.3.0).
        col = col.child(fold_header(t, cx, "inspector:metadata",
            self.section_open("inspector:metadata"), None));
        if self.section_open("inspector:metadata") {
            col = col.child(self.inspector_metadata(t, cx));
        }
        // v0.8.1 R-17: notes + bookmarks for the current entity.
        let note_target: Option<(&str, String)> = match self.module {
            Module::Characters => self.sel_character.clone().map(|id| ("character", id)),
            Module::World => self.sel_world.clone().map(|id| ("world", id)),
            _ => self.sel_scene.clone().map(|id| ("scene", id)),
        };
        if let Some((kind, id)) = note_target {
            col = col.child(fold_header(t, cx, "inspector:notes",
                self.section_open("inspector:notes"), None));
            if self.section_open("inspector:notes") {
                col = col.child(self.notes_bookmarks_panel(t, cx, kind, &id));
            }
        }
        col
    }

    /// Project-lock prompt (v0.7.1, R-31): another instance holds the
    /// project. Offer read-only / copy / takeover (two-step confirm).
    pub(crate) fn lock_overlay(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let Some((dir, msg)) = &self.lock_prompt else {
            return div().into_any_element();
        };
        let dir = dir.clone();
        let msg = msg.clone();
        let armed = self.takeover_armed;
        let panel = div()
            .w(px(520.0))
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border)
            .child(div().text_size(px(crate::theme::scaled_text(text_size::LG))).text_color(t.text_primary)
                .child("项目已被另一个实例打开"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_secondary)
                .child(msg))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_secondary)
                .child("请选择：只读打开（可看不可改）、打开副本（复制一份独立编辑）、或强制接管。接管有风险：若另一实例其实还在写，接管后会有双写者直到它退出。"))
            .child(
                div().flex().gap(px(space::S2)).flex_wrap()
                    .child(btn(t, "lock-readonly", "只读打开", true).on_click(cx.listener({
                        let dir = dir.clone();
                        move |this, _, window, cx| {
                            match Project::open_read_only(&dir) {
                                Ok(p) => { this.lock_prompt = None; this.adopt_project(p, window, cx); }
                                Err(e) => this.status_msg = format!("只读打开失败: {e}"),
                            }
                            cx.notify();
                        }
                    })))
                    .child(btn(t, "lock-copy", "打开副本", false).on_click(cx.listener({
                        let dir = dir.clone();
                        move |this, _, window, cx| {
                            let dest = Project::suggested_copy_dir(&dir);
                            match Project::open_copy(&dir, &dest) {
                                Ok(p) => {
                                    this.lock_prompt = None;
                                    this.refresh_projects();
                                    this.adopt_project(p, window, cx);
                                }
                                Err(e) => this.status_msg = format!("打开副本失败: {e}"),
                            }
                            cx.notify();
                        }
                    })))
                    .child(btn(t, "lock-takeover",
                        if armed { "确认强制接管（有双写风险）" } else { "强制接管…" },
                        false).on_click(cx.listener({
                        let dir = dir.clone();
                        move |this, _, window, cx| {
                            if !this.takeover_armed {
                                this.takeover_armed = true;
                                cx.notify();
                                return;
                            }
                            match Project::open_takeover(&dir) {
                                Ok(p) => { this.lock_prompt = None; this.takeover_armed = false; this.adopt_project(p, window, cx); }
                                Err(e) => this.status_msg = format!("接管失败: {e}"),
                            }
                            cx.notify();
                        }
                    })))
                    .child(btn(t, "lock-cancel", "取消", false).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.lock_prompt = None;
                            this.takeover_armed = false;
                            cx.notify();
                        },
                    ))),
            );
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x00000066))
            .child(panel)
            .into_any_element()
    }

    /// Shortcut cheat sheet (v0.7.1, R-36 minimal): Ctrl+/ toggles,
    /// rows reflect the user's current keybinding configuration.
    pub(crate) fn help_overlay(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        if !self.help_open {
            return div().into_any_element();
        }
        let mut panel = div()
            .w(px(460.0))
            .max_h(px(560.0))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border)
            .child(
                div().text_size(px(crate::theme::scaled_text(text_size::LG))).text_color(t.text_primary)
                    .child("快捷键速查 Keyboard Shortcuts"),
            )
            .child(
                div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child("以下为当前生效绑定（Settings 里改过会同步显示）；Esc 关闭。"),
            );
        for (_cmd, label, binding) in effective_keybindings(&self.keybindings) {
            panel = panel.child(
                div().flex().justify_between()
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_secondary).child(label))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_primary).child(binding)),
            );
        }
        for (label, binding) in [
            ("切换模块 Dashboard…AI Assistant", "ctrl+1 … ctrl+8"),
            ("关闭浮层 / 退出专注模式", "esc"),
            ("撤销 / 重做（编辑器内）", "ctrl+z / ctrl+shift+z"),
            ("导航后退 / 前进", "alt+← / alt+→"),
            ("快速打开（@人物 #设定 /命令）", "ctrl+p"),
            ("当前场景查找（就地浮层）", "ctrl+f"),
            ("右键菜单（全对象）", "右键 · ↑↓ 选择 · Enter 执行 · Esc 关闭"),
            ("多光标 / 列选（正文）", "Alt+点击加光标 · Alt+Shift 拖拽列选"),
            ("拖拽选中文字", "选区内拖动移动 · Ctrl 拖动复制"),
            ("选区浮条", "选中正文后浮现（格式 / AI / 批注）"),
        ] {
            panel = panel.child(
                div().flex().justify_between()
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_secondary).child(label))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_primary).child(binding)),
            );
        }
        panel = panel.child(
            div().flex().justify_end().child(
                btn(t, "help-close", "关闭", true).on_click(cx.listener(
                    |this, _, _, cx| { this.help_open = false; cx.notify(); },
                )),
            ),
        );
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x00000066))
            .child(panel)
            .into_any_element()
    }

    pub(crate) fn palette_overlay(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        if !self.palette_open {
            return div().into_any_element();
        }
        // v3.1.0: palette reads the same command registry as
        // the context menus (labels/shortcuts同源).
        let query0 = self.palette_input.read(cx).value().to_string();
        let commands: Vec<(&'static str, &'static str, &'static str)> =
            crate::commands::palette_commands(&query0)
                .into_iter()
                .map(|s| (s.id, s.label, s.shortcut))
                .collect();
        let mut panel = div()
            .w(px(560.0))
            .max_h(px(480.0))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .bg(t.bg_panel)
            .border_1()
            .border_color(t.border)
            .child(Input::new(&self.palette_input));
        if !self.recent.is_empty() {
            panel = panel.child(
                div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child("最近访问 Recent"),
            );
            for (key, title) in self.recent.iter().take(6) {
                let (key, title) = (key.clone(), title.clone());
                let title_label = title.clone();
                let pinned = self.pinned_keys.contains(&key);
                panel = panel.child(
                    div()
                        .id(SharedString::from(format!("recent-{key}")))
                        .px(px(space::S2)).py(px(space::S1))
                        .rounded(px(radius::SM)).cursor_pointer()
                        .hover(|s| s.bg(t.bg_hover))
                        .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_by_tab_key(&key, &title, window, cx);
                        }))
                        .child(format!("{}{}", if pinned { "📌 " } else { "" }, title_label)),
                );
            }
        }
        for (cmd_id, label, shortcut) in commands {
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("cmd-{cmd_id}")))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S2))
                    .py(px(space::S1))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.palette_open = false;
                        this.run_palette_command(cmd_id, window, cx);
                        cx.notify();
                    }))
                    .child(
                        div().flex_1()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(shortcut),
                    ),
            );
        }
        // v0.8.1 R-35 quick open: fuzzy scene/character/world +
        // @人物 / #设定 / /命令 prefixes (Ctrl+P).
        let query = self.palette_input.read(cx).value().to_string();
        panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
            .child("快速打开：标题模糊搜索；@人物 · #设定 · /命令；输入区名可展开折叠区"));
        // v1.3.0: folded sections stay reachable from the palette:
        // searching a section title jumps to its page and expands it.
        for spec in crate::presentation::search(&query).into_iter().take(6) {
            let (key, page) = (spec.key, spec.page);
            panel = panel.child(
                div().id(SharedString::from(format!("fold-cmd-{key}")))
                    .px(px(space::S2)).py(px(space::S1))
                    .rounded(px(radius::SM)).cursor_pointer()
                    .hover(|s| s.bg(t.bg_hover))
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.module = match page {
                            "manuscript" => Module::Manuscript,
                            "characters" => Module::Characters,
                            "world" => Module::World,
                            "plot" => Module::Plot,
                            "timeline" => Module::Timeline,
                            "knowledge" => Module::Knowledge,
                            "ai" => Module::Ai,
                            "settings" => Module::Settings,
                            "workbench" => Module::Workbench,
                            "professional" => Module::Professional,
                            _ => Module::Dashboard,
                        };
                        this.open_section(key);
                        this.palette_open = false;
                        cx.notify();
                    }))
                    .child(format!("展开「{}」· {}", spec.title, spec.hint)),
            );
        }
        let quick_hits = self.project.as_ref()
            .map(|p| p.quick_open(&query, 12)).unwrap_or_default();
        for (i, hit) in quick_hits.into_iter().enumerate() {
            let hit_label = format!("{} — {}", hit.title, hit.subtitle);
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("palette-hit-{i}")))
                    .px(px(space::S2))
                    .py(px(space::S1))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.bg_hover))
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        match hit.kind.as_str() {
                            "command" => this.run_quick_command(&hit.id, window, cx),
                            "character" => {
                                this.module = Module::Characters;
                                this.open_character(hit.id.clone(), window, cx);
                                this.palette_open = false;
                            }
                            "world" => {
                                this.module = Module::World;
                                this.open_world(hit.id.clone(), window, cx);
                                this.palette_open = false;
                            }
                            _ => {
                                this.module = Module::Manuscript;
                                this.open_scene(hit.chapter_id.clone(),
                                    hit.id.clone(), hit.title.clone(), window, cx);
                                this.palette_open = false;
                            }
                        }
                        cx.notify();
                    }))
                    .child(hit_label),
            );
        }
        // Recently closed tabs can be restored (R-35).
        if !self.writing.closed_tabs.is_empty() {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted).child("最近关闭的标签（点击恢复）"));
            for (i, (kind, title)) in self.writing.closed_tabs.iter().take(6).enumerate() {
                let (kind, title) = (kind.clone(), title.clone());
                let title_label = title.clone();
                panel = panel.child(
                    div().id(SharedString::from(format!("closed-tab-{i}")))
                        .px(px(space::S2)).py(px(space::S1))
                        .rounded(px(radius::SM)).cursor_pointer()
                        .hover(|s| s.bg(t.bg_hover))
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.writing.closed_tabs.retain(|(k, _)| k != &kind);
                            match &kind {
                                TabKind::Scene { chapter_id, scene_id } => {
                                    this.module = Module::Manuscript;
                                    this.open_scene(chapter_id.clone(),
                                        scene_id.clone(), title.clone(), window, cx);
                                }
                                TabKind::Character { id } => {
                                    this.module = Module::Characters;
                                    this.open_character(id.clone(), window, cx);
                                }
                                TabKind::World { id } => {
                                    this.module = Module::World;
                                    this.open_world(id.clone(), window, cx);
                                }
                            }
                            this.palette_open = false;
                            cx.notify();
                        }))
                        .child(format!("↩ {title_label}")),
                );
            }
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .pt(px(90.0))
            .bg(gpui::black().opacity(0.45))
            .id("palette-overlay")
            .on_click(cx.listener(|this, _, _, cx| {
                this.palette_open = false;
                cx.notify();
            }))
            .child(panel)
            .into_any_element()
    }

    pub(crate) fn restore_overlay(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(version_id) = &self.confirm_restore else {
            return div().into_any_element();
        };
        let version_id = version_id.clone();
        // Read-only restore preview (v0.7.1): show what will change
        // before anything is replaced.
        let preview = self.project.as_ref()
            .and_then(|p| p.restore_preview(&version_id).ok());
        let (preview_line, identical) = match &preview {
            Some(pv) if pv.identical => ("与当前稿完全相同，无需恢复。".to_string(), true),
            Some(pv) => (format!(
                "只读预览：当前 {} 字 → 恢复后 {} 字（{:+} 字），备注「{}」。确认后才替换，当前稿会先自动快照，可撤销。",
                pv.current_words, pv.restored_words, pv.word_delta, pv.note
            ), false),
            None => ("当前稿会先自动快照，恢复后仍可再恢复回来，不会丢稿。".to_string(), false),
        };
        let mut diff_lines: Vec<(char, String)> = Vec::new();
        if let Some(pv) = &preview {
            diff_lines = pv.diff.iter().filter(|(tag, _)| *tag != ' ')
                .take(12).cloned().collect();
        }
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.45))
            .child(
                div()
                    .w(px(520.0))
                    .flex()
                    .flex_col()
                    .gap(px(space::S3))
                    .p(px(space::S4))
                    .rounded(px(radius::LG))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border)
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::LG))).text_color(t.text_primary)
                        .child("恢复版本历史中的快照？"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_secondary)
                        .child(preview_line))
                    .children(diff_lines.into_iter().map(|(tag, line)| {
                        let color = match tag { '-' => t.red, '+' => t.green, _ => t.text_muted };
                        div().text_size(px(crate::theme::scaled_text(text_size::SM))).font_family(font::MONO)
                            .text_color(color).child(format!("{tag} {line}"))
                    }))
                    .child(
                        div().flex().gap(px(space::S2)).justify_end()
                            .child(btn(t, "restore-cancel", "取消", false).on_click(cx.listener(
                                |this, _, _, cx| { this.confirm_restore = None; cx.notify(); },
                            )))
                            .child(btn(t, "restore-confirm",
                                if identical { "与当前稿相同" } else { "确认恢复" }, !identical)
                                .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if identical {
                                        this.confirm_restore = None;
                                        cx.notify();
                                        return;
                                    }
                                    this.confirm_restore = None;
                                    if let Some(p) = this.project.as_mut() {
                                        match p.restore_scene_version(&version_id) {
                                            Ok((lang, body)) => {
                                                if lang == "en" {
                                                    this.body_en.update(cx, |s, cx| s.set_value(body, window, cx));
                                                } else {
                                                    this.body_zh.update(cx, |s, cx| s.set_value(body, window, cx));
                                                }
                                                this.status_msg = "已恢复快照（恢复前稿已另存快照）".into();
                                            }
                                            Err(e) => this.status_msg = format!("恢复失败: {e}"),
                                        }
                                    }
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn confirm_overlay(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(target) = &self.confirm_delete else {
            return div().into_any_element();
        };
        let label = match target.split(':').next().unwrap_or("") {
            "chapter" => "删除此章节及其全部场景？将移入回收站，可恢复。",
            "scene" => "删除此场景？将移入回收站，可恢复。",
            "character" => "删除此人物档案？将移入回收站，可恢复。",
            "world" => "删除此设定条目？将移入回收站，可恢复。",
            "event" => "删除此时间线事件？",
            "term" => "删除此术语？",
            "research" => "删除此 Research 条目？将移入回收站，可恢复。",
            _ => "确认删除？",
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.45))
            .child(
                div()
                    .w(px(380.0))
                    .flex()
                    .flex_col()
                    .gap(px(space::S3))
                    .p(px(space::S4))
                    .rounded(px(radius::LG))
                    .bg(t.bg_panel)
                    .border_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::LG)))
                            .text_color(t.text_primary)
                            .child("危险操作确认"),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_secondary)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .justify_end()
                            .child(
                                btn(t, "confirm-cancel", "取消", false).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.confirm_delete = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .id("confirm-delete")
                                    .px(px(space::S3))
                                    .py(px(space::S1 + 2.0))
                                    .rounded(px(radius::MD))
                                    .bg(t.red)
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.bg_app)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(target) = this.confirm_delete.take() {
                                            let mut parts = target.splitn(2, ':');
                                            let kind = parts.next().unwrap_or("").to_string();
                                            let id = parts.next().unwrap_or("").to_string();
                                            if let Some(p) = this.project.as_mut() {
                                                match kind.as_str() {
                                                    "chapter" => {
                                                        let _ = p.delete_chapter(&id);
                                                    }
                                                    "scene" => {
                                                        let _ = p.delete_scene(&id);
                                                    }
                                                    "character" => {
                                                        let _ = p.delete_character(&id);
                                                        this.sel_character = None;
                                                    }
                                                    "world" => {
                                                        let _ = p.delete_world_entry(&id);
                                                        this.sel_world = None;
                                                    }
                                                    "event" => {
                                                        let _ = p.delete_timeline_event(&id);
                                                        this.sel_event = None;
                                                    }
                                                    "research" => {
                                                        let _ = p.delete_research_item(&id);
                                                        if this.sup.research_sel.as_deref()
                                                            == Some(id.as_str())
                                                        {
                                                            this.sup.research_sel = None;
                                                        }
                                                    }
                                                    "term" => {
                                                        let _ = p.delete_term(&id);
                                                        if this.sel_term.as_deref()
                                                            == Some(id.as_str())
                                                        {
                                                            this.sel_term = None;
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                            }
                                            this.tabs.retain(|tab| match &tab.kind {
                                                TabKind::Scene { scene_id, .. } => *scene_id != id,
                                                TabKind::Character { id: cid } => *cid != id,
                                                TabKind::World { id: wid } => *wid != id,
                                            });
                                            if matches!(kind.as_str(), "chapter" | "scene" | "character" | "world") {
                                                if let Some(p) = &this.project {
                                                    if let Some(item) = p.trash_items().into_iter().next() {
                                                        this.last_deleted = Some((item.id, item.title));
                                                    }
                                                }
                                            }
                                            this.select_first_scene(window, cx);
                                            this.status_msg = "已移入回收站（状态栏可撤销，Settings 可恢复/彻底删除）".into();
                                        }
                                        cx.notify();
                                    }))
                                    .child("确认删除"),
                            ),
                    ),
            )
            .into_any_element()
    }
}
