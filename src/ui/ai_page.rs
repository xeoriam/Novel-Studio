//! AI Assistant overview page (v3.2: model management + history
//! overview; daily writing AI lives in the Manuscript scene,
//! see `scene_ai`) and AI actions (summary, grounded Q&A, character
//! deep check, RAG index build, paragraph translation, revision,
//! selection rewrite, history, recall test).
//! Prompt text lives in `crate::ai::prompts` (versioned).
//!
//! v0.7.0: all generations go through one pipeline — a background
//! thread talks to Ollama (streaming NDJSON by default, non-streaming
//! fallback), deltas arrive over a channel and refresh the UI
//! incrementally, cancellation is a shared flag, and every result is
//! recorded in `ai_history`. Without a model the app is in
//! 本地规则模式 and AI buttons explain the enable steps.

use super::*;

/// One generation job through the shared pipeline.
#[derive(Clone)]
pub(crate) struct GenJob {
    pub(crate) kind: &'static str, // revision/selection/summary/qa/translate/deep-check
    pub(crate) prompt_id: &'static str,
    pub(crate) prompt: String,
    pub(crate) instruction: String,
    pub(crate) input_summary: String,
    pub(crate) original_text: String,
    pub(crate) scene_id: String,
    pub(crate) lang: String,
    pub(crate) sel: Option<ai::Selection>,
    pub(crate) para_idx: Option<usize>,
    pub(crate) local_prefix: Option<String>,
}

enum GenMsg {
    Delta(String),
    Note(String),
    Done(Result<String, String>),
}

enum IndexMsg {
    Event(ai::IndexEvent),
    Vector(store::EmbedDoc, Vec<f32>),
    Done(ai::IndexOutcome),
}

impl NovelStudio {
    pub(crate) fn ollama_model(&self) -> Option<String> {
        match ai::ai_mode(&self.ollama, &self.chat_model) {
            ai::AiMode::Ready { model } => Some(model),
            _ => None,
        }
    }

    pub(crate) fn ai_mode(&self) -> ai::AiMode {
        ai::ai_mode(&self.ollama, &self.chat_model)
    }

    /// Status text for AI buttons in local-rules mode: enable steps,
    /// not an error dump.
    pub(crate) fn local_rules_msg(&self) -> String {
        ai::enable_ai_steps(&self.ollama_addr, &self.embed_model)
    }

    pub(crate) fn refresh_ai_history(&mut self) {
        self.ai_history_cache = match &self.project {
            Some(p) => p.ai_history(30),
            None => Vec::new(),
        };
    }

    fn record_history(&mut self, entry: store::AiHistoryEntry) -> Option<String> {
        let id = match self.project.as_mut() {
            Some(p) => p.record_ai_history(&entry).ok(),
            None => None,
        };
        self.refresh_ai_history();
        id
    }

    pub(crate) fn mark_history(&mut self, id: &Option<String>, adopted: i64, snapshot: Option<&str>) {
        if let (Some(id), Some(p)) = (id, self.project.as_mut()) {
            let _ = p.set_ai_history_adopted(id, adopted, snapshot);
        }
        self.refresh_ai_history();
    }

    pub(crate) fn cancel_ai(&mut self) {
        self.ai_cancel.store(true, Ordering::Relaxed);
        self.status_msg = "正在取消生成…".into();
    }

    /// Shared generation pipeline: background thread + channel +
    /// incremental UI refresh, cancellable, timeout-bounded, result
    /// recorded to ai_history and dispatched by kind. The manuscript
    /// is never touched here — Diff Review decides.
    pub(crate) fn start_generation(&mut self, job: GenJob, cx: &mut Context<Self>) {
        // v3.2.0: local Ollama first; when no local model but
        // the user explicitly enabled a remote endpoint, use it
        // (non-streaming, https never downgraded). Neither =
        // honest local-rules explanation, never a fake result.
        let remote = if self.ollama_model().is_none() {
            self.remote_ready()
        } else {
            None
        };
        let Some(model) = self
            .ollama_model()
            .or_else(|| remote.as_ref().map(|c| c.model.clone()))
        else {
            self.status_msg = self.local_rules_msg();
            cx.notify();
            return;
        };
        if self.ai_busy {
            self.status_msg = "已有 AI 生成进行中，可先取消".into();
            cx.notify();
            return;
        }
        self.ai_busy = true;
        self.ai_stream_text.clear();
        self.ai_cancel.store(false, Ordering::Relaxed);
        let cancel = self.ai_cancel.clone();
        let addr = self.ollama_addr.clone();
        let timeout = self.ai_timeout_secs;
        let stream = self.ai_stream && remote.is_none();
        self.status_msg = if remote.is_some() {
            format!(
                "AI 生成中（远程 {model}，非流式，超时 {timeout} 秒；取消为丢弃结果）…"
            )
        } else {
            format!(
                "AI 生成中（{model}，{}，超时 {timeout} 秒，可取消）…",
                if stream { "流式" } else { "非流式" }
            )
        };
        let (tx, rx) = std::sync::mpsc::channel::<GenMsg>();
        let prompt = job.prompt.clone();
        let model2 = model.clone();
        std::thread::spawn(move || {
            let received = Arc::new(AtomicBool::new(false));
            let result = if let Some(cfg) = &remote {
                ai::generate_remote(cfg, &prompt, 0.7, timeout)
                    .map_err(|e| format!("{e}"))
            } else if stream {
                let tx2 = tx.clone();
                let received2 = received.clone();
                match ai::generate_stream_at(&addr, &model2, &prompt, timeout, &cancel, |d| {
                    received2.store(true, Ordering::Relaxed);
                    let _ = tx2.send(GenMsg::Delta(d.to_string()));
                }) {
                    Ok(text) => Ok(text),
                    Err(e) => {
                        if ai::should_fallback_to_non_stream(
                            received.load(Ordering::Relaxed),
                            cancel.load(Ordering::Relaxed),
                        ) {
                            let _ = tx.send(GenMsg::Note(format!(
                                "流式生成失败（{e}），已回退非流式重试一次"
                            )));
                            ai::generate_at_timeout(&addr, &model2, &prompt, timeout)
                                .map_err(|e| format!("{e}"))
                        } else {
                            Err(format!("{e}"))
                        }
                    }
                }
            } else {
                ai::generate_at_timeout(&addr, &model2, &prompt, timeout)
                    .map_err(|e| format!("{e}"))
            };
            let _ = tx.send(GenMsg::Done(result));
        });
        cx.spawn(async move |this, cx| {
            let mut finished = false;
            while !finished {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let mut msgs = Vec::new();
                loop {
                    match rx.try_recv() {
                        Ok(m) => msgs.push(m),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            msgs.push(GenMsg::Done(Err("生成线程异常结束".into())));
                            break;
                        }
                    }
                }
                if msgs.is_empty() {
                    continue;
                }
                finished = msgs.iter().any(|m| matches!(m, GenMsg::Done(_)));
                let job = job.clone();
                let model = model.clone();
                let _ = this.update(cx, |this, cx| {
                    for m in msgs {
                        match m {
                            GenMsg::Delta(d) => this.ai_stream_text.push_str(&d),
                            GenMsg::Note(n) => this.status_msg = n,
                            GenMsg::Done(result) => {
                                this.finish_generation(&job, &model, result)
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn finish_generation(&mut self, job: &GenJob, model: &str, result: Result<String, String>) {
        self.ai_busy = false;
        // Cancel-discard: a remote request already sent cannot
        // be recalled; its result is dropped, never applied.
        let result = if result.is_ok() && self.ai_cancel.load(Ordering::Relaxed) {
            Err("已取消（用户中止）".to_string())
        } else {
            result
        };
        let text = match result {
            Ok(t) => t,
            Err(e) => {
                if job.kind.starts_with("scene-") {
                    if let Some(s) = &mut self.scene_ai {
                        s.phase = SceneAiPhase::Confirm;
                    }
                }
                if job.kind.starts_with("struct-") {
                    if let Some(s) = &mut self.struct_ai {
                        s.phase = SceneAiPhase::Confirm;
                    }
                }
                self.status_msg = if e.contains("已取消") {
                    "生成已取消，原稿未改动".into()
                } else {
                    format!("AI 生成失败: {e}（本地规则模式功能不受影响）")
                };
                return;
            }
        };
        // Selection replies carry 【建议】+【原因】; store them split.
        // Scene consistency stores the fix (or report) as output.
        let (output, reason) = if job.kind == "selection"
            || job.kind == "scene-polish"
            || job.kind == "scene-expand"
        {
            ai::parse_scene_rewrite(&text)
        } else if job.kind == "scene-consistency" || job.kind.starts_with("struct-") {
            // Report-first: 【问题】 report + optional 【建议】 fix.
            let r = ai::parse_consistency_reply(&text);
            match r.fix {
                Some(fix) => (fix, r.problems),
                None => (String::new(), r.problems),
            }
        } else {
            (text.clone(), String::new())
        };
        let entry = store::AiHistoryEntry {
            kind: job.kind.to_string(),
            model: model.to_string(),
            prompt_id: job.prompt_id.to_string(),
            prompt_version: ai::prompt_version(job.prompt_id).to_string(),
            instruction: job.instruction.clone(),
            input_summary: job.input_summary.clone(),
            original_text: job.original_text.clone(),
            output: output.clone(),
            reason: reason.clone(),
            scene_id: job.scene_id.clone(),
            lang: job.lang.clone(),
            sel_start: job
                .sel
                .as_ref()
                .map(|s| s.start as i64)
                .or_else(|| job.para_idx.map(|i| i as i64))
                .unwrap_or(-1),
            sel_end: job.sel.as_ref().map(|s| s.end as i64).unwrap_or(-1),
            ..Default::default()
        };
        let history_id = self.record_history(entry);
        match job.kind {
            "revision" => {
                self.ai_suggestion = Some((job.original_text.clone(), output));
                self.ai_suggestion_history = history_id;
                self.status_msg =
                    "AI 建议已生成，请在 Diff Review 中确认（未自动修改原稿）".into();
            }
            "selection" => {
                if let Some(sel) = &job.sel {
                    self.sel_suggestion = Some(SelSuggestion {
                        sel: sel.clone(),
                        instruction: job.instruction.clone(),
                        suggestion: output,
                        reason,
                        history_id,
                    });
                }
                self.status_msg =
                    "选区改写建议已生成，请在 Diff Review 确认（只替换选区）".into();
            }
            "summary" => {
                self.ai_summary = Some(output);
                self.status_msg = "场景摘要已生成（仅供参考，未写入正文）".into();
            }
            "qa" => {
                self.ai_answer = Some(output);
                self.status_msg = "设定查询已回答（附引用溯源）".into();
            }
            "translate" => {
                if let Some(idx) = job.para_idx {
                    self.para_suggestion = Some((idx, job.original_text.clone(), output));
                    self.para_history_id = history_id;
                }
                self.status_msg =
                    "逐段译文建议已生成，请在 Diff Review 确认（未自动写入）".into();
            }
            "scene-polish" | "scene-expand" | "scene-consistency" | "scene-continue" => {
                // v3.2.0 in-place review: fill the scene panel if
                // it is still open; history keeps the record
                // either way.
                match &mut self.scene_ai {
                    Some(s) if s.action.history_kind() == job.kind => {
                        s.phase = SceneAiPhase::Review;
                        s.history_id = history_id;
                        if job.kind == "scene-consistency" {
                            s.problems = reason;
                            s.suggestion = output;
                            s.reason = String::new();
                        } else if job.kind == "scene-continue" {
                            s.suggestion = output.trim().to_string();
                            s.reason = "续写将插入锚点段落之后（新段落）".into();
                        } else {
                            s.suggestion = output;
                            s.reason = reason;
                        }
                        self.status_msg =
                            "AI 建议已生成，请在正文旁就地 Diff 确认（未自动修改原稿）".into();
                    }
                    _ => {
                        self.status_msg =
                            "AI 建议已生成并记入 AI 历史（场景面板已关闭，可在 AI 页历史重开）".into();
                    }
                }
            }
            kind if kind.starts_with("struct-") => {
                // v3.3.0 in-page review on the object's own page;
                // history keeps the record either way.
                match &mut self.struct_ai {
                    Some(s) if s.action.history_kind() == kind => {
                        s.phase = SceneAiPhase::Review;
                        s.history_id = history_id;
                        s.problems = reason;
                        s.suggestion = output;
                        self.status_msg =
                            "AI 检查报告已生成，请在本页就地确认（只报告，未改任何数据）".into();
                    }
                    _ => {
                        self.status_msg =
                            "AI 检查报告已生成并记入 AI 历史（结构面板已关闭，可在 AI 页历史查看）".into();
                    }
                }
            }
            "deep-check" => {
                let local = job.local_prefix.clone().unwrap_or_default();
                self.ai_check = Some(format!("{local}\n\nAI 深度检查（仅供参考）：\n{output}"));
                self.status_msg = "人物一致性检查完成（只报告，未改稿）".into();
            }
            _ => {}
        }
    }

    /// AI chapter/scene summary. Result shown only; never written.
    pub(crate) fn run_ai_summary(&mut self, cx: &mut Context<Self>) {
        let body = self.body_zh.read(cx).value().to_string();
        if body.trim().is_empty() {
            self.status_msg = "当前场景为空，无可摘要内容".into();
            cx.notify();
            return;
        }
        self.start_generation(
            GenJob {
                kind: "summary",
                prompt_id: "scene-summary",
                prompt: ai::summary_prompt(&body),
                instruction: String::new(),
                input_summary: store::input_summary(&body),
                original_text: body,
                scene_id: self.sel_scene.clone().unwrap_or_default(),
                lang: "zh".into(),
                sel: None,
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
    }

    /// Setting Q&A: local retrieval first (citations shown), then the
    /// model answers grounded in the snippets. Without a model the
    /// citations alone are shown — no fake answer (本地规则模式）.
    pub(crate) fn run_ai_query(&mut self, cx: &mut Context<Self>) {
        let query = self.ai_query.read(cx).value().to_string();
        if query.trim().is_empty() {
            self.status_msg = "请先输入设定查询问题".into();
            cx.notify();
            return;
        }
        let scope = SearchScope {
            whole_project: self.ctx_project,
            scene_id: if self.ctx_scene { self.sel_scene.clone() } else { None },
            character_id: if self.ctx_character { self.sel_character.clone() } else { None },
            world_id: if self.ctx_world { self.sel_world.clone() } else { None },
            include_research: self.sup.ctx_research,
        };
        if scope.is_empty() {
            self.status_msg = "请先在上下文选择器中勾选至少一个范围（当前场景/指定人物/指定设定/整个项目）".into();
            cx.notify();
            return;
        }
        if self.rag_semantic {
            let Some(project) = &self.project else { return };
            let detail = project.embedding_detail(&self.embed_model);
            if detail.indexed == 0 {
                self.status_msg = format!(
                    "语义检索不可用：向量索引为空（{} 个分块待索引）。请先在 Knowledge 页构建索引（需 Ollama + {} 模型）；词法检索在本地规则模式下照常可用",
                    detail.total, self.embed_model);
                cx.notify();
                return;
            }
            let dir = project.dir.clone();
            let addr = self.ollama_addr.clone();
            let embed_model = self.embed_model.clone();
            let embed_timeout = self.embed_timeout_secs;
            self.ai_busy = true;
            self.ai_answer = None;
            self.status_msg = format!(
                "语义检索中（向量索引 {}/{}，{} 个分块待更新）…",
                detail.indexed, detail.total, detail.stale
            );
            cx.spawn(async move |this, cx| {
                let query2 = query.clone();
                let result = cx.background_executor().spawn(async move {
                    let qvec = ai::embed_at_timeout(&addr, &embed_model, &query2, embed_timeout)
                        .map_err(|e| format!("问题向量化失败: {e}（确认 Ollama 已启动并已 ollama pull {embed_model}）"))?;
                    let p = Project::open_read_only(&dir).map_err(|e| e.to_string())?;
                    Ok::<Vec<Citation>, String>(
                        p.semantic_search(&qvec, &embed_model, 6, &scope),
                    )
                }).await;
                let _ = this.update(cx, |this, cx| {
                    this.ai_busy = false;
                    match result {
                        Ok(citations) => {
                            let n = citations.len();
                            this.citations = citations;
                            this.lexical_note =
                                "语义检索（向量余弦），无同义词扩展".into();
                            if n == 0 {
                                this.status_msg = "语义检索无命中".into();
                            } else if this.ollama_model().is_some() {
                                this.start_qa_generation(&query, cx);
                                return;
                            } else {
                                this.status_msg = format!(
                                    "语义检索命中 {n} 条引用（{}，只显示引用）",
                                    this.ai_mode().label()
                                );
                            }
                        }
                        Err(e) => this.status_msg = e,
                    }
                    cx.notify();
                });
            }).detach();
            cx.notify();
            return;
        }
        self.citations = match &self.project {
            Some(p) => p.lexical_search_scoped(&query, 6, &scope),
            None => Vec::new(),
        };
        let expansions = self
            .project
            .as_ref()
            .map(|p| p.synonym_expansions(&query))
            .unwrap_or_default();
        self.lexical_note = if expansions.is_empty() {
            format!("词法检索（{}），本次无同义词扩展命中", scope.describe())
        } else {
            format!(
                "词法检索（{}），同义词/别名扩展：{}",
                scope.describe(),
                expansions.join("、")
            )
        };
        self.ai_answer = None;
        if self.citations.is_empty() {
            self.status_msg = "词法检索无命中，无法基于设定回答".into();
            cx.notify();
            return;
        }
        if self.ollama_model().is_none() {
            self.status_msg = format!(
                "已做本地词法检索（见 Citation Panel）；{}，不生成回答",
                self.ai_mode().label()
            );
            cx.notify();
            return;
        }
        self.start_qa_generation(&query, cx);
    }

    fn start_qa_generation(&mut self, query: &str, cx: &mut Context<Self>) {
        let context = self
            .citations
            .iter()
            .enumerate()
            .map(|(i, c)| format!("[{}] {}：{}", i + 1, c.title, c.snippet))
            .collect::<Vec<_>>()
            .join("\n");
        self.start_generation(
            GenJob {
                kind: "qa",
                prompt_id: "grounded-qa",
                prompt: ai::grounded_qa_prompt(&context, query),
                instruction: query.to_string(),
                input_summary: store::input_summary(query),
                original_text: context,
                scene_id: String::new(),
                lang: "zh".into(),
                sel: None,
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
    }

    /// Character consistency: local rules always; model deep check
    /// only when ready. Report-only either way.
    pub(crate) fn run_character_deep_check(&mut self, cx: &mut Context<Self>) {
        self.run_check("character");
        let local = if self.check_issues.is_empty() {
            "本地规则检查：未发现人物一致性问题。".to_string()
        } else {
            let lines: Vec<String> = self
                .check_issues
                .iter()
                .map(|i| format!("· {}", i.message))
                .collect();
            format!("本地规则检查发现 {} 处：\n{}", lines.len(), lines.join("\n"))
        };
        if self.ollama_model().is_none() {
            self.ai_check = Some(format!(
                "{local}\n\n{}，未做 AI 深度检查（不伪造结果）。{}",
                self.ai_mode().label(),
                self.local_rules_msg()
            ));
            cx.notify();
            return;
        }
        let profiles = self
            .project
            .as_ref()
            .map(|p| {
                p.characters()
                    .iter()
                    .map(|c| {
                        format!(
                            "{}（别名 {}，{} 岁，{}，状态 {}）：{}；目标：{}",
                            c.name, c.aliases, c.age, c.identity, c.status, c.personality,
                            c.goal
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        self.start_generation(
            GenJob {
                kind: "deep-check",
                prompt_id: "character-deep-check",
                prompt: ai::character_deep_check_prompt(&profiles, &local),
                instruction: String::new(),
                input_summary: store::input_summary(&profiles),
                original_text: profiles,
                scene_id: String::new(),
                lang: "zh".into(),
                sel: None,
                para_idx: None,
                local_prefix: Some(local),
            },
            cx,
        );
    }

    /// Build / rebuild / retry-failed the vector index in a background
    /// thread: per-chunk progress events, bounded per-chunk retry,
    /// per-chunk timeout, cooperative cancel, persisted index state.
    pub(crate) fn build_rag_index(&mut self, rebuild_all: bool, only_failed: bool, cx: &mut Context<Self>) {
        if self.embed_busy {
            return;
        }
        let Some(project) = &self.project else {
            self.rag_status = "无当前项目".into();
            cx.notify();
            return;
        };
        if matches!(self.ollama, OllamaStatus::NotConnected(_)) {
            self.rag_status = self.local_rules_msg();
            self.status_msg = "本地规则模式：向量索引需要 Ollama，词法检索照常可用".into();
            cx.notify();
            return;
        }
        let model = self.embed_model.clone();
        let addr = self.ollama_addr.clone();
        let timeout = self.embed_timeout_secs;
        let docs: Vec<store::EmbedDoc> = if only_failed {
            let keys = self.embed_failed_keys.clone();
            project
                .embed_documents()
                .into_iter()
                .filter(|d| keys.contains(&d.doc_key))
                .collect()
        } else if rebuild_all {
            project.embed_documents()
        } else {
            project.stale_embed_documents(&model)
        };
        let detail = project.embedding_detail(&model);
        if docs.is_empty() {
            self.rag_status = if only_failed {
                "没有失败分块可重试".into()
            } else {
                format!("向量索引已是最新：{} 个分块（模型 {model}）", detail.total)
            };
            cx.notify();
            return;
        }
        let dir = project.dir.clone();
        self.embed_busy = true;
        self.embed_cancel.store(false, Ordering::Relaxed);
        self.embed_progress = Some((0, docs.len(), String::new()));
        self.rag_status = format!(
            "{} {} 个分块（模型 {model}，单块超时 {timeout} 秒，失败自动重试 {} 次，可取消）…",
            if rebuild_all { "重建索引：" } else if only_failed { "重试失败分块：" } else { "增量索引：" },
            docs.len(),
            ai::DEFAULT_MAX_RETRIES
        );
        let cancel = self.embed_cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel::<IndexMsg>();
        let model2 = model.clone();
        // v0.7.1 project lock: the worker thread must NOT open a second
        // writer on the same project. It only embeds; vectors come back
        // over the channel and the main (lock-holding) Project upserts.
        let _ = &dir;
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let tx3 = tx.clone();
            let outcome = ai::run_index_job(
                &docs,
                ai::DEFAULT_MAX_RETRIES,
                &cancel,
                |doc| ai::embed_at_timeout(&addr, &model2, &doc.content, timeout),
                |doc, vector| {
                    tx3.send(IndexMsg::Vector(doc.clone(), vector.to_vec()))
                        .map_err(|e| anyhow::anyhow!("索引结果通道已关闭: {e}"))
                },
                |event| {
                    let _ = tx2.send(IndexMsg::Event(event));
                },
            );
            let _ = tx.send(IndexMsg::Done(outcome));
        });
        cx.spawn(async move |this, cx| {
            let mut finished = false;
            while !finished {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                let mut msgs = Vec::new();
                loop {
                    match rx.try_recv() {
                        Ok(m) => msgs.push(m),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            msgs.push(IndexMsg::Done(ai::IndexOutcome::default()));
                            break;
                        }
                    }
                }
                if msgs.is_empty() {
                    continue;
                }
                finished = msgs.iter().any(|m| matches!(m, IndexMsg::Done(_)));
                let model = model.clone();
                let _ = this.update(cx, |this, cx| {
                    for m in msgs {
                        match m {
                            IndexMsg::Event(ai::IndexEvent::ChunkStarted { done, total, title }) => {
                                this.embed_progress = Some((done, total, title));
                            }
                            IndexMsg::Event(ai::IndexEvent::ChunkDone { done, total, title }) => {
                                this.embed_progress = Some((done, total, title));
                            }
                            IndexMsg::Event(ai::IndexEvent::ChunkRetrying { title, attempt, max_attempts, error }) => {
                                this.rag_status = format!(
                                    "分块「{title}」第 {attempt}/{max_attempts} 次失败（{error}），重试中…"
                                );
                            }
                            IndexMsg::Event(ai::IndexEvent::ChunkFailed { title, error }) => {
                                this.rag_status =
                                    format!("分块「{title}」重试耗尽仍失败：{error}（继续其余分块）");
                            }
                            IndexMsg::Vector(doc, vector) => {
                                if let Some(p) = this.project.as_mut() {
                                    if let Err(e) = p.upsert_embedding(&doc, &model, &vector) {
                                        this.rag_status = format!("向量写入失败: {e}");
                                    }
                                }
                            }
                            IndexMsg::Done(outcome) => {
                                this.embed_busy = false;
                                this.embed_progress = None;
                                this.embed_failed_keys = outcome
                                    .failed
                                    .iter()
                                    .map(|(k, _, _)| k.clone())
                                    .filter(|k| !k.is_empty())
                                    .collect();
                                let msg = outcome.describe(&model);
                                this.rag_status = msg.clone();
                                this.status_msg = msg.clone();
                                if let Some(p) = this.project.as_mut() {
                                    let _ = p.prune_embeddings();
                                    let detail = p.embedding_detail(&model);
                                    let _ = p.save_index_state(&store::IndexStateInfo {
                                        model: model.clone(),
                                        dim: detail.dim,
                                        indexed: detail.indexed as i64,
                                        total: detail.total as i64,
                                        stale: detail.stale as i64,
                                        last_run_at: store::now_secs(),
                                        last_status: msg,
                                    });
                                }
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// Per-paragraph AI translation suggestion -> Diff Review.
    pub(crate) fn run_para_translate(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(sid) = self.sel_scene.clone() else { return };
        let pairs = match &self.project {
            Some(p) => p.paragraph_alignment(&sid),
            None => return,
        };
        let Some(pair) = pairs.into_iter().find(|p| p.idx == idx) else { return };
        if pair.zh.trim().is_empty() {
            self.status_msg = "该段中文为空，无需翻译".into();
            cx.notify();
            return;
        }
        self.start_generation(
            GenJob {
                kind: "translate",
                prompt_id: "para-translate",
                prompt: ai::para_translate_prompt(&pair.zh),
                instruction: String::new(),
                input_summary: store::input_summary(&pair.zh),
                original_text: pair.en.clone(),
                scene_id: sid,
                lang: "en".into(),
                sel: None,
                para_idx: Some(idx),
                local_prefix: None,
            },
            cx,
        );
    }

    pub(crate) fn check_ollama(&mut self, cx: &mut Context<Self>) {
        self.ollama = OllamaStatus::NotChecked;
        let addr = self.ollama_addr.clone();
        self.status_msg = format!("正在检测 Ollama ({addr})…");
        cx.spawn(async move |this, cx| {
            let status = cx
                .background_executor()
                .spawn(async move { ai::check_ollama_at(&addr) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.ollama = status;
                this.status_msg = match &this.ollama {
                    OllamaStatus::Connected { models } => {
                        format!("Ollama 已连接，模型 {} 个（{}）", models.len(), this.ai_mode().label())
                    }
                    OllamaStatus::NotConnected(_) => {
                        "Ollama 未连接，已进入本地规则模式（检查/词法检索/统计照常）".into()
                    }
                    OllamaStatus::NotChecked => String::new(),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn run_ai_revision(&mut self, cx: &mut Context<Self>) {
        let original = self.body_zh.read(cx).value().to_string();
        if original.trim().is_empty() {
            self.status_msg = "当前场景为空，无可修改内容".into();
            cx.notify();
            return;
        }
        let instruction = {
            let v = self.ai_instruction.read(cx).value().to_string();
            if v.trim().is_empty() {
                "润色语言，保留原意与叙事视角".to_string()
            } else {
                v
            }
        };
        self.ai_suggestion = None;
        self.start_generation(
            GenJob {
                kind: "revision",
                prompt_id: "scene-revision",
                prompt: ai::revision_prompt(&instruction, &original),
                instruction,
                input_summary: store::input_summary(&original),
                original_text: original,
                scene_id: self.sel_scene.clone().unwrap_or_default(),
                lang: "zh".into(),
                sel: None,
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
    }

    /// Selection rewrite: capture the current Manuscript selection,
    /// generate suggestion + reason, Diff Review before applying.
    pub(crate) fn run_selection_rewrite(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.sel_scene.clone() else {
            self.status_msg = "无当前场景".into();
            cx.notify();
            return;
        };
        let body = self.body_zh.read(cx).value().to_string();
        let range = self.body_zh.read(cx).selected_range();
        let sel = match ai::Selection::capture(&sid, "zh", &body, range.start, range.end) {
            Ok(s) => s,
            Err(e) => {
                self.status_msg = format!("{e}");
                cx.notify();
                return;
            }
        };
        let instruction = {
            let v = self.sel_instruction.read(cx).value().to_string();
            if v.trim().is_empty() {
                "润色语言，保留原意与叙事视角".to_string()
            } else {
                v
            }
        };
        self.sel_suggestion = None;
        self.start_generation(
            GenJob {
                kind: "selection",
                prompt_id: "selection-rewrite",
                prompt: ai::selection_rewrite_prompt(&instruction, &sel.original),
                instruction,
                input_summary: store::input_summary(&sel.original),
                original_text: sel.original.clone(),
                scene_id: sid,
                lang: "zh".into(),
                sel: Some(sel),
                para_idx: None,
                local_prefix: None,
            },
            cx,
        );
    }

    /// Accept the selection suggestion: offset/content verification
    /// first (drift = refuse), then replace only the captured range.
    pub(crate) fn accept_selection_rewrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sug) = self.sel_suggestion.clone() else { return };
        if self.sel_scene.as_deref() != Some(sug.sel.scene_id.as_str()) {
            self.status_msg = "选区属于另一场景，已拒绝替换（防错位），请回到原场景重新生成".into();
            cx.notify();
            return;
        }
        let body = self.body_zh.read(cx).value().to_string();
        match ai::apply_selection_rewrite(&body, &sug.sel, &sug.suggestion) {
            Ok(new_body) => {
                self.mark_history(&sug.history_id, 1, Some(&body));
                self.body_zh.update(cx, |s, cx| s.set_value(new_body, window, cx));
                self.sel_suggestion = None;
                self.status_msg =
                    "已采纳选区改写（只替换选区，自动保存；可在 AI 历史回退）".into();
            }
            Err(e) => {
                self.status_msg = format!("{e}");
            }
        }
        cx.notify();
    }

    /// One-click recall test: lexical always; semantic only with a
    /// real index + real query embeddings, otherwise labelled 未测.
    pub(crate) fn run_recall_test(&mut self, cx: &mut Context<Self>) {
        let Some(project) = &self.project else { return };
        self.recall_lexical = Some(ai::lexical_recall_report(project, 3));
        let detail = project.embedding_detail(&self.embed_model);
        if detail.indexed == 0 || self.ollama_model().is_none() && matches!(self.ollama, OllamaStatus::NotConnected(_)) {
            self.recall_semantic = None;
            self.recall_semantic_note =
                ai::semantic_untested_note(detail.indexed, &self.embed_model);
            self.status_msg = format!(
                "召回测试完成：{}；{}",
                self.recall_lexical.as_ref().unwrap().describe(),
                self.recall_semantic_note
            );
            cx.notify();
            return;
        }
        let dir = project.dir.clone();
        let addr = self.ollama_addr.clone();
        let embed_model = self.embed_model.clone();
        let timeout = self.embed_timeout_secs;
        self.ai_busy = true;
        self.recall_semantic_note = "语义召回测试中（逐条查询向量化）…".into();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move {
                let p = Project::open_read_only(&dir).map_err(|e| e.to_string())?;
                let mut hits = Vec::new();
                for case in ai::RECALL_CASES {
                    let qvec = ai::embed_at_timeout(&addr, &embed_model, case.query, timeout)
                        .map_err(|e| format!("{e}"))?;
                    hits.push(p.semantic_search(&qvec, &embed_model, 5, &SearchScope::whole()));
                }
                Ok::<Vec<Vec<Citation>>, String>(hits)
            }).await;
            let _ = this.update(cx, |this, cx| {
                this.ai_busy = false;
                match result {
                    Ok(hits) => {
                        let report = ai::semantic_recall_report(3, &hits);
                        this.status_msg = format!(
                            "召回测试完成：{}；{}",
                            this.recall_lexical.as_ref().map(|r| r.describe()).unwrap_or_default(),
                            report.describe()
                        );
                        this.recall_semantic_note = String::new();
                        this.recall_semantic = Some(report);
                    }
                    Err(e) => {
                        this.recall_semantic = None;
                        this.recall_semantic_note = format!(
                            "语义召回未测：查询向量化失败（{e}）；不以词法结果冒充语义结果。"
                        );
                        this.status_msg = this.recall_semantic_note.clone();
                    }
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    /// Reopen a history entry as Diff Review (revision / selection /
    /// translate). Selection offsets are re-verified on accept.
    pub(crate) fn reopen_history_diff(&mut self, entry: &store::AiHistoryEntry, window: &mut Window, cx: &mut Context<Self>) {
        match entry.kind.as_str() {
            "selection" if entry.sel_start >= 0 && entry.sel_end > entry.sel_start => {
                let sel = ai::Selection {
                    scene_id: entry.scene_id.clone(),
                    lang: entry.lang.clone(),
                    start: entry.sel_start as usize,
                    end: entry.sel_end as usize,
                    original: entry.original_text.clone(),
                    hash: ai::content_hash(&entry.original_text),
                };
                self.sel_suggestion = Some(SelSuggestion {
                    sel,
                    instruction: entry.instruction.clone(),
                    suggestion: entry.output.clone(),
                    reason: entry.reason.clone(),
                    history_id: Some(entry.id.clone()),
                });
                self.show_sel_rewrite = true;
                self.module = Module::Manuscript;
                if self.sel_scene.as_deref() != Some(entry.scene_id.as_str()) {
                    if let Some(sc) = self.project.as_ref().and_then(|p| {
                        p.all_scenes().into_iter().find(|s| s.id == entry.scene_id)
                    }) {
                        self.open_scene(sc.chapter_id, sc.id, sc.title, window, cx);
                    }
                }
                self.status_msg = "已从 AI 历史重新打开选区 Diff（采纳时仍校验偏移）".into();
            }
            "scene-polish" | "scene-expand" | "scene-consistency"
                if entry.sel_start >= 0 && entry.sel_end > entry.sel_start =>
            {
                let action = match entry.kind.as_str() {
                    "scene-expand" => ai::SceneAction::Expand,
                    "scene-consistency" => ai::SceneAction::Consistency,
                    _ => ai::SceneAction::Polish,
                };
                let sel = ai::Selection {
                    scene_id: entry.scene_id.clone(),
                    lang: entry.lang.clone(),
                    start: entry.sel_start as usize,
                    end: entry.sel_end as usize,
                    original: entry.original_text.clone(),
                    hash: ai::content_hash(&entry.original_text),
                };
                self.scene_ai = Some(SceneAiState {
                    action,
                    scene_id: entry.scene_id.clone(),
                    sel: Some(sel),
                    anchor: None,
                    target: entry.original_text.clone(),
                    context: Vec::new(),
                    expanded: None,
                    phase: SceneAiPhase::Review,
                    suggestion: entry.output.clone(),
                    reason: if action == ai::SceneAction::Consistency {
                        String::new()
                    } else {
                        entry.reason.clone()
                    },
                    problems: if action == ai::SceneAction::Consistency {
                        entry.reason.clone()
                    } else {
                        String::new()
                    },
                    history_id: Some(entry.id.clone()),
                    blocked_note: String::new(),
                    model_note: format!("自 AI 历史重开（{}）", entry.model),
                });
                self.module = Module::Manuscript;
                if self.sel_scene.as_deref() != Some(entry.scene_id.as_str()) {
                    if let Some(sc) = self.project.as_ref().and_then(|p| {
                        p.all_scenes().into_iter().find(|s| s.id == entry.scene_id)
                    }) {
                        self.open_scene(sc.chapter_id, sc.id, sc.title, window, cx);
                    }
                }
                self.status_msg = "已从 AI 历史重新打开场景内 Diff（采纳时仍校验偏移）".into();
            }
            "revision" => {
                self.ai_suggestion =
                    Some((entry.original_text.clone(), entry.output.clone()));
                self.ai_suggestion_history = Some(entry.id.clone());
                self.module = Module::Ai;
                self.status_msg = "已从 AI 历史重新打开 Diff Review".into();
            }
            "translate" if entry.sel_start >= 0 => {
                self.para_suggestion = Some((
                    entry.sel_start as usize,
                    entry.original_text.clone(),
                    entry.output.clone(),
                ));
                self.para_history_id = Some(entry.id.clone());
                self.show_para = true;
                self.module = Module::Manuscript;
                self.status_msg = "已从 AI 历史重新打开逐段译文 Diff".into();
            }
            _ => {
                self.history_expanded = Some(entry.id.clone());
                self.status_msg = "该记录为仅供参考类，已展开全文".into();
            }
        }
        cx.notify();
    }

    /// Roll back an adopted history entry to its pre-adoption snapshot.
    pub(crate) fn rollback_history(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_pending();
        let result = match self.project.as_mut() {
            Some(p) => p.rollback_ai_history(id),
            None => Err(anyhow::anyhow!("无项目")),
        };
        match result {
            Ok((scene_id, lang, body)) => {
                if self.sel_scene.as_deref() == Some(scene_id.as_str()) {
                    if lang == "en" {
                        self.body_en.update(cx, |s, cx| s.set_value(body, window, cx));
                    } else {
                        self.body_zh.update(cx, |s, cx| s.set_value(body, window, cx));
                    }
                }
                self.status_msg = "已回退到采纳前快照（当前稿已留快照，可再恢复）".into();
            }
            Err(e) => self.status_msg = format!("回退失败: {e}"),
        }
        self.refresh_ai_history();
        cx.notify();
    }
}

impl NovelStudio {
    pub(crate) fn view_ai(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let status_text = match &self.ollama {
            OllamaStatus::NotChecked => {
                "尚未检测。点击下方按钮真实检测本机 Ollama（127.0.0.1:11434）。".to_string()
            }
            OllamaStatus::NotConnected(e) => {
                format!(
                    "未连接：{e}。请先安装并启动 Ollama、拉取模型（如 qwen3:4b）；本地创作功能不受影响。"
                )
            }
            OllamaStatus::Connected { models } => {
                if models.is_empty() {
                    "已连接 Ollama，但没有可用模型，请先 ollama pull qwen3:4b。".to_string()
                } else {
                    format!("已连接 Ollama，可用模型：{}", models.join("、"))
                }
            }
        };
        let mut page = div()
            .flex_1()
            .id("ai-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::LG)))
                    .text_color(t.text_primary)
                    .child("AI Assistant · 模型管理与历史总览"),
            )
            .child(
                card(t)
                    .border_color(t.accent)
                    .child(section_title(t, "AI 已下沉到写作场景（v3.2）"))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .child("日常 AI 不用再来本页：写作在 Manuscript 选区浮条/右键「AI 润色·扩写·查一致性」与段落旁续写；结构检查在各页对象自身——人物卡一致性、情节卡逻辑、素材卡摘要（带出处）、世界观冲突、时间线检查（卡片右键/详情区按钮）。上下文自动组装并明示，结果报告优先、就地 Diff 确认。本页退为模型管理、生成历史总览与总览型工具（整场景修改/摘要/设定查询/人物深检保留）。"),
                    )
                    .child(
                        btn(t, "ai-goto-manuscript", "去 Manuscript 写作场景", true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.module = Module::Manuscript;
                                cx.notify();
                            })),
                    ),
            )
            .child(self.model_status_card(t, &status_text, cx))
            .when(self.ai_busy || !self.ai_stream_text.is_empty(), |d| {
                d.child(
                    card(t)
                        .border_color(t.blue)
                        .child(section_title(t, "生成输出（流式逐字显示，可取消）"))
                        .child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .child(if self.ai_stream_text.is_empty() {
                                    "等待模型输出…".to_string()
                                } else {
                                    self.ai_stream_text.clone()
                                }),
                        )
                        .when(self.ai_busy, |d| {
                            d.child(btn(t, "ai-cancel", "取消生成", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.cancel_ai();
                                    cx.notify();
                                }),
                            ))
                        }),
                )
            })
            .child(
                card(t)
                    .child(section_title(t, "当前场景 AI 修改（Diff Review）"))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_muted)
                            .child("AI 只能提出建议，严禁未经确认覆盖原稿。建议生成后在此审阅，点「接受」才会写入正文。"),
                    )
                    .child(field_label(t, "修改要求"))
                    .child(Input::new(&self.ai_instruction))
                    .child(
                        btn(
                            t,
                            "run-ai",
                            if self.ai_busy {
                                "生成中…"
                            } else {
                                "对当前场景生成修改建议"
                            },
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_busy {
                                this.run_ai_revision(cx);
                            }
                            cx.notify();
                        })),
                    ),
            );
        if let Some((original, suggestion)) = &self.ai_suggestion {
            page = page.child(
                card(t)
                    .child(section_title(t, "Diff Review 修改审阅"))
                    .child(field_label(t, "原始文本 Original"))
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_secondary)
                            .child(original.clone()),
                    )
                    .child(field_label(t, "AI 建议文本 Suggestion"))
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .border_1()
                            .border_color(t.blue)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(suggestion.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .child(btn(t, "ai-accept", "接受建议（写入正文）", true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    if let Some((_, suggestion)) = this.ai_suggestion.take() {
                                        let before =
                                            this.body_zh.read(cx).value().to_string();
                                        let hid = this.ai_suggestion_history.take();
                                        this.mark_history(&hid, 1, Some(&before));
                                        this.body_zh.update(cx, |s, cx| {
                                            s.set_value(suggestion, window, cx)
                                        });
                                        this.status_msg =
                                            "已接受 AI 建议并写入正文（自动保存；可在 AI 历史回退）".into();
                                        this.module = Module::Manuscript;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(btn(t, "ai-reject", "拒绝（保留原稿）", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.ai_suggestion = None;
                                    let hid = this.ai_suggestion_history.take();
                                    this.mark_history(&hid, -1, None);
                                    this.status_msg = "已拒绝 AI 建议，原稿未改动".into();
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }
        page = page
            .child(
                card(t)
                    .child(section_title(t, "AI 场景摘要 Chapter Summary"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child("对当前场景生成摘要，仅供参考，不写入正文。"))
                    .child(btn(t, "ai-summary", if self.ai_busy { "生成中…" } else { "生成当前场景摘要" }, false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_busy { this.run_ai_summary(cx); }
                            cx.notify();
                        })))
                    .children(self.ai_summary.clone().map(|text| {
                        div().p(px(space::S3)).rounded(px(radius::MD)).bg(t.bg_app)
                            .border_1().border_color(t.blue)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary).child(text)
                    })),
            )
            .child(
                card(t)
                    .child(section_title(t, "AI 设定查询 Setting Query（词法 / 语义检索 + 引用）"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child(format!("先本地词法检索（BM25 式打分，非向量 RAG）找引用，再由模型基于引用回答；本地规则模式下只显示引用，不伪造回答。{}", ai::EXPANSION_SCOPE_NOTE)))
                    .when(!self.lexical_note.is_empty(), |d| d.child(
                        div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                            .child(self.lexical_note.clone())))
                    .child(field_label(t, "Context Selector 上下文范围（检索只在勾选范围内进行）"))
                    .child({
                        let chip = |id: &'static str, label: String, on: bool| {
                            div().id(id)
                                .px(px(space::S3)).py(px(space::S1))
                                .rounded(px(radius::MD)).cursor_pointer()
                                .border_1()
                                .border_color(if on { t.accent } else { t.border })
                                .bg(if on { t.bg_hover } else { t.bg_card })
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(if on { t.text_primary } else { t.text_secondary })
                                .child(format!("{} {}", if on { "☑" } else { "☐" }, label))
                        };
                        let scene_label = "当前场景".to_string();
                        let char_label = format!("指定人物{}",
                            self.sel_character.as_ref()
                                .and_then(|id| self.project.as_ref()
                                    .and_then(|p| p.characters().into_iter()
                                        .find(|c| &c.id == id).map(|c| format!("（{}）", c.name))))
                                .unwrap_or_else(|| "（未选中）".into()));
                        let world_label = format!("指定设定{}",
                            self.sel_world.as_ref()
                                .and_then(|id| self.project.as_ref()
                                    .and_then(|p| p.world_entries().into_iter()
                                        .find(|e| &e.id == id).map(|e| format!("（{}）", e.title))))
                                .unwrap_or_else(|| "（未选中）".into()));
                        div().flex().gap(px(space::S2)).flex_wrap()
                            .child(chip("ctx-scene", scene_label, self.ctx_scene)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ctx_scene = !this.ctx_scene; cx.notify();
                                })))
                            .child(chip("ctx-character", char_label, self.ctx_character)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ctx_character = !this.ctx_character; cx.notify();
                                })))
                            .child(chip("ctx-world", world_label, self.ctx_world)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ctx_world = !this.ctx_world; cx.notify();
                                })))
                            .child(chip("ctx-research", "Research 研究资料".into(), self.sup.ctx_research)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.sup.ctx_research = !this.sup.ctx_research; cx.notify();
                                })))
                            .child(chip("ctx-project", "整个项目".into(), self.ctx_project)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ctx_project = !this.ctx_project; cx.notify();
                                })))
                    })
                    .child(Input::new(&self.ai_query))
                    .child(div().flex().gap(px(space::S2))
                        .child(btn(t, "ai-mode-lexical", "词法检索", !self.rag_semantic)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.rag_semantic = false; cx.notify();
                            })))
                        .child(btn(t, "ai-mode-semantic", "语义检索（向量 RAG）", self.rag_semantic)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.rag_semantic = true; cx.notify();
                            }))))
                    .child(btn(t, "ai-query-run", if self.ai_busy { "查询中…" } else { "查询设定" }, true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_busy { this.run_ai_query(cx); }
                            cx.notify();
                        })))
                    .children(self.ai_answer.clone().map(|text| {
                        div().p(px(space::S3)).rounded(px(radius::MD)).bg(t.bg_app)
                            .border_1().border_color(t.blue)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary).child(text)
                    }))
            )
            .child(fold_header(t, cx, "ai:citations",
                self.section_open("ai:citations") || !self.citations.is_empty(),
                (!self.citations.is_empty())
                    .then(|| format!("{} 条引用", self.citations.len()))))
            .when(self.section_open("ai:citations") || !self.citations.is_empty(), |d| d.child({
                // Independent Citation Panel (v0.4.0)
                let mut panel = card(t)
                    .child(section_title(t, "Citation Panel 引用溯源"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                        "设定查询的检索引用在此独立列出：来源、相关度与片段，点击跳转原文。检索方式在 Knowledge 页切换（词法 BM25 / 向量语义），范围由上下文选择器决定。"));
                if self.citations.is_empty() {
                    panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_muted)
                        .child("尚无引用。输入问题并点「查询设定」后，这里会列出命中来源。"));
                }
                let cit_page = self.list_pages.get("citations").copied().unwrap_or(0);
                let (cit_slice, cit_win) =
                    crate::paging::page_slice(&self.citations, cit_page, 10);
                for (i, c) in cit_slice.iter().enumerate() {
                    let i = cit_win.start + i;
                    let hit = SearchHit { kind: c.kind.clone(), id: c.id.clone(),
                        chapter_id: c.chapter_id.clone(), title: c.title.clone(),
                        snippet: c.snippet.clone() };
                    panel = panel.child(
                        div().id(SharedString::from(format!("citation-{i}")))
                            .flex().gap(px(space::S2)).p(px(space::S2))
                            .rounded(px(radius::SM))
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .cursor_pointer().hover(|s| s.bg(t.bg_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.goto_hit(&hit, window, cx);
                            }))
                            .child(div().text_color(t.accent).child(format!("[{}]", i + 1)))
                            .child(div().flex_1().flex().flex_col().gap(px(space::S1))
                                .child(div().text_color(t.text_primary)
                                    .child(format!("{}（相关度 {:.2}）", c.title, c.score)))
                                .child(div().text_color(t.text_secondary)
                                    .child(c.snippet.clone()))),
                    );
                }
                if cit_win.total_pages > 1 {
                    panel = panel.child(pager(t, cx, "citations", cit_win));
                }
                panel
            }))
            .child(fold_header(t, cx, "ai:char-check",
                self.section_open("ai:char-check") || self.ai_check.is_some(), None))
            .when(self.section_open("ai:char-check") || self.ai_check.is_some(), |d| d.child(
                card(t)
                    .child(section_title(t, "AI 人物一致性检查 Character Consistency"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                        "先跑本地规则（别名冲突/混用、年龄提及、已故/失踪出场、POV 未建档）；Ollama 已连接时再做深度检查。只报告，不改稿。Knowledge 页检查中心可点击问题跳转。"))
                    .child(btn(t, "ai-char-check",
                        if self.ai_busy { "检查中…" } else { "运行人物一致性检查" }, false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_busy { this.run_character_deep_check(cx); }
                            cx.notify();
                        })))
                    .children(self.ai_check.clone().map(|text| {
                        div().p(px(space::S3)).rounded(px(radius::MD)).bg(t.bg_app)
                            .border_1().border_color(t.amber)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary).child(text)
                    })),
            ));
        page = page.child(fold_header(t, cx, "ai:history",
            self.section_open("ai:history"), None));
        if self.section_open("ai:history") {
            page = page.child(self.ai_history_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "ai:prompts",
            self.section_open("ai:prompts"), None));
        if self.section_open("ai:prompts") {
            page = page.child(self.prompt_versions_panel(t, cx));
        }
        page
    }
}

impl NovelStudio {
    /// Model status + degraded-mode banner + model switching +
    /// stream/timeout/context-budget settings (v0.7.0).
    pub(crate) fn model_status_card(&self, t: &Tokens, status_text: &str, cx: &mut Context<Self>) -> Div {
        let mode = self.ai_mode();
        let budget = ai::ContextBudget::new(
            &self.ai_instruction.read(cx).value(),
            &self.body_zh.read(cx).value(),
            self.ai_context_limit,
        );
        let mut panel = card(t)
            .child(section_title(t, "Model Status 模型状态（真实检测）"))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(if mode.is_local_rules() { t.amber } else { t.green })
                    .child(format!("当前模式：{}", mode.label())),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(t.text_secondary)
                    .child(status_text.to_string()),
            );
        if mode.is_local_rules() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(self.local_rules_msg()),
            );
        }
        panel = panel.child(btn(t, "check-ollama", "检测 Ollama 状态", false).on_click(
            cx.listener(|this, _, _, cx| {
                this.check_ollama(cx);
                cx.notify();
            }),
        ));
        panel = panel.child(fold_header(t, cx, "ai:model-advanced",
            self.section_open("ai:model-advanced"), None));
        if !self.section_open("ai:model-advanced") {
            return panel;
        }
        // Model switching from the real /api/tags list.
        if let OllamaStatus::Connected { models } = &self.ollama {
            if !models.is_empty() {
                panel = panel.child(field_label(
                    t,
                    "已拉取模型（点选切换，持久化保存）",
                ));
                for m in models {
                    let m_chat = m.clone();
                    let m_embed = m.clone();
                    let is_chat = self.ollama_model().as_deref() == Some(m.as_str());
                    let is_embed = self.embed_model == *m
                        || m.starts_with(&format!("{}:", self.embed_model));
                    panel = panel.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_primary)
                                    .child(format!(
                                        "{m}{}{}",
                                        if is_chat { " · 当前写作模型" } else { "" },
                                        if is_embed { " · 当前 embedding 模型" } else { "" }
                                    )),
                            )
                            .child(
                                btn(
                                    t,
                                    SharedString::from(format!("model-chat-{m}")),
                                    "设为写作模型",
                                    is_chat,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.chat_model = m_chat.clone();
                                    this.persist_layout();
                                    this.status_msg = format!("写作模型已切换为 {m_chat}");
                                    cx.notify();
                                })),
                            )
                            .child(
                                btn(
                                    t,
                                    SharedString::from(format!("model-embed-{m}")),
                                    "设为 embedding 模型",
                                    is_embed,
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.embed_model = m_embed.clone();
                                    let v = m_embed.clone();
                                    this.embed_model_input
                                        .update(cx, |s, cx| s.set_value(v, window, cx));
                                    this.persist_layout();
                                    this.status_msg = format!(
                                        "embedding 模型已切换为 {m_embed}（索引需按新模型重建/更新）"
                                    );
                                    cx.notify();
                                })),
                            ),
                    );
                }
            }
        }
        panel
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .items_center()
                    .flex_wrap()
                    .child(
                        btn(
                            t,
                            "ai-stream-toggle",
                            if self.ai_stream {
                                "流式输出：开（逐字显示）"
                            } else {
                                "流式输出：关（非流式）"
                            },
                            self.ai_stream,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ai_stream = !this.ai_stream;
                            this.persist_layout();
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .w(px(150.0))
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(field_label(t, "生成超时（秒）"))
                            .child(Input::new(&self.ai_timeout_input)),
                    )
                    .child(
                        div()
                            .w(px(170.0))
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(field_label(t, "单块 embedding 超时（秒）"))
                            .child(Input::new(&self.embed_timeout_input)),
                    )
                    .child(
                        div()
                            .w(px(180.0))
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(field_label(t, "上下文上限（tokens）"))
                            .child(Input::new(&self.context_limit_input)),
                    )
                    .child(btn(t, "ai-settings-save", "保存 AI 设置", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Ok(v) = this.ai_timeout_input.read(cx).value().trim().parse::<u64>() {
                                this.ai_timeout_secs = v.clamp(5, 1800);
                            }
                            if let Ok(v) = this.embed_timeout_input.read(cx).value().trim().parse::<u64>() {
                                this.embed_timeout_secs = v.clamp(5, 1800);
                            }
                            if let Ok(v) = this.context_limit_input.read(cx).value().trim().parse::<usize>() {
                                this.ai_context_limit = v.clamp(512, 1_000_000);
                            }
                            this.persist_layout();
                            this.status_msg = format!(
                                "AI 设置已保存：生成超时 {} 秒 · 单块 embedding 超时 {} 秒 · 上下文上限 {} tokens",
                                this.ai_timeout_secs, this.embed_timeout_secs, this.ai_context_limit
                            );
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(if budget.over_limit() { t.red } else { t.text_muted })
                    .child(format!(
                        "当前场景修改的{}",
                        budget.describe()
                    )),
            )
    }

    /// Prompt version registry panel (AI page + Settings).
    pub(crate) fn prompt_versions_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "提示词版本 Prompt Versions（内置模板）"))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("每次生成记录所用提示词 id 与版本（见 AI 历史）；点「查看」展开模板全文。"),
            );
        for tpl in ai::PROMPT_TEMPLATES {
            let id = tpl.id.to_string();
            let expanded = self.prompt_expanded.as_deref() == Some(tpl.id);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_primary)
                            .child(format!(
                                "{} · {} v{} — {}",
                                tpl.title, tpl.id, tpl.version, tpl.summary
                            )),
                    )
                    .child(
                        btn(
                            t,
                            SharedString::from(format!("prompt-view-{}", tpl.id)),
                            if expanded { "收起" } else { "查看" },
                            expanded,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.prompt_expanded =
                                if this.prompt_expanded.as_deref() == Some(id.as_str()) {
                                    None
                                } else {
                                    Some(id.clone())
                                };
                            cx.notify();
                        })),
                    ),
            );
            if expanded {
                panel = panel.child(
                    div()
                        .p(px(space::S3))
                        .rounded(px(radius::MD))
                        .bg(t.bg_app)
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(tpl.body.to_string()),
                );
            }
        }
        panel
    }

    /// AI generation history: view, reopen Diff, rollback, compare two.
    pub(crate) fn ai_history_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "AI 历史 History（自动保存，可回退/对比）"))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("每次生成自动存入项目 SQLite：时间 / 模型 / 提示词版本 / 输入摘要 / 输出 / 是否采纳。勾选两条可对比输出差异。"),
            );
        if self.ai_history_cache.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("暂无 AI 历史。生成一次建议/摘要/查询后会出现在这里。"),
            );
        }
        let hist_page = self.list_pages.get("ai-history").copied().unwrap_or(0);
        let (hist_slice, hist_win) =
            crate::paging::page_slice(&self.ai_history_cache, hist_page, 20);
        for entry in hist_slice {
            let id = entry.id.clone();
            let id_expand = entry.id.clone();
            let id_reopen = entry.clone();
            let id_rollback = entry.id.clone();
            let id_compare = entry.id.clone();
            let expanded = self.history_expanded.as_deref() == Some(entry.id.as_str());
            let in_compare = self.history_compare.contains(&entry.id);
            let can_rollback = entry.adopted == 1 && !entry.snapshot_body.is_empty();
            let preview: String = entry
                .output
                .chars()
                .take(60)
                .collect::<String>()
                .replace('\n', " ");
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .py(px(space::S2))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S2))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                    .text_color(t.text_primary)
                                    .child(format!(
                                        "{} · {} · {} · 提示词 {} v{} · {}",
                                        format_time(entry.created_at),
                                        entry.kind_label(),
                                        entry.model,
                                        entry.prompt_id,
                                        entry.prompt_version,
                                        entry.adopted_label()
                                    )),
                            )
                            .child(
                                btn(
                                    t,
                                    SharedString::from(format!("hist-expand-{id_expand}")),
                                    if expanded { "收起" } else { "查看" },
                                    expanded,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.history_expanded =
                                        if this.history_expanded.as_deref()
                                            == Some(id_expand.as_str())
                                        {
                                            None
                                        } else {
                                            Some(id_expand.clone())
                                        };
                                    cx.notify();
                                })),
                            )
                            .child(
                                btn(
                                    t,
                                    SharedString::from(format!("hist-reopen-{id}")),
                                    "重新打开 Diff",
                                    false,
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.reopen_history_diff(&id_reopen, window, cx);
                                })),
                            )
                            .when(can_rollback, |d| {
                                d.child(
                                    btn(
                                        t,
                                        SharedString::from(format!("hist-rollback-{id_rollback}")),
                                        "回退到采纳前",
                                        false,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.rollback_history(&id_rollback, window, cx);
                                    })),
                                )
                            })
                            .child(
                                btn(
                                    t,
                                    SharedString::from(format!("hist-compare-{id_compare}")),
                                    if in_compare { "对比中 ✓" } else { "加入对比" },
                                    in_compare,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(pos) = this
                                        .history_compare
                                        .iter()
                                        .position(|x| x == &id_compare)
                                    {
                                        this.history_compare.remove(pos);
                                    } else {
                                        if this.history_compare.len() >= 2 {
                                            this.history_compare.remove(0);
                                        }
                                        this.history_compare.push(id_compare.clone());
                                    }
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .child(format!("输入：{}", entry.input_summary)),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .child(format!("输出：{preview}")),
                    ),
            );
            if expanded {
                panel = panel
                    .child(field_label(t, "完整输出"))
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_primary)
                            .child(entry.output.clone()),
                    )
                    .when(!entry.reason.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(format!("原因：{}", entry.reason)),
                        )
                    })
                    .when(!entry.original_text.is_empty(), |d| {
                        d.child(field_label(t, "原文 / 输入全文")).child(
                            div()
                                .p(px(space::S3))
                                .rounded(px(radius::MD))
                                .bg(t.bg_app)
                                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(entry.original_text.clone()),
                        )
                    });
            }
        }
        // Two-entry output comparison (line diff).
        if self.history_compare.len() == 2 {
            let a = self
                .ai_history_cache
                .iter()
                .find(|e| e.id == self.history_compare[0]);
            let b = self
                .ai_history_cache
                .iter()
                .find(|e| e.id == self.history_compare[1]);
            if let (Some(a), Some(b)) = (a, b) {
                let mut cmp = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(section_title(
                        t,
                        &format!(
                            "结果对比：{}（{}） vs {}（{}），- 前者 / + 后者",
                            a.kind_label(),
                            format_time(a.created_at),
                            b.kind_label(),
                            format_time(b.created_at)
                        ),
                    ));
                for (tag, line) in store::diff_lines(&a.output, &b.output).into_iter().take(200) {
                    let color = match tag {
                        '-' => t.red,
                        '+' => t.green,
                        _ => t.text_muted,
                    };
                    cmp = cmp.child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .font_family(font::MONO)
                            .text_color(color)
                            .child(format!("{tag} {line}")),
                    );
                }
                panel = panel.child(cmp);
            }
        }
        if hist_win.total_pages > 1 {
            panel = panel.child(pager(t, cx, "ai-history", hist_win));
        }
        panel
    }

    /// Recall test panel (Knowledge page): lexical hit@k always,
    /// semantic only with a real index, otherwise labelled 未测.
    pub(crate) fn recall_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "召回质量测试 Recall Test（示例项目《雾港来信》用例集）"))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(format!(
                        "内置 {} 条查询-期望命中用例（按示例项目校准，含 1 条同义词用例），一键跑词法召回 hit@3；语义召回需真实向量索引 + 查询向量，无则如实标注未测。",
                        ai::RECALL_CASES.len()
                    )),
            )
            .child(
                btn(
                    t,
                    "recall-run",
                    if self.ai_busy { "测试中…" } else { "运行召回测试" },
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.ai_busy {
                        this.run_recall_test(cx);
                    }
                    cx.notify();
                })),
            );
        let render_report = |panel: Div, report: &ai::RecallReport| {
            let mut panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(if report.hits_at_k() == report.results.len() {
                        t.green
                    } else {
                        t.amber
                    })
                    .child(report.describe()),
            );
            for r in &report.results {
                panel = panel.child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "· 「{}」期望 {} → {}（首位：{}；{}）",
                            r.query,
                            r.expect,
                            match r.rank {
                                Some(rank) => format!("第 {rank} 位命中"),
                                None => "未命中".to_string(),
                            },
                            r.top_title,
                            r.note
                        )),
                );
            }
            panel
        };
        if let Some(report) = &self.recall_lexical {
            panel = render_report(panel, report);
        }
        if let Some(report) = &self.recall_semantic {
            panel = render_report(panel, report);
        }
        if !self.recall_semantic_note.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.amber)
                    .child(self.recall_semantic_note.clone()),
            );
        }
        panel
    }
}
