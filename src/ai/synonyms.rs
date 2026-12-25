//! Lexical-retrieval synonym expansion (v0.7.0).
//!
//! Scope (stated in the UI): a small built-in table of general Chinese
//! near-synonyms common in fiction, plus project aliases supplied by
//! the caller (glossary zh↔en pairs and character name↔alias pairs).
//! Expansion only *adds* lower-weighted query tokens; the original
//! query tokens keep full weight, and nothing outside this table /
//! the project's own aliases is ever expanded.

use crate::store::util::tokenize;

/// Built-in synonym groups: any member expands to the other members.
pub const SYNONYM_GROUPS: &[&[&str]] = &[
    &["灯塔", "灯台", "灯楼"],
    &["雾", "迷雾", "浓雾", "海雾"],
    &["信", "信件", "书信", "来信"],
    &["船", "船只", "船舶", "渔船"],
    &["港口", "码头", "港湾", "海港"],
    &["守夜人", "守塔人", "更夫"],
    &["失踪", "消失", "不见", "下落不明"],
    &["大火", "火灾", "火海"],
    &["档案", "名册", "记录", "卷宗"],
    &["父亲", "爸爸", "爹"],
    &["母亲", "妈妈", "娘"],
    &["城市", "城镇", "小城"],
    &["夜晚", "夜里", "深夜", "夜幕"],
    &["清晨", "黎明", "拂晓", "天亮"],
    &["黄昏", "傍晚", "日落", "夕阳"],
    &["秘密", "谜团", "真相"],
    &["人影", "身影", "影子"],
    &["靠岸", "停泊", "进港"],
    &["lighthouse", "beacon"],
    &["fog", "mist", "haze"],
    &["letter", "mail"],
    &["harbor", "harbour", "port", "dock"],
];

/// Weight applied to expanded (synonym / alias) tokens vs. 1.0 for the
/// words the user actually typed.
pub const EXPANSION_WEIGHT: f64 = 0.6;

/// One expanded query token with its weight.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryToken {
    pub token: String,
    pub weight: f64,
    /// Some("灯台→灯塔") when this token came from expansion.
    pub expanded_from: Option<String>,
}

/// Expand `query` into weighted tokens. `aliases` are project pairs
/// (term zh, term en) / (character name, alias): if the query mentions
/// one side, the other side's tokens are added at expansion weight.
/// Returns (tokens, human-readable expansion notes for the UI).
pub fn expand_query(query: &str, aliases: &[(String, String)]) -> (Vec<QueryToken>, Vec<String>) {
    let mut out: Vec<QueryToken> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let push = |out: &mut Vec<QueryToken>, token: String, weight: f64, from: Option<String>| {
        if let Some(existing) = out.iter_mut().find(|t| t.token == token) {
            if weight > existing.weight {
                existing.weight = weight;
                existing.expanded_from = from;
            }
        } else {
            out.push(QueryToken { token, weight, expanded_from: from });
        }
    };
    for tok in tokenize(query) {
        push(&mut out, tok, 1.0, None);
    }
    // Built-in synonyms: match on the raw query text so multi-char
    // words expand even though tokenize() emits bigrams.
    for group in SYNONYM_GROUPS {
        for member in *group {
            if query.contains(member) || query.to_lowercase().contains(member) {
                for other in *group {
                    if other == member {
                        continue;
                    }
                    for tok in tokenize(other) {
                        push(
                            &mut out,
                            tok,
                            EXPANSION_WEIGHT,
                            Some(format!("{member}→{other}")),
                        );
                    }
                    let note = format!("{member}→{other}");
                    if !notes.contains(&note) {
                        notes.push(note);
                    }
                }
            }
        }
    }
    // Project aliases (glossary / character names), both directions.
    for (a, b) in aliases {
        for (from, to) in [(a, b), (b, a)] {
            if from.chars().count() >= 2
                && (query.contains(from.as_str())
                    || query.to_lowercase().contains(&from.to_lowercase()))
            {
                for tok in tokenize(to) {
                    push(
                        &mut out,
                        tok,
                        EXPANSION_WEIGHT,
                        Some(format!("{from}→{to}（项目别名）")),
                    );
                }
                let note = format!("{from}→{to}（项目别名）");
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
    }
    (out, notes)
}

/// Scope note shown next to lexical retrieval in the UI.
pub const EXPANSION_SCOPE_NOTE: &str =
    "同义词扩展范围：内置通用同义词表（灯塔/灯台、雾/迷雾等）+ 本项目术语中英对照与人物别名；扩展词权重 0.6，原查询词权重 1.0。";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synonym_expansion_adds_weighted_tokens() {
        let (tokens, notes) = expand_query("灯台守夜人", &[]);
        let lighthouse = tokens.iter().find(|t| t.token == "灯塔").unwrap();
        assert_eq!(lighthouse.weight, EXPANSION_WEIGHT);
        assert!(lighthouse.expanded_from.as_deref().unwrap().contains("灯台→灯塔"));
        // original tokens keep full weight
        assert!(tokens.iter().any(|t| t.token == "灯台" && t.weight == 1.0));
        assert!(notes.iter().any(|n| n == "灯台→灯塔"));
        // unrelated query expands nothing
        let (_, notes2) = expand_query("量子计算机", &[]);
        assert!(notes2.is_empty());
    }

    #[test]
    fn project_alias_expansion_both_directions() {
        let aliases = vec![
            ("雾港".to_string(), "Fog Harbor".to_string()),
            ("林晚舟".to_string(), "晚舟".to_string()),
        ];
        let (tokens, notes) = expand_query("雾港的船", &aliases);
        assert!(tokens.iter().any(|t| t.token == "fog" && t.weight == EXPANSION_WEIGHT));
        assert!(notes.iter().any(|n| n.contains("项目别名")));
        let (tokens2, _) = expand_query("where is Fog Harbor", &aliases);
        assert!(tokens2.iter().any(|t| t.token == "雾港"));
    }
}
