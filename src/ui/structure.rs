//! Structure skeleton UI (v0.8.0 upper half): unified Binder +
//! Collections panel in the Explorer (R-01/R-02), Inspector
//! metadata + custom fields (R-03), Outliner table in Plot (R-07).
//! All writes go through the store layer, which enforces the
//! read-only guard; errors surface in the status bar.

use super::*;
use crate::store::{
    BinderEntry, BinderFolder, BulkChange, OutlinerConfig, OutlinerQuery, SmartCondition,
    BINDER_GROUPS, CUSTOM_FIELD_TYPES, LABEL_COLORS, OUTLINER_COLUMNS, SMART_FIELDS, SMART_OPS,
};

pub(crate) fn parse_label_color(hex: &str, fallback: Hsla) -> Hsla {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            return rgb(v).into();
        }
    }
    fallback
}

fn small_btn(t: &Tokens, id: String, label: String, primary: bool) -> Stateful<Div> {
    btn(t, SharedString::from(id), label, primary)
}

impl NovelStudio {
    pub(crate) fn load_meta_inputs(&mut self, kind: &str, id: &str,
                                   window: &mut Window, cx: &mut Context<Self>) {
        let meta = self.project.as_ref().map(|p| p.entity_meta(kind, id));
        let Some(meta) = meta else { return };
        let mut set = |e: &Entity<InputState>, v: String, cx: &mut Context<Self>| {
            e.update(cx, |s, cx| s.set_value(v, window, cx));
        };
        set(&self.meta_synopsis, meta.synopsis.clone(), cx);
        set(&self.meta_status, meta.status.clone(), cx);
        set(&self.meta_label, meta.label.clone(), cx);
        set(&self.meta_label_color, meta.label_color.clone(), cx);
        set(&self.meta_target_words,
            if meta.target_words > 0 { meta.target_words.to_string() } else { String::new() }, cx);
        set(&self.meta_completion,
            if meta.completion_manual >= 0 { meta.completion_manual.to_string() } else { String::new() }, cx);
        set(&self.meta_notes, meta.notes.clone(), cx);
        set(&self.meta_characters, meta.characters_present.clone(), cx);
    }

    /// Entity the Inspector metadata section edits, by module.
    fn meta_target(&self) -> Option<(&'static str, String)> {
        match self.module {
            Module::Manuscript | Module::Plot => {
                self.sel_scene.clone().map(|id| ("scene", id))
            }
            Module::Characters => self.sel_character.clone().map(|id| ("character", id)),
            Module::World => self.sel_world.clone().map(|id| ("world", id)),
            Module::Timeline => self.sel_event.clone().map(|id| ("event", id)),
            Module::Knowledge => self.sel_term.clone().map(|id| ("term", id)),
            _ => None,
        }
    }

    fn structure_status(&mut self, result: anyhow::Result<String>, ok_prefix: &str) {
        self.status_msg = match result {
            Ok(msg) => if msg.is_empty() { ok_prefix.to_string() } else { msg },
            Err(e) => format!("操作失败: {e}"),
        };
    }

    /// Shared bulk-edit bar (Binder + Outliner, R-03): text inputs
    /// for status/label/POV (empty = unchanged), compile toggles,
    /// one-step undo.
    pub(crate) fn bulk_bar(&self, t: &Tokens, cx: &mut Context<Self>,
                           entries: Vec<(String, String)>, prefix: &str) -> Div {
        let undo_desc = self.project.as_ref().and_then(|p| p.bulk_undo_description());
        let mut bar = div().flex().flex_col().gap(px(space::S1))
            .p(px(space::S2)).rounded(px(radius::MD))
            .bg(t.bg_card).border_1().border_color(t.border)
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                .child(format!("已选 {} 项 · 批量修改（留空不改）", entries.len())))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(div().w(px(110.0)).child(Input::new(&self.batch_status)))
                .child(div().w(px(110.0)).child(Input::new(&self.batch_label)))
                .child(div().w(px(110.0)).child(Input::new(&self.batch_pov))));
        let e1 = entries.clone();
        let e2 = entries.clone();
        let e3 = entries;
        bar = bar.child(div().flex().gap(px(space::S1)).flex_wrap()
            .child(small_btn(t, format!("{prefix}-bulk-apply"), "批量改状态/标签/POV".into(), true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_bulk_ui(e1.clone(), None, cx);
                    cx.notify();
                })))
            .child(small_btn(t, format!("{prefix}-bulk-compile-in"), "设编译包含".into(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_bulk_ui(e2.clone(), Some(true), cx);
                    cx.notify();
                })))
            .child(small_btn(t, format!("{prefix}-bulk-compile-out"), "设编译排除".into(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_bulk_ui(e3.clone(), Some(false), cx);
                    cx.notify();
                }))));
        if let Some(desc) = undo_desc {
            bar = bar.child(small_btn(t, format!("{prefix}-bulk-undo"),
                format!("撤销批量修改（{desc}）"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let result = this.project.as_mut()
                        .map(|p| p.undo_last_bulk())
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已撤销批量修改");
                    cx.notify();
                })));
        }
        bar
    }

    fn apply_bulk_ui(&mut self, entries: Vec<(String, String)>,
                     compile: Option<bool>, cx: &mut Context<Self>) {
        let text = |e: &Entity<InputState>, cx: &mut Context<Self>| {
            let v = e.read(cx).value().to_string();
            if v.trim().is_empty() { None } else { Some(v.trim().to_string()) }
        };
        let change = BulkChange {
            status: text(&self.batch_status, cx),
            label: text(&self.batch_label, cx),
            label_color: None,
            pov: text(&self.batch_pov, cx),
            compile_include: compile,
        };
        if change.is_empty() {
            self.status_msg = "批量修改：先填写状态/标签/POV 之一，或用编译开关按钮".into();
            return;
        }
        let result = self.project.as_mut()
            .map(|p| p.bulk_update_meta(&entries, &change)
                .map(|n| format!("已批量修改 {n} 项（可一次撤销）")))
            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
        self.structure_status(result, "批量修改完成");
    }

    /// Inspector metadata section (R-03).
    pub(crate) fn inspector_metadata(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut col = div().flex().flex_col().gap(px(space::S2));
        let Some((kind, id)) = self.meta_target() else { return col };
        let Some(p) = &self.project else { return col };
        let meta = p.entity_meta(kind, &id);
        let kind_label = match kind {
            "scene" => "场景", "character" => "人物", "world" => "设定",
            "event" => "时间线事件", "term" => "术语", _ => kind,
        };
        col = col.child(div().h(px(1.0)).bg(t.border))
            .child(section_title(t, &format!("元数据 Metadata · {kind_label}")))
            .child(field_label(t, "摘要 Synopsis"))
            .child(Input::new(&self.meta_synopsis))
            .child(field_label(t, "状态 Status（项目级可自定义）"))
            .child(div().flex().gap(px(space::S1))
                .child(div().flex_1().child(Input::new(&self.meta_status)))
                .child(small_btn(t, "meta-status-cycle".into(), "切换状态".into(), false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(p) = &this.project {
                            let list = p.status_list();
                            let cur = this.meta_status.read(cx).value().to_string();
                            let next = list.iter().position(|s| *s == cur)
                                .map(|i| list[(i + 1) % list.len()].clone())
                                .unwrap_or_else(|| list[0].clone());
                            this.meta_status.update(cx, |s, cx| {
                                s.set_value(next, window, cx);
                            });
                        }
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S1))
                .child(div().flex_1().child(Input::new(&self.new_status)))
                .child(small_btn(t, "meta-status-add".into(), "添加状态".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.new_status.read(cx).value().to_string();
                        let result = this.project.as_mut()
                            .map(|p| p.add_status(&name)
                                .map(|l| format!("状态列表：{}", l.join(" / "))))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "状态已添加");
                        cx.notify();
                    })))
                .child(small_btn(t, "meta-status-remove".into(), "删除当前状态".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.meta_status.read(cx).value().to_string();
                        let result = this.project.as_mut()
                            .map(|p| p.remove_status(&name)
                                .map(|l| format!("状态列表：{}", l.join(" / "))))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "状态已删除");
                        cx.notify();
                    }))))
            .child(field_label(t, "标签 Label / 颜色"))
            .child(div().flex().gap(px(space::S1)).items_center()
                .child(div().w(px(12.0)).h(px(12.0)).rounded(px(6.0))
                    .bg(parse_label_color(&meta.label_color, t.accent)))
                .child(div().flex_1().child(Input::new(&self.meta_label)))
                .child(div().w(px(86.0)).child(Input::new(&self.meta_label_color)))
                .child(small_btn(t, "meta-color-cycle".into(), "换色".into(), false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let cur = this.meta_label_color.read(cx).value().to_string();
                        let next = LABEL_COLORS.iter().position(|c| *c == cur)
                            .map(|i| LABEL_COLORS[(i + 1) % LABEL_COLORS.len()])
                            .unwrap_or(LABEL_COLORS[0]);
                        this.meta_label_color.update(cx, |s, cx| {
                            s.set_value(next.to_string(), window, cx);
                        });
                        cx.notify();
                    }))));
        if kind == "scene" {
            let words = count_words(&p.read_scene_body(&id, "zh"));
            let completion = store::completion_percent(
                words, meta.target_words, meta.completion_manual);
            let timeline_title = p.timeline_events().into_iter()
                .find(|e| e.id == meta.timeline_event_id)
                .map(|e| e.title).unwrap_or_else(|| "无".into());
            col = col
                .child(field_label(t, "目标字数 / 完成度%（留空按字数算）"))
                .child(div().flex().gap(px(space::S1))
                    .child(div().flex_1().child(Input::new(&self.meta_target_words)))
                    .child(div().flex_1().child(Input::new(&self.meta_completion))))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(format!("本场景 {words} 字 · 完成度 {completion}%")))
                .child(field_label(t, "出场人物（逗号分隔，正文提及自动补充）"))
                .child(Input::new(&self.meta_characters))
                .child(field_label(t, "备注 Notes"))
                .child(Input::new(&self.meta_notes))
                .child(div().flex().gap(px(space::S1)).flex_wrap()
                    .child(small_btn(t, "meta-timeline-cycle".into(),
                        format!("时间线事件：{timeline_title}（切换）"), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some((kind, id)) = this.meta_target() {
                                if let Some(p) = this.project.as_mut() {
                                    let events = p.timeline_events();
                                    let mut meta = p.entity_meta(kind, &id);
                                    let cur = events.iter()
                                        .position(|e| e.id == meta.timeline_event_id);
                                    meta.timeline_event_id = match cur {
                                        None => events.first()
                                            .map(|e| e.id.clone()).unwrap_or_default(),
                                        Some(i) if i + 1 < events.len() =>
                                            events[i + 1].id.clone(),
                                        Some(_) => String::new(),
                                    };
                                    let result = p.save_entity_meta(&meta)
                                        .map(|()| "时间线关联已更新".to_string());
                                    this.structure_status(result, "已更新");
                                }
                            }
                            cx.notify();
                        })))
                    .child(small_btn(t, "meta-compile-toggle".into(),
                        if meta.compile_include { "编译包含 ✓（点击排除）".into() }
                        else { "编译排除 —（点击包含）".into() },
                        meta.compile_include)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some((kind, id)) = this.meta_target() {
                                if let Some(p) = this.project.as_mut() {
                                    let mut meta = p.entity_meta(kind, &id);
                                    meta.compile_include = !meta.compile_include;
                                    let on = meta.compile_include;
                                    let result = p.save_entity_meta(&meta).map(|()|
                                        if on { "已设为编译包含".into() }
                                        else { "已设为编译排除（导出时跳过）".into() });
                                    this.structure_status(result, "已更新");
                                }
                            }
                            cx.notify();
                        }))));
        }
        col = col.child(small_btn(t, "meta-save".into(), "保存元数据".into(), true)
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_meta_from_inputs(cx);
                cx.notify();
            })));
        // Custom fields (R-03)
        let defs: Vec<_> = p.custom_field_defs().into_iter()
            .filter(|d| d.applies_to == "all" || d.applies_to == kind).collect();
        col = col.child(div().h(px(1.0)).bg(t.border))
            .child(section_title(t, "自定义字段 Custom Fields"));
        if defs.is_empty() {
            col = col.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("暂无适用于当前类型的字段，在下方新建（文本/数字/日期/下拉/多选）。"));
        } else {
            let sel = self.custom_field_sel.clone()
                .and_then(|sid| defs.iter().find(|d| d.id == sid).cloned())
                .unwrap_or_else(|| defs[0].clone());
            let value = p.custom_field_value(&sel.id, kind, &id);
            let type_label = CUSTOM_FIELD_TYPES.iter()
                .find(|(k, _)| *k == sel.field_type).map(|(_, l)| *l).unwrap_or("");
            let def_ids: Vec<String> = defs.iter().map(|d| d.id.clone()).collect();
            let sel_id = sel.id.clone();
            col = col
                .child(small_btn(t, "custom-field-cycle".into(),
                    format!("字段：{}（{}）{}（切换）", sel.name, type_label,
                        if sel.options.is_empty() { String::new() }
                        else { format!(" 选项 {}", sel.options.join("/")) }), false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let cur = def_ids.iter().position(|d| *d == sel_id).unwrap_or(0);
                        let next = def_ids[(cur + 1) % def_ids.len()].clone();
                        this.custom_field_sel = Some(next.clone());
                        if let (Some(p), Some((kind, id))) =
                            (&this.project, this.meta_target()) {
                            let v = p.custom_field_value(&next, kind, &id);
                            this.custom_field_value.update(cx, |s, cx| {
                                s.set_value(v, window, cx);
                            });
                        }
                        cx.notify();
                    })))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(format!("当前值：{}", if value.is_empty() { "（未设置）" } else { &value })))
                .child(div().flex().gap(px(space::S1))
                    .child(div().flex_1().child(Input::new(&self.custom_field_value)))
                    .child(small_btn(t, "custom-field-save".into(), "保存字段值".into(), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let value = this.custom_field_value.read(cx).value().to_string();
                            let target = this.meta_target();
                            let result = match (this.project.as_mut(), target,
                                                this.custom_field_sel.clone()) {
                                (Some(p), Some((kind, id)), Some(fid)) =>
                                    p.set_custom_field_value(&fid, kind, &id, &value)
                                        .map(|()| "自定义字段已保存".to_string()),
                                (Some(p), Some((kind, id)), None) => {
                                    match p.custom_field_defs().into_iter()
                                        .find(|d| d.applies_to == "all" || d.applies_to == kind) {
                                        Some(def) => p.set_custom_field_value(
                                            &def.id, kind, &id, &value)
                                            .map(|()| "自定义字段已保存".to_string()),
                                        None => Err(anyhow::anyhow!("没有自定义字段")),
                                    }
                                }
                                _ => Err(anyhow::anyhow!("无项目或未选中条目")),
                            };
                            this.structure_status(result, "已保存");
                            cx.notify();
                        })))
                    .child(small_btn(t, "custom-field-delete".into(), "删除字段".into(), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let result = match (this.project.as_mut(),
                                                this.custom_field_sel.clone()) {
                                (Some(p), Some(fid)) => p.delete_custom_field(&fid)
                                    .map(|()| "自定义字段已删除".to_string()),
                                _ => Err(anyhow::anyhow!("先切换选中要删除的字段")),
                            };
                            this.custom_field_sel = None;
                            this.structure_status(result, "已删除");
                            cx.notify();
                        }))));
        }
        let (type_key, type_label) = CUSTOM_FIELD_TYPES[self.custom_field_type_idx
            % CUSTOM_FIELD_TYPES.len()];
        col.child(field_label(t, "新建字段（适用于当前类型）"))
            .child(Input::new(&self.custom_field_name))
            .child(Input::new(&self.custom_field_options))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(small_btn(t, "custom-field-type".into(),
                    format!("类型：{type_label}（切换）"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.custom_field_type_idx =
                            (this.custom_field_type_idx + 1) % CUSTOM_FIELD_TYPES.len();
                        cx.notify();
                    })))
                .child(small_btn(t, "custom-field-add".into(), "新建自定义字段".into(), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let name = this.custom_field_name.read(cx).value().to_string();
                        let options = store::split_name_list(
                            &this.custom_field_options.read(cx).value());
                        let applies = this.meta_target().map(|(k, _)| k).unwrap_or("all");
                        let result = this.project.as_mut()
                            .map(|p| p.add_custom_field(&name, type_key, &options, applies)
                                .map(|d| format!("已新建字段「{}」", d.name)))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "字段已新建");
                        cx.notify();
                    }))))
    }

    fn save_meta_from_inputs(&mut self, cx: &mut Context<Self>) {
        let Some((kind, id)) = self.meta_target() else {
            self.status_msg = "未选中场景/人物/设定/事件".into();
            return;
        };
        let read = |e: &Entity<InputState>, cx: &mut Context<Self>|
            e.read(cx).value().to_string();
        let (synopsis, status, label, color, target, completion, notes, characters) = (
            read(&self.meta_synopsis, cx), read(&self.meta_status, cx),
            read(&self.meta_label, cx), read(&self.meta_label_color, cx),
            read(&self.meta_target_words, cx), read(&self.meta_completion, cx),
            read(&self.meta_notes, cx), read(&self.meta_characters, cx),
        );
        let result = self.project.as_mut().map(|p| {
            let mut meta = p.entity_meta(kind, &id);
            meta.synopsis = synopsis;
            meta.status = status;
            meta.label = label;
            meta.label_color = color;
            if kind == "scene" {
                meta.target_words = if target.trim().is_empty() { 0 }
                    else { target.trim().parse::<i64>()
                        .map_err(|_| anyhow::anyhow!("目标字数须为整数"))? };
                meta.completion_manual = if completion.trim().is_empty() { -1 }
                    else { completion.trim().parse::<i64>()
                        .map_err(|_| anyhow::anyhow!("完成度须为 0–100 整数"))? };
                meta.notes = notes;
                meta.characters_present = characters;
            }
            p.save_entity_meta(&meta).map(|()| "元数据已保存".to_string())
        }).unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
        self.structure_status(result, "元数据已保存");
    }
}

impl NovelStudio {
    fn module_binder_group(&self) -> &'static str {
        match self.module {
            Module::Characters => "characters",
            Module::World => "worldbuilding",
            Module::Plot => "plot",
            Module::Timeline => "timeline",
            Module::Knowledge => "research",
            _ => "manuscript",
        }
    }

    fn toggle_binder_select(&mut self, key: String, shift: bool) {
        if shift {
            if let Some(anchor) = self.binder_anchor.clone() {
                let visible = self.binder_visible.borrow().clone();
                if let (Some(a), Some(b)) = (
                    visible.iter().position(|k| *k == anchor),
                    visible.iter().position(|k| *k == key),
                ) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    for k in &visible[lo..=hi] {
                        if !self.binder_selected.contains(k) {
                            self.binder_selected.push(k.clone());
                        }
                    }
                    return;
                }
            }
        }
        if let Some(pos) = self.binder_selected.iter().position(|k| *k == key) {
            self.binder_selected.remove(pos);
        } else {
            self.binder_selected.push(key.clone());
        }
        self.binder_anchor = Some(key);
    }

    fn open_binder_entry(&mut self, entry: &BinderEntry,
                         window: &mut Window, cx: &mut Context<Self>) {
        match entry.kind.as_str() {
            "scene" => {
                self.module = Module::Manuscript;
                self.open_scene(entry.chapter_id.clone(), entry.id.clone(),
                    entry.title.clone(), window, cx);
            }
            "chapter" => {
                self.module = Module::Manuscript;
                self.sel_chapter = Some(entry.id.clone());
                let first = self.project.as_ref().and_then(|p| {
                    p.scenes(&entry.id).first()
                        .map(|sc| (sc.id.clone(), sc.title.clone()))
                });
                if let Some((sid, title)) = first {
                    self.open_scene(entry.id.clone(), sid, title, window, cx);
                } else {
                    self.status_msg = format!("章节「{}」暂无场景", entry.title);
                }
            }
            "character" => {
                self.module = Module::Characters;
                self.open_character(entry.id.clone(), window, cx);
            }
            "world" => {
                self.module = Module::World;
                self.open_world(entry.id.clone(), window, cx);
            }
            "event" => {
                self.module = Module::Timeline;
                self.open_event(entry.id.clone(), window, cx);
            }
            "plot_scene" => {
                self.module = Module::Plot;
                self.plot_deps = false;
                self.plot_outliner = false;
                self.plot_outline = false;
                self.sel_chapter = Some(entry.chapter_id.clone());
                self.sel_scene = Some(entry.id.clone());
                self.status_msg = format!("Plot 场景卡「{}」", entry.title);
            }
            "plot_dep" => {
                self.module = Module::Plot;
                self.plot_deps = true;
                self.plot_outliner = false;
                self.status_msg = format!("情节依赖：{}", entry.title);
            }
            "research" => {
                self.module = Module::Knowledge;
                let preview = self.project.as_ref()
                    .and_then(|p| std::fs::read_to_string(
                        p.dir.join("Research").join(&entry.id)).ok())
                    .map(|text| text.chars().take(80).collect::<String>()
                        .replace('\n', " "))
                    .unwrap_or_else(|| "（非文本文件，在 Research/ 目录中查看）".into());
                self.status_msg = format!("Research/{}：{}", entry.id, preview);
            }
            "knowledge" => {
                self.module = Module::Knowledge;
                self.status_msg = "Knowledge 知识库：文档清单与检索".into();
            }
            "term" => {
                self.module = Module::Knowledge;
                self.open_term(entry.id.clone(), window, cx);
            }
            "trash" => {
                self.status_msg = format!("回收站「{}」：用行内按钮恢复/彻底删除", entry.title);
            }
            _ => {}
        }
        cx.notify();
    }

    fn binder_entry_row(&self, t: &Tokens, cx: &mut Context<Self>,
                        entry: &BinderEntry, depth: usize) -> Stateful<Div> {
        let key = entry.key();
        let selected = self.binder_selected.contains(&key);
        let active = (entry.kind == "scene"
                && self.sel_scene.as_deref() == Some(entry.id.as_str()))
            || (entry.kind == "character"
                && self.sel_character.as_deref() == Some(entry.id.as_str()))
            || (entry.kind == "world"
                && self.sel_world.as_deref() == Some(entry.id.as_str()))
            || (entry.kind == "event"
                && self.sel_event.as_deref() == Some(entry.id.as_str()));
        let entry_click = entry.clone();
        let key_check = key.clone();
        let (kind_up, id_up, group_up) =
            (entry.kind.clone(), entry.id.clone(), entry.group.clone());
        let (kind_down, id_down, group_down) =
            (entry.kind.clone(), entry.id.clone(), entry.group.clone());
        let (drop_kind, drop_id, drop_group) =
            (entry.kind.clone(), entry.id.clone(), entry.group.clone());
        let meta_text = {
            let mut parts = Vec::new();
            if !entry.status.is_empty() { parts.push(entry.status.clone()); }
            if !entry.label.is_empty() { parts.push(format!("#{}", entry.label)); }
            if let Some(words) = entry.words { parts.push(format!("{words}字")); }
            if let Some(n) = entry.child_count { parts.push(format!("{n}项")); }
            parts.join(" · ")
        };
        let mut row = div()
            .id(SharedString::from(format!("binder-{}-{}", entry.kind, entry.id)))
            .flex().items_center().gap(px(space::S1))
            .ml(px(depth as f32 * 14.0))
            .px(px(space::S1)).py(px(2.0))
            .rounded(px(radius::SM)).cursor_pointer()
            .when(selected || active, |d| d.bg(t.bg_hover))
            .hover(|s| s.bg(t.bg_hover))
            .on_drag(
                BinderDrag { kind: entry.kind.clone(), id: entry.id.clone(),
                    group: entry.group.clone(), title: entry.title.clone() },
                |drag: &BinderDrag, _, _, cx| cx.new(|_| drag.clone()),
            )
            .on_drop(cx.listener(move |this, drag: &BinderDrag, _, cx| {
                let result = this.project.as_mut()
                    .map(|p| p.binder_drop_on_entry(
                        (&drag.kind, &drag.id, &drag.group),
                        (&drop_kind, &drop_id, &drop_group))
                        .map(|()| format!("已把「{}」拖到此处", drag.title)))
                    .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                this.structure_status(result, "拖拽排序完成");
                cx.notify();
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.modifiers().control || event.modifiers().platform
                    || event.modifiers().shift {
                    this.toggle_binder_select(entry_click.key(), event.modifiers().shift);
                    cx.notify();
                } else {
                    this.open_binder_entry(&entry_click.clone(), window, cx);
                }
            }))
            .when(entry.kind == "chapter", |d| {
                let chapter_id = entry.id.clone();
                let collapsed = self.project.as_ref()
                    .map(|p| p.binder_collapsed(&format!("chapter:{}", entry.id)))
                    .unwrap_or(false);
                d.child(div()
                    .id(SharedString::from(format!("binder-chapter-toggle-{}", entry.id)))
                    .text_color(t.accent).cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let result = this.project.as_mut()
                            .map(|p| p.set_binder_collapsed(
                                &format!("chapter:{chapter_id}"), !collapsed)
                                .map(|()| String::new()))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "已折叠/展开");
                        cx.notify();
                    }))
                    .child(if collapsed { "▸" } else { "▾" }))
            })
            .child(div()
                .id(SharedString::from(format!("binder-check-{}-{}", entry.kind, entry.id)))
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if selected { t.accent } else { t.text_muted })
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_binder_select(key_check.clone(), event.modifiers().shift);
                    cx.notify();
                }))
                .child(if selected { "☑" } else { "☐" }))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child(entry.icon.clone()))
            .child(div().w(px(9.0)).h(px(9.0)).rounded(px(5.0))
                .bg(parse_label_color(&entry.label_color, t.border)))
            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if active { t.accent } else { t.text_primary })
                .child(entry.title.clone()))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(meta_text))
            .child(div()
                .id(SharedString::from(format!("binder-up-{}-{}", entry.kind, entry.id)))
                .cursor_pointer().text_color(t.text_muted)
                .hover(|s| s.text_color(t.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let result = this.project.as_mut()
                        .map(|p| p.reorder_binder_entry(&kind_up, &id_up, &group_up, -1)
                            .map(|()| String::new()))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已上移");
                    cx.notify();
                }))
                .child("↑"))
            .child(div()
                .id(SharedString::from(format!("binder-down-{}-{}", entry.kind, entry.id)))
                .cursor_pointer().text_color(t.text_muted)
                .hover(|s| s.text_color(t.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let result = this.project.as_mut()
                        .map(|p| p.reorder_binder_entry(&kind_down, &id_down, &group_down, 1)
                            .map(|()| String::new()))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已下移");
                    cx.notify();
                }))
                .child("↓"));
        if entry.kind == "trash" {
            let restore_id = entry.id.clone();
            let purge_id = entry.id.clone();
            row = row
                .child(small_btn(t, format!("binder-trash-restore-{}", entry.id),
                    "恢复".into(), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let result = this.project.as_mut()
                            .map(|p| p.trash_restore(&restore_id)
                                .map(|_| "已从回收站恢复".to_string()))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "已恢复");
                        cx.notify();
                    })))
                .child(small_btn(t, format!("binder-trash-purge-{}", entry.id),
                    "彻底删除".into(), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let result = this.project.as_mut()
                            .map(|p| p.trash_purge(&purge_id)
                                .map(|()| "已彻底删除".to_string()))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "已彻底删除");
                        cx.notify();
                    })));
        }
        row
    }

    fn binder_folder_row(&self, t: &Tokens, cx: &mut Context<Self>,
                         folder: &BinderFolder, child_count: usize, depth: usize) -> Stateful<Div> {
        let selected = self.binder_sel_folder.as_deref() == Some(folder.id.as_str());
        let fid = folder.id.clone();
        let fid_collapse = folder.id.clone();
        let collapsed = folder.collapsed;
        let (drop_group, drop_folder) = (folder.group.clone(), folder.id.clone());
        div()
            .id(SharedString::from(format!("binder-folder-{}", folder.id)))
            .flex().items_center().gap(px(space::S1))
            .ml(px(depth as f32 * 14.0))
            .px(px(space::S1)).py(px(2.0))
            .rounded(px(radius::SM)).cursor_pointer()
            .when(selected, |d| d.bg(t.bg_hover))
            .hover(|s| s.bg(t.bg_hover))
            .on_drop(cx.listener(move |this, drag: &BinderDrag, _, cx| {
                let result = if drag.group != drop_group {
                    Err(anyhow::anyhow!("不能把条目拖到其他分组的文件夹"))
                } else {
                    this.project.as_mut()
                        .map(|p| p.assign_binder_folder(
                            &drag.kind, &drag.id, &drag.group, &drop_folder)
                            .map(|()| format!("「{}」已归入文件夹", drag.title)))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")))
                };
                this.structure_status(result, "已归入文件夹");
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.binder_sel_folder = Some(fid.clone());
                cx.notify();
            }))
            .child(div()
                .id(SharedString::from(format!("binder-folder-toggle-{}", folder.id)))
                .text_color(t.accent).cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let result = this.project.as_mut()
                        .map(|p| p.set_binder_collapsed(
                            &format!("folder:{fid_collapse}"), !collapsed)
                            .map(|()| String::new()))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已折叠/展开");
                    cx.notify();
                }))
                .child(if collapsed { "▸" } else { "▾" }))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.amber).child("▣"))
            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                .child(folder.title.clone()))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!("{child_count}项")))
    }

    /// Unified Binder tree + Collections panel (Explorer, R-01/R-02).
    pub(crate) fn explorer_binder(&self, t: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut list = div().flex_1().id("explorer-binder").overflow_y_scroll()
            .flex().flex_col().gap(px(space::S1)).p(px(space::S2));
        let Some(p) = &self.project else {
            return list.child(div().text_color(t.text_muted).child("无项目"));
        };
        if p.is_read_only() {
            list = list.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.amber)
                .child("只读打开：Binder/Collections/元数据编辑将被拒绝并提示。"));
        }
        // Folder toolbar
        let sel_folder = self.binder_sel_folder.clone()
            .and_then(|fid| p.binder_folders().into_iter().find(|f| f.id == fid));
        let folder_hint = match &sel_folder {
            Some(f) => format!("选中文件夹「{}」（{}）", f.title,
                store::binder_group_label(&f.group)),
            None => format!("未选文件夹：新建在 {} 组根", store::binder_group_label(
                self.module_binder_group())),
        };
        list = list
            .child(section_title(t, "Binder 活页夹"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!("{folder_hint}；拖拽排序/归类，Ctrl/Shift 点选多选，↑/↓ 兜底。")))
            .child(Input::new(&self.binder_folder_name))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(small_btn(t, "binder-folder-add".into(), "＋文件夹".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.binder_folder_name.read(cx).value().to_string();
                        let (group, parent) = match &this.binder_sel_folder {
                            Some(fid) => this.project.as_ref()
                                .and_then(|p| p.binder_folders().into_iter()
                                    .find(|f| &f.id == fid))
                                .map(|f| (f.group, f.id))
                                .unwrap_or_else(|| (this.module_binder_group().into(),
                                    String::new())),
                            None => (this.module_binder_group().into(), String::new()),
                        };
                        let result = this.project.as_mut()
                            .map(|p| p.create_binder_folder(&group, &parent, &name)
                                .map(|f| format!("已新建文件夹「{}」", f.title)))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "文件夹已新建");
                        cx.notify();
                    })))
                .child(small_btn(t, "binder-folder-rename".into(), "重命名文件夹".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.binder_folder_name.read(cx).value().to_string();
                        let result = match (this.project.as_mut(),
                                            this.binder_sel_folder.clone()) {
                            (Some(p), Some(fid)) => p.rename_binder_folder(&fid, &name)
                                .map(|()| "文件夹已重命名".to_string()),
                            _ => Err(anyhow::anyhow!("先点选一个文件夹")),
                        };
                        this.structure_status(result, "已重命名");
                        cx.notify();
                    })))
                .child(small_btn(t, "binder-folder-delete".into(),
                    "删除文件夹（条目回组根）".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let result = match (this.project.as_mut(),
                                            this.binder_sel_folder.clone()) {
                            (Some(p), Some(fid)) => p.delete_binder_folder(&fid)
                                .map(|()| "文件夹已删除，条目已回组根".to_string()),
                            _ => Err(anyhow::anyhow!("先点选一个文件夹")),
                        };
                        this.binder_sel_folder = None;
                        this.structure_status(result, "已删除");
                        cx.notify();
                    }))));

        // Batch bar for multi-selection
        if !self.binder_selected.is_empty() {
            let entries: Vec<(String, String, String)> = self.binder_selected.iter()
                .filter_map(|k| store::parse_binder_key(k)).collect();
            let meta_entries: Vec<(String, String)> = entries.iter()
                .map(|(kind, id, _)| {
                    let kind = if kind == "plot_scene" { "scene" } else { kind.as_str() };
                    (kind.to_string(), id.clone())
                }).collect();
            let folders = p.binder_folders();
            let batch_folder_label = if self.binder_batch_folder.is_empty() {
                "组根".to_string()
            } else {
                folders.iter().find(|f| f.id == self.binder_batch_folder)
                    .map(|f| f.title.clone()).unwrap_or_else(|| "组根".into())
            };
            let folder_ids: Vec<String> = std::iter::once(String::new())
                .chain(folders.iter().map(|f| f.id.clone())).collect();
            let move_entries = entries.clone();
            let delete_entries = entries;
            list = list.child(self.bulk_bar(t, cx, meta_entries, "binder"))
                .child(div().flex().gap(px(space::S1)).flex_wrap()
                    .child(small_btn(t, "binder-batch-folder-cycle".into(),
                        format!("批量移动到：{batch_folder_label}（切换）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let cur = folder_ids.iter()
                                .position(|f| *f == this.binder_batch_folder)
                                .unwrap_or(0);
                            this.binder_batch_folder =
                                folder_ids[(cur + 1) % folder_ids.len()].clone();
                            cx.notify();
                        })))
                    .child(small_btn(t, "binder-batch-move".into(), "批量移动".into(), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let folder = this.binder_batch_folder.clone();
                            let result = this.project.as_mut()
                                .map(|p| p.bulk_move_to_folder(&move_entries, &folder)
                                    .map(|(n, errs)| format!("已移动 {n} 项{}",
                                        if errs.is_empty() { String::new() }
                                        else { format!("；失败：{}", errs.join("；")) })))
                                .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                            this.structure_status(result, "批量移动完成");
                            cx.notify();
                        })))
                    .child(small_btn(t, "binder-batch-delete".into(),
                        "批量删除（进回收站）".into(), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let result = this.project.as_mut()
                                .map(|p| p.bulk_delete_entries(&delete_entries)
                                    .map(|(n, errs)| format!("已删除 {n} 项进回收站{}",
                                        if errs.is_empty() { String::new() }
                                        else { format!("；失败：{}", errs.join("；")) })))
                                .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                            this.binder_selected.clear();
                            this.structure_status(result, "批量删除完成");
                            cx.notify();
                        })))
                    .child(small_btn(t, "binder-scrivenings".into(),
                        "连续编辑所选场景".into(), true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let scene_ids: Vec<String> = this.binder_selected.iter()
                                .filter_map(|k| store::parse_binder_key(k))
                                .filter(|(kind, _, _)| kind == "scene" || kind == "plot_scene")
                                .map(|(_, id, _)| id).collect();
                            if scene_ids.is_empty() {
                                this.status_msg =
                                    "连续编辑：请先在 Binder 多选场景".into();
                                cx.notify();
                            } else {
                                this.open_scrivenings(scene_ids, "", window, cx);
                            }
                        })))
                    .child(small_btn(t, "binder-select-clear".into(), "清空选择".into(), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.binder_selected.clear();
                            this.binder_anchor = None;
                            cx.notify();
                        }))));
        }

        // Tree
        let folders = p.binder_folders();
        let entries = p.binder_entries();
        let mut visible_keys: Vec<String> = Vec::new();
        for (group_key, group_label) in BINDER_GROUPS {
            let group_entries: Vec<&BinderEntry> =
                entries.iter().filter(|e| e.group == group_key).collect();
            let collapsed = p.binder_collapsed(&format!("group:{group_key}"));
            let gk = group_key.to_string();
            list = list.child(
                div().id(SharedString::from(format!("binder-group-{group_key}")))
                    .flex().items_center().gap(px(space::S1))
                    .pt(px(space::S2)).cursor_pointer()
                    .on_drop(cx.listener(move |this, drag: &BinderDrag, _, cx| {
                        let result = if drag.group != gk {
                            Err(anyhow::anyhow!("不能跨分组拖拽条目"))
                        } else {
                            this.project.as_mut()
                                .map(|p| p.assign_binder_folder(
                                    &drag.kind, &drag.id, &drag.group, "")
                                    .map(|()| format!("「{}」已回组根", drag.title)))
                                .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")))
                        };
                        this.structure_status(result, "已回组根");
                        cx.notify();
                    }))
                    .child(div()
                        .id(SharedString::from(format!("binder-group-toggle-{group_key}")))
                        .text_color(t.accent).cursor_pointer()
                        .on_click(cx.listener({
                            let gk = group_key.to_string();
                            move |this, _, _, cx| {
                                let cur = this.project.as_ref()
                                    .map(|p| p.binder_collapsed(&format!("group:{gk}")))
                                    .unwrap_or(false);
                                let result = this.project.as_mut()
                                    .map(|p| p.set_binder_collapsed(
                                        &format!("group:{gk}"), !cur)
                                        .map(|()| String::new()))
                                    .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                                this.structure_status(result, "已折叠/展开");
                                cx.notify();
                            }
                        }))
                        .child(if collapsed { "▸" } else { "▾" }))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary).child(group_label))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(format!("{}项", group_entries.len()))),
            );
            if collapsed {
                continue;
            }
            let rows = self.binder_group_rows(t, cx, group_key, &folders, &entries,
                &mut visible_keys);
            for row in rows {
                list = list.child(row);
            }
        }
        *self.binder_visible.borrow_mut() = visible_keys;

        list = list.child(fold_header(t, cx, "explorer:collections",
            self.section_open("explorer:collections"), None));
        if self.section_open("explorer:collections") {
            list = list.child(self.collections_panel(t, cx));
        }
        list
    }

    /// Flatten one Binder group into rows (folders nested; scenes
    /// under chapters unless assigned to a folder).
    fn binder_group_rows(&self, t: &Tokens, cx: &mut Context<Self>, group: &str,
                         folders: &[BinderFolder], entries: &[BinderEntry],
                         visible: &mut Vec<String>) -> Vec<Stateful<Div>> {
        let mut rows = Vec::new();
        let group_folders: Vec<&BinderFolder> =
            folders.iter().filter(|f| f.group == group).collect();
        let group_entries: Vec<&BinderEntry> =
            entries.iter().filter(|e| e.group == group).collect();
        fn folder_children<'a>(folders: &[&'a BinderFolder], parent: &str)
            -> Vec<&'a BinderFolder> {
            let mut out: Vec<&BinderFolder> = folders.iter()
                .filter(|f| f.parent_id == parent).copied().collect();
            out.sort_by_key(|f| f.sort);
            out
        }
        // Recursive folder rendering via explicit stack of actions is
        // awkward with &mut Context; use a recursive helper closure
        // through a small fn-like struct pattern: iterative DFS.
        enum Node<'a> {
            Folder(&'a BinderFolder, usize),
            Entry(&'a BinderEntry, usize),
        }
        let mut stack: Vec<Node> = Vec::new();
        // Root entries (manuscript: chapters; others: unassigned)
        let mut root_entries: Vec<&BinderEntry> = group_entries.iter()
            .filter(|e| e.folder_id.is_empty()
                && !(group == "manuscript" && e.kind == "scene"))
            .copied().collect();
        if group != "manuscript" {
            root_entries.sort_by_key(|e| e.sort);
        }
        for entry in root_entries.iter().rev() {
            stack.push(Node::Entry(entry, 0));
        }
        for folder in folder_children(&group_folders, "").iter().rev() {
            stack.push(Node::Folder(folder, 0));
        }
        while let Some(node) = stack.pop() {
            match node {
                Node::Folder(folder, depth) => {
                    let child_entries: Vec<&BinderEntry> = group_entries.iter()
                        .filter(|e| e.folder_id == folder.id).copied().collect();
                    let child_folders = folder_children(&group_folders, &folder.id);
                    rows.push(self.binder_folder_row(t, cx, folder,
                        child_entries.len() + child_folders.len(), depth));
                    if !folder.collapsed {
                        let mut ordered = child_entries.clone();
                        if group != "manuscript" {
                            ordered.sort_by_key(|e| e.sort);
                        }
                        for entry in ordered.iter().rev() {
                            stack.push(Node::Entry(entry, depth + 1));
                        }
                        for child in child_folders.iter().rev() {
                            stack.push(Node::Folder(child, depth + 1));
                        }
                    }
                }
                Node::Entry(entry, depth) => {
                    visible.push(entry.key());
                    rows.push(self.binder_entry_row(t, cx, entry, depth));
                    if group == "manuscript" && entry.kind == "chapter" {
                        let collapsed = self.project.as_ref()
                            .map(|p| p.binder_collapsed(&format!("chapter:{}", entry.id)))
                            .unwrap_or(false);
                        if !collapsed {
                            let scenes: Vec<&BinderEntry> = group_entries.iter()
                                .filter(|e| e.kind == "scene"
                                    && e.chapter_id == entry.id
                                    && e.folder_id.is_empty())
                                .copied().collect();
                            for scene in scenes.iter().rev() {
                                stack.push(Node::Entry(scene, depth + 1));
                            }
                        }
                    }
                }
            }
        }
        rows
    }
}

impl NovelStudio {
    /// Collections panel (R-02): manual + smart, condition editor.
    fn collections_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = div().flex().flex_col().gap(px(space::S1))
            .pt(px(space::S3));
        let Some(p) = &self.project else { return panel };
        let collections = p.collections();
        panel = panel.child(div().h(px(1.0)).bg(t.border))
            .child(section_title(t, "Collections 集合"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("手动集合不移动原文；智能集合按条件实时求值。集合可设为导出范围（导出面板）。"))
            .child(Input::new(&self.collection_name))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(small_btn(t, "collection-add-manual".into(), "＋手动集合".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.collection_name.read(cx).value().to_string();
                        let result = this.project.as_mut()
                            .map(|p| p.create_collection(&name, "manual", &[])
                                .map(|c| { this.collection_sel = Some(c.id.clone());
                                    format!("已新建手动集合「{}」", c.name) }))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "集合已新建");
                        cx.notify();
                    })))
                .child(small_btn(t, "collection-add-smart".into(),
                    "＋智能集合（用下方条件）".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.collection_name.read(cx).value().to_string();
                        let conditions = this.smart_draft.clone();
                        let result = this.project.as_mut()
                            .map(|p| p.create_collection(&name, "smart", &conditions)
                                .map(|c| { this.collection_sel = Some(c.id.clone());
                                    format!("已新建智能集合「{}」", c.name) }))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                        this.structure_status(result, "集合已新建");
                        cx.notify();
                    })))
                .child(small_btn(t, "collection-rename".into(), "重命名选中".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.collection_name.read(cx).value().to_string();
                        let result = match (this.project.as_mut(),
                                            this.collection_sel.clone()) {
                            (Some(p), Some(id)) => p.rename_collection(&id, &name)
                                .map(|()| "集合已重命名".to_string()),
                            _ => Err(anyhow::anyhow!("先选中集合")),
                        };
                        this.structure_status(result, "已重命名");
                        cx.notify();
                    })))
                .child(small_btn(t, "collection-delete".into(), "删除选中".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let result = match (this.project.as_mut(),
                                            this.collection_sel.clone()) {
                            (Some(p), Some(id)) => p.delete_collection(&id)
                                .map(|()| "集合已删除（原文不受影响）".to_string()),
                            _ => Err(anyhow::anyhow!("先选中集合")),
                        };
                        this.collection_sel = None;
                        this.structure_status(result, "已删除");
                        cx.notify();
                    }))));
        for collection in &collections {
            let selected = self.collection_sel.as_deref() == Some(collection.id.as_str());
            let cid = collection.id.clone();
            let count = p.collection_items(&collection.id).len();
            panel = panel.child(
                div().id(SharedString::from(format!("collection-{}", collection.id)))
                    .flex().items_center().gap(px(space::S1))
                    .px(px(space::S1)).py(px(2.0)).rounded(px(radius::SM))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(t.bg_hover))
                    .hover(|s| s.bg(t.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.collection_sel = Some(cid.clone());
                        if let Some(p) = &this.project {
                            if let Some(c) = p.collections().into_iter()
                                .find(|c| c.id == cid) {
                                if c.kind == "smart" {
                                    this.smart_draft = c.conditions.clone();
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .child(div().text_color(t.accent)
                        .child(if collection.kind == "smart" { "◈" } else { "◇" }))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary).child(collection.name.clone()))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(format!("{} · {count}项",
                            if collection.kind == "smart" { "智能" } else { "手动" }))),
            );
        }
        // Smart condition editor (draft, AND-combined)
        let (field_key, smart_field_label) = SMART_FIELDS[self.smart_field_idx % SMART_FIELDS.len()];
        let (op_key, op_label) = SMART_OPS[self.smart_op_idx % SMART_OPS.len()];
        panel = panel
            .child(field_label(t, "智能条件编辑（多条件 AND）"))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(small_btn(t, "smart-field-cycle".into(),
                    format!("字段：{smart_field_label}"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.smart_field_idx =
                            (this.smart_field_idx + 1) % SMART_FIELDS.len();
                        cx.notify();
                    })))
                .child(small_btn(t, "smart-op-cycle".into(),
                    format!("运算符：{op_label}"), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.smart_op_idx = (this.smart_op_idx + 1) % SMART_OPS.len();
                        cx.notify();
                    }))))
            .child(Input::new(&self.smart_value))
            .child(div().flex().gap(px(space::S1)).flex_wrap()
                .child(small_btn(t, "smart-cond-add".into(), "添加条件".into(), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let value = this.smart_value.read(cx).value().to_string();
                        this.smart_draft.push(SmartCondition {
                            field: field_key.into(), op: op_key.into(),
                            value: value.trim().into(),
                        });
                        this.status_msg = format!("已添加条件（共 {} 条，AND）",
                            this.smart_draft.len());
                        cx.notify();
                    })))
                .child(small_btn(t, "smart-cond-clear".into(), "清空条件".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.smart_draft.clear();
                        cx.notify();
                    })))
                .child(small_btn(t, "smart-cond-apply".into(),
                    "应用到选中智能集合".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let conditions = this.smart_draft.clone();
                        let result = match (this.project.as_mut(),
                                            this.collection_sel.clone()) {
                            (Some(p), Some(id)) =>
                                p.update_smart_conditions(&id, &conditions)
                                    .map(|()| "智能集合条件已更新（成员实时重算）".to_string()),
                            _ => Err(anyhow::anyhow!("先选中智能集合")),
                        };
                        this.structure_status(result, "条件已更新");
                        cx.notify();
                    }))));
        for (i, cond) in self.smart_draft.iter().enumerate() {
            let cond_field_label = SMART_FIELDS.iter().find(|(k, _)| *k == cond.field)
                .map(|(_, l)| *l).unwrap_or(&cond.field);
            let op_label = SMART_OPS.iter().find(|(k, _)| *k == cond.op)
                .map(|(_, l)| *l).unwrap_or(&cond.op);
            panel = panel.child(div().flex().items_center().gap(px(space::S1))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary)
                    .child(format!("{}. {cond_field_label} {op_label} {}", i + 1, cond.value)))
                .child(div()
                    .id(SharedString::from(format!("smart-cond-del-{i}")))
                    .cursor_pointer().text_color(t.text_muted)
                    .hover(|s| s.text_color(t.red))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if i < this.smart_draft.len() {
                            this.smart_draft.remove(i);
                        }
                        cx.notify();
                    }))
                    .child("✕")));
        }
        // Selected collection members
        if let Some(sel) = &self.collection_sel {
            if let Some(collection) = collections.iter().find(|c| &c.id == sel) {
                let items = p.collection_items(sel);
                panel = panel.child(field_label(t,
                    &format!("「{}」成员（{}）", collection.name, items.len())));
                if collection.kind == "manual" {
                    panel = panel.child(small_btn(t, "collection-add-selected".into(),
                        "把 Binder 已选条目加入集合".into(), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let entries: Vec<(String, String, String)> =
                                this.binder_selected.iter()
                                    .filter_map(|k| store::parse_binder_key(k)).collect();
                            let result = match (this.project.as_mut(),
                                                this.collection_sel.clone()) {
                                (Some(p), Some(cid)) => {
                                    let mut added = 0;
                                    let mut errors = Vec::new();
                                    for (kind, id, _) in &entries {
                                        let kind = if kind == "plot_scene" {
                                            "scene"
                                        } else { kind.as_str() };
                                        match p.collection_add(&cid, kind, id) {
                                            Ok(()) => added += 1,
                                            Err(e) => errors.push(e.to_string()),
                                        }
                                    }
                                    Ok(format!("已加入 {added} 项{}",
                                        if errors.is_empty() { String::new() }
                                        else { format!("；{}", errors.join("；")) }))
                                }
                                _ => Err(anyhow::anyhow!("先选中手动集合")),
                            };
                            this.structure_status(result, "已加入集合");
                            cx.notify();
                        })));
                }
                let sel_id = sel.clone();
                panel = panel.child(small_btn(t, "collection-export-scope".into(),
                    "设为导出范围（导出面板确认）".into(), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.export_collection_id = sel_id.clone();
                        this.status_msg =
                            "已设为导出范围：在 Dashboard/Settings 导出面板确认导出".into();
                        cx.notify();
                    })));
                for item in items {
                    let (kind, id, chapter_id, title) = (item.kind.clone(),
                        item.id.clone(), item.chapter_id.clone(), item.title.clone());
                    let (kind_up, id_up) = (item.kind.clone(), item.id.clone());
                    let (kind_down, id_down) = (item.kind.clone(), item.id.clone());
                    let (kind_rm, id_rm) = (item.kind.clone(), item.id.clone());
                    let manual = collection.kind == "manual";
                    let mut row = div()
                        .id(SharedString::from(format!("collection-item-{}-{}", item.kind, item.id)))
                        .flex().items_center().gap(px(space::S1))
                        .px(px(space::S1)).py(px(2.0)).rounded(px(radius::SM))
                        .cursor_pointer().hover(|s| s.bg(t.bg_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            match kind.as_str() {
                                "scene" => {
                                    this.module = Module::Manuscript;
                                    this.open_scene(chapter_id.clone(), id.clone(),
                                        title.clone(), window, cx);
                                }
                                "character" => {
                                    this.module = Module::Characters;
                                    this.open_character(id.clone(), window, cx);
                                }
                                "world" => {
                                    this.module = Module::World;
                                    this.open_world(id.clone(), window, cx);
                                }
                                _ => {}
                            }
                            cx.notify();
                        }))
                        .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_primary).child(item.title.clone()))
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                            .child(item.subtitle.clone()));
                    if manual {
                        row = row
                            .child(div()
                                .id(SharedString::from(format!("collection-up-{}", item.id)))
                                .cursor_pointer().text_color(t.text_muted)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let result = match (this.project.as_mut(),
                                                        this.collection_sel.clone()) {
                                        (Some(p), Some(cid)) => p.collection_reorder(
                                            &cid, &kind_up, &id_up, -1)
                                            .map(|()| String::new()),
                                        _ => Err(anyhow::anyhow!("无集合")),
                                    };
                                    this.structure_status(result, "集合内已上移（不改原文顺序）");
                                    cx.notify();
                                }))
                                .child("↑"))
                            .child(div()
                                .id(SharedString::from(format!("collection-down-{}", item.id)))
                                .cursor_pointer().text_color(t.text_muted)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let result = match (this.project.as_mut(),
                                                        this.collection_sel.clone()) {
                                        (Some(p), Some(cid)) => p.collection_reorder(
                                            &cid, &kind_down, &id_down, 1)
                                            .map(|()| String::new()),
                                        _ => Err(anyhow::anyhow!("无集合")),
                                    };
                                    this.structure_status(result, "集合内已下移（不改原文顺序）");
                                    cx.notify();
                                }))
                                .child("↓"))
                            .child(div()
                                .id(SharedString::from(format!("collection-rm-{}", item.id)))
                                .cursor_pointer().text_color(t.text_muted)
                                .hover(|s| s.text_color(t.red))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let result = match (this.project.as_mut(),
                                                        this.collection_sel.clone()) {
                                        (Some(p), Some(cid)) => p.collection_remove(
                                            &cid, &kind_rm, &id_rm)
                                            .map(|()| "已移出集合".to_string()),
                                        _ => Err(anyhow::anyhow!("无集合")),
                                    };
                                    this.structure_status(result, "已移出");
                                    cx.notify();
                                }))
                                .child("✕"));
                    }
                    panel = panel.child(row);
                }
            }
        }
        panel
    }

    // ---- Outliner (R-07) ----

    fn outliner_cfg(&self) -> OutlinerConfig {
        if let Some(cfg) = &self.outliner_cfg_session {
            return cfg.clone();
        }
        self.project.as_ref().map(|p| p.outliner_config()).unwrap_or_default()
    }

    fn update_outliner_cfg(&mut self, cfg: OutlinerConfig) {
        self.outliner_cfg_session = Some(cfg.clone());
        if let Some(p) = self.project.as_mut() {
            if let Err(e) = p.save_outliner_config(&cfg) {
                self.status_msg = format!("Outliner 配置仅本次会话生效: {e}");
            }
        }
    }

    pub(crate) fn view_outliner(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut page = div().flex().flex_col().gap(px(space::S2));
        let Some(p) = &self.project else { return page };
        let mut cfg = self.outliner_cfg();
        cfg.query.filter_text = self.outliner_filter.read(cx).value().to_string();
        let all_rows = p.outliner_rows();
        let mut rows = store::apply_outliner_query(&all_rows, &cfg.query);
        if !cfg.query.group_by.is_empty() {
            let group_by = cfg.query.group_by.clone();
            rows.sort_by_key(|r| r.group_key(&group_by));
        }
        // Filter cycle options from live data.
        let distinct = |pick: fn(&store::OutlinerRow) -> &str| -> Vec<String> {
            let mut out = vec![String::new()];
            for row in &all_rows {
                let v = pick(row).to_string();
                if !v.is_empty() && !out.contains(&v) {
                    out.push(v);
                }
            }
            out
        };
        let status_opts = distinct(|r| &r.status);
        let pov_opts = distinct(|r| &r.pov);
        let label_opts = distinct(|r| &r.label);
        let cycle_btn = |id: &str, label: String, options: Vec<String>,
                         current: String, apply: fn(&mut OutlinerQuery, String),
                         cx: &mut Context<Self>| {
            let cfg_now = self.outliner_cfg();
            small_btn(t, id.to_string(), label, !current.is_empty())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut cfg = cfg_now.clone();
                    let pos = options.iter().position(|o| *o == current).unwrap_or(0);
                    let next = options[(pos + 1) % options.len()].clone();
                    apply(&mut cfg.query, next);
                    this.update_outliner_cfg(cfg);
                    cx.notify();
                }))
        };
        let show = |v: &str| if v.is_empty() { "全部".to_string() } else { v.to_string() };
        page = page.child(div().flex().gap(px(space::S1)).flex_wrap().items_center()
            .child(div().w(px(200.0)).child(Input::new(&self.outliner_filter)))
            .child(cycle_btn("outliner-filter-status",
                format!("状态：{}", show(&cfg.query.filter_status)),
                status_opts, cfg.query.filter_status.clone(),
                |q, v| q.filter_status = v, cx))
            .child(cycle_btn("outliner-filter-pov",
                format!("POV：{}", show(&cfg.query.filter_pov)),
                pov_opts, cfg.query.filter_pov.clone(),
                |q, v| q.filter_pov = v, cx))
            .child(cycle_btn("outliner-filter-label",
                format!("标签：{}", show(&cfg.query.filter_label)),
                label_opts, cfg.query.filter_label.clone(),
                |q, v| q.filter_label = v, cx))
            .child(cycle_btn("outliner-filter-kind",
                format!("类型：{}", match cfg.query.filter_kind.as_str() {
                    "chapter" => "章", "scene" => "场景", _ => "全部" }),
                vec![String::new(), "chapter".into(), "scene".into()],
                cfg.query.filter_kind.clone(),
                |q, v| q.filter_kind = v, cx))
            .child(cycle_btn("outliner-group",
                format!("分组：{}", match cfg.query.group_by.as_str() {
                    "chapter" => "章", "status" => "状态", "pov" => "POV",
                    "label" => "标签", _ => "无" }),
                vec![String::new(), "chapter".into(), "status".into(),
                     "pov".into(), "label".into()],
                cfg.query.group_by.clone(),
                |q, v| q.group_by = v, cx)));
        // Column visibility toggles
        let mut col_bar = div().flex().gap(px(space::S1)).flex_wrap()
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("列显隐："));
        for (key, label, _) in OUTLINER_COLUMNS {
            let hidden = cfg.hidden_cols.iter().any(|c| c == key);
            let cfg_now = cfg.clone();
            col_bar = col_bar.child(small_btn(t, format!("outliner-col-{key}"),
                format!("{} {label}", if hidden { "○" } else { "✓" }), !hidden)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut cfg = cfg_now.clone();
                    if cfg.hidden_cols.iter().any(|c| c == key) {
                        cfg.hidden_cols.retain(|c| c != key);
                    } else {
                        cfg.hidden_cols.push(key.to_string());
                    }
                    this.update_outliner_cfg(cfg);
                    cx.notify();
                })));
        }
        page = page.child(col_bar);
        // Actions: export table / save as collection / clear selection
        let export_rows = rows.clone();
        let export_rows_md = rows.clone();
        let visible_cols: Vec<String> = OUTLINER_COLUMNS.iter()
            .filter(|(k, _, _)| !cfg.hidden_cols.iter().any(|c| c == k))
            .map(|(k, _, _)| k.to_string()).collect();
        let visible_cols_md = visible_cols.clone();
        let save_query = cfg.query.clone();
        page = page.child(div().flex().gap(px(space::S1)).flex_wrap()
            .child(small_btn(t, "outliner-export-csv".into(), "导出当前表格 CSV".into(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let result = this.project.as_mut()
                        .map(|p| p.export_outliner_table(&export_rows, &visible_cols, "csv")
                            .map(|path| format!("已导出 Outliner CSV: {}", path.display())))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已导出");
                    cx.notify();
                })))
            .child(small_btn(t, "outliner-export-md".into(), "导出当前表格 Markdown".into(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let result = this.project.as_mut()
                        .map(|p| p.export_outliner_table(&export_rows_md, &visible_cols_md, "md")
                            .map(|path| format!("已导出 Outliner Markdown: {}", path.display())))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已导出");
                    cx.notify();
                })))
            .child(small_btn(t, "outliner-save-collection".into(),
                "保存筛选为智能集合".into(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = format!("Outliner视图{}{}{}",
                        if save_query.filter_status.is_empty() { String::new() }
                        else { format!("-{}", save_query.filter_status) },
                        if save_query.filter_pov.is_empty() { String::new() }
                        else { format!("-{}", save_query.filter_pov) },
                        if save_query.filter_label.is_empty() { String::new() }
                        else { format!("-{}", save_query.filter_label) });
                    let result = this.project.as_mut()
                        .map(|p| p.save_outliner_as_collection(&name, &save_query)
                            .map(|c| format!("已保存为智能集合「{}」（Binder 集合面板查看）", c.name)))
                        .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")));
                    this.structure_status(result, "已保存");
                    cx.notify();
                })))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child(format!("共 {} 行（筛选后）· 点列头排序 · ↔ 调列宽（记忆）· ✎ 行内编辑",
                    rows.len()))));
        if !self.outliner_selected.is_empty() {
            let entries: Vec<(String, String)> = self.outliner_selected.iter()
                .map(|id| ("scene".to_string(), id.clone())).collect();
            page = page.child(self.bulk_bar(t, cx, entries, "outliner"))
                .child(small_btn(t, "outliner-select-clear".into(), "清空 Outliner 选择".into(), false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.outliner_selected.clear();
                        this.outliner_anchor = None;
                        cx.notify();
                    })));
        }
        // Table (horizontal scroll; paged 50/page)
        let visible: Vec<(&str, &str, f32)> = OUTLINER_COLUMNS.iter()
            .filter(|(k, _, _)| !cfg.hidden_cols.iter().any(|c| c == k))
            .map(|(k, label, w)| (*k, *label,
                cfg.col_widths.get(*k).copied().unwrap_or(*w)))
            .collect();
        let page_no = self.list_pages.get("outliner").copied().unwrap_or(0);
        let (slice, win) = crate::paging::page_slice(&rows, page_no, 50);
        *self.outliner_visible.borrow_mut() =
            slice.iter().filter(|r| r.kind == "scene").map(|r| r.id.clone()).collect();
        let mut table = div().id("outliner-table").overflow_x_scroll()
            .flex().flex_col().gap(px(1.0));
        // Header
        let mut header = div().flex().items_center().gap(px(space::S1))
            .px(px(space::S1)).py(px(2.0)).bg(t.bg_card)
            .rounded(px(radius::SM))
            .child(div().w(px(22.0)).child(""));
        for (key, label, width) in &visible {
            let sorted = cfg.query.sort_col == *key;
            let arrow = if sorted { if cfg.query.sort_desc { " ↓" } else { " ↑" } }
                else { "" };
            let cfg_sort = cfg.clone();
            let cfg_width = cfg.clone();
            let key_sort = key.to_string();
            let key_width = key.to_string();
            header = header.child(
                div().w(px(*width)).flex().items_center().gap(px(2.0))
                    .child(div()
                        .id(SharedString::from(format!("outliner-head-{key}")))
                        .flex_1().cursor_pointer()
                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(if sorted { t.accent } else { t.text_secondary })
                        .hover(|s| s.text_color(t.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut cfg = cfg_sort.clone();
                            if cfg.query.sort_col == key_sort {
                                cfg.query.sort_desc = !cfg.query.sort_desc;
                            } else {
                                cfg.query.sort_col = key_sort.clone();
                                cfg.query.sort_desc = false;
                            }
                            this.update_outliner_cfg(cfg);
                            cx.notify();
                        }))
                        .child(format!("{label}{arrow}")))
                    .child(div()
                        .id(SharedString::from(format!("outliner-width-{key}")))
                        .cursor_pointer().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .hover(|s| s.text_color(t.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut cfg = cfg_width.clone();
                            let cur = cfg.col_widths.get(&key_width).copied()
                                .unwrap_or(100.0);
                            let next = if cur >= 300.0 { 60.0 } else { cur + 40.0 };
                            cfg.col_widths.insert(key_width.clone(), next);
                            this.update_outliner_cfg(cfg);
                            cx.notify();
                        }))
                        .child("↔")),
            );
        }
        header = header.child(div().w(px(30.0)).child(""));
        table = table.child(header);
        let mut last_group = String::new();
        for row in slice {
            if !cfg.query.group_by.is_empty() {
                let group = row.group_key(&cfg.query.group_by);
                if group != last_group {
                    last_group = group.clone();
                    table = table.child(div()
                        .px(px(space::S2)).py(px(2.0))
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.accent)
                        .child(format!("▸ {group}")));
                }
            }
            table = table.child(self.outliner_row(t, cx, row, &visible));
            if self.outliner_editing.as_deref() == Some(row.id.as_str())
                && row.kind == "scene" {
                table = table.child(self.outliner_edit_row(t, cx, row));
            }
        }
        page = page.child(table);
        if win.total_pages > 1 {
            page = page.child(pager(t, cx, "outliner", win));
        }
        page
    }

    fn outliner_row(&self, t: &Tokens, cx: &mut Context<Self>,
                    row: &store::OutlinerRow,
                    visible: &[(&str, &str, f32)]) -> Stateful<Div> {
        let is_scene = row.kind == "scene";
        let selected = is_scene && self.outliner_selected.contains(&row.id);
        let row_id = row.id.clone();
        let chapter_id = row.chapter_id.clone();
        let title = row.title.clone();
        let edit_row = row.clone();
        let mut div_row = div()
            .id(SharedString::from(format!("outliner-row-{}-{}", row.kind, row.id)))
            .flex().items_center().gap(px(space::S1))
            .px(px(space::S1)).py(px(2.0)).rounded(px(radius::SM))
            .when(selected, |d| d.bg(t.bg_hover))
            .when(!is_scene, |d| d.bg(t.bg_card))
            .hover(|s| s.bg(t.bg_hover))
            .child(div().w(px(22.0))
                .id(SharedString::from(format!("outliner-check-{}", row.id)))
                .cursor_pointer()
                .text_color(if selected { t.accent } else { t.text_muted })
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    if is_scene {
                        this.toggle_outliner_select(row_id.clone(), event.modifiers().shift);
                    } else if let Some(p) = &this.project {
                        // Chapter checkbox selects all its scenes.
                        for sc in p.scenes(&row_id) {
                            if !this.outliner_selected.contains(&sc.id) {
                                this.outliner_selected.push(sc.id);
                            }
                        }
                    }
                    cx.notify();
                }))
                .child(if selected { "☑" } else { "☐" }));
        for (key, _, width) in visible {
            let cell = row.cell(key);
            let mut cell_div: AnyElement = div().w(px(*width))
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if *key == "title" { t.text_primary } else { t.text_secondary })
                .child(cell).into_any_element();
            if *key == "title" && is_scene {
                let (cid, sid, ttl) = (chapter_id.clone(), row.id.clone(), title.clone());
                cell_div = div().w(px(*width))
                    .id(SharedString::from(format!("outliner-title-{}", row.id)))
                    .cursor_pointer().hover(|s| s.text_color(t.accent))
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.module = Module::Manuscript;
                        this.open_scene(cid.clone(), sid.clone(), ttl.clone(), window, cx);
                        cx.notify();
                    }))
                    .child(title.clone()).into_any_element();
            }
            if *key == "label" && !row.label.is_empty() {
                cell_div = div().w(px(*width)).flex().items_center().gap(px(3.0))
                    .child(div().w(px(9.0)).h(px(9.0)).rounded(px(5.0))
                        .bg(parse_label_color(&row.label_color, t.accent)))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary).child(row.label.clone()))
                    .into_any_element();
            }
            div_row = div_row.child(cell_div);
        }
        if is_scene {
            div_row = div_row.child(div().w(px(30.0))
                .id(SharedString::from(format!("outliner-edit-{}", row.id)))
                .cursor_pointer().text_color(t.text_muted)
                .hover(|s| s.text_color(t.accent))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.outliner_editing = Some(edit_row.id.clone());
                    let mut set = |e: &Entity<InputState>, v: String,
                                   cx: &mut Context<Self>| {
                        e.update(cx, |s, cx| s.set_value(v, window, cx));
                    };
                    set(&this.outliner_title, edit_row.title.clone(), cx);
                    set(&this.outliner_status, edit_row.status.clone(), cx);
                    set(&this.outliner_pov, edit_row.pov.clone(), cx);
                    set(&this.outliner_label, edit_row.label.clone(), cx);
                    set(&this.outliner_target,
                        if edit_row.target_words > 0 {
                            edit_row.target_words.to_string()
                        } else { String::new() }, cx);
                    cx.notify();
                }))
                .child("✎"));
        } else {
            div_row = div_row.child(div().w(px(30.0)).child(""));
        }
        div_row
    }

    fn outliner_edit_row(&self, t: &Tokens, cx: &mut Context<Self>,
                         row: &store::OutlinerRow) -> Div {
        let scene_id = row.id.clone();
        div().flex().gap(px(space::S1)).flex_wrap().items_center()
            .px(px(space::S2)).py(px(space::S1))
            .bg(t.bg_card).rounded(px(radius::SM))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("行内编辑："))
            .child(div().w(px(160.0)).child(Input::new(&self.outliner_title)))
            .child(div().w(px(100.0)).child(Input::new(&self.outliner_status)))
            .child(div().w(px(100.0)).child(Input::new(&self.outliner_pov)))
            .child(div().w(px(100.0)).child(Input::new(&self.outliner_label)))
            .child(div().w(px(100.0)).child(Input::new(&self.outliner_target)))
            .child(small_btn(t, "outliner-edit-save".into(), "保存".into(), true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let title = this.outliner_title.read(cx).value().to_string();
                    let status = this.outliner_status.read(cx).value().to_string();
                    let pov = this.outliner_pov.read(cx).value().to_string();
                    let label = this.outliner_label.read(cx).value().to_string();
                    let target_text = this.outliner_target.read(cx).value().to_string();
                    let target = if target_text.trim().is_empty() { Ok(0) }
                        else { target_text.trim().parse::<i64>()
                            .map_err(|_| anyhow::anyhow!("目标字数须为整数")) };
                    let result = target.and_then(|target| {
                        this.project.as_mut()
                            .map(|p| p.outliner_edit_scene(
                                &scene_id, &title, &status, &pov, &label, target)
                                .map(|()| "Outliner 行内编辑已保存（Binder/Dashboard 同步）"
                                    .to_string()))
                            .unwrap_or_else(|| Err(anyhow::anyhow!("无项目")))
                    });
                    if result.is_ok() {
                        this.outliner_editing = None;
                    }
                    this.structure_status(result, "已保存");
                    cx.notify();
                })))
            .child(small_btn(t, "outliner-edit-cancel".into(), "取消".into(), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.outliner_editing = None;
                    cx.notify();
                })))
    }

    fn toggle_outliner_select(&mut self, scene_id: String, shift: bool) {
        if shift {
            if let Some(anchor) = self.outliner_anchor.clone() {
                let visible = self.outliner_visible.borrow().clone();
                if let (Some(a), Some(b)) = (
                    visible.iter().position(|k| *k == anchor),
                    visible.iter().position(|k| *k == scene_id),
                ) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    for k in &visible[lo..=hi] {
                        if !self.outliner_selected.contains(k) {
                            self.outliner_selected.push(k.clone());
                        }
                    }
                    return;
                }
            }
        }
        if let Some(pos) = self.outliner_selected.iter().position(|k| *k == scene_id) {
            self.outliner_selected.remove(pos);
        } else {
            self.outliner_selected.push(scene_id.clone());
        }
        self.outliner_anchor = Some(scene_id);
    }
}
