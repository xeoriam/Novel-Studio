//! v3.3.0 structure-scene AI: each page's own AI — character
//! consistency, plot logic, material summary (with source),
//! world conflicts, timeline checks. Entries live on the
//! object itself (card right-click via the v3.1 command
//! registry + detail-area buttons), never back in the
//! sidebar; the AI page stays model management + history.
//! Report-first: 【问题】 citing context numbers, optional
//! single-field 【建议】 reviewed in place (Diff) and only
//! written after confirmation with the field anchor
//! re-verified. Pure logic in `crate::ai::structure`;
//! context/panel/Diff/degraded mechanisms reused from v3.2
//! (`scene_ai`), generation through the shared pipeline.

use super::*;
use crate::ai::{ContextItem, StructAction};

#[derive(Clone)]
pub(crate) struct StructAiState {
    pub(crate) action: StructAction,
    /// character / scene / beat / material / world / event
    pub(crate) object_kind: String,
    pub(crate) object_id: String,
    pub(crate) object_title: String,
    pub(crate) module: Module,
    pub(crate) target_text: String,
    pub(crate) anchor: ai::FieldAnchor,
    pub(crate) context: Vec<ContextItem>,
    pub(crate) expanded: Option<usize>,
    pub(crate) phase: SceneAiPhase,
    pub(crate) problems: String,
    pub(crate) suggestion: String,
    pub(crate) history_id: Option<String>,
    pub(crate) blocked_note: String,
    pub(crate) model_note: String,
}

fn clip(text: &str, max_chars: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max_chars {
        return t.to_string();
    }
    let mut out: String = t.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn field_line(label: &str, value: &str) -> String {
    if value.trim().is_empty() {
        format!("{label}：（未填写）")
    } else {
        format!("{label}：{}", value.trim())
    }
}

impl NovelStudio {
    /// Snapshot the project into assembly inputs (plain data).
    fn struct_inputs(&self, target_id: &str, target_name: &str, aliases: &str)
        -> ai::StructInputs
    {
        let mut inputs = ai::StructInputs {
            target_id: target_id.to_string(),
            target_name: target_name.to_string(),
            target_aliases: aliases.to_string(),
            ..Default::default()
        };
        let Some(p) = &self.project else { return inputs };
        let profile = |c: &Character| {
            [
                c.identity.as_str(), c.age.as_str(), c.status.as_str(),
                c.personality.as_str(), c.goal.as_str(),
            ]
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("；")
        };
        inputs.characters = p.characters().into_iter()
            .map(|c| {
                let prof = profile(&c);
                (c.id, c.name, c.aliases, prof)
            })
            .collect();
        inputs.world = p.world_entries().into_iter()
            .map(|e| (e.id, e.title, e.category, e.tags, e.body))
            .collect();
        inputs.terms = p.terms().into_iter()
            .map(|t| (t.zh, t.en, t.category))
            .collect();
        let name_of = |id: &str| {
            inputs.characters.iter().find(|(cid, ..)| cid == id)
                .map(|(_, n, ..)| n.clone())
                .unwrap_or_else(|| id.to_string())
        };
        inputs.relations = p.relations().into_iter()
            .map(|r| (name_of(&r.from_id), name_of(&r.to_id), r.kind, r.description))
            .collect();
        inputs.scenes = p.all_scenes().into_iter()
            .map(|sc| {
                let meta = p.entity_meta("scene", &sc.id);
                ai::SceneSnap {
                    body: p.read_scene_body(&sc.id, "zh"),
                    present: meta.characters_present
                        .split(['、', ',', '，', ';', '；'])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    synopsis: meta.synopsis,
                    id: sc.id,
                    title: sc.title,
                    pov: sc.pov,
                    location: sc.location,
                    conflict: sc.conflict,
                }
            })
            .collect();
        inputs.scene_deps = p.scene_deps().into_iter()
            .map(|d| (d.from_scene, d.to_scene, d.kind, d.description))
            .collect();
        inputs.beats = p.beats().into_iter()
            .map(|b| ai::BeatSnap {
                scene_ids: p.beat_scene_ids(&b.id),
                id: b.id,
                title: b.title,
                body: b.body,
                act: b.act,
                point: b.point,
            })
            .collect();
        inputs.beat_links = p.beat_links().into_iter()
            .map(|l| (l.from_beat, l.to_beat, l.kind, l.description))
            .collect();
        inputs.events = p.timeline_events().into_iter()
            .map(|e| ai::EventSnap {
                id: e.id,
                title: e.title,
                story_time: e.story_time,
                story_sort: e.story_sort,
                duration: e.duration,
                characters: e.characters,
                location: e.location,
                description: e.description,
            })
            .collect();
        let char_names: std::collections::HashMap<String, String> =
            inputs.characters.iter().map(|(id, n, ..)| (id.clone(), n.clone())).collect();
        let world_names: std::collections::HashMap<String, String> =
            inputs.world.iter().map(|(id, t, ..)| (id.clone(), t.clone())).collect();
        let scene_names: std::collections::HashMap<String, String> =
            inputs.scenes.iter().map(|s| (s.id.clone(), s.title.clone())).collect();
        inputs.materials = p.material_cards().into_iter()
            .map(|card| {
                let link_labels = card.links.iter().filter_map(|link| {
                    if let Some(id) = link.strip_prefix("character:") {
                        Some(format!("人物·{}",
                            char_names.get(id).cloned().unwrap_or_else(|| id.to_string())))
                    } else if let Some(id) = link.strip_prefix("world:") {
                        Some(format!("设定·{}",
                            world_names.get(id).cloned().unwrap_or_else(|| id.to_string())))
                    } else if let Some(id) = link.strip_prefix("scene:") {
                        Some(format!("场景·{}",
                            scene_names.get(id).cloned().unwrap_or_else(|| id.to_string())))
                    } else {
                        None
                    }
                }).collect();
                ai::MaterialSnap {
                    id: card.id,
                    title: card.title,
                    kind_label: crate::canvas::kind_label(&card.kind).to_string(),
                    excerpt: card.excerpt,
                    source: card.source,
                    tags: card.tags,
                    link_labels,
                }
            })
            .collect();
        let query: String = target_name.chars().take(80).collect();
        inputs.citations = p
            .lexical_search_scoped(&query, 6, &SearchScope::whole())
            .into_iter()
            .map(|c| (c.title, c.snippet, c.kind))
            .collect();
        inputs
    }

    /// Open the structure AI panel for one object: assemble
    /// context and show it for review. Nothing is sent yet,
    /// nothing is written. `object_kind` distinguishes the
    /// two plot targets (scene card vs Beat card).
    pub(crate) fn open_struct_ai(
        &mut self,
        action: StructAction,
        object_kind: &str,
        object_id: &str,
        cx: &mut Context<Self>,
    ) {
        self.flush_pending();
        let Some(p) = &self.project else {
            self.status_msg = "先打开一个项目".into();
            cx.notify();
            return;
        };
        // (module, title, aliases, target_text, fix field, fix original)
        let found: Option<(Module, String, String, String, &'static str, String)> =
            match (action, object_kind) {
                (StructAction::CharacterCheck, _) => p.characters().into_iter()
                    .find(|c| c.id == object_id)
                    .map(|c| {
                        let target = [
                            field_line("姓名", &c.name),
                            field_line("别名", &c.aliases),
                            field_line("年龄", &c.age),
                            field_line("身份", &c.identity),
                            field_line("当前状态", &c.status),
                            field_line("性格", &clip(&c.personality, 400)),
                            field_line("目标与动机", &clip(&c.goal, 300)),
                            field_line("背景", &clip(&c.background, 500)),
                            field_line("人际关系", &clip(&c.relationships, 400)),
                            field_line("弧线/外貌/优缺点", &clip(&c.arc, 400)),
                        ].join("\n");
                        (Module::Characters, c.name.clone(), c.aliases.clone(),
                         target, "人际关系", c.relationships.clone())
                    }),
                (StructAction::PlotCheck, "beat") => p.beats().into_iter()
                    .find(|b| b.id == object_id)
                    .map(|b| {
                        let target = [
                            field_line("Beat", &b.title),
                            field_line("幕 / 结构点",
                                &format!("{} / {}", b.act, b.point)),
                            field_line("分组", &b.group_name),
                            field_line("正文", &clip(&b.body, 800)),
                        ].join("\n");
                        (Module::Plot, b.title.clone(), b.tags.clone(),
                         target, "Beat 正文", b.body.clone())
                    }),
                (StructAction::PlotCheck, _) => p.all_scenes().into_iter()
                    .find(|sc| sc.id == object_id)
                    .map(|sc| {
                        let meta = p.entity_meta("scene", &sc.id);
                        let body = p.read_scene_body(&sc.id, "zh");
                        let target = [
                            field_line("场景", &sc.title),
                            field_line("POV", &sc.pov),
                            field_line("地点", &sc.location),
                            field_line("核心冲突", &sc.conflict),
                            field_line("出场人物", &meta.characters_present),
                            if meta.synopsis.trim().is_empty() {
                                format!("正文摘录（非 AI 摘要）：{}", clip(&body, 600))
                            } else {
                                field_line("梗概", &clip(&meta.synopsis, 400))
                            },
                        ].join("\n");
                        (Module::Plot, sc.title.clone(), String::new(),
                         target, "核心冲突", sc.conflict.clone())
                    }),
                (StructAction::MaterialSummary, _) => p.research_item(object_id)
                    .map(|item| {
                        let source = crate::canvas::card_source(
                            &item.kind, &item.url, &item.path);
                        let target = [
                            field_line("素材", &item.title),
                            field_line("类型",
                                crate::canvas::kind_label(&item.kind)),
                            field_line("标签", &item.tags),
                            field_line("现有摘要", &clip(&item.summary, 300)),
                            format!("正文：{}", clip(&item.body, 1500)),
                            format!("出处：{source}"),
                        ].join("\n");
                        (Module::Knowledge, item.title.clone(), item.tags.clone(),
                         target, "摘要", item.summary.clone())
                    }),
                (StructAction::WorldCheck, _) => p.world_entries().into_iter()
                    .find(|e| e.id == object_id)
                    .map(|e| {
                        let target = [
                            field_line("设定", &e.title),
                            field_line("分类", &e.category),
                            field_line("标签", &e.tags),
                            field_line("状态", &e.status),
                            format!("设定正文：{}", clip(&e.body, 1200)),
                        ].join("\n");
                        (Module::World, e.title.clone(), e.tags.clone(),
                         target, "设定正文", e.body.clone())
                    }),
                (StructAction::TimelineCheck, _) => p.timeline_events().into_iter()
                    .find(|e| e.id == object_id)
                    .map(|e| {
                        let target = [
                            field_line("事件", &e.title),
                            field_line("故事时间", &e.story_time),
                            format!("排序值：{}", e.story_sort),
                            field_line("持续时间", &e.duration),
                            field_line("关联人物", &e.characters),
                            field_line("地点", &e.location),
                            field_line("描述", &clip(&e.description, 600)),
                        ].join("\n");
                        (Module::Timeline, e.title.clone(), e.characters.clone(),
                         target, "描述", e.description.clone())
                    }),
            };
        let Some((module, title, aliases, target_text, fix_field, fix_original)) = found
        else {
            self.status_msg = format!("{}：对象不存在（可能已被删除）", action.label());
            cx.notify();
            return;
        };
        let scope = p.ai_read_scope();
        let inputs = self.struct_inputs(object_id, &title, &aliases);
        let context = ai::assemble_structure_context(action, &inputs, scope);
        let (model_note, blocked_note) = self.scene_model_note();
        self.module = module;
        if module == Module::Knowledge {
            self.open_section("knowledge:material-canvas");
        }
        self.struct_ai = Some(StructAiState {
            action,
            object_kind: object_kind.to_string(),
            object_id: object_id.to_string(),
            object_title: title.clone(),
            module,
            target_text,
            anchor: ai::FieldAnchor::capture(
                object_kind, object_id, fix_field, &fix_original),
            context,
            expanded: None,
            phase: SceneAiPhase::Confirm,
            problems: String::new(),
            suggestion: String::new(),
            history_id: None,
            blocked_note,
            model_note,
        });
        self.status_msg = format!(
            "{}「{}」：上下文已组装，请确认带入项后生成（未发送、未改数据；AI 可读范围：{}）",
            action.label(), title, scope.label()
        );
        cx.notify();
    }

    /// Send the confirmed context through the shared pipeline.
    pub(crate) fn generate_struct_ai(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.struct_ai.clone() else { return };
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
        let prompt = ai::structure_prompt(
            state.action,
            &state.object_title,
            &state.target_text,
            &state.anchor.field_label,
            &state.context,
        );
        if let Some(s) = &mut self.struct_ai {
            s.phase = SceneAiPhase::Generating;
            s.problems.clear();
            s.suggestion.clear();
        }
        self.start_generation(
            crate::ui::ai_page::GenJob {
                kind: state.action.history_kind(),
                prompt_id: state.action.prompt_id(),
                prompt,
                instruction: state.action.instruction().to_string(),
                input_summary: format!(
                    "{}「{}」；{}",
                    state.action.label(),
                    state.object_title,
                    ai::context_summary(&state.context)
                ),
                original_text: state.anchor.original.clone(),
                scene_id: if state.object_kind == "scene" {
                    state.object_id.clone()
                } else {
                    String::new()
                },
                lang: "zh".into(),
                sel: None,
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
        if !self.ai_busy {
            let (model_note, blocked_note) = self.scene_model_note();
            if let Some(s) = &mut self.struct_ai {
                s.phase = SceneAiPhase::Confirm;
                s.model_note = model_note;
                if s.blocked_note.is_empty() {
                    s.blocked_note = blocked_note;
                }
            }
        }
        cx.notify();
    }

    /// Current value of the anchored field, re-read from the
    /// store (None = object gone).
    fn struct_field_current(&self, state: &StructAiState) -> Option<String> {
        let p = self.project.as_ref()?;
        let id = &state.object_id;
        match state.object_kind.as_str() {
            "character" => p.characters().into_iter()
                .find(|c| &c.id == id).map(|c| c.relationships),
            "scene" => p.all_scenes().into_iter()
                .find(|sc| &sc.id == id).map(|sc| sc.conflict),
            "beat" => p.beats().into_iter()
                .find(|b| &b.id == id).map(|b| b.body),
            "material" => p.research_item(id).map(|i| i.summary),
            "world" => p.world_entries().into_iter()
                .find(|e| &e.id == id).map(|e| e.body),
            "event" => p.timeline_events().into_iter()
                .find(|e| &e.id == id).map(|e| e.description),
            _ => None,
        }
    }

    /// Accept the reviewed single-field suggestion: read-only
    /// refused, anchor drift refused, only that field written
    /// (store `ensure_writable` is the second guard).
    pub(crate) fn accept_struct_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.struct_ai.clone() else { return };
        if state.suggestion.trim().is_empty() {
            self.status_msg =
                "无可采纳的修改建议（报告型结果，关闭即可，未改任何数据）".into();
            cx.notify();
            return;
        }
        if self.project.as_ref().map(|p| p.is_read_only()).unwrap_or(false) {
            self.status_msg =
                "只读实例不能写数据：建议未写入（可在可写实例重新生成）".into();
            cx.notify();
            return;
        }
        self.flush_pending();
        let Some(current) = self.struct_field_current(&state) else {
            self.status_msg = "对象已被删除，已拒绝写入".into();
            cx.notify();
            return;
        };
        if let Err(e) = state.anchor.verify(&current, &state.suggestion) {
            self.status_msg = format!("{e}");
            cx.notify();
            return;
        }
        let suggestion = state.suggestion.trim().to_string();
        let id = state.object_id.clone();
        let result: anyhow::Result<()> = (|| {
            let p = self.project.as_mut()
                .ok_or_else(|| anyhow::anyhow!("项目未打开"))?;
            match state.object_kind.as_str() {
                "character" => {
                    let mut c = p.characters().into_iter().find(|c| c.id == id)
                        .ok_or_else(|| anyhow::anyhow!("人物不存在"))?;
                    c.relationships = suggestion.clone();
                    p.save_character(&mut c)
                }
                "scene" => {
                    let mut sc = p.all_scenes().into_iter().find(|s| s.id == id)
                        .ok_or_else(|| anyhow::anyhow!("场景不存在"))?;
                    sc.conflict = suggestion.clone();
                    p.update_scene_meta(&sc)
                }
                "beat" => {
                    let mut b = p.beats().into_iter().find(|b| b.id == id)
                        .ok_or_else(|| anyhow::anyhow!("Beat 不存在"))?;
                    b.body = suggestion.clone();
                    p.save_beat(&mut b)
                }
                "material" => {
                    let mut item = p.research_item(&id)
                        .ok_or_else(|| anyhow::anyhow!("素材不存在"))?;
                    item.summary = suggestion.clone();
                    p.save_research_item(&mut item)
                }
                "world" => {
                    let mut e = p.world_entries().into_iter().find(|e| e.id == id)
                        .ok_or_else(|| anyhow::anyhow!("设定不存在"))?;
                    e.body = suggestion.clone();
                    p.save_world_entry(&mut e)
                }
                "event" => {
                    let mut e = p.timeline_events().into_iter().find(|e| e.id == id)
                        .ok_or_else(|| anyhow::anyhow!("事件不存在"))?;
                    e.description = suggestion.clone();
                    p.save_timeline_event(&mut e)
                }
                _ => Err(anyhow::anyhow!("未知对象类型，已拒绝写入")),
            }
        })();
        match result {
            Ok(()) => {
                self.mark_history(&state.history_id, 1, Some(&state.anchor.original));
                // Refresh the detail input so the next autosave
                // cannot revert the accepted field.
                match state.object_kind.as_str() {
                    "character" if self.sel_character.as_deref() == Some(&id) => {
                        self.char_relationships.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    "scene" if self.sel_scene.as_deref() == Some(&id) => {
                        self.scene_conflict.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    "beat" if self.sup.beat_sel.as_deref() == Some(&id) => {
                        self.sup.beat_body.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    "material" if self.sup.research_sel.as_deref() == Some(&id) => {
                        self.sup.res_summary.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    "world" if self.sel_world.as_deref() == Some(&id) => {
                        self.world_body.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    "event" if self.sel_event.as_deref() == Some(&id) => {
                        self.evt_desc.update(cx, |s, cx| {
                            s.set_value(suggestion.clone(), window, cx)
                        });
                    }
                    _ => {}
                }
                self.struct_ai = None;
                self.status_msg = format!(
                    "已采纳建议（只写入「{}」的{}字段；可在 AI 历史查看记录）",
                    state.object_title, state.anchor.field_label
                );
            }
            Err(e) => self.status_msg = format!("写入失败：{e}（未改其他数据）"),
        }
        cx.notify();
    }

    pub(crate) fn reject_struct_ai(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.struct_ai.take() {
            self.mark_history(&state.history_id, -1, None);
        }
        self.status_msg = "已拒绝 AI 建议，未改任何数据".into();
        cx.notify();
    }

    pub(crate) fn struct_ai_open_for(&self, module: Module) -> bool {
        self.struct_ai.as_ref().is_some_and(|s| s.module == module)
    }

    /// The structure panel, rendered at the top of the object's
    /// own page only.
    pub(crate) fn struct_ai_panel_for(
        &self,
        module: Module,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> Div {
        match &self.struct_ai {
            Some(s) if s.module == module => self.struct_ai_panel(t, cx),
            _ => div(),
        }
    }

    fn struct_ai_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(state) = &self.struct_ai else { return div() };
        let scope = self.project.as_ref()
            .map(|p| p.ai_read_scope())
            .unwrap_or(ai::AiReadScope::Selection);
        let mut panel = card(t)
            .border_color(t.accent)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(section_title(t, &format!(
                        "{}「{}」（本页内 · 就地确认）",
                        state.action.label(), state.object_title)))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(state.model_note.clone()),
                    )
                    .child(btn(t, "struct-ai-close", "关闭", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.struct_ai = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .p(px(space::S3))
                    .rounded(px(radius::MD))
                    .bg(t.bg_app)
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!("检查对象（始终带入）：\n{}", state.target_text)),
            );

        panel = panel.child(field_label(t, &format!(
            "自动带入的上下文（{}；AI 可读范围：{}，超出范围的项默认不带入，勾选即本次授权）",
            ai::context_summary(&state.context), scope.label())));
        if state.context.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("未组装到额外上下文，将仅依据检查对象本身生成。"),
            );
        }
        let mut chips = div().flex().flex_wrap().gap(px(space::S2));
        for (i, item) in state.context.iter().enumerate() {
            let included = item.included;
            let within = item.within_scope(scope);
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("struct-ctx-{i}")))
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
                        if let Some(s) = &mut this.struct_ai {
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

        if !state.blocked_note.is_empty() {
            panel = panel
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.amber)
                        .child(state.blocked_note.clone()),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(space::S2))
                        .child(btn(t, "struct-ai-goto-models", "去 AI 页模型管理", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.module = Module::Ai;
                                cx.notify();
                            })))
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                .text_color(t.text_muted)
                                .child("本地规则检查照常可用：Knowledge 检查中心 / 时间线冲突卡（只报告）。"),
                        ),
                );
        }

        match state.phase {
            SceneAiPhase::Confirm => {
                if state.blocked_note.is_empty() {
                    panel = panel.child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .child(btn(t, "struct-ai-generate",
                                format!("生成{}", state.action.label()), true)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.generate_struct_ai(cx);
                                })))
                            .child(
                                div()
                                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "发送内容 = 检查对象 + 上面勾选的上下文；结果报告优先，可选建议只改「{}」一个字段，Diff 确认才写入。",
                                        state.anchor.field_label)),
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
                    .child(btn(t, "struct-ai-cancel", "取消生成", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.cancel_ai();
                            cx.notify();
                        }),
                    ));
            }
            SceneAiPhase::Review => {
                if !state.problems.is_empty() {
                    panel = panel
                        .child(field_label(t, state.action.report_label()))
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
                    panel = panel.child(field_label(t, &format!(
                        "Diff Review：「{}」原文 → 建议（删除线=删去，强调色=新增；接受只写此字段）",
                        state.anchor.field_label)));
                    match ai::diff_spans(&state.anchor.original, &state.suggestion, 600) {
                        Some(spans) => {
                            let mut row = div().flex().flex_wrap();
                            for (kind, text) in spans {
                                row = row.child(
                                    div()
                                        .text_size(px(crate::theme::scaled_text(
                                            text_size::BASE)))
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
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_muted)
                                    .child(format!(
                                        "字段较长，未做字级差异高亮；下方为建议全文，原文「{}」：{}",
                                        state.anchor.field_label,
                                        clip(&state.anchor.original, 300))),
                            );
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
                        }
                    }
                }
                let mut actions = div().flex().flex_wrap().gap(px(space::S2));
                if !state.suggestion.is_empty() {
                    actions = actions.child(
                        btn(t, "struct-ai-accept",
                            format!("接受（只写{}）", state.anchor.field_label), true)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.accept_struct_ai(window, cx);
                            })),
                    );
                }
                actions = actions
                    .child(btn(t, "struct-ai-reject", "拒绝（不改数据）", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reject_struct_ai(cx);
                        })))
                    .child(btn(t, "struct-ai-regen", "再生成", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            let old = this.struct_ai.as_ref()
                                .and_then(|s| s.history_id.clone());
                            this.mark_history(&old, -1, None);
                            if let Some(s) = &mut this.struct_ai {
                                s.history_id = None;
                                s.phase = SceneAiPhase::Confirm;
                            }
                            this.generate_struct_ai(cx);
                        }),
                    ));
                panel = panel.child(actions);
            }
        }
        panel
    }
}
