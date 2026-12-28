//! v1.0 Professional page: R-11 multi-timeline, R-22 screenplay,
//! R-26 multi-language, R-37 accessibility/i18n, R-40 update &
//! distribution. Data logic lives in store::pro / a11y; this is
//! presentation + wiring. Fixes/conversions/deletes that touch
//! the manuscript always take a two-step confirm here.

use super::*;
use crate::store::{
    ElementKind, GlossaryEntry, ProjectLanguage, ScriptIssue, Timeline,
    TimelineGroup,
};

pub(crate) struct ProUi {
    pub(crate) tab: usize, // 0 时间线 1 剧本 2 多语言 3 无障碍 4 更新分发
    pub(crate) element_kind: ElementKind,
    pub(crate) script_scene: String,
    pub(crate) issues: Vec<ScriptIssue>,
    pub(crate) confirm_fix: Option<usize>,
    pub(crate) confirm_convert: String, // "" / to_script / to_novel
    pub(crate) lang_sel: String,
    pub(crate) update_result: String,
    pub(crate) tl_title: Entity<InputState>,
    pub(crate) group_title: Entity<InputState>,
    pub(crate) element_text: Entity<InputState>,
    pub(crate) sp_title: Entity<InputState>,
    pub(crate) sp_author: Entity<InputState>,
    pub(crate) lang_code: Entity<InputState>,
    pub(crate) lang_label: Entity<InputState>,
    pub(crate) glossary_path: Entity<InputState>,
    pub(crate) manifest_path: Entity<InputState>,
    pub(crate) update_url_input: Entity<InputState>,
}

impl ProUi {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NovelStudio>) -> Self {
        Self {
            tab: 0,
            element_kind: ElementKind::SceneHeading,
            script_scene: String::new(),
            issues: Vec::new(),
            confirm_fix: None,
            confirm_convert: String::new(),
            lang_sel: "en".into(),
            update_result: String::new(),
            tl_title: make_input(window, cx, "新时间线/世界线标题…"),
            group_title: make_input(window, cx, "新分组标题…"),
            element_text: make_input(window, cx, "剧本元素文本（Enter 语义：添加后自动切换下一元素）…"),
            sp_title: make_input(window, cx, "剧本标题（标题页）"),
            sp_author: make_input(window, cx, "编剧署名"),
            lang_code: make_input(window, cx, "语言代码，如 ja / fr / ko"),
            lang_label: make_input(window, cx, "语言名称，如 日本語"),
            glossary_path: make_input(window, cx, "术语表 CSV/TMX 文件路径（导入）"),
            manifest_path: make_input(window, cx, "更新清单 JSON 路径（手动检查本地清单）"),
            update_url_input: make_input(window, cx,
                "更新源 URL（留空=GitHub Releases；或填 version.json 地址）"),
        }
    }
}

impl NovelStudio {
    fn pro_status(&mut self, r: anyhow::Result<String>) {
        self.status_msg = match r {
            Ok(m) => m,
            Err(e) => format!("操作失败: {e}"),
        };
    }

    pub(crate) fn view_professional(
        &self, t: &Tokens, cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.a11y.ui_lang.clone();
        let title = format!(
            "{} Professional · Novel Studio {}",
            crate::a11y::ui_string(&lang, "professional"), doctor::VERSION);
        let tabs = ["时间线 R-11", "剧本 R-22", "多语言 R-26", "无障碍 R-37", "更新分发 R-40"];
        let mut page = div()
            .flex_1()
            .id("professional-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(div()
                .text_size(px(crate::theme::scaled_text(text_size::LG)))
                .text_color(t.text_primary)
                .child(title));
        let mut tab_row = div().flex().gap(px(space::S2)).flex_wrap();
        for (i, label) in tabs.iter().enumerate() {
            tab_row = tab_row.child(
                btn(t, SharedString::from(format!("pro-tab-{i}")), *label, self.pro.tab == i)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pro.tab = i;
                        cx.notify();
                    })));
        }
        page = page.child(tab_row);
        if self.project.is_none() {
            return page.child(card(t).child(
                div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                    .child("还没有打开项目。先在 Dashboard 创建/打开项目，专业化功能与小说模式共享人物/世界观/时间线/版本/AI。")));
        }
        match self.pro.tab {
            0 => page.child(self.pro_timeline_tab(t, cx)),
            1 => page.child(self.pro_screenplay_tab(t, cx)),
            2 => page.child(self.pro_language_tab(t, cx)),
            3 => page.child(self.pro_a11y_tab(t, cx)),
            _ => page.child(self.pro_update_tab(t, cx)),
        }
    }

    // ---- R-11 ----
    fn pro_timeline_tab(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let p = self.project.as_ref().unwrap();
        let active = p.active_timeline_id();
        let mut c = card(t).child(section_title(t, "多时间线 / 世界线（切换不串数据）"));
        let mut row = div().flex().gap(px(space::S2)).flex_wrap();
        for tl in p.timelines() {
            let id = tl.id.clone();
            let del_id = tl.id.clone();
            row = row
                .child(btn(t, SharedString::from(format!("tl-switch-{id}")),
                    format!("{}（{}）", tl.title, tl.kind), tl.id == active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.set_active_timeline(&id)
                                .map(|()| "已切换时间线".to_string());
                            this.pro_status(r);
                        }
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("tl-del-{del_id}")), "删线", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.delete_timeline(&del_id)
                                .map(|to| format!("时间线已删除，事件已移至 {to}（未删事件）"));
                            this.pro_status(r);
                        }
                        cx.notify();
                    })));
        }
        c = c.child(row)
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.tl_title)))
                .child(btn(t, "tl-new", "新建时间线", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let title = this.pro.tl_title.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            let mut tl = Timeline { title, ..Default::default() };
                            let r = p.save_timeline(&mut tl)
                                .and_then(|()| p.set_active_timeline(&tl.id))
                                .map(|()| "时间线已创建并切换".to_string());
                            this.pro_status(r);
                        }
                        cx.notify();
                    }))));
        // groups of the active line
        let mut groups = card(t).child(section_title(t, "事件分组（可折叠）"));
        for g in p.timeline_groups(&active) {
            let gid = g.id.clone();
            let collapsed = g.collapsed;
            let count = p.pro_events(&active).iter()
                .filter(|e| e.group_id == g.id).count();
            groups = groups.child(div().flex().items_center().gap(px(space::S2))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("{} {} · {count} 个事件",
                        if collapsed { "▸" } else { "▾" }, g.title)))
                .child(btn(t, SharedString::from(format!("tlg-toggle-{gid}")),
                    if collapsed { "展开" } else { "折叠" }, false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.set_group_collapsed(&gid, !collapsed);
                        }
                        cx.notify();
                    }))));
        }
        groups = groups.child(div().flex().gap(px(space::S2))
            .child(div().flex_1().child(Input::new(&self.pro.group_title)))
            .child(btn(t, "tlg-new", "新建分组", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.pro.group_title.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        let mut g = TimelineGroup {
                            timeline_id: p.active_timeline_id(), title,
                            ..Default::default()
                        };
                        let r = p.save_timeline_group(&mut g)
                            .map(|()| "分组已创建".to_string());
                        this.pro_status(r);
                    }
                    cx.notify();
                }))));
        // events of active line + link to current scene
        let mut events = card(t).child(section_title(t,
            "本线事件（绝对时间与相对时间并存；可关联当前场景，双向可见）"));
        let collapsed_groups: std::collections::HashSet<String> =
            p.timeline_groups(&active).iter()
                .filter(|g| g.collapsed).map(|g| g.id.clone()).collect();
        for e in p.pro_events(&active) {
            if collapsed_groups.contains(&e.group_id) {
                continue;
            }
            let eid = e.event.id.clone();
            events = events.child(div().flex().items_center().gap(px(space::S2))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("{} · {} · 排序 {} · 人物 {} · 关联场景 {} 个",
                        e.event.title, e.time_label(), e.event.story_sort,
                        e.event.characters, e.scene_ids.len())))
                .child(btn(t, SharedString::from(format!("evt-link-{eid}")),
                    "关联当前场景", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match (this.sel_scene.clone(), this.project.as_mut()) {
                            (Some(scene), Some(p)) => {
                                let r = p.link_event_scene(&eid, &scene)
                                    .map(|()| "事件已关联当前场景".to_string());
                                this.pro_status(r);
                            }
                            _ => this.status_msg = "先在正文打开一个场景".into(),
                        }
                        cx.notify();
                    }))));
        }
        if p.pro_events(&active).is_empty() {
            events = events.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_muted)
                .child("本线暂无事件。在 Timeline 页新建事件，或切换到其他世界线查看。"));
        }
        // alignment + export
        let align = p.chapter_event_alignment();
        let aligned: usize = align.iter()
            .flat_map(|(_, rows)| rows.iter().map(|(_, evts)| evts.len())).sum();
        let export = card(t).child(section_title(t, "章节—事件对齐与报告导出"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("对齐视图：{} 章，场景共关联 {aligned} 个事件（节奏/伏笔检查）。",
                    align.len())))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "tl-export-csv", "导出 CSV 报告", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let active = p.active_timeline_id();
                            let r = p.export_timeline_report(Some(&active), "csv")
                                .map(|path| format!("已导出 {}", path.display()));
                            this.pro_status(r);
                        }
                        cx.notify();
                    })))
                .child(btn(t, "tl-export-md", "导出 Markdown 报告", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.export_timeline_report(None, "md")
                                .map(|path| format!("已导出 {}", path.display()));
                            this.pro_status(r);
                        }
                        cx.notify();
                    }))));
        div().flex().flex_col().gap(px(space::S4)).child(c).child(groups)
            .child(events).child(export)
    }

    // ---- R-22 ----
    fn pro_screenplay_tab(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let p = self.project.as_ref().unwrap();
        let kind = p.project_kind();
        let mut head = card(t).child(section_title(t,
            "项目类型（与小说共享人物/世界观/时间线/版本/AI）"));
        let mut row = div().flex().gap(px(space::S2)).flex_wrap();
        for (id, label) in crate::store::PROJECT_KINDS {
            row = row.child(btn(t, SharedString::from(format!("kind-{id}")),
                label, kind == id)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let r = p.set_project_kind(id)
                            .map(|()| format!("项目类型已切换为 {label}"));
                        this.pro_status(r);
                    }
                    cx.notify();
                })));
        }
        head = head.child(row).child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
            .text_color(t.text_muted)
            .child("Element 状态机：Enter 按 场景头→动作、角色→对话、对话→动作、转场→场景头 推进；Tab 在 动作→角色→括号→对话 间循环；Ctrl+1..6 直接切换元素（本页签内）。场景头/角色/转场自动大写，对话缩进、角色居中列、转场右对齐。"));
        // scene picker
        let scenes = p.all_scenes();
        let current_scene = if scenes.iter().any(|s| s.id == self.pro.script_scene) {
            self.pro.script_scene.clone()
        } else {
            scenes.first().map(|s| s.id.clone()).unwrap_or_default()
        };
        let numbers: std::collections::HashMap<String, String> =
            p.scene_numbers().into_iter().collect();
        let mut picker = card(t).child(section_title(t, "场景（场景号）"));
        let mut srow = div().flex().gap(px(space::S2)).flex_wrap();
        for sc in scenes.iter().take(24) {
            let sid = sc.id.clone();
            srow = srow.child(btn(t, SharedString::from(format!("sp-scene-{sid}")),
                format!("{} {}", numbers.get(&sc.id).cloned().unwrap_or_default(), sc.title),
                sc.id == current_scene)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pro.script_scene = sid.clone();
                    cx.notify();
                })));
        }
        picker = picker.child(srow);
        // element editor
        let mut editor = card(t).child(section_title(t, "元素编辑"));
        let mut erow = div().flex().gap(px(space::S2)).flex_wrap();
        for (i, ek) in [ElementKind::SceneHeading, ElementKind::Action,
                        ElementKind::Character, ElementKind::Parenthetical,
                        ElementKind::Dialogue, ElementKind::Transition].iter().enumerate() {
            let ek = *ek;
            erow = erow.child(btn(t, SharedString::from(format!("el-kind-{i}")),
                format!("Ctrl+{} {}", i + 1, ek.label()),
                self.pro.element_kind == ek)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pro.element_kind = ek;
                    cx.notify();
                })));
        }
        editor = editor.child(erow)
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.element_text)))
                .child(btn(t, "el-add", "添加元素（Enter 推进）", true)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let text = this.pro.element_text.read(cx).value().to_string();
                        let scene = if this.pro.script_scene.is_empty() {
                            this.project.as_ref()
                                .and_then(|p| p.all_scenes().first().map(|s| s.id.clone()))
                                .unwrap_or_default()
                        } else {
                            this.pro.script_scene.clone()
                        };
                        if scene.is_empty() {
                            this.status_msg = "先创建一个场景".into();
                        } else if let Some(p) = this.project.as_mut() {
                            let kind = this.pro.element_kind;
                            let r = p.add_script_element(&scene, kind, &text)
                                .map(|_| format!("已添加{}，下一元素：{}",
                                    kind.label(), kind.next_on_enter().label()));
                            this.pro_status(r);
                            this.pro.element_kind = kind.next_on_enter();
                            this.pro.element_text.update(cx, |s, cx| {
                                s.set_value("", window, cx);
                            });
                        }
                        cx.notify();
                    })))
                .child(btn(t, "el-tab", "Tab 切换元素", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro.element_kind = this.pro.element_kind.next_on_tab();
                        cx.notify();
                    }))));
        for el in p.script_elements(&current_scene) {
            let del = el.id.clone();
            editor = editor.child(div().flex().items_center().gap(px(space::S2))
                .child(div().w(px(90.0)).text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted).child(el.element_kind().label()))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("{}{}", el.text,
                        if el.dual_group.is_empty() { "" } else { " 〔双人对话〕" })))
                .child(btn(t, SharedString::from(format!("el-del-{del}")), "删除", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.delete_script_element(&del);
                        }
                        cx.notify();
                    }))));
        }
        editor = editor.child(div().flex().gap(px(space::S2)).flex_wrap()
            .child(btn(t, "el-dual", "最近两个角色块设双人对话", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let scene = if this.pro.script_scene.is_empty() {
                            p.all_scenes().first().map(|s| s.id.clone()).unwrap_or_default()
                        } else { this.pro.script_scene.clone() };
                        let els = p.script_elements(&scene);
                        // last two character blocks: from second-last Character to end
                        let char_pos: Vec<usize> = els.iter().enumerate()
                            .filter(|(_, e)| e.element_kind() == ElementKind::Character)
                            .map(|(i, _)| i).collect();
                        if char_pos.len() >= 2 {
                            let ids: Vec<String> = els[char_pos[char_pos.len() - 2]..]
                                .iter().map(|e| e.id.clone()).collect();
                            let r = p.set_dual_dialogue(&ids, "dual-ui")
                                .map(|()| "已设双人对话（并排渲染）".to_string());
                            this.pro_status(r);
                        } else {
                            this.status_msg = "需要至少两个角色块".into();
                        }
                    }
                    cx.notify();
                })))
            .child(btn(t, "sp-lock", "锁定场景号（插入得 A/B 号）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let r = p.lock_scene_numbers()
                            .map(|n| format!("已锁定 {} 个场景号", n.len()));
                        this.pro_status(r);
                    }
                    cx.notify();
                }))));
        // title page settings
        let settings = p.screenplay_settings();
        let title_card = card(t).child(section_title(t, "标题页 / 页眉 / 修订色"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("当前：{} · 编剧 {} · 页码 {} · 场景号 {} · 修订色 {}",
                    settings.title, settings.author,
                    if settings.show_page_numbers { "开" } else { "关" },
                    if settings.show_scene_numbers { "开" } else { "关" },
                    if settings.revision_color.is_empty() { "无" } else { &settings.revision_color })))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.sp_title)))
                .child(div().flex_1().child(Input::new(&self.pro.sp_author)))
                .child(btn(t, "sp-settings-save", "保存标题页", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let title = this.pro.sp_title.read(cx).value().to_string();
                        let author = this.pro.sp_author.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            let mut s = p.screenplay_settings();
                            if !title.is_empty() { s.title = title; }
                            if !author.is_empty() { s.author = author; }
                            let r = p.save_screenplay_settings(&s)
                                .map(|()| "标题页已保存".to_string());
                            this.pro_status(r);
                        }
                        cx.notify();
                    }))));
        // format assistant
        let mut assistant = card(t).child(section_title(t,
            "Format Assistant（只报告；一键修复需二次确认）"))
            .child(btn(t, "sp-check", "运行格式检查", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_ref() {
                        this.pro.issues = p.format_assistant();
                        this.pro.confirm_fix = None;
                        this.status_msg = format!("格式检查完成：{} 个问题",
                            this.pro.issues.len());
                    }
                    cx.notify();
                })));
        for (i, issue) in self.pro.issues.iter().enumerate() {
            let confirming = self.pro.confirm_fix == Some(i);
            let mut row = div().flex().items_center().gap(px(space::S2))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.amber)
                    .child(format!("[{}] {}（场景「{}」）",
                        issue.kind, issue.message, issue.scene_title)));
            if !issue.fix.is_empty() {
                row = row.child(btn(t, SharedString::from(format!("sp-fix-{i}")),
                    if confirming { "确认修复？".to_string() }
                    else { issue.fix_label.clone() },
                    confirming)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.pro.confirm_fix == Some(i) {
                            if let Some(issue) = this.pro.issues.get(i).cloned() {
                                let r = match this.project.as_mut() {
                                    Some(p) => {
                                        let r = p.apply_script_fix(&issue, true)
                                            .map(|()| "修复已应用".to_string());
                                        this.pro.issues = p.format_assistant();
                                        r
                                    }
                                    None => Err(anyhow::anyhow!("无项目")),
                                };
                                this.pro_status(r);
                            }
                            this.pro.confirm_fix = None;
                        } else {
                            this.pro.confirm_fix = Some(i);
                        }
                        cx.notify();
                    })));
            }
            assistant = assistant.child(row);
        }
        // convert + export
        let conv = self.pro.confirm_convert.clone();
        let actions = card(t).child(section_title(t, "互转与导出（互转需二次确认）"))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "sp-to-script",
                    if conv == "to_script" { "确认小说→剧本？" } else { "小说场景→剧本草稿" },
                    conv == "to_script")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.pro.confirm_convert == "to_script" {
                            let scene = this.pro.script_scene.clone();
                            if let Some(p) = this.project.as_mut() {
                                let scene = if scene.is_empty() {
                                    p.all_scenes().first().map(|s| s.id.clone())
                                        .unwrap_or_default()
                                } else { scene };
                                let r = p.convert_scene_to_script(&scene, true, false)
                                    .map(|n| format!("已生成 {n} 个剧本元素草稿"));
                                this.pro_status(r);
                            }
                            this.pro.confirm_convert.clear();
                        } else {
                            this.pro.confirm_convert = "to_script".into();
                        }
                        cx.notify();
                    })))
                .child(btn(t, "sp-to-novel",
                    if conv == "to_novel" { "确认剧本→小说？" } else { "剧本→小说正文" },
                    conv == "to_novel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.pro.confirm_convert == "to_novel" {
                            let scene = this.pro.script_scene.clone();
                            if let Some(p) = this.project.as_mut() {
                                let scene = if scene.is_empty() {
                                    p.all_scenes().first().map(|s| s.id.clone())
                                        .unwrap_or_default()
                                } else { scene };
                                let r = p.convert_script_to_novel(&scene, true)
                                    .map(|()| "已转回小说正文（原稿已快照）".to_string());
                                this.pro_status(r);
                            }
                            this.pro.confirm_convert.clear();
                        } else {
                            this.pro.confirm_convert = "to_novel".into();
                        }
                        cx.notify();
                    })))
                .child(btn(t, "sp-pdf", "导出剧本 PDF", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.export_screenplay_pdf()
                                .map(|path| format!("已导出 {}", path.display()));
                            this.pro_status(r);
                        }
                        cx.notify();
                    })))
                .child(btn(t, "sp-report", "导出制作报表", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.export_production_report("md")
                                .map(|path| format!("已导出 {}", path.display()));
                            this.pro_status(r);
                        }
                        cx.notify();
                    }))));
        let report = p.production_report();
        let report_card = card(t).child(section_title(t, "制作报表预览"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("场景 {} · 预计 {} 页 · 角色 {} · 地点 {}",
                    report.scene_count, report.page_count,
                    report.character_dialogue.len(), report.locations.len())));
        div().flex().flex_col().gap(px(space::S4)).child(head).child(picker)
            .child(editor).child(title_card).child(assistant).child(actions)
            .child(report_card)
    }

    // ---- R-26 ----
    fn pro_language_tab(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let p = self.project.as_ref().unwrap();
        let mut langs = card(t).child(section_title(t,
            "项目语言（源语言 + 1..N 目标语言；新增语言不破坏旧双语数据）"));
        for l in p.languages() {
            langs = langs.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_secondary)
                .child(format!("{} {} · {} · 字数比 {:.1}–{:.1} · 标点 {}",
                    l.code, l.label,
                    if l.role == "source" { "源语言" } else { "目标语言" },
                    l.ratio_min, l.ratio_max, l.punctuation)));
        }
        langs = langs.child(div().flex().gap(px(space::S2))
            .child(div().flex_1().child(Input::new(&self.pro.lang_code)))
            .child(div().flex_1().child(Input::new(&self.pro.lang_label)))
            .child(btn(t, "lang-add", "新增目标语言", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    let code = this.pro.lang_code.read(cx).value().to_string();
                    let label = this.pro.lang_label.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        let r = p.save_language(&ProjectLanguage {
                            code: code.clone(), role: "target".into(),
                            label: if label.is_empty() { code.clone() } else { label },
                            ratio_min: 0.4, ratio_max: 3.0,
                            punctuation: "halfwidth".into(), ..Default::default()
                        }).map(|()| format!("语言 {code} 已加入（旧双语正文未动）"));
                        this.pro_status(r);
                        this.pro.lang_sel = code;
                    }
                    cx.notify();
                }))));
        // dashboard
        let targets = p.target_languages();
        let sel = if targets.iter().any(|l| l.code == self.pro.lang_sel) {
            self.pro.lang_sel.clone()
        } else {
            targets.first().map(|l| l.code.clone()).unwrap_or_default()
        };
        let mut dash = card(t).child(section_title(t, "翻译进度仪表盘"));
        let mut row = div().flex().gap(px(space::S2)).flex_wrap();
        for l in &targets {
            let code = l.code.clone();
            row = row.child(btn(t, SharedString::from(format!("lang-sel-{code}")),
                format!("{} {}", l.code, l.label), l.code == sel)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pro.lang_sel = code.clone();
                    cx.notify();
                })));
        }
        dash = dash.child(row);
        if !sel.is_empty() {
            let d = p.translation_dashboard(&sel, None);
            dash = dash.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_secondary)
                .child(format!("{sel}：已译 {} · 未译 {} · 待复核 {} · 过期（源文已改）{}",
                    d.translated, d.untranslated, d.review, d.stale)));
            for r in d.rows.iter().take(30) {
                dash = dash.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(if r.ratio_ok { t.text_muted } else { t.amber })
                    .child(format!("{} / {} · {} · 源 {} 字 → 译 {} 字 · 比 {:.2}{}",
                        r.chapter_title, r.scene_title, r.status,
                        r.source_chars, r.target_chars, r.ratio,
                        if r.ratio_ok { "" } else { " ⚠ 超阈值" })));
            }
        }
        // glossary + export
        let glossary_count = p.glossary().len();
        let tools = card(t).child(section_title(t,
            "术语表（别名/词性/大小写复数/禁用译名/示例）与多语言导出"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("术语 {glossary_count} 条。CSV/TMX 导入导出往返一致；导出保留场景 ID 对齐标记。")))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "gloss-csv", "导出术语 CSV", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro_export_glossary("csv");
                        cx.notify();
                    })))
                .child(btn(t, "gloss-tmx", "导出术语 TMX", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro_export_glossary("tmx");
                        cx.notify();
                    })))
                .child(btn(t, "ml-side", "左右对照导出", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro_export_multilingual("side_by_side");
                        cx.notify();
                    })))
                .child(btn(t, "ml-stack", "上下对照导出", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro_export_multilingual("stacked");
                        cx.notify();
                    })))
                .child(btn(t, "ml-sep", "分册导出", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pro_export_multilingual("separate");
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.glossary_path)))
                .child(btn(t, "gloss-import", "导入术语（CSV/TMX）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.pro.glossary_path.read(cx).value().to_string();
                        let r = (|| -> anyhow::Result<String> {
                            let text = std::fs::read_to_string(&path)?;
                            let p = this.project.as_mut()
                                .ok_or_else(|| anyhow::anyhow!("无项目"))?;
                            let (added, updated) = if path.ends_with(".tmx") {
                                p.import_glossary_tmx(&text)?
                            } else {
                                p.import_glossary_csv(&text)?
                            };
                            Ok(format!("术语导入完成：新增 {added}，更新 {updated}"))
                        })();
                        this.pro_status(r);
                        cx.notify();
                    }))));
        let _ = GlossaryEntry::default();
        div().flex().flex_col().gap(px(space::S4)).child(langs).child(dash).child(tools)
    }

    fn pro_export_glossary(&mut self, format: &str) {
        let r = (|| -> anyhow::Result<String> {
            let p = self.project.as_mut()
                .ok_or_else(|| anyhow::anyhow!("无项目"))?;
            p.ensure_writable("导出术语表")?;
            let (ext, text) = if format == "tmx" {
                ("tmx", p.export_glossary_tmx())
            } else {
                ("csv", p.export_glossary_csv())
            };
            let dir = p.dir.join("Exports");
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("glossary-{}.{ext}", store::now_secs_pub()));
            store::atomic_write(&path, text.as_bytes())?;
            Ok(format!("已导出 {}", path.display()))
        })();
        self.pro_status(r);
    }

    fn pro_export_multilingual(&mut self, layout: &str) {
        let lang = self.pro.lang_sel.clone();
        let r = (|| -> anyhow::Result<String> {
            let p = self.project.as_mut()
                .ok_or_else(|| anyhow::anyhow!("无项目"))?;
            let files = p.export_multilingual(&lang, layout)?;
            Ok(format!("已导出 {}", files.iter()
                .map(|f| f.display().to_string()).collect::<Vec<_>>().join("、")))
        })();
        self.pro_status(r);
    }

    // ---- R-37 ----
    fn pro_a11y_tab(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let a = &self.a11y;
        let mut settings = card(t).child(section_title(t,
            "无障碍与国际化（键盘全流程：Ctrl+1..9/0 切模块、Esc 关对话框、焦点顺序 活动栏→资源管理器→标签→编辑器→检查器→状态栏）"))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "a11y-hc", "高对比模式", a.high_contrast)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.high_contrast = !this.a11y.high_contrast;
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "a11y-rm", "减少动态", a.reduce_motion)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.reduce_motion = !this.a11y.reduce_motion;
                        this.persist_layout();
                        this.status_msg =
                            "减少动态已切换（本应用无装饰动画，开关保证未来动效默认关闭）".into();
                        cx.notify();
                    })))
                .child(btn(t, "a11y-ring", "焦点环", a.focus_ring)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.focus_ring = !this.a11y.focus_ring;
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "a11y-lang-zh", "界面中文", a.ui_lang == "zh")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.ui_lang = "zh".into();
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "a11y-lang-en", "UI English", a.ui_lang == "en")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.ui_lang = "en".into();
                        this.persist_layout();
                        cx.notify();
                    }))))
            .child(div().flex().items_center().gap(px(space::S2))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("界面字号缩放 {:.0}%（80%–200%）", a.ui_scale * 100.0)))
                .child(btn(t, "a11y-scale-down", "A-", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.ui_scale = (this.a11y.ui_scale - 0.1).clamp(0.8, 2.0);
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "a11y-scale-up", "A+", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.a11y.ui_scale = (this.a11y.ui_scale + 0.1).clamp(0.8, 2.0);
                        this.persist_layout();
                        cx.notify();
                    }))));
        // contrast audit summary
        let entries: Vec<_> = crate::theme::audit_pairs().iter()
            .flat_map(|(name, pairs)| crate::a11y::audit_palette(name, pairs))
            .collect();
        let failed = entries.iter().filter(|e| !e.pass_aa).count();
        let mut audit = card(t).child(section_title(t, "对比度审计（WCAG AA ≥ 4.5:1）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if failed == 0 { t.green } else { t.red })
                .child(format!("深色/浅色/高对比共 {} 对主要文本，未过 {failed} 对。命令行明细：novel-studio --contrast-audit",
                    entries.len())));
        for e in entries.iter().take(8) {
            audit = audit.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(format!("{} {} {:.2}:1", e.theme, e.pair, e.ratio)));
        }
        let limits = card(t).child(section_title(t, "如实标注的限制"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child("屏幕阅读器：GPUI 0.3 对自绘元素的 AccessKit 树支持有限，本版提供窗口标题/工具提示/文本内容与完整键盘路径，不声称读屏全遍历已验收（见 docs/ACCESSIBILITY.md）。高 DPI：跟随 Wayland 缩放（1x/1.25x/1.5x/2x 真机待验）。竖排/RTL：P3 研究，不承诺。IME：fcitx5 中文 20 项 + 日/韩/越基础项矩阵见 docs/REGRESSION.md，真机执行待回报。"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("日期/数字本地化示例：{} · {} 字",
                    crate::a11y::format_date_locale(store::now_secs_pub(), &a.ui_lang),
                    crate::a11y::format_number_locale(300000, &a.ui_lang, true))));
        settings = settings.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
            .text_color(t.text_muted)
            .child("字号缩放作用于本页与标题层级；正文字号在专注/样式设置中独立调节（全界面像素级缩放为已知简化）。"));
        let mut col = div().flex().flex_col().gap(px(space::S4)).child(settings);
        col = col.child(fold_header(t, cx, "professional:audit",
            self.section_open("professional:audit"),
            Some(format!("{} 对主要文本，未过 {} 对", entries.len(), failed))));
        if self.section_open("professional:audit") {
            col = col.child(audit).child(limits);
        }
        col
    }

    // ---- R-40 ----
    fn pro_update_tab(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let p = self.project.as_ref().unwrap();
        let mut update = card(t).child(section_title(t,
            "检查更新（打开时自动提醒；只提醒，不自动下载安装）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child("每次打开时后台查一次版本：有新版弹提醒并在状态栏给出「打开下载页」；没网/超时/私有仓库 404 一律静默，不打扰。只发一个版本 GET，不带项目数据与标识；下载与安装仍由你确认，安装前核对 SHA256。默认源是 GitHub 仓库 xeoriam/Novel-Studio 的 Releases——仓库私有期间未认证访问返回 404，提醒不会触发；仓库公开并发布 Release 后自动生效，也可改填可访问的 version.json 地址。"))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "upd-auto-toggle",
                    if self.update_auto_check { "自动检查：开（点此关闭）" }
                    else { "自动检查：关（点此开启）" },
                    self.update_auto_check)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_auto_check = !this.update_auto_check;
                        this.status_msg = if this.update_auto_check {
                            "已开启打开时自动检查更新".into()
                        } else {
                            "已关闭自动检查更新（仍可手动立即检查）".into()
                        };
                        this.persist_layout();
                        cx.notify();
                    })))
                .child(btn(t, "upd-check-now", "立即联网检查", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_url = this.pro.update_url_input
                            .read(cx).value().trim().to_string();
                        this.persist_layout();
                        this.start_update_check(true);
                        cx.notify();
                    })))
                .when_some(self.update_available.clone(), |d, upd| {
                    let url = upd.url.clone();
                    let ver = upd.latest.clone();
                    d.child(btn(t, "upd-open-page",
                        format!("打开下载页（{ver}）"), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.status_msg = match crate::update::open_download_page(&url) {
                                Ok(()) => "已打开下载页；下载后请核对 SHA256 再安装".into(),
                                Err(e) => format!("打开下载页失败: {e}"),
                            };
                            cx.notify();
                        })))
                    .child(btn(t, "upd-dismiss", "不再提醒此版", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.update_dismissed_version = ver.clone();
                            this.update_available = None;
                            this.status_msg = format!("已跳过 {ver}，更高版本仍会提醒");
                            this.persist_layout();
                            cx.notify();
                        })))
                }))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.update_url_input)))
                .child(btn(t, "upd-save-url", "保存更新源", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_url = this.pro.update_url_input
                            .read(cx).value().trim().to_string();
                        this.status_msg = format!("更新源已保存：{}",
                            crate::update::effective_url(&this.update_url));
                        this.persist_layout();
                        cx.notify();
                    }))))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child(format!("当前版本 {} · 数据 schema v{}（最小兼容 v{}）{}",
                    doctor::VERSION, p.schema_version,
                    crate::store::structure::MIN_COMPATIBLE_SCHEMA,
                    if p.downgrade_read_only {
                        " · ⚠ 本库由更新版本写入，已只读打开"
                    } else { "" })))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.pro.manifest_path)))
                .child(btn(t, "upd-check", "检查更新清单", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.pro.manifest_path.read(cx).value().to_string();
                        this.pro.update_result = match std::fs::read_to_string(&path) {
                            Ok(text) => match store::check_update_manifest(
                                doctor::VERSION, &text) {
                                Ok(check) => format!("{}\n变更说明：{}\n下载：{}",
                                    check.guidance, check.notes, check.url),
                                Err(e) => format!("更新清单无效: {e}"),
                            },
                            Err(e) => format!("读取清单失败: {e}（先从发布页下载清单 JSON）"),
                        };
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "upd-backup", "升级前备份（迁移快照）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let r = p.prepare_update_backup("next")
                                .map(|path| format!(
                                    "升级前备份已生成 {}（回滚：关闭应用后拷回 project.db，或解压旧版本包覆盖安装）",
                                    path.display()));
                            this.pro_status(r);
                        }
                        cx.notify();
                    }))));
        if !self.pro.update_result.is_empty() {
            update = update.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_secondary).child(self.pro.update_result.clone()));
        }
        for (at, from, to, path) in p.update_log() {
            update = update.child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(format!("{} · {from} → {to} · 备份 {path}",
                    crate::a11y::format_date_locale(at, &self.a11y.ui_lang))));
        }
        let dist = card(t).child(section_title(t, "分发与桌面集成"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                .child("tar.gz 预编译包 + install.sh（支持 --prefix 自定义目录）+ AppImage 构建脚本 scripts/build-appimage.sh + Flatpak 清单 packaging/（沙箱限制：Git/Restic/Ollama 本机集成在沙箱内受限，见 docs/DISTRIBUTION.md）。桌面集成：.desktop + MIME 关联（.novel/.md）+ 图标 + bash/zsh/fish 命令补全（packaging/completions/）。诊断：novel-studio --doctor 或本页。跨平台：Linux/Wayland 优先，Windows/macOS 未真机（路径/字体/输入法差异见 docs/DISTRIBUTION.md）。第三方许可与 SBOM 随包：LICENSE-NOTICE.md / SBOM.md。"));
        let mut col = div().flex().flex_col().gap(px(space::S4)).child(update);
        col = col.child(fold_header(t, cx, "professional:dist",
            self.section_open("professional:dist"), None));
        if self.section_open("professional:dist") {
            col = col.child(dist);
        }
        col
    }
}
