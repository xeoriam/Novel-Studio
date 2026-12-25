//! Editing depth (v0.9.1 lower half): R-14 revision mode /
//! annotation threads / footnotes, R-15 project find & replace,
//! R-16 semantic styles + punctuation + word-count config,
//! R-18 writing goals & history.
//!
//! Red lines honoured here:
//! - Revision/annotation metadata lives in SQLite only; the
//! Markdown body is never polluted with control characters.
//! Footnotes use standard `[^n]` markers + `[^n]:` definitions
//! in the body (that IS Markdown), mirrored in SQLite for the
//! sidebar editor.
//! - Every write path calls `ensure_writable` (read-only second
//! instance cannot mutate anything here).
//! - Project-wide replace snapshots every touched scene first and
//! records a rollback payload; drifted matches are skipped and
//! reported, never replaced at a stale offset.

use crate::ai::rag::content_hash;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------------
// R-14 revision mode
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RevisionRound {
pub id: String,
pub number: i64,
pub name: String,
pub color: String, // #RRGGBB display colour for this round
pub underline: bool,
pub active: bool,
pub created_at: i64,
pub closed_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RevisionOp {
pub id: String,
pub round_id: String,
pub round_number: i64,
pub scene_id: String,
pub lang: String,
pub kind: String, // add / delete / replace
pub start: i64, // byte offset in the CURRENT body (new_text span; for delete, insertion point)
pub end: i64,
pub old_text: String,
pub new_text: String,
pub anchor_hash: String,
pub context_before: String,
pub context_after: String,
pub status: String, // pending / accepted / rejected
pub created_at: i64,
/// True when the anchor no longer matches the current body
/// (later edits moved/changed the text). Computed on read.
pub stale: bool,
}

impl RevisionOp {
pub fn describe(&self) -> String {
match self.kind.as_str() {
"add" => format!("Revision {} 新增「{}」", self.round_number, snippet(&self.new_text, 24)),
"delete" => format!("Revision {} 删除「{}」", self.round_number, snippet(&self.old_text, 24)),
_ => format!("Revision {} 替换「{}」→「{}」", self.round_number,
snippet(&self.old_text, 16), snippet(&self.new_text, 16)),
}
}
}

pub fn snippet(text: &str, max_chars: usize) -> String {
let flat = text.replace('\n', " ");
let mut out: String = flat.chars().take(max_chars).collect();
if flat.chars().count() > max_chars { out.push('…');}
out
}

/// Contiguous-edit diff between two bodies: common prefix/suffix
/// (char-boundary safe) yields at most one add/delete/replace op.
/// Honest scope: one autosave burst = one op; edits in two far
/// apart places within a single save are recorded as one replace
/// spanning both (the old/new text is stored verbatim, so export
/// reconstruction stays exact).
pub fn diff_revision_op(old: &str, new: &str) -> Option<(String, usize, usize, String, String)> {
if old == new { return None;}
let old_b = old.as_bytes();
let new_b = new.as_bytes();
let mut pre = 0usize;
while pre < old_b.len().min(new_b.len()) && old_b[pre] == new_b[pre] { pre += 1;}
while pre > 0 && (!old.is_char_boundary(pre) ||!new.is_char_boundary(pre)) { pre -= 1;}
let mut suf = 0usize;
while suf < (old_b.len() - pre).min(new_b.len() - pre)
&& old_b[old_b.len() - 1 - suf] == new_b[new_b.len() - 1 - suf] { suf += 1;}
while suf > 0 && (!old.is_char_boundary(old.len() - suf)
||!new.is_char_boundary(new.len() - suf)) { suf -= 1;}
let old_mid = &old[pre..old.len() - suf];
let new_mid = &new[pre..new.len() - suf];
let kind = if old_mid.is_empty() { "add"}
else if new_mid.is_empty() { "delete"} else { "replace"};
Some((kind.into(), pre, pre + new_mid.len(), old_mid.into(), new_mid.into()))
}

/// Render a body with revision marks for export "show revisions":
/// pending ops are inlined as 【-旧-】【+新+】 (delete: 【-旧-】,
/// add: 【+新+】). "final"/"accept" return the body unchanged
/// (accept additionally flips op status in the DB, see
/// `accept_all_revisions`). Stale ops are listed in a trailing
/// note instead of being spliced at a wrong offset.
pub fn render_revision_text(body: &str, ops: &[RevisionOp], mode: &str) -> String {
if mode!= "show" { return body.to_string();}
let mut pending: Vec<&RevisionOp> = ops.iter()
.filter(|o| o.status == "pending").collect();
pending.sort_by_key(|o| std::cmp::Reverse(o.start));
let mut out = body.to_string();
let mut stale_notes: Vec<String> = Vec::new();
for op in pending {
let (s, e) = (op.start.max(0) as usize, op.end.max(0) as usize);
let anchor_ok = s <= e && e <= out.len()
&& out.is_char_boundary(s) && out.is_char_boundary(e)
&& &out[s..e] == op.new_text.as_str();
if!anchor_ok {
stale_notes.push(format!("（锚点失效）{}", op.describe()));
continue;
}
let marked = match op.kind.as_str() {
"add" => format!("【+{}+】", op.new_text),
"delete" => format!("【-{}-】", op.old_text),
_ => format!("【-{}-】【+{}+】", op.old_text, op.new_text),
};
out.replace_range(s..e, &marked);
}
if!stale_notes.is_empty() {
out.push_str("\n\n【修订锚点失效，未能定位】\n");
for n in stale_notes { out.push_str(&format!("- {n}\n"));}
}
out
}

/// Display segments for the editor preview: (text, kind) where
/// kind is "" (plain) / "add" / "replace" for pending ops whose
/// anchor still matches. The UI colours/underlines non-plain
/// segments with the round colour.
pub fn revision_segments(body: &str, ops: &[RevisionOp]) -> Vec<(String, String, String, bool)> {
// (text, kind, color, underline) — colour/underline filled by caller map
let mut marks: Vec<(usize, usize, String)> = ops.iter()
.filter(|o| o.status == "pending" &&!o.stale && o.end > o.start)
.map(|o| (o.start.max(0) as usize, o.end.max(0) as usize, o.kind.clone()))
.collect();
marks.sort();
let mut out: Vec<(String, String, String, bool)> = Vec::new();
let mut pos = 0usize;
for (s, e, kind) in marks {
if s < pos || e > body.len() { continue;} // overlap/stale: skip, never corrupt
if s > pos { out.push((body[pos..s].into(), String::new(), String::new(), false));}
out.push((body[s..e].into(), kind, String::new(), true));
pos = e;
}
if pos < body.len() { out.push((body[pos..].into(), String::new(), String::new(), false));}
if out.is_empty() { out.push((body.into(), String::new(), String::new(), false));}
out
}

/// Find a unique relocation for an anchor text. Returns the byte
/// range only when exactly one occurrence exists (ambiguous or
/// missing anchors stay stale — never guess).
pub fn relocate_anchor(body: &str, anchor: &str) -> Option<(usize, usize)> {
if anchor.is_empty() { return None;}
let mut hits = body.match_indices(anchor);
let first = hits.next()?;
if hits.next().is_some() { return None;}
Some((first.0, first.0 + anchor.len()))
}

// ------------------------------------------------------------------
// R-14 annotation threads
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotationReply {
pub id: String,
pub annotation_id: String,
pub author: String,
pub body: String,
pub created_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct AnnotationThread {
pub annotation: Annotation,
pub status: String, // open / resolved / wont-fix
pub author: String,
pub chapter_id: String,
pub chapter_title: String,
pub scene_title: String,
pub replies: Vec<AnnotationReply>,
}

pub const ANNOTATION_STATUSES: [&str; 3] = ["open", "resolved", "wont-fix"];
pub fn annotation_status_label(s: &str) -> &'static str {
match s { "resolved" => "已解决", "wont-fix" => "不处理", _ => "待处理"}
}

// ------------------------------------------------------------------
// R-14 footnotes
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footnote {
pub id: String,
pub scene_id: String,
pub lang: String,
pub label: String,
pub body: String,
pub kind: String, // footnote / endnote
pub sort: i64,
}

/// Parse standard `[^label]: definition` lines from a body.
pub fn parse_footnote_defs(body: &str) -> Vec<(String, String)> {
let mut out = Vec::new();
for line in body.lines() {
let t = line.trim();
if let Some(rest) = t.strip_prefix("[^") {
if let Some((label, def)) = rest.split_once("]:") {
out.push((label.trim().to_string(), def.trim().to_string()));
}
}
}
out
}

/// Insert `[^label]` at byte offset + append the definition.
/// Returns the new body. Pure; caller persists.
pub fn insert_footnote_marker(body: &str, offset: usize, label: &str, def: &str) -> String {
let off = offset.min(body.len());
let off = (0..=off).rev().find(|i| body.is_char_boundary(*i)).unwrap_or(0);
let mut out = String::with_capacity(body.len() + def.len() + 16);
out.push_str(&body[..off]);
out.push_str(&format!("[^{label}]"));
out.push_str(&body[off..]);
if!out.ends_with('\n') { out.push('\n');}
out.push_str(&format!("\n[^{label}]: {def}\n"));
out
}

/// Rewrite (or append) one footnote definition in the body.
pub fn set_footnote_def(body: &str, label: &str, def: &str) -> String {
let prefix = format!("[^{label}]:");
let mut lines: Vec<String> = Vec::new();
let mut replaced = false;
for line in body.lines() {
if line.trim_start().starts_with(&prefix) {
lines.push(format!("[^{label}]: {def}"));
replaced = true;
} else {
lines.push(line.to_string());
}
}
let mut out = lines.join("\n");
if body.ends_with('\n') &&!out.ends_with('\n') { out.push('\n');}
if!replaced {
if!out.ends_with('\n') { out.push('\n');}
out.push_str(&format!("\n[^{label}]: {def}\n"));
}
out
}

/// Remove a footnote marker + definition from the body.
pub fn remove_footnote(body: &str, label: &str) -> String {
let marker = format!("[^{label}]");
let prefix = format!("[^{label}]:");
let mut out: Vec<String> = Vec::new();
for line in body.lines() {
if line.trim_start().starts_with(&prefix) { continue;}
out.push(line.replace(&marker, ""));
}
let mut text = out.join("\n");
while text.ends_with("\n\n\n") { text.pop();}
if body.ends_with('\n') &&!text.ends_with('\n') { text.push('\n');}
text
}

// ------------------------------------------------------------------
// R-15 find & replace
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FindQuery {
pub pattern: String,
#[serde(default)] pub regex: bool,
#[serde(default)] pub case_sensitive: bool,
#[serde(default)] pub whole_word: bool,
#[serde(default)] pub ignore_punct: bool,
/// scene / chapter / project
#[serde(default = "def_scope")] pub scope: String,
#[serde(default)] pub lang: String, // zh / en / both
}
fn def_scope() -> String { "project".into()}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindMatch {
pub chapter_id: String,
pub chapter_title: String,
pub scene_id: String,
pub scene_title: String,
pub lang: String,
pub start: usize, // byte offset
pub end: usize,
pub matched: String,
pub context: String, // paragraph context snippet
pub paragraph: usize, // 1-based paragraph index
}

impl FindMatch {
pub fn key(&self) -> String {
format!("{}|{}|{}|{}", self.scene_id, self.lang, self.start, self.end)
}
}

fn is_punct(c: char) -> bool {
c.is_ascii_punctuation()
|| "，。、；：！？·…—「」『』《》〈〉（）“”‘’﹏～".contains(c)
}

/// Build the search regex. Literal mode escapes the pattern;
/// ignore_punct strips punctuation/space from the pattern (and
/// the haystack is normalised with an offset map in
/// `find_in_text`). Whole-word wraps with lookaround-free
/// boundary checks done post-match (regex crate has no
/// lookaround), so it is not encoded here.
pub fn build_find_regex(q: &FindQuery) -> Result<regex::Regex> {
let mut pat = q.pattern.clone();
if q.ignore_punct {
pat = pat.chars().filter(|c|!is_punct(*c) &&!c.is_whitespace()).collect();
}
anyhow::ensure!(!pat.trim().is_empty(), "查找内容不能为空（忽略标点后为空）");
let pat = if q.regex { pat} else { regex::escape(&pat)};
let mut b = regex::RegexBuilder::new(&pat);
b.case_insensitive(!q.case_sensitive);
b.build().map_err(|e| anyhow::anyhow!("正则表达式无效: {e}"))
}

fn whole_word_ok(text: &str, start: usize, end: usize) -> bool {
let before = text[..start].chars().next_back();
let after = text[end..].chars().next();
let wordy = |c: char| c.is_alphanumeric() || is_cjk(c);
!before.map(wordy).unwrap_or(false) &&!after.map(wordy).unwrap_or(false)
}

/// All matches of `q` in one body, as byte ranges + matched text.
/// With ignore_punct, matching runs on a punctuation-stripped
/// copy and ranges map back to the original (the returned range
/// spans any punctuation between the first/last matched chars).
pub fn find_in_text(text: &str, q: &FindQuery) -> Result<Vec<(usize, usize, String)>> {
let re = build_find_regex(q)?;
let mut out = Vec::new();
if q.ignore_punct {
// normalised text + map: norm byte idx -> original byte idx
let mut norm = String::new();
let mut map: Vec<usize> = Vec::new(); // per norm char: orig byte start
let mut ends: Vec<usize> = Vec::new(); // per norm char: orig byte end
for (i, c) in text.char_indices() {
if is_punct(c) || c.is_whitespace() { continue;}
map.push(i);
ends.push(i + c.len_utf8());
norm.push(c);
}
// norm byte offset -> char index
let char_starts: Vec<usize> = norm.char_indices().map(|(i, _)| i).collect();
for m in re.find_iter(&norm) {
if m.start() == m.end() { continue;}
let ci = char_starts.iter().position(|&s| s == m.start());
let cj = char_starts.iter().rposition(|&s| s < m.end());
let (Some(ci), Some(cj)) = (ci, cj) else { continue};
let (s, e) = (map[ci], ends[cj]);
if q.whole_word &&!whole_word_ok(text, s, e) { continue;}
out.push((s, e, text[s..e].to_string()));
}
} else {
for m in re.find_iter(text) {
if m.start() == m.end() { continue;}
if q.whole_word &&!whole_word_ok(text, m.start(), m.end()) { continue;}
out.push((m.start(), m.end(), m.as_str().to_string()));
}
}
Ok(out)
}

/// Replacement text for one match (regex mode expands $1 etc.).
pub fn replacement_for(q: &FindQuery, replacement: &str, matched: &str) -> Result<String> {
if!q.regex { return Ok(replacement.to_string());}
let re = build_find_regex(q)?;
match re.captures(matched) {
Some(caps) => {
let mut dst = String::new();
caps.expand(replacement, &mut dst);
Ok(dst)
}
None => Ok(replacement.to_string()),
}
}

#[derive(Clone, Debug, Default)]
pub struct ReplaceReport {
pub op_id: String,
pub replaced: usize,
pub skipped_drift: usize,
pub scenes_touched: usize,
pub message: String,
}

// ------------------------------------------------------------------
// R-16 styles / punctuation / word count
// ------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SemanticStyle {
pub key: String, // body/chapter-title/scene-separator/epigraph/quote/dialogue/time-place/note
pub label: String,
pub font_family: String,
pub font_size: f32,
pub line_height: f32,
pub first_line_indent_em: f32,
pub para_space_after: f32,
pub align: String, // left/center/right/justify
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleSet {
pub styles: Vec<SemanticStyle>,
}

impl Default for StyleSet {
fn default() -> Self {
let mk = |key: &str, label: &str, size: f32, lh: f32, indent: f32,
space: f32, align: &str| SemanticStyle {
key: key.into(), label: label.into(),
font_family: "Noto Serif SC".into(), font_size: size,
line_height: lh, first_line_indent_em: indent,
para_space_after: space, align: align.into(),
};
Self { styles: vec![
mk("body", "正文", 16.0, 1.8, 2.0, 0.0, "justify"),
mk("chapter-title", "章标题", 24.0, 1.4, 0.0, 12.0, "center"),
mk("scene-separator", "场景分隔", 14.0, 1.6, 0.0, 8.0, "center"),
mk("epigraph", "题记", 14.0, 1.7, 0.0, 8.0, "right"),
mk("quote", "引用", 15.0, 1.7, 0.0, 6.0, "left"),
mk("dialogue", "对话", 16.0, 1.8, 2.0, 0.0, "left"),
mk("time-place", "时间地点行", 14.0, 1.6, 0.0, 6.0, "left"),
mk("note", "注释", 13.0, 1.6, 0.0, 4.0, "left"),
]}
}
}

impl StyleSet {
pub fn get(&self, key: &str) -> Option<&SemanticStyle> {
self.styles.iter().find(|s| s.key == key)
}
pub fn sanitize(&mut self) {
let defaults = StyleSet::default();
for d in &defaults.styles {
if!self.styles.iter().any(|s| s.key == d.key) {
self.styles.push(d.clone());
}
}
for s in &mut self.styles {
s.font_size = s.font_size.clamp(8.0, 48.0);
s.line_height = s.line_height.clamp(1.0, 3.0);
s.first_line_indent_em = s.first_line_indent_em.clamp(0.0, 6.0);
s.para_space_after = s.para_space_after.clamp(0.0, 64.0);
if!matches!(s.align.as_str(), "left" | "center" | "right" | "justify") {
s.align = "left".into();
}
}
}
}

/// Classify one paragraph into a semantic style key. Pure
/// convention-based rendering: nothing is written back into the
/// Markdown (no control characters, ever).
pub fn classify_paragraph(para: &str) -> &'static str {
let t = para.trim();
if t.is_empty() { return "body";}
if t.starts_with("# ") || t.starts_with("## ") { return "chapter-title";}
if matches!(t, "---" | "***" | "* * *" | "···" | "＊＊＊") { return "scene-separator";}
if t.starts_with("[^") && t.contains("]:") { return "note";}
if t.starts_with('>') {
// epigraph: quote block with an attribution line
if t.contains("——") || t.contains("--") { return "epigraph";}
return "quote";
}
if (t.starts_with('【') && t.contains('】'))
|| (t.starts_with('[') && t.contains(']') && t.chars().count() <= 40) {
return "time-place";
}
if t.starts_with('「') || t.starts_with('“') || t.starts_with('"')
|| t.starts_with('『') {
return "dialogue";
}
"body"
}

/// Closing partner for auto-pairing. The UI inserts pairs only on
/// an explicit action (button/shortcut around selection or at
/// caret) and never intercepts IME composition keystrokes, so
/// fcitx5 candidate selection cannot be broken by this.
pub fn auto_pair_close(open: char) -> Option<char> {
match open {
'「' => Some('」'), '『' => Some('』'), '《' => Some('》'),
'〈' => Some('〉'), '【' => Some('】'), '（' => Some('）'),
'“' => Some('”'), '‘' => Some('’'),
'(' => Some(')'), '[' => Some(']'), '{' => Some('}'),
_ => None,
}
}

#[derive(Clone, Debug, Default)]
pub struct PunctReport {
pub normalized: String,
pub changes: Vec<String>,
pub width_issues: Vec<String>,
pub unpaired: Vec<String>,
}

/// Punctuation normalisation preview: ellipsis/dash forms,
/// half-width punctuation after CJK -> full-width, plus
/// full/half-width mixing hints and unpaired quote/book-title
/// marks. Returns the would-be text; applying is a separate,
/// user-confirmed, snapshotted write.
pub fn normalize_punctuation(text: &str) -> PunctReport {
let mut out = text.to_string();
let mut changes: Vec<String> = Vec::new();
let mut count = |label: &str, n: usize, changes: &mut Vec<String>| {
if n > 0 { changes.push(format!("{label} ×{n}"));}
};
let n = out.matches("...").count() + out.matches("。。。").count();
out = out.replace("...", "……").replace("。。。", "……");
count("省略号 …", n, &mut changes);
let n = out.matches("--").count();
out = out.replace("--", "——");
count("破折号 ——", n, &mut changes);
// half-width,.!?;: immediately after a CJK char -> full width
let pairs = [(',', '，'), ('.', '。'), ('!', '！'), ('?', '？'),
(';', '；'), (':', '：')];
let mut fixed = String::with_capacity(out.len());
let mut prev_cjk = false;
let mut n = 0usize;
for c in out.chars() {
if prev_cjk {
if let Some((_, full)) = pairs.iter().find(|(h, _)| *h == c) {
fixed.push(*full);
n += 1;
prev_cjk = false;
continue;
}
}
prev_cjk = is_cjk(c);
fixed.push(c);
}
out = fixed;
count("半角标点转全角", n, &mut changes);
// width hints (report only)
let mut width_issues = Vec::new();
let full_digits = text.chars().filter(|c| ('０'..='９').contains(c)).count();
if full_digits > 0 {
width_issues.push(format!("全角数字 {full_digits} 处（建议半角，便于检索/统计）"));
}
let half_in_cjk = text.chars().zip(text.chars().skip(1))
.filter(|(a, b)| is_cjk(*a) && ",.!?;:".contains(*b)).count();
if half_in_cjk > 0 {
width_issues.push(format!("中文后半角标点 {half_in_cjk} 处"));
}
// unpaired marks
let mut unpaired = Vec::new();
for (open, close, label) in [('「', '」', "「」"), ('『', '』', "『』"),
('《', '》', "《》书名号"), ('“', '”', "“”引号"), ('（', '）', "（）")] {
let (a, b) = (text.matches(open).count(), text.matches(close).count());
if a!= b {
unpaired.push(format!("{label} 不配对：开 {a} / 闭 {b}"));
}
}
PunctReport { normalized: out, changes, width_issues, unpaired}
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WordCountConfig {
#[serde(default = "def_true")] pub count_cjk: bool,
#[serde(default = "def_true")] pub count_latin_words: bool,
#[serde(default)] pub count_punct: bool,
#[serde(default = "def_true")] pub count_digits: bool,
}
fn def_true() -> bool { true}
impl Default for WordCountConfig {
fn default() -> Self {
Self { count_cjk: true, count_latin_words: true,
count_punct: false, count_digits: true}
}
}

/// Word count under a configurable口径. Default equals the
/// historical `count_words` (CJK char = 1, latin word = 1,
/// punctuation excluded) so existing numbers do not shift.
pub fn count_words_cfg(text: &str, cfg: &WordCountConfig) -> usize {
let mut count = 0usize;
let mut in_word = false;
for c in text.chars() {
if is_cjk(c) {
if cfg.count_cjk { count += 1;}
in_word = false;
} else if c.is_alphabetic() || (c.is_ascii_digit() && cfg.count_digits) {
if!in_word {
if cfg.count_latin_words { count += 1;}
in_word = true;
}
} else if c.is_ascii_digit() {
in_word = false;
} else {
if cfg.count_punct && is_punct(c) { count += 1;}
in_word = false;
}
}
count
}

// ------------------------------------------------------------------
// R-18 goals & history
// ------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WritingGoal {
pub kind: String, // project / chapter / scene / session / daily
pub scope_id: String,
pub target: i64,
pub deadline: i64, // unix secs, 0 = none
pub paused: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GoalProgress {
pub kind: String,
pub label: String,
pub target: i64,
pub current: i64,
pub percent: i64,
pub remaining: i64,
pub paused: bool,
/// Estimated finish date (YYYY-MM-DD) from recent daily pace;
/// empty when pace is unknown/zero (never fabricated).
pub eta_date: String,
}

pub fn goal_progress(kind: &str, label: &str, target: i64, current: i64,
paused: bool, daily_pace: f64, today_secs: i64) -> GoalProgress {
let percent = if target > 0 {
((current.max(0) * 100) / target).min(100)
} else { 0};
let remaining = (target - current).max(0);
let eta_date = if remaining == 0 && target > 0 {
"已达成".into()
} else if daily_pace > 0.5 && remaining > 0 {
let days = (remaining as f64 / daily_pace).ceil() as i64;
format_time(today_secs + days * 86400)[..10].to_string()
} else {
String::new()
};
GoalProgress { kind: kind.into(), label: label.into(), target,
current, percent, remaining, paused, eta_date}
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryDay {
pub date: String, // YYYY-MM-DD
pub exact_words: i64, // from writing_events (precise口径)
pub approx_words: usize, // from snapshots (近似口径)
pub has_exact: bool,
pub has_approx: bool,
}

/// Heatmap grid: rows = weeks (oldest first), 7 cells each
/// (Mon..Sun order is approximated by input order chunking; the
/// caller supplies consecutive days). Level 0..=4 by words.
pub fn heatmap_levels(days: &[HistoryDay], use_exact: bool) -> Vec<Vec<(String, i64, u8)>> {
let words = |d: &HistoryDay| if use_exact { d.exact_words.max(0)}
else { d.approx_words as i64};
let max = days.iter().map(words).max().unwrap_or(0).max(1);
days.chunks(7).map(|week| week.iter().map(|d| {
let w = words(d);
let level = if w <= 0 { 0}
else if w * 4 <= max { 1}
else if w * 2 <= max { 2}
else if w * 4 <= max * 3 { 3} else { 4};
(d.date.clone(), w, level)
}).collect()).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForeshadowMark {
pub id: String,
pub scene_id: String,
pub label: String,
pub status: String, // open / resolved
pub note: String,
}

// ------------------------------------------------------------------
// Project implementation
// ------------------------------------------------------------------

impl Project {
    // ---- R-14 revision rounds / ops ----

    pub fn revision_rounds(&self) -> Vec<RevisionRound> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,number,name,color,underline,active,created_at,closed_at \
             FROM revision_rounds ORDER BY number") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(RevisionRound {
            id: r.get(0)?, number: r.get(1)?, name: r.get(2)?, color: r.get(3)?,
            underline: r.get::<_, i64>(4)? != 0, active: r.get::<_, i64>(5)? != 0,
            created_at: r.get(6)?, closed_at: r.get(7)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn active_revision_round(&self) -> Option<RevisionRound> {
        self.revision_rounds().into_iter().find(|r| r.active)
    }

    /// Start the next revision round (Revision N+1) and make it
    /// the active recording round. Previous rounds stay stored.
    pub fn start_revision_round(&mut self, name: &str, color: &str,
                                underline: bool) -> Result<RevisionRound> {
        self.ensure_writable("开启修订轮次")?;
        let number = self.revision_rounds().iter().map(|r| r.number).max().unwrap_or(0) + 1;
        self.conn.execute("UPDATE revision_rounds SET active=0 WHERE active=1", [])?;
        let round = RevisionRound {
            id: new_id("rev"), number,
            name: if name.trim().is_empty() { format!("Revision {number}") }
                  else { name.trim().into() },
            color: if color.trim().is_empty() { "#e5534b".into() } else { color.trim().into() },
            underline, active: true, created_at: now_secs(), closed_at: 0,
        };
        self.conn.execute(
            "INSERT INTO revision_rounds(id,number,name,color,underline,active,created_at,closed_at) \
             VALUES(?1,?2,?3,?4,?5,1,?6,0)",
            params![round.id, round.number, round.name, round.color,
                    round.underline as i64, round.created_at])?;
        self.log_activity(&format!("开启修订轮次 {}", round.name));
        self.touch();
        Ok(round)
    }

    pub fn close_revision_round(&mut self) -> Result<()> {
        self.ensure_writable("关闭修订轮次")?;
        self.conn.execute(
            "UPDATE revision_rounds SET active=0,closed_at=?1 WHERE active=1",
            params![now_secs()])?;
        self.touch();
        Ok(())
    }

    pub fn update_revision_display(&mut self, round_id: &str, color: &str,
                                   underline: bool) -> Result<()> {
        self.ensure_writable("修改修订显示")?;
        anyhow::ensure!(color.starts_with('#') && color.len() == 7,
            "修订颜色须为 #RRGGBB");
        let n = self.conn.execute(
            "UPDATE revision_rounds SET color=?1,underline=?2 WHERE id=?3",
            params![color, underline as i64, round_id])?;
        anyhow::ensure!(n > 0, "修订轮次不存在");
        Ok(())
    }

    /// Record one save into the active round (called from
    /// `write_scene_body`). No active round / no change = no-op.
    pub(crate) fn record_revision_if_active(&mut self, scene_id: &str,
                                            lang: &str, old: &str, new: &str) {
        if self.suppress_revision || old == new { return; }
        let Some(round) = self.active_revision_round() else { return };
        let Some((kind, start, end, old_text, new_text)) = diff_revision_op(old, new)
        else { return };
        let ctx_before: String = new[..start].chars().rev().take(24)
            .collect::<String>().chars().rev().collect();
        let ctx_after: String = new[end.min(new.len())..].chars().take(24).collect();
        let _ = self.conn.execute(
            "INSERT INTO revision_ops(id,round_id,scene_id,lang,kind,start,end,\
             old_text,new_text,anchor_hash,context_before,context_after,status,created_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,'pending',?13)",
            params![new_id("rop"), round.id, scene_id, lang, kind,
                    start as i64, end as i64, old_text, new_text,
                    content_hash(&new_text), ctx_before, ctx_after, now_secs()]);
    }

    pub fn revision_ops(&self, scene_id: Option<&str>) -> Vec<RevisionOp> {
        let rounds: std::collections::HashMap<String, i64> = self.revision_rounds()
            .into_iter().map(|r| (r.id, r.number)).collect();
        let sql = "SELECT id,round_id,scene_id,lang,kind,start,end,old_text,new_text,\
                   anchor_hash,context_before,context_after,status,created_at \
                   FROM revision_ops ORDER BY created_at, rowid";
        let Ok(mut stmt) = self.conn.prepare(sql) else { return Vec::new() };
        let rows = stmt.query_map([], |r| Ok(RevisionOp {
            id: r.get(0)?, round_id: r.get(1)?, scene_id: r.get(2)?,
            lang: r.get(3)?, kind: r.get(4)?, start: r.get(5)?, end: r.get(6)?,
            old_text: r.get(7)?, new_text: r.get(8)?, anchor_hash: r.get(9)?,
            context_before: r.get(10)?, context_after: r.get(11)?,
            status: r.get(12)?, created_at: r.get(13)?,
            round_number: 0, stale: false,
        }));
        let mut out: Vec<RevisionOp> = match rows {
            Ok(it) => it.flatten().collect(), Err(_) => Vec::new(),
        };
        out.retain(|o| scene_id.map(|s| o.scene_id == s).unwrap_or(true));
        for op in &mut out {
            op.round_number = rounds.get(&op.round_id).copied().unwrap_or(0);
            let body = self.read_scene_body(&op.scene_id, &op.lang);
            let (s, e) = (op.start.max(0) as usize, op.end.max(0) as usize);
            op.stale = !(s <= e && e <= body.len()
                && body.is_char_boundary(s) && body.is_char_boundary(e)
                && &body[s..e] == op.new_text.as_str()
                && content_hash(&op.new_text) == op.anchor_hash);
        }
        out
    }

    /// Accept one op (keeps current text, marks accepted).
    pub fn accept_revision_op(&mut self, op_id: &str) -> Result<()> {
        self.ensure_writable("接受修订")?;
        let n = self.conn.execute(
            "UPDATE revision_ops SET status='accepted' WHERE id=?1 AND status='pending'",
            params![op_id])?;
        anyhow::ensure!(n > 0, "修订不存在或已处理");
        Ok(())
    }

    /// Reject one op: revert its span to old_text. Refuses when
    /// the anchor drifted (never splice at a stale offset).
    pub fn reject_revision_op(&mut self, op_id: &str) -> Result<()> {
        self.ensure_writable("拒绝修订")?;
        let op = self.revision_ops(None).into_iter().find(|o| o.id == op_id)
            .ok_or_else(|| anyhow::anyhow!("修订不存在"))?;
        anyhow::ensure!(op.status == "pending", "该修订已处理");
        anyhow::ensure!(!op.stale,
            "锚点已失效（正文后续改动），拒绝回退以免错位；请先重新定位");
        let body = self.read_scene_body(&op.scene_id, &op.lang);
        let mut new_body = body.clone();
        new_body.replace_range(op.start as usize..op.end as usize, &op.old_text);
        self.suppress_revision = true;
        let r = self.write_scene_body(&op.scene_id, &op.lang, &new_body);
        self.suppress_revision = false;
        r?;
        self.conn.execute("UPDATE revision_ops SET status='rejected' WHERE id=?1",
                          params![op_id])?;
        Ok(())
    }

    /// Accept all pending ops (export "接受全部修订" companion).
    pub fn accept_all_revisions(&mut self) -> Result<usize> {
        self.ensure_writable("接受全部修订")?;
        let n = self.conn.execute(
            "UPDATE revision_ops SET status='accepted' WHERE status='pending'", [])?;
        Ok(n)
    }

    /// Re-locate a stale op by unique anchor search.
    pub fn relocate_revision_op(&mut self, op_id: &str) -> Result<(usize, usize)> {
        self.ensure_writable("重新定位修订锚点")?;
        let op = self.revision_ops(None).into_iter().find(|o| o.id == op_id)
            .ok_or_else(|| anyhow::anyhow!("修订不存在"))?;
        let body = self.read_scene_body(&op.scene_id, &op.lang);
        let anchor = if op.new_text.is_empty() { &op.context_before } else { &op.new_text };
        let (s, e) = relocate_anchor(&body, anchor)
            .ok_or_else(|| anyhow::anyhow!(
                "无法唯一定位锚点（不存在或多处相同），保持失效标注"))?;
        let (s, e) = if op.new_text.is_empty() { (e, e) } else { (s, e) };
        self.conn.execute("UPDATE revision_ops SET start=?1,end=?2 WHERE id=?3",
                          params![s as i64, e as i64, op_id])?;
        Ok((s, e))
    }

    /// Body text for export under a revision mode
    /// (final / show / accept — accept == final text).
    pub fn revision_export_text(&self, scene_id: &str, lang: &str, mode: &str) -> String {
        let body = self.read_scene_body(scene_id, lang);
        if mode != "show" { return body; }
        let ops: Vec<RevisionOp> = self.revision_ops(Some(scene_id))
            .into_iter().filter(|o| o.lang == lang).collect();
        render_revision_text(&body, &ops, mode)
    }

    // ---- R-14 annotation threads ----

    pub fn annotation_threads(&self, scene_id: Option<&str>) -> Vec<AnnotationThread> {
        let chapters = self.chapters();
        let scenes = self.all_scenes();
        let mut out = Vec::new();
        for sc in &scenes {
            if let Some(sid) = scene_id { if sc.id != sid { continue; } }
            for ann in self.annotations(&sc.id) {
                let (status, author) = self.conn.query_row(
                    "SELECT COALESCE(status,'open'),COALESCE(author,'') \
                     FROM annotations WHERE id=?1",
                    params![ann.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                    .unwrap_or_else(|_| ("open".into(), String::new()));
                let replies = self.annotation_replies(&ann.id);
                let ch = chapters.iter().find(|c| c.id == sc.chapter_id);
                out.push(AnnotationThread {
                    annotation: ann, status, author,
                    chapter_id: sc.chapter_id.clone(),
                    chapter_title: ch.map(|c| c.title.clone()).unwrap_or_default(),
                    scene_title: sc.title.clone(), replies,
                });
            }
        }
        out
    }

    pub fn annotation_replies(&self, annotation_id: &str) -> Vec<AnnotationReply> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,annotation_id,author,body,created_at FROM annotation_replies \
             WHERE annotation_id=?1 ORDER BY created_at, rowid") else { return Vec::new() };
        match stmt.query_map(params![annotation_id], |r| Ok(AnnotationReply {
            id: r.get(0)?, annotation_id: r.get(1)?, author: r.get(2)?,
            body: r.get(3)?, created_at: r.get(4)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn reply_annotation(&mut self, annotation_id: &str, author: &str,
                            body: &str) -> Result<AnnotationReply> {
        self.ensure_writable("回复批注")?;
        anyhow::ensure!(!body.trim().is_empty(), "回复内容不能为空");
        let reply = AnnotationReply {
            id: new_id("arep"), annotation_id: annotation_id.into(),
            author: author.trim().into(), body: body.trim().into(),
            created_at: now_secs(),
        };
        self.conn.execute(
            "INSERT INTO annotation_replies(id,annotation_id,author,body,created_at) \
             VALUES(?1,?2,?3,?4,?5)",
            params![reply.id, reply.annotation_id, reply.author, reply.body,
                    reply.created_at])?;
        self.touch();
        Ok(reply)
    }

    pub fn set_annotation_status(&mut self, annotation_id: &str,
                                 status: &str, author: &str) -> Result<()> {
        self.ensure_writable("修改批注状态")?;
        anyhow::ensure!(ANNOTATION_STATUSES.contains(&status),
            "批注状态须为 open/resolved/wont-fix");
        let n = self.conn.execute(
            "UPDATE annotations SET status=?1,author=?2,updated_at=?3 WHERE id=?4",
            params![status, author.trim(), now_secs(), annotation_id])?;
        anyhow::ensure!(n > 0, "批注不存在");
        Ok(())
    }

    /// (scope label, open, resolved, wont-fix) rows: project,
    /// per chapter, per scene (only scopes with annotations).
    pub fn annotation_summary(&self) -> Vec<(String, usize, usize, usize)> {
        let threads = self.annotation_threads(None);
        let mut rows: Vec<(String, usize, usize, usize)> = Vec::new();
        let mut bump = |rows: &mut Vec<(String, usize, usize, usize)>,
                        label: String, status: &str| {
            let row = match rows.iter_mut().find(|r| r.0 == label) {
                Some(r) => r,
                None => { rows.push((label, 0, 0, 0)); rows.last_mut().unwrap() }
            };
            match status { "resolved" => row.2 += 1, "wont-fix" => row.3 += 1, _ => row.1 += 1 }
        };
        for t in &threads {
            bump(&mut rows, "整个项目".into(), &t.status);
            bump(&mut rows, format!("章 · {}", t.chapter_title), &t.status);
            bump(&mut rows, format!("场景 · {} / {}", t.chapter_title, t.scene_title), &t.status);
        }
        rows
    }

    pub fn annotation_review_report(&self) -> String {
        let mut out = format!("# 审阅报告 · 《{}》\n\n", self.meta.name);
        for (label, open, resolved, wont) in self.annotation_summary() {
            out.push_str(&format!("- {label}：待处理 {open} · 已解决 {resolved} · 不处理 {wont}\n"));
        }
        out.push('\n');
        for t in self.annotation_threads(None) {
            out.push_str(&format!(
                "## {} / {} · {}（{}）\n\n> {}\n\n{}{}\n",
                t.chapter_title, t.scene_title,
                annotation_status_label(&t.status),
                if t.annotation.stale { "锚点失效" } else { "锚点有效" },
                t.annotation.quote, t.annotation.note,
                if t.author.is_empty() { String::new() }
                else { format!("（{}）", t.author) }));
            for r in &t.replies {
                out.push_str(&format!("- 回复{}：{}\n",
                    if r.author.is_empty() { String::new() }
                    else { format!("（{}）", r.author) }, r.body));
            }
            out.push('\n');
        }
        out
    }

    pub fn export_annotation_report(&mut self) -> Result<std::path::PathBuf> {
        self.ensure_writable("导出审阅报告")?;
        let dir = self.dir.join("Exports");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}-审阅报告.md", slugify(&self.meta.name)));
        atomic_write(&path, self.annotation_review_report().as_bytes())?;
        Ok(path)
    }

    pub fn relocate_annotation(&mut self, annotation_id: &str) -> Result<(usize, usize)> {
        self.ensure_writable("重新定位批注")?;
        let thread = self.annotation_threads(None).into_iter()
            .find(|t| t.annotation.id == annotation_id)
            .ok_or_else(|| anyhow::anyhow!("批注不存在"))?;
        let body = self.read_scene_body(&thread.annotation.scene_id,
                                        &thread.annotation.lang);
        let (s, e) = relocate_anchor(&body, &thread.annotation.quote)
            .ok_or_else(|| anyhow::anyhow!("无法唯一定位批注引文，保持失效标注"))?;
        self.conn.execute(
            "UPDATE annotations SET start=?1,end=?2,anchor_hash=?3,updated_at=?4 WHERE id=?5",
            params![s as i64, e as i64, content_hash(&thread.annotation.quote),
                    now_secs(), annotation_id])?;
        Ok((s, e))
    }

    // ---- R-14 footnotes ----

    /// Footnotes of a scene: SQLite rows merged with definitions
    /// found in the Markdown (hand-written `[^n]:` lines appear
    /// in the sidebar too; DB kind wins for known labels).
    pub fn footnotes(&self, scene_id: &str, lang: &str) -> Vec<Footnote> {
        let mut out: Vec<Footnote> = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,lang,label,body,kind,sort FROM footnotes \
             WHERE scene_id=?1 AND lang=?2 ORDER BY sort, label") {
            if let Ok(it) = stmt.query_map(params![scene_id, lang], |r| Ok(Footnote {
                id: r.get(0)?, scene_id: r.get(1)?, lang: r.get(2)?,
                label: r.get(3)?, body: r.get(4)?, kind: r.get(5)?, sort: r.get(6)?,
            })) { out = it.flatten().collect(); }
        }
        let body = self.read_scene_body(scene_id, lang);
        for (label, def) in parse_footnote_defs(&body) {
            match out.iter_mut().find(|f| f.label == label) {
                Some(f) => f.body = def, // Markdown definition is truth
                None => out.push(Footnote {
                    id: String::new(), scene_id: scene_id.into(), lang: lang.into(),
                    label, body: def, kind: "footnote".into(), sort: 999,
                }),
            }
        }
        out
    }

    /// Insert a footnote/endnote marker at `offset` in the body
    /// and its definition; mirrors the row in SQLite.
    pub fn insert_footnote(&mut self, scene_id: &str, lang: &str, offset: usize,
                           def: &str, kind: &str) -> Result<Footnote> {
        self.ensure_writable("插入脚注")?;
        anyhow::ensure!(matches!(kind, "footnote" | "endnote"),
            "脚注类型须为 footnote/endnote");
        let body = self.read_scene_body(scene_id, lang);
        let existing: Vec<String> = parse_footnote_defs(&body)
            .into_iter().map(|(l, _)| l).collect();
        let mut n = 1usize;
        while existing.iter().any(|l| l == &n.to_string())
            || body.contains(&format!("[^{n}]")) { n += 1; }
        let label = n.to_string();
        let new_body = insert_footnote_marker(&body, offset, &label, def.trim());
        self.write_scene_body(scene_id, lang, &new_body)?;
        let note = Footnote {
            id: new_id("fn"), scene_id: scene_id.into(), lang: lang.into(),
            label, body: def.trim().into(), kind: kind.into(), sort: n as i64,
        };
        self.conn.execute(
            "INSERT INTO footnotes(id,scene_id,lang,label,body,kind,sort,created_at,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)",
            params![note.id, note.scene_id, note.lang, note.label, note.body,
                    note.kind, note.sort, now_secs()])?;
        Ok(note)
    }

    pub fn update_footnote(&mut self, scene_id: &str, lang: &str, label: &str,
                           def: &str, kind: &str) -> Result<()> {
        self.ensure_writable("编辑脚注")?;
        anyhow::ensure!(matches!(kind, "footnote" | "endnote"),
            "脚注类型须为 footnote/endnote");
        let body = self.read_scene_body(scene_id, lang);
        let new_body = set_footnote_def(&body, label, def.trim());
        if new_body != body { self.write_scene_body(scene_id, lang, &new_body)?; }
        let n = self.conn.execute(
            "UPDATE footnotes SET body=?1,kind=?2,updated_at=?3 \
             WHERE scene_id=?4 AND lang=?5 AND label=?6",
            params![def.trim(), kind, now_secs(), scene_id, lang, label])?;
        if n == 0 {
            self.conn.execute(
                "INSERT INTO footnotes(id,scene_id,lang,label,body,kind,sort,created_at,updated_at) \
                 VALUES(?1,?2,?3,?4,?5,?6,0,?7,?7)",
                params![new_id("fn"), scene_id, lang, label, def.trim(), kind, now_secs()])?;
        }
        Ok(())
    }

    pub fn delete_footnote(&mut self, scene_id: &str, lang: &str,
                           label: &str) -> Result<()> {
        self.ensure_writable("删除脚注")?;
        let body = self.read_scene_body(scene_id, lang);
        let new_body = remove_footnote(&body, label);
        if new_body != body { self.write_scene_body(scene_id, lang, &new_body)?; }
        self.conn.execute(
            "DELETE FROM footnotes WHERE scene_id=?1 AND lang=?2 AND label=?3",
            params![scene_id, lang, label])?;
        Ok(())
    }

    // ---- R-15 find & replace ----

    pub fn find_matches(&self, q: &FindQuery, scene_id: Option<&str>,
                        chapter_id: Option<&str>) -> Result<Vec<FindMatch>> {
        build_find_regex(q)?; // validate early with a clear error
        let langs: Vec<&str> = match q.lang.as_str() {
            "en" => vec!["en"], "both" => vec!["zh", "en"], _ => vec!["zh"],
        };
        let mut out = Vec::new();
        for ch in self.chapters() {
            if q.scope == "chapter" {
                if let Some(cid) = chapter_id { if ch.id != cid { continue; } }
            }
            for sc in self.scenes(&ch.id) {
                if q.scope == "scene" {
                    if let Some(sid) = scene_id { if sc.id != sid { continue; } }
                }
                for lang in &langs {
                    let body = self.read_scene_body(&sc.id, lang);
                    if body.is_empty() { continue; }
                    for (start, end, matched) in find_in_text(&body, q)? {
                        let para_idx = body[..start].matches("\n\n").count() + 1;
                        let para_start = body[..start].rfind("\n\n")
                            .map(|i| i + 2).unwrap_or(0);
                        let para_end = body[start..].find("\n\n")
                            .map(|i| start + i).unwrap_or(body.len());
                        let context = snippet(&body[para_start..para_end], 90);
                        out.push(FindMatch {
                            chapter_id: ch.id.clone(), chapter_title: ch.title.clone(),
                            scene_id: sc.id.clone(), scene_title: sc.title.clone(),
                            lang: lang.to_string(), start, end, matched,
                            context, paragraph: para_idx,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Apply replacements for the selected match keys (empty =
    /// all matches). Snapshots every touched scene first and
    /// records a rollback payload. Drifted matches are skipped.
    pub fn apply_replace(&mut self, q: &FindQuery, replacement: &str,
                         matches: &[FindMatch],
                         selected_keys: &[String]) -> Result<ReplaceReport> {
        self.ensure_writable("项目级替换")?;
        let chosen: Vec<&FindMatch> = matches.iter()
            .filter(|m| selected_keys.is_empty() || selected_keys.contains(&m.key()))
            .collect();
        anyhow::ensure!(!chosen.is_empty(), "没有选中的匹配项");
        // group by (scene, lang), descending offsets
        let mut groups: Vec<((String, String), Vec<&FindMatch>)> = Vec::new();
        for m in chosen {
            let key = (m.scene_id.clone(), m.lang.clone());
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(m),
                None => groups.push((key, vec![m])),
            }
        }
        let mut payload: Vec<serde_json::Value> = Vec::new();
        let (mut replaced, mut skipped) = (0usize, 0usize);
        for ((scene_id, lang), mut ms) in groups {
            ms.sort_by_key(|m| std::cmp::Reverse(m.start));
            let before = self.read_scene_body(&scene_id, &lang);
            let mut body = before.clone();
            let mut scene_replaced = 0usize;
            for m in &ms {
                if m.end <= body.len() && body.is_char_boundary(m.start)
                    && body.is_char_boundary(m.end)
                    && &body[m.start..m.end] == m.matched.as_str() {
                    let rep = replacement_for(q, replacement, &m.matched)?;
                    body.replace_range(m.start..m.end, &rep);
                    scene_replaced += 1;
                } else {
                    skipped += 1; // drifted since preview: never guess
                }
            }
            if scene_replaced == 0 { continue; }
            // snapshot BEFORE writing (rollback path 1) …
            let _ = self.insert_version(&scene_id, &lang, &before,
                                         "项目级替换前快照");
            payload.push(serde_json::json!({
                "scene_id": scene_id, "lang": lang, "before": before,
            }));
            self.write_scene_body(&scene_id, &lang, &body)?;
            replaced += scene_replaced;
        }
        let op_id = new_id("rep");
        let description = format!("查找替换「{}」→「{}」（{replaced} 处）",
                                  snippet(&q.pattern, 24), snippet(replacement, 24));
        self.conn.execute(
            "INSERT INTO replace_ops(id,created_at,description,payload,undone) \
             VALUES(?1,?2,?3,?4,0)",
            params![op_id, now_secs(), description,
                    serde_json::to_string(&payload)?])?;
        self.log_activity(&description);
        Ok(ReplaceReport {
            op_id, replaced, skipped_drift: skipped,
            scenes_touched: payload.len(),
            message: format!("已替换 {replaced} 处（{} 个场景），跳过漂移 {skipped} 处；替换前已快照，可回滚",
                             payload.len()),
        })
    }

    pub fn rollback_replace(&mut self, op_id: &str) -> Result<usize> {
        self.ensure_writable("回滚项目级替换")?;
        let (payload, undone): (String, i64) = self.conn.query_row(
            "SELECT payload,undone FROM replace_ops WHERE id=?1",
            params![op_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| anyhow::anyhow!("替换记录不存在"))?;
        anyhow::ensure!(undone == 0, "该替换已回滚过");
        let items: Vec<serde_json::Value> = serde_json::from_str(&payload)?;
        let mut n = 0usize;
        for item in &items {
            let (Some(scene_id), Some(lang), Some(before)) = (
                item.get("scene_id").and_then(|v| v.as_str()),
                item.get("lang").and_then(|v| v.as_str()),
                item.get("before").and_then(|v| v.as_str()),
            ) else { continue };
            let current = self.read_scene_body(scene_id, lang);
            let _ = self.insert_version(scene_id, lang, &current, "替换回滚前快照");
            self.write_scene_body(scene_id, lang, before)?;
            n += 1;
        }
        self.conn.execute("UPDATE replace_ops SET undone=1 WHERE id=?1",
                          params![op_id])?;
        Ok(n)
    }

    pub fn replace_ops(&self) -> Vec<(String, i64, String, bool)> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,created_at,description,undone FROM replace_ops \
             ORDER BY created_at DESC, rowid DESC LIMIT 30") else { return Vec::new() };
        match stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?, r.get::<_, i64>(3)? != 0))) {
            Ok(it) => it.flatten().collect(), Err(_) => Vec::new(),
        }
    }

    /// Save a search as a smart collection: the query is stored
    /// in project_config and a manual collection of the matched
    /// scenes is created (re-running the search refreshes it via
    /// `refresh_saved_search`).
    pub fn save_search_as_collection(&mut self, name: &str, q: &FindQuery,
                                     matches: &[FindMatch]) -> Result<String> {
        self.ensure_writable("保存搜索为集合")?;
        let col = self.create_collection(name, "manual", &[])?;
        let mut seen: Vec<String> = Vec::new();
        for m in matches {
            if !seen.contains(&m.scene_id) {
                seen.push(m.scene_id.clone());
                let _ = self.collection_add(&col.id, "scene", &m.scene_id);
            }
        }
        let key = format!("saved_search:{}", col.id);
        self.project_config_set(&key, &serde_json::to_string(q)?)?;
        Ok(col.id)
    }

    pub fn saved_searches(&self) -> Vec<(String, String, FindQuery)> {
        // (collection id, name, query)
        let mut out = Vec::new();
        for col in self.collections() {
            if let Some(json) = self.project_config_get(&format!("saved_search:{}", col.id)) {
                if let Ok(q) = serde_json::from_str::<FindQuery>(&json) {
                    out.push((col.id, col.name, q));
                }
            }
        }
        out
    }

    // ---- R-16 styles / count config ----

    pub fn style_set(&self) -> StyleSet {
        let mut set: StyleSet = self.project_config_get("style_set")
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        set.sanitize();
        set
    }

    pub fn save_style_set(&mut self, set: &StyleSet) -> Result<()> {
        self.ensure_writable("保存样式集")?;
        let mut set = set.clone();
        set.sanitize();
        self.project_config_set("style_set", &serde_json::to_string(&set)?)
    }

    pub fn word_count_config(&self) -> WordCountConfig {
        self.project_config_get("word_count_config")
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default()
    }

    pub fn save_word_count_config(&mut self, cfg: &WordCountConfig) -> Result<()> {
        self.ensure_writable("保存字数统计口径")?;
        self.project_config_set("word_count_config", &serde_json::to_string(cfg)?)
    }

    /// Project word total under the configured口径. Export
    /// preview/manifest use the same function, so the numbers
    /// agree (R-16 acceptance).
    pub fn total_words_cfg(&self) -> usize {
        let cfg = self.word_count_config();
        self.all_scenes().iter().map(|sc| {
            count_words_cfg(&self.read_scene_body(&sc.id, "zh"), &cfg)
                + count_words_cfg(&self.read_scene_body(&sc.id, "en"), &cfg)
        }).sum()
    }

    /// Apply punctuation normalisation to one scene (snapshot
    /// first). Preview via `normalize_punctuation` before this.
    pub fn apply_punctuation_normalize(&mut self, scene_id: &str,
                                       lang: &str) -> Result<PunctReport> {
        self.ensure_writable("规范化标点")?;
        let body = self.read_scene_body(scene_id, lang);
        let report = normalize_punctuation(&body);
        if report.normalized != body {
            let _ = self.insert_version(scene_id, lang, &body, "标点规范化前快照");
            self.write_scene_body(scene_id, lang, &report.normalized)?;
        }
        Ok(report)
    }

    // ---- R-18 goals & history ----

    pub(crate) fn record_writing_event(&mut self, scene_id: &str, lang: &str,
                                       old: &str, new: &str) {
        let cfg = self.word_count_config();
        let delta = count_words_cfg(new, &cfg) as i64
            - count_words_cfg(old, &cfg) as i64;
        if delta == 0 { return; }
        let _ = self.conn.execute(
            "INSERT INTO writing_events(id,scene_id,lang,delta_words,total_words,at,source) \
             VALUES(?1,?2,?3,?4,?5,?6,'save')",
            params![new_id("wev"), scene_id, lang, delta,
                    count_words_cfg(new, &cfg) as i64, now_secs()]);
    }

    pub fn set_goal(&mut self, goal: &WritingGoal) -> Result<()> {
        self.ensure_writable("保存写作目标")?;
        anyhow::ensure!(matches!(goal.kind.as_str(),
            "project" | "chapter" | "scene" | "session" | "daily"),
            "目标类型未知");
        anyhow::ensure!(goal.target >= 0, "目标字数不能为负");
        self.conn.execute(
            "INSERT INTO writing_goals(kind,scope_id,target,deadline,paused,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(kind,scope_id) DO UPDATE SET \
             target=?3,deadline=?4,paused=?5,updated_at=?6",
            params![goal.kind, goal.scope_id, goal.target, goal.deadline,
                    goal.paused as i64, now_secs()])?;
        // Keep the long-standing fields in sync.
        match goal.kind.as_str() {
            "project" => { self.meta.target_words = goal.target; self.save_meta()?; }
            "scene" => {
                let mut meta = self.entity_meta("scene", &goal.scope_id);
                meta.target_words = goal.target;
                self.save_entity_meta(&meta)?;
            }
            "chapter" => {
                let _ = self.conn.execute(
                    "UPDATE chapters SET target_words=?1 WHERE id=?2",
                    params![goal.target, goal.scope_id]);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn goals(&self) -> Vec<WritingGoal> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT kind,scope_id,target,deadline,paused FROM writing_goals") else {
            return Vec::new() };
        match stmt.query_map([], |r| Ok(WritingGoal {
            kind: r.get(0)?, scope_id: r.get(1)?, target: r.get(2)?,
            deadline: r.get(3)?, paused: r.get::<_, i64>(4)? != 0,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn goal(&self, kind: &str, scope_id: &str) -> Option<WritingGoal> {
        self.goals().into_iter()
            .find(|g| g.kind == kind && g.scope_id == scope_id)
            .or_else(|| match kind {
                "project" if self.meta.target_words > 0 => Some(WritingGoal {
                    kind: kind.into(), scope_id: String::new(),
                    target: self.meta.target_words, deadline: 0, paused: false,
                }),
                "scene" => {
                    let t = self.entity_meta("scene", scope_id).target_words;
                    (t > 0).then(|| WritingGoal {
                        kind: kind.into(), scope_id: scope_id.into(),
                        target: t, deadline: 0, paused: false,
                    })
                }
                _ => None,
            })
    }

    /// Words written since `since_secs` (exact口径, writing_events).
    pub fn words_since(&self, since_secs: i64) -> i64 {
        self.conn.query_row(
            "SELECT COALESCE(SUM(delta_words),0) FROM writing_events WHERE at>=?1",
            params![since_secs], |r| r.get::<_, i64>(0)).unwrap_or(0)
    }

    pub fn today_words(&self) -> i64 {
        let now = now_secs();
        let day_start = now - (now + 8 * 3600).rem_euclid(86400);
        self.words_since(day_start).max(0)
    }

    /// Recent daily pace (exact events, last 7 days with data).
    pub fn daily_pace(&self) -> f64 {
        let days = self.writing_history(14);
        let active: Vec<i64> = days.iter().filter(|d| d.has_exact)
            .map(|d| d.exact_words.max(0)).collect();
        if active.is_empty() { return 0.0; }
        active.iter().sum::<i64>() as f64 / active.len() as f64
    }

    pub fn goal_progresses(&self, session_start_secs: i64,
                           session_start_words: i64) -> Vec<GoalProgress> {
        let pace = self.daily_pace();
        let now = now_secs();
        let mut out = Vec::new();
        if let Some(g) = self.goal("project", "") {
            out.push(goal_progress("project", "项目目标", g.target,
                self.total_words_cfg() as i64, g.paused, pace, now));
        }
        for ch in self.chapters() {
            let target = self.goal("chapter", &ch.id).map(|g| g.target)
                .unwrap_or_else(|| self.conn.query_row(
                    "SELECT COALESCE(target_words,0) FROM chapters WHERE id=?1",
                    params![ch.id], |r| r.get::<_, i64>(0)).unwrap_or(0));
            if target > 0 {
                let cfg = self.word_count_config();
                let current: usize = self.scenes(&ch.id).iter().map(|sc|
                    count_words_cfg(&self.read_scene_body(&sc.id, "zh"), &cfg)).sum();
                let paused = self.goal("chapter", &ch.id).map(|g| g.paused).unwrap_or(false);
                out.push(goal_progress("chapter", &format!("章 · {}", ch.title),
                    target, current as i64, paused, pace, now));
            }
        }
        if let Some(g) = self.goal("daily", "") {
            out.push(goal_progress("daily", "今日目标", g.target,
                self.today_words(), g.paused, pace, now));
        }
        if let Some(g) = self.goal("session", "") {
            let current = if session_start_secs > 0 {
                self.words_since(session_start_secs).max(0)
            } else {
                (self.total_words_cfg() as i64 - session_start_words).max(0)
            };
            out.push(goal_progress("session", "会话目标", g.target,
                current, g.paused, pace, now));
        }
        out
    }

    /// Writing history for the last `days` days (oldest first),
    /// exact (writing_events) and snapshot-approx口径 side by
    /// side. Days without data are present with has_* = false —
    /// the UI shows them as empty, never interpolated.
    pub fn writing_history(&self, days: usize) -> Vec<HistoryDay> {
        let now = now_secs();
        let today_start = now - (now + 8 * 3600).rem_euclid(86400);
        let mut exact: std::collections::HashMap<String, i64> = Default::default();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT at,delta_words FROM writing_events ORDER BY at") {
            if let Ok(it) = stmt.query_map([], |r| Ok((
                r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
                for (at, delta) in it.flatten() {
                    *exact.entry(format_time(at)[..10].to_string()).or_insert(0) += delta;
                }
            }
        }
        let approx: std::collections::HashMap<String, usize> =
            self.detailed_stats().daily_words.into_iter().collect();
        (0..days).map(|i| {
            let day_secs = today_start - ((days - 1 - i) as i64) * 86400;
            let date = format_time(day_secs + 3600)[..10].to_string();
            HistoryDay {
                exact_words: exact.get(&date).copied().unwrap_or(0),
                approx_words: approx.get(&date).copied().unwrap_or(0),
                has_exact: exact.contains_key(&date),
                has_approx: approx.contains_key(&date),
                date,
            }
        }).collect()
    }

    // ---- foreshadow marks (R-25 rule input) ----

    pub fn foreshadow_marks(&self) -> Vec<ForeshadowMark> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id,scene_id,label,status,note FROM foreshadow_marks \
             ORDER BY created_at") else { return Vec::new() };
        match stmt.query_map([], |r| Ok(ForeshadowMark {
            id: r.get(0)?, scene_id: r.get(1)?, label: r.get(2)?,
            status: r.get(3)?, note: r.get(4)?,
        })) { Ok(it) => it.flatten().collect(), Err(_) => Vec::new() }
    }

    pub fn add_foreshadow_mark(&mut self, scene_id: &str, label: &str,
                               note: &str) -> Result<ForeshadowMark> {
        self.ensure_writable("标记伏笔")?;
        anyhow::ensure!(!label.trim().is_empty(), "伏笔名称不能为空");
        let mark = ForeshadowMark {
            id: new_id("fore"), scene_id: scene_id.into(),
            label: label.trim().into(), status: "open".into(), note: note.into(),
        };
        self.conn.execute(
            "INSERT INTO foreshadow_marks(id,scene_id,label,status,note,created_at,updated_at) \
             VALUES(?1,?2,?3,'open',?4,?5,?5)",
            params![mark.id, mark.scene_id, mark.label, mark.note, now_secs()])?;
        Ok(mark)
    }

    pub fn set_foreshadow_status(&mut self, id: &str, status: &str) -> Result<()> {
        self.ensure_writable("修改伏笔状态")?;
        anyhow::ensure!(matches!(status, "open" | "resolved"),
            "伏笔状态须为 open/resolved");
        let n = self.conn.execute(
            "UPDATE foreshadow_marks SET status=?1,updated_at=?2 WHERE id=?3",
            params![status, now_secs(), id])?;
        anyhow::ensure!(n > 0, "伏笔标记不存在");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn project_with_scene(tag: &str, body: &str) -> (PathBuf, Project, String, String) {
        let root = temp_root(tag);
        let mut p = Project::create(&root, "编辑深度", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", body).unwrap();
        (root, p, ch.id, sc.id)
    }

    #[test]
    fn revision_rounds_record_export_and_reject() {
        let (root, mut p, _ch, sid) = project_with_scene("rev", "林晚舟站在防波堤。");
        // no active round: edits are not recorded
        p.write_scene_body(&sid, "zh", "林晚舟站在防波堤上。").unwrap();
        assert!(p.revision_ops(None).is_empty());
        let r1 = p.start_revision_round("", "#ff0000", true).unwrap();
        assert_eq!(r1.number, 1);
        p.write_scene_body(&sid, "zh", "林晚舟站在防波堤上，望着灯塔。").unwrap(); // add
        p.write_scene_body(&sid, "zh", "林晚舟站在防波堤上，望着雾港灯塔。").unwrap(); // add
        let ops = p.revision_ops(Some(&sid));
        assert_eq!(ops.len(), 2);
        assert!(ops.iter().all(|o| o.kind == "add"));
        assert!(!ops[1].stale); // ops[0] anchor was split by ops[1] insertion: stale is correct
        // markdown itself carries no revision metadata
        let body = p.read_scene_body(&sid, "zh");
        assert!(!body.contains("Revision") && !body.contains("【+"));
        // show-revisions export inlines marks; final is clean
        let shown = p.revision_export_text(&sid, "zh", "show");
        assert!(shown.contains("【+"), "{shown}");
        assert_eq!(p.revision_export_text(&sid, "zh", "final"), body);
        // reject the last op reverts exactly that span
        p.reject_revision_op(&ops[1].id).unwrap();
        assert_eq!(p.read_scene_body(&sid, "zh"), "林晚舟站在防波堤上，望着灯塔。");
        // round 2 + accept all
        p.close_revision_round().unwrap();
        let r2 = p.start_revision_round("二稿", "#00ff00", false).unwrap();
        assert_eq!(r2.number, 2);
        p.write_scene_body(&sid, "zh", "林晚舟立在防波堤上，望着灯塔。").unwrap();
        let ops = p.revision_ops(Some(&sid));
        assert!(ops.iter().any(|o| o.round_number == 2 && o.kind == "replace"));
        assert!(p.accept_all_revisions().unwrap() >= 2);
        assert!(p.revision_ops(None).iter()
            .all(|o| o.status != "pending"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn revision_anchor_stale_and_relocate() {
        let (root, mut p, _ch, sid) = project_with_scene("rev-stale", "雾散了。船靠岸。");
        p.start_revision_round("", "", true).unwrap();
        p.write_scene_body(&sid, "zh", "雾散了。船靠岸。灯塔亮了。").unwrap();
        let op = p.revision_ops(Some(&sid))[0].clone();
        assert!(!op.stale);
        // prepend text outside a round: anchor offset drifts
        p.close_revision_round().unwrap();
        p.write_scene_body(&sid, "zh", "清晨，雾散了。船靠岸。灯塔亮了。").unwrap();
        let op = p.revision_ops(Some(&sid))[0].clone();
        assert!(op.stale, "drifted anchor must be flagged");
        // reject refuses while stale; relocate finds unique anchor
        assert!(p.reject_revision_op(&op.id).is_err());
        let (s, _e) = p.relocate_revision_op(&op.id).unwrap();
        assert!(s > 0);
        assert!(!p.revision_ops(Some(&sid))[0].stale);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn annotation_threads_status_summary_report() {
        let (root, mut p, _ch, sid) = project_with_scene("ann-thread", "林晚舟望着灯塔，雾从海面漫过来。");
        let body = p.read_scene_body(&sid, "zh");
        let start = body.find("灯塔").unwrap();
        let ann = p.add_annotation(&sid, "zh", start, start + "灯塔".len(),
                                   "意象呼应").unwrap();
        p.reply_annotation(&ann.id, "编辑", "同意，保留。").unwrap();
        p.reply_annotation(&ann.id, "作者", "已调整后文。").unwrap();
        p.set_annotation_status(&ann.id, "resolved", "编辑").unwrap();
        assert!(p.set_annotation_status(&ann.id, "bogus", "").is_err());
        let threads = p.annotation_threads(Some(&sid));
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].status, "resolved");
        assert_eq!(threads[0].replies.len(), 2);
        let summary = p.annotation_summary();
        assert!(summary.iter().any(|r| r.0 == "整个项目" && r.2 == 1));
        let report = p.annotation_review_report();
        assert!(report.contains("审阅报告") && report.contains("意象呼应")
            && report.contains("同意，保留"));
        let path = p.export_annotation_report().unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn footnote_insert_edit_delete_roundtrip() {
        let (root, mut p, _ch, sid) = project_with_scene("footnote", "雾港的雾钟每夜敲响。");
        let body = p.read_scene_body(&sid, "zh");
        let off = body.find("。").unwrap();
        let note = p.insert_footnote(&sid, "zh", off, "雾钟为虚构设定。", "footnote").unwrap();
        assert_eq!(note.label, "1");
        let body = p.read_scene_body(&sid, "zh");
        assert!(body.contains("[^1]") && body.contains("[^1]: 雾钟为虚构设定。"), "{body}");
        let notes = p.footnotes(&sid, "zh");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].body, "雾钟为虚构设定。");
        p.update_footnote(&sid, "zh", "1", "雾钟每夜子时敲响。", "endnote").unwrap();
        assert!(p.read_scene_body(&sid, "zh").contains("[^1]: 雾钟每夜子时敲响。"));
        assert_eq!(p.footnotes(&sid, "zh")[0].kind, "endnote");
        p.delete_footnote(&sid, "zh", "1").unwrap();
        let body = p.read_scene_body(&sid, "zh");
        assert!(!body.contains("[^1]"), "{body}");
        assert!(p.footnotes(&sid, "zh").is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn find_replace_scopes_regex_options_preview_rollback() {
        let root = temp_root("find-replace");
        let mut p = Project::create(&root, "查找", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let s1 = p.add_scene(&ch.id, "一").unwrap();
        let s2 = p.add_scene(&ch.id, "二").unwrap();
        p.write_scene_body(&s1.id, "zh", "雾港的雾，雾港的灯。Fog Harbor fog.").unwrap();
        p.write_scene_body(&s2.id, "zh", "他回到雾港。雾，港！").unwrap();
        // literal project scope
        let q = FindQuery { pattern: "雾港".into(), ..Default::default() };
        let matches = p.find_matches(&q, None, None).unwrap();
        assert_eq!(matches.len(), 3);
        assert!(matches.iter().all(|m| !m.context.is_empty() && m.paragraph >= 1));
        // scene scope
        let q_scene = FindQuery { pattern: "雾港".into(), scope: "scene".into(),
                                  ..Default::default() };
        assert_eq!(p.find_matches(&q_scene, Some(&s1.id), None).unwrap().len(), 2);
        // ignore punctuation finds 雾，港 too
        let q_punct = FindQuery { pattern: "雾港".into(), ignore_punct: true,
                                  ..Default::default() };
        assert_eq!(p.find_matches(&q_punct, None, None).unwrap().len(), 4);
        // regex + case + whole word
        let q_re = FindQuery { pattern: r"fog".into(), regex: true,
                               case_sensitive: false, whole_word: true,
                               ..Default::default() };
        assert_eq!(p.find_matches(&q_re, None, None).unwrap().len(), 2);
        let q_case = FindQuery { case_sensitive: true, ..q_re.clone() };
        assert_eq!(p.find_matches(&q_case, None, None).unwrap().len(), 1);
        assert!(p.find_matches(&FindQuery { pattern: "(".into(), regex: true,
            ..Default::default() }, None, None).is_err());
        // preview then replace only selected (逐条确认)
        let first_key = matches[0].key();
        let report = p.apply_replace(&q, "雾屿", &matches, &[first_key]).unwrap();
        assert_eq!(report.replaced, 1);
        assert!(p.read_scene_body(&s1.id, "zh").starts_with("雾屿的雾，雾港的灯"));
        // replace all remaining, then rollback restores pre-replace bodies
        let matches2 = p.find_matches(&q, None, None).unwrap();
        let report2 = p.apply_replace(&q, "雾屿", &matches2, &[]).unwrap();
        assert_eq!(report2.replaced, 2);
        assert!(!p.read_scene_body(&s2.id, "zh").contains("雾港"));
        // snapshot exists for touched scene
        assert!(p.scene_versions(&s2.id, "zh").iter()
            .any(|v| v.note.contains("替换前快照")));
        p.rollback_replace(&report2.op_id).unwrap();
        assert!(p.read_scene_body(&s2.id, "zh").contains("雾港"));
        assert!(p.rollback_replace(&report2.op_id).is_err(), "double rollback refused");
        // save search as collection
        let col_id = p.save_search_as_collection("雾港出现", &q, &matches).unwrap();
        assert_eq!(p.collection_items(&col_id).len(), 2);
        assert_eq!(p.saved_searches().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn styles_classify_count_and_punctuation() {
        let (root, mut p, _ch, sid) = project_with_scene("styles",
            "他说...雾散了--船来了,真的吗?《雾港来信》「走吧」");
        let mut set = p.style_set();
        assert_eq!(set.styles.len(), 8);
        set.styles[0].font_size = 18.0;
        set.styles[0].align = "bogus".into();
        p.save_style_set(&set).unwrap();
        let loaded = p.style_set();
        assert_eq!(loaded.get("body").unwrap().font_size, 18.0);
        assert_eq!(loaded.get("body").unwrap().align, "left", "sanitized");
        // markdown untouched by style save
        assert!(p.read_scene_body(&sid, "zh").contains("他说..."));
        assert_eq!(classify_paragraph("# 第一章"), "chapter-title");
        assert_eq!(classify_paragraph("---"), "scene-separator");
        assert_eq!(classify_paragraph("> 题记\n> ——某人"), "epigraph");
        assert_eq!(classify_paragraph("> 引用文字"), "quote");
        assert_eq!(classify_paragraph("「走吧。」"), "dialogue");
        assert_eq!(classify_paragraph("【雾港 · 夜】"), "time-place");
        assert_eq!(classify_paragraph("[^1]: 注"), "note");
        assert_eq!(auto_pair_close('《'), Some('》'));
        assert_eq!(auto_pair_close('「'), Some('」'));
        // punctuation preview + apply (snapshotted)
        let report = normalize_punctuation(&p.read_scene_body(&sid, "zh"));
        assert!(report.normalized.contains("……") && report.normalized.contains("——"));
        assert!(report.normalized.contains("来了，真的吗？"), "{}", report.normalized);
        assert!(report.unpaired.is_empty(), "{:?}", report.unpaired);
        let applied = p.apply_punctuation_normalize(&sid, "zh").unwrap();
        assert!(!applied.changes.is_empty());
        assert!(p.scene_versions(&sid, "zh").iter()
            .any(|v| v.note.contains("标点规范化")));
        // word-count口径: default == legacy, punct optional
        let text = "雾港 fog harbor。";
        assert_eq!(count_words_cfg(text, &WordCountConfig::default()),
                   count_words(text));
        let with_punct = WordCountConfig { count_punct: true, ..Default::default() };
        assert_eq!(count_words_cfg(text, &with_punct), count_words(text) + 1);
        p.save_word_count_config(&with_punct).unwrap();
        assert_eq!(p.word_count_config(), with_punct);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn goals_history_exact_vs_approx_and_persistence() {
        let (root, mut p, ch_id, sid) = project_with_scene("goals", "雾港。");
        p.set_goal(&WritingGoal { kind: "project".into(), scope_id: String::new(),
            target: 1000, deadline: 0, paused: false }).unwrap();
        p.set_goal(&WritingGoal { kind: "chapter".into(), scope_id: ch_id.clone(),
            target: 500, deadline: 0, paused: false }).unwrap();
        p.set_goal(&WritingGoal { kind: "daily".into(), scope_id: String::new(),
            target: 300, deadline: 0, paused: false }).unwrap();
        p.set_goal(&WritingGoal { kind: "session".into(), scope_id: String::new(),
            target: 200, deadline: 0, paused: false }).unwrap();
        assert_eq!(p.meta.target_words, 1000, "project goal syncs meta");
        // writing more records exact events
        let before = p.today_words();
        p.write_scene_body(&sid, "zh", "雾港的雾从海面上漫过来，灯塔的光一明一灭。").unwrap();
        assert!(p.today_words() > before);
        let progresses = p.goal_progresses(now_secs() - 3600, 0);
        assert!(progresses.iter().any(|g| g.kind == "project" && g.target == 1000));
        assert!(progresses.iter().any(|g| g.kind == "chapter"));
        assert!(progresses.iter().any(|g| g.kind == "daily" && g.current > 0));
        assert!(progresses.iter().any(|g| g.kind == "session"));
        let history = p.writing_history(7);
        assert_eq!(history.len(), 7);
        assert!(history.last().unwrap().has_exact);
        assert!(!history[0].has_exact, "no data day stays empty, not fabricated");
        let grid = heatmap_levels(&history, true);
        assert_eq!(grid.len(), 1);
        assert_eq!(grid[0].len(), 7);
        // persistence across reopen
        let dir = p.dir.clone();
        drop(p);
        let p2 = Project::open(&dir).unwrap();
        assert_eq!(p2.goals().len(), 4);
        assert!(p2.today_words() > 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn editing_writes_rejected_when_read_only() {
        let (root, mut p, _ch, sid) = project_with_scene("edit-ro", "雾港。");
        let dir = p.dir.clone();
        let ann = {
            let body = p.read_scene_body(&sid, "zh");
            let s = body.find("雾港").unwrap();
            p.add_annotation(&sid, "zh", s, s + 6, "注").unwrap()
        };
        let ro = Project::open_read_only(&dir).unwrap();
        let mut ro = ro;
        assert!(ro.start_revision_round("", "", true).is_err());
        assert!(ro.reply_annotation(&ann.id, "x", "y").is_err());
        assert!(ro.set_annotation_status(&ann.id, "resolved", "").is_err());
        assert!(ro.insert_footnote(&sid, "zh", 0, "注", "footnote").is_err());
        assert!(ro.save_style_set(&StyleSet::default()).is_err());
        assert!(ro.set_goal(&WritingGoal { kind: "daily".into(),
            scope_id: String::new(), target: 1, deadline: 0, paused: false }).is_err());
        let q = FindQuery { pattern: "雾港".into(), ..Default::default() };
        let matches = ro.find_matches(&q, None, None).unwrap();
        assert_eq!(matches.len(), 1, "read-only can still search");
        assert!(ro.apply_replace(&q, "x", &matches, &[]).is_err());
        assert!(ro.add_foreshadow_mark(&sid, "船票", "").is_err());
        drop(ro);
        drop(p);
        let _ = std::fs::remove_dir_all(&root);
    }
}
