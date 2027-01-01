//! v1.3.0 presentation convergence (stage 4, doc
//! `docs/v1.2.0-呈现规划与反馈.md` §7 page map + §8 stage 4).
//!
//! Pure logic layer: every foldable page section is registered
//! here with its page, user-facing title and default state.
//! First screen = the one thing the user came to do; advanced /
//! debug / internal sections default folded. Nothing is deleted:
//! folded sections stay reachable via their fold header and via
//! the command palette (which lists this registry).
//!
//! Fold state is a layout preference only: overrides live in
//! `layout.json` (`section_expanded`), never in the project DB.

use std::collections::HashMap;

/// One foldable section of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionSpec {
    /// Stable key, `page:section` (persisted in layout.json).
    pub key: &'static str,
    /// Page id (maps to a UI module in `ui`).
    pub page: &'static str,
    /// User-facing title shown on the fold header / palette.
    pub title: &'static str,
    /// Short hint shown next to the title while folded.
    pub hint: &'static str,
    /// Expanded on first run (before any user override).
    pub default_open: bool,
}

const fn s(
    key: &'static str,
    page: &'static str,
    title: &'static str,
    hint: &'static str,
    default_open: bool,
) -> SectionSpec {
    SectionSpec { key, page, title, hint, default_open }
}

/// The page-presentation map as data. Order = page order in the
/// doc §7 table. Advanced/debug/internal sections default folded;
/// only sections that are part of a page's main job default open
/// (and those still fold on demand).
pub const SECTIONS: &[SectionSpec] = &[
    // 首次启动 / 引导: 3 steps primary; tour checklist secondary.
    s("onboarding:tour", "dashboard", "特性导览清单", "《雾港来信》任务清单，可打勾", false),
    // Dashboard: continue writing + progress primary.
    s("dashboard:project-canvas", "dashboard", "项目画布", "场景/人物/设定/情节/事件/素材一张图", true),
    s("dashboard:inbox", "dashboard", "案头收件", "灵感先收进来，再归位", true),
    s("dashboard:export", "dashboard", "Compile 编译导出", "模板 / 格式 / 预览确认", false),
    s("dashboard:stats", "dashboard", "项目统计详情", "各章字数 / 每日新增 / 出场频次", false),
    s("dashboard:activity", "dashboard", "最近活动", "活动日志", false),
    s("dashboard:templates", "dashboard", "模板库 Templates", "项目 / 结构 / 卡模板", false),
    s("dashboard:journey", "dashboard", "路径回顾", "章节 / 快照 / 里程碑 / 字数历程", false),
    s("dashboard:reports", "dashboard", "报告中心 Reports", "出场 / 地点 / 双语进度报告", false),
    s("dashboard:proposals", "dashboard", "外部提议", "MCP 提议写入，确认才落稿", false),
    s("dashboard:versions", "dashboard", "版本组与交付", "同批导出成组、标定稿、交付记录", false),
    s("dashboard:guide", "dashboard", "引导向导", "人物访谈 / 雪花法三幕骨架，草稿确认才落档", false),
    s("dashboard:readable", "dashboard", "纯文本可读", "项目说明 / 元数据导出 / 外部改动检测与认领", false),
    // Manuscript: paper primary; secondary tools folded.
    s("manuscript:more-tools", "manuscript", "更多写作工具", "连续编辑 / 版本 / 分屏 / 批注 / AI 改写", false),
    // Focus: paper + current line only; settings folded.
    s("focus:settings", "manuscript", "专注设置", "打字机滚动 / 纸宽 / 字号 / 会话目标", false),
    // Characters: cards + graph primary.
    s("characters:detail-more", "characters", "人物详情（更多）", "背景 / 关系 / 弧线 / 结构化关系", false),
    s("characters:entity", "characters", "实体增强与图谱", "口癖 / 动机 / 矩阵 / 别名归并", false),
    // World: category tree + entry card primary.
    s("world:entity", "world", "实体增强与图谱", "层级 / 别名 / 地图热点 / 来源", false),
    // Plot: board/outline/corkboard primary.
    s("plot:more-views", "plot", "更多结构视图", "依赖图 / Outliner 表格 / 连续编辑", false),
    s("plot:beat", "plot", "Beat Board / Story Map", "自由节拍板与结构模板", false),
    s("plot:structure", "plot", "结构重组", "批量移动 / 合并拆分 / Impact Preview", false),
    // Timeline: swimlanes/list + conflict summary primary.
    s("timeline:lanes", "timeline", "按人物分组（泳道列表）", "每位人物的事件顺序", false),
    s("timeline:event-more", "timeline", "事件详情（更多）", "持续时间 / 关联人物 / 地点 / 描述", false),
    // Knowledge: terms + check summary primary.
    s("knowledge:inventory", "knowledge", "文档与分块清单", "来源 / 文档数 / 分块数", false),
    s("knowledge:term-check", "knowledge", "双语术语一致性检查", "只报告，不自动改稿", false),
    s("knowledge:rag", "knowledge", "RAG 向量索引", "Ollama embeddings / 索引状态", false),
    s("knowledge:recall", "knowledge", "召回质量测试", "Recall@k / MRR（调试）", false),
    s("knowledge:material-canvas", "knowledge", "素材积累画布", "卡片 / 标签数据库 / 高亮成卡 / 双向链接", false),
    s("knowledge:research", "knowledge", "Research 研究资料", "笔记 / 图片 / PDF / 网页快照", false),
    // AI Assistant: model status + task entry + Diff Review primary.
    s("ai:model-advanced", "ai", "模型与生成高级设置", "模型切换 / 流式 / 超时 / 上下文预算", false),
    s("ai:citations", "ai", "Citation Panel 引用溯源", "设定查询的检索引用", false),
    s("ai:char-check", "ai", "AI 人物一致性检查", "本地规则 + Ollama 深度检查", false),
    s("ai:history", "ai", "AI 历史", "记录 / 对比 / 回退", false),
    s("ai:prompts", "ai", "提示词版本", "内置模板版本管理", false),
    // The Press / Archive: preview + export primary.
    s("press:open", "settings", "The Press 仪式导出", "Folio 预览 / 蜡封 / 缎带 / 导出", false),
    s("press:archive", "settings", "Archive 归档", "已导出的 Folio 列表", false),
    // Studio / Settings: theme/paper/lamp/sound primary.
    s("studio:advanced", "settings", "Studio 高级参数", "色温 / 纤维 / 灯光 / 动效 / 画质 / HUD", false),
    s("settings:safety", "settings", "数据安全", "回收站 / 备份包 / 加密备份 / 归档", false),
    s("settings:workspace", "settings", "工作区预设", "Writing / Planning / Research", false),
    s("settings:project", "settings", "项目管理", "当前项目 / 导入 / 新建项目", false),
    s("settings:prompts", "settings", "提示词版本", "内置模板版本管理", false),
    s("settings:git", "settings", "Git 版本控制", "系统 git CLI", false),
    s("settings:restic", "settings", "Restic 加密备份", "系统 restic CLI", false),
    s("settings:check-rules", "settings", "检查规则", "开关 / 阈值（按项目保存）", false),
    s("settings:check-feedback", "settings", "已忽略的检查问题", "恢复后重新报告", false),
    s("settings:keybindings", "settings", "快捷键", "改绑定 / 冲突检测", false),
    s("settings:tools-help", "settings", "工具完善与帮助", "Git/Restic 完善 / 帮助 / 更新日志", false),
    s("settings:privacy", "settings", "数据与隐私", "数据目录与本地存储说明", false),
    // Compile export (Dashboard + Settings share the fold).
    s("export:advanced", "dashboard", "编译高级选项", "封面 / 目录 / 范围过滤 / 预设", false),
    // Inspector (right rail): scene basics + references primary.
    s("inspector:chapter", "manuscript", "章节标题", "重命名选中场景所属章", false),
    s("inspector:metadata", "manuscript", "元数据与自定义字段", "摘要 / 状态 / 标签 / 目标字数", false),
    s("inspector:notes", "manuscript", "笔记与书签", "与正文分开，不进导出", false),
    // Explorer (left rail): tree primary; collections secondary.
    s("explorer:collections", "manuscript", "Collections 集合", "手动 / 智能集合", false),
    // Workbench / Professional are already tabbed (second layer);
    // within a tab, secondary panels still fold.
    s("workbench:annotations", "workbench", "批注线程", "回复 / 状态 / 审阅报告", false),
    s("workbench:footnotes", "workbench", "脚注 / 尾注", "正文 [^n] 标记 + 侧栏编辑", false),
    s("professional:audit", "professional", "对比度审计与限制", "WCAG AA 明细 / 如实标注的限制", false),
    s("professional:dist", "professional", "分发与桌面集成", "AppImage / Flatpak / 桌面入口", false),
];

/// Pages covered by the §7 map (plus the two tabbed work pages).
pub const PAGES: &[&str] = &[
    "dashboard", "manuscript", "characters", "world", "plot",
    "timeline", "knowledge", "ai", "settings", "workbench",
    "professional",
];

pub fn spec(key: &str) -> Option<&'static SectionSpec> {
    SECTIONS.iter().find(|s| s.key == key)
}

/// Is `key` expanded, given the user's persisted overrides?
/// Unknown keys default open (never hide unregistered content).
pub fn is_open(overrides: &HashMap<String, bool>, key: &str) -> bool {
    if let Some(v) = overrides.get(key) {
        return *v;
    }
    spec(key).map(|s| s.default_open).unwrap_or(true)
}

/// Toggle a section; returns the new state. The override is
/// stored even when it equals the default, so the user's choice
/// survives future default changes.
pub fn toggle(overrides: &mut HashMap<String, bool>, key: &str) -> bool {
    let next = !is_open(overrides, key);
    overrides.insert(key.to_string(), next);
    next
}

/// Force a section open (command palette / active-state reveal).
pub fn open(overrides: &mut HashMap<String, bool>, key: &str) {
    overrides.insert(key.to_string(), true);
}

/// Drop overrides for keys this build no longer registers
/// (renamed/removed sections in an old layout.json), so stale
/// state cannot accumulate or resurrect hidden UI.
pub fn sanitize(overrides: &HashMap<String, bool>) -> HashMap<String, bool> {
    overrides
        .iter()
        .filter(|(k, _)| spec(k).is_some())
        .map(|(k, v)| (k.clone(), *v))
        .collect()
}

/// v2.0.0: foldable sections registered for one page.
pub fn sections_for_page(page: &str) -> Vec<&'static SectionSpec> {
    SECTIONS.iter().filter(|s| s.page == page).collect()
}

/// v2.0.0: (expanded, total) fold counts for a page, for the
/// quiet "更多（已展开 x/y）" page hint.
pub fn page_fold_counts(
    overrides: &HashMap<String, bool>,
    page: &str,
) -> (usize, usize) {
    let secs = sections_for_page(page);
    let open = secs.iter().filter(|s| is_open(overrides, s.key)).count();
    (open, secs.len())
}

/// Palette search over the registry: title / hint / key match.
pub fn search(query: &str) -> Vec<&'static SectionSpec> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    SECTIONS
        .iter()
        .filter(|s| {
            s.title.to_lowercase().contains(&q)
                || s.hint.to_lowercase().contains(&q)
                || s.key.contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::LayoutConfig;

    #[test]
    fn registry_keys_unique_and_pages_known() {
        let mut keys: Vec<&str> = SECTIONS.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SECTIONS.len(), "duplicate section key");
        for s in SECTIONS {
            assert!(PAGES.contains(&s.page), "{}: unknown page {}", s.key, s.page);
            assert!(s.key.starts_with(&format!("{}:", s.key.split(':').next().unwrap())));
            assert!(!s.title.is_empty() && !s.hint.is_empty());
        }
        // Every page in the map has at least one foldable section.
        for page in PAGES {
            assert!(
                SECTIONS.iter().any(|s| s.page == *page),
                "page {page} has no registered section"
            );
        }
    }

    #[test]
    fn advanced_sections_default_folded() {
        // Stage-4 rule: first screen is the page's one job, so
        // every registered secondary/advanced section starts
        // folded; primary content is not registered at all.
        let none = HashMap::new();
        for s in SECTIONS {
            // v4.1.0: project canvas + desk inbox are the
            // Dashboard's primary job this round, default open.
            let primary = matches!(s.key,
                "dashboard:project-canvas" | "dashboard:inbox");
            assert_eq!(s.default_open, primary,
                "{} default_open mismatch", s.key);
            assert_eq!(is_open(&none, s.key), primary,
                "{} open-by-default mismatch", s.key);
        }
        // Unregistered content is never hidden by the fold system.
        assert!(is_open(&none, "no:such-section"));
    }

    #[test]
    fn toggle_and_open_overrides() {
        let mut o = HashMap::new();
        assert!(toggle(&mut o, "dashboard:stats"));
        assert!(is_open(&o, "dashboard:stats"));
        assert!(!toggle(&mut o, "dashboard:stats"));
        assert!(!is_open(&o, "dashboard:stats"));
        open(&mut o, "ai:history");
        assert!(is_open(&o, "ai:history"));
        // Toggling one section never touches another.
        assert!(!is_open(&o, "dashboard:activity"));
    }

    #[test]
    fn sanitize_drops_unknown_keys() {
        let mut o = HashMap::new();
        o.insert("dashboard:stats".to_string(), true);
        o.insert("gone:section".to_string(), true);
        o.insert("".to_string(), false);
        let clean = sanitize(&o);
        assert_eq!(clean.len(), 1);
        assert_eq!(clean.get("dashboard:stats"), Some(&true));
    }

    #[test]
    fn fold_state_roundtrips_through_layout_json() {
        let root = std::env::temp_dir()
            .join(format!("ns-fold-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // Old layout.json (v1.2.0, no section_expanded) still loads,
        // with every section at its folded default.
        std::fs::write(root.join("layout.json"), r#"{"theme":"dark"}"#).unwrap();
        let old = LayoutConfig::load(&root);
        assert!(old.section_expanded.is_empty());
        assert!(!is_open(&old.section_expanded, "studio:advanced"));
        // New overrides persist and reload.
        let mut cfg = LayoutConfig::default();
        toggle(&mut cfg.section_expanded, "dashboard:stats");
        open(&mut cfg.section_expanded, "knowledge:research");
        cfg.save(&root).unwrap();
        let loaded = LayoutConfig::load(&root);
        assert!(is_open(&loaded.section_expanded, "dashboard:stats"));
        assert!(is_open(&loaded.section_expanded, "knowledge:research"));
        assert!(!is_open(&loaded.section_expanded, "ai:prompts"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v200_page_fold_counts() {
        let mut o = HashMap::new();
        let (open, total) = page_fold_counts(&o, "settings");
        assert_eq!(open, 0);
        assert!(total >= 10);
        open_section_count_helper(&mut o);
        let (open2, _) = page_fold_counts(&o, "settings");
        assert_eq!(open2, 1);
        assert_eq!(page_fold_counts(&o, "nope"), (0, 0));
    }

    fn open_section_count_helper(o: &mut HashMap<String, bool>) {
        open(o, "settings:git");
    }

    #[test]
    fn palette_search_finds_folded_sections() {
        assert!(search("").is_empty());
        let hits = search("统计");
        assert!(hits.iter().any(|s| s.key == "dashboard:stats"));
        let hits = search("rag");
        assert!(hits.iter().any(|s| s.key == "knowledge:rag"));
        assert!(search("不存在的词xyz").is_empty());
    }
}
