//! Export panel (v0.7.0): template preset + option toggles, structure
//! preview, and confirm-before-export. Shared by Dashboard and
//! Settings. The preview is computed on demand (format click /
//! template or toggle change while a format is pending), never per
//! frame, so a 500k-character book does not re-assemble on repaint.
//! Also hosts the DOCX/ODT/MD import actions used by Settings.

use super::*;

impl NovelStudio {
    pub(crate) fn export_options(&self) -> ExportOptions {
        let mut o = ExportTemplate::from_id(&self.export_template).default_options();
        o.cover = self.export_cover;
        o.toc = self.export_toc;
        o.header_footer = self.export_header_footer;
        o.chapter_page_break = self.export_chapter_break;
        o.anonymous = self.compile_anonymous;
        o.odd_even_header = self.compile_odd_even;
        o.show_scene_titles = self.compile_scene_titles;
        o.footnote_mode = self.compile_footnote_mode.clone();
        o.revision_mode = self.compile_revision_mode.clone();
        o.ai_content_mode = self.compile_ai_mode.clone();
        o.toc_depth = if self.compile_scene_titles { 2 } else { 1 };
        o.image_mode = self.export_image_mode.clone();
        o
    }

    /// Build the Compile preset from current panel state (R-19).
    /// Saved presets (project/global) are merged in by name: panel
    /// toggles are the this-run override layer.
    pub(crate) fn current_compile_preset(&self, cx: &App) -> store::CompilePreset {
        let saved = self.project.as_ref()
            .map(|p| p.list_compile_presets(&self.root).0)
            .unwrap_or_default();
        let mut preset = saved.into_iter()
            .find(|p| p.name == self.compile_preset_name)
            .unwrap_or_else(|| {
                let mut p = store::CompilePreset::default();
                p.name = if self.compile_preset_name.is_empty() {
                    "投稿版（默认）".into()
                } else { self.compile_preset_name.clone() };
                p
            });
        preset.template = self.export_template.clone();
        preset.cover = self.export_cover;
        preset.toc = self.export_toc;
        preset.header_footer = self.export_header_footer;
        preset.chapter_page_break = self.export_chapter_break;
        preset.anonymous = self.compile_anonymous;
        preset.odd_even_header = self.compile_odd_even;
        preset.show_scene_titles = self.compile_scene_titles;
        preset.toc_depth = if self.compile_scene_titles { 2 } else { 1 };
        preset.footnote_mode = self.compile_footnote_mode.clone();
        preset.revision_mode = self.compile_revision_mode.clone();
        preset.ai_content_mode = self.compile_ai_mode.clone();
        preset.bilingual = self.compile_bilingual.clone();
        preset.html_split = self.compile_html_split;
        preset.image_mode = self.export_image_mode.clone();
        preset.author = self.export_author.read(cx).value().to_string();
        let split = |v: String| -> Vec<String> {
            v.split(['，', ',', ';', '；']).map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty()).collect()
        };
        preset.filter_statuses = split(self.export_filter_status.read(cx).value().to_string());
        preset.filter_labels = split(self.export_filter_label.read(cx).value().to_string());
        if !self.export_collection_id.is_empty() {
            preset.include_scope = "collection".into();
            preset.collection_id = self.export_collection_id.clone();
            preset.collection_order = self.export_collection_order;
        } else if preset.include_scope == "collection" {
            preset.include_scope = "all".into();
            preset.collection_id.clear();
        }
        preset
    }

    fn compile_formats(&mut self, formats: Vec<String>, cx: &mut Context<Self>) {
        // v4.2.0 true-background compile (G5): worker thread with
        // a read-only handle; progress/cancel via JobState channel,
        // DB follow-ups on the main handle in poll_job.
        if self.compile_rx.is_some() {
            self.status_msg = "编译正在后台运行，状态栏可取消".into();
            cx.notify();
            return;
        }
        self.flush_pending();
        let has_unsaved = !self.pending_saves.is_empty();
        let mut preset = self.current_compile_preset(cx);
        preset.formats = formats;
        let base = self.export_options();
        let Some(dir) = self.project.as_ref().map(|p| p.dir.clone()) else {
            self.status_msg = "无当前项目".into();
            cx.notify();
            return;
        };
        if let Some(p) = &self.project {
            if let Err(e) = p.ensure_writable("编译导出") {
                self.push_toast(format!("编译失败（原项目不变）: {e}"));
                cx.notify();
                return;
            }
        }
        let cancel = store::CancelToken::new();
        self.job_cancel = Some(cancel.clone());
        let total = preset.formats.len().max(1);
        let mut job = crate::v2::JobState::new("编译导出", total);
        job.phase = crate::v2::JobPhase::Running;
        self.job = Some(job);
        self.compile_preset_name_bg = preset.name.clone();
        self.compile_revision_mode_bg = preset.revision_mode.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let (jtx, jrx) = std::sync::mpsc::channel();
        self.compile_rx = Some(rx);
        self.job_rx = Some(jrx);
        self.status_msg = "编译已在后台运行，可继续写作（状态栏可取消）".into();
        std::thread::spawn(move || {
            let result = store::Project::open_read_only(&dir)
                .and_then(|p| {
                    let jtx2 = jtx.clone();
                    p.compile_detached(&preset, &base, has_unsaved,
                        &cancel, &mut |pr| {
                            let mut st = crate::v2::JobState::new(
                                "编译导出", pr.total.max(1));
                            st.phase = crate::v2::JobPhase::Running;
                            st.done = pr.done;
                            st.message = pr.current.clone();
                            let _ = jtx2.send(st);
                        })
                })
                .map_err(|e| e.to_string());
            let mut done_state = crate::v2::JobState::new("编译导出", total);
            done_state.done = total;
            done_state.phase = match &result {
                Ok(_) => crate::v2::JobPhase::Done,
                Err(e) if e.contains("取消") => crate::v2::JobPhase::Cancelled,
                Err(_) => crate::v2::JobPhase::Failed,
            };
            let _ = jtx.send(done_state);
            let _ = tx.send(result);
        });
        self.export_pending = None;
        self.export_preview = None;
        cx.notify();
    }

    fn save_compile_preset_ui(&mut self, global: bool, cx: &mut Context<Self>) {
        let name = self.export_preset_name.read(cx).value().to_string();
        let mut preset = self.current_compile_preset(cx);
        if !name.trim().is_empty() {
            preset.name = name.trim().to_string();
        }
        preset.formats = vec!["pdf".into(), "docx".into(), "epub".into()];
        let root = self.root.clone();
        let result = self.project.as_mut().map(|p| {
            p.save_compile_preset(&preset, if global { Some(&root) } else { None })
        });
        self.status_msg = match result {
            Some(Ok(path)) => {
                self.compile_preset_name = preset.name.clone();
                format!("编译预设「{}」已保存{}：{}（重启后仍可用）",
                    preset.name, if global { "（全局）" } else { "（项目级）" },
                    path.display())
            }
            Some(Err(e)) => format!("保存预设失败: {e}"),
            None => "无当前项目".into(),
        };
    }

    /// Collection export scope (R-02): None = whole book.
    fn export_scope_ids(&self) -> Option<Vec<String>> {
        if self.export_collection_id.is_empty() {
            return None;
        }
        self.project.as_ref().map(|p| {
            p.collection_export_scene_ids(&self.export_collection_id,
                self.export_collection_order)
        })
    }

    fn refresh_export_preview(&mut self) {
        if self.export_pending.is_some() {
            let opts = self.export_options();
            let scope = self.export_scope_ids();
            let order = self.export_collection_order;
            self.export_preview = self.project.as_ref().map(|p| {
                p.export_preview_scoped(&opts, scope.as_deref(), order)
            });
        }
    }

    fn set_export_template(&mut self, id: &str) {
        let opts = ExportTemplate::from_id(id).default_options();
        self.export_template = id.to_string();
        self.export_cover = opts.cover;
        self.export_toc = opts.toc;
        self.export_header_footer = opts.header_footer;
        self.export_chapter_break = opts.chapter_page_break;
        self.refresh_export_preview();
    }

    fn confirm_export(&mut self) {
        let Some(format) = self.export_pending.take() else { return };
        self.flush_pending();
        let opts = self.export_options();
        let scope = self.export_scope_ids();
        let order = self.export_collection_order;
        if let Some(p) = self.project.as_mut() {
            // Read-only (another instance holds the lock): exporting
            // writes into the project Exports/ dir, so refuse clearly.
            let result = p.ensure_writable("导出").and_then(|()| match format.as_str() {
                "docx" => p.export_docx_with_options_scoped(&opts, scope.as_deref(), order),
                "pdf" => p.export_pdf_with_options_scoped(&opts, scope.as_deref(), order),
                "odt" => p.export_odt_with_options_scoped(&opts, scope.as_deref(), order),
                "txt" => p.export_book_scoped("txt", scope.as_deref(), order),
                "md" => p.export_book_scoped("md", scope.as_deref(), order),
                // epub/rtf/html/fountain go through Compile (manifest+snapshot)
                other => {
                    let mut preset = store::CompilePreset::default();
                    preset.template = opts.template.id().to_string();
                    preset.formats = vec![other.to_string()];
                    preset.cover = opts.cover; preset.toc = opts.toc;
                    preset.header_footer = opts.header_footer;
                    preset.chapter_page_break = opts.chapter_page_break;
                    if let Some(ids) = scope {
                        preset.include_scope = "selected".into();
                        preset.selected_scene_ids = ids.to_vec();
                    }
                    p.compile(&preset, &opts, false, &store::CancelToken::new(),
                              &mut |_| {})
                        .and_then(|o| o.files.into_iter().next()
                            .ok_or_else(|| anyhow::anyhow!("编译未生成文件")))
                }
            });
            let msg = match result {
                Ok(path) => {
                    self.exported_once = true;
                    format!("已导出: {}", path.display())
                }
                Err(e) => format!("导出失败: {e}"),
            };
            self.persist_layout();
            self.push_toast(msg);
        }
        self.export_preview = None;
    }

    /// Import the file in the import-path input as new chapters
    /// (.docx/.odt/.md), then jump to the first imported scene.
    pub(crate) fn do_import_as_chapters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.import_path.read(cx).value().to_string();
        if path.trim().is_empty() {
            self.status_msg = "请先填写要导入的文件路径（.docx/.odt/.epub/.html/.fountain/.rtf/.md）".into();
            return;
        }
        // Import preview first (R-21): parse without writing.
        match store::Project::preview_import(std::path::Path::new(path.trim())) {
            Ok(book) => self.import_preview_msg = book.preview_summary(),
            Err(e) => {
                self.import_preview_msg = format!("导入预览失败（原项目不变）: {e}");
                self.status_msg = self.import_preview_msg.clone();
                return;
            }
        }
        let result = self
            .project
            .as_mut()
            .map(|p| p.import_document_as_chapters(std::path::Path::new(path.trim())));
        match result {
            Some(Ok(chapters)) => {
                self.status_msg = format!("已导入 {} 个新章节 · {}",
                    chapters.len(), self.import_preview_msg);
                self.module = Module::Manuscript;
                if let Some(ch) = chapters.first() {
                    let first = self.project.as_ref().and_then(|p| {
                        p.scenes(&ch.id)
                            .first()
                            .map(|s| (s.id.clone(), s.title.clone()))
                    });
                    if let Some((sid, title)) = first {
                        self.open_scene(ch.id.clone(), sid, title, window, cx);
                    }
                }
            }
            Some(Err(e)) => self.status_msg = format!("导入失败: {e}"),
            None => self.status_msg = "无当前项目".into(),
        }
    }

    /// Import the file in the import-path input as a brand-new
    /// project and switch to it.
    pub(crate) fn do_import_as_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.import_path.read(cx).value().to_string();
        if path.trim().is_empty() {
            self.status_msg = "请先填写要导入的文件路径（.docx/.odt/.epub/.html/.fountain/.rtf/.md）".into();
            return;
        }
        self.flush_pending();
        match store::import_document_as_project(&self.root, std::path::Path::new(path.trim())) {
            Ok(info) => {
                self.refresh_projects();
                let dir = info.dir.clone();
                self.switch_project(dir, window, cx);
                self.status_msg = format!("已导入为新项目《{}》", info.meta.name);
            }
            Err(e) => self.status_msg = format!("导入为新项目失败: {e}"),
        }
    }

    /// Export scope selector (R-02/R-03): whole book or one
    /// collection, collection order vs manuscript order. Scenes
    /// with compile_include=0 are always excluded.
    fn export_scope_row(&self, t: &Tokens, cx: &mut Context<Self>, prefix: &str) -> Div {
        let collections = self.project.as_ref()
            .map(|p| p.collections()).unwrap_or_default();
        let current_name = if self.export_collection_id.is_empty() {
            "全书".to_string()
        } else {
            collections.iter().find(|c| c.id == self.export_collection_id)
                .map(|c| format!("集合「{}」", c.name))
                .unwrap_or_else(|| "全书".into())
        };
        let ids: Vec<String> = std::iter::once(String::new())
            .chain(collections.iter().map(|c| c.id.clone())).collect();
        let order = self.export_collection_order;
        div().flex().gap(px(space::S2)).flex_wrap().items_center()
            .child(btn(t, SharedString::from(format!("{prefix}export-scope")),
                format!("导出范围：{current_name}（切换）"),
                !self.export_collection_id.is_empty())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pos = ids.iter()
                        .position(|id| *id == this.export_collection_id)
                        .unwrap_or(0);
                    this.export_collection_id = ids[(pos + 1) % ids.len()].clone();
                    this.refresh_export_preview();
                    cx.notify();
                })))
            .child(btn(t, SharedString::from(format!("{prefix}export-order")),
                if order { "顺序：集合顺序（切换）" } else { "顺序：正文顺序（切换）" },
                order)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.export_collection_order = !this.export_collection_order;
                    this.refresh_export_preview();
                    cx.notify();
                })))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("编译排除（compile_include=0）的场景始终不导出"))
    }

    fn compile_controls_row(&self, t: &Tokens, cx: &mut Context<Self>,
                            prefix: &str) -> Div {
        let presets = self.project.as_ref()
            .map(|p| p.list_compile_presets(&self.root).0).unwrap_or_default();
        let names: Vec<String> = std::iter::once(String::new())
            .chain(presets.iter().map(|p| p.name.clone())).collect();
        let current = if self.compile_preset_name.is_empty() {
            "投稿版（默认）".to_string()
        } else {
            let scope = presets.iter()
                .find(|p| p.name == self.compile_preset_name)
                .map(|p| if p.scope == "global" { "全局" } else { "项目级" })
                .unwrap_or("");
            format!("{}（{scope}）", self.compile_preset_name)
        };
        let bilingual_label = match self.compile_bilingual.as_str() {
            "en" => "双语：英文", "parallel" => "双语：对照",
            "separate" => "双语：分册", _ => "双语：中文",
        };
        let footnote_label = match self.compile_footnote_mode.as_str() {
            "endnote" => "尾注", "none" => "脚注：不导出", _ => "脚注",
        };
        div().flex().flex_col().gap(px(space::S2))
            .child(div().flex().gap(px(space::S2)).flex_wrap().items_center()
                .child(btn(t, SharedString::from(format!("{prefix}compile-preset-cycle")),
                    format!("编译预设：{current}（切换）"),
                    !self.compile_preset_name.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let pos = names.iter()
                            .position(|n| *n == this.compile_preset_name).unwrap_or(0);
                        this.compile_preset_name = names[(pos + 1) % names.len()].clone();
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-batch")),
                    "批量编译组合包（PDF+DOCX+EPUB）", true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_formats(
                            vec!["pdf".into(), "docx".into(), "epub".into()], cx);
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-save-project")),
                    "保存预设（项目级）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_compile_preset_ui(false, cx);
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-save-global")),
                    "保存预设（全局）", false)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.save_compile_preset_ui(true, cx);
                        cx.notify();
                    }))))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, SharedString::from(format!("{prefix}compile-bilingual")),
                    format!("{bilingual_label}（切换）"), self.compile_bilingual != "zh")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_bilingual = match this.compile_bilingual.as_str() {
                            "zh" => "en", "en" => "parallel",
                            "parallel" => "separate", _ => "zh",
                        }.to_string();
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-anon")),
                    format!("{} 匿名投稿", if self.compile_anonymous { "✓" } else { "○" }),
                    self.compile_anonymous)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_anonymous = !this.compile_anonymous;
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-odd-even")),
                    format!("{} 奇偶页页眉页脚", if self.compile_odd_even { "✓" } else { "○" }),
                    self.compile_odd_even)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_odd_even = !this.compile_odd_even;
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-scene-titles")),
                    format!("{} 场景标题+目录深度2",
                        if self.compile_scene_titles { "✓" } else { "○" }),
                    self.compile_scene_titles)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_scene_titles = !this.compile_scene_titles;
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-footnote")),
                    format!("{footnote_label}（切换）"),
                    self.compile_footnote_mode != "footnote")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_footnote_mode =
                            match this.compile_footnote_mode.as_str() {
                                "footnote" => "endnote", "endnote" => "none",
                                _ => "footnote",
                            }.to_string();
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-revision")),
                    format!("修订导出：{}（切换）", match self.compile_revision_mode.as_str() {
                        "show" => "显示修订", "accept" => "接受全部", _ => "仅最终稿" }),
                    self.compile_revision_mode != "final")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_revision_mode =
                            match this.compile_revision_mode.as_str() {
                                "final" => "show", "show" => "accept",
                                _ => "final",
                            }.to_string();
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-ai-mode")),
                    format!("AI 段落：{}（切换）", match self.compile_ai_mode.as_str() {
                        "exclude" => "排除 AI 段落", "only" => "仅 AI 段落", _ => "全部" }),
                    self.compile_ai_mode != "all")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_ai_mode =
                            match this.compile_ai_mode.as_str() {
                                "all" => "exclude", "exclude" => "only",
                                _ => "all",
                            }.to_string();
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-html-split")),
                    format!("{} HTML 分章", if self.compile_html_split { "✓" } else { "○" }),
                    self.compile_html_split)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.compile_html_split = !this.compile_html_split;
                        cx.notify();
                    })))
                .child(btn(t, SharedString::from(format!("{prefix}compile-image-mode")),
                    format!("图片：{}（切换）", match self.export_image_mode.as_str() {
                        "compress" => "压缩重编码", "omit" => "不嵌入", _ => "原图嵌入" }),
                    self.export_image_mode != "embed")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_image_mode = match this.export_image_mode.as_str() {
                            "embed" => "compress", "compress" => "omit",
                            _ => "embed",
                        }.to_string();
                        cx.notify();
                    }))))
            .child(field_label(t, "作者 / 预设名 / 状态过滤 / 标签过滤"))
            .child(Input::new(&self.export_author))
            .child(Input::new(&self.export_preset_name))
            .child(Input::new(&self.export_filter_status))
            .child(Input::new(&self.export_filter_label))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("占位符 {project_title}/{author}/{chapter_title}/{scene_title}/{word_count}/{date} 可用于页眉页脚/封面/章标题模板（预设 JSON 中编辑）；样式继承：项目样式集 → 模板 → 本次覆盖。"))
    }

    pub(crate) fn view_export_panel(
        &self,
        t: &Tokens,
        cx: &mut Context<Self>,
        prefix: &str,
    ) -> Div {
        let export_fold = fold_header(t, cx, "export:advanced",
            self.section_open("export:advanced"), None);
        let scope_row = self.export_scope_row(t, cx, prefix);
        let compile_row = self.compile_controls_row(t, cx, prefix);
        let template_btn = |id: &'static str, label: &'static str| {
            btn(
                t,
                SharedString::from(format!("{prefix}export-template-{id}")),
                label,
                self.export_template == id,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_export_template(id);
                cx.notify();
            }))
        };
        let toggle = |key: &'static str, label: String, on: bool| {
            btn(
                t,
                SharedString::from(format!("{prefix}export-toggle-{key}")),
                format!("{} {}", if on { "✓" } else { "○" }, label),
                on,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                match key {
                    "cover" => this.export_cover = !this.export_cover,
                    "toc" => this.export_toc = !this.export_toc,
                    "header-footer" => {
                        this.export_header_footer = !this.export_header_footer
                    }
                    _ => this.export_chapter_break = !this.export_chapter_break,
                }
                this.refresh_export_preview();
                cx.notify();
            }))
        };
        let format_btn = |format: &'static str, label: &'static str| {
            btn(
                t,
                SharedString::from(format!("{prefix}export-{format}")),
                label,
                self.export_pending.as_deref() == Some(format),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.export_pending = Some(format.to_string());
                this.refresh_export_preview();
                cx.notify();
            }))
        };

        let mut panel = card(t)
            .child(section_title(t, "Compile 编译导出"))
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(template_btn("submission", "投稿版"))
                    .child(template_btn("print", "打印版"))
                    .child(template_btn("minimal", "简洁版")),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(
                        ExportTemplate::from_id(&self.export_template)
                            .description()
                            .to_string(),
                    ),
            )
            .child(export_fold)
            .when(self.section_open("export:advanced"), |d| d.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S2))
                    .child(toggle("cover", "封面页".into(), self.export_cover))
                    .child(toggle("toc", "目录页".into(), self.export_toc))
                    .child(toggle(
                        "header-footer",
                        "页眉页脚".into(),
                        self.export_header_footer,
                    ))
                    .child(toggle(
                        "chapter-break",
                        "章前分页".into(),
                        self.export_chapter_break,
                    ))))
            .when(self.section_open("export:advanced"), |d| d.child(scope_row))
            .when(self.section_open("export:advanced"), |d| d.child(compile_row))
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(format_btn("docx", "导出 DOCX"))
                    .child(format_btn("pdf", "导出 PDF"))
                    .child(format_btn("odt", "导出 ODT"))
                    .child(format_btn("md", "导出 Markdown"))
                    .child(format_btn("txt", "导出 TXT"))
                    .child(format_btn("epub", "导出 EPUB"))
                    .child(format_btn("rtf", "导出 RTF"))
                    .child(format_btn("html", "导出 HTML"))
                    .child(format_btn("fountain", "导出 Fountain")),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(
                        "点格式后先看预览与编译前检查，确认再导出；编译前自动留安全快照。",
                    ),
            );

        if let (Some(format), Some(preview)) = (&self.export_pending, &self.export_preview) {
            let mut chapter_lines: Vec<String> = preview
                .chapters
                .iter()
                .take(12)
                .map(|(title, words)| format!("{title}（{words} 字）"))
                .collect();
            if preview.chapters.len() > 12 {
                chapter_lines.push(format!("…共 {} 章", preview.chapters.len()));
            }
            panel = panel
                .child(section_title(t, "导出预览 Export Preview"))
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "《{}》· {} 章 · {} 场景 · {} 字 · {} 段 · {} 张图片",
                            preview.title,
                            preview.chapter_count,
                            preview.scene_count,
                            preview.total_words,
                            preview.paragraph_count,
                            preview.image_count,
                        )),
                )
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "模板 {} · 预计约 {} 页（按模板版心估算，PDF 导出后以实际页数为准）",
                            preview.template_label, preview.estimated_pages,
                        )),
                )
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .child(preview.template_description.clone()),
                )
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted)
                        .child(chapter_lines.join(" · ")),
                )
                .children(crate::v2::compile_preview_notes(
                    format, preview.chapter_count, preview.total_words,
                    self.export_toc, self.export_header_footer)
                    .into_iter().map(|note| {
                        div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted).child(note)
                    }))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child("编译前检查（空场景/未翻译/缺图/坏链接/未保存）与安全快照在确认编译时执行，结果写入状态栏与 Exports/manifest.json。"))
                .child(
                    div()
                        .flex()
                        .gap(px(space::S2))
                        .child(
                            btn(
                                t,
                                SharedString::from(format!("{prefix}export-confirm")),
                                format!("确认导出 {}", format.to_uppercase()),
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_export();
                                cx.notify();
                            })),
                        )
                        .child(
                            btn(
                                t,
                                SharedString::from(format!("{prefix}export-cancel")),
                                "取消",
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.export_pending = None;
                                this.export_preview = None;
                                cx.notify();
                            })),
                        ),
                );
        }
        panel
    }
}
