//! v3.2.0 scene-embedded AI (writing): deterministic context
//! assembly, action prompts, reply parsing, paragraph anchoring
//! for continuation, and word/char-level diff spans for the
//! in-place Diff Review. Pure and unit-tested; the UI layer
//! (`src/ui/scene_ai.rs`) only renders and executes.
//!
//! Red lines kept here: assembly never invents content (the
//! previous-scene excerpt is labelled 摘录， not a summary),
//! every context item carries its source for traceability, and
//! items beyond the project's AI read scope default to NOT
//! included — ticking one is the user's per-generation consent.

use anyhow::{Result, bail};

use super::depth::AiReadScope;
use super::rag::content_hash;
use super::rewrite::parse_rewrite_suggestion;

// ---------------------------------------------------------- actions

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneAction {
    Polish,
    Expand,
    Consistency,
    Continue,
}

impl SceneAction {
    pub fn from_command(id: &str) -> Option<Self> {
        match id {
            "ai-polish" => Some(Self::Polish),
            "ai-expand" => Some(Self::Expand),
            "ai-consistency" => Some(Self::Consistency),
            "ai-continue" => Some(Self::Continue),
            _ => None,
        }
    }
    pub fn command_id(self) -> &'static str {
        match self {
            Self::Polish => "ai-polish",
            Self::Expand => "ai-expand",
            Self::Consistency => "ai-consistency",
            Self::Continue => "ai-continue",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Polish => "AI 润色",
            Self::Expand => "AI 扩写",
            Self::Consistency => "AI 查一致性",
            Self::Continue => "AI 续写",
        }
    }
    /// ai_history kind (existing column, new values only).
    pub fn history_kind(self) -> &'static str {
        match self {
            Self::Polish => "scene-polish",
            Self::Expand => "scene-expand",
            Self::Consistency => "scene-consistency",
            Self::Continue => "scene-continue",
        }
    }
    pub fn prompt_id(self) -> &'static str {
        self.history_kind()
    }
    /// Continuation inserts new text; the others replace the
    /// captured selection (consistency only when it proposes a fix).
    pub fn is_insert(self) -> bool {
        matches!(self, Self::Continue)
    }
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Polish => "润色语言，保留原意、叙事视角与专名",
            Self::Expand => "扩写这一段，补充细节与感官描写，保留原意，不引入与上下文矛盾的新设定",
            Self::Consistency => "对照上下文检查这段与人物设定/世界观/术语/前文是否一致",
            Self::Continue => "顺着光标段落续写一段（约150–300字），保持视角、语气与专名一致",
        }
    }
}

// ---------------------------------------------------------- context

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextKind {
    SceneMeta,
    Character,
    World,
    Term,
    PreviousScene,
    Citation,
    // v3.3.0 structure-scene kinds (same item/panel mechanism).
    Relation,
    PlotScene,
    Beat,
    Event,
    Material,
}

impl ContextKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::SceneMeta => "场景",
            Self::Character => "出场人物",
            Self::World => "相关设定",
            Self::Term => "术语",
            Self::PreviousScene => "前文",
            Self::Citation => "检索引用",
            Self::Relation => "人物关系",
            Self::PlotScene => "情节场景",
            Self::Beat => "节拍",
            Self::Event => "时间线事件",
            Self::Material => "素材",
        }
    }
    /// Minimum AI read scope this item needs (R-30). Scene meta
    /// is current-scene level; everything pulled from elsewhere
    /// in the project is project level.
    pub fn min_scope(self) -> AiReadScope {
        match self {
            Self::SceneMeta => AiReadScope::Scene,
            _ => AiReadScope::Project,
        }
    }
}

pub(crate) fn scope_rank(s: AiReadScope) -> u8 {
    match s {
        AiReadScope::Selection => 0,
        AiReadScope::Scene => 1,
        AiReadScope::Project => 2,
    }
}

/// One assembled context item, shown in the scene panel with
/// its source; `included` is user-toggleable before sending.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextItem {
    pub kind: ContextKind,
    pub title: String,
    pub body: String,
    /// Traceable source, e.g. 人物卡「林晚舟」/ 前一场景《雾港》.
    pub source: String,
    pub included: bool,
}

impl ContextItem {
    /// True when the current read scope already allows this
    /// item (default-included); otherwise ticking it is the
    /// user's explicit per-generation consent.
    pub fn within_scope(&self, scope: AiReadScope) -> bool {
        scope_rank(scope) >= scope_rank(self.kind.min_scope())
    }
    pub fn chip_label(&self) -> String {
        format!("{}·{}", self.kind.label(), self.title)
    }
}

/// Inputs for assembly, gathered by the UI from the project.
/// Kept as plain data so assembly stays pure/testable.
#[derive(Clone, Debug, Default)]
pub struct ContextInputs {
    /// Selected text (or the caret paragraph for continuation).
    pub target: String,
    /// Whole current scene body (zh).
    pub scene_body: String,
    pub scene_title: String,
    pub pov: String,
    pub location: String,
    pub conflict: String,
    /// Explicit characters-present names (scene meta).
    pub present: Vec<String>,
    /// (name, aliases, profile summary line)
    pub characters: Vec<(String, String, String)>,
    /// (title, tags, body)
    pub world: Vec<(String, String, String)>,
    /// (zh, en, category)
    pub terms: Vec<(String, String, String)>,
    /// (title, synopsis, body) of the previous scene, if any.
    pub previous: Option<(String, String, String)>,
    /// (title, snippet, kind) lexical-retrieval citations.
    pub citations: Vec<(String, String, String)>,
}

fn clip(text: &str, max_chars: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max_chars {
        return t.to_string();
    }
    let mut out: String = t.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    haystack.matches(needle).count()
}

/// Assemble the context list for one scene AI action.
/// Deterministic, capped, de-duplicated; defaults follow the
/// project's AI read scope (out-of-scope items are present but
/// not included, so the user sees what *could* be brought in).
pub fn assemble_context(inputs: &ContextInputs, scope: AiReadScope) -> Vec<ContextItem> {
    let mut items: Vec<ContextItem> = Vec::new();
    let mut push = |kind: ContextKind, title: String, body: String, source: String| {
        if body.trim().is_empty() {
            return;
        }
        let included = scope_rank(scope) >= scope_rank(kind.min_scope());
        items.push(ContextItem { kind, title, body, source, included });
    };

    // Scene meta (POV / location / conflict).
    let mut meta = Vec::new();
    if !inputs.pov.trim().is_empty() {
        meta.push(format!("POV：{}", inputs.pov.trim()));
    }
    if !inputs.location.trim().is_empty() {
        meta.push(format!("地点：{}", inputs.location.trim()));
    }
    if !inputs.conflict.trim().is_empty() {
        meta.push(format!("核心冲突：{}", inputs.conflict.trim()));
    }
    if !meta.is_empty() {
        push(
            ContextKind::SceneMeta,
            inputs.scene_title.clone(),
            meta.join("；"),
            format!("当前场景《{}》元数据", inputs.scene_title),
        );
    }

    // Characters appearing in target/scene, named in POV, or in
    // the explicit present list. Ranked by occurrence count.
    let mut chars: Vec<(usize, &(String, String, String))> = Vec::new();
    for c in &inputs.characters {
        let (name, aliases, _) = c;
        if name.trim().is_empty() {
            continue;
        }
        let mut n = occurrences(&inputs.target, name) * 3
            + occurrences(&inputs.scene_body, name);
        for alias in aliases.split(['、', ',', '，', ';', '；']) {
            let alias = alias.trim();
            if !alias.is_empty() {
                n += occurrences(&inputs.target, alias) * 3
                    + occurrences(&inputs.scene_body, alias);
            }
        }
        if inputs.present.iter().any(|p| p.trim() == name.trim())
            || inputs.pov.contains(name.as_str())
        {
            n += 2;
        }
        if n > 0 {
            chars.push((n, c));
        }
    }
    chars.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.0.cmp(&b.1.0)));
    let mut char_titles: Vec<String> = Vec::new();
    for (_, (name, _, profile)) in chars.into_iter().take(4) {
        char_titles.push(name.clone());
        push(
            ContextKind::Character,
            name.clone(),
            clip(profile, 220),
            format!("人物卡「{name}」"),
        );
    }

    // World entries whose title/tags hit target/scene/location.
    let mut world: Vec<(usize, &(String, String, String))> = Vec::new();
    for w in &inputs.world {
        let (title, tags, _) = w;
        if title.trim().is_empty() {
            continue;
        }
        let mut n = occurrences(&inputs.target, title) * 3
            + occurrences(&inputs.scene_body, title);
        if !inputs.location.trim().is_empty()
            && (inputs.location.contains(title.as_str())
                || title.contains(inputs.location.trim()))
        {
            n += 2;
        }
        for tag in tags.split(['、', ',', '，', ';', '；', ' ']) {
            let tag = tag.trim();
            if tag.chars().count() >= 2 {
                n += occurrences(&inputs.target, tag);
            }
        }
        if n > 0 {
            world.push((n, w));
        }
    }
    world.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.0.cmp(&b.1.0)));
    let mut world_titles: Vec<String> = Vec::new();
    for (_, (title, _, body)) in world.into_iter().take(3) {
        world_titles.push(title.clone());
        push(
            ContextKind::World,
            title.clone(),
            clip(body, 300),
            format!("设定条目「{title}」"),
        );
    }

    // Terms used in the target text.
    let mut term_count = 0;
    for (zh, en, category) in &inputs.terms {
        if term_count >= 6 {
            break;
        }
        if !zh.trim().is_empty() && inputs.target.contains(zh.as_str()) {
            term_count += 1;
            push(
                ContextKind::Term,
                zh.clone(),
                format!("{zh} → {en}（{category}）"),
                "术语表".to_string(),
            );
        }
    }

    // Previous scene: synopsis when present, otherwise a tail
    // excerpt explicitly labelled as an excerpt, never passed
    // off as an AI summary.
    if let Some((title, synopsis, body)) = &inputs.previous {
        if !synopsis.trim().is_empty() {
            push(
                ContextKind::PreviousScene,
                title.clone(),
                format!("梗概：{}", clip(synopsis, 300)),
                format!("前一场景《{title}》梗概"),
            );
        } else if !body.trim().is_empty() {
            let tail: String = {
                let chars: Vec<char> = body.trim().chars().collect();
                let start = chars.len().saturating_sub(240);
                chars[start..].iter().collect()
            };
            push(
                ContextKind::PreviousScene,
                title.clone(),
                format!("正文尾部摘录（非 AI 摘要）：…{tail}"),
                format!("前一场景《{title}》正文摘录"),
            );
        }
    }

    // Lexical citations, de-duplicated against character/world
    // items already brought in.
    let mut cite_count = 0;
    for (title, snippet, kind) in &inputs.citations {
        if cite_count >= 3 {
            break;
        }
        if char_titles.iter().any(|t| t == title)
            || world_titles.iter().any(|t| t == title)
            || title == &inputs.scene_title
        {
            continue;
        }
        cite_count += 1;
        push(
            ContextKind::Citation,
            title.clone(),
            clip(snippet, 240),
            format!("检索引用[{cite_count}] {kind}「{title}」"),
        );
    }

    items
}

/// Numbered context block for the prompt: only included items,
/// each with source so the model (and the user) can trace it.
/// Empty selection is stated, never silently omitted.
pub fn context_block(items: &[ContextItem]) -> String {
    let included: Vec<&ContextItem> = items.iter().filter(|i| i.included).collect();
    if included.is_empty() {
        return "（无额外上下文：仅依据目标文本本身）".to_string();
    }
    included
        .iter()
        .enumerate()
        .map(|(n, i)| {
            format!(
                "[{}] {}（来源：{}）：{}",
                n + 1,
                i.chip_label(),
                i.source,
                i.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One-line summary of what will be sent (panel header +
/// ai_history input_summary): counts by kind, included only.
pub fn context_summary(items: &[ContextItem]) -> String {
    let included: Vec<&ContextItem> = items.iter().filter(|i| i.included).collect();
    if included.is_empty() {
        return "上下文：无（仅目标文本）".to_string();
    }
    let labels: Vec<String> = included.iter().map(|i| i.chip_label()).collect();
    format!("上下文 {} 项：{}", included.len(), labels.join("、"))
}

// ---------------------------------------------------------- prompts

/// Build the full prompt for one action. Templates are also
/// registered in `prompts::PROMPT_TEMPLATES` for versioning;
/// this builder fills the same skeletons with real context.
pub fn scene_prompt(action: SceneAction, target: &str, items: &[ContextItem]) -> String {
    let context = context_block(items);
    match action {
        SceneAction::Polish | SceneAction::Expand => format!(
            "你是小说编辑助手。只改写下面选中的这段小说文字，不要改动选区之外的任何内容，不要续写。\n改写要求：{}\n\n上下文（仅供保持人物/设定/专名一致，不要把上下文原文抄进改写）：\n{context}\n\n选中文字：\n{target}\n\n严格按下面格式输出，不要加其他内容：\n【建议】\n（改写后的文字）\n【原因】\n（一句话说明这样改的理由）",
            action.instruction()
        ),
        SceneAction::Consistency => format!(
            "你是小说一致性检查助手。对照上下文，检查下面这段正文与人物设定、世界观、术语、前文是否矛盾。只依据上下文与正文，不要编造上下文没有的设定。\n\n上下文：\n{context}\n\n待查正文：\n{target}\n\n严格按下面格式输出，不要加其他内容：\n【问题】\n（逐条列出矛盾，每条注明依据的上下文编号；没有矛盾就只写「未发现矛盾」）\n【建议】\n（给出最小修改后的整段文字，只改有问题处；没有矛盾或无需改稿就只写「无需修改」）"
        ),
        SceneAction::Continue => format!(
            "你是小说续写助手。顺着下面这段正文续写一段（约150–300字），保持叙事视角、语气、人物与专名一致，不要重复原文，不要加标题或解释，只输出续写正文。\n\n上下文（仅供保持一致）：\n{context}\n\n光标段落（续写接在它之后）：\n{target}"
        ),
    }
}

// ---------------------------------------------------------- parsing

/// Parsed consistency reply: problem report + optional fix.
/// A fix of 「无需修改」/empty means report-only.
#[derive(Clone, Debug, PartialEq)]
pub struct ConsistencyReply {
    pub problems: String,
    pub fix: Option<String>,
}

pub fn parse_consistency_reply(text: &str) -> ConsistencyReply {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("【问题】") {
        if let Some(pos) = rest.find("【建议】") {
            let problems = rest[..pos].trim().to_string();
            let fix_raw = rest[pos + "【建议】".len()..].trim().to_string();
            let fix = if fix_raw.is_empty()
                || fix_raw == "无需修改"
                || fix_raw.starts_with("无需修改")
            {
                None
            } else {
                Some(fix_raw)
            };
            return ConsistencyReply {
                problems: if problems.is_empty() {
                    "模型未列出问题".to_string()
                } else {
                    problems
                },
                fix,
            };
        }
        return ConsistencyReply {
            problems: rest.trim().to_string(),
            fix: None,
        };
    }
    // Unformatted reply: whole text is the report, no fix is
    // invented from it.
    ConsistencyReply {
        problems: format!("{t}\n（模型未按格式输出，以上为原文报告，未提取修改建议）"),
        fix: None,
    }
}

/// Parse a polish/expand reply (【建议】+【原因】, existing parser).
pub fn parse_scene_rewrite(text: &str) -> (String, String) {
    parse_rewrite_suggestion(text)
}

// ---------------------------------------------------------- paragraph anchor

/// The paragraph containing byte offset `cursor` (paragraphs
/// split on blank lines; single newlines stay inside). Returns
/// (start, end, text) with trimmed bounds. Empty body yields
/// (0, 0, "").
pub fn paragraph_at(body: &str, cursor: usize) -> (usize, usize, String) {
    if body.is_empty() {
        return (0, 0, String::new());
    }
    let cursor = cursor.min(body.len());
    let cursor = (0..=cursor)
        .rev()
        .find(|&i| body.is_char_boundary(i))
        .unwrap_or(0);
    // Paragraph ranges split on blank lines.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut seg_start = 0usize;
    let mut i = 0usize;
    while i < body.len() {
        if body[i..].starts_with("\n\n") {
            ranges.push((seg_start, i));
            i += 2;
            seg_start = i;
        } else {
            i += body[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        }
    }
    ranges.push((seg_start, body.len()));
    // Range containing the cursor; a cursor inside a blank-line
    // gap anchors to the previous non-empty paragraph.
    let mut chosen = ranges.last().copied().unwrap_or((0, 0));
    for (idx, &(s, e)) in ranges.iter().enumerate() {
        if cursor < s {
            chosen = ranges[..idx].iter().rev()
                .find(|&&(ps, pe)| !body[ps..pe].trim().is_empty())
                .copied()
                .unwrap_or((s, e));
            break;
        }
        if cursor <= e {
            chosen = (s, e);
            break;
        }
    }
    let (start, end) = chosen;
    let raw = &body[start..end];
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (start, end, String::new());
    }
    let lead = raw.len() - raw.trim_start().len();
    let s = start + lead;
    (s, s + trimmed.len(), trimmed.to_string())
}

/// Anchor for a continuation insert: insert after the paragraph
/// ending at `para_end`, verifying the paragraph text still
/// matches (drift = refuse, same rule as selection rewrite).
#[derive(Clone, Debug, PartialEq)]
pub struct ContinueAnchor {
    pub scene_id: String,
    pub para_start: usize,
    pub para_end: usize,
    pub paragraph: String,
    pub hash: String,
}

impl ContinueAnchor {
    pub fn capture(scene_id: &str, body: &str, cursor: usize) -> Result<Self> {
        let (start, end, text) = paragraph_at(body, cursor);
        if text.trim().is_empty() {
            bail!("光标段落为空：请先把光标放到要续写的段落里（或先写一句）");
        }
        Ok(Self {
            scene_id: scene_id.to_string(),
            para_start: start,
            para_end: end,
            hash: content_hash(&text),
            paragraph: text,
        })
    }

    pub fn still_matches(&self, body: &str) -> bool {
        body.len() >= self.para_end
            && body.is_char_boundary(self.para_start)
            && body.is_char_boundary(self.para_end)
            && &body[self.para_start..self.para_end] == self.paragraph.as_str()
            && content_hash(&body[self.para_start..self.para_end]) == self.hash
    }
}

/// Insert `continuation` as a new paragraph after the anchor.
/// Refuses when the anchor paragraph drifted.
pub fn apply_continuation(
    body: &str,
    anchor: &ContinueAnchor,
    continuation: &str,
) -> Result<String> {
    if !anchor.still_matches(body) {
        bail!(
            "正文已在生成续写后被修改，锚点段落对不上（防错位）：已拒绝插入，请重新定位段落再生成"
        );
    }
    let cont = continuation.trim();
    if cont.is_empty() {
        bail!("续写为空，未插入");
    }
    let mut out = String::with_capacity(body.len() + cont.len() + 2);
    out.push_str(&body[..anchor.para_end]);
    out.push_str("\n\n");
    out.push_str(cont);
    out.push_str(&body[anchor.para_end..]);
    Ok(out)
}

// ---------------------------------------------------------- diff spans

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Removed,
    Added,
}

/// Char-level diff spans (LCS) for the in-place Diff Review.
/// Capped: when either side exceeds `max_chars`, returns None
/// and the UI falls back to plain original/suggestion blocks
/// (labelled, not faked).
pub fn diff_spans(old: &str, new: &str, max_chars: usize) -> Option<Vec<(DiffKind, String)>> {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    if a.len() > max_chars || b.len() > max_chars {
        return None;
    }
    // LCS lengths table.
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut spans: Vec<(DiffKind, String)> = Vec::new();
    let mut push = |kind: DiffKind, c: char| {
        if let Some((k, s)) = spans.last_mut() {
            if *k == kind {
                s.push(c);
                return;
            }
        }
        spans.push((kind, c.to_string()));
    };
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            push(DiffKind::Same, a[i]);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            push(DiffKind::Removed, a[i]);
            i += 1;
        } else {
            push(DiffKind::Added, b[j]);
            j += 1;
        }
    }
    while i < a.len() {
        push(DiffKind::Removed, a[i]);
        i += 1;
    }
    while j < b.len() {
        push(DiffKind::Added, b[j]);
        j += 1;
    }
    Some(spans)
}

// ---------------------------------------------------------- degraded mode

/// Honest degraded-mode text for the scene panel when no model
/// can generate: what still works, and exactly how to enable.
/// Never pretends a result was produced.
pub fn degraded_note(ollama_addr: &str, embed_model: &str, remote_enabled: bool) -> String {
    if remote_enabled {
        return "远程端点已开启但未配置可用模型：请在 Workbench 模型管理里补全远程地址与模型名，或改用本地 Ollama。上下文已照常组装，未生成任何文本。".to_string();
    }
    format!(
        "本地规则模式（无可用模型）：上下文组装、检查与检索照常，未生成任何文本。启用 AI 任选其一：1) 本地 Ollama——安装后 ollama serve（{ollama_addr}），ollama pull qwen3:4b（语义检索另需 {embed_model}），回 AI 页点「检测 Ollama 状态」选模型；2) 远程端点——在 Workbench 模型管理显式开启并填 https 地址与模型（默认关，内容将离开本机）。"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_inputs() -> ContextInputs {
        ContextInputs {
            target: "林晚舟站在雾港的防波堤上，雾钟敲了三下。".into(),
            scene_body: "林晚舟站在雾港的防波堤上，雾钟敲了三下。沈遥在远处看着她。".into(),
            scene_title: "防波堤".into(),
            pov: "林晚舟".into(),
            location: "雾港".into(),
            conflict: "去留".into(),
            present: vec!["沈遥".into()],
            characters: vec![
                ("林晚舟".into(), "晚舟".into(), "守塔人，状态：在职".into()),
                ("沈遥".into(), "".into(), "记者".into()),
                ("无关人物".into(), "".into(), "不应带入".into()),
            ],
            world: vec![
                ("雾港".into(), "港口".into(), "雾港终年有雾。".into()),
                ("无关设定".into(), "".into(), "不应带入".into()),
            ],
            terms: vec![
                ("雾钟".into(), "Fog Bell".into(), "专名".into()),
                ("未出现".into(), "X".into(), "专名".into()),
            ],
            previous: Some(("出发".into(), "".into(), "她收拾好行囊，推开门。".into())),
            citations: vec![
                ("林晚舟".into(), "重复人物引用".into(), "character".into()),
                ("潮汐表".into(), "子时涨潮".into(), "world".into()),
            ],
        }
    }

    #[test]
    fn assemble_hits_caps_dedup_and_sources() {
        let items = assemble_context(&sample_inputs(), AiReadScope::Project);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"林晚舟") && titles.contains(&"沈遥"));
        assert!(!titles.contains(&"无关人物") && !titles.contains(&"无关设定"));
        assert!(titles.contains(&"雾港") && titles.contains(&"雾钟"));
        assert!(titles.contains(&"出发") && titles.contains(&"潮汐表"));
        // citation duplicating the character card is dropped
        assert_eq!(items.iter().filter(|i| i.title == "林晚舟").count(), 1);
        // previous-scene excerpt is labelled, not a fake summary
        let prev = items.iter().find(|i| i.kind == ContextKind::PreviousScene).unwrap();
        assert!(prev.body.contains("摘录（非 AI 摘要）"), "{}", prev.body);
        assert!(prev.source.contains("前一场景《出发》"));
        // every item is traceable
        assert!(items.iter().all(|i| !i.source.is_empty()));
        // project scope: all default-included
        assert!(items.iter().all(|i| i.included));
        let block = context_block(&items);
        assert!(block.contains("[1]") && block.contains("来源：人物卡「林晚舟」"));
        assert!(context_summary(&items).contains("出场人物·林晚舟"));
    }

    #[test]
    fn read_scope_defaults_respected() {
        // Default scope = selection only: everything assembled
        // is shown but NOT included until the user ticks it.
        let items = assemble_context(&sample_inputs(), AiReadScope::Selection);
        assert!(!items.is_empty());
        assert!(items.iter().all(|i| !i.included));
        assert!(items.iter().all(|i| !i.within_scope(AiReadScope::Selection)));
        assert_eq!(context_block(&items), "（无额外上下文：仅依据目标文本本身）");
        // Scene scope: scene meta in, project-level items out.
        let items = assemble_context(&sample_inputs(), AiReadScope::Scene);
        let meta = items.iter().find(|i| i.kind == ContextKind::SceneMeta).unwrap();
        assert!(meta.included && meta.within_scope(AiReadScope::Scene));
        assert!(items
            .iter()
            .filter(|i| i.kind != ContextKind::SceneMeta)
            .all(|i| !i.included));
        // Ticking one item sends exactly that one.
        let mut items = items;
        let pos = items.iter().position(|i| i.title == "林晚舟").unwrap();
        items[pos].included = true;
        let block = context_block(&items);
        assert!(block.contains("林晚舟") && !block.contains("沈遥"));
    }

    #[test]
    fn prompts_carry_context_and_format() {
        let items = assemble_context(&sample_inputs(), AiReadScope::Project);
        let p = scene_prompt(SceneAction::Polish, "选区原文", &items);
        assert!(p.contains("【建议】") && p.contains("选区原文"));
        assert!(p.contains("人物卡「林晚舟」"));
        let c = scene_prompt(SceneAction::Consistency, "待查", &items);
        assert!(c.contains("【问题】") && c.contains("未发现矛盾"));
        let cont = scene_prompt(SceneAction::Continue, "光标段", &items);
        assert!(cont.contains("只输出续写正文") && cont.contains("光标段"));
        // command mapping round-trips
        for a in [SceneAction::Polish, SceneAction::Expand,
                  SceneAction::Consistency, SceneAction::Continue] {
            assert_eq!(SceneAction::from_command(a.command_id()), Some(a));
        }
    }

    #[test]
    fn consistency_parse_report_and_fix() {
        let r = parse_consistency_reply(
            "【问题】\n· 年龄与[1]矛盾。\n【建议】\n她今年二十三岁。");
        assert!(r.problems.contains("年龄"));
        assert_eq!(r.fix.as_deref(), Some("她今年二十三岁。"));
        let r = parse_consistency_reply("【问题】\n未发现矛盾\n【建议】\n无需修改");
        assert!(r.problems.contains("未发现矛盾"));
        assert_eq!(r.fix, None);
        let r = parse_consistency_reply("随便说说，没有格式。");
        assert_eq!(r.fix, None);
        assert!(r.problems.contains("未按格式"));
    }

    #[test]
    fn paragraph_anchor_and_continuation_drift() {
        let body = "第一段。\n\n第二段林晚舟望着灯塔。\n\n第三段。";
        let cursor = body.find("望着").unwrap();
        let (s, e, text) = paragraph_at(body, cursor);
        assert_eq!(text, "第二段林晚舟望着灯塔。");
        assert_eq!(&body[s..e], text);
        let anchor = ContinueAnchor::capture("sc1", body, cursor).unwrap();
        let out = apply_continuation(body, &anchor, "雾又漫了上来。").unwrap();
        assert_eq!(
            out,
            "第一段。\n\n第二段林晚舟望着灯塔。\n\n雾又漫了上来。\n\n第三段。");
        // drift inside the anchor paragraph = refuse
        let edited = body.replace("望着灯塔", "望着海面");
        assert!(apply_continuation(&edited, &anchor, "续写").is_err());
        // empty body / blank paragraph refused honestly
        assert!(ContinueAnchor::capture("sc1", "", 0).is_err());
        assert!(ContinueAnchor::capture("sc1", "  \n\n  ", 0).is_err());
        // cursor in the blank gap anchors to previous paragraph
        let gap = body.find("\n\n第三").unwrap() + 1;
        assert_eq!(paragraph_at(body, gap).2, "第二段林晚舟望着灯塔。");
    }

    #[test]
    fn diff_spans_mark_changes_and_cap() {
        let spans = diff_spans("灯塔的光一明一灭", "灯塔的光明灭不定", 600).unwrap();
        let removed: String = spans.iter()
            .filter(|(k, _)| *k == DiffKind::Removed)
            .map(|(_, s)| s.as_str()).collect();
        let added: String = spans.iter()
            .filter(|(k, _)| *k == DiffKind::Added)
            .map(|(_, s)| s.as_str()).collect();
        assert!(removed.contains('一') && added.contains("不定"), "{spans:?}");
        // reconstructing same+added yields the new text
        let rebuilt: String = spans.iter()
            .filter(|(k, _)| *k != DiffKind::Removed)
            .map(|(_, s)| s.as_str()).collect();
        assert_eq!(rebuilt, "灯塔的光明灭不定");
        assert!(diff_spans(&"雾".repeat(700), "雾", 600).is_none());
        assert_eq!(diff_spans("同", "同", 600).unwrap(),
                   vec![(DiffKind::Same, "同".to_string())]);
    }

    #[test]
    fn degraded_note_is_honest() {
        let n = degraded_note("127.0.0.1:11434", "bge-m3", false);
        assert!(n.contains("本地规则模式") && n.contains("ollama pull"));
        assert!(n.contains("未生成任何文本"));
        let n = degraded_note("127.0.0.1:11434", "bge-m3", true);
        assert!(n.contains("远程端点已开启但未配置可用模型"));
    }
}
