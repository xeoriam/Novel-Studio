//! Check-centre issue rows with ignore actions + Settings panels
//! for rule configuration and ignored-issue restore (v0.7.0).

use super::*;
use crate::checks::{FeedbackKind, rule_label};

impl NovelStudio {
    /// Persist feedback for an issue and drop it (and anything the
    /// new feedback also suppresses) from the visible lists.
    pub(crate) fn apply_check_feedback(
        &mut self,
        issue: &CheckIssue,
        kind: FeedbackKind,
        cx: &mut Context<Self>,
    ) {
        let note = self.check_feedback_note.read(cx).value().to_string();
        let now = store::now_secs();
        let result = match self.project.as_mut() {
            Some(p) => p.add_check_feedback(issue, kind, &note, now),
            None => return,
        };
        match result {
            Ok(_) => {
                self.status_msg = format!(
                    "已{}：{}（Settings 可恢复）", kind.label(),
                    issue.message.chars().take(40).collect::<String>());
                if let Some(p) = &self.project {
                    let fbs = p.check_feedbacks();
                    self.check_issues = crate::checks::filter_suppressed(
                        std::mem::take(&mut self.check_issues), &fbs, now);
                    self.term_issues.retain(|ti| {
                        !crate::checks::is_suppressed(
                            &crate::checks::issue_key(
                                &crate::checks::term_issue_to_check(ti)),
                            &fbs, now)
                    });
                }
            }
            Err(e) => self.status_msg = format!("保存忽略反馈失败: {e}"),
        }
        cx.notify();
    }

    /// One issue row: message (click = jump when it has a target)
    /// plus 忽略一次 / 忽略此类 / 误报 actions.
    pub(crate) fn issue_row(
        &self,
        t: &Tokens,
        cx: &mut Context<Self>,
        issue: &CheckIssue,
        row_key: &str,
    ) -> Div {
        let jump_issue = issue.clone();
        let (i1, i2, i3) = (issue.clone(), issue.clone(), issue.clone());
        let jumpable = !issue.target_id.is_empty() || !issue.scene_id.is_empty();
        div().flex().items_center().gap(px(space::S2))
            .px(px(space::S2)).py(px(space::S1))
            .rounded(px(radius::SM))
            .hover(|s| s.bg(t.bg_hover))
            .child(
                div().flex_1()
                    .id(SharedString::from(format!("issue-jump-{row_key}")))
                    .when(jumpable, |d| d.cursor_pointer())
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if jumpable {
                            this.goto_issue(&jump_issue, window, cx);
                        }
                    }))
                    .child(format!("· [{}] {}", rule_label(&issue.rule), issue.message)),
            )
            .child(btn(t, SharedString::from(format!("issue-once-{row_key}")),
                       "忽略一次", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_check_feedback(&i1, FeedbackKind::Once, cx);
                })))
            .child(btn(t, SharedString::from(format!("issue-kind-{row_key}")),
                       "忽略此类", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_check_feedback(&i2, FeedbackKind::Kind, cx);
                })))
            .child(btn(t, SharedString::from(format!("issue-fp-{row_key}")),
                       "误报", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_check_feedback(&i3, FeedbackKind::FalsePositive, cx);
                })))
    }

    /// Settings: rule switches + thresholds. Scope: per project
    /// (SQLite `project_config`), noted in the panel text.
    pub(crate) fn check_rules_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let cfg = &self.check_cfg;
        let mut panel = card(t)
            .child(section_title(t, "检查规则 Check Rules（按项目保存，存项目 SQLite）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                "关闭的规则在检查中心不再报告；阈值保存后立即生效。作用域：当前项目（随项目走，不同项目互不影响）。"));
        let toggles: [(&str, &str, bool); 7] = [
            ("term", "术语一致性", cfg.term_enabled),
            ("translation", "翻译质量", cfg.translation_enabled),
            ("character", "人物一致性", cfg.character_enabled),
            ("world", "世界观冲突", cfg.world_enabled),
            ("timeline", "时间线冲突", cfg.timeline_enabled),
            ("dep", "情节依赖", cfg.dep_enabled),
            ("world_stale", "失效设定被引用（Deprecated/Conflicted）", cfg.world_stale_enabled),
        ];
        let mut row = div().flex().gap(px(space::S2)).flex_wrap();
        for (key, label, on) in toggles {
            let k = key.to_string();
            row = row.child(
                btn(t, SharedString::from(format!("rule-toggle-{key}")),
                    format!("{} {label}", if on { "✓" } else { "✕" }), on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    match k.as_str() {
                        "term" => this.check_cfg.term_enabled = !this.check_cfg.term_enabled,
                        "translation" => this.check_cfg.translation_enabled = !this.check_cfg.translation_enabled,
                        "character" => this.check_cfg.character_enabled = !this.check_cfg.character_enabled,
                        "world" => this.check_cfg.world_enabled = !this.check_cfg.world_enabled,
                        "timeline" => this.check_cfg.timeline_enabled = !this.check_cfg.timeline_enabled,
                        "dep" => this.check_cfg.dep_enabled = !this.check_cfg.dep_enabled,
                        _ => this.check_cfg.world_stale_enabled = !this.check_cfg.world_stale_enabled,
                    }
                    this.save_check_cfg();
                    cx.notify();
                })));
        }
        panel = panel.child(row);
        // thresholds
        let field = |label: &str, input: &Entity<InputState>| {
            div().w(px(150.0)).flex().flex_col().gap(px(space::S1))
                .child(field_label(t, label))
                .child(Input::new(input))
        };
        panel.child(
            div().flex().gap(px(space::S3)).flex_wrap().items_end()
                .child(field("字数比下限（英/中）", &self.cfg_ratio_min))
                .child(field("字数比上限", &self.cfg_ratio_max))
                .child(field("字数比最小中文字数", &self.cfg_ratio_min_words))
                .child(field("段落差阈值", &self.cfg_para_diff))
                .child(field("年龄容差（岁）", &self.cfg_age_tol))
                .child(field("时间线同时容差", &self.cfg_tl_tol))
                .child(btn(t, "rule-thresholds-save", "保存阈值", true).on_click(
                    cx.listener(|this, _, _, cx| {
                        let parse_f = |e: &Entity<InputState>, cx: &mut Context<Self>| {
                            e.read(cx).value().trim().parse::<f64>().ok()
                        };
                        let parse_u = |e: &Entity<InputState>, cx: &mut Context<Self>| {
                            e.read(cx).value().trim().parse::<usize>().ok()
                        };
                        if let Some(v) = parse_f(&this.cfg_ratio_min, cx) {
                            this.check_cfg.ratio_min = v;
                        }
                        if let Some(v) = parse_f(&this.cfg_ratio_max, cx) {
                            this.check_cfg.ratio_max = v;
                        }
                        if let Some(v) = parse_u(&this.cfg_ratio_min_words, cx) {
                            this.check_cfg.ratio_min_zh_words = v;
                        }
                        if let Some(v) = parse_u(&this.cfg_para_diff, cx) {
                            this.check_cfg.para_diff_threshold = v;
                        }
                        if let Some(v) = this.cfg_age_tol.read(cx).value()
                            .trim().parse::<i64>().ok()
                        {
                            this.check_cfg.age_tolerance = v;
                        }
                        if let Some(v) = parse_f(&this.cfg_tl_tol, cx) {
                            this.check_cfg.timeline_time_tolerance = v;
                        }
                        this.check_cfg.sanitize();
                        this.save_check_cfg();
                        this.status_msg = format!(
                            "检查阈值已保存：字数比 {:.2}–{:.2}（≥{} 字）· 段落差 ≥{} · 年龄容差 {} 岁 · 时间容差 {}",
                            this.check_cfg.ratio_min, this.check_cfg.ratio_max,
                            this.check_cfg.ratio_min_zh_words,
                            this.check_cfg.para_diff_threshold,
                            this.check_cfg.age_tolerance,
                            this.check_cfg.timeline_time_tolerance);
                        cx.notify();
                    }))),
        )
    }

    pub(crate) fn save_check_cfg(&mut self) {
        if let Some(p) = self.project.as_mut() {
            if let Err(e) = p.save_check_rule_config(&self.check_cfg) {
                self.status_msg = format!("保存检查规则失败: {e}");
            }
        }
    }

    /// Refresh cfg state + threshold inputs from the open project.
    pub(crate) fn reload_check_cfg(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.check_cfg = self.project.as_ref()
            .map(|p| p.check_rule_config()).unwrap_or_default();
        let cfg = self.check_cfg.clone();
        let sets: [(&Entity<InputState>, String); 6] = [
            (&self.cfg_ratio_min, cfg.ratio_min.to_string()),
            (&self.cfg_ratio_max, cfg.ratio_max.to_string()),
            (&self.cfg_ratio_min_words, cfg.ratio_min_zh_words.to_string()),
            (&self.cfg_para_diff, cfg.para_diff_threshold.to_string()),
            (&self.cfg_age_tol, cfg.age_tolerance.to_string()),
            (&self.cfg_tl_tol, cfg.timeline_time_tolerance.to_string()),
        ];
        for (input, value) in sets {
            input.update(cx, |s, cx| s.set_value(value, window, cx));
        }
    }

    /// Settings: ignored-issue list with restore (delete feedback).
    pub(crate) fn check_feedback_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "已忽略的检查问题 Ignored Issues（恢复后重新报告）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                "忽略一次：24 小时内不再报，过期自动恢复；忽略此类：同规则+同对象永久不再报；误报：该条具体问题永久不再报，内容变化后重新报告。反馈存当前项目 SQLite。"));
        let Some(p) = &self.project else {
            return panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_muted).child("未打开项目。"));
        };
        let feedbacks = p.check_feedbacks();
        if feedbacks.is_empty() {
            return panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_muted).child("暂无已忽略问题。"));
        }
        let now = store::now_secs();
        let page = self.list_pages.get("check-feedback").copied().unwrap_or(0);
        let (slice, win) = crate::paging::page_slice(&feedbacks, page, 20);
        for fb in slice {
            let id = fb.id.clone();
            let expiry = if fb.expires_at == 0 {
                "永久".to_string()
            } else if fb.is_active(now) {
                format!("至 {} 过期", format_time(fb.expires_at))
            } else {
                "已过期（将重新报告）".to_string()
            };
            panel = panel.child(
                div().flex().items_center().gap(px(space::S3))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!("[{} · {}] {}{} · {} · {}",
                            rule_label(&fb.rule_id), fb.kind_label(), fb.message,
                            if fb.note.is_empty() { String::new() }
                            else { format!("（备注：{}）", fb.note) },
                            format_time(fb.created_at), expiry)))
                    .child(btn(t, SharedString::from(format!("fb-restore-{}", fb.id)),
                               "恢复", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.delete_check_feedback(&id) {
                                    Ok(true) => "已恢复该问题，下次检查将重新报告".into(),
                                    Ok(false) => "该反馈已不存在".into(),
                                    Err(e) => format!("恢复失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))),
            );
        }
        panel.child(pager(t, cx, "check-feedback", win))
            .child(btn(t, "fb-clear-all", "恢复全部（清空忽略反馈）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.clear_check_feedback() {
                            Ok(n) => format!("已恢复全部 {n} 条忽略反馈"),
                            Err(e) => format!("清空失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
    }
}
