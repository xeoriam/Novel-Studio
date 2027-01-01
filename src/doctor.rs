//! `novel-studio --doctor` self-check (v0.6.0). Runs without a GUI:
//! verifies the display session, input method, CJK fonts, data
//! directory, SQLite integrity of every project, optional external
//! tools, and bundled icon resources. Exit code is non-zero only for
//! severe problems (unwritable data dir, corrupt database) so it can
//! be used in scripts/CI.

use crate::store::{atomic_write, check_db_file, data_root, list_projects};
use crate::tools;
use std::path::PathBuf;
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file())
        })
        .unwrap_or(false)
}

fn process_running(name: &str) -> bool {
    Command::new("pgrep")
        .args(["-x", name])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn cjk_fonts() -> Vec<String> {
    if let Ok(out) = Command::new("fc-list").args([":lang=zh", "family"]).output() {
        if out.status.success() {
            let mut fams: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.split(',').next().unwrap_or("").trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            fams.sort();
            fams.dedup();
            return fams;
        }
    }
    // Fallback: look for common CJK font files on disk.
    let mut found = Vec::new();
    for dir in ["/usr/share/fonts", "/usr/local/share/fonts"] {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>, depth: usize) {
            if depth > 4 {
                return;
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, found, depth + 1);
                    } else {
                        let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                        if name.contains("noto") && (name.contains("cjk") || name.contains("sc")) {
                            found.push(p.display().to_string());
                        }
                    }
                }
            }
        }
        walk(std::path::Path::new(dir), &mut found, 0);
    }
    found
}

fn icon_count() -> (usize, String) {
    // Installed layout first, then source-tree layout, then embedded.
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/novel-studio/icons"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets/icons"));
            candidates.push(dir.join("../assets/icons"));
        }
    }
    candidates.push(PathBuf::from("assets/icons"));
    for dir in candidates {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let n = entries
                .flatten()
                .filter(|e| e.path().extension().map(|x| x == "svg").unwrap_or(false))
                .count();
            if n > 0 {
                return (n, dir.display().to_string());
            }
        }
    }
    (0, "未找到图标目录（图标已内嵌二进制，界面不受影响）".into())
}

/// Run all checks, print a report, return the process exit code.
pub fn run_doctor() -> i32 {
    let mut severe = 0;
    let mut warnings = 0;
    let mut line = |mark: &str, text: String| println!("[{mark}] {text}");

    println!("Novel Studio {VERSION} — doctor 自检");
    println!("====================================");

    // Display session
    let wayland = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let display = std::env::var("DISPLAY").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "?".into());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "?".into());
    if !wayland.is_empty() {
        line("好", format!("Wayland 会话: WAYLAND_DISPLAY={wayland} desktop={desktop}"));
    } else if !display.is_empty() {
        line("好", format!("X11 会话: DISPLAY={display} desktop={desktop}（Wayland 后端已编入，X11 兜底可用）"));
    } else {
        warnings += 1;
        line("警告", format!("未检测到图形会话 (session={session})：GUI 需要 Wayland 或 X11；--doctor 本身不需要"));
    }
    if on_path("niri") {
        line("好", "niri 已安装".into());
    }

    // Input method
    if on_path("fcitx5") {
        if process_running("fcitx5") {
            line("好", "fcitx5 已安装且运行中（中文输入）".into());
        } else {
            warnings += 1;
            line("警告", "fcitx5 已安装但未运行：请在桌面会话中启动它以使用中文输入".into());
        }
    } else {
        warnings += 1;
        line("警告", "未检测到 fcitx5：中文输入可能不可用（Ubuntu: sudo apt install fcitx5 fcitx5-chinese-addons）".into());
    }

    // Fonts
    let fonts = cjk_fonts();
    if fonts.is_empty() {
        warnings += 1;
        line("警告", "未检测到中文字体（Ubuntu: sudo apt install fonts-noto-cjk）".into());
    } else {
        line("好", format!("中文字体: {}", fonts.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
    }

    // Data directory
    let root = data_root();
    match std::fs::create_dir_all(root.join("Projects"))
        .map_err(anyhow::Error::from)
        .and_then(|_| atomic_write(&root.join(".doctor-write-test"), b"ok"))
    {
        Ok(()) => {
            let _ = std::fs::remove_file(root.join(".doctor-write-test"));
            line("好", format!("数据目录可写: {}", root.display()));
        }
        Err(e) => {
            severe += 1;
            line("严重", format!("数据目录不可写: {} ({e})", root.display()));
        }
    }

    // Project databases
    let projects = list_projects(&root);
    if projects.is_empty() {
        line("好", "尚无项目（首次启动 GUI 会创建示例项目）".into());
    }
    for info in &projects {
        let db = info.dir.join("project.db");
        if !db.exists() {
            warnings += 1;
            line("警告", format!("项目《{}》缺少 project.db（打开时会自动重建空库）", info.meta.name));
            continue;
        }
        match check_db_file(&db) {
            Ok(msg) if msg == "ok" => {
                line("好", format!("项目《{}》数据库完整性 ok", info.meta.name))
            }
            Ok(msg) => {
                severe += 1;
                line("严重", format!(
                    "项目《{}》数据库完整性检查未通过: {msg}。请从 {}/backups/ 恢复 project.db",
                    info.meta.name,
                    info.dir.display()
                ));
            }
            Err(e) => {
                severe += 1;
                line("严重", format!("项目《{}》数据库无法检查: {e}", info.meta.name));
            }
        }
    }

    // Optional tools
    for (tool, hint) in [
        ("git", "版本控制（sudo apt install git）"),
        ("restic", "加密备份（sudo apt install restic）"),
        ("ollama", "本地 AI / 向量 RAG（https://ollama.com）"),
    ] {
        let st = tools::detect(tool);
        if st.available {
            line("好", format!("{tool}: {}", st.version));
        } else {
            warnings += 1;
            line("警告", format!("{tool} 未安装：{hint}（不影响写作）"));
        }
    }
    if tools::detect("ollama").available {
        let has_bge = Command::new("ollama")
            .arg("list")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("bge-m3"))
            .unwrap_or(false);
        if has_bge {
            line("好", "bge-m3 模型已拉取（向量 RAG 可用）".into());
        } else {
            warnings += 1;
            line("警告", "bge-m3 未拉取：ollama pull bge-m3（向量 RAG 需要）".into());
        }
    }

    // Icons
    let (n, where_) = icon_count();
    if n > 0 {
        line("好", format!("Lucide 图标资源: {n} 个 SVG（{where_}）"));
    } else {
        line("警告", format!("图标资源: {where_}"));
        warnings += 1;
    }

    // v1.0: schema + accessibility summary (graphical entry is
    // Professional 页「更新与分发/无障碍」; this is the CLI twin).
    line("好", format!(
        "数据 schema v{}（最小兼容 v{}；更新版本写入的库在本版只读打开）",
        crate::store::structure::SCHEMA_VERSION,
        crate::store::structure::MIN_COMPATIBLE_SCHEMA));
    let audit: Vec<_> = crate::theme::audit_pairs().iter()
        .flat_map(|(name, pairs)| crate::a11y::audit_palette(name, pairs))
        .collect();
    let failed = audit.iter().filter(|e| !e.pass_aa).count();
    if failed == 0 {
        line("好", format!("对比度审计: {} 对主要文本全部 ≥4.5:1（--contrast-audit 看明细）", audit.len()));
    } else {
        warnings += 1;
        line("警告", format!("对比度审计: {failed} 对未达 4.5:1（--contrast-audit 看明细）"));
    }
    line("好", format!(
        "v4.4.0 清仓收口: 遗留降级清仓登记+验收卡、lint棘轮门禁、epubcheck进CI、AppImage真产出；v4.3.0 引导与可读: 人物访谈/雪花向导草稿确认落档、纯文本可读说明与元数据导出、外部改动检测认领、圆盘菜单评估不落地；v4.2.0 开放与交付: MCP 本机连接默认关（stdio 无端口、只读/提议分级、提议确认才落稿可撤销）、版本组标定稿+交付记录、编译真后台可取消；v4.1.0 项目画布与案头: 全项目画布六类同图拖拽平移缩放、案头收件先收再归位、空格预览；v4.0.0 编辑器内核: 探针裁决不换 Editor 不自绘，Textarea 同引擎接通几何与装饰 API——选区浮条跟随选区（英文正文亦有）、Ctrl+F 全匹配高亮、格式标记弱化+加粗斜体真渲染、Focus 当前段落聚焦变暗、拖拽插入线、逐字墨效装饰近似；v3.4 纹理、v3.3 结构 AI、v3.2 写作 AI、v3.1 右键编辑、舒适档字体保留；音效真实录音 {} 组已接入（CC BY 4.0 Erika 5），{} 组未接入事件静音不合成",
        crate::nocturne::SOUND_REGISTRY.iter().filter(|s| s.bundled).count(),
        crate::nocturne::SOUND_REGISTRY.iter().filter(|s| !s.bundled).count()));
    line("好", crate::closeout::summary_line());
    line("好", "更新检查: 打开时自动提醒（默认开，可关；只提醒不自动安装，失败静默）+ 手动 --check-update <清单.json>".into());

    println!("====================================");
    if severe > 0 {
        println!("结果: {severe} 项严重问题、{warnings} 项警告。请先处理严重项。");
        1
    } else if warnings > 0 {
        println!("结果: 无严重问题，{warnings} 项警告（多为可选功能未就绪，不影响写作）。");
        0
    } else {
        println!("结果: 全部正常。");
        0
    }
}

pub fn print_help() {
    println!(
        "Novel Studio {VERSION} — Local-first AI Novel Creation Workspace\n\
         \n\
         用法:\n\
         \x20 novel-studio            启动图形界面（Wayland/Niri 优先，X11 兜底）\n\
         \x20 novel-studio --doctor   环境自检（不启动 GUI）\n\
         \x20 novel-studio --contrast-audit  WCAG 对比度审计明细\n\
         \x20 novel-studio --check-update <清单.json>  手动检查本地更新清单\n\
         \x20 novel-studio --closeout-report  遗留降级清仓登记表\n         \x20 novel-studio --export-sample-epub <输出.epub>  样例 EPUB（epubcheck 用）\n         \x20 novel-studio --mcp [--project <目录>]  MCP 本机连接（stdio，默认关，设置里开启）\n\
         \x20 novel-studio --version  显示版本号\n\
         \x20 novel-studio --help     显示本帮助\n\
         \n\
         环境变量:\n\
         \x20 NOVEL_STUDIO_HOME       数据目录（默认 ~/NovelStudio）"
    );
}

/// `--contrast-audit`: print the full WCAG audit table.
pub fn run_contrast_audit() -> i32 {
    let entries: Vec<_> = crate::theme::audit_pairs().iter()
        .flat_map(|(name, pairs)| crate::a11y::audit_palette(name, pairs))
        .collect();
    print!("{}", crate::a11y::render_contrast_audit(&entries));
    if entries.iter().all(|e| e.pass_aa) { 0 } else { 1 }
}

/// `--check-update <manifest.json>`: manual update check. Reads a
/// manifest file the user fetched themselves; never networks.
pub fn run_check_update(path: &str) -> i32 {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("读取更新清单失败: {path} ({e})");
            return 2;
        }
    };
    match crate::store::check_update_manifest(VERSION, &text) {
        Ok(check) => {
            println!("{}", check.guidance);
            if !check.notes.is_empty() {
                println!("变更说明: {}", check.notes);
            }
            if !check.url.is_empty() {
                println!("下载地址: {}", check.url);
            }
            0
        }
        Err(e) => {
            eprintln!("更新清单无效: {e}");
            2
        }
    }
}
