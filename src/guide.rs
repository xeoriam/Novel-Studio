//! v4.3.0 guides + plain-text readability.
//!
//! Mechanism only learned from bibisco / Manuskript (interview-style
//! character building, snowflake expansion) and novelWriter
//! (self-describing plain-text project); all GPL-3.0, no code or
//! question bank copied — questions and flow written here.
//!
//! Drafts live in optional project files under `Guides/` and only
//! land in the archive after explicit confirmation. Readability
//! files (`项目说明.md`, `元数据导出.json`, external-change
//! baseline) are optional new files; zero schema change.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::store::project::Project;
use crate::store::util::atomic_write;
use crate::store::{Beat, Character};

/// (field key, question) — self-written interview bank.
pub const INTERVIEW_QUESTIONS: &[(&str, &str)] = &[
    ("name", "他/她叫什么名字？（必填）"),
    ("identity", "他/她是做什么的，在故事里处在什么位置？"),
    ("age", "年龄或人生阶段？"),
    ("appearance", "外貌上最让人记住的一点是什么？"),
    ("personality", "性格的底色是什么，压力下会变成什么样？"),
    ("background", "成长背景里，哪件事塑造了现在的他/她？"),
    ("goal", "他/她最想要什么，得不到会怎样？"),
    ("strengths", "最拿得出手的长处是什么？"),
    ("weaknesses", "最容易栽跟头的弱点是什么？"),
    ("arc", "故事结束时，他/她会变成什么样的人？"),
];

/// (field key, step prompt) — self-written snowflake steps.
pub const SNOWFLAKE_STEPS: &[(&str, &str)] = &[
    ("one_line", "一句话故事：谁，为了什么，遇上了什么阻碍？"),
    ("summary", "一段梗概：把一句话展开成一段，写清起承转合。"),
    ("protagonist", "主角一句话：他/她是谁，想要什么，怕什么？"),
    ("act1", "第一幕·开端：日常被什么打破，主角被迫上路？"),
    ("act2", "第二幕·对抗：阻碍如何升级，主角付出什么代价？"),
    ("act3", "第三幕·结局：最终对决与落点，主角得到了什么/失去了什么？"),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct GuideDraft {
    #[serde(default)]
    pub answers: HashMap<String, String>,
    #[serde(default)]
    pub step: usize,
    #[serde(default)]
    pub updated_at: i64,
}

impl GuideDraft {
    pub fn answer(&self, key: &str) -> &str {
        self.answers.get(key).map(|s| s.as_str()).unwrap_or("")
    }
    pub fn answered_count(&self, bank: &[(&str, &str)]) -> usize {
        bank.iter().filter(|(k, _)| !self.answer(k).trim().is_empty()).count()
    }
}

/// Map interview answers onto a character profile (pure logic).
pub fn character_from_interview(draft: &GuideDraft) -> Character {
    Character {
        name: draft.answer("name").trim().to_string(),
        identity: draft.answer("identity").trim().to_string(),
        age: draft.answer("age").trim().to_string(),
        appearance: draft.answer("appearance").trim().to_string(),
        personality: draft.answer("personality").trim().to_string(),
        background: draft.answer("background").trim().to_string(),
        goal: draft.answer("goal").trim().to_string(),
        strengths: draft.answer("strengths").trim().to_string(),
        weaknesses: draft.answer("weaknesses").trim().to_string(),
        arc: draft.answer("arc").trim().to_string(),
        status: "访谈向导".into(),
        ..Default::default()
    }
}

/// Three-act skeleton derived from a snowflake draft (pure logic):
/// (chapter title, scene title, scene body prompt, beat title).
pub fn snowflake_skeleton(draft: &GuideDraft) -> Vec<(String, String, String, String)> {
    let acts = [
        ("第一幕·开端", "act1"),
        ("第二幕·对抗", "act2"),
        ("第三幕·结局", "act3"),
    ];
    acts.iter()
        .map(|(title, key)| {
            let outline = draft.answer(key).trim();
            let body = format!(
                "<!-- 雪花向导骨架，确认生成；在此基础上写正文 -->\n\n一句话故事：{}\n\n梗概：{}\n\n主角：{}\n\n本幕纲要：{}\n",
                draft.answer("one_line").trim(),
                draft.answer("summary").trim(),
                draft.answer("protagonist").trim(),
                if outline.is_empty() { "（待补）" } else { outline },
            );
            (
                title.to_string(),
                format!("{title} · 骨架场景"),
                body,
                format!("{title}节拍"),
            )
        })
        .collect()
}

/// FNV-1a content hash (stable across runs, no new dependency).
pub fn content_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ExternalBaseline {
    #[serde(default)]
    pub created_at: i64,
    /// "scene_id|lang" -> content hash at baseline time.
    #[serde(default)]
    pub files: HashMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalChanges {
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub missing: Vec<String>,
}

impl ExternalChanges {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.added.is_empty() && self.missing.is_empty()
    }
    pub fn describe(&self) -> String {
        if self.is_empty() {
            return "与基线一致，没有检测到外部改动。".into();
        }
        let mut parts = Vec::new();
        if !self.changed.is_empty() {
            parts.push(format!("被外部改动 {} 个：{}", self.changed.len(), self.changed.join("、")));
        }
        if !self.added.is_empty() {
            parts.push(format!("基线后新增 {} 个：{}", self.added.len(), self.added.join("、")));
        }
        if !self.missing.is_empty() {
            parts.push(format!("文件缺失 {} 个：{}", self.missing.len(), self.missing.join("、")));
        }
        parts.join("；")
    }
}

/// Diff current hashes against baseline (pure logic). Labels map
/// "scene_id|lang" to a human-readable name for reporting.
pub fn diff_baseline(
    baseline: &ExternalBaseline,
    current: &HashMap<String, String>,
    labels: &HashMap<String, String>,
) -> ExternalChanges {
    let label = |k: &String| labels.get(k).cloned().unwrap_or_else(|| k.clone());
    let mut out = ExternalChanges::default();
    for (k, hash) in current {
        match baseline.files.get(k) {
            Some(old) if old != hash => out.changed.push(label(k)),
            None => out.added.push(label(k)),
            _ => {}
        }
    }
    for k in baseline.files.keys() {
        if !current.contains_key(k) {
            out.missing.push(label(k));
        }
    }
    out.changed.sort();
    out.added.sort();
    out.missing.sort();
    out
}

impl Project {
    fn guides_dir(&self) -> PathBuf {
        self.dir.join("Guides")
    }

    fn draft_path(&self, kind: &str) -> PathBuf {
        self.guides_dir().join(format!("{kind}-draft.json"))
    }

    pub fn guide_draft(&self, kind: &str) -> GuideDraft {
        std::fs::read_to_string(self.draft_path(kind))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_guide_draft(&mut self, kind: &str, draft: &GuideDraft) -> Result<()> {
        self.ensure_writable("保存向导草稿")?;
        let dir = self.guides_dir();
        std::fs::create_dir_all(&dir)?;
        let mut draft = draft.clone();
        draft.updated_at = crate::store::util::now_secs_pub();
        atomic_write(
            &self.draft_path(kind),
            serde_json::to_string_pretty(&draft)?.as_bytes(),
        )?;
        Ok(())
    }

    pub fn clear_guide_draft(&mut self, kind: &str) -> Result<()> {
        self.ensure_writable("清除向导草稿")?;
        let path = self.draft_path(kind);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Confirm interview draft into a character profile.
    pub fn apply_interview_draft(&mut self) -> Result<String> {
        self.ensure_writable("访谈向导落档")?;
        let draft = self.guide_draft("interview");
        let mut character = character_from_interview(&draft);
        anyhow::ensure!(!character.name.is_empty(), "访谈第一题（姓名）还没答，先答完再落档");
        self.save_character(&mut character)?;
        let name = character.name.clone();
        self.clear_guide_draft("interview")?;
        self.log_activity(&format!("人物访谈向导落档：{name}"));
        Ok(name)
    }

    /// Confirm snowflake draft into a three-act skeleton
    /// (chapters + scenes + beats, append-only).
    pub fn apply_snowflake_draft(&mut self) -> Result<String> {
        self.ensure_writable("雪花向导生成骨架")?;
        let draft = self.guide_draft("snowflake");
        anyhow::ensure!(
            !draft.answer("one_line").trim().is_empty(),
            "雪花第一步（一句话故事）还没写，先写完再生成骨架"
        );
        for (chapter_title, scene_title, body, beat_title) in snowflake_skeleton(&draft) {
            let chapter = self.add_chapter(&chapter_title)?;
            let scene = self.add_scene(&chapter.id, &scene_title)?;
            self.write_scene_body(&scene.id, "zh", &body)?;
            let mut beat = Beat {
                title: beat_title,
                body: draft.answer(match chapter_title.as_str() {
                    "第一幕·开端" => "act1",
                    "第二幕·对抗" => "act2",
                    _ => "act3",
                }).trim().to_string(),
                act: chapter_title.clone(),
                tags: "雪花向导".into(),
                ..Default::default()
            };
            self.save_beat(&mut beat)?;
            let _ = self.assign_beat_scene(&beat.id, &scene.id, true);
        }
        self.clear_guide_draft("snowflake")?;
        self.log_activity("雪花向导生成三幕骨架");
        Ok("已生成三幕骨架：三章各一场景 + 情节 Beat（追加，不改既有正文）".into())
    }

    fn scene_hashes(&self) -> (HashMap<String, String>, HashMap<String, String>) {
        let mut hashes = HashMap::new();
        let mut labels = HashMap::new();
        for chapter in self.chapters() {
            for scene in self.scenes(&chapter.id) {
                for lang in ["zh", "en"] {
                    let path = self.scene_path(&scene.id, lang);
                    if path.exists() {
                        let body = std::fs::read_to_string(&path).unwrap_or_default();
                        let key = format!("{}|{lang}", scene.id);
                        labels.insert(key.clone(), format!("{} / {}（{lang}）", chapter.title, scene.title));
                        hashes.insert(key, content_hash(&body));
                    }
                }
            }
        }
        (hashes, labels)
    }

    fn baseline_path(&self) -> PathBuf {
        self.guides_dir().join("external-baseline.json")
    }

    pub fn external_baseline(&self) -> Option<ExternalBaseline> {
        std::fs::read_to_string(self.baseline_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    /// Detect external edits against the baseline (pure read).
    pub fn detect_external_changes(&self) -> Option<ExternalChanges> {
        let baseline = self.external_baseline()?;
        let (current, labels) = self.scene_hashes();
        Some(diff_baseline(&baseline, &current, &labels))
    }

    fn write_baseline(&mut self) -> Result<usize> {
        let (files, _) = self.scene_hashes();
        let count = files.len();
        std::fs::create_dir_all(self.guides_dir())?;
        let baseline = ExternalBaseline {
            created_at: crate::store::util::now_secs_pub(),
            files,
        };
        atomic_write(
            &self.baseline_path(),
            serde_json::to_string_pretty(&baseline)?.as_bytes(),
        )?;
        Ok(count)
    }

    /// Claim external changes: current files become the new
    /// baseline. Manuscript files are the data source, so claiming
    /// overwrites nothing.
    pub fn claim_external_changes(&mut self) -> Result<String> {
        self.ensure_writable("认领外部改动")?;
        let changes = self
            .detect_external_changes()
            .context("还没有外部改动基线，先生成项目说明与元数据")?;
        let count = self.write_baseline()?;
        self.log_activity(&format!("认领外部改动：{}", changes.describe()));
        Ok(format!("已认领，当前 {count} 个正文文件记为新基线（未覆盖任何内容）"))
    }

    /// Write human-readable project description + metadata export
    /// and refresh the external-change baseline.
    pub fn write_readable_files(&mut self) -> Result<String> {
        self.ensure_writable("生成纯文本可读文件")?;
        let readme = format!(
            "# 《{}》项目说明\n\n{}\n\n## 不用 Novel Studio 也能读\n\n- 正文：`Manuscript/Chinese/<场景ID>.md`（中文）与 `Manuscript/English/`（英文），\n  普通 Markdown，任何文本编辑器可打开、修改。\n- 结构与档案：`元数据导出.json` 是章/场景/人物/设定/时间线/术语的可读导出。\n- 数据库：`project.db` 是 SQLite，结构化数据都在里面，可用 DB Browser 查看。\n- 导出成品：`Exports/`；素材：`Research/`；快照与备份见应用内数据安全区。\n\n## 外部修改后\n\n用外部编辑器改完正文后，回到 Novel Studio 书桌页「纯文本可读」\n点「检测外部改动」即可认出改了哪些场景，确认无误后「认领」记为新基线。\n正文文件本身就是数据源，认领不会覆盖你的修改。\n\n## 恢复\n\n整个项目目录复制走即可备份；装回 Novel Studio 后打开该目录继续写作。\n",
            self.meta.name, self.meta.description
        );
        atomic_write(&self.dir.join("项目说明.md"), readme.as_bytes())?;

        let chapters: Vec<_> = self.chapters().iter().map(|c| {
            serde_json::json!({
                "id": c.id, "title": c.title, "status": c.status,
                "scenes": self.scenes(&c.id).iter().map(|s| serde_json::json!({
                    "id": s.id, "title": s.title, "status": s.status,
                    "pov": s.pov, "location": s.location, "conflict": s.conflict,
                    "file_zh": format!("Manuscript/Chinese/{}.md", s.id),
                })).collect::<Vec<_>>(),
            })
        }).collect();
        let metadata = serde_json::json!({
            "说明": "Novel Studio 元数据可读导出；正文在 Manuscript/ 下的 Markdown 文件里",
            "project": {
                "name": self.meta.name,
                "description": self.meta.description,
                "language": self.meta.language,
                "target_words": self.meta.target_words,
            },
            "chapters": chapters,
            "characters": self.characters().iter().map(|c| serde_json::json!({
                "name": c.name, "identity": c.identity, "age": c.age,
                "appearance": c.appearance, "personality": c.personality,
                "background": c.background, "goal": c.goal,
                "strengths": c.strengths, "weaknesses": c.weaknesses,
                "relationships": c.relationships, "arc": c.arc,
            })).collect::<Vec<_>>(),
            "world": self.world_entries().iter().map(|e| serde_json::json!({
                "category": e.category, "title": e.title, "body": e.body,
                "tags": e.tags, "status": e.status,
            })).collect::<Vec<_>>(),
            "timeline": self.timeline_events().iter().map(|e| serde_json::json!({
                "title": e.title, "story_time": e.story_time,
                "characters": e.characters, "location": e.location,
                "description": e.description,
            })).collect::<Vec<_>>(),
            "terms": self.terms().iter().map(|t| serde_json::json!({
                "zh": t.zh, "en": t.en, "category": t.category, "note": t.note,
            })).collect::<Vec<_>>(),
        });
        atomic_write(
            &self.dir.join("元数据导出.json"),
            serde_json::to_string_pretty(&metadata)?.as_bytes(),
        )?;
        let count = self.write_baseline()?;
        self.log_activity("生成项目说明与元数据导出");
        Ok(format!(
            "已写 项目说明.md 与 元数据导出.json，外部改动基线覆盖 {count} 个正文文件"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(pairs: &[(&str, &str)]) -> GuideDraft {
        GuideDraft {
            answers: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn interview_maps_to_character() {
        let d = draft(&[("name", "林晚"), ("goal", "守住灯塔"), ("arc", "学会放手")]);
        let c = character_from_interview(&d);
        assert_eq!(c.name, "林晚");
        assert_eq!(c.goal, "守住灯塔");
        assert_eq!(c.arc, "学会放手");
        assert_eq!(d.answered_count(INTERVIEW_QUESTIONS), 3);
    }

    #[test]
    fn snowflake_builds_three_acts() {
        let d = draft(&[
            ("one_line", "守塔人对抗风暴"),
            ("act1", "灯灭了"),
            ("act2", "船队逼近"),
            ("act3", "点亮备用灯"),
        ]);
        let skeleton = snowflake_skeleton(&d);
        assert_eq!(skeleton.len(), 3);
        assert!(skeleton[0].2.contains("守塔人对抗风暴"));
        assert!(skeleton[0].2.contains("灯灭了"));
        assert!(skeleton[2].0.contains("第三幕"));
    }

    #[test]
    fn baseline_diff_changed_added_missing() {
        let baseline = ExternalBaseline {
            created_at: 1,
            files: [("a|zh".into(), content_hash("旧")), ("b|zh".into(), content_hash("在"))]
                .into_iter().collect(),
        };
        let current: HashMap<String, String> = [
            ("a|zh".into(), content_hash("新")),
            ("c|zh".into(), content_hash("增")),
        ].into_iter().collect();
        let labels: HashMap<String, String> = [
            ("a|zh".into(), "第一章 / 开场（zh）".into()),
        ].into_iter().collect();
        let changes = diff_baseline(&baseline, &current, &labels);
        assert_eq!(changes.changed, vec!["第一章 / 开场（zh）"]);
        assert_eq!(changes.added.len(), 1);
        assert_eq!(changes.missing.len(), 1);
        assert!(!changes.is_empty());
        assert!(changes.describe().contains("外部改动"));
    }

    #[test]
    fn guide_flow_on_real_project() {
        let root = std::env::temp_dir().join(format!("ns-guide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut p = Project::create(&root, "向导测试", "简介", "中文", 0).unwrap();
        // interview draft -> character
        p.save_guide_draft("interview", &draft(&[("name", "林晚"), ("goal", "守塔")])).unwrap();
        assert_eq!(p.apply_interview_draft().unwrap(), "林晚");
        assert!(p.characters().iter().any(|c| c.name == "林晚"));
        assert_eq!(p.guide_draft("interview").answered_count(INTERVIEW_QUESTIONS), 0);
        // snowflake draft -> three-act skeleton
        p.save_guide_draft("snowflake", &draft(&[
            ("one_line", "守塔人对抗风暴"), ("act1", "灯灭"), ("act2", "逼近"), ("act3", "点亮"),
        ])).unwrap();
        p.apply_snowflake_draft().unwrap();
        assert_eq!(p.chapters().len(), 3);
        assert_eq!(p.beats().len(), 3);
        // readable files + external change detection/claim
        p.write_readable_files().unwrap();
        assert!(p.dir.join("项目说明.md").exists());
        assert!(p.dir.join("元数据导出.json").exists());
        assert!(p.detect_external_changes().unwrap().is_empty());
        let scene = p.all_scenes().into_iter().next().unwrap();
        std::fs::write(p.scene_path(&scene.id, "zh"), "外部编辑器改的正文").unwrap();
        let changes = p.detect_external_changes().unwrap();
        assert_eq!(changes.changed.len(), 1);
        p.claim_external_changes().unwrap();
        assert!(p.detect_external_changes().unwrap().is_empty());
        assert_eq!(p.read_scene_body(&scene.id, "zh"), "外部编辑器改的正文");
        let _ = std::fs::remove_dir_all(&root);
    }
}
