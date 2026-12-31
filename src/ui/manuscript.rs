//! Manuscript editor page, paragraph alignment and annotations panels.

use super::*;

impl NovelStudio {
    pub(crate) fn view_manuscript(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let words_zh = count_words(&self.body_zh.read(cx).value());
        let words_en = count_words(&self.body_en.read(cx).value());
        let mut page = div()
            .flex_1()
            .flex()
            .flex_col()
            .p(px(space::S4))
            .gap(px(space::S3));
        // toolbar: title + bilingual toggle + rename + ai
        page = page.child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S2))
                .child(div().flex_1().child(Input::new(&self.editor_title)))
                .child(btn(t, "rename-scene", "重命名场景", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        let title = this.editor_title.read(cx).value().to_string();
                        if let (Some(cid), Some(sid), Some(p)) = (
                            this.sel_chapter.clone(),
                            this.sel_scene.clone(),
                            this.project.as_mut(),
                        ) {
                            if let Some(mut sc) =
                                p.scenes(&cid).into_iter().find(|s| s.id == sid)
                            {
                                sc.title = title.clone();
                                sc.pov = this.scene_pov.read(cx).value().to_string();
                                sc.location = this.scene_location.read(cx).value().to_string();
                                sc.conflict = this.scene_conflict.read(cx).value().to_string();
                                let _ = p.update_scene_meta(&sc);
                            }
                            if let Some(tab) = this
                                .tabs
                                .iter_mut()
                                .find(|t| matches!(&t.kind, TabKind::Scene { scene_id, .. } if *scene_id == sid))
                            {
                                tab.title = title;
                            }
                            this.status_msg = "场景信息已保存".into();
                        }
                        cx.notify();
                    },
                )))
                .child(
                    btn(
                        t,
                        "toggle-bilingual",
                        if self.bilingual {
                            "双语对照：开"
                        } else {
                            "双语对照：关"
                        },
                        self.bilingual,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.bilingual = !this.bilingual;
                        cx.notify();
                    })),
                )
                .child(btn(t, "find-in-scene", format!("查找 {}", self.binding_for("find")), self.find_open).on_click(cx.listener(
                    |this, _, window, cx| {
                        if this.find_open {
                            this.close_find(window, cx);
                        } else {
                            this.open_find("zh", window, cx);
                        }
                    },
                )))
                .child(btn(t, "focus-mode", format!("专注模式 {}", self.binding_for("focus")), false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.enter_focus();
                        cx.notify();
                    },
                ))),
        );
        // v1.3.0: secondary writing tools folded by default; the
        // row reappears while any of them is active so an open
        // panel can always be closed from here.
        let more_active = self.writing.scriv_open || self.show_versions
            || self.split_mode || self.show_para || self.show_annotations
            || self.show_sel_rewrite;
        if !self.focus_mode {
            page = page.child(fold_header(t, cx, "manuscript:more-tools",
                self.section_open("manuscript:more-tools") || more_active,
                more_active.then(|| "有工具正在使用中".to_string())));
        }
        if self.focus_mode || self.section_open("manuscript:more-tools") || more_active {
            page = page.child(
            div().flex().flex_wrap().items_center().gap(px(space::S2))
                .child(btn(t, "nav-back", "← 后退", false)
                    .on_click(cx.listener(|this, _, window, cx| this.nav_back(window, cx))))
                .child(btn(t, "nav-forward", "前进 →", false)
                    .on_click(cx.listener(|this, _, window, cx| this.nav_forward(window, cx))))
                .child(btn(t, "open-scrivenings", "连续编辑本章", self.writing.scriv_open)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let chapter = this.sel_chapter.clone().unwrap_or_default();
                        this.open_scrivenings(Vec::new(), &chapter, window, cx);
                    })))
                .child(
                    btn(t, "toggle-versions", if self.show_versions { "版本历史：开" } else { "版本历史" }, self.show_versions)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_versions = !this.show_versions;
                            cx.notify();
                        })),
                )
                .child(btn(t, "toggle-split", if self.split_mode { "分屏编辑：开" } else { "分屏编辑" }, self.split_mode)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.split_mode = !this.split_mode;
                        if this.split_mode && this.split_scene.is_none() {
                            // default: next scene after current
                            let next = this.project.as_ref().and_then(|p| {
                                let scenes = p.all_scenes();
                                let pos = scenes.iter().position(|s| Some(&s.id) == this.sel_scene.as_ref())
                                    .unwrap_or(0);
                                scenes.get(pos + 1).or_else(|| scenes.first())
                                    .map(|s| (s.chapter_id.clone(), s.id.clone(), s.title.clone()))
                            });
                            if let Some((cid, sid, title)) = next {
                                let body = this.project.as_ref()
                                    .map(|p| p.read_scene_body(&sid, "zh")).unwrap_or_default();
                                this.split_scene = Some((cid, sid, title));
                                this.body_split.update(cx, |s, cx| s.set_value(body, window, cx));
                            }
                        }
                        cx.notify();
                    })))
                .child(btn(t, "toggle-para", if self.show_para { "逐段对齐：开" } else { "逐段对齐" }, self.show_para)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_para = !this.show_para;
                        cx.notify();
                    })))
                .child(btn(t, "toggle-ann", if self.show_annotations { "批注：开" } else { "批注" }, self.show_annotations)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_annotations = !this.show_annotations;
                        cx.notify();
                    })))
                .child(btn(t, "snapshot-now", "保存快照", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.flush_pending();
                        if let (Some(sid), Some(p)) = (this.sel_scene.clone(), this.project.as_mut()) {
                            this.status_msg = match p.snapshot_scene(&sid, "zh", "手动快照") {
                                Ok(true) => "已保存快照".into(),
                                Ok(false) => "与最新快照相同，未重复保存".into(),
                                Err(e) => format!("快照失败: {e}"),
                            };
                        }
                        cx.notify();
                    },
                )))
                .child(btn(t, "toggle-sel-rewrite", if self.show_sel_rewrite { "AI 选区改写：开" } else { "AI 选区改写" }, self.show_sel_rewrite)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_sel_rewrite = !this.show_sel_rewrite;
                        cx.notify();
                    })))
                .child(btn(t, "goto-ai", "AI 场景助手", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        // v3.2: AI lives in the writing scene;
                        // selection -> polish, else continuation.
                        let range = this.body_zh.read(cx).selected_range();
                        let action = if range.start < range.end {
                            ai::SceneAction::Polish
                        } else {
                            ai::SceneAction::Continue
                        };
                        this.open_scene_ai(action, cx);
                    },
                ))),
            );
        }
        if !self.focus_mode {
            page = page.child(
                div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child(self.breadcrumb_text()));
        }
        page = page.child(
            div()
                .flex()
                .gap(px(space::S4))
                .text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted)
                .child(format!("本场景字数：中文 {words_zh} · English {words_en}"))
                .child(self.save_status.clone()),
        );
        if self.desk_enabled() && !self.focus_mode {
            page = page.child(self.desk_strip(t, cx));
            page = page.child(self.desk_hud(t));
        }
        if self.show_versions {
            let mut panel = card(t).child(section_title(t, "版本历史 Scene Versions（中文正文）"))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child("保存时自动留快照（30 秒节流）；保留最近 100 版 + 更早每天 1 版稀疏保留。恢复前自动快照当前稿，可撤销。"))
                .child(btn(t, "prune-versions",
                    if self.prune_armed { "确认清理（见状态栏预览）" } else { "清理旧快照（保留最近 100 + 每日 1 版）" },
                    self.prune_armed)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            if this.prune_armed {
                                this.prune_armed = false;
                                this.status_msg = match p.prune_versions_with_report(100) {
                                    Ok(r) => format!("已清理 {} 个旧快照，释放约 {} 字节", r.delete_count, r.freed_bytes),
                                    Err(e) => format!("清理失败: {e}"),
                                };
                            } else {
                                this.status_msg = match p.prune_preview(100) {
                                    Ok(r) if r.delete_count == 0 => "无需清理：没有可删的旧快照".into(),
                                    Ok(r) => {
                                        this.prune_armed = true;
                                        format!("清理预览：将删 {} 条、释放约 {} 字节（保留 {} 条），再点一次确认", r.delete_count, r.freed_bytes, r.keep_count)
                                    }
                                    Err(e) => format!("清理预览失败: {e}"),
                                };
                            }
                        }
                        cx.notify();
                    })));
            if let Some(p) = &self.project {
                if let Ok(u) = p.version_usage() {
                    panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(format!("快照占用：共 {} 条、约 {} 字节（逻辑字节，数据库文件需 VACUUM 才缩小）", u.total_versions, u.total_bytes)));
                }
            }
            if self.editing_version.is_some() {
                panel = panel.child(
                    div().flex().items_center().gap(px(space::S2))
                        .child(div().flex_1().child(Input::new(&self.version_note_input)))
                        .child(btn(t, "version-note-save", "保存备注", true).on_click(cx.listener(
                            |this, _, _, cx| {
                                let note = this.version_note_input.read(cx).value().to_string();
                                if let (Some(p), Some(vid)) = (this.project.as_mut(), this.editing_version.clone()) {
                                    this.status_msg = match p.rename_version_note(&vid, &note) {
                                        Ok(()) => "快照备注已更新".into(),
                                        Err(e) => format!("改备注失败: {e}"),
                                    };
                                }
                                this.editing_version = None;
                                cx.notify();
                            },
                        )))
                        .child(btn(t, "version-note-cancel", "取消", false).on_click(cx.listener(
                            |this, _, _, cx| { this.editing_version = None; cx.notify(); },
                        ))),
                );
            }
            if let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) {
                let versions = p.scene_versions(sid, "zh");
                if versions.is_empty() {
                    panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child("暂无版本历史快照：修改正文后保存，或点「保存快照」。"));
                }
                for v in versions.into_iter().take(12) {
                    let vid = v.id.clone();
                    let vid_diff = v.id.clone();
                    let vid_note = v.id.clone();
                    let note0 = v.note.clone();
                    let preview: String = v.body.chars().take(60).collect::<String>().replace('\n', " ");
                    panel = panel.child(
                        div().flex().items_center().gap(px(space::S3))
                            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                                .child(format!("{} · {}", format_time(v.created_at), v.note)))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary).child(preview))
                            .child(btn(t, SharedString::from(format!("diff-{vid_diff}")), "差异", self.diff_version.as_deref() == Some(vid_diff.as_str()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.flush_pending();
                                    this.diff_version = if this.diff_version.as_deref() == Some(vid_diff.as_str()) {
                                        None
                                    } else { Some(vid_diff.clone()) };
                                    cx.notify();
                                })))
                            .child(btn(t, SharedString::from(format!("note-{vid_note}")), "改备注", false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.editing_version = Some(vid_note.clone());
                                    let note0 = note0.clone();
                                    this.version_note_input.update(cx, |s, cx| s.set_value(note0, window, cx));
                                    cx.notify();
                                })))
                            .child(btn(t, SharedString::from(format!("restore-{vid}")), "恢复", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.confirm_restore = Some(vid.clone());
                                    cx.notify();
                                }))),
                    );
                }
            }
            if let (Some(p), Some(vid)) = (&self.project, &self.diff_version) {
                if let Ok(diff) = p.version_diff(vid) {
                    let mut dpanel = div().flex().flex_col().gap(px(2.0))
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                            .child("差异（- 快照 / + 当前稿，只读）"));
                    for (tag, line) in diff.into_iter().take(200) {
                        let color = match tag { '-' => t.red, '+' => t.green, _ => t.text_muted };
                        dpanel = dpanel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .font_family(font::MONO).text_color(color)
                            .child(format!("{tag} {line}")));
                    }
                    panel = panel.child(dpanel);
                }
            }
            page = page.child(panel);
        }
        if self.show_para {
            page = page.child(div().id("para-scroll").overflow_y_scroll()
                .max_h(px(420.0)).child(self.para_panel(t, cx)));
        }
        if self.show_annotations {
            page = page.child(self.annotations_panel(t, cx));
        }
        if self.show_sel_rewrite {
            page = page.child(self.sel_rewrite_panel(t, cx));
        }
        // v3.2.0 scene-embedded AI: entry bar + in-place panel
        // beside the manuscript (not the AI page).
        if !self.focus_mode {
            page = page.child(self.scene_ai_entry_bar(t, cx));
        }
        if self.scene_ai.is_some() {
            page = page.child(self.scene_ai_panel(t, cx));
        }
        // v1.2.0 full-bleed paper stage (doc 5.2.0): the paper
        // fills the whole editor panel edge to edge; only the
        // reading column inside it is width-limited and centred.
        // Text hierarchy: meta row (label/word count, muted) above
        // the paper, body ink on clean paper inside it.
        let reading_w = if self.focus_mode {
            self.writing.focus.paper_w
        } else if self.desk_enabled() {
            self.nocturne.paper_w
        } else {
            760.0
        };
        let paper_ink = crate::nocturne::paper_spec(self.nocturne.paper_kind()).ink;
        let editor_zh = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .child(
                div().flex().items_center().gap(px(space::S3))
                    .child(field_label(t, "中文正文 Chinese"))
                    .child(div().flex_1())
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(format!("{words_zh} 字 · 自动保存"))),
            )
            .child(
                div()
                    .flex_1()
                    .relative()
                    .overflow_hidden()
                    .w_full()
                    .font_family(font::EDITOR_CJK)
                    .text_size(px(if self.focus_mode {
                        self.writing.focus.font_size
                    } else { text_size::EDITOR }))
                    .when(self.desk_enabled(), |d| {
                        d.bg(rgb(self.paper_bg())).rounded(px(radius::LG))
                            .border_1().border_color(t.border).when(crate::theme::surface(crate::v3::SurfaceKind::Paper).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_md())
                            .text_color(rgb(paper_ink))
                    })
                    .when(self.focus_mode && !self.desk_enabled()
                        && self.writing.focus.theme != "system", |d| {
                        let (bg, fg) = self.writing.focus.paper_colors();
                        d.bg(rgb(bg)).rounded(px(radius::LG)).when(crate::theme::surface(crate::v3::SurfaceKind::Paper).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_md())
                            .text_color(rgb(fg))
                    })
                    .when(!self.desk_enabled() && !self.focus_mode, |d| {
                        d.bg(t.bg_panel).rounded(px(radius::LG))
                            .border_1().border_color(t.border).when(crate::theme::surface(crate::v3::SurfaceKind::Card).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_sm())
                    })
                    .child(self.paper_canvas())
                    .child(
                        div().h_full().w_full().flex().justify_center()
                            .px(px(space::S4))
                            // v3.1.0 capture phase: right-click menu,
                            // text-drag arming, Ctrl+F, auto-pair /
                            // smart punctuation (IME passes through).
                            .capture_any_mouse_down(cx.listener(
                                |this, event: &MouseDownEvent, window, cx| {
                                    if this.editor_capture_mouse_down(
                                        "zh", event, window, cx)
                                    {
                                        cx.stop_propagation();
                                        window.prevent_default();
                                    }
                                }))
                            .capture_key_down(cx.listener(
                                |this, event: &KeyDownEvent, window, cx| {
                                    if this.editor_capture_key(
                                        "zh", event, window, cx)
                                    {
                                        cx.stop_propagation();
                                    }
                                }))
                            .on_mouse_move(cx.listener(
                                |this, event: &MouseMoveEvent, _, cx| {
                                    this.editor_mouse_move(event, cx);
                                }))
                            .on_mouse_up(MouseButton::Left, cx.listener(
                                |this, event: &MouseUpEvent, window, cx| {
                                    this.editor_mouse_up(event, window, cx);
                                }))
                            .child(
                                div().w_full().max_w(px(reading_w)).h_full()
                                    .pt(px(space::S4))
                                    .when(self.focus_mode, |d| {
                                        // typewriter scrolling padding
                                        d.pt(px(self.writing.focus
                                            .typewriter_padding(720.0) / 3.0))
                                    })
                                    .child(Textarea::new(&self.body_zh).h_full()),
                            ),
                    )
                    .child(self.selection_toolbar(t, "zh", cx))
                    .child(self.drag_insert_line(t, "zh", cx))
                    .child(self.find_bar(t, "zh", cx)),
            )
            .child(self.smarttype_bar(t, cx));
        if self.writing.scriv_open {
            page = page.child(self.view_scrivenings(t, cx));
            return page;
        }
        if self.split_mode {
            // Split editing (v0.5.0, generalised v0.8.1 R-13):
            // any scene/character/world/notes target, lockable
            // reference, follow mode, ratio + orientation persisted.
            let ratio = self.writing.split_ratio.clamp(0.2, 0.8);
            let divider = div()
                .id("split-divider")
                .w(px(if self.writing.split_vertical { 0.0 } else { 6.0 }))
                .h(px(if self.writing.split_vertical { 6.0 } else { 0.0 }))
                .cursor_col_resize()
                .bg(t.border)
                .hover(|s| s.bg(t.accent))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.writing.split_dragging = true;
                    cx.notify();
                }));
            let main_pane = div().flex().flex_col()
                .w(relative(if self.writing.split_vertical { 1.0 } else { ratio }))
                .h(relative(if self.writing.split_vertical { ratio } else { 1.0 }))
                .child(editor_zh);
            let ref_pane = div().flex().flex_col().flex_1().child(self.split_pane(t, cx));
            page = page.child(
                if self.writing.split_vertical {
                    div().flex_1().flex().flex_col().gap(px(space::S2))
                        .child(main_pane).child(divider).child(ref_pane)
                } else {
                    div().flex_1().flex().gap(px(space::S2))
                        .child(main_pane).child(divider).child(ref_pane)
                },
            );
        } else if self.bilingual {
            let editor_en = div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(space::S1))
                .child(
                    div().flex().items_center().gap(px(space::S3))
                        .child(field_label(t, "English Version"))
                        .child(div().flex_1())
                        .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                            .text_color(t.text_muted)
                            .child(format!("{words_en} words"))),
                )
                .child(
                    div()
                        .flex_1()
                        .relative()
                        .overflow_hidden()
                        .w_full()
                        .font_family(font::EDITOR)
                        .text_size(px(crate::theme::scaled_text(text_size::EDITOR)))
                        .when(self.desk_enabled(), |d| {
                            d.bg(rgb(self.paper_bg())).rounded(px(radius::LG))
                                .border_1().border_color(t.border).when(crate::theme::surface(crate::v3::SurfaceKind::Paper).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_md())
                                .text_color(rgb(paper_ink))
                        })
                        .when(!self.desk_enabled(), |d| {
                            d.bg(t.bg_panel).rounded(px(radius::LG))
                                .border_1().border_color(t.border).when(crate::theme::surface(crate::v3::SurfaceKind::Card).shadow != crate::v3::ShadowLevel::None, |d| d.shadow_sm())
                        })
                        .child(self.paper_canvas())
                        .child(
                            div().h_full().w_full().flex().justify_center()
                                .px(px(space::S4))
                                .capture_any_mouse_down(cx.listener(
                                    |this, event: &MouseDownEvent, window, cx| {
                                        if this.editor_capture_mouse_down(
                                            "en", event, window, cx)
                                        {
                                            cx.stop_propagation();
                                            window.prevent_default();
                                        }
                                    }))
                                .capture_key_down(cx.listener(
                                    |this, event: &KeyDownEvent, window, cx| {
                                        if this.editor_capture_key(
                                            "en", event, window, cx)
                                        {
                                            cx.stop_propagation();
                                        }
                                    }))
                                .on_mouse_move(cx.listener(
                                    |this, event: &MouseMoveEvent, _, cx| {
                                        this.editor_mouse_move(event, cx);
                                    }))
                                .on_mouse_up(MouseButton::Left, cx.listener(
                                    |this, event: &MouseUpEvent, window, cx| {
                                        this.editor_mouse_up(event, window, cx);
                                    }))
                                .child(
                                    div().w_full().max_w(px(reading_w)).h_full()
                                        .pt(px(space::S4))
                                        .child(Textarea::new(&self.body_en).h_full()),
                                ),
                        )
                        .child(self.selection_toolbar(t, "en", cx))
                        .child(self.drag_insert_line(t, "en", cx))
                        .child(self.find_bar(t, "en", cx)),
                );
            page = page.child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(space::S4))
                    .child(editor_zh)
                    .child(editor_en),
            );
        } else {
            page = page.child(div().flex_1().flex().child(editor_zh));
        }
        if self.show_versions {
            page = page.child(self.snapshot_panel(t, cx));
        }
        page
    }

    /// v2.0.0 SmartType-style completion bar: when the body
    /// ends mid-name (character/alias/location), offer the
    /// suffix; clicking appends only the missing suffix.
    /// Nothing is rewritten, and no bar shows otherwise.
    pub(crate) fn smarttype_bar(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(p) = &self.project else { return div() };
        let body = self.body_zh.read(cx).value().to_string();
        let Some(fragment) = crate::v2::trailing_fragment(&body) else {
            return div();
        };
        let characters: Vec<(String, Vec<String>)> = p.characters().into_iter()
            .map(|c| {
                let aliases = c.aliases.split(['、', ',', '，', ';', '；'])
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty()).collect();
                (c.name, aliases)
            }).collect();
        let mut locations: Vec<String> = p.world_entries().into_iter()
            .map(|e| e.title).collect();
        for ch in p.chapters() {
            for sc in p.scenes(&ch.id) {
                if !sc.location.trim().is_empty()
                    && !locations.contains(&sc.location) {
                    locations.push(sc.location);
                }
            }
        }
        let completions = crate::v2::smart_completions(&fragment, &characters, &locations);
        if completions.is_empty() {
            return div();
        }
        let mut bar = div().flex().items_center().gap(px(space::S2))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                .text_color(t.text_muted).child("补全："));
        for c in completions {
            let suffix = c.suffix.clone();
            bar = bar.child(
                btn(t, SharedString::from(format!("smart-{}", c.full)),
                    format!("{} {}", c.kind, c.full), false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let cur = this.body_zh.read(cx).value().to_string();
                    let next = format!("{cur}{suffix}");
                    this.body_zh.update(cx, |s, cx| s.set_value(next, window, cx));
                    cx.notify();
                })),
            );
        }
        bar
    }

    /// Per-paragraph alignment panel (v0.5.0).
    pub(crate) fn para_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(section_title(t, "逐段翻译对齐 Paragraph Alignment（中英按段对应）"))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("状态：已译 / 未译 / 待复核（中文段在确认后被改动）/ 英文多段。AI 译文走 Diff Review，确认才写入英文版。"));
        let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) else {
            return panel;
        };
        let pairs = p.paragraph_alignment(sid);
        if pairs.is_empty() {
            return panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child("当前场景为空。"));
        }
        for pair in &pairs {
            let (label, color) = match pair.status.as_str() {
                "translated" => ("已译", t.green),
                "untranslated" => ("未译", t.amber),
                "stale" => ("待复核", t.red),
                "extra-en" => ("英文多段", t.amber),
                _ => ("空段", t.text_muted),
            };
            let idx = pair.idx;
            panel = panel.child(
                div().flex().gap(px(space::S3)).items_start()
                    .py(px(space::S2)).border_b_1().border_color(t.border)
                    .child(div().w(px(64.0)).text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(color)
                        .child(format!("第{}段 {label}", idx + 1)))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                        .child(if pair.zh.is_empty() { "（中文缺段）".into() } else { pair.zh.clone() }))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(if pair.en.is_empty() { "（英文缺段）".into() } else { pair.en.clone() }))
                    .child(div().flex().flex_col().gap(px(space::S1))
                        .child(btn(t, SharedString::from(format!("para-ai-{idx}")),
                            if self.ai_busy { "翻译中…" } else { "AI 翻译此段" }, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_para_translate(idx, cx);
                            })))
                        .child(btn(t, SharedString::from(format!("para-ok-{idx}")),
                            "标记已确认", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let (Some(sid), Some(p)) =
                                    (this.sel_scene.clone(), this.project.as_mut()) {
                                    this.status_msg = match p.mark_para_reviewed(&sid, idx) {
                                        Ok(()) => format!("第{}段已标记确认；之后中文改动会标为待复核", idx + 1),
                                        Err(e) => format!("标记失败: {e}"),
                                    };
                                }
                                cx.notify();
                            })))),
            );
        }
        if let Some((idx, original, suggestion)) = &self.para_suggestion {
            let idx = *idx;
            panel = panel.child(
                card(t).border_color(t.blue)
                    .child(section_title(t, &format!("Diff Review：第{}段译文建议", idx + 1)))
                    .child(field_label(t, "原英文段"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(if original.is_empty() { "（无）".into() } else { original.clone() }))
                    .child(field_label(t, "AI 建议译文"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                        .child(suggestion.clone()))
                    .child(div().flex().gap(px(space::S2))
                        .child(btn(t, "para-accept", "接受（写入英文版此段）", true)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some((idx, _, suggestion)) = this.para_suggestion.take() {
                                    let mut adopted_snapshot: Option<String> = None;
                                    if let (Some(sid), Some(p)) =
                                        (this.sel_scene.clone(), this.project.as_mut()) {
                                        let en = p.read_scene_body(&sid, "en");
                                        let new_en = replace_paragraph(&en, idx, &suggestion);
                                        match p.write_scene_body(&sid, "en", &new_en) {
                                            Ok(()) => {
                                                let _ = p.mark_para_reviewed(&sid, idx);
                                                adopted_snapshot = Some(en);
                                                this.body_en.update(cx, |s, cx| {
                                                    s.set_value(new_en, window, cx)
                                                });
                                                this.status_msg = "译文已写入英文版并标记确认（可在 AI 历史回退）".into();
                                            }
                                            Err(e) => this.status_msg = format!("写入失败: {e}"),
                                        }
                                    }
                                    if let Some(before) = adopted_snapshot {
                                        let hid = this.para_history_id.take();
                                        this.mark_history(&hid, 1, Some(&before));
                                    }
                                }
                                cx.notify();
                            })))
                        .child(btn(t, "para-reject", "拒绝（保留原译文）", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.para_suggestion = None;
                                let hid = this.para_history_id.take();
                                this.mark_history(&hid, -1, None);
                                this.status_msg = "已拒绝逐段译文建议".into();
                                cx.notify();
                            })))),
            );
        }
        panel
    }

    /// Highlight annotations panel (v0.5.0): annotate the current text
    /// selection; stale offsets are flagged, never silently moved.
    pub(crate) fn annotations_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t)
            .child(div().flex().items_center().gap(px(space::S2))
                .child(lucide(include_bytes!("../../assets/icons/message-square-text.svg"),
                    t.accent, 15.0))
                .child(section_title(t, "高亮批注 Annotations（选中正文后添加）")));
        panel = panel.child(
            div().flex().gap(px(space::S2)).items_center()
                .child(div().flex_1().child(Input::new(&self.ann_note)))
                .child(btn(t, "ann-add", "为选中文字加批注", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        let range = this.body_zh.read(cx).selected_range();
                        let note = this.ann_note.read(cx).value().to_string();
                        if range.start >= range.end {
                            this.status_msg = "请先在中文正文中选中一段文字再加批注".into();
                        } else if let (Some(sid), Some(p)) =
                            (this.sel_scene.clone(), this.project.as_mut()) {
                            this.status_msg = match p.add_annotation(
                                &sid, "zh", range.start, range.end, note.trim()) {
                                Ok(a) => format!("批注已添加：「{}」", a.quote),
                                Err(e) => format!("添加批注失败: {e}"),
                            };
                        }
                        cx.notify();
                    },
                ))),
        );
        if let (Some(p), Some(sid)) = (&self.project, &self.sel_scene) {
            let anns = p.annotations(sid);
            if anns.is_empty() {
                panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                    .child("暂无批注。"));
            }
            for a in anns {
                let (aid, start, end, stale) = (a.id.clone(), a.start, a.end, a.stale);
                panel = panel.child(
                    div().flex().items_center().gap(px(space::S2))
                        .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(if stale { t.amber } else { t.text_secondary })
                            .child(format!("「{}」{} {}",
                                a.quote,
                                if a.note.is_empty() { String::new() }
                                else { format!("— {}", a.note) },
                                if stale { "（⚠ 正文已改动，位置失效）" } else { "" })))
                        .child(btn(t, SharedString::from(format!("ann-jump-{aid}")), "定位", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if stale {
                                    this.status_msg = "该批注位置已失效（正文改动），无法定位".into();
                                } else {
                                    this.body_zh.update(cx, |s, cx| {
                                        s.set_selected_range(start as usize..end as usize, cx)
                                    });
                                    this.status_msg = "已选中批注原文".into();
                                }
                                cx.notify();
                            })))
                        .child(btn(t, SharedString::from(format!("ann-del-{aid}")), "删除", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) = this.project.as_mut() {
                                    let _ = p.delete_annotation(&aid);
                                    this.status_msg = "批注已删除".into();
                                }
                                cx.notify();
                            }))),
                );
            }
        }
        panel
    }
}

impl NovelStudio {
    /// Selection-level AI rewrite panel (v0.7.0): select text in the
    /// Chinese editor, give an instruction, review suggestion + reason
    /// in Diff Review, accept replaces only the captured range after
    /// offset/content verification (drift = refuse).
    pub(crate) fn sel_rewrite_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let body = self.body_zh.read(cx).value().to_string();
        let range = self.body_zh.read(cx).selected_range();
        let selection_text = if range.start < range.end
            && range.end <= body.len()
            && body.is_char_boundary(range.start)
            && body.is_char_boundary(range.end)
        {
            body[range.start..range.end].to_string()
        } else {
            String::new()
        };
        let budget = ai::ContextBudget::new(
            &self.sel_instruction.read(cx).value(),
            &selection_text,
            self.ai_context_limit,
        );
        let mode = self.ai_mode();
        let mut panel = card(t)
            .child(section_title(t, "AI 选区精细改写 Selection Rewrite（Diff Review）"))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child(format!(
                        "在中文正文中选中一段文字 → 输入改写要求 → 生成建议与原因 → 确认后只替换选区。采纳前校验选区原文（哈希/内容比对），正文已变则拒绝防错位。当前模式：{}",
                        mode.label()
                    )),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(if selection_text.is_empty() { t.amber } else { t.text_primary })
                    .child(if selection_text.is_empty() {
                        "当前选区：无（请先在正文中选中文字）".to_string()
                    } else {
                        format!(
                            "当前选区（{} 字）：{}",
                            selection_text.chars().count(),
                            selection_text
                        )
                    }),
            )
            .child(field_label(t, "改写要求"))
            .child(Input::new(&self.sel_instruction))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(if budget.over_limit() { t.red } else { t.text_muted })
                    .child(budget.describe()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(
                        btn(
                            t,
                            "sel-rewrite-run",
                            if self.ai_busy { "生成中…" } else { "生成选区改写建议" },
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.ai_busy {
                                this.run_selection_rewrite(cx);
                            }
                            cx.notify();
                        })),
                    )
                    .when(self.ai_busy, |d| {
                        d.child(btn(t, "sel-rewrite-cancel", "取消生成", false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.cancel_ai();
                                cx.notify();
                            }),
                        ))
                    }),
            );
        if self.ai_busy || !self.ai_stream_text.is_empty() {
            panel = panel.child(
                div()
                    .p(px(space::S3))
                    .rounded(px(radius::MD))
                    .bg(t.bg_app)
                    .border_1()
                    .border_color(t.blue)
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(t.text_primary)
                    .child(if self.ai_stream_text.is_empty() {
                        "等待模型输出…".to_string()
                    } else {
                        self.ai_stream_text.clone()
                    }),
            );
        }
        if let Some(sug) = &self.sel_suggestion {
            panel = panel.child(
                card(t)
                    .border_color(t.blue)
                    .child(section_title(t, "Diff Review：选区改写"))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                        .child(format!("改写要求：{}", sug.instruction)))
                    .child(field_label(t, "原文选区 Original"))
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_secondary)
                            .child(sug.sel.original.clone()),
                    )
                    .child(field_label(t, "AI 建议 Suggestion"))
                    .child(
                        div()
                            .p(px(space::S3))
                            .rounded(px(radius::MD))
                            .bg(t.bg_app)
                            .border_1()
                            .border_color(t.blue)
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(sug.suggestion.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_secondary)
                            .child(format!("原因：{}", sug.reason)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .child(
                                btn(t, "sel-accept", "接受（只替换选区）", true).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.accept_selection_rewrite(window, cx);
                                    }),
                                ),
                            )
                            .child(btn(t, "sel-reject", "拒绝（保留原稿）", false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    if let Some(sug) = this.sel_suggestion.take() {
                                        this.mark_history(&sug.history_id, -1, None);
                                    }
                                    this.status_msg = "已拒绝选区改写建议，原稿未改动".into();
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }
        panel
    }
}
