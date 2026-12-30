//! Prompt templates for the local model, versioned (v0.7.0).
//!
//! Every built-in prompt is registered in `PROMPT_TEMPLATES` with an
//! id, a version and a human summary; Settings / the AI page list them
//! so the user can see exactly which prompt version produced a result
//! (the version is also stored in `ai_history`). Model output is
//! always a suggestion for Diff Review, never auto-applied.

/// One registered built-in prompt template. `body` is the exact
/// skeleton sent to the model, with `{placeholder}` slots.
#[derive(Clone, Copy, Debug)]
pub struct PromptTemplate {
    pub id: &'static str,
    pub version: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub body: &'static str,
}

pub const PROMPT_TEMPLATES: &[PromptTemplate] = &[
    PromptTemplate {
        id: "scene-revision",
        version: "1.0",
        title: "整场景修改建议",
        summary: "按修改要求重写整段正文，只输出修改后正文，进 Diff Review 确认。",
        body: "你是小说编辑助手。按要求修改下面这段小说正文，只输出修改后的正文，不要解释，不要加引号或标题。\n要求：{instruction}\n\n原文：\n{original}",
    },
    PromptTemplate {
        id: "selection-rewrite",
        version: "1.0",
        title: "选区精细改写",
        summary: "只改写选中的文字，输出【建议】+【原因】两部分，确认后只替换选区。",
        body: "你是小说编辑助手。只改写下面选中的这段小说文字，不要改动选区之外的任何内容，不要续写。\n改写要求：{instruction}\n\n选中文字：\n{selection}\n\n严格按下面格式输出，不要加其他内容：\n【建议】\n（改写后的文字）\n【原因】\n（一句话说明这样改的理由）",
    },
    PromptTemplate {
        id: "scene-summary",
        version: "1.0",
        title: "场景摘要",
        summary: "100 字以内中文摘要，只写摘要本身，不编造原文没有的事实。",
        body: "用中文为下面这段小说正文写一段 100 字以内的摘要，只写摘要本身，区分原文明确记载的事实，不要编造。\n\n{body}",
    },
    PromptTemplate {
        id: "grounded-qa",
        version: "1.0",
        title: "设定查询（引用溯源）",
        summary: "只依据检索引用回答并标注 [编号]，资料没写的明说未记载。",
        body: "根据下面小说设定资料回答问题。只依据资料，引用时标注 [编号]；资料没写的就说资料未记载，不要编造。\n\n资料：\n{context}\n\n问题：{query}",
    },
    PromptTemplate {
        id: "character-deep-check",
        version: "1.0",
        title: "人物一致性深度检查",
        summary: "对照人物档案与本地规则结果找矛盾，只报告不改稿。",
        body: "下面是小说人物档案与本地规则检查结果。请只指出档案内部或与检查结果之间可能矛盾之处，逐条说明依据；没有矛盾就说未发现。不要编造正文内容，不要改稿。\n\n人物档案：\n{profiles}\n\n{local}",
    },
    PromptTemplate {
        id: "para-translate",
        version: "1.0",
        title: "逐段中译英",
        summary: "单段中文译英文，只输出译文，保持视角与专名一致。",
        body: "把下面这段中文小说正文翻译成英文，只输出译文，不要解释。保持叙事视角与专名一致。\n\n{zh}",
    },
    PromptTemplate {
        id: "scene-polish",
        version: "1.0",
        title: "场景内润色（选区+上下文）",
        summary: "v3.2 选区浮条/右键润色：带勾选上下文，只改选区，【建议】+【原因】进就地 Diff。",
        body: "只改写选中文字，上下文仅供保持一致。要求：{instruction}\n上下文：\n{context}\n选中文字：\n{selection}",
    },
    PromptTemplate {
        id: "scene-expand",
        version: "1.0",
        title: "场景内扩写（选区+上下文）",
        summary: "v3.2 选区扩写：补细节与感官描写，不引入与上下文矛盾的新设定。",
        body: "只扩写选中文字，上下文仅供保持一致。要求：{instruction}\n上下文：\n{context}\n选中文字：\n{selection}",
    },
    PromptTemplate {
        id: "scene-consistency",
        version: "1.0",
        title: "场景内查一致性（报告+最小修改）",
        summary: "v3.2 对照出场人物/设定/术语/前文查矛盾，【问题】+【建议】，只报告、确认才改稿。",
        body: "对照上下文查矛盾，只依据上下文与正文。上下文：\n{context}\n待查正文：\n{selection}",
    },
    PromptTemplate {
        id: "scene-continue",
        version: "1.0",
        title: "段落旁续写",
        summary: "v3.2 光标段落续写一段，只输出续写正文，插入确认后落稿。",
        body: "顺着光标段落续写一段，只输出续写正文。上下文：\n{context}\n光标段落：\n{selection}",
    },
    PromptTemplate {
        id: "struct-character",
        version: "1.0",
        title: "人物卡一致性检查（结构场景）",
        summary: "v3.3 对照出场场景/关系/设定查人物档案，【问题】+可选单字段【建议】，只报告、确认才改档案。",
        body: "对照上下文查人物档案矛盾，只依据档案与上下文。上下文：\n{context}\n人物档案：\n{selection}",
    },
    PromptTemplate {
        id: "struct-plot",
        version: "1.0",
        title: "情节卡逻辑检查（结构场景）",
        summary: "v3.3 对照场景链/依赖/节拍查因果与冲突推进，【问题】+可选单字段【建议】，只报告。",
        body: "对照上下文查情节逻辑，只依据情节卡与上下文。上下文：\n{context}\n情节卡：\n{selection}",
    },
    PromptTemplate {
        id: "struct-material",
        version: "1.0",
        title: "素材卡摘要（带出处）",
        summary: "v3.3 素材要点摘要并注明出处，【问题】为摘要报告，【建议】经 Diff 确认才写入摘要字段。",
        body: "为素材卡写要点摘要并注明出处，不编造。上下文：\n{context}\n素材卡：\n{selection}",
    },
    PromptTemplate {
        id: "struct-world",
        version: "1.0",
        title: "世界观条目冲突检查（结构场景）",
        summary: "v3.3 对照其他条目与正文查设定冲突，【问题】+可选单字段【建议】，只报告、确认才改条目。",
        body: "对照上下文查设定冲突，只依据条目与上下文。上下文：\n{context}\n设定条目：\n{selection}",
    },
    PromptTemplate {
        id: "struct-timeline",
        version: "1.0",
        title: "时间线事件检查（结构场景）",
        summary: "v3.3 对照相邻事件与人物档案查顺序/时长/人物地点，【问题】+可选单字段【建议】，只报告。",
        body: "对照上下文查时间线一致性，只依据事件与上下文。上下文：\n{context}\n时间线事件：\n{selection}",
    },
];

pub fn prompt_template(id: &str) -> Option<&'static PromptTemplate> {
    PROMPT_TEMPLATES.iter().find(|t| t.id == id)
}

/// Version string recorded in ai_history for a prompt id.
pub fn prompt_version(id: &str) -> &'static str {
    prompt_template(id).map(|t| t.version).unwrap_or("unknown")
}

fn fill(id: &str, slots: &[(&str, &str)]) -> String {
    let mut out = prompt_template(id)
        .map(|t| t.body.to_string())
        .unwrap_or_default();
    for (key, value) in slots {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Scene summary prompt (AI page).
pub fn summary_prompt(body: &str) -> String {
    fill("scene-summary", &[("body", body)])
}

/// Setting Q&A prompt, grounded in retrieved citation snippets.
pub fn grounded_qa_prompt(context: &str, query: &str) -> String {
    // context (retrieved text) is substituted last so a literal
    // "{query}" inside a citation is not expanded.
    fill("grounded-qa", &[("query", query), ("context", context)])
}

/// Character consistency deep-check prompt (profiles + local rules result).
pub fn character_deep_check_prompt(profiles: &str, local: &str) -> String {
    fill(
        "character-deep-check",
        &[("local", local), ("profiles", profiles)],
    )
}

/// Per-paragraph zh -> en translation prompt.
pub fn para_translate_prompt(zh: &str) -> String {
    fill("para-translate", &[("zh", zh)])
}

/// Whole-scene revision prompt.
pub fn revision_prompt(instruction: &str, original: &str) -> String {
    fill(
        "scene-revision",
        &[("instruction", instruction), ("original", original)],
    )
}

/// Selection-level rewrite prompt (suggestion + reason format).
pub fn selection_rewrite_prompt(instruction: &str, selection: &str) -> String {
    fill(
        "selection-rewrite",
        &[("instruction", instruction), ("selection", selection)],
    )
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_registry_versioned_and_filled() {
        assert!(PROMPT_TEMPLATES.len() >= 6);
        for t in PROMPT_TEMPLATES {
            assert!(!t.version.is_empty(), "{}", t.id);
            assert!(!t.summary.is_empty(), "{}", t.id);
            assert_eq!(prompt_version(t.id), t.version);
        }
        assert_eq!(prompt_version("nope"), "unknown");
        // filled prompts keep the original wording and slot content
        let p = revision_prompt("润色", "雾港的雾。");
        assert!(p.contains("要求：润色"));
        assert!(p.ends_with("雾港的雾。"));
        let s = selection_rewrite_prompt("更凝练", "灯塔的光一明一灭");
        assert!(s.contains("【建议】") && s.contains("【原因】"));
        assert!(s.contains("灯塔的光一明一灭"));
        assert!(summary_prompt("正文").ends_with("正文"));
        assert!(grounded_qa_prompt("[1] 雾中人", "可信吗").contains("问题：可信吗"));
    }
}
