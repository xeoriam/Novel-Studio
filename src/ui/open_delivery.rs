//! v4.2.0 open & delivery panels (Dashboard): external-agent
//! proposals (MCP propose level) awaiting confirmation, and
//! version groups with final marks + delivery records.

use super::*;

fn od_muted(t: &Tokens, text: String) -> Div {
    div()
        .text_size(px(crate::theme::scaled_text(text_size::SM)))
        .text_color(t.text_muted)
        .child(text)
}

impl NovelStudio {
    /// External proposals: accept (snapshot + undoable) / reject /
    /// undo-accept. Manuscript changes only on explicit accept.
    pub(crate) fn proposals_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "外部提议（MCP 提议写入 · 确认才落稿，接受可撤销）"));
        let Some(p) = &self.project else {
            return panel.child(od_muted(t, "先打开一个项目".into()));
        };
        let proposals = p.proposals();
        if proposals.is_empty() {
            panel = panel.child(od_muted(t, if self.mcp_enabled {
                "暂无提议。外部智能体通过 MCP 提议的场景修改会出现在这里，原稿不会被直接改动。".into()
            } else {
                "MCP 本机连接默认关闭（设置 → 数据与隐私 开启）。开启后外部智能体的提议会出现在这里。".into()
            }));
            return panel;
        }
        for prop in proposals.iter().take(20) {
            let current_words = crate::store::count_words(
                &p.read_scene_body(&prop.scene_id,
                    if prop.lang.is_empty() { "zh" } else { &prop.lang }));
            let new_words = crate::store::count_words(&prop.new_body);
            let status_label = match prop.status.as_str() {
                "pending" => "待确认",
                "accepted" => "已接受",
                "rejected" => "已拒绝",
                "undone" => "已撤销",
                other => other,
            };
            let mut row = div().flex().flex_col().gap(px(space::S1))
                .child(div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_primary)
                    .child(format!("场景「{}」· {} · {} · 字数 {} → {}",
                        prop.scene_title, status_label,
                        format_time(prop.created_at),
                        current_words, new_words)));
            if !prop.note.is_empty() {
                row = row.child(od_muted(t, format!("提议说明：{}", prop.note)));
            }
            let excerpt: String = prop.new_body.chars().take(160).collect();
            row = row.child(od_muted(t, format!("新正文摘录：{excerpt}")));
            let mut actions = div().flex().gap(px(space::S2)).flex_wrap();
            if prop.status == "pending" {
                let id = prop.id.clone();
                actions = actions.child(btn(t,
                    SharedString::from(format!("prop-accept-{}", prop.id)),
                    "接受落稿（先快照）", true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.flush_pending();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.accept_proposal(&id) {
                                Ok(title) => format!(
                                    "已接受提议，场景「{title}」已落稿（可撤销）"),
                                Err(e) => format!("接受失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
                let id = prop.id.clone();
                actions = actions.child(btn(t,
                    SharedString::from(format!("prop-reject-{}", prop.id)),
                    "拒绝", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.reject_proposal(&id) {
                                Ok(()) => "已拒绝提议，原稿未改动".into(),
                                Err(e) => format!("拒绝失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
            }
            if prop.status == "accepted" {
                let id = prop.id.clone();
                actions = actions.child(btn(t,
                    SharedString::from(format!("prop-undo-{}", prop.id)),
                    "撤销接受（恢复原正文）", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.flush_pending();
                        if let Some(p) = this.project.as_mut() {
                            this.status_msg = match p.undo_proposal(&id) {
                                Ok(title) => format!(
                                    "已撤销，场景「{title}」恢复接受前正文"),
                                Err(e) => format!("撤销失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
            }
            row = row.child(actions);
            panel = panel.child(row);
        }
        panel
    }

    /// Version groups (compile batches) + final marks + delivery
    /// records.
    pub(crate) fn versions_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let mut panel = card(t).child(section_title(t,
            "版本组与交付（同批导出成组 · 每组标一个定稿 · 交付有记录）"));
        let Some(p) = &self.project else {
            return panel.child(od_muted(t, "先打开一个项目".into()));
        };
        let groups = p.version_group_list();
        if groups.is_empty() {
            panel = panel.child(od_muted(t,
                "尚无编译导出记录。先在「Compile 编译导出」批量编译一次，同批文件会自动成组。".into()));
        }
        for group in groups.iter().take(10) {
            panel = panel.child(div()
                .text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(t.text_primary)
                .child(format!("预设「{}」· {} · {} 个文件{}",
                    group.preset_name, format_time(group.exported_at),
                    group.entries.len(),
                    if group.final_file.is_empty() {
                        String::new()
                    } else {
                        format!(" · 定稿：{}", group.final_file)
                    })));
            for entry in &group.entries {
                let is_final = group.final_file == entry.file;
                let suggested = crate::delivery::delivery_name_suggestion(&entry.file);
                let (key, file) = (group.key.clone(), entry.file.clone());
                let mut row = div().flex().items_center().gap(px(space::S2)).flex_wrap()
                    .child(div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(if is_final { t.accent } else { t.text_secondary })
                        .child(format!("{}{}（{} · {} KB）",
                            if is_final { "★定稿 " } else { "" },
                            entry.file, entry.format,
                            entry.file_bytes / 1024)));
                if suggested != entry.file {
                    row = row.child(od_muted(t,
                        format!("交付名建议：{suggested}")));
                }
                row = row.child(btn(t,
                    SharedString::from(format!("final-{}-{}", group.key, entry.file)),
                    if is_final { "取消定稿" } else { "标为定稿" }, is_final)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.project.as_mut() {
                            let target = if is_final { "" } else { file.as_str() };
                            this.status_msg = match p.mark_final(&key, target) {
                                Ok(()) => if target.is_empty() {
                                    "已取消定稿标记".into()
                                } else {
                                    format!("已标定稿：{target}")
                                },
                                Err(e) => format!("标定稿失败: {e}"),
                            };
                        }
                        cx.notify();
                    })));
                panel = panel.child(row);
            }
        }
        // delivery records
        let records = p.version_groups().deliveries;
        panel = panel.child(section_title(t, "交付记录（交给谁 / 哪版 / 备注）"));
        if records.is_empty() {
            panel = panel.child(od_muted(t, "暂无交付记录。".into()));
        }
        for rec in records.iter().rev().take(20) {
            let id = rec.id.clone();
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2)).flex_wrap()
                    .child(div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!("{} ← {} · {}{}",
                            rec.to, rec.file, format_time(rec.at),
                            if rec.note.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", rec.note)
                            })))
                    .child(btn(t,
                        SharedString::from(format!("delivery-del-{}", rec.id)),
                        "删除记录", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.delete_delivery(&id) {
                                    Ok(()) => "交付记录已删除".into(),
                                    Err(e) => format!("删除失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))));
        }
        panel = panel
            .child(Input::new(&self.delivery_to))
            .child(Input::new(&self.delivery_note))
            .child(btn(t, "delivery-add",
                "记一笔交付（版本用最近一组定稿，无定稿用最新导出）", true)
                .on_click(cx.listener(|this, _, window, cx| {
                    let to = this.delivery_to.read(cx).value().to_string();
                    let note = this.delivery_note.read(cx).value().to_string();
                    let file = this.project.as_ref().and_then(|p| {
                        let groups = p.version_group_list();
                        groups.iter()
                            .find(|g| !g.final_file.is_empty())
                            .map(|g| g.final_file.clone())
                            .or_else(|| groups.first()
                                .and_then(|g| g.entries.first())
                                .map(|e| e.file.clone()))
                    }).unwrap_or_default();
                    if file.is_empty() {
                        this.status_msg =
                            "还没有导出文件可交付，先编译导出一次".into();
                    } else if let Some(p) = this.project.as_mut() {
                        this.status_msg = match p.add_delivery(&to, &file, &note) {
                            Ok(_) => format!("已记交付：{to} ← {file}"),
                            Err(e) => format!("记交付失败: {e}"),
                        };
                    }
                    this.delivery_to.update(cx, |s, cx| s.set_value("", window, cx));
                    this.delivery_note.update(cx, |s, cx| s.set_value("", window, cx));
                    cx.notify();
                })));
        panel
    }
}
