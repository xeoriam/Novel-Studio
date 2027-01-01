//! v4.3.0 guide wizards (character interview / snowflake) and
//! plain-text readability panel (Dashboard). Drafts confirm before
//! landing; external changes are detected and claimed, never
//! overwritten.

use super::*;
use crate::guide::{INTERVIEW_QUESTIONS, SNOWFLAKE_STEPS};

fn g_muted(t: &Tokens, text: String) -> Div {
    div()
        .text_size(px(crate::theme::scaled_text(text_size::SM)))
        .text_color(t.text_muted)
        .child(text)
}

impl NovelStudio {
    pub(crate) fn guide_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "引导向导（人物访谈 / 雪花法 · 草稿确认才落档）"));
        let Some(p) = &self.project else {
            return panel.child(g_muted(t, "先打开一个项目".into()));
        };
        let kind = self.guide_kind.clone();
        let bank: &[(&str, &str)] = if kind == "snowflake" {
            SNOWFLAKE_STEPS
        } else {
            INTERVIEW_QUESTIONS
        };
        let draft = p.guide_draft(&kind);
        let step = draft.step.min(bank.len().saturating_sub(1));
        let (key, question) = bank[step];
        let saved = draft.answer(key).to_string();

        let mut tabs = div().flex().gap(px(space::S2));
        for (id, label) in [("interview", "人物访谈"), ("snowflake", "雪花法结构")] {
            let active = kind == id;
            tabs = tabs.child(btn(t, SharedString::from(format!("guide-tab-{id}")), label, active)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.guide_kind = id.to_string();
                    let value = this.project.as_ref()
                        .map(|p| {
                            let d = p.guide_draft(id);
                            let bank: &[(&str, &str)] = if id == "snowflake" {
                                SNOWFLAKE_STEPS
                            } else {
                                INTERVIEW_QUESTIONS
                            };
                            let s = d.step.min(bank.len().saturating_sub(1));
                            d.answer(bank[s].0).to_string()
                        })
                        .unwrap_or_default();
                    this.guide_answer.update(cx, |s, cx| s.set_value(value, window, cx));
                    cx.notify();
                })));
        }
        panel = panel.child(tabs);
        panel = panel.child(g_muted(t, format!(
            "第 {}/{} 题 · 已答 {} 题（草稿存在 Guides/，确认才落档）",
            step + 1, bank.len(), draft.answered_count(bank))));
        panel = panel.child(div()
            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
            .text_color(t.text_primary)
            .child(question.to_string()));
        if !saved.is_empty() {
            panel = panel.child(g_muted(t, format!("已存草稿：{saved}")));
        }
        panel = panel.child(Input::new(&self.guide_answer));

        // save current answer + move by delta (clamped)
        let move_btn = |label: &'static str, delta: i64, primary: bool,
                        cx: &mut Context<Self>| {
            let kind = kind.clone();
            btn(t, SharedString::from(format!("guide-move-{delta}")), label, primary)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let bank: &[(&str, &str)] = if kind == "snowflake" {
                        SNOWFLAKE_STEPS
                    } else {
                        INTERVIEW_QUESTIONS
                    };
                    let value = this.guide_answer.read(cx).value().to_string();
                    if let Some(p) = this.project.as_mut() {
                        let mut d = p.guide_draft(&kind);
                        let s = d.step.min(bank.len().saturating_sub(1));
                        if !value.trim().is_empty() {
                            d.answers.insert(bank[s].0.to_string(), value);
                        }
                        d.step = (s as i64 + delta)
                            .clamp(0, bank.len().saturating_sub(1) as i64) as usize;
                        let next = d.answer(bank[d.step].0).to_string();
                        this.status_msg = match p.save_guide_draft(&kind, &d) {
                            Ok(()) => "向导草稿已保存".into(),
                            Err(e) => format!("草稿保存失败: {e}"),
                        };
                        this.guide_answer.update(cx, |st, cx| st.set_value(next, window, cx));
                    }
                    cx.notify();
                }))
        };
        let mut actions = div().flex().gap(px(space::S2)).flex_wrap()
            .child(move_btn("上一题", -1, false, cx))
            .child(move_btn("保存并下一题", 1, true, cx));
        let kind_apply = kind.clone();
        actions = actions.child(btn(t, "guide-apply",
            if kind == "snowflake" {
                "确认生成三幕骨架（追加章/场景/Beat）"
            } else {
                "确认落档为人物档案"
            }, true)
            .on_click(cx.listener(move |this, _, window, cx| {
                // persist the visible answer first, then apply
                let bank: &[(&str, &str)] = if kind_apply == "snowflake" {
                    SNOWFLAKE_STEPS
                } else {
                    INTERVIEW_QUESTIONS
                };
                let value = this.guide_answer.read(cx).value().to_string();
                if let Some(p) = this.project.as_mut() {
                    let mut d = p.guide_draft(&kind_apply);
                    let s = d.step.min(bank.len().saturating_sub(1));
                    if !value.trim().is_empty() {
                        d.answers.insert(bank[s].0.to_string(), value);
                        let _ = p.save_guide_draft(&kind_apply, &d);
                    }
                    this.status_msg = if kind_apply == "snowflake" {
                        match p.apply_snowflake_draft() {
                            Ok(msg) => msg,
                            Err(e) => format!("生成骨架失败: {e}"),
                        }
                    } else {
                        match p.apply_interview_draft() {
                            Ok(name) => format!("人物「{name}」已落档，可在人物页继续完善"),
                            Err(e) => format!("落档失败: {e}"),
                        }
                    };
                }
                this.guide_answer.update(cx, |st, cx| st.set_value("", window, cx));
                cx.notify();
            })));
        let kind_clear = kind.clone();
        actions = actions.child(btn(t, "guide-clear", "丢弃草稿", false)
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(p) = this.project.as_mut() {
                    this.status_msg = match p.clear_guide_draft(&kind_clear) {
                        Ok(()) => "向导草稿已丢弃".into(),
                        Err(e) => format!("丢弃失败: {e}"),
                    };
                }
                this.guide_answer.update(cx, |st, cx| st.set_value("", window, cx));
                cx.notify();
            })));
        panel.child(actions)
    }

    pub(crate) fn readable_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "纯文本可读（项目说明 / 元数据导出 / 外部改动检测与认领）"));
        let Some(p) = &self.project else {
            return panel.child(g_muted(t, "先打开一个项目".into()));
        };
        panel = panel.child(g_muted(t,
            "正文是 Manuscript/ 下的 Markdown，任何编辑器可改；生成说明与元数据后，外部改动能被检测并认领，不覆盖你的修改。".into()));
        match p.detect_external_changes() {
            None => {
                panel = panel.child(g_muted(t,
                    "还没有外部改动基线：先点「生成项目说明与元数据」。".into()));
            }
            Some(changes) => {
                panel = panel.child(g_muted(t, format!("外部改动检测：{}", changes.describe())));
            }
        }
        let actions = div().flex().gap(px(space::S2)).flex_wrap()
            .child(btn(t, "readable-gen", "生成项目说明与元数据", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.write_readable_files() {
                            Ok(msg) => msg,
                            Err(e) => format!("生成失败: {e}"),
                        };
                    }
                    cx.notify();
                })))
            .child(btn(t, "readable-claim", "认领外部改动（记为新基线）", false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.claim_external_changes() {
                            Ok(msg) => msg,
                            Err(e) => format!("认领失败: {e}"),
                        };
                    }
                    cx.notify();
                })));
        panel.child(actions)
    }
}
