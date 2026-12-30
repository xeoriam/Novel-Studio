//! Editing workbench UI (v0.9.1): R-14 revision/annotation/
//! footnote, R-15 find & replace, R-16 styles/word-count,
//! R-18 goals/history, R-25 check workbench, R-27–R-30 AI
//! depth. Logic lives in store::editing / checks::workbench /
//! ai::depth; this module is presentation + wiring. AI never
//! edits the manuscript here without explicit adoption.

use super::*;
use crate::checks::{FeedbackKind, WorkIssue, group_work_issues,
                    rule_label, severity_label, RULE_CATALOG};
use std::sync::atomic::AtomicBool;

pub(crate) struct WorkbenchUi {
    pub(crate) tab: usize,
    pub(crate) session_start_secs: i64, // 0 修订 1 查找 2 样式 3 目标 4 检查 5 AI
    // find/replace
    pub(crate) find_scope: usize, // 0 scene 1 chapter 2 project
    pub(crate) find_lang: usize,  // 0 zh 1 en 2 both
    pub(crate) find_regex: bool,
    pub(crate) find_case: bool,
    pub(crate) find_word: bool,
    pub(crate) find_punct: bool,
    pub(crate) find_matches: Vec<store::FindMatch>,
    pub(crate) find_selected: Vec<String>,
    pub(crate) last_replace_id: String,
    // styles/goals
    pub(crate) style_sel: usize,
    pub(crate) heatmap_days: i64,
    pub(crate) heatmap_exact: bool,
    // checks
    pub(crate) check_issues: Vec<WorkIssue>,
    pub(crate) check_selected: Vec<String>,
    pub(crate) check_detail: Option<usize>,
    pub(crate) check_group: String, // rule / chapter
    pub(crate) check_cancel: Arc<AtomicBool>,
    pub(crate) check_running: bool,
    pub(crate) check_progress: String,
    pub(crate) ai_check_issues: Vec<WorkIssue>,
    // AI depth
    pub(crate) cand_count: usize,
    pub(crate) cand_busy: bool,
    pub(crate) cand_group: String,
    pub(crate) model_infos: Vec<ai::ModelInfo>,
    pub(crate) model_note: String,
    pub(crate) binding_task: usize,
    pub(crate) remote_loaded: bool,
    pub(crate) remote_enabled: bool,
    pub(crate) prompt_ab: (String, String),
    pub(crate) eval_busy: bool,
    pub(crate) eval_results: Vec<ai::EvalResult>,
    pub(crate) rag_mode: usize, // 0 lexical 1 semantic 2 hybrid
    pub(crate) rag_results: Vec<ai::RichCitation>,
    pub(crate) rag_note: String,
    pub(crate) rag_busy: bool,
    pub(crate) style_card_sel: Option<String>,
    pub(crate) failure_text: String,
    pub(crate) privacy_text: String,
    pub(crate) index_control: ai::IndexControl,
    pub(crate) index_failed: usize,
    // inputs
    pub(crate) reply_input: Entity<InputState>,
    pub(crate) footnote_input: Entity<InputState>,
    pub(crate) foreshadow_input: Entity<InputState>,
    pub(crate) find_pattern: Entity<InputState>,
    pub(crate) find_replacement: Entity<InputState>,
    pub(crate) style_font: Entity<InputState>,
    pub(crate) style_size: Entity<InputState>,
    pub(crate) style_line: Entity<InputState>,
    pub(crate) style_indent: Entity<InputState>,
    pub(crate) style_spacing: Entity<InputState>,
    pub(crate) goal_project: Entity<InputState>,
    pub(crate) goal_daily: Entity<InputState>,
    pub(crate) goal_session: Entity<InputState>,
    pub(crate) goal_chapter: Entity<InputState>,
    pub(crate) goal_scene: Entity<InputState>,
    pub(crate) cand_instruction: Entity<InputState>,
    pub(crate) binding_model: Entity<InputState>,
    pub(crate) binding_temp: Entity<InputState>,
    pub(crate) remote_url: Entity<InputState>,
    pub(crate) remote_model: Entity<InputState>,
    pub(crate) remote_key: Entity<InputState>,
    pub(crate) prompt_name: Entity<InputState>,
    pub(crate) prompt_vars: Entity<InputState>,
    pub(crate) prompt_body: Entity<TextareaState>,
    pub(crate) rag_query: Entity<InputState>,
    pub(crate) card_name: Entity<InputState>,
    pub(crate) card_sample: Entity<TextareaState>,
}

impl WorkbenchUi {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NovelStudio>) -> Self {
        Self {
            tab: 0, session_start_secs: store::now_secs(),
            find_scope: 2, find_lang: 0,
            find_regex: false, find_case: false,
            find_word: false, find_punct: false,
            find_matches: Vec::new(), find_selected: Vec::new(),
            last_replace_id: String::new(),
            style_sel: 0, heatmap_days: 30, heatmap_exact: true,
            check_issues: Vec::new(), check_selected: Vec::new(),
            check_detail: None, check_group: "rule".into(),
            check_cancel: Arc::new(AtomicBool::new(false)),
            check_running: false, check_progress: String::new(),
            ai_check_issues: Vec::new(),
            cand_count: 3, cand_busy: false, cand_group: String::new(),
            model_infos: Vec::new(), model_note: String::new(),
            binding_task: 1, remote_loaded: false, remote_enabled: false,
            prompt_ab: (String::new(), String::new()),
            eval_busy: false, eval_results: Vec::new(),
            rag_mode: 2, rag_results: Vec::new(), rag_note: String::new(),
            rag_busy: false, style_card_sel: None,
            failure_text: String::new(), privacy_text: String::new(),
            index_control: ai::IndexControl::default(), index_failed: 0,
            reply_input: make_input(window, cx, "批注回复内容"),
            footnote_input: make_input(window, cx, "脚注内容（插入到当前光标/选区末尾）"),
            foreshadow_input: make_input(window, cx, "伏笔标记，如 三张船票"),
            find_pattern: make_input(window, cx, "查找内容（正则模式支持 $1 捕获替换）"),
            find_replacement: make_input(window, cx, "替换为"),
            style_font: make_input(window, cx, "字体，如 Noto Serif CJK SC"),
            style_size: make_input(window, cx, "字号 pt，如 12"),
            style_line: make_input(window, cx, "行高倍数，如 1.8"),
            style_indent: make_input(window, cx, "段首缩进 em，如 2"),
            style_spacing: make_input(window, cx, "段距 pt，如 6"),
            goal_project: make_input(window, cx, "项目目标字数"),
            goal_daily: make_input(window, cx, "今日目标字数"),
            goal_session: make_input(window, cx, "会话目标字数"),
            goal_chapter: make_input(window, cx, "当前章目标字数"),
            goal_scene: make_input(window, cx, "当前场景目标字数"),
            cand_instruction: make_input(window, cx, "改写要求，如 更凝练，保留意象"),
            binding_model: make_input(window, cx, "绑定模型（留空=默认模型）"),
            binding_temp: make_input(window, cx, "温度 0–2，如 0.7"),
            remote_url: make_input(window, cx, "远程端点地址，如 http://192.168.1.10:1234/v1"),
            remote_model: make_input(window, cx, "远程模型名"),
            remote_key: make_input(window, cx, "API 密钥（只存本机数据目录 0600 文件，不入项目/日志）"),
            prompt_name: make_input(window, cx, "提示词模板名"),
            prompt_vars: make_input(window, cx, "变量示例 JSON，如 {\"text\":\"雾散了\"}"),
            prompt_body: make_textarea(window, cx, "提示词正文，可用 {变量} 占位…"),
            rag_query: make_input(window, cx, "检索问题，如 雾中人可信吗"),
            card_name: make_input(window, cx, "写法样本卡名称"),
            card_sample: make_textarea(window, cx, "写法样本（你明确选择的片段，不自动学习全稿）…"),
        }
    }
}

fn wb_text(t: &Tokens, text: impl Into<String>) -> Div {
    div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
        .child(text.into())
}
fn wb_muted(t: &Tokens, text: impl Into<String>) -> Div {
    div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
        .child(text.into())
}
fn wb_toggle(t: &Tokens, id: String, label: &str, on: bool) -> Stateful<Div> {
    btn(t, SharedString::from(id),
        format!("{} {}", if on { "☑" } else { "☐" }, label), on)
}

impl NovelStudio {
    pub(crate) fn wb_reload_editor(&mut self, window: &mut Window,
                                   cx: &mut Context<Self>) {
        if let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) {
            let zh = p.read_scene_body(sid, "zh");
            let en = p.read_scene_body(sid, "en");
            self.body_zh.update(cx, |s, cx| s.set_value(zh, window, cx));
            self.body_en.update(cx, |s, cx| s.set_value(en, window, cx));
        }
    }

    pub(crate) fn view_workbench(&self, t: &Tokens,
                                 cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = ["修订·批注·脚注", "查找替换", "样式·字数",
                    "目标·历史", "检查工作台", "AI 深度"];
        let mut page = div()
            .flex_1().id("workbench-page").overflow_y_scroll()
            .p(px(space::S4)).flex().flex_col().gap(px(space::S4))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::LG)))
                .text_color(t.text_primary)
                .child("Editing Workbench 编辑工作台"))
            .child(wb_muted(t, "修订/批注元数据只存 SQLite，不污染 Markdown；脚注用标准 [^n]；AI 未经采纳不改稿，采纳前自动快照。"));
        let mut tab_row = div().flex().gap(px(space::S2));
        for (i, label) in tabs.iter().enumerate() {
            tab_row = tab_row.child(
                btn(t, SharedString::from(format!("wb-tab-{i}")), *label,
                    self.wb.tab == i)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wb.tab = i;
                    cx.notify();
                })));
        }
        page = page.child(tab_row);
        if self.project.is_none() {
            return page.child(wb_text(t, "还没有项目。先在 Dashboard 创建或打开项目。"));
        }
        match self.wb.tab {
            0 => {
                let mut p = page.child(self.wb_revision_panel(t, cx));
                p = p.child(fold_header(t, cx, "workbench:annotations",
                    self.section_open("workbench:annotations"), None));
                if self.section_open("workbench:annotations") {
                    p = p.child(self.wb_annotation_panel(t, cx));
                }
                p = p.child(fold_header(t, cx, "workbench:footnotes",
                    self.section_open("workbench:footnotes"), None));
                if self.section_open("workbench:footnotes") {
                    p = p.child(self.wb_footnote_panel(t, cx));
                }
                p
            }
            1 => page.child(self.wb_find_panel(t, cx)),
            2 => page.child(self.wb_style_panel(t, cx)),
            3 => page.child(self.wb_goals_panel(t, cx)),
            4 => page.child(self.wb_checks_panel(t, cx)),
            _ => page.child(self.wb_ai_panel(t, cx)),
        }
    }

    // ---- R-14 revision ----
    fn wb_revision_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let rounds = p.revision_rounds();
        let active = p.active_revision_round();
        let mut panel = card(t)
            .child(section_title(t, "修订模式 Revision（轮次/颜色/下划线/锚点失效）"))
            .child(wb_muted(t, "开启轮次后每次保存记录新增/删除/替换（一次保存内多处修改合并为一段替换，原/新文本逐字保存可精确重构）；导出可选显示修订/接受全部/仅最终稿（导出面板与 Compile 预设）。"));
        let mut row = div().flex().gap(px(space::S2)).items_center();
        if let Some(round) = &active {
            row = row.child(wb_text(t, format!(
                "进行中：{} · 颜色 {} · 下划线{}",
                round.name, round.color,
                if round.underline { "开" } else { "关" })));
            let (color, underline, round_id) = (round.color.clone(), round.underline, round.id.clone());
            let round_id2 = round_id.clone();
            let color2 = color.clone();
            row = row
                .child(btn(t, "rev-color", "换颜色", false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        let colors = ["#c0392b", "#2471a3", "#1e8449", "#7d3c98"];
                        let next = colors.iter().position(|c| *c == color)
                            .map(|i| colors[(i + 1) % colors.len()])
                            .unwrap_or(colors[0]);
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.update_revision_display(&round_id, next, underline) {
                                Ok(()) => format!("修订颜色 {next}"),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "rev-underline",
                           if underline { "下划线：开" } else { "下划线：关" }, underline)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.update_revision_display(&round_id2, &color2, !underline);
                        }
                        cx.notify();
                    })))
                .child(btn(t, "rev-close", "结束本轮", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.close_revision_round() {
                                Ok(()) => "修订轮次已结束（待处理修订保留）".into(),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })));
        } else {
            row = row.child(btn(t, "rev-start", "开始新修订轮次", true).on_click(
                cx.listener(|this, _, _, cx| {
                    this.flush_pending();
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.start_revision_round("", "#c0392b", true) {
                            Ok(r) => format!("{} 已开始，之后的保存将记录修订", r.name),
                            Err(e) => format!("{e}"),
                        };
                    }
                    cx.notify();
                })));
        }
        row = row.child(btn(t, "rev-accept-all", "接受全部修订", false).on_click(
            cx.listener(|this, _, _, cx| {
                if let Some(p) = this.project.as_mut() {
                    this.status_msg = match p.accept_all_revisions() {
                        Ok(n) => format!("已接受 {n} 条修订"),
                        Err(e) => format!("{e}"),
                    };
                }
                cx.notify();
            })));
        panel = panel.child(row);
        if !rounds.is_empty() {
            panel = panel.child(wb_muted(t, format!("轮次：{}",
                rounds.iter().map(|r| format!("{}({})", r.name,
                    if r.active { "进行中" } else { "已结束" }))
                    .collect::<Vec<_>>().join(" · "))));
        }
        // current scene segments with colour/underline preview
        if let Some(sid) = &self.sel_scene {
            let body = p.read_scene_body(sid, "zh");
            let ops: Vec<store::RevisionOp> = p.revision_ops(Some(sid))
                .into_iter().filter(|o| o.lang == "zh").collect();
            let segments = store::revision_segments(&body, &ops);
            let round_color = active.as_ref().map(|r| r.color.clone())
                .unwrap_or_else(|| "#c0392b".into());
            let underline = active.as_ref().map(|r| r.underline).unwrap_or(true);
            let mut preview = div().flex().flex_wrap().gap(px(1.0))
                .text_size(px(crate::theme::scaled_text(text_size::BASE)));
            for (text, kind, _color, _ul) in segments.iter().take(60) {
                let mut seg = div().child(text.clone());
                if kind == "add" || kind == "replace" {
                    seg = seg.text_color(parse_hex_color(&round_color, t.accent));
                    if underline { seg = seg.underline(); }
                } else if kind == "delete" {
                    seg = seg.text_color(t.red).line_through();
                } else {
                    seg = seg.text_color(t.text_primary);
                }
                preview = preview.child(seg);
            }
            panel = panel.child(field_label(t, "当前场景修订预览（新增=轮次色+下划线，删除=删除线）"))
                .child(preview);
            for op in ops.iter().filter(|o| o.status == "pending").take(30) {
                let (oid, stale) = (op.id.clone(), op.stale);
                let (oid2, oid3) = (oid.clone(), oid.clone());
                panel = panel.child(
                    div().flex().items_center().gap(px(space::S2))
                        .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(if stale { t.amber } else { t.text_secondary })
                            .child(format!("[{}] 「{}」→「{}」{}",
                                match op.kind.as_str() { "add" => "新增", "delete" => "删除", _ => "替换" },
                                store::snippet(&op.old_text, 20),
                                store::snippet(&op.new_text, 20),
                                if stale { "（⚠ 锚点失效）" } else { "" })))
                        .child(btn(t, SharedString::from(format!("rev-acc-{oid}")), "接受", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = this.project.as_mut() {
                                    this.status_msg = match p.accept_revision_op(&oid) {
                                        Ok(()) => "已接受该修订".into(),
                                        Err(e) => format!("{e}"),
                                    };
                                }
                                cx.notify();
                            })))
                        .child(btn(t, SharedString::from(format!("rev-rej-{oid2}")), "拒绝", false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(p) = this.project.as_mut() {
                                    this.status_msg = match p.reject_revision_op(&oid2) {
                                        Ok(_) => "已拒绝并恢复原文".into(),
                                        Err(e) => format!("{e}"),
                                    };
                                }
                                this.wb_reload_editor(window, cx);
                                cx.notify();
                            })))
                        .when(stale, |d| d.child(
                            btn(t, SharedString::from(format!("rev-rel-{oid3}")), "重新定位", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        this.status_msg = match p.relocate_revision_op(&oid3) {
                                            Ok(_) => "已重新定位锚点".into(),
                                            Err(e) => format!("{e}"),
                                        };
                                    }
                                    cx.notify();
                                })))),
                );
            }
        }
        panel
    }

    // ---- R-14 annotation threads ----
    fn wb_annotation_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let summary = p.annotation_summary();
        let threads = p.annotation_threads(self.sel_scene.as_deref());
        let mut panel = card(t)
            .child(section_title(t, "批注线程 Annotation Threads（回复/状态/汇总/审阅报告）"))
            .child(wb_text(t, summary.first().map(|(label, open, resolved, wont)|
                format!("{label}：待处理 {open} · 已解决 {resolved} · 不处理 {wont}"))
                .unwrap_or_else(|| "暂无批注".into())))
            .child(wb_muted(t, summary.iter().skip(1).take(8)
                .map(|(label, open, resolved, wont)|
                    format!("{label} 待{open}/解{resolved}/不{wont}"))
                .collect::<Vec<_>>().join(" · ")))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.reply_input)))
                .child(btn(t, "ann-report", "导出审阅报告", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.export_annotation_report() {
                                Ok(path) => format!("审阅报告已导出：{}", path.display()),
                                Err(e) => format!("导出失败: {e}"),
                            };
                        }
                        cx.notify();
                    }))));
        if threads.is_empty() {
            panel = panel.child(wb_muted(t, "当前场景暂无批注（在稿件页选中文字添加）。"));
        }
        for thread in threads.iter().take(40) {
            let a = &thread.annotation;
            let aid = a.id.clone();
            let (aid_reply, aid_jump) = (aid.clone(), aid.clone());
            let mut item = div().flex().flex_col().gap(px(2.0))
                .p(px(space::S2)).rounded(px(radius::MD)).bg(t.bg_app)
                .child(wb_text(t, format!(
                    "[{}] 「{}」— {}{}",
                    store::annotation_status_label(&thread.status),
                    store::snippet(&a.quote, 24), a.note,
                    if a.stale { "（⚠ 锚点失效）" } else { "" })));
            for reply in &thread.replies {
                item = item.child(wb_muted(t, format!(
                    "↳ {}：{}", if reply.author.is_empty() { "作者" } else { &reply.author },
                    reply.body)));
            }
            let mut actions = div().flex().gap(px(space::S2));
            for status in store::ANNOTATION_STATUSES {
                let (aid_s, st) = (aid.clone(), status.to_string());
                actions = actions.child(btn(
                    t, SharedString::from(format!("ann-st-{aid_s}-{status}")),
                    store::annotation_status_label(status),
                    thread.status == status)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.set_annotation_status(&aid_s, &st, "作者") {
                                Ok(()) => format!("批注状态：{}",
                                    store::annotation_status_label(&st)),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })));
            }
            actions = actions
                .child(btn(t, SharedString::from(format!("ann-reply-{aid_reply}")), "回复", true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let body = this.wb.reply_input.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.reply_annotation(&aid_reply, "作者", body.trim()) {
                                Ok(_) => "已回复批注".into(),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("ann-jump-{aid_jump}")), "定位/重定位", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut msg = String::new();
                        if let Some(p) = this.project.as_mut() {
                            match p.relocate_annotation(&aid_jump) {
                                Ok(_) => msg = "批注锚点已确认/重新定位".into(),
                                Err(e) => msg = format!("{e}"),
                            }
                        }
                        this.status_msg = msg;
                        let _ = window;
                        cx.notify();
                    })));
            panel = panel.child(item.child(actions));
        }
        panel
    }

    // ---- R-14 footnotes + foreshadow marks ----
    fn wb_footnote_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let mut panel = card(t)
            .child(section_title(t, "脚注/尾注 Footnotes（正文 [^n] 标记 + 侧栏编辑，导出真实脚注）"));
        let Some(sid) = &self.sel_scene else {
            return panel.child(wb_muted(t, "先在稿件页选中一个场景。"));
        };
        let notes = p.footnotes(sid, "zh");
        panel = panel.child(div().flex().gap(px(space::S2))
            .child(div().flex_1().child(Input::new(&self.wb.footnote_input)))
            .child(btn(t, "fn-insert", "在光标处插入脚注", true).on_click(
                cx.listener(|this, _, window, cx| {
                    this.flush_pending();
                    let range = this.body_zh.read(cx).selected_range();
                    let text = this.wb.footnote_input.read(cx).value().to_string();
                    if let (Some(sid), Some(p)) =
                        (this.sel_scene.clone(), this.project.as_mut()) {
                        this.status_msg = match p.insert_footnote(
                            &sid, "zh", range.end, text.trim(), "footnote") {
                            Ok(n) => format!("脚注 [^{}] 已插入", n.label),
                            Err(e) => format!("插入脚注失败: {e}"),
                        };
                    }
                    this.wb_reload_editor(window, cx);
                    cx.notify();
                })))
            .child(btn(t, "fn-insert-end", "插入尾注", false).on_click(
                cx.listener(|this, _, window, cx| {
                    this.flush_pending();
                    let range = this.body_zh.read(cx).selected_range();
                    let text = this.wb.footnote_input.read(cx).value().to_string();
                    if let (Some(sid), Some(p)) =
                        (this.sel_scene.clone(), this.project.as_mut()) {
                        this.status_msg = match p.insert_footnote(
                            &sid, "zh", range.end, text.trim(), "endnote") {
                            Ok(n) => format!("尾注 [^{}] 已插入", n.label),
                            Err(e) => format!("插入尾注失败: {e}"),
                        };
                    }
                    this.wb_reload_editor(window, cx);
                    cx.notify();
                }))));
        if notes.is_empty() {
            panel = panel.child(wb_muted(t, "当前场景暂无脚注。手写 [^1]: 定义也会出现在这里。"));
        }
        for note in &notes {
            let (label, kind) = (note.label.clone(), note.kind.clone());
            let (label2, label3) = (label.clone(), label.clone());
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!("[^{}]（{}）{}",
                            note.label,
                            if kind == "endnote" { "尾注" } else { "脚注" },
                            note.body)))
                    .child(btn(t, SharedString::from(format!("fn-edit-{label}")),
                               "用输入框内容更新", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let text = this.wb.footnote_input.read(cx).value().to_string();
                            if let (Some(sid), Some(p)) =
                                (this.sel_scene.clone(), this.project.as_mut()) {
                                this.status_msg = match p.update_footnote(
                                    &sid, "zh", &label, text.trim(), &kind) {
                                    Ok(()) => format!("脚注 [^{label}] 已更新"),
                                    Err(e) => format!("{e}"),
                                };
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("fn-kind-{label2}")),
                               "脚注/尾注切换", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let (Some(sid), Some(p)) =
                                (this.sel_scene.clone(), this.project.as_mut()) {
                                let notes = p.footnotes(&sid, "zh");
                                if let Some(n) = notes.iter().find(|n| n.label == label2) {
                                    let next = if n.kind == "endnote" { "footnote" } else { "endnote" };
                                    let (body, lbl) = (n.body.clone(), n.label.clone());
                                    this.status_msg = match p.update_footnote(
                                        &sid, "zh", &lbl, &body, next) {
                                        Ok(()) => format!("[^{lbl}] 已切换为{next}"),
                                        Err(e) => format!("{e}"),
                                    };
                                }
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("fn-del-{label3}")), "删除", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let (Some(sid), Some(p)) =
                                (this.sel_scene.clone(), this.project.as_mut()) {
                                this.status_msg = match p.delete_footnote(&sid, "zh", &label3) {
                                    Ok(()) => format!("脚注 [^{label3}] 已删除"),
                                    Err(e) => format!("{e}"),
                                };
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        }))),
            );
        }
        // foreshadow marks (R-25 input)
        let marks = p.foreshadow_marks();
        panel = panel.child(section_title(t, "伏笔标记（检查工作台「伏笔未回收」依据）"))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.foreshadow_input)))
                .child(btn(t, "fore-add", "在当前场景埋伏笔", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        let label = this.wb.foreshadow_input.read(cx).value().to_string();
                        if let (Some(sid), Some(p)) =
                            (this.sel_scene.clone(), this.project.as_mut()) {
                            this.status_msg = match p.add_foreshadow_mark(&sid, label.trim(), "") {
                                Ok(m) => format!("伏笔「{}」已标记", m.label),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    }))));
        for mark in marks.iter().take(20) {
            let mid = mark.id.clone();
            let next = if mark.status == "open" { "resolved" } else { "open" };
            panel = panel.child(div().flex().items_center().gap(px(space::S2))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("伏笔「{}」· {}",
                        mark.label,
                        if mark.status == "open" { "未回收" } else { "已回收" })))
                .child(btn(t, SharedString::from(format!("fore-toggle-{mid}")),
                           if mark.status == "open" { "标记已回收" } else { "重新打开" }, false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.set_foreshadow_status(&mid, next);
                        }
                        cx.notify();
                    }))));
        }
        panel
    }
}

fn parse_hex_color(hex: &str, fallback: Hsla) -> Hsla {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return gpui::rgb((r as u32) << 16 | (g as u32) << 8 | b as u32).into();
        }
    }
    fallback
}

impl NovelStudio {
    fn wb_find_query(&self, cx: &Context<Self>) -> store::FindQuery {
        store::FindQuery {
            pattern: self.wb.find_pattern.read(cx).value().to_string(),
            scope: ["scene", "chapter", "project"][self.wb.find_scope].into(),
            lang: ["zh", "en", "both"][self.wb.find_lang].into(),
            regex: self.wb.find_regex,
            case_sensitive: self.wb.find_case,
            whole_word: self.wb.find_word,
            ignore_punct: self.wb.find_punct,
        }
    }

    // ---- R-15 find & replace ----
    fn wb_find_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "项目级查找替换 Find & Replace（预览逐条确认/快照回滚）"))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.find_pattern)))
                .child(div().flex_1().child(Input::new(&self.wb.find_replacement))));
        let mut opts = div().flex().flex_wrap().gap(px(space::S2));
        for (i, label) in ["当前场景", "当前章节", "整个项目"].iter().enumerate() {
            opts = opts.child(btn(t, SharedString::from(format!("find-scope-{i}")),
                *label, self.wb.find_scope == i)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wb.find_scope = i; cx.notify();
                })));
        }
        for (i, label) in ["中文", "英文", "中英"].iter().enumerate() {
            opts = opts.child(btn(t, SharedString::from(format!("find-lang-{i}")),
                *label, self.wb.find_lang == i)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.wb.find_lang = i; cx.notify();
                })));
        }
        opts = opts
            .child(wb_toggle(t, "find-regex".into(), "正则", self.wb.find_regex)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb.find_regex = !this.wb.find_regex; cx.notify(); })))
            .child(wb_toggle(t, "find-case".into(), "大小写敏感", self.wb.find_case)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb.find_case = !this.wb.find_case; cx.notify(); })))
            .child(wb_toggle(t, "find-word".into(), "整词", self.wb.find_word)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb.find_word = !this.wb.find_word; cx.notify(); })))
            .child(wb_toggle(t, "find-punct".into(), "忽略标点", self.wb.find_punct)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wb.find_punct = !this.wb.find_punct; cx.notify(); })));
        panel = panel.child(opts);
        let selected = self.wb.find_selected.len();
        panel = panel.child(div().flex().flex_wrap().gap(px(space::S2))
            .child(btn(t, "find-preview", "预览匹配", true).on_click(
                cx.listener(|this, _, _, cx| {
                    this.flush_pending();
                    let query = this.wb_find_query(cx);
                    if let Some(p) = &this.project {
                        match p.find_matches(&query, this.sel_scene.as_deref(),
                                             this.sel_chapter.as_deref()) {
                            Ok(matches) => {
                                this.status_msg = format!("找到 {} 处匹配", matches.len());
                                this.wb.find_selected = matches.iter()
                                    .map(|m| m.key()).collect();
                                this.wb.find_matches = matches;
                            }
                            Err(e) => this.status_msg = format!("查找失败: {e}"),
                        }
                    }
                    cx.notify();
                })))
            .child(btn(t, "find-select-all", "全选", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wb.find_selected = this.wb.find_matches.iter()
                        .map(|m| m.key()).collect();
                    cx.notify();
                })))
            .child(btn(t, "find-select-none", "全不选", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wb.find_selected.clear(); cx.notify();
                })))
            .child(btn(t, "find-replace",
                       format!("替换选中（{selected} 处，先快照）"), true).on_click(
                cx.listener(|this, _, window, cx| {
                    let query = this.wb_find_query(cx);
                    let replacement = this.wb.find_replacement.read(cx).value().to_string();
                    let matches = this.wb.find_matches.clone();
                    let keys = this.wb.find_selected.clone();
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.apply_replace(
                            &query, &replacement, &matches, &keys) {
                            Ok(report) => {
                                this.wb.last_replace_id = report.op_id.clone();
                                this.wb.find_matches.clear();
                                this.wb.find_selected.clear();
                                format!("已替换 {} 处（{} 场景，跳过漂移 {} 处），可回滚",
                                        report.replaced, report.scenes_touched,
                                        report.skipped_drift)
                            }
                            Err(e) => format!("替换失败: {e}"),
                        };
                    }
                    this.wb_reload_editor(window, cx);
                    cx.notify();
                })))
            .when(!self.wb.last_replace_id.is_empty(), |d| d.child(
                btn(t, "find-rollback", "回滚上次替换", false).on_click(
                    cx.listener(|this, _, window, cx| {
                        let id = this.wb.last_replace_id.clone();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.rollback_replace(&id) {
                                Ok(n) => { this.wb.last_replace_id.clear();
                                           format!("已回滚 {n} 个场景") }
                                Err(e) => format!("回滚失败: {e}"),
                            };
                        }
                        this.wb_reload_editor(window, cx);
                        cx.notify();
                    }))))
            .child(btn(t, "find-save-collection", "保存搜索为集合", false).on_click(
                cx.listener(|this, _, _, cx| {
                    let query = this.wb_find_query(cx);
                    let matches = this.wb.find_matches.clone();
                    if let Some(p) = this.project.as_mut() {
                        let name = format!("搜索「{}」", query.pattern);
                        this.status_msg = match p.save_search_as_collection(&name, &query, &matches) {
                            Ok(_) => format!("已保存集合「{name}」（集合页可查看/刷新重查）"),
                            Err(e) => format!("保存失败: {e}"),
                        };
                    }
                    cx.notify();
                }))));
        if let Some(p) = &self.project {
            let saved = p.saved_searches();
            if !saved.is_empty() {
                panel = panel.child(wb_muted(t, format!("已保存搜索：{}",
                    saved.iter().map(|(_, name, q)| format!("{name}「{}」", q.pattern))
                        .collect::<Vec<_>>().join(" · "))));
            }
        }
        for (idx, m) in self.wb.find_matches.iter().take(100).enumerate() {
            let key = m.key();
            let checked = self.wb.find_selected.contains(&key);
            let (key2, jump) = (key.clone(), m.clone());
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(wb_toggle(t, format!("find-check-{idx}"), "", checked)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.wb.find_selected.contains(&key2) {
                                this.wb.find_selected.retain(|k| k != &key2);
                            } else {
                                this.wb.find_selected.push(key2.clone());
                            }
                            cx.notify();
                        })))
                    .child(div().flex_1()
                        .id(SharedString::from(format!("find-jump-{idx}")))
                        .cursor_pointer()
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .hover(|s| s.text_color(t.text_primary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.flush_pending();
                            this.module = Module::Manuscript;
                            this.open_scene(jump.chapter_id.clone(),
                                            jump.scene_id.clone(),
                                            jump.scene_title.clone(), window, cx);
                            let (s, e) = (jump.start as usize, jump.end as usize);
                            if jump.lang == "en" {
                                this.body_en.update(cx, |st, cx| {
                                    st.set_selected_range(s..e, cx) });
                            } else {
                                this.body_zh.update(cx, |st, cx| {
                                    st.set_selected_range(s..e, cx) });
                            }
                            this.status_msg = format!("已定位：{} / {} 第{}段",
                                jump.chapter_title, jump.scene_title, jump.paragraph);
                            cx.notify();
                        }))
                        .child(format!("{} / {} · 第{}段 · [{}]「{}」…{}…",
                            m.chapter_title, m.scene_title, m.paragraph,
                            m.lang, m.matched, m.context))),
            );
        }
        if self.wb.find_matches.len() > 100 {
            panel = panel.child(wb_muted(t, format!(
                "仅显示前 100 条（共 {} 条），替换仍作用于全部选中项。",
                self.wb.find_matches.len())));
        }
        panel
    }

    // ---- R-16 styles / punctuation / word count ----
    fn wb_style_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let set = p.style_set();
        let sel = self.wb.style_sel.min(set.styles.len().saturating_sub(1));
        let current = set.styles.get(sel).cloned()
            .unwrap_or_else(|| store::StyleSet::default().styles[0].clone());
        let mut panel = card(t)
            .child(section_title(t, "语义样式集 Style Set（不写控制字符进 Markdown，按约定识别）"))
            .child(wb_muted(t, "识别约定：# 章标题 · *** 场景分隔 · > 题记/引用 · 「」对话 · [时间地点] 行 · （注释）。样式只影响预览/导出排版参数。"));
        let mut style_row = div().flex().flex_wrap().gap(px(space::S2));
        for (i, style) in set.styles.iter().enumerate() {
            style_row = style_row.child(btn(
                t, SharedString::from(format!("style-sel-{i}")),
                style.label.clone(), sel == i)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb.style_sel = i;
                    if let Some(p) = &this.project {
                        if let Some(s) = p.style_set().styles.get(i) {
                            let (f, sz, lh, ind, sp) = (
                                s.font_family.clone(), s.font_size.to_string(),
                                s.line_height.to_string(), s.first_line_indent_em.to_string(),
                                s.para_space_after.to_string());
                            this.wb.style_font.update(cx, |st, cx| st.set_value(f, window, cx));
                            this.wb.style_size.update(cx, |st, cx| st.set_value(sz, window, cx));
                            this.wb.style_line.update(cx, |st, cx| st.set_value(lh, window, cx));
                            this.wb.style_indent.update(cx, |st, cx| st.set_value(ind, window, cx));
                            this.wb.style_spacing.update(cx, |st, cx| st.set_value(sp, window, cx));
                        }
                    }
                    cx.notify();
                })));
        }
        panel = panel.child(style_row)
            .child(wb_text(t, format!(
                "当前「{}」：{} · {:.1}pt · 行高 {:.2} · 缩进 {:.1}em · 段距 {:.0}pt · {}",
                current.label, current.font_family, current.font_size,
                current.line_height, current.first_line_indent_em, current.para_space_after,
                match current.align.as_str() {
                    "center" => "居中", "right" => "右对齐",
                    "justify" => "两端对齐", _ => "左对齐" })))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.style_font)))
                .child(div().w(px(90.0)).child(Input::new(&self.wb.style_size)))
                .child(div().w(px(90.0)).child(Input::new(&self.wb.style_line)))
                .child(div().w(px(90.0)).child(Input::new(&self.wb.style_indent)))
                .child(div().w(px(90.0)).child(Input::new(&self.wb.style_spacing))));
        let mut align_row = div().flex().gap(px(space::S2));
        for align in ["left", "center", "right", "justify"] {
            let a = align.to_string();
            align_row = align_row.child(btn(
                t, SharedString::from(format!("style-align-{align}")),
                match align { "left" => "左", "center" => "中",
                              "right" => "右", _ => "两端" },
                current.align == align)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let mut set = p.style_set();
                        if let Some(s) = set.styles.get_mut(this.wb.style_sel) {
                            s.align = a.clone();
                        }
                        this.status_msg = match p.save_style_set(&set) {
                            Ok(()) => format!("对齐：{a}"),
                            Err(e) => format!("{e}"),
                        };
                    }
                    cx.notify();
                })));
        }
        align_row = align_row.child(btn(t, "style-save", "保存样式集", true)
            .on_click(cx.listener(|this, _, _, cx| {
                let font = this.wb.style_font.read(cx).value().to_string();
                let parse = |e: &Entity<InputState>, d: f64| {
                    e.read(cx).value().trim().parse::<f64>().unwrap_or(d) };
                let (size, line, indent, spacing) = (
                    parse(&this.wb.style_size, 12.0), parse(&this.wb.style_line, 1.8),
                    parse(&this.wb.style_indent, 2.0), parse(&this.wb.style_spacing, 6.0));
                if let Some(p) = this.project.as_mut() {
                    let mut set = p.style_set();
                    if let Some(s) = set.styles.get_mut(this.wb.style_sel) {
                        if !font.trim().is_empty() { s.font_family = font.trim().into(); }
                        s.font_size = size as f32; s.line_height = line as f32;
                        s.first_line_indent_em = indent as f32;
                        s.para_space_after = spacing as f32;
                    }
                    this.status_msg = match p.save_style_set(&set) {
                        Ok(()) => "样式集已保存（随项目持久化）".into(),
                        Err(e) => format!("保存失败: {e}"),
                    };
                }
                cx.notify();
            })));
        panel = panel.child(align_row);
        // paragraph classification preview of current scene
        if let Some(sid) = &self.sel_scene {
            let body = p.read_scene_body(sid, "zh");
            let mut preview = div().flex().flex_col().gap(px(2.0));
            for para in store::split_paragraphs(&body).into_iter().take(12) {
                let kind = store::classify_paragraph(&para);
                let label = set.get(kind).map(|s| s.label.clone())
                    .unwrap_or_else(|| kind.into());
                preview = preview.child(wb_muted(t, format!(
                    "[{label}] {}", store::snippet(&para, 40))));
            }
            panel = panel.child(field_label(t, "当前场景段落语义识别预览"))
                .child(preview);
            // punctuation
            let report = store::normalize_punctuation(&body);
            panel = panel.child(section_title(t, "标点规范化 / 全半角提示"))
                .child(wb_text(t, if report.changes.is_empty() {
                    "当前场景无可规范化标点。".into()
                } else {
                    format!("可规范化：{}（...→……、--→——、中文后半角→全角）",
                            report.changes.join("、"))
                }))
                .child(wb_muted(t, format!("提示：{}{}",
                    report.unpaired.join("；"),
                    if report.width_issues.is_empty() { String::new() }
                    else { format!(" {}", report.width_issues.join("；")) })))
                .child(div().flex().flex_wrap().gap(px(space::S2))
                    .child(btn(t, "punct-apply", "规范化当前场景（先快照）", true)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.flush_pending();
                            if let (Some(sid), Some(p)) =
                                (this.sel_scene.clone(), this.project.as_mut()) {
                                this.status_msg = match p.apply_punctuation_normalize(&sid, "zh") {
                                    Ok(r) => format!("已规范化：{}（原稿已快照）",
                                        r.changes.join("、")),
                                    Err(e) => format!("{e}"),
                                };
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        })))
                    .child(btn(t, "pair-quotes", "选区加「」", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.wb_wrap_selection('「', window, cx);
                        })))
                    .child(btn(t, "pair-book", "选区加《》", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.wb_wrap_selection('《', window, cx);
                        })))
                    .child(btn(t, "pair-dquote", "选区加“”", false).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.wb_wrap_selection('“', window, cx);
                        }))));
            panel = panel.child(wb_muted(t,
                "自动配对只在点击按钮时作用于选区，不拦截输入法组字（IME 安全）。"));
        }
        // word-count config
        let cfg = p.word_count_config();
        panel = panel.child(section_title(t, "字数统计口径（与导出预览/清单一致）"))
            .child(wb_text(t, format!(
                "当前口径总字数 {}（中文字符{} · 英文单词{} · 标点{}）",
                p.total_words_cfg(),
                if cfg.count_cjk { "计" } else { "不计" },
                if cfg.count_latin_words { "计" } else { "不计" },
                if cfg.count_punct { "计" } else { "不计" })))
            .child(div().flex().gap(px(space::S2))
                .child(wb_toggle(t, "wc-cjk".into(), "中文字符", cfg.count_cjk)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wb_toggle_word_count(0, cx); })))
                .child(wb_toggle(t, "wc-latin".into(), "英文单词", cfg.count_latin_words)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wb_toggle_word_count(1, cx); })))
                .child(wb_toggle(t, "wc-punct".into(), "标点计入", cfg.count_punct)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wb_toggle_word_count(2, cx); }))));
        panel
    }

    fn wb_toggle_word_count(&mut self, which: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.project.as_mut() {
            let mut cfg = p.word_count_config();
            match which {
                0 => cfg.count_cjk = !cfg.count_cjk,
                1 => cfg.count_latin_words = !cfg.count_latin_words,
                _ => cfg.count_punct = !cfg.count_punct,
            }
            self.status_msg = match p.save_word_count_config(&cfg) {
                Ok(()) => format!("字数口径已更新，总字数 {}", p.total_words_cfg()),
                Err(e) => format!("{e}"),
            };
        }
        cx.notify();
    }

    fn wb_wrap_selection(&mut self, open: char, window: &mut Window,
                         cx: &mut Context<Self>) {
        self.flush_pending();
        let range = self.body_zh.read(cx).selected_range();
        let Some(close) = store::auto_pair_close(open) else { return };
        if let (Some(sid), Some(p)) = (self.sel_scene.clone(), self.project.as_mut()) {
            let body = p.read_scene_body(&sid, "zh");
            if range.start <= range.end && range.end <= body.len()
                && body.is_char_boundary(range.start)
                && body.is_char_boundary(range.end) {
                let mut new_body = body.clone();
                new_body.insert(range.end, close);
                new_body.insert(range.start, open);
                self.status_msg = match p.write_scene_body(&sid, "zh", &new_body) {
                    Ok(()) => format!("已配对 {open}…{close}"),
                    Err(e) => format!("{e}"),
                };
            } else {
                self.status_msg = "选区无效，请先在正文中选中文字".into();
            }
        }
        self.wb_reload_editor(window, cx);
        cx.notify();
    }

    // ---- R-18 goals & history ----
    fn wb_goals_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let progresses = p.goal_progresses(self.wb.session_start_secs, 0);
        let mut panel = card(t)
            .child(section_title(t, "写作目标 Goals（项目/章节/场景/会话/今日）"));
        if progresses.is_empty() {
            panel = panel.child(wb_muted(t, "尚未设置目标。在下方填字数保存。"));
        }
        for progress in &progresses {
            let pct = progress.percent.min(100) as f64;
            panel = panel.child(
                div().flex().flex_col().gap(px(2.0))
                    .child(wb_text(t, format!(
                        "{}：{}/{} 字（{}%）· 剩余 {} 字{}",
                        progress.label, progress.current, progress.target,
                        progress.percent, progress.remaining,
                        if progress.eta_date.is_empty() { String::new() }
                        else { format!(" · 预计完成 {}", progress.eta_date) })))
                    .child(div().h(px(8.0)).rounded(px(4.0)).bg(t.bg_app)
                        .child(div().h(px(8.0)).rounded(px(4.0)).bg(t.accent)
                            .w(px((pct * 4.0) as f32)))));
        }
        panel = panel
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.goal_project)))
                .child(div().flex_1().child(Input::new(&self.wb.goal_daily)))
                .child(div().flex_1().child(Input::new(&self.wb.goal_session))))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.goal_chapter)))
                .child(div().flex_1().child(Input::new(&self.wb.goal_scene)))
                .child(btn(t, "goal-save", "保存目标", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let parse = |e: &Entity<InputState>| {
                            e.read(cx).value().trim().parse::<i64>().unwrap_or(0) };
                        let values = [
                            ("project", String::new(), parse(&this.wb.goal_project)),
                            ("daily", String::new(), parse(&this.wb.goal_daily)),
                            ("session", String::new(), parse(&this.wb.goal_session)),
                            ("chapter", this.sel_chapter.clone().unwrap_or_default(),
                             parse(&this.wb.goal_chapter)),
                            ("scene", this.sel_scene.clone().unwrap_or_default(),
                             parse(&this.wb.goal_scene)),
                        ];
                        let mut saved = 0;
                        if let Some(p) = this.project.as_mut() {
                            for (kind, target, words) in values {
                                if words > 0 && (target.is_empty()
                                    || kind == "project" || kind == "daily"
                                    || kind == "session" || !target.is_empty()) {
                                    if p.set_goal(&store::WritingGoal {
                                        kind: kind.into(), scope_id: target.clone(),
                                        target: words, deadline: 0, paused: false,
                                    }).is_ok() {
                                        saved += 1;
                                    }
                                }
                            }
                        }
                        this.status_msg = format!("已保存 {saved} 个目标（重启恢复）");
                        cx.notify();
                    }))));
        // history heatmap
        let days = self.wb.heatmap_days;
        let history = p.writing_history(days as usize);
        let levels: Vec<u8> = store::heatmap_levels(&history, self.wb.heatmap_exact)
            .into_iter().flatten().map(|(_, _, level)| level).collect();
        let exact_any = history.iter().any(|d| d.has_exact);
        let approx_any = history.iter().any(|d| d.has_approx);
        panel = panel.child(section_title(t, "写作历史热力图（精确=保存事件口径 / 近似=快照口径）"))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "heat-7", "周视图", days == 7).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.heatmap_days = 7; cx.notify(); })))
                .child(btn(t, "heat-30", "月视图", days == 30).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.heatmap_days = 30; cx.notify(); })))
                .child(btn(t, "heat-exact", "精确口径", self.wb.heatmap_exact).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.heatmap_exact = true; cx.notify(); })))
                .child(btn(t, "heat-approx", "快照近似", !self.wb.heatmap_exact).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.heatmap_exact = false; cx.notify(); }))));
        if !exact_any && !approx_any {
            panel = panel.child(wb_muted(t,
                "暂无写作历史数据（无保存事件、无快照），如实显示为空，不伪造。开始写作保存后精确口径自动记录。"));
        } else if self.wb.heatmap_exact && !exact_any {
            panel = panel.child(wb_muted(t,
                "精确口径暂无数据（保存事件从 v0.9.1 起记录）；可切「快照近似」看历史。"));
        }
        let mut grid = div().flex().flex_wrap().gap(px(3.0));
        for (day, level) in history.iter().zip(levels.iter()) {
            let words = if self.wb.heatmap_exact { day.exact_words }
                        else { day.approx_words as i64 };
            let color = match level {
                0 => t.bg_app, 1 => t.bg_hover, 2 => t.blue,
                3 => t.accent, _ => t.green,
            };
            grid = grid.child(
                div().w(px(34.0)).h(px(32.0)).rounded(px(radius::SM)).bg(color)
                    .flex().items_center().justify_center()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary)
                    .child(format!("{}", words.max(0))));
        }
        panel = panel.child(grid)
            .child(wb_muted(t, format!(
                "每格一天（左旧右新，数字=净增字数）。今日精确 {} 字 · 近7日日均 {} 字。预计完成日期只在有精确日均时给出。",
                p.today_words(), p.daily_pace() as i64)));
        panel
    }
}

impl NovelStudio {
    // ---- R-25 check workbench ----
    fn wb_checks_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let cfg = p.check_rule_config();
        let mut panel = card(t)
            .child(section_title(t, "检查工作台 Check Workbench（规则目录/详情/批量/历史）"))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "check-run",
                           if self.wb.check_running { "检查中…" } else { "运行全部检查" }, true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        // v2.0.0: checks run on a worker thread with
                        // a read-only project handle; UI stays
                        // responsive, cancel checked between rule
                        // families, results poll back in render.
                        this.flush_pending();
                        if this.wb.check_running {
                            this.status_msg = "检查正在后台运行".into();
                            cx.notify();
                            return;
                        }
                        this.wb.check_cancel.store(false, Ordering::SeqCst);
                        let cancel = this.wb.check_cancel.clone();
                        let Some(dir) = this.project.as_ref().map(|p| p.dir.clone())
                        else { cx.notify(); return };
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (jtx, jrx) = std::sync::mpsc::channel();
                        this.check_rx = Some(rx);
                        this.job_rx = Some(jrx);
                        this.wb.check_running = true;
                        this.wb.check_progress = "检查后台运行中…".into();
                        this.job = Some(crate::v2::JobState::new("全部检查", 7));
                        std::thread::spawn(move || {
                            let mut state = crate::v2::JobState::new("全部检查", 7);
                            state.phase = crate::v2::JobPhase::Running;
                            let _ = jtx.send(state);
                            let result = store::Project::open_read_only(&dir)
                                .map(|p| {
                                    let jtx2 = jtx.clone();
                                    p.run_all_checks(&cancel, &mut |done, total, _label| {
                                        let mut st = crate::v2::JobState::new("全部检查", total);
                                        st.phase = crate::v2::JobPhase::Running;
                                        st.done = done;
                                        let _ = jtx2.send(st);
                                    })
                                })
                                .unwrap_or_else(|_| (Vec::new(), 0, true));
                            let mut done_state = crate::v2::JobState::new("全部检查", 7);
                            done_state.phase = if result.2 {
                                crate::v2::JobPhase::Cancelled
                            } else {
                                crate::v2::JobPhase::Done
                            };
                            done_state.done = 7;
                            done_state.message = format!("{} 条", result.0.len());
                            let _ = jtx.send(done_state);
                            let _ = tx.send(result);
                        });
                        cx.notify();
                    })))
                .child(btn(t, "check-cancel", "取消", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.check_cancel.store(true, Ordering::SeqCst);
                        this.status_msg = "已请求取消（后台线程在规则族间检查取消标志）".into();
                        cx.notify();
                    })))
                .child(btn(t, "check-group-rule", "按规则分组",
                           self.wb.check_group == "rule").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.check_group = "rule".into(); cx.notify(); })))
                .child(btn(t, "check-group-chapter", "按章节分组",
                           self.wb.check_group == "chapter").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.check_group = "chapter".into(); cx.notify(); })))
                .child(btn(t, "check-save-run", "保存本次摘要", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        let issues = this.wb.check_issues.clone();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.save_check_run(&issues, 0, "") {
                                Ok(_) => "检查摘要已保存，可与上次对比".into(),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "check-export", "导出检查报告", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        let issues = this.wb.check_issues.clone();
                        let group = this.wb.check_group.clone();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.export_check_report(&issues, &group) {
                                Ok(path) => format!("检查报告：{}", path.display()),
                                Err(e) => format!("导出失败: {e}"),
                            };
                        }
                        cx.notify();
                    }))));
        if !self.wb.check_progress.is_empty() {
            panel = panel.child(wb_muted(t, self.wb.check_progress.clone()));
        }
        // rule catalogue with switches/severity/example
        panel = panel.child(field_label(t, "规则目录（说明/严重级别/作用域/阈值/开关/示例）"));
        for def in RULE_CATALOG {
            let enabled = cfg.rule_enabled(def.id);
            let severity = cfg.severity_overrides.get(def.id)
                .cloned().unwrap_or_else(|| def.severity.into());
            let (rule_id, sev_next) = (def.id.to_string(), severity.clone());
            let rule_id2 = def.id.to_string();
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(wb_toggle(t, format!("rule-on-{}", def.id), def.label, enabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let mut cfg = p.check_rule_config();
                                toggle_rule(&mut cfg, &rule_id);
                                let _ = p.save_check_rule_config(&cfg);
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("rule-sev-{}", def.id)),
                               severity_label(&severity), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let next = match sev_next.as_str() {
                                "info" => "warning", "warning" => "error",
                                _ => "info" };
                            if let Some(p) = this.project.as_mut() {
                                let mut cfg = p.check_rule_config();
                                cfg.severity_overrides.insert(
                                    rule_id2.clone(), next.into());
                                let _ = p.save_check_rule_config(&cfg);
                                this.status_msg = format!("严重级别：{}", severity_label(next));
                            }
                            cx.notify();
                        })))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .child(format!("{}｜作用域 {}｜阈值 {}｜例：{}",
                            def.description, def.scope, def.threshold, def.example))),
            );
        }
        // thresholds for new rules
        panel = panel.child(div().flex().flex_wrap().gap(px(space::S2))
            .child(wb_muted(t, format!(
                "阈值：缺摘要≥{}字 · 未翻译≥{}字 · 重复段落≥{}字 · 标点异常≥{}处（Settings 规则配置同步）",
                cfg.synopsis_min_words, cfg.untranslated_min_words,
                cfg.duplicate_min_chars, cfg.punctuation_min_issues)))
            .child(btn(t, "thr-dup", "重复段落阈值轮换", false).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let mut cfg = p.check_rule_config();
                        cfg.duplicate_min_chars = match cfg.duplicate_min_chars {
                            30 => 50, 50 => 20, _ => 30 };
                        let _ = p.save_check_rule_config(&cfg);
                    }
                    cx.notify();
                }))));
        // batch actions
        let selected_count = self.wb.check_selected.len();
        panel = panel.child(div().flex().flex_wrap().gap(px(space::S2))
            .child(wb_text(t, format!("已选 {selected_count} 条")))
            .child(btn(t, "check-batch-once", "批量忽略一次", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wb_batch_feedback(FeedbackKind::Once, cx); })))
            .child(btn(t, "check-batch-kind", "批量忽略此类", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wb_batch_feedback(FeedbackKind::Kind, cx); })))
            .child(btn(t, "check-batch-fp", "批量标误报", false).on_click(
                cx.listener(|this, _, _, cx| {
                    this.wb_batch_feedback(FeedbackKind::FalsePositive, cx); })))
            .child(btn(t, "check-batch-cancel", "批量取消忽略", false).on_click(
                cx.listener(|this, _, _, cx| {
                    let issues = this.wb_selected_issues();
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.batch_cancel_feedback(&issues) {
                            Ok(n) => format!("已取消 {n} 条忽略/误报"),
                            Err(e) => format!("{e}"),
                        };
                    }
                    cx.notify();
                }))));
        // grouped issues
        let groups = group_work_issues(&self.wb.check_issues, &self.wb.check_group);
        for (group, items) in groups {
            panel = panel.child(section_title(t,
                &format!("{group}（{}）", items.len())));
            for w in items.into_iter().take(60) {
                let idx = self.wb.check_issues.iter()
                    .position(|x| std::ptr::eq(x, w)).unwrap_or(0);
                let fp = crate::checks::issue_key(&w.issue).fingerprint;
                let checked = self.wb.check_selected.contains(&fp);
                let (fp2, jump) = (fp.clone(), w.issue.clone());
                panel = panel.child(
                    div().flex().items_center().gap(px(space::S2))
                        .child(wb_toggle(t, format!("check-sel-{idx}"), "", checked)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.wb.check_selected.contains(&fp2) {
                                    this.wb.check_selected.retain(|k| k != &fp2);
                                } else { this.wb.check_selected.push(fp2.clone()); }
                                cx.notify();
                            })))
                        .child(div().flex_1()
                            .id(SharedString::from(format!("check-row-{idx}")))
                            .cursor_pointer()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .hover(|s| s.text_color(t.text_primary))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.wb.check_detail = Some(idx);
                                cx.notify();
                            }))
                            .child(format!("[{}] {}", severity_label(&w.severity),
                                           w.issue.message)))
                        .child(btn(t, SharedString::from(format!("check-jump-{idx}")),
                                   "定位", false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.goto_issue(&jump, window, cx);
                                cx.notify();
                            }))),
                );
            }
        }
        // detail panel
        if let Some(idx) = self.wb.check_detail {
            if let Some(w) = self.wb.check_issues.get(idx) {
                let suggestion = w.suggestion.clone();
                panel = panel.child(card(t)
                    .child(section_title(t, "问题详情（建议只可复制，不自动改稿）"))
                    .child(wb_text(t, w.issue.message.clone()))
                    .child(wb_muted(t, format!("出处片段：{}", w.excerpt)))
                    .child(wb_muted(t, format!("规则依据：{}", w.basis)))
                    .child(wb_muted(t, format!("涉及实体：{}",
                        if w.entities.is_empty() { "—".into() }
                        else { w.entities.join("、") })))
                    .child(wb_text(t, format!("建议修复：{}", w.suggestion)))
                    .child(btn(t, "check-copy-fix", "复制建议", true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(
                                ClipboardItem::new_string(suggestion.clone()));
                            this.status_msg = "建议已复制到剪贴板（未自动改稿）".into();
                            cx.notify();
                        }))));
            }
        }
        // AI checks separate
        let connected = self.ollama_model().is_some();
        let model = self.ollama_model().unwrap_or_default();
        panel = panel.child(section_title(t, "AI 深度检查（与本地规则分离）"))
            .child(wb_muted(t, crate::checks::ai_check_unavailable_note(connected, &model)))
            .child(btn(t, "check-ai-run", "运行 AI 检查（当前场景）", false).on_click(
                cx.listener(|this, _, _, cx| { this.wb_run_ai_check(cx); })));
        for w in &self.wb.ai_check_issues {
            panel = panel.child(wb_text(t, format!(
                "[AI · {} · 置信度 {}] {}",
                w.model,
                if w.confidence.is_empty() { "未提供" } else { &w.confidence },
                w.issue.message)));
        }
        // history compare
        let runs = p.check_runs(5);
        if runs.len() >= 2 {
            let cmp = crate::checks::compare_check_runs(&runs[1], &runs[0]);
            panel = panel.child(section_title(t, "检查历史对比（上次 → 本次）"))
                .child(wb_muted(t, format!("{} → {}",
                    runs[1].describe(), runs[0].describe())))
                .child(wb_text(t, cmp.iter()
                    .map(|(r, b, a, d)| format!("{} {b}→{a}（{d:+}）", rule_label(r)))
                    .collect::<Vec<_>>().join(" · ")));
        } else if runs.len() == 1 {
            panel = panel.child(wb_muted(t, format!(
                "检查历史：{}（再保存一次即可对比）", runs[0].describe())));
        }
        panel
    }

    fn wb_selected_issues(&self) -> Vec<CheckIssue> {
        self.wb.check_issues.iter()
            .filter(|w| self.wb.check_selected.contains(
                &crate::checks::issue_key(&w.issue).fingerprint))
            .map(|w| w.issue.clone()).collect()
    }

    fn wb_batch_feedback(&mut self, kind: FeedbackKind, cx: &mut Context<Self>) {
        let issues = self.wb_selected_issues();
        if issues.is_empty() {
            self.status_msg = "先勾选要批量处理的问题".into();
            cx.notify();
            return;
        }
        if let Some(p) = self.project.as_mut() {
            self.status_msg = match p.batch_check_feedback(&issues, kind, "") {
                Ok(n) => {
                    let fps: Vec<String> = issues.iter()
                        .map(|i| crate::checks::issue_key(i).fingerprint).collect();
                    self.wb.check_issues.retain(|w| !fps.contains(
                        &crate::checks::issue_key(&w.issue).fingerprint));
                    self.wb.check_selected.clear();
                    format!("已{} {n} 条", kind.label())
                }
                Err(e) => format!("{e}"),
            };
        }
        cx.notify();
    }

    fn wb_run_ai_check(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.ollama_model() else {
            self.status_msg = crate::checks::ai_check_unavailable_note(false, "");
            cx.notify();
            return;
        };
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_ai_allowed() {
                self.status_msg = format!("{e}");
                cx.notify();
                return;
            }
        }
        let Some(sid) = self.sel_scene.clone() else {
            self.status_msg = "先选中一个场景".into();
            cx.notify();
            return;
        };
        let body = self.project.as_ref()
            .map(|p| p.read_scene_body(&sid, "zh")).unwrap_or_default();
        let prompt = format!(
            "你是小说编辑。检查下面场景的人物一致性、时间线、伏笔与语言问题，\
             每条一行以「- 」开头，末尾标注（置信度 0.x）。没有问题就只写「未发现问题」。\n\n{body}");
        let addr = self.ollama_addr.clone();
        let binding = self.project.as_ref()
            .map(|p| p.binding_for_task("check")).unwrap_or_else(|| ai::TaskBinding::new("check"));
        let model2 = if binding.model.is_empty() { model.clone() } else { binding.model.clone() };
        self.wb.privacy_text = ai::PrivacyPreview::new(
            &format!("本机 Ollama {addr}"), &model2, &prompt,
            "当前场景", vec!["场景正文".into()]).describe();
        self.status_msg = "AI 检查中…".into();
        let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
        std::thread::spawn(move || {
            let result = ai::generate_at_options(&addr, &model2, &prompt,
                binding.timeout_secs, Some(binding.temperature),
                Some(binding.context_limit))
                .map_err(|e| format!("{e}"));
            let _ = tx.send(result);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(120)).await;
                match rx.try_recv() {
                    Ok(result) => {
                        let _ = this.update(cx, |this, cx| {
                            match result {
                                Ok(text) => {
                                    this.wb.ai_check_issues =
                                        crate::checks::parse_ai_check_issues(
                                            &text, &model, "");
                                    this.status_msg = format!(
                                        "AI 检查完成：{} 条（与本地规则分离）",
                                        this.wb.ai_check_issues.len());
                                }
                                Err(e) => {
                                    let kind = ai::classify_ai_failure(&e);
                                    this.wb.failure_text = kind.fix_suggestion(
                                        &this.ollama_addr.clone(), &model);
                                    this.status_msg = format!(
                                        "AI 检查失败[{}]: {e}", kind.label());
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(_) => break,
                }
            }
        }).detach();
        cx.notify();
    }
}

fn toggle_rule(cfg: &mut crate::checks::CheckRuleConfig, rule: &str) {
    match rule {
        "term" => cfg.term_enabled = !cfg.term_enabled,
        "translation" => cfg.translation_enabled = !cfg.translation_enabled,
        "character" => cfg.character_enabled = !cfg.character_enabled,
        "world" => cfg.world_enabled = !cfg.world_enabled,
        "timeline" => cfg.timeline_enabled = !cfg.timeline_enabled,
        "dep" => cfg.dep_enabled = !cfg.dep_enabled,
        "synopsis" => cfg.synopsis_enabled = !cfg.synopsis_enabled,
        "annotation" => cfg.annotation_enabled = !cfg.annotation_enabled,
        "untranslated" => cfg.untranslated_enabled = !cfg.untranslated_enabled,
        "entity-ref" => cfg.entity_ref_enabled = !cfg.entity_ref_enabled,
        "foreshadow" => cfg.foreshadow_enabled = !cfg.foreshadow_enabled,
        "duplicate-para" => cfg.duplicate_para_enabled = !cfg.duplicate_para_enabled,
        "punctuation" => cfg.punctuation_enabled = !cfg.punctuation_enabled,
        _ => {}
    }
}

impl NovelStudio {
    // ---- R-27–R-30 AI depth ----
    fn wb_ai_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let mut panel = card(t)
            .child(section_title(t, "AI 深度（多候选/模型管理/提示词实验/评测/混合检索/边界）"))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(wb_toggle(t, "ai-disable".into(), "项目级禁用 AI", p.ai_disabled())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let next = !p.ai_disabled();
                            this.status_msg = match p.set_ai_disabled(next) {
                                Ok(()) => if next {
                                    "已禁用本项目 AI（本地规则模式：检查/词法检索/统计/导出照常）".into()
                                } else { "已启用本项目 AI".into() },
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(wb_text(t, format!("可读范围：{}", p.ai_read_scope().label()))));
        let mut scope_row = div().flex().gap(px(space::S2));
        for (scope, label) in [(ai::AiReadScope::Selection, "仅选中文本"),
                               (ai::AiReadScope::Scene, "当前场景"),
                               (ai::AiReadScope::Project, "项目资料")] {
            scope_row = scope_row.child(btn(
                t, SharedString::from(format!("ai-scope-{}", scope.id())),
                label, p.ai_read_scope() == scope)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        let _ = p.set_ai_read_scope(scope);
                    }
                    cx.notify();
                })));
        }
        panel = panel.child(scope_row)
            .child(wb_muted(t, "仅本地规则模式说明：禁用 AI 或未连接 Ollama 时，本地检查、词法检索、统计、导出全部照常；AI 功能明确标不可用，不伪造结果。"));
        if !self.wb.privacy_text.is_empty() {
            panel = panel.child(wb_text(t, format!("隐私面板：{}", self.wb.privacy_text)));
        }
        if !self.wb.failure_text.is_empty() {
            let fix = self.wb.failure_text.clone();
            panel = panel.child(div().flex().gap(px(space::S2)).items_center()
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.amber).child(format!("失败修复建议：{fix}")))
                .child(btn(t, "ai-copy-fix", "复制修复建议", false).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(fix.clone()));
                        this.status_msg = "修复建议已复制".into();
                        cx.notify();
                    }))));
        }
        panel = panel.child(self.wb_candidates_section(t, cx));
        panel = panel.child(self.wb_models_section(t, cx));
        panel = panel.child(self.wb_prompt_section(t, cx));
        panel = panel.child(self.wb_eval_section(t, cx));
        panel = panel.child(self.wb_rag_section(t, cx));
        panel = panel.child(self.wb_style_cards_section(t, cx));
        panel
    }

    fn wb_candidates_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let mut section = card(t)
            .child(section_title(t, "多候选改写（2–4 并排/独立采纳拒绝重生成/部分段落采纳）"))
            .child(wb_muted(t, "在稿件页选中文字后生成；候选不改稿，采纳前自动快照、偏移漂移拒绝错位替换。"))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.cand_instruction)))
                .child(btn(t, "cand-count",
                           format!("候选数 {}", self.wb.cand_count), false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.cand_count = match this.wb.cand_count {
                            2 => 3, 3 => 4, _ => 2 };
                        cx.notify();
                    })))
                .child(btn(t, "cand-gen",
                           if self.wb.cand_busy { "生成中…" } else { "生成候选" }, true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.wb.cand_busy { this.wb_generate_candidates(cx); }
                        cx.notify();
                    }))));
        let group = if self.wb.cand_group.is_empty() { None }
                    else { Some(self.wb.cand_group.as_str()) };
        let candidates = p.candidates(group);
        let pending: Vec<_> = candidates.iter()
            .filter(|c| c.status == "pending" || c.status == "adopted").collect();
        if let Some(first) = pending.first() {
            section = section.child(wb_text(t, format!(
                "原文：{}", store::snippet(&first.original, 120))));
        }
        let mut row = div().flex().gap(px(space::S2));
        for c in pending.iter().take(4) {
            let cid = c.id.clone();
            let (cid2, cid3, cid4) = (cid.clone(), cid.clone(), cid.clone());
            let paras = c.paragraphs();
            let mut col = div().flex_1().flex().flex_col().gap(px(space::S1))
                .p(px(space::S2)).rounded(px(radius::MD)).bg(t.bg_app)
                .child(wb_muted(t, c.describe()))
                .child(wb_text(t, store::snippet(&c.candidate, 300)))
                .child(wb_muted(t, format!("原因：{} · 引用：{}",
                    if c.reason.is_empty() { "—" } else { &c.reason },
                    if c.citations.is_empty() { "—" } else { &c.citations })));
            if c.status == "pending" {
                col = col.child(div().flex().flex_wrap().gap(px(space::S1))
                    .child(btn(t, SharedString::from(format!("cand-adopt-{cid}")), "采纳", true)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.adopt_candidate(&cid, &[]) {
                                    Ok(_) => "已采纳（采纳前已快照，可回退）".into(),
                                    Err(e) => format!("采纳拒绝: {e}"),
                                };
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("cand-reject-{cid2}")), "拒绝", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.reject_candidate(&cid2);
                                this.status_msg = "候选已拒绝".into();
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("cand-regen-{cid3}")), "重生成", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.reject_candidate(&cid3);
                            }
                            this.wb_generate_candidates(cx);
                            cx.notify();
                        }))));
                for (pi, para) in paras.iter().enumerate().take(4) {
                    let cid_p = cid4.clone();
                    col = col.child(btn(
                        t, SharedString::from(format!("cand-para-{cid_p}-{pi}")),
                        format!("只采纳第{}段：{}", pi + 1, store::snippet(para, 18)),
                        false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.adopt_candidate(&cid_p, &[pi]) {
                                    Ok(_) => format!("已采纳第{}段", pi + 1),
                                    Err(e) => format!("采纳拒绝: {e}"),
                                };
                            }
                            this.wb_reload_editor(window, cx);
                            cx.notify();
                        })));
                }
            } else {
                col = col.child(btn(
                    t, SharedString::from(format!("cand-rollback-{cid}")),
                    "回退采纳", false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.rollback_candidate(&cid) {
                                Ok(_) => "已回退到采纳前原文".into(),
                                Err(e) => format!("回退失败: {e}"),
                            };
                        }
                        this.wb_reload_editor(window, cx);
                        cx.notify();
                    })));
            }
            row = row.child(col);
        }
        section.child(row)
    }

    fn wb_generate_candidates(&mut self, cx: &mut Context<Self>) {
        self.flush_pending();
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_ai_allowed() {
                self.status_msg = format!("{e}");
                cx.notify();
                return;
            }
        }
        let body = self.body_zh.read(cx).value().to_string();
        let range = self.body_zh.read(cx).selected_range();
        if range.start >= range.end || range.end > body.len() {
            self.status_msg = "请先在稿件页中文正文中选中要改写的文字".into();
            cx.notify();
            return;
        }
        let original = body[range.start..range.end].to_string();
        let instruction = self.wb.cand_instruction.read(cx).value().to_string();
        let Some(sid) = self.sel_scene.clone() else { return };
        let binding = self.project.as_ref()
            .map(|p| p.binding_for_task("rewrite"))
            .unwrap_or_else(|| ai::TaskBinding::new("rewrite"));
        let remote = ai::RemoteConfig::load(&data_root());
        let model = if remote.enabled { remote.model.clone() }
            else if !binding.model.is_empty() { binding.model.clone() }
            else { self.ollama_model().unwrap_or_default() };
        if model.is_empty() {
            self.wb.failure_text = ai::AiFailureKind::NotConnected
                .fix_suggestion(&self.ollama_addr, &self.embed_model);
            self.status_msg = "AI 不可用：未连接 Ollama 且远程端点未开启（默认关）。本地规则功能不受影响。".into();
            cx.notify();
            return;
        }
        let mut prompt = format!(
            "你是小说编辑。按要求改写选中文字，只输出改写后文字，不要解释。\n要求：{}\n原文：{original}",
            if instruction.trim().is_empty() { "更凝练，保留意象与人称" }
            else { instruction.trim() });
        let mut includes = vec!["选中文本".to_string()];
        if let (Some(card_id), Some(p)) = (&self.wb.style_card_sel, &self.project) {
            if let Some(card) = p.style_cards().into_iter().find(|c| &c.id == card_id) {
                prompt.push_str(&format!("\n{}", ai::style_card_prompt(&card)));
                includes.push(format!("写法样本卡「{}」", card.name));
            }
        }
        let citations = self.wb.rag_results.iter().take(3)
            .map(|c| format!("[{}] {}", c.title, c.snippet))
            .collect::<Vec<_>>().join("\n");
        if self.project.as_ref().map(|p| p.ai_read_scope())
            == Some(ai::AiReadScope::Project) && !citations.is_empty() {
            prompt.push_str(&format!("\n参考资料（引用时标注来源）：\n{citations}"));
            includes.push("检索引用".into());
        }
        let destination = if remote.enabled {
            format!("远程端点 {}", remote.base_url)
        } else { format!("本机 Ollama {}", self.ollama_addr) };
        self.wb.privacy_text = ai::PrivacyPreview::new(
            &destination, &model, &prompt,
            self.project.as_ref().map(|p| p.ai_read_scope().label()).unwrap_or(""),
            includes).describe();
        let temps = match ai::candidate_temperatures(self.wb.cand_count) {
            Ok(v) => v, Err(e) => { self.status_msg = format!("{e}"); return; }
        };
        self.wb.cand_busy = true;
        self.status_msg = format!("生成 {} 个候选（{model}）…", temps.len());
        let addr = self.ollama_addr.clone();
        let group = store::new_id("grp");
        self.wb.cand_group = group.clone();
        let (tx, rx) = std::sync::mpsc::channel::<Vec<(f64, u128, Result<String, String>)>>();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            for temp in temps {
                let started = std::time::Instant::now();
                let result = if remote.enabled {
                    ai::generate_remote(&remote, &prompt, temp, binding.timeout_secs)
                } else {
                    ai::generate_at_options(&addr, &model, &prompt,
                        binding.timeout_secs, Some(temp), Some(binding.context_limit))
                }.map_err(|e| format!("{e}"));
                out.push((temp, started.elapsed().as_millis(), result));
            }
            let _ = tx.send(out);
        });
        let (sid2, original2, citations2, group2) =
            (sid, original.clone(), citations.clone(), group);
        let (start, end) = (range.start as i64, range.end as i64);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150)).await;
                match rx.try_recv() {
                    Ok(results) => {
                        let _ = this.update(cx, |this, cx| {
                            this.wb.cand_busy = false;
                            let mut recorded = 0;
                            let mut last_err = String::new();
                            for (temp, elapsed, result) in results {
                                match result {
                                    Ok(text) => {
                                        let candidate = ai::AiCandidate {
                                            group_id: group2.clone(),
                                            scene_id: sid2.clone(), lang: "zh".into(),
                                            sel_start: start, sel_end: end,
                                            original: original2.clone(),
                                            candidate: text.clone(),
                                            model: this.ollama_model()
                                                .unwrap_or_else(|| "remote".into()),
                                            prompt_id: "multi-candidate".into(),
                                            prompt_version: "1.0".into(),
                                            temperature: temp,
                                            elapsed_ms: elapsed as i64,
                                            tokens_est: ai::estimate_tokens(&text) as i64,
                                            citations: citations2.clone(),
                                            ..Default::default()
                                        };
                                        if let Some(p) = this.project.as_mut() {
                                            if p.record_candidate(&candidate).is_ok() {
                                                recorded += 1;
                                            }
                                        }
                                    }
                                    Err(e) => last_err = e,
                                }
                            }
                            if recorded > 0 {
                                this.status_msg = format!(
                                    "已生成 {recorded} 个候选（未改稿，逐个采纳/拒绝）");
                            } else {
                                let kind = ai::classify_ai_failure(&last_err);
                                this.wb.failure_text = kind.fix_suggestion(
                                    &this.ollama_addr.clone(), "");
                                this.status_msg = format!(
                                    "候选生成失败[{}]: {last_err}", kind.label());
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(_) => break,
                }
            }
        }).detach();
        cx.notify();
    }

    fn wb_models_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let remote = ai::RemoteConfig::load(&data_root());
        let mut section = card(t)
            .child(section_title(t, "模型管理（本机 Ollama/任务绑定/远程端点默认关）"))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "model-refresh", "检测本机模型", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let addr = this.ollama_addr.clone();
                        this.wb.model_note = "检测中…".into();
                        let (tx, rx) = std::sync::mpsc::channel::<
                            Result<Vec<ai::ModelInfo>, String>>();
                        std::thread::spawn(move || {
                            let _ = tx.send(ai::list_models_detailed_at(&addr)
                                .map_err(|e| format!("{e}")));
                        });
                        cx.spawn(async move |this, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(120)).await;
                                match rx.try_recv() {
                                    Ok(result) => {
                                        let _ = this.update(cx, |this, cx| {
                                            match result {
                                                Ok(models) => {
                                                    this.wb.model_note = format!(
                                                        "检测完成：{} 个模型", models.len());
                                                    this.wb.model_infos = models;
                                                }
                                                Err(e) => {
                                                    let kind = ai::classify_ai_failure(&e);
                                                    this.wb.failure_text = kind
                                                        .fix_suggestion(
                                                            &this.ollama_addr.clone(),
                                                            &this.embed_model.clone());
                                                    this.wb.model_note = format!(
                                                        "未连接[{}]: {e}", kind.label());
                                                }
                                            }
                                            cx.notify();
                                        });
                                        break;
                                    }
                                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                                    Err(_) => break,
                                }
                            }
                        }).detach();
                        cx.notify();
                    })))
                .child(wb_muted(t, if self.wb.model_note.is_empty() {
                    format!("Ollama 地址 {}（Settings 可改）", self.ollama_addr)
                } else { self.wb.model_note.clone() })));
        for m in &self.wb.model_infos {
            section = section.child(wb_text(t, format!(
                "{} · {} {} · 上下文 {} · {:.1}GB · 可用{} · 上次检测 {}",
                m.name, m.parameter_size, m.quantization,
                if m.context_length > 0 { m.context_length.to_string() }
                else { "未报告".into() },
                m.size_bytes as f64 / 1e9,
                if m.available { "✓" } else { "✗" },
                format_time(m.last_checked))));
        }
        // task bindings
        let bindings = p.task_bindings();
        let mut task_row = div().flex().flex_wrap().gap(px(space::S2));
        for (i, task) in ai::AI_TASKS.iter().enumerate() {
            task_row = task_row.child(btn(
                t, SharedString::from(format!("bind-task-{i}")),
                ai::ai_task_label(task), self.wb.binding_task == i)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.wb.binding_task = i;
                    if let Some(p) = &this.project {
                        let b = p.binding_for_task(ai::AI_TASKS[i]);
                        this.wb.binding_model.update(cx, |s, cx| {
                            s.set_value(b.model.clone(), window, cx) });
                        this.wb.binding_temp.update(cx, |s, cx| {
                            s.set_value(b.temperature.to_string(), window, cx) });
                    }
                    cx.notify();
                })));
        }
        section = section.child(task_row)
            .child(wb_muted(t, bindings.iter().map(|b| format!(
                "{}={}({:.1})", ai::ai_task_label(&b.task),
                if b.model.is_empty() { "默认" } else { &b.model }, b.temperature))
                .collect::<Vec<_>>().join(" · ")))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.binding_model)))
                .child(div().w(px(110.0)).child(Input::new(&self.wb.binding_temp)))
                .child(btn(t, "bind-save", "保存绑定", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let task = ai::AI_TASKS[this.wb.binding_task];
                        let model = this.wb.binding_model.read(cx).value().to_string();
                        let temp = this.wb.binding_temp.read(cx).value()
                            .trim().parse::<f64>().unwrap_or(0.7);
                        if let Some(p) = this.project.as_mut() {
                            let mut b = p.binding_for_task(task);
                            b.model = model.trim().into();
                            b.temperature = temp;
                            this.status_msg = match p.save_task_binding(&b) {
                                Ok(()) => format!("{}绑定已保存", ai::ai_task_label(task)),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    }))));
        // remote endpoint
        section = section.child(section_title(t, "远程 OpenAI 兼容端点（默认关）"))
            .child(wb_muted(t, "⚠ 隐私警告：开启后，发送内容将离开本机发往你配置的端点。密钥只存本机数据目录 ai-remote.json（0600），不入项目文件/日志/argv；未显式开启永不联网。本版无 TLS，https 端点会被拒绝（不降级明文）。"))
            .child(wb_text(t, remote.endpoint_label()))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.remote_url)))
                .child(div().w(px(180.0)).child(Input::new(&self.wb.remote_model)))
                .child(div().w(px(220.0)).child(Input::new(&self.wb.remote_key))))
            .child(div().flex().gap(px(space::S2))
                .child(wb_toggle(t, "remote-enable".into(), "启用远程端点",
                                 self.wb.remote_enabled)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wb.remote_enabled = !this.wb.remote_enabled;
                        cx.notify();
                    })))
                .child(btn(t, "remote-save", "保存远程配置", true).on_click(
                    cx.listener(|this, _, window, cx| {
                        let mut cfg = ai::RemoteConfig::load(&data_root());
                        cfg.enabled = this.wb.remote_enabled;
                        let url = this.wb.remote_url.read(cx).value().to_string();
                        let model = this.wb.remote_model.read(cx).value().to_string();
                        let key = this.wb.remote_key.read(cx).value().to_string();
                        if !url.trim().is_empty() { cfg.base_url = url.trim().into(); }
                        if !model.trim().is_empty() { cfg.model = model.trim().into(); }
                        if !key.trim().is_empty() { cfg.api_key = key.trim().into(); }
                        this.status_msg = match cfg.validate()
                            .and_then(|()| cfg.save(&data_root())) {
                            Ok(()) => {
                                this.wb.remote_key.update(cx, |s, cx| {
                                    s.set_value(String::new(), window, cx) });
                                format!("远程配置已保存（{}）", cfg.endpoint_label())
                            }
                            Err(e) => format!("远程配置无效: {e}"),
                        };
                        cx.notify();
                    }))));
        section
    }

    fn wb_prompt_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let experiments = p.prompt_experiments();
        let mut section = card(t)
            .child(section_title(t, "提示词实验台（版本历史/A-B 对比/变量示例/任务模板）"))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.prompt_name)))
                .child(div().flex_1().child(Input::new(&self.wb.prompt_vars))))
            .child(Textarea::new(&self.wb.prompt_body))
            .child(div().flex().gap(px(space::S2))
                .child(btn(t, "prompt-save", "保存为新版本（改写任务）", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let name = this.wb.prompt_name.read(cx).value().to_string();
                        let vars = this.wb.prompt_vars.read(cx).value().to_string();
                        let body = this.wb.prompt_body.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.save_prompt_experiment(
                                name.trim(), "rewrite", &body, vars.trim()) {
                                Ok(e) => format!("模板「{}」v{} 已保存", e.name, e.version),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "prompt-preview", "变量填充预览", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        let body = this.wb.prompt_body.read(cx).value().to_string();
                        let vars = this.wb.prompt_vars.read(cx).value().to_string();
                        this.status_msg = format!("预览：{}",
                            store::snippet(&ai::fill_prompt_variables(&body, &vars), 120));
                        cx.notify();
                    }))));
        for exp in experiments.iter().take(12) {
            let (body, vars) = (exp.body.clone(), exp.variables.clone());
            let (body_b, vars_b) = (body.clone(), vars.clone());
            section = section.child(div().flex().items_center().gap(px(space::S2))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("「{}」v{} · {} · {}",
                        exp.name, exp.version, ai::ai_task_label(&exp.task),
                        store::snippet(&exp.body, 40))))
                .child(btn(t, SharedString::from(format!("prompt-a-{}", exp.id)), "设为 A", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wb.prompt_ab.0 = ai::fill_prompt_variables(&body, &vars);
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("prompt-b-{}", exp.id)), "设为 B", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wb.prompt_ab.1 = ai::fill_prompt_variables(&body_b, &vars_b);
                        cx.notify();
                    }))));
        }
        if !self.wb.prompt_ab.0.is_empty() || !self.wb.prompt_ab.1.is_empty() {
            section = section.child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(wb_text(t,
                    format!("A：{}", store::snippet(&self.wb.prompt_ab.0, 200)))))
                .child(div().flex_1().child(wb_text(t,
                    format!("B：{}", store::snippet(&self.wb.prompt_ab.1, 200))))))
                .child(btn(t, "prompt-ab-run", "A/B 各生成一次对比", true).on_click(
                    cx.listener(|this, _, _, cx| { this.wb_run_prompt_ab(cx); })));
        }
        section
    }

    fn wb_run_prompt_ab(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.ollama_model() else {
            self.status_msg = "A/B 对比不可用：未连接 Ollama（不伪造输出）".into();
            cx.notify();
            return;
        };
        let (a, b) = self.wb.prompt_ab.clone();
        let addr = self.ollama_addr.clone();
        let model2 = model.clone();
        self.status_msg = "A/B 生成中…".into();
        let (tx, rx) = std::sync::mpsc::channel::<(Result<String, String>, Result<String, String>)>();
        std::thread::spawn(move || {
            let ra = ai::generate_at_timeout(&addr, &model2, &a, 300)
                .map_err(|e| format!("{e}"));
            let rb = ai::generate_at_timeout(&addr, &model2, &b, 300)
                .map_err(|e| format!("{e}"));
            let _ = tx.send((ra, rb));
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150)).await;
                match rx.try_recv() {
                    Ok((ra, rb)) => {
                        let _ = this.update(cx, |this, cx| {
                            this.status_msg = format!(
                                "A 输出：{} ｜ B 输出：{}",
                                store::snippet(&ra.unwrap_or_else(|e| format!("失败 {e}")), 80),
                                store::snippet(&rb.unwrap_or_else(|e| format!("失败 {e}")), 80));
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(_) => break,
                }
            }
        }).detach();
        cx.notify();
    }

    fn wb_eval_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let runs = p.eval_runs(5);
        let mut section = card(t)
            .child(section_title(t, "离线评测看板（固定评测集/保存/指标对比）"))
            .child(wb_muted(t, format!("评测集 {} 例：{}。无模型时明确不可用，不伪造分数。",
                ai::EVAL_CASES.len(),
                ai::EVAL_CASES.iter().map(|c| c.category)
                    .collect::<Vec<_>>().join("/"))))
            .child(btn(t, "eval-run",
                       if self.wb.eval_busy { "评测中…" } else { "一键运行评测" }, true)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.wb.eval_busy { this.wb_run_eval(cx); }
                    cx.notify();
                })));
        for r in &self.wb.eval_results {
            section = section.child(wb_text(t, format!(
                "{} [{}] {} — {}",
                if r.passed { "✓" } else { "✗" }, r.category, r.detail,
                store::snippet(&r.output_snippet, 60))));
        }
        for run in &runs {
            section = section.child(wb_muted(t, run.describe()));
        }
        if runs.len() >= 2 {
            section = section.child(wb_text(t, format!(
                "指标对比：上次 {:.0}% → 本次 {:.0}%（模型 {} → {}）",
                runs[1].pass_rate() * 100.0, runs[0].pass_rate() * 100.0,
                runs[1].model, runs[0].model)));
        }
        section
    }

    fn wb_run_eval(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.ollama_model() else {
            self.status_msg = "评测不可用：未连接 Ollama（不伪造分数，未保存）".into();
            self.wb.failure_text = ai::AiFailureKind::NotConnected
                .fix_suggestion(&self.ollama_addr, &self.embed_model);
            cx.notify();
            return;
        };
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_ai_allowed() {
                self.status_msg = format!("{e}");
                cx.notify();
                return;
            }
        }
        self.wb.eval_busy = true;
        self.status_msg = format!("评测运行中（{model}，{} 例）…", ai::EVAL_CASES.len());
        let addr = self.ollama_addr.clone();
        let model2 = model.clone();
        let (tx, rx) = std::sync::mpsc::channel::<Vec<ai::EvalResult>>();
        std::thread::spawn(move || {
            let results = ai::EVAL_CASES.iter().map(|case| {
                match ai::generate_at_options(&addr, &model2, case.prompt,
                                              300, Some(0.0), None) {
                    Ok(text) => ai::score_eval_case(case, &text),
                    Err(e) => ai::EvalResult {
                        case_id: case.id.into(), category: case.category.into(),
                        passed: false, detail: format!("生成失败: {e}"),
                        output_snippet: String::new(),
                    },
                }
            }).collect();
            let _ = tx.send(results);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200)).await;
                match rx.try_recv() {
                    Ok(results) => {
                        let _ = this.update(cx, |this, cx| {
                            this.wb.eval_busy = false;
                            this.wb.eval_results = results.clone();
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.save_eval_run(
                                    &model, "1.0", &results, "") {
                                    Ok(_) => format!("评测完成并保存：通过 {}/{}",
                                        results.iter().filter(|r| r.passed).count(),
                                        results.len()),
                                    Err(e) => format!("评测保存失败: {e}"),
                                };
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(_) => break,
                }
            }
        }).detach();
        cx.notify();
    }

    fn wb_rag_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let panel_state = p.index_panel_state(&self.embed_model, self.wb.index_failed);
        let mut section = card(t)
            .child(section_title(t, "RAG 混合检索与索引（词法/语义/RRF 混合）"))
            .child(wb_muted(t, panel_state.describe()))
            .child(div().flex().flex_wrap().gap(px(space::S2))
                .child(btn(t, "rag-mode-0", "纯词法", self.wb.rag_mode == 0).on_click(
                    cx.listener(|this, _, _, cx| { this.wb.rag_mode = 0; cx.notify(); })))
                .child(btn(t, "rag-mode-1", "纯语义", self.wb.rag_mode == 1).on_click(
                    cx.listener(|this, _, _, cx| { this.wb.rag_mode = 1; cx.notify(); })))
                .child(btn(t, "rag-mode-2", "混合 RRF", self.wb.rag_mode == 2).on_click(
                    cx.listener(|this, _, _, cx| { this.wb.rag_mode = 2; cx.notify(); })))
                .child(btn(t, "chunk-mode",
                           format!("分块：{}", panel_state.strategy.mode), false).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let mut s = p.chunk_strategy();
                            s.mode = match s.mode.as_str() {
                                "paragraph" => "heading".into(),
                                "heading" => "fixed".into(),
                                _ => "paragraph".into(),
                            };
                            let _ = p.save_chunk_strategy(&s);
                            this.status_msg = format!(
                                "分块策略 {}（重建索引后生效）", s.mode);
                        }
                        cx.notify();
                    })))
                .child(btn(t, "index-pause", "暂停索引", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.index_control.pause();
                        this.status_msg = "索引已请求暂停（块间生效，恢复=继续增量索引）".into();
                        cx.notify();
                    })))
                .child(btn(t, "index-resume", "恢复索引", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.index_control.resume();
                        this.status_msg = "索引已恢复（在知识库页重建/增量索引）".into();
                        cx.notify();
                    })))
                .child(btn(t, "index-cancel", "取消索引", false).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.wb.index_control.cancel();
                        this.status_msg = "索引已请求取消".into();
                        cx.notify();
                    }))))
            .child(wb_muted(t, format!("索引控制状态：{} · 重建入口在知识库页 RAG 面板（增量/全量）",
                self.wb.index_control.state())))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.rag_query)))
                .child(btn(t, "rag-search",
                           if self.wb.rag_busy { "检索中…" } else { "检索" }, true).on_click(
                    cx.listener(|this, _, _, cx| {
                        if !this.wb.rag_busy { this.wb_run_rag(cx); }
                        cx.notify();
                    }))));
        if !self.wb.rag_note.is_empty() {
            section = section.child(wb_muted(t, self.wb.rag_note.clone()));
        }
        for (i, c) in self.wb.rag_results.iter().enumerate() {
            let jump = c.clone();
            section = section.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1()
                        .id(SharedString::from(format!("rag-row-{i}")))
                        .cursor_pointer()
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .hover(|s| s.text_color(t.text_primary))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if jump.kind == "scene" && !jump.id.is_empty() {
                                this.flush_pending();
                                this.module = Module::Manuscript;
                                this.open_scene(jump.chapter_id.clone(),
                                                jump.id.clone(),
                                                jump.title.clone(), window, cx);
                                if jump.char_offset >= 0 {
                                    let s = jump.char_offset as usize;
                                    this.body_zh.update(cx, |st, cx| {
                                        st.set_selected_range(s..s, cx) });
                                }
                                this.status_msg = format!("已跳转引用：{}", jump.title);
                            } else {
                                this.status_msg = format!(
                                    "引用来源 {}（{}），在对应页查看", jump.title, jump.kind);
                            }
                            cx.notify();
                        }))
                        .child(format!("[{}] {} · 相关度 {:.3} · 块{} · 偏移{}{} — {}",
                            c.source_label, c.title, c.score,
                            if c.chunk_index >= 0 { c.chunk_index.to_string() }
                            else { "—".into() },
                            if c.char_offset >= 0 { c.char_offset.to_string() }
                            else { "—".into() },
                            if c.stale { " · ⚠ 过时（源已改，需重建索引）" } else { "" },
                            store::snippet(&c.snippet, 60)))));
        }
        // recall metrics recorded (lexical measured; semantic honest)
        section = section.child(btn(t, "recall-run", "运行词法召回评测并记录 Recall@k/MRR", false)
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(p) = this.project.as_mut() {
                    let report = ai::lexical_recall_report(p, 5);
                    this.status_msg = match p.record_recall_metrics("词法", &report) {
                        Ok(()) => {
                            let (recall, mrr) = ai::recall_metrics(&report);
                            format!("词法 Recall@{} {:.2} · MRR {:.2}（语义未测：需真模型向量）",
                                    report.k, recall, mrr)
                        }
                        Err(e) => format!("{e}"),
                    };
                }
                cx.notify();
            })));
        section
    }

    fn wb_run_rag(&mut self, cx: &mut Context<Self>) {
        let query = self.wb.rag_query.read(cx).value().to_string();
        if query.trim().is_empty() {
            self.status_msg = "输入检索问题".into();
            cx.notify();
            return;
        }
        let mode = [ai::RetrievalMode::Lexical, ai::RetrievalMode::Semantic,
                    ai::RetrievalMode::Hybrid][self.wb.rag_mode];
        let scope = self.project.as_ref()
            .map(|p| p.ai_read_scope().search_scope(self.sel_scene.as_deref()))
            .unwrap_or_default();
        if mode == ai::RetrievalMode::Lexical {
            if let Some(p) = &self.project {
                self.wb.rag_results = p.hybrid_search(
                    query.trim(), mode, None, &self.embed_model, 8, &scope);
                self.wb.rag_note = format!("纯词法 {} 条", self.wb.rag_results.len());
            }
            cx.notify();
            return;
        }
        // semantic/hybrid: embed query on a thread; no vector =>
        // hybrid degrades to labelled lexical, semantic empty.
        self.wb.rag_busy = true;
        let addr = self.ollama_addr.clone();
        let embed_model = self.embed_model.clone();
        let query2 = query.trim().to_string();
        let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<f32>, String>>();
        std::thread::spawn(move || {
            let _ = tx.send(ai::embed_at_timeout(&addr, &embed_model, &query2, 120)
                .map_err(|e| format!("{e}")));
        });
        let embed_model2 = self.embed_model.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150)).await;
                match rx.try_recv() {
                    Ok(result) => {
                        let _ = this.update(cx, |this, cx| {
                            this.wb.rag_busy = false;
                            match result {
                                Ok(vec) => {
                                    if let Some(p) = &this.project {
                                        this.wb.rag_results = p.hybrid_search(
                                            query.trim(), mode, Some(&vec),
                                            &embed_model2, 8, &scope);
                                        this.wb.rag_note = format!(
                                            "{} {} 条（真实查询向量）",
                                            mode.label(), this.wb.rag_results.len());
                                    }
                                }
                                Err(e) => {
                                    let kind = ai::classify_ai_failure(&e);
                                    this.wb.failure_text = kind.fix_suggestion(
                                        &this.ollama_addr.clone(), &embed_model2);
                                    if let Some(p) = &this.project {
                                        this.wb.rag_results = p.hybrid_search(
                                            query.trim(), mode, None,
                                            &embed_model2, 8, &scope);
                                    }
                                    this.wb.rag_note = format!(
                                        "语义未测[{}]: {e}（{}）", kind.label(),
                                        if mode == ai::RetrievalMode::Hybrid {
                                            "混合降级为词法并已标注" }
                                        else { "纯语义无结果，不伪造" });
                                }
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(_) => break,
                }
            }
        }).detach();
        cx.notify();
    }

    fn wb_style_cards_section(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return card(t) };
        let mut section = card(t)
            .child(section_title(t, "Style Card 写法样本卡（仅明确选择时引用）+ AI 段落标识"))
            .child(div().flex().gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.wb.card_name)))
                .child(btn(t, "card-save", "保存样本卡", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let name = this.wb.card_name.read(cx).value().to_string();
                        let sample = this.wb.card_sample.read(cx).value().to_string();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.save_style_card(
                                name.trim(), &sample, "") {
                                Ok(c) => format!("样本卡「{}」已保存", c.name),
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    }))))
            .child(Textarea::new(&self.wb.card_sample));
        for card_item in p.style_cards() {
            let cid = card_item.id.clone();
            let cid2 = cid.clone();
            let selected = self.wb.style_card_sel.as_deref() == Some(cid.as_str());
            section = section.child(div().flex().items_center().gap(px(space::S2))
                .child(wb_toggle(t, format!("card-sel-{cid}"),
                                 &format!("引用「{}」", card_item.name), selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wb.style_card_sel = if selected { None }
                            else { Some(cid.clone()) };
                        cx.notify();
                    })))
                .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(store::snippet(&card_item.sample, 60)))
                .child(btn(t, SharedString::from(format!("card-del-{cid2}")), "删除", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let _ = p.delete_style_card(&cid2);
                        }
                        cx.notify();
                    }))));
        }
        if let Some(sid) = &self.sel_scene {
            let segments = p.ai_segments(sid, "zh");
            section = section.child(wb_muted(t, format!(
                "当前场景 AI 生成段落标记 {} 处（导出可选排除/仅 AI，见导出面板与 Compile 预设）",
                segments.len())));
            for seg in segments.iter().take(10) {
                section = section.child(wb_muted(t, format!(
                    "AI 段落 {}..{} · 模型 {} · {}",
                    seg.start, seg.end, seg.model, format_time(seg.created_at))));
            }
        }
        section
    }
}
