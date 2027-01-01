//! Dashboard page.

use super::*;

impl NovelStudio {
    pub(crate) fn view_dashboard(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("dashboard")
            .overflow_y_scroll()
            .p(px(space::S5))
            .flex()
            .flex_col()
            .gap(px(space::S4));
        let Some(p) = &self.project else {
            return page.child(self.empty_project(t, cx));
        };
        let stats = p.stats();
        page = page.child(self.hint_banner(t, cx));
        let progress = if p.meta.target_words > 0 {
            (stats.total_words as f64 / p.meta.target_words as f64 * 100.0).min(100.0)
        } else {
            0.0
        };
        // v1.3.0: no desk decoration on Dashboard; first screen is
        // project + progress + continue writing (doc §7).
        page = page
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XL)))
                    .text_color(t.text_primary)
                    .child(p.meta.name.clone()),
            )
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                    .text_color(t.text_secondary)
                    .child(p.meta.description.clone()),
            );
        // stat cards
        let stat = |label: &str, value: String| {
            card(t).flex_1().child(section_title(t, label)).child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::XL)))
                    .text_color(t.text_primary)
                    .child(value),
            )
        };
        let stat_cards = div()
                .flex()
                .gap(px(space::S3))
                .child(stat("总字数 Words", stats.total_words.to_string()))
                .child(stat(
                    "章节 Chapters",
                    format!("{} 章 · {} 场景", stats.chapter_count, stats.scene_count),
                ))
                .child(stat(
                    "人物 / 设定",
                    format!("{} / {}", stats.character_count, stats.world_count),
                ))
                .child(stat("最后编辑", format_time(stats.last_edited)));
        // progress
        page = page.child(
            card(t)
                .child(section_title(t, "Project Progress 写作进度"))
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "{} / {} 字（{:.1}%）",
                            stats.total_words, p.meta.target_words, progress
                        )),
                )
                .child(
                    div().h(px(6.0)).rounded(px(3.0)).bg(t.bg_hover).child(
                        div()
                            .h_full()
                            .w(relative((progress / 100.0) as f32))
                            .rounded(px(3.0))
                            .bg(t.accent),
                    ),
                ),
        );
        // continue writing + quick actions
        let recent_scene = p.all_scenes().into_iter().max_by_key(|s| s.updated_at);
        let mut continue_card = card(t)
            .flex_1()
            .child(section_title(t, "Continue Writing 继续写作"));
        if let Some(sc) = recent_scene {
            let (cid, sid, title) = (sc.chapter_id.clone(), sc.id.clone(), sc.title.clone());
            continue_card = continue_card
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::LG)))
                        .text_color(t.text_primary)
                        .child(sc.title.clone()),
                )
                .child(
                    btn(t, "continue-writing", "继续写作 →", true).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.module = Module::Manuscript;
                            this.open_scene(cid.clone(), sid.clone(), title.clone(), window, cx);
                            cx.notify();
                        },
                    )),
                );
        } else {
            continue_card = continue_card.child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("暂无场景，先新建一个章节。"),
            );
        }
        let quick = card(t)
            .flex_1()
            .child(section_title(t, "Quick Actions 快捷操作"))
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(
                        btn(t, "qa-chapter", "新建章节", false).on_click(cx.listener(
                            |this, _, window, cx| {
                                let created = this
                                    .project
                                    .as_mut()
                                    .and_then(|p| p.add_chapter("未命名章节").ok());
                                if let Some(ch) = created {
                                    let sc = this
                                        .project
                                        .as_mut()
                                        .and_then(|p| p.add_scene(&ch.id, "场景 1").ok());
                                    if let Some(sc) = sc {
                                        this.module = Module::Manuscript;
                                        this.open_scene(ch.id.clone(), sc.id, sc.title, window, cx);
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        btn(t, "qa-character", "新建人物", false).on_click(cx.listener(
                            |this, _, window, cx| {
                                let mut c = Character {
                                    name: "新人物".into(),
                                    ..Default::default()
                                };
                                if let Some(p) = this.project.as_mut() {
                                    let _ = p.save_character(&mut c);
                                }
                                this.module = Module::Characters;
                                let id = c.id.clone();
                                this.open_character(id, window, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(btn(t, "qa-world", "新建设定", false).on_click(cx.listener(
                        |this, _, window, cx| {
                            let mut e = WorldEntry {
                                category: "Geography 地理".into(),
                                title: "新设定".into(),
                                status: "Draft".into(),
                                ..Default::default()
                            };
                            if let Some(p) = this.project.as_mut() {
                                let _ = p.save_world_entry(&mut e);
                            }
                            this.module = Module::World;
                            let id = e.id.clone();
                            this.open_world(id, window, cx);
                            cx.notify();
                        },
                    ))),
            );
        page = page.child(
            div()
                .flex()
                .gap(px(space::S3))
                .child(continue_card)
                .child(quick),
        );
        page = page.child(fold_header(t, cx, "dashboard:project-canvas",
            self.section_open("dashboard:project-canvas"), None));
        if self.section_open("dashboard:project-canvas") {
            page = page.child(self.project_canvas_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:inbox",
            self.section_open("dashboard:inbox"), None));
        if self.section_open("dashboard:inbox") {
            page = page.child(self.inbox_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:export",
            self.section_open("dashboard:export"), None));
        if self.section_open("dashboard:export") {
            page = page.child(self.view_export_panel(t, cx, ""));
        }
        // detailed statistics (v0.4.0) folded by default (v1.3.0)
        page = page.child(fold_header(t, cx, "dashboard:proposals",
            self.section_open("dashboard:proposals"), None));
        if self.section_open("dashboard:proposals") {
            page = page.child(self.proposals_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:versions",
            self.section_open("dashboard:versions"), None));
        if self.section_open("dashboard:versions") {
            page = page.child(self.versions_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:guide",
            self.section_open("dashboard:guide"), None));
        if self.section_open("dashboard:guide") {
            page = page.child(self.guide_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:readable",
            self.section_open("dashboard:readable"), None));
        if self.section_open("dashboard:readable") {
            page = page.child(self.readable_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:stats",
            self.section_open("dashboard:stats"),
            Some(format!("总字数 {} · {} 章 · {} 场景 · 人物/设定 {}/{}",
                stats.total_words, stats.chapter_count, stats.scene_count,
                stats.character_count, stats.world_count))));
        if self.section_open("dashboard:stats") {
            page = page.child(stat_cards);
        }
        if self.section_open("dashboard:stats") {
            let d = p.detailed_stats();
            let max_ch = d.chapter_words.iter().map(|x| x.1).max().unwrap_or(1).max(1);
            let max_day = d.daily_words.iter().map(|x| x.1).max().unwrap_or(1).max(1);
            let bar_row = |label: String, value: usize, max: usize, suffix: &str| {
                div().flex().items_center().gap(px(space::S2))
                    .child(div().w(px(180.0)).text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary).child(label))
                    .child(div().flex_1().h(px(8.0)).rounded(px(4.0)).bg(t.bg_hover)
                        .child(div().h_full()
                            .w(relative((value as f32 / max as f32).clamp(0.0, 1.0)))
                            .rounded(px(4.0)).bg(t.accent)))
                    .child(div().w(px(110.0)).text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_muted)
                        .child(format!("{value} {suffix}")))
            };
            let mut stats_card = card(t)
                .child(section_title(t, "Project Statistics 项目统计"))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted).child(
                    format!("中文 {} 字 · 英文 {} 词（正文实数）", d.zh_words, d.en_words)))
                .child(section_title(t, "各章字数"));
            if d.chapter_words.is_empty() {
                stats_card = stats_card.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted).child("暂无章节。"));
            }
            let cw_page = self.list_pages.get("dash-chapters").copied().unwrap_or(0);
            let (cw_slice, cw_win) = crate::paging::page_slice(&d.chapter_words, cw_page, 15);
            for (i, (title, words, scenes)) in cw_slice.iter().enumerate() {
                stats_card = stats_card.child(bar_row(
                    format!("第{}章 {}（{} 场景）", cw_win.start + i + 1, title, scenes),
                    *words, max_ch, "字"));
            }
            if cw_win.total_pages > 1 {
                stats_card = stats_card.child(pager(t, cx, "dash-chapters", cw_win));
            }
            stats_card = stats_card.child(section_title(t, "每日新增字数（快照推导，近似）"));
            if d.daily_words.is_empty() {
                stats_card = stats_card.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted)
                    .child("尚无足够快照推导每日字数（写作并保存后自动积累，Ctrl+S 可手动快照）。"));
            }
            let dw_page = self.list_pages.get("dash-daily").copied().unwrap_or(0);
            let (dw_slice, dw_win) = crate::paging::page_slice(&d.daily_words, dw_page, 14);
            for (date, words) in dw_slice {
                stats_card = stats_card.child(bar_row(date.clone(), *words, max_day, "字"));
            }
            if dw_win.total_pages > 1 {
                stats_card = stats_card.child(pager(t, cx, "dash-daily", dw_win));
            }
            stats_card = stats_card.child(section_title(t, "人物出场频次 / 场景状态分布"));
            if d.character_appearances.is_empty() {
                stats_card = stats_card.child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_muted).child("暂无人物。"));
            }
            let ca_page = self.list_pages.get("dash-characters").copied().unwrap_or(0);
            let (ca_slice, ca_win) =
                crate::paging::page_slice(&d.character_appearances, ca_page, 15);
            for (name, scene_count, mentions) in ca_slice {
                stats_card = stats_card.child(div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                    .child(format!("{name}：出场 {scene_count} 个场景 · 提及 {mentions} 次")));
            }
            if ca_win.total_pages > 1 {
                stats_card = stats_card.child(pager(t, cx, "dash-characters", ca_win));
            }
            let status_line = d.scene_status.iter()
                .map(|(st, n)| format!("{st} {n}")).collect::<Vec<_>>().join(" · ");
            stats_card = stats_card.child(div()
                .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                .child(format!("场景状态：{}", if status_line.is_empty() { "—".into() } else { status_line })));
            if !d.daily_activity.is_empty() {
                let act_line = d.daily_activity.iter()
                    .map(|(date, n)| format!("{date} {n} 条")).collect::<Vec<_>>().join(" · ");
                stats_card = stats_card.child(div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                    .child(format!("活动日志（按日）：{act_line}")));
            }
            page = page.child(stats_card);
        }
        // recent activity, folded by default (v1.3.0)
        page = page.child(fold_header(t, cx, "dashboard:activity",
            self.section_open("dashboard:activity"), None));
        let mut activity = card(t).child(section_title(t, "Recent Activity 最近活动"));
        for (text, at) in p.recent_activity(8) {
            activity = activity.child(
                div()
                    .flex()
                    .gap(px(space::S3))
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .child(div().text_color(t.text_muted).child(format_time(at)))
                    .child(div().text_color(t.text_secondary).child(text)),
            );
        }
        if self.section_open("dashboard:activity") {
            page = page.child(activity);
        }
        // v0.8.1 R-05/R-23 panels; v1.3.0 remembered folds
        // (show_templates/show_reports kept in sync for the
        // command-palette quick commands).
        page = page.child(fold_header(t, cx, "dashboard:templates",
            self.section_open("dashboard:templates"), None));
        if self.section_open("dashboard:templates") || self.writing.show_templates {
            page = page.child(self.templates_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:journey",
            self.section_open("dashboard:journey"), None));
        if self.section_open("dashboard:journey") {
            page = page.child(self.journey_panel(t, cx));
        }
        page = page.child(fold_header(t, cx, "dashboard:reports",
            self.section_open("dashboard:reports"), None));
        if self.section_open("dashboard:reports") || self.writing.show_reports {
            page = page.child(self.reports_panel(t, cx));
        }
        page = page.child(self.onboarding_panel(t, cx));
        page
    }
}
