//! v3.2.0 scene-embedded AI (writing): selection toolbar /
//! right-click polish·expand·consistency and paragraph-side
//! continuation, all inside Manuscript — context assembled and
//! shown before sending, result reviewed in place (Diff),
//! nothing is written without confirmation.
//! Pure logic lives in `crate::ai::scene`; generation reuses
//! the shared pipeline in `ai_page` (streaming + cancel +
//! ai_history, remote endpoint when explicitly enabled).

use super::*;
use crate::ai::{ContextItem, SceneAction};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SceneAiPhase {
    /// Context assembled; user reviews/toggles, then generates.
    Confirm,
    Generating,
    /// Suggestion/report ready for in-place Diff confirmation.
    Review,
}

#[derive(Clone)]
pub(crate) struct SceneAiState {
    pub(crate) action: SceneAction,
    pub(crate) scene_id: String,
    pub(crate) sel: Option<ai::Selection>,
    pub(crate) anchor: Option<ai::ContinueAnchor>,
    /// Selected text, or the caret paragraph for continuation.
    pub(crate) target: String,
    pub(crate) context: Vec<ContextItem>,
    pub(crate) expanded: Option<usize>,
    pub(crate) phase: SceneAiPhase,
    pub(crate) suggestion: String,
    pub(crate) reason: String,
    pub(crate) problems: String,
    pub(crate) history_id: Option<String>,
    /// Why generation is unavailable (project AI disabled /
    /// local-rules mode), empty when a model can generate.
    pub(crate) blocked_note: String,
    pub(crate) model_note: String,
}

impl NovelStudio {
    /// Remote config when explicitly enabled and usable.
    pub(crate) fn remote_ready(&self) -> Option<ai::RemoteConfig> {
        let cfg = ai::RemoteConfig::load(&data_root());
        (cfg.enabled && !cfg.model.trim().is_empty() && cfg.validate().is_ok())
            .then_some(cfg)
    }

    pub(crate) fn scene_model_note(&self) -> (String, String) {
        // (model_note, blocked_note)
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_ai_allowed() {
                return (String::new(), format!("{e}"));
            }
        }
        if let Some(model) = self.ollama_model() {
            return (format!("本地模型 {model}（流式生成，可取消）"), String::new());
        }
        if let Some(cfg) = self.remote_ready() {
            return (
                format!(
                    "远程端点 {} · {}（非流式，完成后整段显示；取消为丢弃结果）",
                    cfg.base_url, cfg.model
                ),
                String::new(),
            );
        }
        let remote = ai::RemoteConfig::load(&data_root());
        (
            self.ai_mode().label(),
            ai::degraded_note(&self.ollama_addr, &self.embed_model, remote.enabled),
        )
    }

    /// Open the scene AI panel for one action: capture the
    /// selection (or caret paragraph), assemble context, show
    /// it for review. Nothing is sent yet.
    pub(crate) fn open_scene_ai(&mut self, action: SceneAction, cx: &mut Context<Self>) {
        let Some(sid) = self.sel_scene.clone() else {
            self.status_msg = "无当前场景".into();
            cx.notify();
            return;
        };
        self.module = Module::Manuscript;
        let body = self.body_zh.read(cx).value().to_string();
        let range = self.body_zh.read(cx).selected_range();
        let (sel, anchor, target) = if action.is_insert() {
            let cursor = if range.start < range.end { range.end } else { range.start };
            match ai::ContinueAnchor::capture(&sid, &body, cursor) {
                Ok(a) => {
                    let t = a.paragraph.clone();
                    (None, Some(a), t)
                }
                Err(e) => {
                    self.status_msg = format!("{e}");
                    cx.notify();
                    return;
                }
            }
        } else {
            match ai::Selection::capture(&sid, "zh", &body, range.start, range.end) {
                Ok(s) => {
                    let t = s.original.clone();
                    (Some(s), None, t)
                }
                Err(e) => {
                    self.status_msg = format!("{e}（{} 需要先选中正文）", action.label());
                    cx.notify();
                    return;
                }
            }
        };

        // Gather assembly inputs from the project.
        let mut inputs = ai::ContextInputs {
            target: target.clone(),
            scene_body: body.clone(),
            ..Default::default()
        };
        let mut scope = ai::AiReadScope::Selection;
        if let Some(p) = &self.project {
            scope = p.ai_read_scope();
            let scenes = p.all_scenes();
            if let Some(pos) = scenes.iter().position(|s| s.id == sid) {
                let sc = &scenes[pos];
                inputs.scene_title = sc.title.clone();
                inputs.pov = sc.pov.clone();
                inputs.location = sc.location.clone();
                inputs.conflict = sc.conflict.clone();
                let meta = p.entity_meta("scene", &sid);
                inputs.present = meta
                    .characters_present
                    .split(['、', ',', '，', ';', '；'])
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if pos > 0 {
                    let prev = &scenes[pos - 1];
                    let prev_meta = p.entity_meta("scene", &prev.id);
                    inputs.previous = Some((
                        prev.title.clone(),
                        prev_meta.synopsis,
                        p.read_scene_body(&prev.id, "zh"),
                    ));
                }
            }
            inputs.characters = p
                .characters()
                .into_iter()
                .map(|c| {
                    let profile = [
                        c.identity.as_str(),
                        c.status.as_str(),
                        c.personality.as_str(),
                        c.goal.as_str(),
                    ]
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("；");
                    (c.name, c.aliases, profile)
                })
                .collect();
            inputs.world = p
                .world_entries()
                .into_iter()
                .map(|e| (e.title, e.tags, e.body))
                .collect();
            inputs.terms = p
                .terms()
                .into_iter()
                .map(|t| (t.zh, t.en, t.category))
                .collect();
            // Lexical retrieval citations (local, no model needed
            // to assemble; semantic RAG is not run synchronously).
            let query: String = target.chars().take(80).collect();
            inputs.citations = p
                .lexical_search_scoped(&query, 6, &SearchScope::whole())
                .into_iter()
                .map(|c| (c.title, c.snippet, c.kind))
                .collect();
        }
        let context = ai::assemble_context(&inputs, scope);
        let (model_note, blocked_note) = self.scene_model_note();
        self.scene_ai = Some(SceneAiState {
            action,
            scene_id: sid,
            sel,
            anchor,
            target,
            context,
            expanded: None,
            phase: SceneAiPhase::Confirm,
            suggestion: String::new(),
            reason: String::new(),
            problems: String::new(),
            history_id: None,
            blocked_note,
            model_note,
        });
        self.status_msg = format!(
            "{}：上下文已组装，请确认带入项后生成（未发送、未改稿；AI 可读范围：{}）",
            action.label(),
            scope.label()
        );
        cx.notify();
    }

    /// Send the confirmed context through the shared pipeline.
    pub(crate) fn generate_scene_ai(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.scene_ai.clone() else { return };
        if self.ai_busy {
            self.status_msg = "已有 AI 生成进行中，可先取消".into();
            cx.notify();
            return;
        }
        if !state.blocked_note.is_empty() {
            self.status_msg = state.blocked_note.clone();
            cx.notify();
            return;
        }
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_ai_allowed() {
                self.status_msg = format!("{e}");
                cx.notify();
                return;
            }
        }
        let prompt = ai::scene_prompt(state.action, &state.target, &state.context);
        if let Some(s) = &mut self.scene_ai {
            s.phase = SceneAiPhase::Generating;
            s.suggestion.clear();
            s.reason.clear();
            s.problems.clear();
        }
        self.start_generation(
            crate::ui::ai_page::GenJob {
                kind: state.action.history_kind(),
                prompt_id: state.action.prompt_id(),
                prompt,
                instruction: state.action.instruction().to_string(),
                input_summary: format!(
                    "{}；{}",
                    ai::context_summary(&state.context),
                    store::input_summary(&state.target)
                ),
                original_text: state.target.clone(),
                scene_id: state.scene_id.clone(),
                lang: "zh".into(),
                sel: state.sel.clone(),
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
        // start_generation refuses (no model) without setting
        // busy: fall back to Confirm so the panel stays honest.
        if !self.ai_busy {
            let (model_note, blocked_note) = self.scene_model_note();
            if let Some(s) = &mut self.scene_ai {
                s.phase = SceneAiPhase::Confirm;
                s.model_note = model_note;
                if s.blocked_note.is_empty() {
                    s.blocked_note = blocked_note;
                }
            }
        }
        cx.notify();
    }

    /// Accept the reviewed suggestion: drift-verified replace /
    /// insert only. Read-only instances are refused here (the
    /// store guard would also reject the autosave).
    pub(crate) fn accept_scene_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.scene_ai.clone() else { return };
        if state.suggestion.trim().is_empty() {
            self.status_msg = "无可采纳的修改建议（报告型结果，关闭即可，原稿未改动）".into();
            cx.notify();
            return;
        }
        if self.sel_scene.as_deref() != Some(state.scene_id.as_str()) {
            self.status_msg =
                "建议属于另一场景，已拒绝落稿（防错位），请回到原场景重新生成".into();
            cx.notify();
            return;
        }
        if self.project.as_ref().map(|p| p.is_read_only()).unwrap_or(false) {
            self.status_msg = "只读实例不能写正文：建议未落稿（可在可写实例重新生成）".into();
            cx.notify();
            return;
        }
        let body = self.body_zh.read(cx).value().to_string();
        let result = if state.action.is_insert() {
            match &state.anchor {
                Some(anchor) => ai::apply_continuation(&body, anchor, &state.suggestion),
                None => Err(anyhow::anyhow!("续写锚点缺失，已拒绝插入")),
            }
        } else {
            match &state.sel {
                Some(sel) => ai::apply_selection_rewrite(&body, sel, &state.suggestion),
                None => Err(anyhow::anyhow!("选区捕获缺失，已拒绝替换")),
            }
        };
        match result {
            Ok(new_body) => {
                self.mark_history(&state.history_id, 1, Some(&body));
                self.body_zh.update(cx, |s, cx| s.set_value(new_body, window, cx));
                self.scene_ai = None;
                self.status_msg = if state.action.is_insert() {
                    "已采纳续写（插入锚点段落之后，自动保存；可在 AI 历史回退）".into()
                } else {
                    "已采纳建议（只替换选区，自动保存；可在 AI 历史回退）".into()
                };
            }
            Err(e) => self.status_msg = format!("{e}"),
        }
        cx.notify();
    }

    pub(crate) fn reject_scene_ai(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.scene_ai.take() {
            self.mark_history(&state.history_id, -1, None);
        }
        self.status_msg = "已拒绝 AI 建议，原稿未改动".into();
        cx.notify();
    }

    /// Slim paragraph-side entry row above the editor: shows
    /// the caret paragraph and the continuation entry. Fixed
    /// position (Textarea gives no parent-relative caret
    /// bounds — same honest degradation as the selection bar).
    pub(crate) fn scene_ai_entry_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let body = self.body_zh.read(cx).value().to_string();
        let range = self.body_zh.read(cx).selected_range();
        let cursor = if range.start < range.end { range.end } else { range.start };
        let (_, _, para) = ai::paragraph_at(&body, cursor);
        let preview: String = para.chars().take(36).collect();
        let mode = if self.ollama_model().is_some() {
            self.ai_mode().label()
        } else if self.remote_ready().is_some() {
            "远程端点已开启".to_string()
        } else {
            "本地规则模式（无模型）".to_string()
        };
        div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(format!(
                        "段落旁 AI · 光标段落：{}",
                        if preview.is_empty() {
                            "（空）".to_string()
                        } else {
                            format!("「{preview}…」")
                        }
                    )),
            )
            .child(
                btn(t, "scene-ai-continue", "AI 续写本段", false).on_click(cx.listener(
                    |this, _, _, cx| this.open_scene_ai(SceneAction::Continue, cx),
                )),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(mode),
            )
    }

    /// The in-scene panel: context confirmation → streaming →
    /// in-place Diff review. Rendered above the paper.
    pub(crate) fn scene_ai_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(state) = &self.scene_ai else { return div() };
        let scope = self
            .project
            .as_ref()
            .map(|p| p.ai_read_scope())
            .unwrap_or(ai::AiReadScope::Selection);
        let mut panel = card(t)
            .border_color(t.accent)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(section_title(
                        t,
                        &format!("{}（场景内 · 就地确认）", state.action.label()),
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(state.model_note.clone()),
                    )
                    .child(btn(t, "scene-ai-close", "关闭", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.scene_ai = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(format!(
                        "{}：{}",
                        if state.action.is_insert() {
                            "光标段落（续写插入其后）"
                        } else {
                            "选中文字（只替换选区）"
                        },
                        state.target
                    )),
            );

        // ---- context list (shown before sending, toggleable)
        panel = panel.child(field_label(
            t,
            &format!(
                "自动带入的上下文（{}；AI 可读范围：{}，超出范围的项默认不带入，勾选即本次授权）",
                ai::context_summary(&state.context),
                scope.label()
            ),
        ));
        if state.context.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("未组装到额外上下文（无出场人物/相关设定命中），将仅依据目标文本生成。"),
            );
        }
        let mut chips = div().flex().flex_wrap().gap(px(space::S2));
        for (i, item) in state.context.iter().enumerate() {
            let included = item.included;
            let within = item.within_scope(scope);
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("scene-ctx-{i}")))
                    .px(px(space::S2))
                    .py(px(space::S1))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(if included { t.accent } else { t.border })
                    .bg(if included { t.bg_hover } else { t.bg_card })
                    .cursor_pointer()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(if included { t.text_primary } else { t.text_muted })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = &mut this.scene_ai {
                            if s.phase == SceneAiPhase::Confirm {
                                if let Some(it) = s.context.get_mut(i) {
                                    it.included = !it.included;
                                }
                                s.expanded = Some(i);
                            }
                        }
                        cx.notify();
                    }))
                    .child(format!(
                        "{} {}{}",
                        if included { "☑" } else { "☐" },
                        item.chip_label(),
                        if within { "" } else { "（超范围）" }
                    )),
            );
        }
        panel = panel.child(chips);
        if let Some(i) = state.expanded {
            if let Some(item) = state.context.get(i) {
                panel = panel.child(
                    div()
                        .p(px(space::S3))
                        .rounded(px(radius::MD))
                        .bg(t.bg_app)
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "{}（来源：{}，{}）：{}",
                            item.chip_label(),
                            item.source,
                            if item.included { "本次带入" } else { "本次不带入" },
                            item.body
                        )),
                );
            }
        }

        // ---- blocked / degraded explanation
        if !state.blocked_note.is_empty() {
            panel = panel
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.amber)
                        .child(state.blocked_note.clone()),
                )
                .child(
                    btn(t, "scene-ai-goto-models", "去 AI 页模型管理", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.module = Module::Ai;
                            cx.notify();
                        }),
                    ),
                );
        }

        // ---- phase actions / streaming / review
        match state.phase {
            SceneAiPhase::Confirm => {
                if state.blocked_note.is_empty() {
                    panel = panel.child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .child(
                                btn(
                                    t,
                                    "scene-ai-generate",
                                    format!("生成{}", state.action.label()),
                                    true,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.generate_scene_ai(cx);
                                })),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted)
                                    .child("发送内容 = 目标文本 + 上面勾选的上下文；结果就地 Diff 确认，不确认不改稿。"),
                            ),
                    );
                }
            }
            SceneAiPhase::Generating => {
                panel = panel
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .border_1()
                            .border_color(t.accent)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(if self.ai_stream_text.is_empty() {
                                "等待模型输出…".to_string()
                            } else {
                                self.ai_stream_text.clone()
                            }),
                    )
                    .child(
                        btn(t, "scene-ai-cancel", "取消生成", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.cancel_ai();
                                cx.notify();
                            }),
                        ),
                    );
            }
            SceneAiPhase::Review => {
                if !state.problems.is_empty() {
                    panel = panel
                        .child(field_label(t, "一致性报告（只报告，确认建议才改稿）"))
                        .child(
                            div()
                                .p(px(space::S3))
                                .rounded(px(radius::MD))
                                .bg(t.bg_app)
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(state.problems.clone()),
                        );
                }
                if !state.suggestion.is_empty() {
                    panel = panel.child(field_label(
                        t,
                        if state.action.is_insert() {
                            "Diff Review：续写插入（确认后插入锚点段落之后）"
                        } else {
                            "Diff Review：原文 → 建议（删除线=删去，强调色=新增）"
                        },
                    ));
                    if state.action.is_insert() {
                        panel = panel.child(
                            div()
                                .p(px(space::S3))
                                .rounded(px(radius::MD))
                                .bg(t.bg_app)
                                .border_1()
                                .border_color(t.accent)
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(state.suggestion.clone()),
                        );
                    } else {
                        match ai::diff_spans(&state.target, &state.suggestion, 600) {
                            Some(spans) => {
                                let mut row = div().flex().flex_wrap();
                                for (kind, text) in spans {
                                    row = row.child(
                                        div()
                                            .text_size(px(crate::theme::scaled_text(
                                                text_size::BASE,
                                            )))
                                            .text_color(match kind {
                                                ai::DiffKind::Same => t.text_primary,
                                                ai::DiffKind::Removed => t.red,
                                                ai::DiffKind::Added => t.accent,
                                            })
                                            .when(kind == ai::DiffKind::Removed, |d| {
                                                d.line_through()
                                            })
                                            .child(text),
                                    );
                                }
                                panel = panel.child(
                                    div()
                                        .p(px(space::S3))
                                        .rounded(px(radius::MD))
                                        .bg(t.bg_app)
                                        .border_1()
                                        .border_color(t.accent)
                                        .child(row),
                                );
                            }
                            None => {
                                panel = panel.child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(
                                            text_size::SM,
                                        )))
                                        .text_color(t.text_muted)
                                        .child("选区较长，未做字级差异高亮；下方为建议全文，原文见面板顶部。"),
                                );
                                panel = panel.child(
                                    div()
                                        .p(px(space::S3))
                                        .rounded(px(radius::MD))
                                        .bg(t.bg_app)
                                        .border_1()
                                        .border_color(t.accent)
                                        .text_size(px(crate::theme::scaled_text(
                                            text_size::BASE,
                                        )))
                                        .text_color(t.text_primary)
                                        .child(state.suggestion.clone()),
                                );
                            }
                        }
                    }
                    if !state.reason.is_empty() {
                        panel = panel.child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(format!("原因：{}", state.reason)),
                        );
                    }
                }
                let mut actions = div().flex().flex_wrap().gap(px(space::S2));
                if !state.suggestion.is_empty() {
                    actions = actions.child(
                        btn(
                            t,
                            "scene-ai-accept",
                            if state.action.is_insert() {
                                "接受（插入续写）"
                            } else {
                                "接受（只替换选区）"
                            },
                            true,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.accept_scene_ai(window, cx);
                        })),
                    );
                }
                actions = actions
                    .child(
                        btn(t, "scene-ai-reject", "拒绝（保留原稿）", false).on_click(
                            cx.listener(|this, _, _, cx| this.reject_scene_ai(cx)),
                        ),
                    )
                    .child(
                        btn(t, "scene-ai-regen", "再生成", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                // Old suggestion counts as rejected;
                                // same context/target regenerated.
                                let old = this
                                    .scene_ai
                                    .as_ref()
                                    .and_then(|s| s.history_id.clone());
                                this.mark_history(&old, -1, None);
                                if let Some(s) = &mut this.scene_ai {
                                    s.history_id = None;
                                    s.phase = SceneAiPhase::Confirm;
                                }
                                this.generate_scene_ai(cx);
                            },
                        )),
                    );
                panel = panel.child(actions);
            }
        }
        panel
    }
}
