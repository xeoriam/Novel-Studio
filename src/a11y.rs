//! v1.0 R-37 accessibility, i18n and IME support (logic layer).
//!
//! What is real here: WCAG contrast computation + audit over the
//! theme palettes, high-contrast / reduced-motion / UI-scale
//! settings persisted in layout.json, a zh/en UI string table for
//! the main chrome, locale date/number formatting, a keyboard
//! focus-order model with dialog focus trap, and the IME
//! regression matrix (fcitx5 zh 20 items + ja/ko/vi basics) as
//! data the regression doc and tests share.
//!
//! Honest limits (also in docs/ACCESSIBILITY.md): GPUI 0.3 does
//! not expose a complete AccessKit tree for custom-drawn GPUI
//! elements in this app, so screen-reader labels are provided
//! where the toolkit allows (window title, tooltips, text
//! content) and full SR traversal is NOT claimed. Vertical text
//! and RTL are P3 research, not promised.

use serde::{Deserialize, Serialize};

// ---- WCAG contrast ----

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance of a 0xRRGGBB colour (WCAG 2.1).
pub fn relative_luminance(rgb: u32) -> f64 {
    let r = srgb_to_linear(((rgb >> 16) & 0xff) as f64 / 255.0);
    let g = srgb_to_linear(((rgb >> 8) & 0xff) as f64 / 255.0);
    let b = srgb_to_linear((rgb & 0xff) as f64 / 255.0);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG contrast ratio between two 0xRRGGBB colours (1.0..=21.0).
pub fn contrast_ratio(fg: u32, bg: u32) -> f64 {
    let (l1, l2) = (relative_luminance(fg), relative_luminance(bg));
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

#[derive(Clone, Debug)]
pub struct ContrastEntry {
    pub theme: String,
    pub pair: String,
    pub fg: u32,
    pub bg: u32,
    pub ratio: f64,
    /// WCAG AA normal text threshold.
    pub pass_aa: bool,
}

/// Audit every (foreground, background) pair of a palette.
/// `pairs` is (label, fg, bg).
pub fn audit_palette(theme: &str, pairs: &[(&str, u32, u32)]) -> Vec<ContrastEntry> {
    pairs.iter().map(|(label, fg, bg)| {
        let ratio = contrast_ratio(*fg, *bg);
        ContrastEntry {
            theme: theme.into(), pair: label.to_string(),
            fg: *fg, bg: *bg, ratio, pass_aa: ratio >= 4.5,
        }
    }).collect()
}

pub fn render_contrast_audit(entries: &[ContrastEntry]) -> String {
    let mut out = String::from("对比度审计 WCAG 2.1 AA（主要文本 ≥ 4.5:1）\n");
    for e in entries {
        out.push_str(&format!(
            "[{}] {} {:<28} #{:06x} on #{:06x}  {:.2}:1\n",
            if e.pass_aa { "通过" } else { "未过" },
            e.theme, e.pair, e.fg, e.bg, e.ratio));
    }
    let failed = entries.iter().filter(|e| !e.pass_aa).count();
    out.push_str(&format!("共 {} 对，未过 {} 对。\n", entries.len(), failed));
    out
}

// ---- accessibility settings (persisted in layout.json) ----

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct A11ySettings {
    #[serde(default)]
    pub high_contrast: bool,
    #[serde(default)]
    pub reduce_motion: bool,
    /// UI font scale 0.8..=2.0 (200% zoom target).
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    /// "zh" / "en" interface language.
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String,
    /// Show a visible focus ring around the keyboard-focused area.
    #[serde(default = "default_true")]
    pub focus_ring: bool,
}

fn default_ui_scale() -> f32 { 1.0 }
fn default_ui_lang() -> String { "zh".into() }
fn default_true() -> bool { true }

impl Default for A11ySettings {
    fn default() -> Self {
        Self {
            high_contrast: false, reduce_motion: false, ui_scale: 1.0,
            ui_lang: "zh".into(), focus_ring: true,
        }
    }
}

impl A11ySettings {
    pub fn clamped(mut self) -> Self {
        self.ui_scale = self.ui_scale.clamp(0.8, 2.0);
        if self.ui_lang != "en" {
            self.ui_lang = "zh".into();
        }
        self
    }
    /// Scaled text size for a base size in px.
    pub fn scaled(&self, base: f32) -> f32 {
        (base * self.ui_scale).round()
    }
}

// ---- UI string resources (zh/en main chrome) ----

/// Main-interface strings. Adding a language = adding a column;
/// unknown keys fall back to the key itself so missing strings are
/// visible, never blank.
pub fn ui_string(lang: &str, key: &str) -> &'static str {
    let (zh, en) = match key {
        "app_title" => ("Novel Studio 小说创作工作空间", "Novel Studio"),
        "dashboard" => ("总览", "Dashboard"),
        "manuscript" => ("正文", "Manuscript"),
        "characters" => ("人物", "Characters"),
        "world" => ("世界观", "World"),
        "plot" => ("情节", "Plot"),
        "timeline" => ("时间线", "Timeline"),
        "knowledge" => ("知识库", "Knowledge"),
        "ai" => ("AI 助手", "AI Assistant"),
        "workbench" => ("工作台", "Workbench"),
        "professional" => ("专业化", "Professional"),
        "settings" => ("设置", "Settings"),
        "save" => ("保存", "Save"),
        "saved" => ("已保存", "Saved"),
        "search" => ("搜索", "Search"),
        "export" => ("导出", "Export"),
        "new_project" => ("新建项目", "New Project"),
        "new_chapter" => ("新建章节", "New Chapter"),
        "new_scene" => ("新建场景", "New Scene"),
        "delete" => ("删除", "Delete"),
        "cancel" => ("取消", "Cancel"),
        "confirm" => ("确认", "Confirm"),
        "close" => ("关闭", "Close"),
        "read_only" => ("只读打开", "Read-only"),
        "word_count" => ("字数", "Words"),
        "accessibility" => ("无障碍", "Accessibility"),
        "high_contrast" => ("高对比模式", "High contrast"),
        "reduce_motion" => ("减少动态", "Reduce motion"),
        "ui_scale" => ("界面字号缩放", "UI scale"),
        "check_update" => ("手动检查更新", "Check for updates"),
        "screenplay" => ("剧本模式", "Screenplay"),
        "languages" => ("多语言", "Languages"),
        _ => return leak_key(key),
    };
    if lang == "en" { en } else { zh }
}

fn leak_key(key: &str) -> &'static str {
    // Keys are compile-time literals in practice; leak is bounded
    // by the number of distinct unknown keys ever requested.
    Box::leak(key.to_string().into_boxed_str())
}

/// All keys in the string table (for coverage tests / docs).
pub const UI_STRING_KEYS: &[&str] = &[
    "app_title", "dashboard", "manuscript", "characters", "world",
    "plot", "timeline", "knowledge", "ai", "workbench",
    "professional", "settings", "save", "saved", "search", "export",
    "new_project", "new_chapter", "new_scene", "delete", "cancel",
    "confirm", "close", "read_only", "word_count", "accessibility",
    "high_contrast", "reduce_motion", "ui_scale", "check_update",
    "screenplay", "languages",
];

// ---- locale date / number formatting ----

/// Format a Unix timestamp (seconds, UTC+8 display for zh as the
/// app's primary locale; en uses ISO-like order). No chrono dep:
/// civil-from-days algorithm.
pub fn format_date_locale(secs: i64, lang: &str) -> String {
    let offset = if lang == "en" { 0 } else { 8 * 3600 };
    let t = secs + offset;
    let days = t.div_euclid(86400);
    let tod = t.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm) = (tod / 3600, (tod % 3600) / 60);
    if lang == "en" {
        format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02} UTC")
    } else {
        format!("{y}年{m}月{d}日 {hh:02}:{mm:02}")
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Thousands-separated number (zh/en both use commas; zh adds
/// 万 abbreviation above 10k when `compact`).
pub fn format_number_locale(n: i64, lang: &str, compact: bool) -> String {
    if compact && lang != "en" && n.abs() >= 10_000 {
        return format!("{:.1}万", n as f64 / 10_000.0);
    }
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if neg { format!("-{out}") } else { out }
}

// ---- keyboard focus model ----

/// Deterministic keyboard focus order for the main chrome. Tab
/// moves forward, Shift+Tab backward, wrapping at both ends;
/// dialogs trap focus inside their own list until Esc/close.
#[derive(Clone, Debug, Default)]
pub struct FocusOrder {
    pub items: Vec<String>,
    pub index: usize,
    pub trapped: bool,
}

impl FocusOrder {
    pub fn new(items: Vec<String>) -> Self {
        Self { items, index: 0, trapped: false }
    }
    pub fn current(&self) -> Option<&str> {
        self.items.get(self.index).map(|s| s.as_str())
    }
    pub fn next(&mut self) -> Option<&str> {
        if self.items.is_empty() {
            return None;
        }
        self.index = (self.index + 1) % self.items.len();
        self.current()
    }
    pub fn prev(&mut self) -> Option<&str> {
        if self.items.is_empty() {
            return None;
        }
        self.index = (self.index + self.items.len() - 1) % self.items.len();
        self.current()
    }
    /// Enter a modal dialog: focus is trapped in `items` until
    /// `exit_dialog` (Esc / close button).
    pub fn enter_dialog(&mut self, items: Vec<String>) {
        self.items = items;
        self.index = 0;
        self.trapped = true;
    }
    pub fn exit_dialog(&mut self, restore: Vec<String>) {
        self.items = restore;
        self.index = 0;
        self.trapped = false;
    }
}

/// Main-chrome focus order (activity bar -> explorer -> tabs ->
/// editor -> inspector -> status bar).
pub fn main_focus_order() -> Vec<String> {
    [
        "activity-bar", "explorer", "tab-bar", "editor",
        "inspector", "status-bar",
    ].iter().map(|s| s.to_string()).collect()
}

// ---- IME regression matrix (shared by docs + tests) ----

/// fcitx5 Chinese regression items (20, from v0.7.1) plus basic
/// Japanese/Korean/Vietnamese items added in v1.0. Real-device
/// execution is tracked in docs/REGRESSION.md; this list is the
/// single source the doc mirrors.
pub const IME_MATRIX: &[(&str, &str)] = &[
    ("zh-fcitx5", "拼音组合输入上屏"),
    ("zh-fcitx5", "候选窗翻页（-/= 或 PgUp/PgDn）"),
    ("zh-fcitx5", "数字选词"),
    ("zh-fcitx5", "回车上屏原文（英文直通）"),
    ("zh-fcitx5", "Esc 取消组合不删正文"),
    ("zh-fcitx5", "长按退格删除组合串"),
    ("zh-fcitx5", "全角标点，。！？；："),
    ("zh-fcitx5", "中英切换 Shift 不丢组合"),
    ("zh-fcitx5", "Emoji 输入"),
    ("zh-fcitx5", "组合中 Ctrl+S 保存不吞字"),
    ("zh-fcitx5", "组合中切换场景不串字"),
    ("zh-fcitx5", "候选窗不被快捷键劫持（Ctrl+1..9）"),
    ("zh-fcitx5", "Rime 双拼方案"),
    ("zh-fcitx5", "五笔方案上屏"),
    ("zh-fcitx5", "长句组合（>50 字）"),
    ("zh-fcitx5", "选区替换后组合输入"),
    ("zh-fcitx5", "撤销/重做后组合输入"),
    ("zh-fcitx5", "专注模式组合输入"),
    ("zh-fcitx5", "分屏两侧组合输入互不干扰"),
    ("zh-fcitx5", "剧本模式 Ctrl+1..6 与组合输入不冲突"),
    ("ja-basic", "假名组合与汉字转换（fcitx5-mozc/anthy）"),
    ("ja-basic", "半角/全角切换"),
    ("ja-basic", "长音与促音输入"),
    ("ko-basic", "韩文音节组合（fcitx5-hangul）"),
    ("ko-basic", "组合中退格逐字母删除"),
    ("ko-basic", "汉字转换候选"),
    ("vi-basic", "越南语声调组合（fcitx5-unikey/telex）"),
    ("vi-basic", "预组合字符与组合字符一致性"),
    ("vi-basic", "声调键不触发快捷键"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_known_values() {
        assert!((contrast_ratio(0x000000, 0xffffff) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(0xffffff, 0xffffff) - 1.0).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1 AA boundary grey
        assert!(contrast_ratio(0x767676, 0xffffff) >= 4.5);
        assert!(contrast_ratio(0x777777, 0xffffff) < 4.5);
    }

    #[test]
    fn theme_palettes_pass_aa_for_primary_text() {
        for (name, pairs) in crate::theme::audit_pairs() {
            let entries = audit_palette(name, &pairs);
            for e in &entries {
                assert!(e.pass_aa,
                    "{} {} only {:.2}:1", e.theme, e.pair, e.ratio);
            }
        }
    }

    #[test]
    fn ui_strings_bilingual_and_complete() {
        for key in UI_STRING_KEYS {
            assert_ne!(ui_string("zh", key), *key, "zh missing {key}");
            assert_ne!(ui_string("en", key), *key, "en missing {key}");
            assert_ne!(ui_string("zh", key), ui_string("en", key),
                "zh/en identical for {key} (untranslated?)");
        }
        assert_eq!(ui_string("zh", "no-such-key"), "no-such-key");
    }

    #[test]
    fn locale_formatting() {
        // 2026-12-25 00:00 UTC = 1798156800
        let zh = format_date_locale(1798156800, "zh");
        assert!(zh.starts_with("2026年12月25日 08:00"), "{zh}");
        let en = format_date_locale(1798156800, "en");
        assert_eq!(en, "2026-12-25 00:00 UTC");
        assert_eq!(format_number_locale(1234567, "en", false), "1,234,567");
        assert_eq!(format_number_locale(300000, "zh", true), "30.0万");
        assert_eq!(format_number_locale(-42, "zh", false), "-42");
    }

    #[test]
    fn focus_order_wraps_and_traps() {
        let mut f = FocusOrder::new(main_focus_order());
        assert_eq!(f.current(), Some("activity-bar"));
        assert_eq!(f.prev(), Some("status-bar"));
        assert_eq!(f.next(), Some("activity-bar"));
        f.enter_dialog(vec!["confirm".into(), "cancel".into()]);
        assert!(f.trapped);
        assert_eq!(f.next(), Some("cancel"));
        assert_eq!(f.next(), Some("confirm"), "trap wraps inside dialog");
        f.exit_dialog(main_focus_order());
        assert!(!f.trapped);
    }

    #[test]
    fn ime_matrix_covers_zh20_ja_ko_vi() {
        let count = |g: &str| IME_MATRIX.iter().filter(|(k, _)| *k == g).count();
        assert_eq!(count("zh-fcitx5"), 20);
        assert!(count("ja-basic") >= 3);
        assert!(count("ko-basic") >= 3);
        assert!(count("vi-basic") >= 3);
    }

    #[test]
    fn a11y_settings_clamp_and_scale() {
        let s = A11ySettings { ui_scale: 3.0, ui_lang: "fr".into(), ..Default::default() }
            .clamped();
        assert_eq!(s.ui_scale, 2.0);
        assert_eq!(s.ui_lang, "zh");
        assert_eq!(s.scaled(13.0), 26.0);
    }
}
