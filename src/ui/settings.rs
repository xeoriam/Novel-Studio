//! Settings page, Git / Restic panels, keybindings panel.

use super::*;

impl NovelStudio {
    pub(crate) fn view_settings(&self, t: &Tokens, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div()
            .flex_1()
            .id("settings-page")
            .overflow_y_scroll()
            .p(px(space::S4))
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                div()
                    .text_size(px(crate::theme::scaled_text(text_size::LG)))
                    .text_color(t.text_primary)
                    .child("Studio / Settings 设置"),
            );
        // v2.0.0 appearance: one default + night + high contrast.
        // Modern theme retired; old configs migrate (see v2.rs).
        {
            let mut row = div().flex().flex_wrap().gap(px(space::S2));
            for a in crate::v2::Appearance::ALL {
                row = row.child(
                    btn(t, SharedString::from(format!("appearance-{}", a.id())),
                        a.label(), self.appearance == a)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_appearance(a);
                        this.sync_component_theme(window, cx);
                        cx.notify();
                    })),
                );
            }
            row = row.child(
                btn(t, "density-cycle",
                    format!("密度：{}", self.density.label()), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.density = this.density.next();
                    this.status_msg = format!(
                        "密度：{}（字号与间距联动，手稿正文字号不变）",
                        this.density.label());
                    this.persist_layout();
                    cx.notify();
                })),
            );
            // v3.4.0 texture strength: three direct choices
            // (default standard; high contrast turns texture
            // off at render, choice is kept). Applies to the
            // unified surface system: containers/cards/menus/
            // floating bars/paper edge; body fibre capped.
            for level in crate::v3::TextureLevel::ALL {
                row = row.child(
                    btn(t, SharedString::from(format!("texture-{}", level.id())),
                        format!("纹理·{}", level.label()),
                        self.texture == level)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.texture = level;
                        this.status_msg = format!(
                            "纹理：{}（全界面表面统一，正文区强度有上限，不压阅读；高对比自动关）",
                            level.label());
                        this.persist_layout();
                        cx.notify();
                    })),
                );
            }
            page = page.child(
                card(t).child(section_title(t, "外观 Appearance · 密度 Density · 纹理 Texture"))
                    .child(row)
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                        .text_color(t.text_muted).child(
                        "材质分工：纸=内容，木/现代深色材质=容器（木纹点缀），哑光金属=结构件，墨=文字。默认舒适档字体、标准纹理；旧配置自动迁移、纸/灯/音/字号偏好不丢。")),
            );
        }
        // v3.1.0 editing assists: auto-pair / smart punctuation
        // (layout.json optional fields, default on; IME
        // composition always passes through).
        page = page.child(
            card(t).child(section_title(t, "编辑 Editing · 右键与文字编辑"))
                .child(div().flex().flex_wrap().gap(px(space::S2))
                    .child(btn(t, "auto-pair-toggle",
                        format!("自动配对括号引号：{}", if self.auto_pair { "开" } else { "关" }),
                        self.auto_pair)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.auto_pair = !this.auto_pair;
                        this.status_msg = format!("自动配对：{}",
                            if this.auto_pair { "开" } else { "关" });
                        this.persist_layout();
                        cx.notify();
                    })))
                    .child(btn(t, "smart-punct-toggle",
                        format!("智能标点：{}", if self.smart_punct { "开" } else { "关" }),
                        self.smart_punct)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.smart_punct = !this.smart_punct;
                        this.status_msg = format!("智能标点：{}",
                            if this.smart_punct { "开" } else { "关" });
                        this.persist_layout();
                        cx.notify();
                    }))))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted).child(
                    "正文/场景/人物/设定/情节/素材/时间线/标签/Research/画布均可右键（↑↓+Enter 或点击，Esc 关闭）；选中正文浮现选区浮条（含 AI 润色/扩写/查一致性，场景内就地 Diff 确认）；无选区右键或段落旁入口可 AI 续写本段；上下文自动组装并明示可增删，服从项目 AI 可读范围；Ctrl+F 当前场景查找（全匹配高亮）；选区浮条跟随选区，格式标记弱化、加粗斜体真渲染，Focus 模式非当前段落变暗，拖拽文本有插入线；Alt+点击多光标、Alt+Shift 拖拽列选；选区内拖动移动文字、Ctrl 拖动复制。输入法组词期配对/智能标点自动让路。")),
        );
        // v1.1.0 Studio parameter panel (Nocturne Desk)
        page = page.child(self.studio_panel(t, cx));
        page = page.child(fold_header(t, cx, "settings:safety",
            self.section_open("settings:safety"), None));
        if self.section_open("settings:safety") {
        // v0.6.0: version + data safety (trash / backup / integrity)
        {
            let mut safety = card(t)
                .child(section_title(t, &format!("数据安全 Data Safety · Novel Studio {}", doctor::VERSION)))
                .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary).child(
                    "防抖自动保存（800ms）+ 原子写盘；删除进回收站可恢复；启动时数据库完整性检查 + 每日自动备份（项目 backups/，保留 7 份）。命令行自检：novel-studio --doctor",
                ));
            if let Some(p) = &self.project {
                safety = safety.child(
                    div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(p.integrity_note.clone()),
                );
                let trash = p.trash_items();
                if trash.is_empty() {
                    safety = safety.child(
                        div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_muted)
                            .child("回收站为空。"),
                    );
                }
                let trash_page = self.list_pages.get("trash").copied().unwrap_or(0);
                let (trash_slice, trash_win) =
                    crate::paging::page_slice(&trash, trash_page, 20);
                for item in trash_slice {
                    let restore_id = item.id.clone();
                    let purge_id = item.id.clone();
                    safety = safety.child(
                        div().flex().items_center().gap(px(space::S3))
                            .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM)))
                                .text_color(t.text_secondary)
                                .child(format!("{} · {} · {}", item.kind, item.title, format_time(item.deleted_at))))
                            .child(btn(t, SharedString::from(format!("trash-restore-{restore_id}")), "恢复", false)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let result = this.project.as_mut().map(|p| p.trash_restore(&restore_id));
                                    this.status_msg = match result {
                                        Some(Ok(_)) => "已从回收站恢复".into(),
                                        Some(Err(e)) => format!("恢复失败: {e}"),
                                        None => "无项目".into(),
                                    };
                                    this.last_deleted = None;
                                    this.select_first_scene(window, cx);
                                    cx.notify();
                                })))
                            .child(btn(t, SharedString::from(format!("trash-purge-{purge_id}")), "彻底删除", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(p) = this.project.as_mut() {
                                        this.status_msg = match p.trash_purge(&purge_id) {
                                            Ok(()) => "已彻底删除（不可恢复）".into(),
                                            Err(e) => format!("彻底删除失败: {e}"),
                                        };
                                    }
                                    cx.notify();
                                }))),
                    );
                }
                if trash_win.total_pages > 1 {
                    safety = safety.child(pager(t, cx, "trash", trash_win));
                }
            }
            safety = safety
                .child(div().flex().gap(px(space::S2))
                    .child(btn(t, "export-backup", "导出项目完整备份包", true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.flush_pending();
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.export_backup_package() {
                                    Ok(path) => format!("备份包已导出: {}", path.display()),
                                    Err(e) => format!("备份包导出失败: {e}"),
                                };
                            }
                            cx.notify();
                        })))
                    .child(btn(t, "db-backup-now", "立即备份数据库", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = this.project.as_mut() {
                                this.status_msg = match p.auto_backup_db() {
                                    Ok(Some(path)) => format!("数据库已备份: {}", path.display()),
                                    Ok(None) => "今日已备份过（每日一份，保留 7 份）".into(),
                                    Err(e) => format!("数据库备份失败: {e}"),
                                };
                            }
                            cx.notify();
                        }))),
                )
                .child(field_label(t, "从备份包恢复为新项目（不覆盖现有项目，恢复前校验校验和）"))
                .child(Input::new(&self.backup_path))
                .child(btn(t, "restore-backup", "恢复备份包", false)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let path = this.backup_path.read(cx).value().to_string();
                        if path.trim().is_empty() {
                            this.status_msg = "请先填写备份包路径".into();
                        } else {
                            match store::restore_backup_package(
                                &this.root,
                                std::path::Path::new(path.trim()),
                            ) {
                                Ok(info) => {
                                    this.refresh_projects();
                                    let dir = info.dir.clone();
                                    this.switch_project(dir, window, cx);
                                    this.status_msg = format!("备份包已恢复为新项目《{}》", info.meta.name);
                                }
                                Err(e) => this.status_msg = format!("备份包恢复失败: {e}"),
                            }
                        }
                        cx.notify();
                    })));
            page = page.child(safety);
            page = page.child(self.data_safety_panel(t, cx));
        }
        }
        page = page.child(fold_header(t, cx, "settings:workspace",
            self.section_open("settings:workspace"), None));
        if self.section_open("settings:workspace") {
        // workspace presets
        page = page.child(
            card(t).child(section_title(t, "工作区预设 Workspace Preset（布局自动保存，重启恢复）"))
                .child(div().flex().gap(px(space::S2))
                    .child(btn(t, "preset-writing", "Writing 写作", self.preset == "writing")
                        .on_click(cx.listener(|this, _, _, cx| { this.apply_preset("writing"); cx.notify(); })))
                    .child(btn(t, "preset-planning", "Planning 规划", self.preset == "planning")
                        .on_click(cx.listener(|this, _, _, cx| { this.apply_preset("planning"); cx.notify(); })))
                    .child(btn(t, "preset-research", "Research 研究", self.preset == "research")
                        .on_click(cx.listener(|this, _, _, cx| { this.apply_preset("research"); cx.notify(); })))
                    .child(btn(t, "focus-from-settings", format!("专注模式 {}", self.binding_for("focus")), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.focus_mode = true; this.module = Module::Manuscript; cx.notify();
                        }))),
                )
                .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                    .child("Writing：正文+目录，隐藏 Inspector；Planning：情节看板+双面板；Research：知识库+双面板。面板显隐/宽度/主题存入数据根目录 layout.json。")),
        );
        }
        page = page.child(fold_header(t, cx, "settings:project",
            self.section_open("settings:project"), None));
        if self.section_open("settings:project") {
        // current project meta
        if let Some(p) = &self.project {
            page = page.child(
                card(t)
                    .child(section_title(t, "当前项目"))
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::BASE)))
                            .text_color(t.text_primary)
                            .child(format!(
                                "{} · {} · 目标 {} 字",
                                p.meta.name, p.meta.language, p.meta.target_words
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(crate::theme::scaled_text(text_size::SM)))
                            .text_color(t.text_muted)
                            .font_family(font::MONO)
                            .child(p.dir.display().to_string()),
                    )
                    .child(field_label(t, "项目名称 / 简介 / 目标字数"))
                    .child(Input::new(&self.meta_name))
                    .child(Input::new(&self.meta_desc))
                    .child(Input::new(&self.meta_target))
                    .child(
                        btn(t, "save-meta", "保存项目信息", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                let name = this.meta_name.read(cx).value().to_string();
                                let desc = this.meta_desc.read(cx).value().to_string();
                                let target = this
                                    .meta_target
                                    .read(cx)
                                    .value()
                                    .parse::<i64>()
                                    .unwrap_or(0);
                                if let Some(p) = this.project.as_mut() {
                                    if !name.trim().is_empty() {
                                        p.meta.name = name.trim().to_string();
                                    }
                                    p.meta.description = desc;
                                    p.meta.target_words = target;
                                    let _ = p.save_meta();
                                    this.status_msg = "项目信息已保存".into();
                                }
                                this.refresh_projects();
                                cx.notify();
                            },
                        )),
                    )
                    .child(self.view_export_panel(t, cx, "settings-"))
                    .child(field_label(t, "导入文档（.docx/.odt/.epub/.html/.fountain/.rtf/.md）：先预览章/场景/字数，标题拆章节，导入后生成迁移报告，失败原项目不变"))
                    .child(Input::new(&self.import_path))
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S2))
                            .child(btn(t, "import-md", "导入为新章节", true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.do_import_as_chapters(window, cx);
                                    cx.notify();
                                }),
                            ))
                            .child(btn(t, "import-as-project", "导入为新项目", false).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.do_import_as_project(window, cx);
                                    cx.notify();
                                }),
                            )),
                    )
            );
        }
        // new project
        page = page.child(
            card(t)
                .child(section_title(t, "新建项目"))
                .child(field_label(t, "项目名称"))
                .child(Input::new(&self.proj_name))
                .child(field_label(t, "简介"))
                .child(Input::new(&self.proj_desc))
                .child(field_label(t, "目标字数"))
                .child(Input::new(&self.proj_target))
                .child(
                    btn(t, "create-project", "创建并打开", true).on_click(cx.listener(
                        |this, _, window, cx| {
                            let name = this.proj_name.read(cx).value().to_string();
                            if name.trim().is_empty() {
                                this.status_msg = "请填写项目名称".into();
                                cx.notify();
                                return;
                            }
                            let desc = this.proj_desc.read(cx).value().to_string();
                            let target = this
                                .proj_target
                                .read(cx)
                                .value()
                                .parse::<i64>()
                                .unwrap_or(0);
                            match Project::create(&this.root, name.trim(), &desc, "中文", target)
                            {
                                Ok(mut p) => {
                                    if let Ok(ch) = p.add_chapter("第一章") {
                                        let _ = p.add_scene(&ch.id, "场景 1");
                                    }
                                    let dir = p.dir.clone();
                                    this.refresh_projects();
                                    this.switch_project(dir, window, cx);
                                    this.module = Module::Dashboard;
                                    this.status_msg = "项目已创建".into();
                                }
                                Err(e) => this.status_msg = format!("创建失败: {e}"),
                            }
                            cx.notify();
                        },
                    )),
                ),
        );
        }
        for key in ["settings:prompts", "settings:git", "settings:restic",
                    "settings:check-rules", "settings:check-feedback",
                    "settings:keybindings", "settings:tools-help"] {
            page = page.child(fold_header(t, cx, key, self.section_open(key), None));
            if self.section_open(key) {
                page = page.child(match key {
                    "settings:prompts" => self.prompt_versions_panel(t, cx),
                    "settings:git" => self.git_panel(t, cx),
                    "settings:restic" => self.restic_panel(t, cx),
                    "settings:check-rules" => self.check_rules_panel(t, cx),
                    "settings:check-feedback" => self.check_feedback_panel(t, cx),
                    "settings:keybindings" => self.keybindings_panel(t, cx),
                    _ => self.tools_help_panel(t, cx),
                });
            }
        }
        if !self.tool_status.is_empty() {
            page = page.child(
                div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                    .child(self.tool_status.clone()),
            );
        }
        page = page.child(fold_header(t, cx, "settings:privacy",
            self.section_open("settings:privacy"), None));
        if self.section_open("settings:privacy") {
            page = page.child(
            card(t)
                .child(section_title(t, "数据与隐私"))
                .child(
                    div()
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(t.text_secondary)
                        .child(format!(
                            "数据根目录: {}（可用环境变量 NOVEL_STUDIO_HOME 修改）。正文为 Markdown 文件，结构化数据为 SQLite，全部本地保存，不联网、不注册、无遥测。AI 未经确认不得覆盖原稿。",
                            self.root.display()
                        )),
                )
                .child(section_title(t, "MCP 本机连接（外部智能体 · 默认关）"))
                .child(div()
                    .text_size(px(crate::theme::scaled_text(text_size::SM)))
                    .text_color(t.text_secondary)
                    .child(format!(
                        "当前：{} · 级别：{}。开启后外部智能体以子进程方式本机连接（stdio，不开网络端口、无遥测）；只读级只能读项目，提议级只能生成提议、你在书桌页「外部提议」确认才落稿且可撤销。每次调用记入数据目录 mcp-operations.jsonl（不记正文）。",
                        if self.mcp_enabled { "已开启" } else { "已关闭" },
                        self.mcp_level.label())))
                .child(div().flex().gap(px(space::S2)).flex_wrap()
                    .child(btn(t, "mcp-toggle",
                        if self.mcp_enabled { "关闭 MCP" } else { "开启 MCP" },
                        self.mcp_enabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mcp_enabled = !this.mcp_enabled;
                            this.status_msg = if this.mcp_enabled {
                                format!("MCP 已开启（{}），外部客户端配置见下方命令",
                                    this.mcp_level.label())
                            } else {
                                "MCP 已关闭，外部智能体无法连接".into()
                            };
                            this.persist_layout();
                            cx.notify();
                        })))
                    .child(btn(t, "mcp-level-read", "级别：只读",
                        self.mcp_level == crate::mcp::McpLevel::Read)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mcp_level = crate::mcp::McpLevel::Read;
                            this.status_msg = "MCP 级别：只读".into();
                            this.persist_layout();
                            cx.notify();
                        })))
                    .child(btn(t, "mcp-level-propose", "级别：只读+提议写入",
                        self.mcp_level == crate::mcp::McpLevel::Propose)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mcp_level = crate::mcp::McpLevel::Propose;
                            this.status_msg =
                                "MCP 级别：只读+提议写入（提议确认才落稿）".into();
                            this.persist_layout();
                            cx.notify();
                        }))))
                .child(div()
                    .text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_muted)
                    .child(format!(
                        "客户端配置示例：command=novel-studio，args=[\"--mcp\", \"--project\", \"{}\"]（省略 --project 则用最近项目）",
                        self.project.as_ref()
                            .map(|p| p.dir.display().to_string())
                            .unwrap_or_else(|| "<项目目录>".into())))),
            );
        }
        page
    }

    /// Git integration panel (v0.5.0): real system git CLI.
    pub(crate) fn git_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let status = &self.git_tool;
        let is_repo = self.project.as_ref().map(|p| tools::git_is_repo(&p.dir)).unwrap_or(false);
        let mut panel = card(t)
            .child(div().flex().items_center().gap(px(space::S2))
                .child(lucide(include_bytes!("../../assets/icons/git-commit-horizontal.svg"),
                    t.accent, 15.0))
                .child(section_title(t, "Git 版本控制（系统 git CLI）")))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if status.available { t.green } else { t.red })
                .child(if status.available {
                    format!("{} · 项目{}", status.version,
                        if is_repo { "已是 Git 仓库" } else { "尚未初始化仓库" })
                } else {
                    "系统未安装 git：Ubuntu 运行 sudo apt install git 后可用".into()
                }));
        panel = panel.child(
            div().flex().gap(px(space::S2)).items_center()
                .child(btn(t, "git-init", "初始化仓库", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(p) = &this.project {
                            this.tool_status = match tools::git_init(&p.dir) {
                                Ok(m) => m,
                                Err(e) => format!("{e}"),
                            };
                            this.refresh_git_log();
                        }
                        cx.notify();
                    })))
                .child(div().flex_1().child(Input::new(&self.git_message)))
                .child(btn(t, "git-commit", "提交快照", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        let msg = this.git_message.read(cx).value().to_string();
                        if let Some(p) = &this.project {
                            this.tool_status = match tools::git_commit(&p.dir, &msg) {
                                Ok(m) => m,
                                Err(e) => format!("{e}"),
                            };
                            this.refresh_git_log();
                        }
                        cx.notify();
                    })))
                .child(btn(t, "git-refresh", "刷新历史", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.refresh_git_log();
                        this.tool_status = format!("共 {} 条提交记录", this.git_log.len());
                        cx.notify();
                    }))),
        );
        for commit in &self.git_log {
            let (hash, hash2) = (commit.hash.clone(), commit.hash.clone());
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().w(px(76.0)).font_family(font::MONO)
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.accent)
                        .child(commit.hash.clone()))
                    .child(div().w(px(118.0)).text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                        .child(commit.date.clone()))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                        .child(commit.subject.clone()))
                    .child(btn(t, SharedString::from(format!("git-files-{hash}")), "变更文件", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(p) = &this.project {
                                let mut files = vec![format!("@commit:{hash}")];
                                files.extend(tools::git_commit_files(&p.dir, &hash)
                                    .unwrap_or_default());
                                this.git_files = files;
                                this.tool_status = format!(
                                    "提交 {hash} 变更 {} 个文件（点文件名查看该版本内容）",
                                    this.git_files.len());
                            }
                            cx.notify();
                        })))
                    .child(btn(t, SharedString::from(format!("git-restore-{hash2}")), "恢复到此版本", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.confirm_git_restore = Some(hash2.clone());
                            cx.notify();
                        }))),
            );
        }
        if !self.git_files.is_empty() {
            let mut files = div().flex().flex_col().gap(px(space::S1))
                .child(field_label(t, "变更文件（点击查看该提交中的内容）"));
            for f in self.git_files.iter().filter(|f| !f.starts_with("@commit:")) {
                let file = f.clone();
                files = files.child(
                    div().id(SharedString::from(format!("git-file-{f}")))
                        .px(px(space::S2)).py(px(space::S1))
                        .rounded(px(radius::SM)).cursor_pointer()
                        .hover(|s| s.bg(t.bg_hover))
                        .font_family(font::MONO)
                        .text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            // hash of the commit whose files are listed is
                            // kept at the head of git_files via marker row
                            let hash = this.git_files.first()
                                .and_then(|m| m.strip_prefix("@commit:"))
                                .unwrap_or("HEAD").to_string();
                            if let Some(p) = &this.project {
                                match tools::git_file_at(&p.dir, &hash, &file) {
                                    Ok(content) => {
                                        this.git_file_view = Some((
                                            format!("{file} @ {hash}"),
                                            content.chars().take(4000).collect()));
                                    }
                                    Err(e) => this.tool_status = format!("读取失败: {e}"),
                                }
                            }
                            cx.notify();
                        }))
                        .child(f.clone()),
                );
            }
            panel = panel.child(files);
        }
        if let Some((title, content)) = &self.git_file_view {
            panel = panel.child(
                card(t).child(section_title(t, &format!("文件版本预览：{title}")))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child(content.clone())),
            );
        }
        if let Some(hash) = &self.confirm_git_restore {
            let hash = hash.clone();
            panel = panel.child(
                card(t).border_color(t.amber)
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::BASE))).text_color(t.text_primary)
                        .child(format!("确认恢复到提交 {hash}？")))
                    .child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_secondary)
                        .child("恢复前会自动提交当前状态为安全快照；恢复本身不会自动提交，你可以再提交为新版本或撤销。"))
                    .child(div().flex().gap(px(space::S2))
                        .child(btn(t, "git-restore-confirm", "确认恢复", true)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(p) = &this.project {
                                    let dir = p.dir.clone();
                                    // safety snapshot first
                                    let _ = tools::git_commit(&dir, "恢复前自动快照");
                                    this.tool_status = match tools::git_restore(&dir, &hash) {
                                        Ok(m) => m,
                                        Err(e) => format!("恢复失败: {e}"),
                                    };
                                    this.refresh_git_log();
                                    // Reopen to reflect restored files. Drop
                                    // the current Project first so its
                                    // project lock (v0.7.1) is released.
                                    drop(this.project.take());
                                    match Project::open(&dir) {
                                        Ok(fresh) => {
                                            this.project = Some(fresh);
                                            this.select_first_scene(window, cx);
                                        }
                                        Err(e) => {
                                            this.tool_status =
                                                format!("恢复后重开项目失败: {e}");
                                        }
                                    }
                                }
                                this.confirm_git_restore = None;
                                cx.notify();
                            })))
                        .child(btn(t, "git-restore-cancel", "取消", false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_git_restore = None;
                                cx.notify();
                            })))),
            );
        }
        panel
    }

    /// Restic encrypted backup panel (v0.5.0): real system restic CLI,
    /// password only via file/env, restore into an isolated directory.
    pub(crate) fn restic_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let status = &self.restic_tool;
        card(t)
            .child(div().flex().items_center().gap(px(space::S2))
                .child(lucide(include_bytes!("../../assets/icons/database-backup.svg"),
                    t.accent, 15.0))
                .child(section_title(t, "Restic 加密备份（系统 restic CLI）")))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::SM)))
                .text_color(if status.available { t.green } else { t.red })
                .child(if status.available {
                    status.version.clone()
                } else {
                    "系统未安装 restic：Ubuntu 运行 sudo apt install restic 后可用（本机未实测备份，命令构造有单元测试）".into()
                }))
            .child(div().text_size(px(crate::theme::scaled_text(text_size::XS))).text_color(t.text_muted)
                .child("密码只来自密码文件或环境变量 RESTIC_PASSWORD，绝不写入项目文件/日志。恢复先到隔离目录，不直接覆盖当前项目。"))
            .child(field_label(t, "仓库路径 Repository"))
            .child(Input::new(&self.restic_repo_input))
            .child(field_label(t, "密码文件路径（留空用环境变量）"))
            .child(Input::new(&self.restic_pwfile_input))
            .child(div().flex().gap(px(space::S2)).flex_wrap()
                .child(btn(t, "restic-save", "保存配置", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.restic_repo = this.restic_repo_input.read(cx).value().trim().to_string();
                        this.restic_pwfile = this.restic_pwfile_input.read(cx).value().trim().to_string();
                        this.persist_layout();
                        this.tool_status = "Restic 配置已保存（不含密码）".into();
                        cx.notify();
                    })))
                .child(btn(t, "restic-init", "初始化仓库", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.restic_repo = this.restic_repo_input.read(cx).value().trim().to_string();
                        this.restic_pwfile = this.restic_pwfile_input.read(cx).value().trim().to_string();
                        this.persist_layout();
                        let cfg = this.restic_config();
                        this.tool_status = match tools::restic_init(&cfg) {
                            Ok(m) => m,
                            Err(e) => format!("{e}"),
                        };
                        cx.notify();
                    })))
                .child(btn(t, "restic-backup", "立即备份项目", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        let cfg = this.restic_config();
                        if let Some(p) = &this.project {
                            this.tool_status = match tools::restic_backup(&cfg, &p.dir) {
                                Ok(m) => m,
                                Err(e) => format!("{e}"),
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "restic-snapshots", "列出快照", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        let cfg = this.restic_config();
                        match tools::restic_snapshots(&cfg) {
                            Ok(list) => {
                                this.tool_status = format!("共 {} 个快照", list.len());
                                this.restic_snapshots = list;
                            }
                            Err(e) => this.tool_status = format!("{e}"),
                        }
                        cx.notify();
                    })))
                .child(btn(t, "restic-restore", "恢复最新到隔离目录", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        let cfg = this.restic_config();
                        let target = this.root.join("Restored")
                            .join(format!("restore-{}", std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs()).unwrap_or(0)));
                        this.tool_status = match tools::restic_restore(&cfg, "latest", &target) {
                            Ok(path) => format!(
                                "已恢复到隔离目录 {}（确认无误后手动替换项目，未覆盖当前项目）",
                                path.display()),
                            Err(e) => format!("{e}"),
                        };
                        cx.notify();
                    }))))
            .children(self.restic_snapshots.iter().map(|line| {
                div().font_family(font::MONO).text_size(px(crate::theme::scaled_text(text_size::XS)))
                    .text_color(t.text_secondary).child(line.clone())
            }))
    }

    /// Keybinding configuration panel (v0.5.0).
    pub(crate) fn keybindings_panel(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let rows = effective_keybindings(&self.keybindings);
        let conflicts = keybinding_conflicts(&rows);
        let mut panel = card(t)
            .child(section_title(t, "快捷键 Keybindings（存 layout.json，冲突会提示）"));
        for (cmd, label, binding) in &rows {
            let cmd2 = cmd.clone();
            let selected = self.kb_command == *cmd;
            panel = panel.child(
                div().flex().items_center().gap(px(space::S2))
                    .child(div().flex_1().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.text_primary)
                        .child(label.clone()))
                    .child(div().w(px(150.0)).font_family(font::MONO)
                        .text_size(px(crate::theme::scaled_text(text_size::SM)))
                        .text_color(if selected { t.accent } else { t.text_secondary })
                        .child(binding.clone()))
                    .child(btn(t, SharedString::from(format!("kb-select-{cmd}")),
                        if selected { "正在编辑" } else { "修改" }, selected)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.kb_command = cmd2.clone();
                            let cur = this.binding_for(&cmd2);
                            this.kb_value.update(cx, |s, cx| s.set_value(cur, window, cx));
                            cx.notify();
                        }))),
            );
        }
        for c in &conflicts {
            panel = panel.child(div().text_size(px(crate::theme::scaled_text(text_size::SM))).text_color(t.red)
                .child(format!("⚠ 快捷键冲突：{c}")));
        }
        panel.child(
            div().flex().gap(px(space::S2)).items_center()
                .child(div().flex_1().child(Input::new(&self.kb_value)))
                .child(btn(t, "kb-apply", "应用到选中命令", true).on_click(cx.listener(
                    |this, _, _, cx| {
                        let value = normalize_binding(&this.kb_value.read(cx).value());
                        if value.is_empty() {
                            this.tool_status = "快捷键格式无效，如 ctrl+shift+p".into();
                        } else {
                            this.keybindings.insert(this.kb_command.clone(), value.clone());
                            this.persist_layout();
                            let conflicts = keybinding_conflicts(
                                &effective_keybindings(&this.keybindings));
                            this.tool_status = if conflicts.is_empty() {
                                format!("快捷键已更新：{} = {value}", this.kb_command)
                            } else {
                                format!("已保存，但存在冲突：{}", conflicts.join("；"))
                            };
                        }
                        cx.notify();
                    })))
                .child(btn(t, "kb-reset", "恢复默认", false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.keybindings.clear();
                        this.persist_layout();
                        this.tool_status = "快捷键已恢复默认".into();
                        cx.notify();
                    }))),
        )
    }
}
