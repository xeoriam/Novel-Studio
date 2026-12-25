//! Retrieval recall test set (v0.7.0), built on the sample project
//! 《雾港来信》: fixed query → expected-hit cases, one-click lexical
//! recall report (hit@k). Semantic recall is only scored when a real
//! embedding index exists and the caller supplies real query vectors;
//! otherwise it is reported as 未测 — never estimated or faked.

use crate::store::project::Project;
use crate::store::types::{Citation, SearchScope};

/// One recall case: the query should surface a document of
/// `expect_kind` whose title contains `expect_title`.
#[derive(Clone, Debug)]
pub struct RecallCase {
    pub query: &'static str,
    pub expect_kind: &'static str,
    pub expect_title: &'static str,
    pub note: &'static str,
}

/// Built-in cases against the seeded sample project 《雾港来信》.
/// On a different project these queries simply score whatever they
/// score; the UI says the set is calibrated for the sample project.
pub const RECALL_CASES: &[RecallCase] = &[
    RecallCase { query: "雾中人只说一半真话吗", expect_kind: "world", expect_title: "雾中人", note: "世界规则" },
    RecallCase { query: "灯塔大火名册烧毁", expect_kind: "timeline", expect_title: "灯塔大火", note: "时间线事件" },
    RecallCase { query: "林晚舟父亲三年前失踪", expect_kind: "character", expect_title: "林晚舟", note: "人物背景" },
    RecallCase { query: "三张船票雾散时靠岸", expect_kind: "scene", expect_title: "抵达", note: "正文场景" },
    RecallCase { query: "不要相信雾里的人第一封信", expect_kind: "scene", expect_title: "第一封信", note: "正文场景" },
    RecallCase { query: "沈雾船长雾天不出航", expect_kind: "character", expect_title: "沈雾", note: "人物档案" },
    RecallCase { query: "守夜人公会负责雾钟", expect_kind: "world", expect_title: "守夜人公会", note: "组织设定" },
    RecallCase { query: "老陈大火唯一的幸存者", expect_kind: "character", expect_title: "老陈", note: "人物档案" },
    RecallCase { query: "雾港能见度不足三米雾钟报时", expect_kind: "world", expect_title: "雾港", note: "地理设定" },
    RecallCase { query: "灯台守夜人三年前失踪", expect_kind: "character", expect_title: "林晚舟", note: "同义词 灯台→灯塔" },
];

/// Per-case result.
#[derive(Clone, Debug)]
pub struct RecallResult {
    pub query: String,
    pub expect: String,
    /// 1-based rank of the expected hit, None = not in the returned list.
    pub rank: Option<usize>,
    pub top_title: String,
    pub note: String,
}

/// Aggregate recall report for one retrieval method.
#[derive(Clone, Debug)]
pub struct RecallReport {
    pub method: String, // 词法检索 / 语义检索
    pub k: usize,
    pub results: Vec<RecallResult>,
}

impl RecallReport {
    pub fn hits_at_k(&self) -> usize {
        self.results
            .iter()
            .filter(|r| r.rank.map(|rank| rank <= self.k).unwrap_or(false))
            .count()
    }
    pub fn hit_rate_at_k(&self) -> f64 {
        if self.results.is_empty() {
            0.0
        } else {
            self.hits_at_k() as f64 / self.results.len() as f64
        }
    }
    pub fn describe(&self) -> String {
        format!(
            "{}召回：hit@{} = {}/{}（{:.0}%）",
            self.method,
            self.k,
            self.hits_at_k(),
            self.results.len(),
            self.hit_rate_at_k() * 100.0
        )
    }
}

fn score_cases(method: &str, k: usize, hits_per_case: &[Vec<Citation>]) -> RecallReport {
    let results = RECALL_CASES
        .iter()
        .zip(hits_per_case.iter())
        .map(|(case, hits)| {
            let rank = hits
                .iter()
                .position(|h| h.kind == case.expect_kind && h.title.contains(case.expect_title))
                .map(|i| i + 1);
            RecallResult {
                query: case.query.to_string(),
                expect: format!("{} · {}", case.expect_kind, case.expect_title),
                rank,
                top_title: hits.first().map(|h| h.title.clone()).unwrap_or_else(|| "（无命中）".into()),
                note: case.note.to_string(),
            }
        })
        .collect();
    RecallReport { method: method.to_string(), k, results }
}

/// Run the lexical recall set against the current project.
pub fn lexical_recall_report(project: &Project, k: usize) -> RecallReport {
    let hits: Vec<Vec<Citation>> = RECALL_CASES
        .iter()
        .map(|c| project.lexical_search_scoped(c.query, k.max(5), &SearchScope::whole()))
        .collect();
    score_cases("词法检索", k, &hits)
}

/// Score semantic hits the caller retrieved with real query embeddings
/// (one hit list per case, same order as RECALL_CASES). Kept separate
/// so the scoring math is testable without pretending bge-m3 ran.
pub fn semantic_recall_report(k: usize, hits_per_case: &[Vec<Citation>]) -> RecallReport {
    score_cases("语义检索", k, hits_per_case)
}

/// Honest label when semantic recall cannot run.
pub fn semantic_untested_note(indexed: usize, embed_model: &str) -> String {
    if indexed == 0 {
        format!(
            "语义召回未测：向量索引为空。构建索引（需 Ollama + {embed_model}）后可测；不以词法结果冒充语义结果。"
        )
    } else {
        format!(
            "语义召回未测：索引已有 {indexed} 块，但本次未取得查询向量（Ollama/{embed_model} 未就绪）；不以词法结果冒充。"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sample::ensure_sample_project;
    use crate::store::project::list_projects;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lexical_recall_on_sample_project() {
        assert!(RECALL_CASES.len() >= 8);
        let root = temp_root("recall");
        ensure_sample_project(&root).unwrap();
        let infos = list_projects(&root);
        let p = Project::open(&infos[0].dir).unwrap();
        assert_eq!(p.meta.name, "雾港来信");
        let report = lexical_recall_report(&p, 3);
        for r in &report.results {
            eprintln!("recall {:?} expect {} rank {:?} top {}", r.query, r.expect, r.rank, r.top_title);
        }
        // The set is calibrated on the sample: every case must land in
        // the top 3 lexically (including the 灯台→灯塔 synonym case).
        assert_eq!(
            report.hits_at_k(),
            RECALL_CASES.len(),
            "{}",
            report.describe()
        );
        assert!((report.hit_rate_at_k() - 1.0).abs() < f64::EPSILON);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn semantic_scoring_math_and_untested_note() {
        // Scoring math only — these are fabricated hit lists, NOT a
        // bge-m3 measurement (the UI labels semantic 未测 without one).
        let mk = |kind: &str, title: &str| Citation {
            kind: kind.into(),
            id: "x".into(),
            chapter_id: String::new(),
            title: title.into(),
            snippet: String::new(),
            score: 0.9,
        };
        let mut hits: Vec<Vec<Citation>> = RECALL_CASES
            .iter()
            .map(|c| vec![mk(c.expect_kind, c.expect_title)])
            .collect();
        hits[0] = vec![mk("scene", "别的场景")]; // one miss
        let report = semantic_recall_report(3, &hits);
        assert_eq!(report.hits_at_k(), RECALL_CASES.len() - 1);
        assert!(semantic_untested_note(0, "bge-m3").contains("未测"));
        assert!(semantic_untested_note(5, "bge-m3").contains("未测"));
    }
}
