//! Knowledge page and RAG panel.

use super::*;

impl NovelStudio {
    pub(crate) fn view_knowledge(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("knowledge-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(page_header(t, "Knowledge Base 知识库",
                "查术语与设定、跑检查；索引与召回等高级项在下方折叠区。素材卡按钮/右键可做 AI 素材摘要（带出处）。"))
            .child(
                div().flex().gap(px(space::S2))
                    .child(btn(t, "kb-goto-search", "全文搜索（Manuscript）", true).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.module = Module::Manuscript;
                            cx.notify();
                        })))
                    .child(btn(t, "kb-goto-ai", "AI 设定查询 →", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.module = Module::Ai;
                            cx.notify();
                        }))),
            );
        if self.struct_ai_open_for(Module::Knowledge) {
            page = page.child(self.struct_ai_panel_for(Module::Knowledge, t, cx));
        }
        if let Some(p) = &self.project {
            let mut table = card(t).child(
                div()
                    .flex()
                    .gap(px(space::S3))
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(div().flex_1().child("来源 Source"))
                    .child(div().w(px(90.0)).child("文档数"))
                    .child(div().w(px(90.0)).child("分块数")),
            );
            for (source, docs, chunks) in p.knowledge_inventory() {
                table = table.child(
                    div()
                        .flex()
                        .gap(px(space::S3))
                        .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_primary)
                        .child(div().flex_1().child(source))
                        .child(div().w(px(90.0)).child(docs.to_string()))
                        .child(div().w(px(90.0)).child(chunks.to_string())),
                );
            }
            page = page.child(fold_header(t, cx, "knowledge:inventory",
                self.section_open("knowledge:inventory"), None));
            if self.section_open("knowledge:inventory") {
                page = page.child(table);
            }
        }
        // ---- Glossary 术语/专名管理 + 双语一致性检查 (v0.2.0) ----
        if let Some(p) = &self.project {
            let terms = p.terms();
            let mut glossary = card(t)
                .child(section_title(t, "Glossary 术语 / 专名管理（随项目隔离，存入 SQLite）"))
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_muted)
                        .child("点击已有术语载入表单后直接编辑（自动保存）；清空表单后填写并点「新增术语」。中文术语与英文译名必填。"),
                );
            if terms.is_empty() {
                glossary = glossary.child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_muted)
                        .child("暂无术语，在下方表单新增第一条。"),
                );
            }
            let term_page = self.list_pages.get("terms").copied().unwrap_or(0);
            let (term_slice, term_win) = crate::paging::page_slice(&terms, term_page, 25);
            for term in term_slice {
                let id = term.id.clone();
                let del_id = term.id.clone();
                let selected = self.sel_term.as_deref() == Some(term.id.as_str());
                glossary = glossary.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S3))
                        .p(px(space::S2))
                        .rounded(px(radius::MD))
                        .when(selected, |d| d.bg(t.bg_hover))
                        .child(
                            div()
                                .flex_1()
                                .id(SharedString::from(format!("term-row-{id}")))
                                .cursor_pointer()
                                .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                                .text_color(t.text_primary)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_term(id.clone(), window, cx);
                                    cx.notify();
                                }))
                                .child(format!(
                                    "{}  →  {}{}{}",
                                    term.zh,
                                    term.en,
                                    if term.category.is_empty() {
                                        String::new()
                                    } else {
                                        format!("   [{}]", term.category)
                                    },
                                    if term.note.is_empty() {
                                        String::new()
                                    } else {
                                        format!("   {}", term.note)
                                    },
                                )),
                        )
                        .child(
                            btn(
                                t,
                                SharedString::from(format!("term-del-{del_id}")),
                                "删除",
                                false,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.confirm_delete = Some(format!("term:{del_id}"));
                                    cx.notify();
                                },
                            )),
                        ),
                );
            }
            if term_win.total_pages > 1 {
                glossary = glossary.child(pager(t, cx, "terms", term_win));
            }
            glossary = glossary
                .child(
                    div()
                        .flex()
                        .gap(px(space::S3))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(field_label(t, "中文术语 *"))
                                .child(Input::new(&self.term_zh)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(field_label(t, "英文译名 *"))
                                .child(Input::new(&self.term_en)),
                        )
                        .child(
                            div()
                                .w(px(160.0))
                                .flex()
                                .flex_col()
                                .gap(px(space::S1))
                                .child(field_label(t, "分类"))
                                .child(Input::new(&self.term_category)),
                        ),
                )
                .child(field_label(t, "备注"))
                .child(Input::new(&self.term_note))
                .child(
                    div()
                        .flex()
                        .gap(px(space::S2))
                        .child(
                            btn(t, "term-add", "＋ 新增术语", true).on_click(cx.listener(
                                |this, _, window, cx| {
                                    let zh = this.term_zh.read(cx).value().trim().to_string();
                                    let en = this.term_en.read(cx).value().trim().to_string();
                                    if zh.is_empty() || en.is_empty() {
                                        this.status_msg = "术语的中文与英文译名都必填".into();
                                        cx.notify();
                                        return;
                                    }
                                    let mut term = Term {
                                        zh: zh.clone(),
                                        en,
                                        category: this
                                            .term_category
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_string(),
                                        note: this.term_note.read(cx).value().trim().to_string(),
                                        ..Default::default()
                                    };
                                    if let Some(p) = this.project.as_mut() {
                                        match p.save_term(&mut term) {
                                            Ok(()) => {
                                                this.status_msg = format!("已新增术语「{zh}」");
                                                this.clear_term_form(window, cx);
                                            }
                                            Err(e) => {
                                                this.status_msg = format!("新增术语失败: {e}")
                                            }
                                        }
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                        .child(btn(t, "term-clear", "清空表单（新建）", false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.clear_term_form(window, cx);
                                cx.notify();
                            }),
                        )),
                );
            page = page.child(glossary);

            // consistency check (report-only)
            let mut check = card(t)
                .child(section_title(t, "双语术语一致性检查（只报告，不自动改稿）"))
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_muted)
                        .child("扫描全部场景：中文正文出现术语、但英文正文未出现其英文译名（不分大小写）时列出。修改与否由你决定，检查不会改动任何正文。"),
                )
                .child(btn(t, "term-check", "运行一致性检查", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(p) = &this.project {
                            let raw = p.term_consistency_issues();
                            let fbs = p.check_feedbacks();
                            let now = store::now_secs();
                            this.term_issues = raw.into_iter().filter(|ti| {
                                !crate::checks::is_suppressed(
                                    &crate::checks::issue_key(
                                        &crate::checks::term_issue_to_check(ti)),
                                    &fbs, now)
                            }).collect();
                            this.term_checked = true;
                            this.list_pages.insert("term-issues".into(), 0);
                            this.status_msg = if this.term_issues.is_empty() {
                                "术语一致性检查完成：未发现不一致".into()
                            } else {
                                format!("术语一致性检查完成：{} 处不一致", this.term_issues.len())
                            };
                        }
                        cx.notify();
                    },
                )));
            if self.term_checked {
                if self.term_issues.is_empty() {
                    check = check.child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(format!("✓ 未发现不一致（共检查 {} 条术语）", terms.len())),
                    );
                } else {
                    check = check.child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(format!("发现 {} 处不一致：", self.term_issues.len())),
                    );
                    let ti_page = self.list_pages.get("term-issues").copied().unwrap_or(0);
                    let (ti_slice, ti_win) =
                        crate::paging::page_slice(&self.term_issues, ti_page, 20);
                    for (i, issue) in ti_slice.iter().enumerate() {
                        let as_check = crate::checks::term_issue_to_check(issue);
                        check = check.child(self.issue_row(
                            t, cx, &as_check, &format!("term-{}", ti_win.start + i)));
                    }
                    if ti_win.total_pages > 1 {
                        check = check.child(pager(t, cx, "term-issues", ti_win));
                    }
                }
            }
            page = page.child(fold_header(t, cx, "knowledge:term-check",
                self.section_open("knowledge:term-check") || self.term_checked,
                self.term_checked.then(|| format!("已检查：{} 处不一致", self.term_issues.len()))));
            if self.section_open("knowledge:term-check") || self.term_checked {
                page = page.child(check);
            }

            // ---- check centre (v0.4.0, report-only) ----
            let mut centre = card(t)
                .child(section_title(t, "Check Centre 检查中心（只报告，不自动改稿）"))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                    "本地规则检查：人物一致性（别名冲突/混用、年龄提及、已故/失踪出场、POV 未建档）、世界观冲突（重名、失效设定被引用、Confirmed 被否定、未知引用）、双语翻译质量（字数比、漏译、中文残留、数字/段落不一致、术语）。点击问题跳转到对应场景/人物/设定。"))
                .child(div().flex().gap(px(space::S2)).flex_wrap()
                    .child(btn(t, "check-character", "人物一致性检查", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("character"); cx.notify(); })))
                    .child(btn(t, "check-world", "世界观冲突检测", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("world"); cx.notify(); })))
                    .child(btn(t, "check-translation", "双语翻译质量检查", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("translation"); cx.notify(); })))
                    .child(btn(t, "check-term", "术语一致性检查", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("term"); cx.notify(); })))
                    .child(btn(t, "check-timeline", "时间线冲突检查", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("timeline"); cx.notify(); })))
                    .child(btn(t, "check-dep", "情节依赖检查", false).on_click(
                        cx.listener(|this, _, _, cx| { this.run_check("dep"); cx.notify(); }))))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted).child(
                    "每条问题可忽略一次（24 小时）/ 忽略此类（同规则+同对象）/ 标记误报；已忽略的不再报告，Settings 可查看与恢复。规则开关与阈值在 Settings。"))
                .child(Input::new(&self.check_feedback_note));
            if self.check_ran {
                if self.check_issues.is_empty() {
                    centre = centre.child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.green)
                        .child(format!("✓ {}：未发现问题", self.check_title)));
                } else {
                    centre = centre.child(div().text_size(px(crate::theme::scaled_text(text_size::BASE)))
                        .text_color(t.text_primary)
                        .child(format!("{}：发现 {} 处待确认（点击跳转）",
                            self.check_title, self.check_issues.len())));
                    let ci_page = self.list_pages.get("check-issues").copied().unwrap_or(0);
                    let (ci_slice, ci_win) =
                        crate::paging::page_slice(&self.check_issues, ci_page, 20);
                    for (i, issue) in ci_slice.iter().enumerate() {
                        centre = centre.child(self.issue_row(
                            t, cx, issue, &format!("check-{}", ci_win.start + i)));
                    }
                    if ci_win.total_pages > 1 {
                        centre = centre.child(pager(t, cx, "check-issues", ci_win));
                    }
                }
            }
            page = page.child(centre);
            page = page.child(fold_header(t, cx, "knowledge:material-canvas",
                self.section_open("knowledge:material-canvas"), None));
            if self.section_open("knowledge:material-canvas") {
                page = page.child(self.material_canvas_panel(t, cx));
            }
            page = page.child(fold_header(t, cx, "knowledge:research",
                self.section_open("knowledge:research"), None));
            if self.section_open("knowledge:research") {
                page = page.child(self.research_panel(t, cx));
            }
            page = page.child(fold_header(t, cx, "knowledge:rag",
                self.section_open("knowledge:rag"), None));
            if self.section_open("knowledge:rag") {
                page = page.child(self.rag_panel(t, cx));
            }
            page = page.child(fold_header(t, cx, "knowledge:recall",
                self.section_open("knowledge:recall"), None));
            if self.section_open("knowledge:recall") {
                page = page.child(self.recall_panel(t, cx));
            }
        }
        page
    }

    /// Vector RAG panel: real Ollama embeddings, incremental index by
    /// content hash, live progress / retry / cancel, persisted index
    /// state, honest status when unavailable (v0.7.0 polish).
    pub(crate) fn rag_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let detail = match &self.project {
            Some(p) => p.embedding_detail(&self.embed_model),
            None => Default::default(),
        };
        let persisted = self.project.as_ref().and_then(|p| p.index_state());
        let mode = self.ai_mode();
        let ollama_line = match &self.ollama {
            OllamaStatus::Connected { models } => {
                if models.iter().any(|m| m.starts_with(&self.embed_model)) {
                    format!("Ollama 已连接，embedding 模型 {} 已就绪", self.embed_model)
                } else {
                    format!(
                        "Ollama 已连接，但未找到模型 {}：请运行 ollama pull {}",
                        self.embed_model, self.embed_model
                    )
                }
            }
            OllamaStatus::NotConnected(_) => format!(
                "{}：启动 Ollama 并 ollama pull {} 后可构建向量索引；词法检索不受影响",
                mode.label(),
                self.embed_model
            ),
            OllamaStatus::NotChecked => {
                "Ollama 状态未检测（点 AI 页「检测 Ollama 状态」）；未检测时构建会真实尝试连接".into()
            }
        };
        let last_line = match &persisted {
            Some(s) if s.last_run_at > 0 => format!(
                "上次构建：{} · 模型 {} · 维度 {} · 已索引 {}/{} · 待更新 {} · {}",
                format_time(s.last_run_at),
                s.model,
                s.dim,
                s.indexed,
                s.total,
                s.stale,
                s.last_status
            ),
            _ => "上次构建：无记录（构建后在此持久化显示，重启不丢）".to_string(),
        };
        let mut panel = card(t)
            .child(section_title(
                t,
                "向量 RAG Vector Index（Ollama embeddings + 余弦语义检索）",
            ))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!(
                        "索引状态：已索引 {}/{} 个分块，{} 个待更新（增量索引，只重嵌变更内容）· 模型 {} · 维度 {}{}。向量与内容哈希存项目 SQLite，项目间隔离。",
                        detail.indexed,
                        detail.total,
                        detail.stale,
                        self.embed_model,
                        if detail.dim > 0 {
                            detail.dim.to_string()
                        } else {
                            "未知（尚无向量）".into()
                        },
                        if detail.last_updated_at > 0 {
                            format!(" · 最近向量化 {}", format_time(detail.last_updated_at))
                        } else {
                            String::new()
                        }
                    )),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(last_line),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(if detail.indexed > 0 { t.green } else { t.amber })
                    .child(ollama_line),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .items_center()
                    .flex_wrap()
                    .child(
                        div()
                            .w(px(220.0))
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(field_label(t, "Ollama 地址"))
                            .child(Input::new(&self.ollama_addr_input)),
                    )
                    .child(
                        div()
                            .w(px(180.0))
                            .flex()
                            .flex_col()
                            .gap(px(space::S1))
                            .child(field_label(t, "Embedding 模型"))
                            .child(Input::new(&self.embed_model_input)),
                    )
                    .child(btn(t, "rag-save-config", "保存配置", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.ollama_addr =
                                ai::normalize_addr(&this.ollama_addr_input.read(cx).value());
                            let m = this.embed_model_input.read(cx).value().to_string();
                            if !m.trim().is_empty() {
                                this.embed_model = m.trim().to_string();
                            }
                            this.persist_layout();
                            this.rag_status = format!(
                                "已保存：Ollama {} · embedding 模型 {}",
                                this.ollama_addr, this.embed_model
                            );
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .items_center()
                    .flex_wrap()
                    .child(
                        btn(
                            t,
                            "rag-build",
                            if self.embed_busy {
                                "向量化中…"
                            } else {
                                "构建/更新向量索引（增量）"
                            },
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.build_rag_index(false, false, cx);
                        })),
                    )
                    .child(btn(t, "rag-rebuild", "重建索引（全部重嵌）", false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.build_rag_index(true, false, cx);
                        }),
                    ))
                    .when(!self.embed_failed_keys.is_empty() && !self.embed_busy, |d| {
                        d.child(
                            btn(
                                t,
                                "rag-retry-failed",
                                format!("重试失败分块（{} 个）", self.embed_failed_keys.len()),
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.build_rag_index(false, true, cx);
                            })),
                        )
                    })
                    .when(self.embed_busy, |d| {
                        d.child(btn(t, "rag-cancel", "取消构建", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.embed_cancel.store(true, Ordering::Relaxed);
                                this.rag_status =
                                    "正在取消索引构建（已完成分块保留）…".into();
                                cx.notify();
                            }),
                        ))
                    })
                    .child(
                        btn(
                            t,
                            "rag-toggle-semantic",
                            if self.rag_semantic {
                                "AI 查询：语义检索"
                            } else {
                                "AI 查询：词法检索"
                            },
                            self.rag_semantic,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rag_semantic = !this.rag_semantic;
                            this.status_msg = if this.rag_semantic {
                                "AI 设定查询已切换为语义检索（向量 RAG）".into()
                            } else {
                                "AI 设定查询已切换为词法检索".into()
                            };
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(format!(
                                "单块超时 {} 秒（AI 页可改）· 失败自动重试 {} 次",
                                self.embed_timeout_secs,
                                ai::DEFAULT_MAX_RETRIES
                            )),
                    ),
            );
        if let Some((done, total, current)) = &self.embed_progress {
            let pct = if *total > 0 { done * 100 / total } else { 0 };
            panel = panel
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_primary)
                        .child(format!(
                            "构建进度：已处理 {done}/{total}（{pct}%）{}",
                            if current.is_empty() {
                                String::new()
                            } else {
                                format!("· 当前块「{current}」")
                            }
                        )),
                )
                .child(
                    div()
                        .h(px(8.0))
                        .rounded(px(radius::SM))
                        .bg(t.bg_app)
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(pct as f32 / 100.0))
                                .rounded(px(radius::SM))
                                .bg(t.accent),
                        ),
                );
        }
        if !self.rag_status.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(self.rag_status.clone()),
            );
        }
        panel
    }
}
