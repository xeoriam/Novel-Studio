//! v0.9.2 supplement UI panels: onboarding/tour (Dashboard),
//! Research/Scrapbook (Knowledge), Beat Board/Story Map +
//! structure reorganisation (Plot), entity/graph enhancement
//! (Characters/World), snapshot version tree (Manuscript),
//! Git/Restic + help/changelog (Settings). All logic lives in
//! `store::supplement` / `tools`; this module is wiring only.

use super::*;
use crate::store::{
    Beat, CharacterExt, MapHotspot, ResearchItem, ScrapItem, WorldExt,
};

pub(crate) struct SupplementUi {
    pub(crate) ctx_research: bool,
    pub(crate) msg: String,
    // Research
    pub(crate) research_sel: Option<String>,
    pub(crate) research_page: i64,
    pub(crate) pdf_page_input: Entity<InputState>,
    pub(crate) res_title: Entity<InputState>,
    pub(crate) res_body: Entity<TextareaState>,
    pub(crate) res_url: Entity<InputState>,
    pub(crate) res_tags: Entity<InputState>,
    pub(crate) res_summary: Entity<InputState>,
    pub(crate) res_path: Entity<InputState>,
    // v2.2.0 material canvas + journey review
    pub(crate) mat_viewport: crate::v2::CanvasViewport,
    pub(crate) mat_pan_last: Option<(f32, f32)>,
    pub(crate) mat_drag: Option<(String, f32, f32, f32, f32)>,
    pub(crate) mat_positions: std::collections::HashMap<String, [f32; 2]>,
    pub(crate) mat_project_key: String,
    pub(crate) mat_tag: Option<String>,
    pub(crate) mat_kind: Option<String>,
    pub(crate) mat_query: Entity<InputState>,
    pub(crate) highlight_text: Entity<InputState>,
    // v4.1.0 project canvas + desk inbox + space preview
    pub(crate) proj_viewport: crate::v2::CanvasViewport,
    pub(crate) proj_pan_last: Option<(f32, f32)>,
    pub(crate) proj_drag: Option<(String, f32, f32, f32, f32)>,
    pub(crate) proj_positions: std::collections::HashMap<String, [f32; 2]>,
    pub(crate) proj_project_key: String,
    pub(crate) proj_kind: Option<String>,
    pub(crate) proj_query: Entity<InputState>,
    pub(crate) proj_sel: Option<String>,
    pub(crate) proj_preview: bool,
    pub(crate) inbox_title: Entity<InputState>,
    pub(crate) inbox_body: Entity<TextareaState>,
    pub(crate) journey_viewport: crate::v2::CanvasViewport,
    pub(crate) journey_pan_last: Option<(f32, f32)>,
    pub(crate) scrap_title: Entity<InputState>,
    pub(crate) scrap_body: Entity<InputState>,
    // Beats
    pub(crate) beat_sel: Option<String>,
    pub(crate) beat_link_from: Option<String>,
    pub(crate) beat_drag: Option<(String, f32, f32, f64, f64)>,
    /// v2.0.0 beat canvas pan/zoom.
    pub(crate) beat_viewport: crate::v2::CanvasViewport,
    pub(crate) beat_pan_last: Option<(f32, f32)>,
    pub(crate) beat_title: Entity<InputState>,
    pub(crate) beat_body: Entity<InputState>,
    pub(crate) beat_group: Entity<InputState>,
    pub(crate) beat_tags: Entity<InputState>,
    pub(crate) beat_act: Entity<InputState>,
    pub(crate) beat_color: Entity<InputState>,
    pub(crate) beat_image: Entity<InputState>,
    // Structure reorganisation
    pub(crate) struct_scenes: Vec<String>,
    pub(crate) struct_src: Option<String>,
    pub(crate) struct_dst: Option<String>,
    pub(crate) struct_new_title: Entity<InputState>,
    pub(crate) struct_preview: String,
    pub(crate) struct_check: String,
    // Entity / graph
    pub(crate) ext_inputs: Vec<Entity<InputState>>,
    pub(crate) graph_kind: String,
    pub(crate) graph_min_weight: i64,
    pub(crate) graph_layout: String,
    pub(crate) graph_query: Entity<InputState>,
    pub(crate) entity_preview: String,
    pub(crate) delete_armed: Option<String>,
    pub(crate) hotspot_label: Entity<InputState>,
    pub(crate) hotspot_xy: Entity<InputState>,
    // Snapshots
    pub(crate) diff_version: Option<String>,
    pub(crate) diff_cursor: usize,
    pub(crate) ignore_ws: bool,
    pub(crate) ignore_punct: bool,
    pub(crate) selected_paras: Vec<usize>,
    pub(crate) milestone_name: Entity<InputState>,
    pub(crate) snap_name: Entity<InputState>,
    pub(crate) snap_tags: Entity<InputState>,
    pub(crate) batch_report: String,
    pub(crate) batch_failed: Vec<String>,
    pub(crate) cleanup_keep: i64,
    // Tools / help
    pub(crate) copy_text: String,
    pub(crate) verify_text: String,
    pub(crate) help_module: String,
    pub(crate) show_changelog: bool,
}

impl SupplementUi {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NovelStudio>) -> Self {
        let ext_placeholders = [
            "口癖，如：啧", "说话风格，如：短句、爱反问", "目标/动机细化",
            "恐惧", "弧线阶段，如：拒绝召唤", "阵营", "家族",
            "世界观父条目 id（层级分类，留空=顶层）", "别名/同义词（逗号分隔）",
            "图片/地图路径", "时间有效性起，如 雾历三年", "时间有效性止",
            "来源链接 URL",
        ];
        Self {
            ctx_research: false,
            msg: String::new(),
            research_sel: None,
            research_page: 1,
            pdf_page_input: make_input(window, cx, "跳到页码"),
            res_title: make_input(window, cx, "Research 标题"),
            res_body: make_textarea(window, cx, "Markdown 笔记正文…"),
            res_url: make_input(window, cx, "网页 URL（链接/快照）"),
            res_tags: make_input(window, cx, "标签（逗号分隔）"),
            res_summary: make_input(window, cx, "摘要"),
            res_path: make_input(window, cx, "导入文件路径（.md/.png/.jpg/.pdf…）"),
            mat_viewport: crate::v2::CanvasViewport::default(),
            mat_pan_last: None,
            mat_drag: None,
            mat_positions: Default::default(),
            mat_project_key: String::new(),
            mat_tag: None,
            mat_kind: None,
            mat_query: make_input(window, cx, "搜索素材卡（标题/摘要/标签）"),
            highlight_text: make_input(window, cx, "高亮文本（选中素材后粘贴/输入，成卡带出处）"),
            proj_viewport: crate::v2::CanvasViewport::default(),
            proj_pan_last: None,
            proj_drag: None,
            proj_positions: Default::default(),
            proj_project_key: String::new(),
            proj_kind: None,
            proj_query: make_input(window, cx, "搜索全项目（标题/摘要/引用）"),
            proj_sel: None,
            proj_preview: false,
            inbox_title: make_input(window, cx, "收件标题（可空，自动取首行）"),
            inbox_body: make_textarea(window, cx, "把灵感粘贴/输入到案头，先收进来再归位…"),
            journey_viewport: crate::v2::CanvasViewport::default(),
            journey_pan_last: None,
            scrap_title: make_input(window, cx, "Scrapbook 标题（跨项目）"),
            scrap_body: make_input(window, cx, "Scrapbook 片段/模板正文"),
            beat_sel: None,
            beat_link_from: None,
            beat_drag: None,
            beat_viewport: crate::v2::CanvasViewport::default(),
            beat_pan_last: None,
            beat_title: make_input(window, cx, "Beat 标题"),
            beat_body: make_input(window, cx, "Beat 自由文本/说明"),
            beat_group: make_input(window, cx, "分组"),
            beat_tags: make_input(window, cx, "标签"),
            beat_act: make_input(window, cx, "幕，如 第一幕 建置"),
            beat_color: make_input(window, cx, "颜色 #RRGGBB"),
            beat_image: make_input(window, cx, "图片引用路径（可选）"),
            struct_scenes: Vec::new(),
            struct_src: None,
            struct_dst: None,
            struct_new_title: make_input(window, cx, "新章节/模板标题"),
            struct_preview: String::new(),
            struct_check: String::new(),
            ext_inputs: ext_placeholders.iter()
                .map(|p| make_input(window, cx, p)).collect(),
            graph_kind: String::new(),
            graph_min_weight: 1,
            graph_layout: "circular".into(),
            graph_query: make_input(window, cx, "图谱搜索（节点名）"),
            entity_preview: String::new(),
            delete_armed: None,
            hotspot_label: make_input(window, cx, "地图热点标签，如 雾港码头"),
            hotspot_xy: make_input(window, cx, "热点坐标 x,y（0~1，如 0.35,0.6）"),
            diff_version: None,
            diff_cursor: 0,
            ignore_ws: false,
            ignore_punct: false,
            selected_paras: Vec::new(),
            milestone_name: make_input(window, cx, "里程碑名称，如 投稿前定稿"),
            snap_name: make_input(window, cx, "快照命名"),
            snap_tags: make_input(window, cx, "快照标签"),
            batch_report: String::new(),
            batch_failed: Vec::new(),
            cleanup_keep: 20,
            copy_text: String::new(),
            verify_text: String::new(),
            help_module: "dashboard".into(),
            show_changelog: false,
        }
    }
}

fn sup_text(t: &Tokens, s: String) -> Div {
    div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary).child(s)
}
fn sup_muted(t: &Tokens, s: String) -> Div {
    div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(s)
}

impl NovelStudio {
    fn sup_msg(&self, t: &Tokens) -> Div {
        if self.sup.msg.is_empty() { return div(); }
        div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
            .child(self.sup.msg.clone())
    }

    // ---------- R-36 onboarding / tour / changelog (Dashboard) ----------
    pub(crate) fn onboarding_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let state = store::onboarding_load(&self.root);
        let mut panel = card(t)
            .child(section_title(t, "新手引导"));
        if !state.done && !state.skipped {
            let step = state.step.min(3);
            panel = panel.child(sup_text(t, format!(
                "首次启动引导 第 {}/4 步（可跳过，之后可在 Settings 重新打开）", step + 1)));
            panel = match step {
                0 => panel.child(sup_muted(t, "1) 选择写作类型：".into()))
                    .child(div().flex().gap(px(space::S2)).children(
                        ["小说", "双语小说", "剧本"].iter().map(|kind| {
                            let kind = kind.to_string();
                            let label = kind.clone();
                            btn(t, SharedString::from(format!("onb-type-{kind}")),
                                label, state.writing_type == kind)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = store::onboarding_load(&this.root);
                                    s.writing_type = kind.clone();
                                    s.step = 1;
                                    let _ = store::onboarding_save(&this.root, &s);
                                    this.sup.msg = format!("写作类型：{kind}");
                                    cx.notify();
                                }))
                        }))),
                1 => panel.child(sup_muted(t,
                        "2) 导入旧项目或使用示例项目《雾港来信》（已自动创建）。\
                         导入：Settings 的导入区或 Dashboard 新建项目。".into()))
                    .child(btn(t, "onb-step2", "使用示例项目，继续", true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = store::onboarding_load(&this.root);
                            s.step = 2;
                            let _ = store::onboarding_save(&this.root, &s);
                            cx.notify();
                        }))),
                2 => panel.child(sup_muted(t, format!(
                        "3) 数据目录：{}（NOVEL_STUDIO_HOME 可改）。备份位置建议：\
                         项目 backups/ 自动备份 + Settings 的 Git/Restic 外部备份。",
                        self.root.display())))
                    .child(btn(t, "onb-step3", "知道了，继续", true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut s = store::onboarding_load(&this.root);
                            s.backup_dir = this.root.display().to_string();
                            s.step = 3;
                            let _ = store::onboarding_save(&this.root, &s);
                            cx.notify();
                        }))),
                _ => panel.child(sup_muted(t,
                        "4) AI 可选配置：本地 Ollama，未配置不影响写作/检查/编译导出。\
                         在 AI 页检测模型，或直接跳过。".into()))
                    .child(div().flex().gap(px(space::S2))
                        .child(btn(t, "onb-ai", "去 AI 页配置", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.module = Module::Ai;
                                cx.notify();
                            })))
                        .child(btn(t, "onb-finish", "完成引导", true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = store::onboarding_load(&this.root);
                                s.done = true;
                                s.seen_version = crate::doctor::VERSION.into();
                                let _ = store::onboarding_save(&this.root, &s);
                                this.sup.msg = "引导完成，开始写作吧".into();
                                cx.notify();
                            })))),
            };
            panel = panel.child(btn(t, "onb-skip", "跳过引导", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut s = store::onboarding_load(&this.root);
                    s.skipped = true;
                    s.seen_version = crate::doctor::VERSION.into();
                    let _ = store::onboarding_save(&this.root, &s);
                    cx.notify();
                })));
        }
        // Changelog notice after update.
        if state.seen_version != crate::doctor::VERSION
            && !state.seen_version.is_empty() {
            panel = panel.child(card(t).border_color(t.amber)
                .child(section_title(t, &format!(
                    "版本更新 {} 要点", crate::doctor::VERSION)))
                .child(sup_muted(t, store::changelog_latest()))
                .child(btn(t, "onb-changelog-seen", "知道了", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = store::onboarding_load(&this.root);
                        s.seen_version = crate::doctor::VERSION.into();
                        let _ = store::onboarding_save(&this.root, &s);
                        cx.notify();
                    }))));
        }
        // Feature tour checklist (persisted), folded (v1.3.0):
        // first launch shows only the steps above.
        panel = panel.child(fold_header(t, cx, "onboarding:tour",
            self.section_open("onboarding:tour"), None));
        if !self.section_open("onboarding:tour") {
            return panel.child(self.sup_msg(t));
        }
        panel = panel.child(section_title(t, "《雾港来信》特性导览任务清单"));
        for (key, label) in store::tour_tasks() {
            let done = state.tour.get(key).copied().unwrap_or(false);
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(btn(t, SharedString::from(format!("tour-{key}")),
                        if done { "✓ 已完成" } else { "○ 打勾" }, done)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut s = store::onboarding_load(&this.root);
                            let v = !s.tour.get(key).copied().unwrap_or(false);
                            s.tour.insert(key.to_string(), v);
                            let _ = store::onboarding_save(&this.root, &s);
                            cx.notify();
                        })))
                    .child(sup_text(t, label.into())));
        }
        panel.child(self.sup_msg(t))
    }

    // ---------- R-04 Research / Scrapbook (Knowledge) ----------
    pub(crate) fn research_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t,
                "Research 研究资料（默认不进编译/导出，显式加入才进附录）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        let items = p.research_items();
        if items.is_empty() {
            panel = panel.child(sup_muted(t,
                "暂无 Research 条目：下方新建笔记、导入文件（图片/PDF/Markdown）或保存网页链接/快照。".into()));
        }
        for item in &items {
            let id = item.id.clone();
            let id2 = item.id.clone();
            let id3 = item.id.clone();
            let id4 = item.id.clone();
            let id5 = item.id.clone();
            let selected = self.sup.research_sel.as_deref() == Some(item.id.as_str());
            let (ctx_id, ctx_title) = (item.id.clone(), item.title.clone());
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_context_menu(ObjectKind::ResearchItem, MenuTarget {
                            id: ctx_id.clone(), chapter_id: String::new(),
                            title: ctx_title.clone(), lang: "zh".into(),
                        }, event.position, window, cx);
                    }))
                    .child(btn(t, SharedString::from(format!("res-sel-{id}")),
                        format!("[{}] {}{}", item.kind, item.title,
                            if item.compile_include { " · 已加入编译" } else { "" }),
                        selected)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.sup.research_sel = Some(id.clone());
                            this.sup.research_page = 1;
                            if let Some(item) = this.project.as_ref()
                                .and_then(|p| p.research_item(&id)) {
                                this.sup.res_title.update(cx, |s, cx|
                                    s.set_value(item.title.clone(), window, cx));
                                this.sup.res_body.update(cx, |s, cx|
                                    s.set_value(item.body.clone(), window, cx));
                                this.sup.res_tags.update(cx, |s, cx|
                                    s.set_value(item.tags.clone(), window, cx));
                                this.sup.res_summary.update(cx, |s, cx|
                                    s.set_value(item.summary.clone(), window, cx));
                                this.sup.res_url.update(cx, |s, cx|
                                    s.set_value(item.url.clone(), window, cx));
                            }
                            cx.notify();
                        })))
                    .child(sup_muted(t, format!("{} {}", item.tags, item.summary)))
                    .child(btn(t, SharedString::from(format!("res-compile-{id2}")),
                        if item.compile_include { "移出编译" } else { "加入编译" }, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let cur = p.research_item(&id2)
                                    .map(|i| i.compile_include).unwrap_or(false);
                                this.sup.msg = match p.set_research_compile_include(&id2, !cur) {
                                    Ok(()) => if cur { "已移出编译".into() }
                                              else { "已显式加入编译（附录）".into() },
                                    Err(e) => format!("失败: {e}"),
                                };
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("res-ref-{id3}")),
                        "插入 @research 引用到当前场景", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match (this.sel_scene.clone(), this.project.as_mut()) {
                                (Some(scene), Some(p)) => {
                                    this.sup.msg = match p.insert_research_ref(&scene, "zh", &id3) {
                                        Ok(r) => format!("已插入引用 {r}"),
                                        Err(e) => format!("插入失败: {e}"),
                                    };
                                }
                                _ => this.sup.msg = "请先在 Manuscript 选中一个场景".into(),
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("res-ai-{id5}")),
                        "AI 素材摘要", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_struct_ai(
                                ai::StructAction::MaterialSummary, "material", &id5.clone(), cx);
                        })))
                    .child(btn(t, SharedString::from(format!("res-del-{id4}")), "删除", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.sup.msg = match p.delete_research_item(&id4) {
                                    Ok(()) => "已删除（进回收站）".into(),
                                    Err(e) => format!("删除失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))));
        }
        // Selected item preview: image / PDF text pages / body.
        if let Some(item) = self.sup.research_sel.as_ref()
            .and_then(|id| p.research_item(id)) {
            panel = panel.child(self.research_preview(t, cx, &item));
        }
        let unresolved = p.unresolved_research_refs();
        if !unresolved.is_empty() {
            panel = panel.child(sup_muted(t, format!(
                "未解析的 @research 引用 {} 处：{}",
                unresolved.len(),
                unresolved.iter().take(5)
                    .map(|(s, r)| format!("{s}→{r}")).collect::<Vec<_>>().join("；"))));
        }
        panel = panel
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.sup.res_title)))
                .child(div().flex_1().child(Input::new(&self.sup.res_tags)))
                .child(div().flex_1().child(Input::new(&self.sup.res_summary))))
            .child(Textarea::new(&self.sup.res_body).h(px(90.0)))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "res-save-note", "保存为 Research 笔记", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let title = this.sup.res_title.read(cx).value().to_string();
                        let body = this.sup.res_body.read(cx).value().to_string();
                        let tags = this.sup.res_tags.read(cx).value().to_string();
                        let summary = this.sup.res_summary.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            let mut item = this.sup.research_sel.as_ref()
                                .and_then(|id| p.research_item(id))
                                .unwrap_or_default();
                            if item.kind.is_empty() { item.kind = "note".into(); }
                            item.title = title; item.body = body;
                            item.tags = tags; item.summary = summary;
                            this.sup.msg = match p.save_research_item(&mut item) {
                                Ok(()) => { this.sup.research_sel = Some(item.id.clone());
                                            "Research 已保存".into() }
                                Err(e) => format!("保存失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "res-link-entity", "关联当前人物/设定/场景", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut links = Vec::new();
                        if let Some(id) = &this.sel_character { links.push(format!("character:{id}")); }
                        if let Some(id) = &this.sel_world { links.push(format!("world:{id}")); }
                        if let Some(id) = &this.sel_scene { links.push(format!("scene:{id}")); }
                        if let (Some(rid), Some(p)) =
                            (this.sup.research_sel.clone(), this.project.as_mut()) {
                            if let Some(mut item) = p.research_item(&rid) {
                                for l in links {
                                    if !item.links.contains(&l) { item.links.push(l); }
                                }
                                this.sup.msg = match p.save_research_item(&mut item) {
                                    Ok(()) => format!("已关联：{}", item.links.join("、")),
                                    Err(e) => format!("关联失败: {e}"),
                                };
                            }
                        } else {
                            this.sup.msg = "请先选中 Research 条目".into();
                        }
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.sup.res_path)))
                .child(btn(t, "res-import", "导入文件（图片/PDF/MD）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let path = this.sup.res_path.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.import_research_file(
                                std::path::Path::new(path.trim())) {
                                Ok(item) => { this.sup.research_sel = Some(item.id.clone());
                                    format!("已导入 [{}]《{}》（原文件未修改）", item.kind, item.title) }
                                Err(e) => format!("导入失败: {e}"),
                            };
                        }
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.sup.res_url)))
                .child(btn(t, "res-save-link", "保存链接", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let url = this.sup.res_url.read(cx).value().to_string();
                        let title = this.sup.res_title.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.add_research_link(&title, url.trim()) {
                                Ok(i) => format!("链接已保存：《{}》", i.title),
                                Err(e) => format!("保存失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "res-fetch", "抓取网页快照", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let url = this.sup.res_url.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.fetch_web_snapshot(url.trim()) {
                                Ok(i) => format!("快照已保存：《{}》（HTML+Markdown+来源 URL）", i.title),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    }))));
        // Scrapbook (cross-project).
        let scrap = store::scrapbook_items(&self.root);
        panel = panel.child(section_title(t,
            "Scrapbook 跨项目收藏（存数据根目录，删项目不影响）"));
        for item in &scrap {
            let id = item.id.clone();
            let id2 = item.id.clone();
            panel = panel.child(div().flex().items_center().gap(px(space::S2))
                .child(sup_text(t, format!("[{}] {}", item.kind, item.title)))
                .child(btn(t, SharedString::from(format!("scrap-use-{id}")),
                    "加入本项目 Research", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let root = this.root.clone();
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.research_from_scrapbook(&root, &id) {
                                Ok(i) => format!("已加入 Research：《{}》", i.title),
                                Err(e) => format!("失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("scrap-del-{id2}")), "删除", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sup.msg = match store::scrapbook_delete(&this.root, &id2) {
                            Ok(()) => "Scrapbook 条目已删除".into(),
                            Err(e) => format!("删除失败: {e}"),
                        };
                        cx.notify();
                    }))));
        }
        panel.child(div().flex().gap(px(space::S2))
            .child(div().flex_1().child(Input::new(&self.sup.scrap_title)))
            .child(div().flex_1().child(Input::new(&self.sup.scrap_body)))
            .child(btn(t, "scrap-add", "存入 Scrapbook", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    let item = ScrapItem {
                        kind: "fragment".into(),
                        title: this.sup.scrap_title.read(cx).value().to_string(),
                        body: this.sup.scrap_body.read(cx).value().to_string(),
                        ..Default::default()
                    };
                    this.sup.msg = match store::scrapbook_add(&this.root, item) {
                        Ok(i) => format!("已存入 Scrapbook：《{}》", i.title),
                        Err(e) => format!("保存失败: {e}"),
                    };
                    cx.notify();
                }))))
            .child(self.sup_msg(t))
    }

    fn research_preview(&self, t: &Tokens, cx: &mut Context<Self>,
                        item: &ResearchItem) -> Div {
        let mut card_div = card(t)
            .child(section_title(t, &format!("预览 [{}] {}", item.kind, item.title)));
        if !item.url.is_empty() {
            card_div = card_div.child(sup_muted(t, format!("来源 URL：{}", item.url)));
        }
        if !item.links.is_empty() {
            card_div = card_div.child(sup_muted(t,
                format!("关联：{}", item.links.join("、"))));
        }
        match item.kind.as_str() {
            "image" => {
                if let Some(p) = &self.project {
                    let path = p.dir.join(&item.path);
                    card_div = card_div.child(
                        img(path).max_w(px(520.0)).max_h(px(360.0)));
                }
            }
            "pdf" => {
                let pages = self.project.as_ref()
                    .map(|p| p.research_pdf_pages(&item.id)).unwrap_or_default();
                let total = pages.len().max(1) as i64;
                let page = self.sup.research_page.clamp(1, total);
                let text = pages.get((page - 1) as usize).cloned().unwrap_or_default();
                let item_id = item.id.clone();
                let item_id2 = item.id.clone();
                card_div = card_div
                    .child(sup_muted(t,
                        "PDF 文本页视图（纯 Rust 文本提取，不渲染版式/图片；原 PDF 未修改）".into()))
                    .child(div().flex().items_center().gap(px(space::S2))
                        .child(btn(t, "pdf-prev", "‹ 上一页", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sup.research_page =
                                    (this.sup.research_page - 1).max(1);
                                cx.notify();
                            })))
                        .child(sup_text(t, format!("第 {page} / {total} 页")))
                        .child(btn(t, "pdf-next", "下一页 ›", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sup.research_page =
                                    (this.sup.research_page + 1).min(total);
                                cx.notify();
                            })))
                        .child(div().w(px(90.0)).child(Input::new(&self.sup.pdf_page_input)))
                        .child(btn(t, "pdf-jump", "跳页", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let text = this.sup.pdf_page_input.read(cx)
                                    .value().to_string();
                                if let Ok(page) = text.trim().parse::<i64>() {
                                    this.sup.research_page = page.clamp(1, total);
                                } else {
                                    this.sup.msg = "页码须为数字".into();
                                }
                                cx.notify();
                            })))
                        .child(btn(t, "pdf-bookmark", "加书签", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let page = this.sup.research_page;
                                if let Some(p) = this.project.as_mut() {
                                    this.sup.msg = match p.add_research_bookmark(
                                        &item_id, page, "") {
                                        Ok(_) => format!("已加书签：第 {page} 页"),
                                        Err(e) => format!("书签失败: {e}"),
                                    };
                                }
                                cx.notify();
                            })))
                        .child(btn(t, "pdf-excerpt", "本页摘录为 Markdown 笔记", true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let page = this.sup.research_page;
                                if let Some(p) = this.project.as_mut() {
                                    let text = p.research_pdf_pages(&item_id2)
                                        .get((page - 1) as usize).cloned()
                                        .unwrap_or_default();
                                    this.sup.msg = match p.research_excerpt_to_note(
                                        &item_id2, page, &text) {
                                        Ok(i) => format!("摘录已保存：《{}》（保留页码）", i.title),
                                        Err(e) => format!("摘录失败: {e}"),
                                    };
                                }
                                cx.notify();
                            }))))
                    .child(sup_text(t, text.chars().take(2400).collect()));
                if let Some(p) = &self.project {
                    for bm in p.research_bookmarks(&item.id) {
                        let bm_page = bm.page;
                        let bm_id = bm.id.clone();
                        card_div = card_div.child(div().flex().gap(px(space::S2))
                            .child(btn(t, SharedString::from(format!("bm-go-{bm_id}")),
                                format!("书签 第 {} 页 {}", bm.page, bm.label), false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.sup.research_page = bm_page;
                                    cx.notify();
                                })))
                            .child(btn(t, SharedString::from(format!("bm-del-{bm_id}")),
                                "删书签", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        let _ = p.delete_research_bookmark(&bm_id);
                                    }
                                    cx.notify();
                                }))));
                    }
                }
            }
            _ => {
                card_div = card_div.child(sup_text(t,
                    item.body.chars().take(2400).collect()));
            }
        }
        card_div
    }
}

impl NovelStudio {
    pub(crate) fn jump_to_scene(&mut self, scene_id: &str,
                                window: &mut Window, cx: &mut Context<Self>) {
        let found = self.project.as_ref().and_then(|p| {
            p.all_scenes().into_iter().find(|sc| sc.id == scene_id)
                .map(|sc| (sc.chapter_id, sc.id, sc.title))
        });
        if let Some((chapter_id, id, title)) = found {
            self.module = Module::Manuscript;
            self.open_scene(chapter_id, id, title, window, cx);
        }
    }

    // ---------- v2.2.0 material canvas (Knowledge) ----------
    pub(crate) fn material_canvas_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "素材积累画布（卡片 · 标签数据库 · 高亮成卡 · 双向链接）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        let cards = p.material_cards();
        if cards.is_empty() {
            return panel.child(sup_muted(t,
                "还没有素材卡：在下方 Research 区新建笔记、导入图片/PDF 或剪藏网页，就会成为画布上的卡片。".into()))
                .child(self.sup_msg(t));
        }
        // Tag database + kind filter + search.
        let mut tag_row = div().flex().gap(px(space::S2)).flex_wrap()
            .child(sup_muted(t, "标签数据库：".into()))
            .child(btn(t, "mat-tag-all", "全部", self.sup.mat_tag.is_none())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.mat_tag = None; cx.notify();
                })));
        for (tag, count) in crate::canvas::tag_database(&cards) {
            let active = self.sup.mat_tag.as_deref() == Some(tag.as_str());
            let tag2 = tag.clone();
            let (ctx_id, ctx_title) = (tag.clone(), format!("#{tag}"));
            tag_row = tag_row.child(btn(t,
                SharedString::from(format!("mat-tag-{tag}")),
                format!("#{tag} · {count}"), active)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sup.mat_tag = Some(tag2.clone()); cx.notify();
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_context_menu(ObjectKind::Tag, MenuTarget {
                        id: ctx_id.clone(), chapter_id: String::new(),
                        title: ctx_title.clone(), lang: "zh".into(),
                    }, event.position, window, cx);
                })));
        }
        panel = panel.child(tag_row);
        let mut kind_row = div().flex().gap(px(space::S2)).flex_wrap()
            .child(div().flex_1().child(Input::new(&self.sup.mat_query)))
            .child(btn(t, "mat-kind-all", "全部类型", self.sup.mat_kind.is_none())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.mat_kind = None; cx.notify();
                })));
        for (kind, label) in store::RESEARCH_KINDS {
            let active = self.sup.mat_kind.as_deref() == Some(kind);
            kind_row = kind_row.child(btn(t,
                SharedString::from(format!("mat-kind-{kind}")), label, active)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sup.mat_kind = Some(kind.to_string()); cx.notify();
                })));
        }
        panel = panel.child(kind_row);
        let query = self.sup.mat_query.read(cx).value().to_string();
        let visible: Vec<crate::canvas::MaterialCard> = crate::canvas::filter_cards(
            &cards, self.sup.mat_tag.as_deref(), self.sup.mat_kind.as_deref(), &query)
            .into_iter().cloned().collect();
        // Positions: layout.json saved (per project) + session overrides.
        let project_key = format!("research:{}", p.dir.display());
        let mut saved = store::LayoutConfig::load(&self.root)
            .graph_positions.get(&project_key).cloned().unwrap_or_default();
        if self.sup.mat_project_key == project_key {
            for (id, pos) in &self.sup.mat_positions {
                saved.insert(id.clone(), *pos);
            }
        }
        let positions: std::collections::HashMap<String, (f32, f32)> =
            crate::canvas::resolve_positions(&visible, &saved)
                .into_iter().map(|(id, x, y)| (id, (x, y))).collect();
        let vp = self.sup.mat_viewport;
        panel = panel.child(div().flex().items_center().gap(px(space::S2))
            .child(btn(t, "mat-zoom-out", "－", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.mat_viewport.zoom_by(0.85); cx.notify();
                })))
            .child(sup_muted(t, format!("{}% · {} 张卡", vp.zoom_percent(), visible.len())))
            .child(btn(t, "mat-zoom-in", "＋", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.mat_viewport.zoom_by(1.18); cx.notify();
                })))
            .child(btn(t, "mat-fit", "适应窗口", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.mat_viewport.reset(); cx.notify();
                })))
            .child(sup_muted(t, "拖卡片移动（位置自动保存）· 拖空白平移 · 滚轮缩放".into())));
        let mut canvas = div().id("material-canvas").relative().h(px(460.0))
            .overflow_hidden().rounded(px(radius::MD)).bg(t.bg_app).cursor_grab()
            .on_mouse_down(MouseButton::Right, cx.listener(
                |this, event: &MouseDownEvent, window, cx| {
                    this.open_context_menu(ObjectKind::CanvasBlank, MenuTarget {
                        title: "素材画布".into(), lang: "zh".into(),
                        ..Default::default()
                    }, event.position, window, cx);
                }))
            .on_mouse_down(MouseButton::Left, cx.listener(
                |this, event: &MouseDownEvent, _, cx| {
                    this.sup.mat_pan_last = Some((
                        event.position.x.as_f32(), event.position.y.as_f32()));
                    cx.notify();
                }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
                if dy.abs() > 0.01 {
                    this.sup.mat_viewport.zoom_by((dy * 0.002).exp().clamp(0.8, 1.25));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let (x, y) = (event.position.x.as_f32(), event.position.y.as_f32());
                if let Some((id, sx, sy, ox, oy)) = this.sup.mat_drag.clone() {
                    let (dx, dy) = this.sup.mat_viewport
                        .screen_delta_to_world(x - sx, y - sy);
                    this.sup.mat_positions.insert(id,
                        [(ox + dx).max(0.0), (oy + dy).max(0.0)]);
                    cx.notify();
                } else if let Some((lx, ly)) = this.sup.mat_pan_last {
                    this.sup.mat_viewport.pan_by(x - lx, y - ly);
                    this.sup.mat_pan_last = Some((x, y));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.sup.mat_drag.take().is_some() {
                    this.persist_layout();
                }
                this.sup.mat_pan_last = None;
                cx.notify();
            }));
        // Link labels for jump buttons.
        let char_names: std::collections::HashMap<String, String> = p.characters()
            .into_iter().map(|c| (c.id, c.name)).collect();
        let world_names: std::collections::HashMap<String, String> = p.world_entries()
            .into_iter().map(|w| (w.id, w.title)).collect();
        let scene_names: std::collections::HashMap<String, String> = p.all_scenes()
            .into_iter().map(|s| (s.id, s.title)).collect();
        for card_item in &visible {
            let id = card_item.id.clone();
            let (wx, wy) = positions.get(&id).copied().unwrap_or((24.0, 24.0));
            let (sx, sy) = vp.world_to_screen(wx, wy);
            let selected = self.sup.research_sel.as_deref() == Some(id.as_str());
            let mut card_div = div()
                .id(SharedString::from(format!("mat-card-{id}")))
                .absolute().left(px(sx)).top(px(sy))
                .w(px(228.0 * vp.zoom)).p(px(space::S2))
                .rounded(px(radius::MD))
                .bg(if selected { t.bg_hover } else { t.bg_card })
                .border_1()
                .border_color(if selected { t.accent } else { t.border })
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener({
                    let id = id.clone();
                    let key = project_key.clone();
                    move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.sup.mat_pan_last = None;
                        this.sup.research_sel = Some(id.clone());
                        this.sup.research_page = 1;
                        if this.sup.mat_project_key != key {
                            this.sup.mat_project_key = key.clone();
                            this.sup.mat_positions.clear();
                        }
                        this.sup.mat_drag = Some((id.clone(),
                            event.position.x.as_f32(),
                            event.position.y.as_f32(), wx, wy));
                        cx.notify();
                    }
                }))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary)
                    .child(format!("[{}] {}", crate::canvas::kind_label(&card_item.kind),
                                   card_item.title)))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary)
                    .child(card_item.excerpt.clone()))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(format!("{}{}", card_item.tags.iter()
                        .map(|x| format!("#{x}")).collect::<Vec<_>>().join(" "),
                        if card_item.compile_include { " · 已加入编译" } else { "" })))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(card_item.source.chars().take(48).collect::<String>()))
                .child(btn(t, SharedString::from(format!("mat-ai-{id}")),
                    "AI 素材摘要", false)
                    .on_mouse_down(MouseButton::Left, cx.listener({
                        let id = id.clone();
                        move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.sup.mat_drag = None;
                            this.sup.mat_pan_last = None;
                            this.open_struct_ai(
                                ai::StructAction::MaterialSummary, "material", &id, cx);
                        }
                    })));
            for link in &card_item.links {
                let (label, kind, target) = if let Some(tid) = link.strip_prefix("character:") {
                    (format!("人物·{}", char_names.get(tid).cloned()
                        .unwrap_or_else(|| tid.to_string())), "character", tid.to_string())
                } else if let Some(tid) = link.strip_prefix("world:") {
                    (format!("设定·{}", world_names.get(tid).cloned()
                        .unwrap_or_else(|| tid.to_string())), "world", tid.to_string())
                } else if let Some(tid) = link.strip_prefix("scene:") {
                    (format!("场景·{}", scene_names.get(tid).cloned()
                        .unwrap_or_else(|| tid.to_string())), "scene", tid.to_string())
                } else { continue };
                card_div = card_div.child(btn(t,
                    SharedString::from(format!("mat-link-{id}-{link}")), label, false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        match kind {
                            "character" => {
                                this.module = Module::Characters;
                                this.open_character(target.clone(), window, cx);
                            }
                            "world" => {
                                this.module = Module::World;
                                this.open_world(target.clone(), window, cx);
                            }
                            _ => {
                                this.module = Module::Manuscript;
                                this.jump_to_scene(&target, window, cx);
                            }
                        }
                        cx.notify();
                    })));
            }
            canvas = canvas.child(card_div);
        }
        panel = panel.child(canvas);
        // Selected card actions: highlight-to-card + link toggles.
        if let Some(sel) = self.sup.research_sel.clone() {
            if let Some(item) = p.research_item(&sel) {
                panel = panel.child(section_title(t,
                    &format!("选中卡片《{}》：高亮成卡 / 双向链接", item.title)));
                let sel_hl = sel.clone();
                panel = panel.child(div().flex().gap(px(space::S2))
                    .child(div().flex_1().child(Input::new(&self.sup.highlight_text)))
                    .child(btn(t, "mat-highlight", "高亮成卡（带出处）", true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let text = this.sup.highlight_text.read(cx)
                                .value().to_string();
                            let page = this.project.as_ref()
                                .and_then(|p| p.research_item(&sel_hl))
                                .filter(|i| i.kind == "pdf")
                                .map(|_| this.sup.research_page);
                            if let Some(p) = this.project.as_mut() {
                                this.sup.msg = match p.highlight_to_card(&sel_hl, page, &text) {
                                    Ok(i) => format!("高亮已成卡：《{}》", i.title),
                                    Err(e) => format!("成卡失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))));
                let mut link_row = div().flex().gap(px(space::S2)).flex_wrap()
                    .child(sup_muted(t, "关联开关（再点取消）：".into()));
                let mut targets: Vec<(String, String)> = Vec::new();
                if let Some(cid) = &self.sel_character {
                    targets.push((format!("character:{cid}"), "当前人物".into()));
                }
                if let Some(wid) = &self.sel_world {
                    targets.push((format!("world:{wid}"), "当前设定".into()));
                }
                if let Some(sid) = &self.sel_scene {
                    targets.push((format!("scene:{sid}"), "当前场景".into()));
                }
                if targets.is_empty() {
                    link_row = link_row.child(sup_muted(t,
                        "先在人物/世界/手稿页选中一个对象，再回来关联".into()));
                }
                for (link, label) in targets {
                    let active = item.links.contains(&link);
                    let sel2 = sel.clone();
                    link_row = link_row.child(btn(t,
                        SharedString::from(format!("mat-toggle-{link}")),
                        format!("{}{label}", if active { "✓ " } else { "" }), active)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.sup.msg = match p.toggle_research_link(&sel2, &link) {
                                    Ok(links) => format!("卡片关联：{}", links.join("、")),
                                    Err(e) => format!("关联失败: {e}"),
                                };
                            }
                            cx.notify();
                        })));
                }
                panel = panel.child(link_row);
            }
        }
        panel.child(self.sup_msg(t))
    }

    // ---------- v4.1.0 project canvas + desk inbox (Dashboard) ----------
    pub(crate) fn open_project_node(&mut self, kind: &str, id: &str,
                                    window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            "scene" => { self.module = Module::Manuscript;
                         self.jump_to_scene(id, window, cx); }
            "character" => { self.module = Module::Characters;
                             self.open_character(id.to_string(), window, cx); }
            "world" => { self.module = Module::World;
                         self.open_world(id.to_string(), window, cx); }
            "beat" => { self.module = Module::Plot;
                        self.sup.beat_sel = Some(id.to_string()); }
            "event" => { self.module = Module::Timeline; }
            _ => { self.module = Module::Knowledge;
                   self.sup.research_sel = Some(id.to_string()); }
        }
        self.sup.proj_preview = false;
        cx.notify();
    }

    pub(crate) fn project_canvas_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "项目画布（一张图管全书 · 拖卡移动 · 空格预览 · 打开跳转）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        let nodes = p.project_nodes();
        if nodes.is_empty() {
            return panel.child(sup_muted(t,
                "画布还空着：新建场景、人物或设定后，这里会把全书摆成一张图。".into()));
        }
        let mut kind_row = div().flex().gap(px(space::S2)).flex_wrap()
            .child(div().flex_1().child(Input::new(&self.sup.proj_query)))
            .child(btn(t, "proj-kind-all", "全部", self.sup.proj_kind.is_none())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.proj_kind = None; cx.notify();
                })));
        for (kind, label) in crate::canvas::PROJECT_NODE_KINDS {
            let active = self.sup.proj_kind.as_deref() == Some(kind);
            kind_row = kind_row.child(btn(t,
                SharedString::from(format!("proj-kind-{kind}")), label, active)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sup.proj_kind = Some(kind.to_string()); cx.notify();
                })));
        }
        panel = panel.child(kind_row);
        let query = self.sup.proj_query.read(cx).value().to_string();
        let visible: Vec<crate::canvas::ProjectNode> =
            crate::canvas::filter_project_nodes(
                &nodes, self.sup.proj_kind.as_deref(), &query)
                .into_iter().cloned().collect();
        let project_key = format!("project:{}", p.dir.display());
        let mut saved = store::LayoutConfig::load(&self.root)
            .graph_positions.get(&project_key).cloned().unwrap_or_default();
        if self.sup.proj_project_key == project_key {
            for (id, pos) in &self.sup.proj_positions {
                saved.insert(id.clone(), *pos);
            }
        }
        let positions: std::collections::HashMap<String, (f32, f32)> =
            crate::canvas::project_node_positions(&visible, &saved)
                .into_iter().map(|(id, x, y)| (id, (x, y))).collect();
        let vp = self.sup.proj_viewport;
        panel = panel.child(div().flex().items_center().gap(px(space::S2))
            .child(btn(t, "proj-zoom-out", "－", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.proj_viewport.zoom_by(0.85); cx.notify();
                })))
            .child(sup_muted(t, format!("{}% · {} 个节点",
                vp.zoom_percent(), visible.len())))
            .child(btn(t, "proj-zoom-in", "＋", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.proj_viewport.zoom_by(1.18); cx.notify();
                })))
            .child(btn(t, "proj-fit", "适应窗口", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.proj_viewport.reset(); cx.notify();
                })))
            .child(sup_muted(t,
                "拖卡片移动（位置存 layout）· 拖空白平移 · 滚轮缩放 · 选中后空格预览".into())));
        let mut canvas = div().id("project-canvas").relative().h(px(460.0))
            .overflow_hidden().rounded(px(radius::MD)).bg(t.bg_app).cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(
                |this, event: &MouseDownEvent, _, cx| {
                    this.sup.proj_pan_last = Some((
                        event.position.x.as_f32(), event.position.y.as_f32()));
                    cx.notify();
                }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
                if dy.abs() > 0.01 {
                    this.sup.proj_viewport.zoom_by((dy * 0.002).exp().clamp(0.8, 1.25));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let (x, y) = (event.position.x.as_f32(), event.position.y.as_f32());
                if let Some((id, sx, sy, ox, oy)) = this.sup.proj_drag.clone() {
                    let (dx, dy) = this.sup.proj_viewport
                        .screen_delta_to_world(x - sx, y - sy);
                    this.sup.proj_positions.insert(id,
                        [(ox + dx).max(0.0), (oy + dy).max(0.0)]);
                    cx.notify();
                } else if let Some((lx, ly)) = this.sup.proj_pan_last {
                    this.sup.proj_viewport.pan_by(x - lx, y - ly);
                    this.sup.proj_pan_last = Some((x, y));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.sup.proj_drag.take().is_some() {
                    this.persist_layout();
                }
                this.sup.proj_pan_last = None;
                cx.notify();
            }));
        for node in &visible {
            let key = node.key.clone();
            let (wx, wy) = positions.get(&key).copied().unwrap_or((24.0, 24.0));
            let (sx, sy) = vp.world_to_screen(wx, wy);
            let selected = self.sup.proj_sel.as_deref() == Some(key.as_str());
            let (kind, id) = (node.kind.clone(), node.id.clone());
            let card_div = div()
                .id(SharedString::from(format!("proj-node-{key}")))
                .absolute().left(px(sx)).top(px(sy))
                .w(px(228.0 * vp.zoom)).p(px(space::S2))
                .rounded(px(radius::MD))
                .bg(if selected { t.bg_hover } else { t.bg_card })
                .border_1()
                .border_color(if selected { t.accent } else { t.border })
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener({
                    let key = key.clone();
                    let pkey = project_key.clone();
                    move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.sup.proj_pan_last = None;
                        this.sup.proj_sel = Some(key.clone());
                        if this.sup.proj_project_key != pkey {
                            this.sup.proj_project_key = pkey.clone();
                            this.sup.proj_positions.clear();
                        }
                        this.sup.proj_drag = Some((key.clone(),
                            event.position.x.as_f32(),
                            event.position.y.as_f32(), wx, wy));
                        cx.notify();
                    }
                }))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary)
                    .child(format!("[{}] {}",
                        crate::canvas::project_kind_label(&node.kind), node.title)))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary).child(node.excerpt.clone()))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted).child(node.refs.clone()))
                .child(btn(t, SharedString::from(format!("proj-open-{key}")),
                    "打开 →", false)
                    .on_mouse_down(MouseButton::Left, cx.listener(
                        move |this, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.sup.proj_drag = None;
                            this.sup.proj_pan_last = None;
                            this.open_project_node(&kind, &id, window, cx);
                        })));
            canvas = canvas.child(card_div);
        }
        panel = panel.child(canvas);
        if self.sup.proj_preview {
            if let Some(node) = self.sup.proj_sel.as_ref()
                .and_then(|k| nodes.iter().find(|n| &n.key == k)) {
                let (kind, id) = (node.kind.clone(), node.id.clone());
                panel = panel.child(card(t)
                    .child(section_title(t, &format!("空格预览 · [{}] {}",
                        crate::canvas::project_kind_label(&node.kind), node.title)))
                    .child(sup_text(t, if node.excerpt.is_empty() {
                        "（暂无摘要）".to_string() } else { node.excerpt.clone() }))
                    .child(sup_muted(t, node.refs.clone()))
                    .child(div().flex().gap(px(space::S2))
                        .child(btn(t, "proj-preview-open", "打开 →", true)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_project_node(&kind, &id, window, cx);
                            })))
                        .child(btn(t, "proj-preview-close", "关闭（空格/Esc）", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sup.proj_preview = false; cx.notify();
                            })))));
            }
        }
        panel.child(self.sup_msg(t))
    }

    pub(crate) fn inbox_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "案头收件（先收进来，再归位 · 确认才落数据）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        panel = panel
            .child(Input::new(&self.sup.inbox_title))
            .child(Textarea::new(&self.sup.inbox_body).h(px(90.0)))
            .child(btn(t, "inbox-capture", "收进案头", true)
                .on_click(cx.listener(|this, _, window, cx| {
                    let title = this.sup.inbox_title.read(cx).value().to_string();
                    let body = this.sup.inbox_body.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        this.sup.msg = match p.inbox_capture(&title, &body) {
                            Ok(i) => format!("已收进案头：《{}》，下方选归位。", i.title),
                            Err(e) => format!("收件失败: {e}"),
                        };
                    }
                    this.sup.inbox_title.update(cx, |s, cx| s.set_value("", window, cx));
                    this.sup.inbox_body.update(cx, |s, cx| s.set_value("", window, cx));
                    cx.notify();
                })));
        let items = p.inbox_items();
        if items.is_empty() {
            panel = panel.child(sup_muted(t,
                "案头是空的：把灵感粘贴到上面收进来，之后再决定它归到哪。".into()));
        }
        for item in &items {
            let suggested = crate::canvas::suggest_inbox_target(&item.title, &item.body);
            let mut row = div().flex().flex_col().gap(px(space::S1))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary).child(item.title.clone()))
                .child(sup_muted(t, crate::canvas::card_excerpt("", &item.body, 120)))
                .child(sup_muted(t, format!("规则建议归位：{}（本地关键词，非 AI，你点选为准）",
                    crate::canvas::inbox_target_label(suggested))));
            let mut actions = div().flex().gap(px(space::S2)).flex_wrap();
            for target in ["character", "world", "scene", "beat", "material"] {
                let (iid, tgt) = (item.id.clone(), target);
                actions = actions.child(btn(t,
                    SharedString::from(format!("inbox-file-{}-{target}", item.id)),
                    format!("{}{}", if target == suggested { "★ " } else { "" },
                        crate::canvas::inbox_target_label(target)),
                    target == suggested)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.inbox_file(&iid, tgt) {
                                Ok(m) => m,
                                Err(e) => format!("归位失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
            }
            let iid = item.id.clone();
            actions = actions.child(btn(t,
                SharedString::from(format!("inbox-drop-{}", item.id)),
                "丢弃（进回收站）", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.sup.msg = match p.delete_research_item(&iid) {
                            Ok(()) => "已丢弃，可在回收站恢复。".into(),
                            Err(e) => format!("丢弃失败: {e}"),
                        };
                    }
                    cx.notify();
                })));
            row = row.child(actions);
            panel = panel.child(row);
        }
        panel.child(self.sup_msg(t))
    }

    // ---------- v2.2.0 journey review (Dashboard, read-only) ----------
    pub(crate) fn journey_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "路径回顾（章节场景 / 快照 / 里程碑 / 字数历程 · 只读）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        let events = p.journey_events();
        if events.is_empty() {
            return panel.child(sup_muted(t,
                "还没有可回顾的路径：写下第一章、打第一个快照后，这里会铺成你的创作历程。".into()));
        }
        let vp = self.sup.journey_viewport;
        panel = panel.child(div().flex().items_center().gap(px(space::S2))
            .child(btn(t, "journey-zoom-out", "－", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.journey_viewport.zoom_by(0.85); cx.notify();
                })))
            .child(sup_muted(t, format!("{}% · {} 个事件", vp.zoom_percent(), events.len())))
            .child(btn(t, "journey-zoom-in", "＋", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.journey_viewport.zoom_by(1.18); cx.notify();
                })))
            .child(btn(t, "journey-fit", "适应窗口", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.journey_viewport.reset(); cx.notify();
                })))
            .child(sup_muted(t, "拖空白平移 · 滚轮缩放 · 点场景/快照跳转".into())));
        let layout = crate::canvas::layout_journey(&events, 1400.0);
        let mut canvas = div().id("journey-canvas").relative().h(px(430.0))
            .overflow_hidden().rounded(px(radius::MD)).bg(t.bg_app).cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(
                |this, event: &MouseDownEvent, _, cx| {
                    this.sup.journey_pan_last = Some((
                        event.position.x.as_f32(), event.position.y.as_f32()));
                    cx.notify();
                }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
                if dy.abs() > 0.01 {
                    this.sup.journey_viewport.zoom_by((dy * 0.002).exp().clamp(0.8, 1.25));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((lx, ly)) = this.sup.journey_pan_last {
                    let (x, y) = (event.position.x.as_f32(), event.position.y.as_f32());
                    this.sup.journey_viewport.pan_by(x - lx, y - ly);
                    this.sup.journey_pan_last = Some((x, y));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.sup.journey_pan_last = None;
                cx.notify();
            }));
        for lane in [crate::canvas::JourneyLane::Structure,
                     crate::canvas::JourneyLane::Snapshot,
                     crate::canvas::JourneyLane::Milestone,
                     crate::canvas::JourneyLane::Words] {
            let (_, ly) = vp.world_to_screen(0.0, 16.0 + lane.row() as f32 * 104.0);
            canvas = canvas.child(div().absolute().left(px(8.0)).top(px(ly))
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted).child(lane.label()));
        }
        for (i, ev) in events.iter().enumerate() {
            let wx = layout.get(i).map(|(_, x)| *x).unwrap_or(24.0);
            let wy = 16.0 + ev.lane.row() as f32 * 104.0;
            let (sx, sy) = vp.world_to_screen(wx, wy);
            let target_kind = ev.target_kind.clone();
            let target_id = ev.target_id.clone();
            canvas = canvas.child(
                div().id(SharedString::from(format!("journey-ev-{i}")))
                    .absolute().left(px(sx)).top(px(sy))
                    .w(px(190.0 * vp.zoom)).p(px(space::S2))
                    .rounded(px(radius::MD)).bg(t.bg_card).border_1()
                    .border_color(t.border).cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.sup.journey_pan_last = None;
                            match target_kind.as_str() {
                                "scene" => {
                                    this.module = Module::Manuscript;
                                    this.jump_to_scene(&target_id, window, cx);
                                }
                                "snapshot" => {
                                    this.module = Module::Manuscript;
                                    this.open_section("manuscript:more-tools");
                                    this.sup.msg =
                                        "已定位到快照区（版本树中查看该快照）".into();
                                }
                                _ => {}
                            }
                            cx.notify();
                        }))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .child(format!("{} · {}", ev.lane.label(),
                                       store::format_time(ev.at))))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary).child(ev.title.clone()))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_secondary).child(ev.detail.clone())));
        }
        panel.child(canvas).child(self.sup_msg(t))
    }

    // ---------- R-09 Beat Board / Story Map (Plot) ----------
    pub(crate) fn beat_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "Beat Board 自由节拍板 / Story Map 故事地图（R-09）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        // Template picker.
        let mut tpl_row = div().flex().gap(px(space::S2)).flex_wrap()
            .child(sup_muted(t, "结构模板：".into()));
        for tpl in store::story_templates() {
            let key = tpl.key.to_string();
            tpl_row = tpl_row.child(
                btn(t, SharedString::from(format!("tpl-{key}")), tpl.label, false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.apply_story_template(&key, true) {
                                Ok((b, c)) => format!(
                                    "模板已生成：{b} 个 Beat、{c} 个幕章节（空白项目可直接分配场景）"),
                                Err(e) => format!("应用模板失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
        }
        panel = panel.child(tpl_row);
        // Story Map stats.
        for stat in p.story_map_stats() {
            panel = panel.child(sup_text(t, format!(
                "{}：Beat {}/{} 完成 · 字数 {}/{} · 场景 {}/{}",
                stat.act, stat.done_beats, stat.beats, stat.actual_words,
                stat.target_words, stat.actual_scenes, stat.target_scenes)));
        }
        // Free canvas.
        let beats = p.beats();
        let links = p.beat_links();
        let beat_title = |id: &str| beats.iter().find(|b| b.id == id)
            .map(|b| b.title.clone()).unwrap_or_else(|| id.to_string());
        let vp = self.sup.beat_viewport;
        panel = panel.child(div().flex().items_center().gap(px(space::S2))
            .child(btn(t, "beat-zoom-out", "－", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.beat_viewport.zoom_by(0.85); cx.notify();
                })))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_muted)
                .child(format!("{}%", vp.zoom_percent())))
            .child(btn(t, "beat-zoom-in", "＋", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.beat_viewport.zoom_by(1.18); cx.notify();
                })))
            .child(btn(t, "beat-fit", "适应窗口", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.beat_viewport.reset(); cx.notify();
                })))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child("拖空白平移 · 滚轮缩放（50%–200%）· 拖卡片移动")));
        let mut canvas = div()
            .id("beat-canvas")
            .relative()
            .h(px(430.0))
            .overflow_hidden()
            .rounded(px(radius::MD))
            .bg(t.bg_app)
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(
                |this, event: &MouseDownEvent, _, cx| {
                    this.sup.beat_pan_last = Some((
                        event.position.x.as_f32(), event.position.y.as_f32()));
                    cx.notify();
                }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let dy = event.delta.pixel_delta(px(20.0)).y.as_f32();
                if dy.abs() > 0.01 {
                    this.sup.beat_viewport.zoom_by((dy * 0.002).exp().clamp(0.8, 1.25));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((id, start_x, start_y, orig_x, orig_y)) =
                    this.sup.beat_drag.clone() {
                    let (dx, dy) = this.sup.beat_viewport.screen_delta_to_world(
                        event.position.x.as_f32() - start_x,
                        event.position.y.as_f32() - start_y);
                    if let Some(p) = this.project.as_mut() {
                        let _ = p.move_beat(&id,
                            (orig_x + dx as f64).max(0.0),
                            (orig_y + dy as f64).max(0.0));
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.sup.beat_drag = None;
                this.sup.beat_pan_last = None;
                cx.notify();
            }));
        for beat in &beats {
            let id = beat.id.clone();
            let (bx, by) = (beat.x, beat.y);
            let selected = self.sup.beat_sel.as_deref() == Some(beat.id.as_str());
            let scene_count = p.beat_scene_ids(&beat.id).len();
            let (sx, sy) = vp.world_to_screen(beat.x as f32, beat.y as f32);
            canvas = canvas.child(
                div()
                    .id(SharedString::from(format!("beat-card-{id}")))
                    .absolute()
                    .left(px(sx))
                    .top(px(sy))
                    .w(px(184.0 * vp.zoom))
                    .p(px(space::S2))
                    .rounded(px(radius::MD))
                    .bg(if selected { t.bg_hover } else { t.bg_card })
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border })
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.sup.beat_pan_last = None;
                            this.sup.beat_sel = Some(id.clone());
                            this.sup.beat_drag = Some((id.clone(),
                                event.position.x.as_f32(),
                                event.position.y.as_f32(), bx, by));
                            if let Some(b) = this.project.as_ref()
                                .and_then(|p| p.beats().into_iter()
                                    .find(|b| b.id == id)) {
                                this.sup.beat_title.update(cx, |s, cx|
                                    s.set_value(b.title.clone(), window, cx));
                                this.sup.beat_body.update(cx, |s, cx|
                                    s.set_value(b.body.clone(), window, cx));
                                this.sup.beat_group.update(cx, |s, cx|
                                    s.set_value(b.group_name.clone(), window, cx));
                                this.sup.beat_tags.update(cx, |s, cx|
                                    s.set_value(b.tags.clone(), window, cx));
                                this.sup.beat_act.update(cx, |s, cx|
                                    s.set_value(b.act.clone(), window, cx));
                                this.sup.beat_color.update(cx, |s, cx|
                                    s.set_value(b.color.clone(), window, cx));
                                this.sup.beat_image.update(cx, |s, cx|
                                    s.set_value(b.image_ref.clone(), window, cx));
                            }
                            cx.notify();
                        }))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary)
                        .child(format!("{}{}", beat.title,
                            if beat.color.is_empty() { String::new() }
                            else { format!(" ●{}", beat.color) })))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .child(format!("{} / {} · {} · 场景 {} · 目标 {} 字",
                            beat.act, beat.point, beat.group_name,
                            scene_count, beat.target_words)))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_secondary)
                        .child(beat.body.chars().take(60).collect::<String>())),
            );
        }
        panel = panel.child(canvas)
            .child(sup_muted(t,
                "拖动卡片移动位置（自动保存）；拖空白平移、滚轮缩放；点选卡片后在下方编辑、连 Flow Line、关联/生成场景。".into()));
        for link in &links {
            let lid = link.id.clone();
            panel = panel.child(div().flex().items_center().gap(px(space::S2))
                .child(sup_text(t, format!("Flow Line：{} ─{}→ {} {}",
                    beat_title(&link.from_beat), link.kind,
                    beat_title(&link.to_beat), link.description)))
                .child(btn(t, SharedString::from(format!("blink-del-{lid}")), "删除连线", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.delete_beat_link(&lid);
                        }
                        cx.notify();
                    }))));
        }
        // Editor.
        panel = panel
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.sup.beat_title)))
                .child(div().flex_1().child(Input::new(&self.sup.beat_act)))
                .child(div().flex_1().child(Input::new(&self.sup.beat_group))))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.sup.beat_body)))
                .child(div().flex_1().child(Input::new(&self.sup.beat_tags)))
                .child(div().w(px(130.0)).child(Input::new(&self.sup.beat_color)))
                .child(div().flex_1().child(Input::new(&self.sup.beat_image))))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "beat-save", "保存 Beat", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut beat = this.sup.beat_sel.as_ref()
                            .and_then(|id| this.project.as_ref()
                                .and_then(|p| p.beats().into_iter().find(|b| &b.id == id)))
                            .unwrap_or_default();
                        beat.title = this.sup.beat_title.read(cx).value().to_string();
                        beat.body = this.sup.beat_body.read(cx).value().to_string();
                        beat.group_name = this.sup.beat_group.read(cx).value().to_string();
                        beat.tags = this.sup.beat_tags.read(cx).value().to_string();
                        beat.act = this.sup.beat_act.read(cx).value().to_string();
                        if beat.point.is_empty() { beat.point = beat.title.clone(); }
                        beat.color = this.sup.beat_color.read(cx).value().to_string();
                        beat.image_ref = this.sup.beat_image.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.sup.msg = match p.save_beat(&mut beat) {
                                Ok(()) => { this.sup.beat_sel = Some(beat.id.clone());
                                            format!("Beat 已保存：《{}》", beat.title) }
                                Err(e) => format!("保存失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "beat-ai-check", "AI 情节逻辑检查（选中 Beat）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        match this.sup.beat_sel.clone() {
                            Some(bid) => this.open_struct_ai(
                                ai::StructAction::PlotCheck, "beat", &bid, cx),
                            None => {
                                this.sup.msg = "请先点选一张 Beat 卡".into();
                                cx.notify();
                            }
                        }
                    })))
                .child(btn(t, "beat-new", "新建 Beat", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.sup.beat_sel = None;
                        for input in [&this.sup.beat_title, &this.sup.beat_body,
                                      &this.sup.beat_group, &this.sup.beat_tags,
                                      &this.sup.beat_act, &this.sup.beat_color,
                                      &this.sup.beat_image] {
                            input.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        cx.notify();
                    })))
                .child(btn(t, "beat-link-from", "设为连线起点", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sup.beat_link_from = this.sup.beat_sel.clone();
                        this.sup.msg = "已设连线起点，再选终点 Beat 后点连线类型".into();
                        cx.notify();
                    })))
                .children(store::BEAT_LINK_KINDS.iter().map(|kind| {
                    let kind = kind.to_string();
                    let label = format!("连线·{kind}");
                    btn(t, SharedString::from(format!("beat-link-{kind}")), label, false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match (this.sup.beat_link_from.clone(),
                                   this.sup.beat_sel.clone(),
                                   this.project.as_mut()) {
                                (Some(from), Some(to), Some(p)) => {
                                    this.sup.msg = match p.add_beat_link(&from, &to, &kind, "") {
                                        Ok(_) => format!("Flow Line 已添加（{kind}，场景依赖同步）"),
                                        Err(e) => format!("连线失败: {e}"),
                                    };
                                }
                                _ => this.sup.msg =
                                    "先选起点 Beat 点「设为连线起点」，再选终点".into(),
                            }
                            cx.notify();
                        }))
                }))
                .child(btn(t, "beat-assign-scene", "关联当前场景", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        match (this.sup.beat_sel.clone(), this.sel_scene.clone(),
                               this.project.as_mut()) {
                            (Some(beat), Some(scene), Some(p)) => {
                                this.sup.msg = match p.assign_beat_scene(&beat, &scene, true) {
                                    Ok(()) => "Beat 已关联当前场景（双向）".into(),
                                    Err(e) => format!("关联失败: {e}"),
                                };
                            }
                            _ => this.sup.msg = "请先选 Beat 并在 Manuscript 选场景".into(),
                        }
                        cx.notify();
                    })))
                .child(btn(t, "beat-to-scene", "分配为新场景", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let (Some(beat), Some(p)) =
                            (this.sup.beat_sel.clone(), this.project.as_mut()) {
                            this.sup.msg = match p.beat_to_scene(&beat, "") {
                                Ok(sc) => format!("已生成场景「{}」并关联（Story Map 完成度更新）", sc.title),
                                Err(e) => format!("生成失败: {e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "beat-delete", "删除 Beat（先提示影响）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let (Some(beat), Some(p)) =
                            (this.sup.beat_sel.clone(), this.project.as_mut()) {
                            let armed = this.sup.delete_armed.as_deref()
                                == Some(beat.as_str());
                            this.sup.msg = match p.delete_beat(&beat, armed) {
                                Ok(()) => { this.sup.delete_armed = None;
                                            this.sup.beat_sel = None;
                                            "Beat 已删除（进回收站）".into() }
                                Err(e) => { this.sup.delete_armed = Some(beat);
                                            format!("{e}") }
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "beat-merge", "合并到连线起点 Beat", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        match (this.sup.beat_link_from.clone(),
                               this.sup.beat_sel.clone(), this.project.as_mut()) {
                            (Some(into), Some(from), Some(p)) if into != from => {
                                this.sup.msg = match p.merge_beats(&into, &from) {
                                    Ok(m) => m,
                                    Err(e) => format!("合并失败: {e}"),
                                };
                            }
                            _ => this.sup.msg =
                                "先把目标 Beat 设为连线起点，再选要合并掉的 Beat".into(),
                        }
                        cx.notify();
                    }))));
        panel.child(self.sup_msg(t))
    }

    // ---------- R-10 structure reorganisation (Plot) ----------
    pub(crate) fn structure_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t,
                "结构重组与变更计划预览（R-10：先预览影响，再执行，可撤销/重做）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        let chapters = p.chapters();
        let src_title = self.sup.struct_src.as_ref()
            .and_then(|id| chapters.iter().find(|c| &c.id == id))
            .map(|c| c.title.clone()).unwrap_or_else(|| "（未选）".into());
        let dst_title = self.sup.struct_dst.as_ref()
            .and_then(|id| chapters.iter().find(|c| &c.id == id))
            .map(|c| c.title.clone()).unwrap_or_else(|| "（未选）".into());
        panel = panel.child(div().flex().gap(px(space::S2)).items_center()
            .child(btn(t, "struct-cycle-src", format!("源章节：{src_title}（点按切换）"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = &this.project {
                        let chapters = p.chapters();
                        let idx = this.sup.struct_src.as_ref()
                            .and_then(|id| chapters.iter().position(|c| &c.id == id))
                            .map(|i| (i + 1) % chapters.len().max(1)).unwrap_or(0);
                        this.sup.struct_src = chapters.get(idx).map(|c| c.id.clone());
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-cycle-dst", format!("目标章节：{dst_title}（点按切换）"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = &this.project {
                        let chapters = p.chapters();
                        let idx = this.sup.struct_dst.as_ref()
                            .and_then(|id| chapters.iter().position(|c| &c.id == id))
                            .map(|i| (i + 1) % chapters.len().max(1)).unwrap_or(0);
                        this.sup.struct_dst = chapters.get(idx).map(|c| c.id.clone());
                    }
                    cx.notify();
                })))
            .child(div().flex_1().child(Input::new(&self.sup.struct_new_title))));
        // Multi-select scenes.
        panel = panel.child(sup_muted(t,
            "多选场景（点按勾选/取消），用于批量移动与拆分：".into()));
        for ch in &chapters {
            let mut row = div().flex().gap(px(space::S2)).flex_wrap()
                .child(sup_muted(t, format!("{}：", ch.title)));
            for sc in p.scenes(&ch.id) {
                let id = sc.id.clone();
                let on = self.sup.struct_scenes.contains(&sc.id);
                row = row.child(
                    btn(t, SharedString::from(format!("struct-scene-{id}")),
                        format!("{}{}", if on { "✓ " } else { "" }, sc.title), on)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(pos) = this.sup.struct_scenes.iter()
                                .position(|x| x == &id) {
                                this.sup.struct_scenes.remove(pos);
                            } else {
                                this.sup.struct_scenes.push(id.clone());
                            }
                            cx.notify();
                        })));
            }
            panel = panel.child(row);
        }
        panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap()
            .child(btn(t, "struct-preview-move", "预览批量移动", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(dst), Some(p)) =
                        (this.sup.struct_dst.clone(), &this.project) {
                        this.sup.struct_preview = p.preview_move_scenes(
                            &this.sup.struct_scenes, &dst, 0).summary();
                    } else { this.sup.struct_preview = "请先选目标章节".into(); }
                    cx.notify();
                })))
            .child(btn(t, "struct-apply-move", "执行批量移动到目标章首", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(dst), Some(p)) =
                        (this.sup.struct_dst.clone(), this.project.as_mut()) {
                        let scenes = this.sup.struct_scenes.clone();
                        this.sup.struct_preview = match p.apply_move_scenes(&scenes, &dst, 0) {
                            Ok(preview) => format!("已执行。{}", preview.summary()),
                            Err(e) => format!("执行失败: {e}"),
                        };
                        this.sup.struct_scenes.clear();
                        if this.sup.struct_preview.starts_with("已执行") {
                            this.restructured_once = true;
                            this.persist_layout();
                        }
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-move-chapter", "批量移动源章节到目标位置", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(src), Some(dst), Some(p)) = (
                        this.sup.struct_src.clone(), this.sup.struct_dst.clone(),
                        this.project.as_mut()) {
                        let target_index = p.chapters().iter()
                            .position(|c| c.id == dst).unwrap_or(0);
                        this.sup.struct_preview = match p.apply_move_chapters(
                            &[src], target_index) {
                            Ok(preview) => format!("已移动章节。{}", preview.summary()),
                            Err(e) => format!("移动失败: {e}"),
                        };
                    } else { this.sup.struct_preview = "请先选源/目标章节".into(); }
                    cx.notify();
                })))
            .child(btn(t, "struct-preview-merge", "预览合并章节", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(src), Some(dst), Some(p)) = (
                        this.sup.struct_src.clone(), this.sup.struct_dst.clone(),
                        &this.project) {
                        this.sup.struct_preview =
                            p.preview_merge_chapters(&src, &dst).summary();
                    } else { this.sup.struct_preview = "请先选源/目标章节".into(); }
                    cx.notify();
                })))
            .child(btn(t, "struct-apply-merge", "执行合并（源→目标）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(src), Some(dst), Some(p)) = (
                        this.sup.struct_src.clone(), this.sup.struct_dst.clone(),
                        this.project.as_mut()) {
                        this.sup.struct_preview = match p.merge_chapters(&src, &dst) {
                            Ok(preview) => format!("已合并。{}", preview.summary()),
                            Err(e) => format!("合并失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-preview-split", "预览拆分章节", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.sup.struct_new_title.read(cx).value().to_string();
                    if let (Some(src), Some(p)) =
                        (this.sup.struct_src.clone(), &this.project) {
                        this.sup.struct_preview = p.preview_split_chapter(
                            &src, &this.sup.struct_scenes, title.trim()).summary();
                    } else { this.sup.struct_preview = "请先选源章节并勾选场景".into(); }
                    cx.notify();
                })))
            .child(btn(t, "struct-apply-split", "执行拆分到新章", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.sup.struct_new_title.read(cx).value().to_string();
                    if let (Some(src), Some(p)) =
                        (this.sup.struct_src.clone(), this.project.as_mut()) {
                        let scenes = this.sup.struct_scenes.clone();
                        this.sup.struct_preview = match p.split_chapter(
                            &src, &scenes, title.trim()) {
                            Ok((ch, preview)) => format!(
                                "已拆分出「{}」。{}", ch.title, preview.summary()),
                            Err(e) => format!("拆分失败: {e}"),
                        };
                        this.sup.struct_scenes.clear();
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-copy-template", "复制源章节为模板", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let title = this.sup.struct_new_title.read(cx).value().to_string();
                    if let (Some(src), Some(p)) =
                        (this.sup.struct_src.clone(), this.project.as_mut()) {
                        this.sup.struct_preview = match p.copy_chapter_as_template(
                            &src, title.trim()) {
                            Ok((ch, preview)) => format!(
                                "已复制为模板章「{}」。{}", ch.title, preview.summary()),
                            Err(e) => format!("复制失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-undo", "撤销结构操作", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.sup.struct_preview = match p.undo_structure_op() {
                            Ok(m) => m, Err(e) => format!("{e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-redo", "重做", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.sup.struct_preview = match p.redo_structure_op() {
                            Ok(m) => m, Err(e) => format!("{e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "struct-post-check", "变更后检查（只报告）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = &this.project {
                        this.sup.struct_check = p.structure_post_check().join("\n");
                    }
                    cx.notify();
                }))));
        if !self.sup.struct_preview.is_empty() {
            panel = panel.child(card(t)
                .child(section_title(t, "Impact Preview 影响预览"))
                .child(sup_text(t, self.sup.struct_preview.clone())));
        }
        if !self.sup.struct_check.is_empty() {
            panel = panel.child(sup_text(t, self.sup.struct_check.clone()));
        }
        // Operation log with restore-to-before.
        for op in p.structure_ops().iter().take(8) {
            let oid = op.id.clone();
            panel = panel.child(div().flex().items_center().gap(px(space::S2))
                .child(sup_muted(t, format!("{} {}{}",
                    store::format_time(op.created_at), op.description,
                    if op.undone { "（已撤销）" } else { "" })))
                .child(btn(t, SharedString::from(format!("struct-restore-{oid}")),
                    "恢复到操作前", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.sup.struct_preview =
                                match p.restore_structure_before_op(&oid) {
                                    Ok(m) => m, Err(e) => format!("恢复失败: {e}"),
                                };
                        }
                        cx.notify();
                    }))));
        }
        panel.child(self.sup_msg(t))
    }
}

impl NovelStudio {
    // ---------- R-24 entity / graph enhancement ----------
    pub(crate) fn entity_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "实体增强与图谱（R-24）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        // Character ext editor (first 7 inputs) / world ext (last 6).
        panel = panel.child(sup_muted(t, format!(
            "当前人物：{} · 当前设定：{}（在左侧列表点选后编辑扩展字段）",
            self.sel_character.as_ref()
                .and_then(|id| p.characters().into_iter().find(|c| &c.id == id))
                .map(|c| c.name).unwrap_or_else(|| "未选".into()),
            self.sel_world.as_ref()
                .and_then(|id| p.world_entries().into_iter().find(|e| &e.id == id))
                .map(|e| e.title).unwrap_or_else(|| "未选".into()))));
        let mut ext_grid = div().flex().flex_col().gap(px(space::S2));
        for row in self.sup.ext_inputs.chunks(3) {
            let mut r = div().flex().gap(px(space::S2));
            for input in row {
                r = r.child(div().flex_1().child(Input::new(input)));
            }
            ext_grid = ext_grid.child(r);
        }
        panel = panel.child(ext_grid)
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "ext-load", "载入当前实体扩展字段", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(p) = &this.project {
                            let mut values: Vec<String> = vec![String::new(); 13];
                            if let Some(id) = &this.sel_character {
                                let e = p.character_ext(id);
                                values[0] = e.catchphrase; values[1] = e.speech_style;
                                values[2] = e.motivation; values[3] = e.fear;
                                values[4] = e.arc_stage; values[5] = e.faction;
                                values[6] = e.family;
                            }
                            if let Some(id) = &this.sel_world {
                                let e = p.world_ext(id);
                                values[7] = e.parent_id; values[8] = e.aliases;
                                values[9] = e.image_path; values[10] = e.valid_from;
                                values[11] = e.valid_to; values[12] = e.source_url;
                            }
                            for (input, value) in
                                this.sup.ext_inputs.iter().zip(values) {
                                input.update(cx, |s, cx| s.set_value(value, window, cx));
                            }
                        }
                        cx.notify();
                    })))
                .child(btn(t, "ext-save-char", "保存人物扩展", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let v: Vec<String> = this.sup.ext_inputs.iter()
                            .map(|i| i.read(cx).value().to_string()).collect();
                        if let (Some(id), Some(p)) =
                            (this.sel_character.clone(), this.project.as_mut()) {
                            let ext = CharacterExt {
                                catchphrase: v[0].clone(), speech_style: v[1].clone(),
                                motivation: v[2].clone(), fear: v[3].clone(),
                                arc_stage: v[4].clone(), faction: v[5].clone(),
                                family: v[6].clone(),
                            };
                            this.sup.msg = match p.save_character_ext(&id, &ext) {
                                Ok(()) => "人物扩展字段已保存".into(),
                                Err(e) => format!("保存失败: {e}"),
                            };
                        } else { this.sup.msg = "请先选人物".into(); }
                        cx.notify();
                    })))
                .child(btn(t, "ext-save-world", "保存世界观扩展", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let v: Vec<String> = this.sup.ext_inputs.iter()
                            .map(|i| i.read(cx).value().to_string()).collect();
                        if let (Some(id), Some(p)) =
                            (this.sel_world.clone(), this.project.as_mut()) {
                            let ext = WorldExt {
                                parent_id: v[7].trim().to_string(),
                                aliases: v[8].clone(), image_path: v[9].clone(),
                                valid_from: v[10].clone(), valid_to: v[11].clone(),
                                source_url: v[12].clone(),
                            };
                            this.sup.msg = match p.save_world_ext(&id, &ext) {
                                Ok(()) => "世界观扩展字段已保存（别名参与出场归并）".into(),
                                Err(e) => format!("保存失败: {e}"),
                            };
                        } else { this.sup.msg = "请先选世界观条目".into(); }
                        cx.notify();
                    })))
                .child(btn(t, "entity-preview-btn", "预览卡（人物/设定）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = &this.project {
                            this.sup.entity_preview = match (&this.sel_character, &this.sel_world) {
                                (Some(id), _) => p.entity_preview("character", id),
                                (None, Some(id)) => p.entity_preview("world", id),
                                _ => "请先选人物或设定".into(),
                            };
                        }
                        cx.notify();
                    }))));
        if !self.sup.entity_preview.is_empty() {
            panel = panel.child(card(t).child(sup_text(t, self.sup.entity_preview.clone())));
        }
        // Relation strength/direction for relations of selected character.
        if let Some(cid) = &self.sel_character {
            for rel in p.relations().iter()
                .filter(|r| &r.from_id == cid || &r.to_id == cid) {
                let (strength, direction) = p.relation_meta(&rel.id);
                let rid = rel.id.clone();
                let rid2 = rel.id.clone();
                panel = panel.child(div().flex().items_center().gap(px(space::S2))
                    .child(sup_text(t, format!("关系「{}」强度 {strength}/5 · {direction}",
                        rel.kind)))
                    .child(btn(t, SharedString::from(format!("rel-strength-{rid}")),
                        "强度+1（循环）", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let (s, d) = p.relation_meta(&rid);
                                let _ = p.set_relation_meta(&rid, s % 5 + 1, &d);
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("rel-dir-{rid2}")),
                        "切换单向/双向", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let (s, d) = p.relation_meta(&rid2);
                                let _ = p.set_relation_meta(&rid2, s,
                                    if d == "单向" { "双向" } else { "单向" });
                            }
                            cx.notify();
                        }))));
            }
        }
        // Map hotspots for selected world entry.
        if let Some(wid) = &self.sel_world {
            for hot in p.map_hotspots(wid) {
                let hid = hot.id.clone();
                panel = panel.child(div().flex().gap(px(space::S2))
                    .child(sup_text(t, format!("地图热点「{}」({:.2},{:.2}) → {}",
                        hot.label, hot.x, hot.y, hot.linked_world_id)))
                    .child(btn(t, SharedString::from(format!("hot-del-{hid}")), "删除热点", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.delete_map_hotspot(&hid);
                            }
                            cx.notify();
                        }))));
            }
        }
        panel = panel.child(div().flex().gap(px(space::S2))
            .child(div().flex_1().child(Input::new(&self.sup.hotspot_label)))
            .child(div().w(px(180.0)).child(Input::new(&self.sup.hotspot_xy)))
            .child(btn(t, "hot-add", "给当前设定加地图热点", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let label = this.sup.hotspot_label.read(cx).value().to_string();
                    let xy = this.sup.hotspot_xy.read(cx).value().to_string();
                    let mut parts = xy.split(',').filter_map(|s| s.trim().parse::<f64>().ok());
                    let (x, y) = (parts.next().unwrap_or(0.5), parts.next().unwrap_or(0.5));
                    if let (Some(wid), Some(p)) =
                        (this.sel_world.clone(), this.project.as_mut()) {
                        let mut hot = MapHotspot {
                            world_id: wid, label, x, y, ..Default::default()
                        };
                        this.sup.msg = match p.add_map_hotspot(&mut hot) {
                            Ok(()) => "地图热点已保存".into(),
                            Err(e) => format!("保存失败: {e}"),
                        };
                    } else { this.sup.msg = "请先选世界观条目（地图）".into(); }
                    cx.notify();
                }))));
        // Alias ambiguity + unlinked mentions + matrices.
        let ambiguous = p.ambiguous_aliases();
        if !ambiguous.is_empty() {
            panel = panel.child(sup_muted(t, format!("⚠ 别名歧义：{}",
                ambiguous.iter().map(|(a, names)| format!("「{a}」→{}", names.join("/")))
                    .collect::<Vec<_>>().join("；"))));
        }
        let unlinked = p.unlinked_mentions();
        if !unlinked.is_empty() {
            panel = panel.child(sup_muted(t, format!(
                "未链接引用（正文提及但无 @/# 链接）{} 处：{}",
                unlinked.len(),
                unlinked.iter().take(6)
                    .map(|(s, _k, n, c)| format!("{s}·{n}×{c}"))
                    .collect::<Vec<_>>().join("；"))));
        }
        let (headers, rows) = p.appearance_matrix();
        panel = panel.child(section_title(t, "出场矩阵（人物 × 章节，别名归并）"))
            .child(sup_muted(t, format!("人物 \\ {}", headers.join(" | "))));
        for (name, cells) in rows.iter().take(12) {
            panel = panel.child(sup_text(t, format!("{} | {}", name,
                cells.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" | "))));
        }
        let (names, rel_rows) = p.relation_matrix();
        panel = panel.child(section_title(t, "关系矩阵（类型·强度）"))
            .child(sup_muted(t, format!("人物 \\ {}", names.join(" | "))));
        for (name, cells) in rel_rows.iter().take(12) {
            panel = panel.child(sup_text(t, format!("{} | {}", name,
                cells.iter().map(|c| if c.is_empty() { "—".to_string() } else { c.clone() })
                    .collect::<Vec<_>>().join(" | "))));
        }
        // Appearance stats with first/last.
        for stat in p.appearance_stats().iter().filter(|s| s.mentions > 0).take(8) {
            panel = panel.child(sup_muted(t, format!(
                "{}：出场 {} 场/{} 次，首出「{}」末出「{}」",
                stat.name, stat.scenes, stat.mentions,
                stat.first_scene, stat.last_scene)));
        }
        // Graph export controls.
        panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap().items_center()
            .child(sup_muted(t, "关系图导出（SVG 矢量 / PNG 2x 光栅，文字用系统字体）：".into()))
            .child(div().w(px(170.0)).child(Input::new(&self.sup.graph_query)))
            .child(btn(t, "graph-weight", format!("最小权重 {}", self.sup.graph_min_weight), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.graph_min_weight = this.sup.graph_min_weight % 5 + 1;
                    cx.notify();
                })))
            .child(btn(t, "graph-layout", format!("布局 {}", self.sup.graph_layout), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.graph_layout = match this.sup.graph_layout.as_str() {
                        "circular" => "grid".into(),
                        "grid" => "layered".into(),
                        _ => "circular".into(),
                    };
                    cx.notify();
                })))
            .child(btn(t, "graph-kind", format!("边类型 {}",
                if self.sup.graph_kind.is_empty() { "全部" } else { &self.sup.graph_kind }), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let kinds: Vec<String> = this.project.as_ref().map(|p| {
                        let mut v: Vec<String> = p.relations().iter()
                            .map(|r| r.kind.clone()).collect();
                        v.extend(p.world_links().iter().map(|l| l.kind.clone()));
                        v.sort(); v.dedup(); v
                    }).unwrap_or_default();
                    let idx = kinds.iter().position(|k| k == &this.sup.graph_kind);
                    this.sup.graph_kind = match idx {
                        None => kinds.first().cloned().unwrap_or_default(),
                        Some(i) if i + 1 < kinds.len() => kinds[i + 1].clone(),
                        _ => String::new(),
                    };
                    cx.notify();
                })))
            .child(btn(t, "graph-export-svg", "导出当前子图 SVG", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    let query = this.sup.graph_query.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        this.sup.msg = match p.export_graph_svg(
                            &this.sup.graph_kind.clone(), this.sup.graph_min_weight,
                            &query, &this.sup.graph_layout.clone()) {
                            Ok(path) => format!("关系图已导出：{}", path.display()),
                            Err(e) => format!("导出失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "graph-export-png", "导出当前子图 PNG", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let query = this.sup.graph_query.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        this.sup.msg = match p.export_graph_png(
                            &this.sup.graph_kind.clone(), this.sup.graph_min_weight,
                            &query, &this.sup.graph_layout.clone()) {
                            Ok(path) => format!("关系图 PNG 已导出：{}", path.display()),
                            Err(e) => format!("导出失败: {e}"),
                        };
                    }
                    cx.notify();
                }))));
        // Delete with reference check.
        panel = panel.child(div().flex().gap(px(space::S2))
            .child(btn(t, "entity-delete-char", "删除当前人物（先列引用）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(id), Some(p)) =
                        (this.sel_character.clone(), this.project.as_mut()) {
                        let armed = this.sup.delete_armed.as_deref() == Some(id.as_str());
                        this.sup.msg = match p.delete_character_checked(&id, armed) {
                            Ok(()) => { this.sup.delete_armed = None;
                                        this.sel_character = None;
                                        "人物已删除（进回收站）".into() }
                            Err(e) => { this.sup.delete_armed = Some(id); format!("{e}") }
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "entity-delete-world", "删除当前设定（先列引用）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(id), Some(p)) =
                        (this.sel_world.clone(), this.project.as_mut()) {
                        let armed = this.sup.delete_armed.as_deref() == Some(id.as_str());
                        this.sup.msg = match p.delete_world_checked(&id, armed) {
                            Ok(()) => { this.sup.delete_armed = None;
                                        this.sel_world = None;
                                        "设定已删除（进回收站）".into() }
                            Err(e) => { this.sup.delete_armed = Some(id); format!("{e}") }
                        };
                    }
                    cx.notify();
                }))));
        panel.child(self.sup_msg(t))
    }

    // ---------- R-32 snapshot version tree (Manuscript) ----------
    pub(crate) fn snapshot_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t,
                "快照 / 版本历史（R-32：里程碑、并排对比、逐段恢复、版本时间轴）"));
        let Some(p) = &self.project else {
            return panel.child(sup_muted(t, "先打开一个项目".into()));
        };
        if let Ok(usage) = p.version_usage() {
            panel = panel.child(sup_muted(t, format!(
                "快照占用：共 {} 条、约 {} 字节（逻辑字节）· 里程碑 {} 个",
                usage.total_versions, usage.total_bytes, p.milestones().len())));
        }
        for m in p.milestones().iter().take(6) {
            panel = panel.child(sup_text(t, format!(
                "★ 里程碑「{}」（{} · {} 个场景版本 · {}）{}",
                m.name, m.scope, m.items, store::format_time(m.created_at), m.tags)));
        }
        panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap()
            .child(div().w(px(220.0)).child(Input::new(&self.sup.milestone_name)))
            .child(btn(t, "mile-scene", "里程碑·当前场景", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let name = this.sup.milestone_name.read(cx).value().to_string();
                    if let (Some(scene), Some(p)) =
                        (this.sel_scene.clone(), this.project.as_mut()) {
                        this.sup.msg = match p.create_milestone("scene", &scene, &name, "", "") {
                            Ok(m) => format!("里程碑「{}」已创建（{} 个版本）", m.name, m.items),
                            Err(e) => format!("创建失败: {e}"),
                        };
                    } else { this.sup.msg = "请先选场景".into(); }
                    cx.notify();
                })))
            .child(btn(t, "mile-chapter", "里程碑·当前章", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    let name = this.sup.milestone_name.read(cx).value().to_string();
                    if let (Some(ch), Some(p)) =
                        (this.sel_chapter.clone(), this.project.as_mut()) {
                        this.sup.msg = match p.create_milestone("chapter", &ch, &name, "", "") {
                            Ok(m) => format!("里程碑「{}」已创建（{} 个版本）", m.name, m.items),
                            Err(e) => format!("创建失败: {e}"),
                        };
                    } else { this.sup.msg = "请先选章节".into(); }
                    cx.notify();
                })))
            .child(btn(t, "mile-book", "里程碑·整书", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    let name = this.sup.milestone_name.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        this.sup.msg = match p.create_milestone("book", "", &name, "", "") {
                            Ok(m) => format!("整书里程碑「{}」已创建（{} 个版本）", m.name, m.items),
                            Err(e) => format!("创建失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "batch-snapshot", "批量快照当前章（带进度/失败重试）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(ch), Some(p)) =
                        (this.sel_chapter.clone(), this.project.as_mut()) {
                        let ids: Vec<String> = if this.sup.batch_failed.is_empty() {
                            p.scenes(&ch).iter().map(|s| s.id.clone()).collect()
                        } else {
                            std::mem::take(&mut this.sup.batch_failed)
                        };
                        let mut progress = String::new();
                        let report = p.batch_snapshot(&ids, "zh", "批量快照",
                            &mut |done, total, _| {
                                progress = format!("{done}/{total}");
                            });
                        this.sup.batch_failed = report.failed.iter()
                            .map(|(id, _)| id.clone()).collect();
                        this.sup.batch_report = format!(
                            "批量快照进度 {progress}：成功 {}，失败 {}{}",
                            report.done.len(), report.failed.len(),
                            if report.failed.is_empty() { String::new() }
                            else { format!("（{}，再次点击只重试失败项）",
                                report.failed.iter().map(|(id, e)| format!("{id}:{e}"))
                                    .collect::<Vec<_>>().join("；")) });
                    } else { this.sup.batch_report = "请先选章节".into(); }
                    cx.notify();
                }))));
        if !self.sup.batch_report.is_empty() {
            panel = panel.child(sup_muted(t, self.sup.batch_report.clone()));
        }
        // Version tree / timeline.
        panel = panel.child(section_title(t, "版本时间轴（点选一条并排对比）"));
        for node in p.version_tree(self.sel_scene.as_deref()).iter().take(14) {
            let vid = node.version_id.clone();
            let selected = self.sup.diff_version.as_deref() == Some(node.version_id.as_str());
            panel = panel.child(
                btn(t, SharedString::from(format!("vtree-{vid}")),
                    format!("{} [{}] {}/{} {}{} · {} 字（{:+}）",
                        store::format_time(node.created_at), node.trigger,
                        node.scene_title, node.lang,
                        if node.name.is_empty() { node.note.clone() } else { node.name.clone() },
                        if node.tags.is_empty() { String::new() }
                        else { format!(" #{ }", node.tags) },
                        node.words, node.word_delta),
                    selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sup.diff_version = Some(vid.clone());
                        this.sup.diff_cursor = 0;
                        this.sup.selected_paras.clear();
                        cx.notify();
                    })));
        }
        // Split diff for the selected version vs current body.
        if let Some(vid) = &self.sup.diff_version {
            if let Ok(preview) = p.restore_preview(vid) {
                let rows = store::split_diff(&preview.current_body,
                    &preview.restored_body, self.sup.ignore_ws, self.sup.ignore_punct);
                let positions = store::diff_positions(&rows);
                let cursor_row = positions.get(self.sup.diff_cursor).copied();
                panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap()
                    .child(sup_text(t, format!(
                        "并排对比 Split Diff：左=当前稿，右=快照（{} 处差异）", positions.len())))
                    .child(btn(t, "diff-ignore-ws", "忽略空白", self.sup.ignore_ws)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sup.ignore_ws = !this.sup.ignore_ws; cx.notify();
                        })))
                    .child(btn(t, "diff-ignore-punct", "忽略标点", self.sup.ignore_punct)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sup.ignore_punct = !this.sup.ignore_punct; cx.notify();
                        })))
                    .child(btn(t, "diff-prev", "上一处差异", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sup.diff_cursor = this.sup.diff_cursor.saturating_sub(1);
                            cx.notify();
                        })))
                    .child(btn(t, "diff-next", "下一处差异", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let max = positions.len().saturating_sub(1);
                            this.sup.diff_cursor = (this.sup.diff_cursor + 1).min(max);
                            cx.notify();
                        }))));
                for (i, row) in rows.iter().enumerate().take(40) {
                    let highlight = cursor_row == Some(i);
                    let left = if row.kind == '~' {
                        row.left_words.iter().map(|(tag, w)|
                            if *tag == '-' { format!("【{w}】") } else { w.clone() })
                            .collect::<String>()
                    } else { row.left.clone() };
                    let right = if row.kind == '~' {
                        row.right_words.iter().map(|(tag, w)|
                            if *tag == '+' { format!("【{w}】") } else { w.clone() })
                            .collect::<String>()
                    } else { row.right.clone() };
                    panel = panel.child(
                        div().flex().gap(px(space::S3))
                            .when(highlight, |d| d.bg(t.bg_hover))
                            .child(div().w(px(18.0)).text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(match row.kind {
                                    '-' => t.red, '+' => t.green,
                                    '~' => t.amber, _ => t.text_muted })
                                .child(row.kind.to_string()))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary).child(left))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_primary).child(right)));
                }
                // Paragraph-level selective restore.
                let paras = store::split_paragraphs(&preview.restored_body);
                panel = panel.child(section_title(t, "逐段选择恢复（勾选快照段落）"));
                for (i, para) in paras.iter().enumerate().take(20) {
                    let on = self.sup.selected_paras.contains(&i);
                    panel = panel.child(
                        btn(t, SharedString::from(format!("snap-para-{i}")),
                            format!("{}第 {} 段：{}", if on { "✓ " } else { "" }, i + 1,
                                para.chars().take(48).collect::<String>()), on)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pos) = this.sup.selected_paras.iter()
                                    .position(|x| *x == i) {
                                    this.sup.selected_paras.remove(pos);
                                } else {
                                    this.sup.selected_paras.push(i);
                                }
                                cx.notify();
                            })));
                }
                let vid2 = vid.clone();
                panel = panel.child(div().flex().gap(px(space::S2))
                    .child(div().w(px(180.0)).child(Input::new(&self.sup.snap_name)))
                    .child(div().w(px(150.0)).child(Input::new(&self.sup.snap_tags)))
                    .child(btn(t, "snap-meta-save", "保存命名/标签", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let name = this.sup.snap_name.read(cx).value().to_string();
                            let tags = this.sup.snap_tags.read(cx).value().to_string();
                            if let Some(p) = this.project.as_mut() {
                                let trigger = p.version_meta(&vid2).2;
                                this.sup.msg = match p.set_version_meta(
                                    &vid2, &name, &tags, &trigger) {
                                    Ok(()) => "快照命名/标签已保存".into(),
                                    Err(e) => format!("保存失败: {e}"),
                                };
                            }
                            cx.notify();
                        })))
                    .child(btn(t, "snap-restore-paras", "恢复所选段落", true)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let (Some(vid), Some(p)) =
                                (this.sup.diff_version.clone(), this.project.as_mut()) {
                                let paras = this.sup.selected_paras.clone();
                                this.sup.msg = match p.restore_version_paragraphs(&vid, &paras) {
                                    Ok(body) => {
                                        this.body_zh.update(cx, |s, cx|
                                            s.set_value(body, window, cx));
                                        "所选段落已恢复（恢复前已自动快照）".into()
                                    }
                                    Err(e) => format!("逐段恢复失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))));
            }
        }
        // Cleanup policy + snapshot package export.
        let policy = store::SnapshotPolicy {
            keep_recent: self.sup.cleanup_keep.max(1) as usize,
            daily_sparse: true, keep_milestones: true,
        };
        let (delete_ids, freed) = p.snapshot_cleanup_plan(policy);
        panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap().items_center()
            .child(sup_muted(t, format!(
                "自动清理策略：保留最近 {} 版 + 每日稀疏 + 全部里程碑；预览将删 {} 条、释放约 {} 字节",
                self.sup.cleanup_keep, delete_ids.len(), freed)))
            .child(btn(t, "cleanup-keep", format!("保留 {}", self.sup.cleanup_keep), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sup.cleanup_keep = match this.sup.cleanup_keep {
                        5 => 20, 20 => 50, 50 => 100, _ => 5,
                    };
                    cx.notify();
                })))
            .child(btn(t, "cleanup-apply", "执行清理", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let policy = store::SnapshotPolicy {
                            keep_recent: this.sup.cleanup_keep.max(1) as usize,
                            daily_sparse: true, keep_milestones: true,
                        };
                        this.sup.msg = match p.apply_snapshot_cleanup(policy) {
                            Ok((n, freed)) => format!(
                                "清理完成：删除 {n} 条快照，释放约 {freed} 字节（里程碑保留）"),
                            Err(e) => format!("清理失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "snap-export-package", "导出快照包", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let dest = p.dir.join("Exports").join(format!(
                            "snapshot-package-{}", store::now_secs_pub()));
                        this.sup.msg = match p.export_snapshot_package(&dest) {
                            Ok(path) => format!("快照包已导出：{}", path.display()),
                            Err(e) => format!("导出失败: {e}"),
                        };
                    }
                    cx.notify();
                }))));
        panel.child(self.sup_msg(t))
    }

    // ---------- R-34 Git/Restic + R-36 help (Settings) ----------
    pub(crate) fn tools_help_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "Git / Restic 完善与帮助（R-34 / R-36）"));
        if let Some(p) = &self.project {
            let info = tools::git_status_info(&p.dir);
            panel = panel.child(sup_text(t, format!("Git 状态：{}", info.summary())))
                .child(sup_muted(t, tools::git_conflict_guidance(&info.conflicts)))
                .child(div().flex().gap(px(space::S2)).flex_wrap()
                    .child(btn(t, "git-ignore-gen", "生成推荐 .gitignore", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.sup.msg = match p.ensure_recommended_gitignore() {
                                    Ok(m) => m, Err(e) => format!("失败: {e}"),
                                };
                            }
                            cx.notify();
                        })))
                    .child(btn(t, "git-template", "填入提交信息模板", false)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(p) = &this.project {
                                let template = p.git_commit_template();
                                this.git_message.update(cx, |s, cx|
                                    s.set_value(template, window, cx));
                                this.sup.msg = "提交信息模板已填入上方 Git 面板".into();
                            }
                            cx.notify();
                        })))
                    .child(btn(t, "git-push", "推送（系统凭据）", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = &this.project {
                                this.sup.msg = match tools::git_push(&p.dir) {
                                    Ok(m) => m, Err(e) => format!("推送失败: {e}"),
                                };
                            }
                            cx.notify();
                        })))
                    .child(btn(t, "git-pull", "拉取（系统凭据）", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = &this.project {
                                this.sup.msg = match tools::git_pull(&p.dir) {
                                    Ok(m) => m, Err(e) => format!("拉取失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))));
            // Restic status machine.
            let cfg = self.restic_config();
            let (last_ok, last_err) = p.restic_last();
            let state = tools::restic_state(&cfg, last_err.is_some());
            panel = panel.child(sup_text(t, format!(
                "Restic 状态：{}{}{}",
                state.label(),
                last_ok.as_ref().map(|(at, m)| format!(
                    " · 最近成功 {} {}", store::format_time(*at), m))
                    .unwrap_or_default(),
                last_err.as_ref().map(|(at, m)| format!(
                    " · 最近失败 {} {}", store::format_time(*at), m))
                    .unwrap_or_default())))
                .child(sup_muted(t,
                    "密码只经密码文件/环境变量，绝不写入项目文件、日志或命令参数；\
                     应用不会偷偷安装软件，下方命令可一键复制后自行执行。".into()));
            for (label, cmd) in tools::restic_commands(&cfg, &p.dir) {
                let cmd2 = cmd.clone();
                panel = panel.child(div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!("{label}：{cmd}")))
                    .child(btn(t, SharedString::from(format!("copy-cmd-{label}")),
                        "复制命令", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(
                                ClipboardItem::new_string(cmd2.clone()));
                            this.sup.copy_text = cmd2.clone();
                            this.sup.msg = "命令已复制到剪贴板".into();
                            cx.notify();
                        }))));
            }
            panel = panel.child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "restic-verify", "校验隔离恢复目录与项目一致性", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = &this.project {
                            let target = std::path::Path::new(
                                "/tmp/novel-studio-restore");
                            // restic restore recreates the full path under target.
                            let restored = target.join(
                                p.dir.strip_prefix("/").unwrap_or(&p.dir));
                            let check_dir = if restored.exists() { restored }
                                else { target.to_path_buf() };
                            this.sup.verify_text = if check_dir.exists() {
                                store::verify_restore_tree(&p.dir, &check_dir).summary()
                            } else {
                                format!("隔离恢复目录 {} 不存在：先在上方 Restic 面板恢复到隔离目录",
                                    check_dir.display())
                            };
                        }
                        cx.notify();
                    }))));
            if !self.sup.verify_text.is_empty() {
                panel = panel.child(sup_text(t, self.sup.verify_text.clone()));
            }
        }
        // Help: module context + changelog + diagnostics + onboarding reset.
        let modules = ["dashboard", "manuscript", "characters", "world", "plot",
                       "timeline", "knowledge", "ai", "workbench", "settings"];
        let mut help_row = div().flex().gap(px(space::S2)).flex_wrap()
            .child(sup_muted(t, "模块帮助「?」：".into()));
        for m in modules {
            let (title, _) = store::module_help(m);
            help_row = help_row.child(
                btn(t, SharedString::from(format!("help-{m}")), title,
                    self.sup.help_module == m)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sup.help_module = m.to_string();
                        cx.notify();
                    })));
        }
        let (help_title, help_body) = store::module_help(&self.sup.help_module);
        panel = panel.child(help_row)
            .child(sup_text(t, format!("{help_title}：{help_body}")))
            .child(sup_muted(t,
                "离线帮助文档 docs/HELP.md 随包分发；术语统一：快照/版本历史、检查中心、编译/导出。".into()))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "help-changelog", "版本更新日志", self.sup.show_changelog)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sup.show_changelog = !this.sup.show_changelog;
                        cx.notify();
                    })))
                .child(btn(t, "help-diagnostic", "复制诊断信息", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let text = store::diagnostic_text(
                            crate::doctor::VERSION, &this.root,
                            this.project.as_ref().map(|p| p.dir.as_path()),
                            if this.sup.msg.is_empty() { "（无当前错误）" }
                            else { &this.sup.msg });
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        this.sup.msg = "诊断信息已复制（含可能原因与下一步）".into();
                        cx.notify();
                    })))
                .child(btn(t, "help-onboarding-reset", "重新打开新手引导", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut s = store::onboarding_load(&this.root);
                        s.done = false; s.skipped = false; s.step = 0;
                        let _ = store::onboarding_save(&this.root, &s);
                        this.module = Module::Dashboard;
                        cx.notify();
                    }))));
        if self.sup.msg.contains("失败") || self.sup.msg.contains("错误") {
            let (cause, next) = store::error_help(&self.sup.msg);
            panel = panel.child(card(t).border_color(t.amber)
                .child(sup_text(t, format!("可能原因：{cause}")))
                .child(sup_text(t, format!("下一步：{next}"))));
        }
        if self.sup.show_changelog {
            panel = panel.child(card(t)
                .child(section_title(t, "更新日志 CHANGELOG"))
                .child(sup_muted(t, store::changelog_text().to_string())));
        }
        panel.child(self.sup_msg(t))
    }
}
