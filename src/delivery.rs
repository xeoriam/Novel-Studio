//! v4.2.0 version groups + delivery records (案序 mechanism only,
//! closed-source, no code copied): exports from one compile batch
//! form a version group, each group can mark one final file, and
//! deliveries (to whom / which file / when / note) are recorded.
//!
//! Storage is a new optional project file
//! `Exports/version-groups.json` — zero schema change; old projects
//! without it simply have no marks/records yet. Grouping itself is
//! derived from the existing `Exports/manifest.json` entries
//! (preset + exported_at), so no migration of past exports.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::export::compile::ManifestEntry;
use crate::store::project::Project;
use crate::store::util::{atomic_write, new_id, now_secs_pub};

pub const VERSION_GROUPS_SCHEMA: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct DeliveryRecord {
    #[serde(default)]
    pub id: String,
    /// Who it was delivered to （交给谁）.
    #[serde(default)]
    pub to: String,
    /// File name of the delivered version.
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct VersionGroups {
    #[serde(default)]
    pub schema_version: u32,
    /// group key -> final file name (one final per group).
    #[serde(default)]
    pub finals: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub deliveries: Vec<DeliveryRecord>,
}

/// Stable group key for one compile batch.
pub fn group_key(preset_name: &str, exported_at: i64) -> String {
    format!("{preset_name}@{exported_at}")
}

/// One version group as presented in the UI.
#[derive(Clone, Debug)]
pub struct VersionGroup {
    pub key: String,
    pub preset_name: String,
    pub exported_at: i64,
    pub entries: Vec<ManifestEntry>,
    pub final_file: String,
}

/// Group manifest entries into compile batches, newest first.
pub fn group_entries(entries: &[ManifestEntry], groups: &VersionGroups) -> Vec<VersionGroup> {
    let mut out: Vec<VersionGroup> = Vec::new();
    for e in entries {
        let key = group_key(&e.preset_name, e.exported_at);
        match out.iter_mut().find(|g| g.key == key) {
            Some(g) => g.entries.push(e.clone()),
            None => out.push(VersionGroup {
                final_file: groups.finals.get(&key).cloned().unwrap_or_default(),
                key,
                preset_name: e.preset_name.clone(),
                exported_at: e.exported_at,
                entries: vec![e.clone()],
            }),
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.exported_at));
    out
}

/// Strip 「最终版」-style suffixes from a delivery file name stem:
/// `雾港来信-最终版.pdf` -> `雾港来信.pdf`, `book_final.docx` ->
/// `book.docx`, `book-final-v2.epub` keeps `-v2` (only the final
/// marker token is removed). Pure logic, unit-tested.
pub fn strip_final_suffix(file_name: &str) -> String {
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.len() <= 8 && !e.contains(['/', '\\']) => {
            (s.to_string(), format!(".{e}"))
        }
        _ => (file_name.to_string(), String::new()),
    };
    let mut stem = stem;
    // bracketed suffix: 雾港来信（定稿） -> 雾港来信（定稿
    if stem.ends_with(['）', ')']) {
        let inner = stem.trim_end_matches(['）', ')']);
        if ["最终版", "定稿版", "定稿", "final", "FINAL", "Final"]
            .iter().any(|m| inner.ends_with(m)) {
            stem = inner.to_string();
        }
    }
    for marker in ["最终版", "定稿版", "定稿", "final", "FINAL", "Final"] {
        // suffix form: -最终版 / _final / （最终版）/ 最终版
        for sep in ["-", "_", " ", "（", "("] {
            let tail = format!("{sep}{marker}");
            if let Some(s) = stem.strip_suffix(&tail) {
                stem = s.trim_end_matches(['）', ')', '-', '_', ' ']).to_string();
            }
        }
        if let Some(s) = stem.strip_suffix(marker) {
            if !s.is_empty() {
                stem = s.trim_end_matches(['-', '_', ' ']).to_string();
            }
        }
        // middle form: -final-v2 -> -v2
        for sep in ["-", "_"] {
            let mid = format!("{sep}{marker}{sep}");
            if stem.contains(&mid) {
                stem = stem.replace(&mid, sep);
            }
        }
    }
    if stem.is_empty() {
        return file_name.to_string();
    }
    format!("{stem}{ext}")
}

impl Project {
    fn version_groups_path(&self) -> PathBuf {
        self.dir.join("Exports").join("version-groups.json")
    }

    /// Read marks + delivery records (missing file = empty).
    pub fn version_groups(&self) -> VersionGroups {
        let path = self.version_groups_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<VersionGroups>(&t).ok())
            .filter(|g| g.schema_version <= VERSION_GROUPS_SCHEMA)
            .unwrap_or_default()
    }

    fn save_version_groups(&self, groups: &VersionGroups) -> Result<()> {
        self.ensure_writable("版本组/交付记录")?;
        let mut g = groups.clone();
        g.schema_version = VERSION_GROUPS_SCHEMA;
        atomic_write(
            &self.version_groups_path(),
            serde_json::to_string_pretty(&g)?.as_bytes(),
        )
        .context("写入 Exports/version-groups.json 失败")?;
        Ok(())
    }

    /// Manifest entries of past compiles (empty when none yet).
    pub fn export_manifest_entries(&self) -> Vec<ManifestEntry> {
        let path = self.dir.join("Exports").join("manifest.json");
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| {
                serde_json::from_str::<crate::export::compile::ExportManifest>(&t).ok()
            })
            .map(|m| m.entries)
            .unwrap_or_default()
    }

    /// Version groups for display: batches + final marks.
    pub fn version_group_list(&self) -> Vec<VersionGroup> {
        group_entries(&self.export_manifest_entries(), &self.version_groups())
    }

    /// Mark (or clear, when `file` is empty) the final file of a
    /// group. One final per group; marking another replaces it.
    pub fn mark_final(&mut self, group_key: &str, file: &str) -> Result<()> {
        let mut groups = self.version_groups();
        if file.is_empty() {
            groups.finals.remove(group_key);
        } else {
            groups.finals.insert(group_key.to_string(), file.to_string());
        }
        self.save_version_groups(&groups)?;
        self.log_activity(&format!(
            "版本组标定稿：{group_key} -> {}",
            if file.is_empty() { "（清除）" } else { file }
        ));
        Ok(())
    }

    /// Append one delivery record. Returns the record id.
    pub fn add_delivery(&mut self, to: &str, file: &str, note: &str) -> Result<String> {
        anyhow::ensure!(!to.trim().is_empty(), "交付对象不能为空");
        anyhow::ensure!(!file.trim().is_empty(), "交付版本文件不能为空");
        let mut groups = self.version_groups();
        let id = new_id("dlv");
        groups.deliveries.push(DeliveryRecord {
            id: id.clone(),
            to: to.trim().to_string(),
            file: file.trim().to_string(),
            at: now_secs_pub(),
            note: note.trim().to_string(),
        });
        self.save_version_groups(&groups)?;
        self.log_activity(&format!("交付记录：{} ← {}", to.trim(), file.trim()));
        Ok(id)
    }

    /// Delete one delivery record (records are correctable).
    pub fn delete_delivery(&mut self, id: &str) -> Result<()> {
        let mut groups = self.version_groups();
        let before = groups.deliveries.len();
        groups.deliveries.retain(|d| d.id != id);
        anyhow::ensure!(groups.deliveries.len() < before, "交付记录不存在: {id}");
        self.save_version_groups(&groups)
    }
}

/// Suggested clean delivery name for a file (final-suffix stripped).
pub fn delivery_name_suggestion(file_name: &str) -> String {
    strip_final_suffix(file_name)
}

pub fn groups_file_path(project_dir: &Path) -> PathBuf {
    project_dir.join("Exports").join("version-groups.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(file: &str, preset: &str, at: i64) -> ManifestEntry {
        ManifestEntry {
            file: file.into(),
            format: "pdf".into(),
            preset_name: preset.into(),
            exported_at: at,
            ..Default::default()
        }
    }

    #[test]
    fn grouping_batches_and_final_mark() {
        let entries = vec![
            entry("a.pdf", "投稿版", 100),
            entry("a.docx", "投稿版", 100),
            entry("b.pdf", "投稿版", 200),
            entry("c.epub", "电子书版", 200),
        ];
        let mut groups = VersionGroups::default();
        groups.finals.insert(group_key("投稿版", 100), "a.pdf".into());
        let list = group_entries(&entries, &groups);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].exported_at, 200, "newest first");
        let old = list.iter().find(|g| g.exported_at == 100).unwrap();
        assert_eq!(old.entries.len(), 2);
        assert_eq!(old.final_file, "a.pdf");
        assert!(list.iter().find(|g| g.preset_name == "电子书版")
            .unwrap().final_file.is_empty());
    }

    #[test]
    fn strip_final_suffix_cases() {
        assert_eq!(strip_final_suffix("雾港来信-最终版.pdf"), "雾港来信.pdf");
        assert_eq!(strip_final_suffix("book_final.docx"), "book.docx");
        assert_eq!(strip_final_suffix("book-final-v2.epub"), "book-v2.epub");
        assert_eq!(strip_final_suffix("雾港来信（定稿）.pdf"), "雾港来信.pdf");
        assert_eq!(strip_final_suffix("雾港来信.pdf"), "雾港来信.pdf");
        assert_eq!(strip_final_suffix("最终版.pdf"), "最终版.pdf");
    }

    #[test]
    fn delivery_record_roundtrip_on_project() {
        let root = std::env::temp_dir()
            .join(format!("ns-delivery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut p = Project::create(&root, "交付测试", "", "zh", 0).unwrap();
        assert!(p.version_group_list().is_empty());
        p.mark_final("投稿版@100", "a.pdf").unwrap();
        let id = p.add_delivery("编辑部", "a.pdf", "首投").unwrap();
        let g = p.version_groups();
        assert_eq!(g.finals.get("投稿版@100").map(|s| s.as_str()), Some("a.pdf"));
        assert_eq!(g.deliveries.len(), 1);
        assert_eq!(g.deliveries[0].to, "编辑部");
        assert!(p.add_delivery("", "a.pdf", "").is_err());
        p.delete_delivery(&id).unwrap();
        assert!(p.version_groups().deliveries.is_empty());
        assert!(p.delete_delivery(&id).is_err());
        // read-only instance refuses marks/records
        let dir = p.dir.clone();
        let mut ro = Project::open_read_only(&dir).unwrap();
        assert!(ro.mark_final("投稿版@100", "b.pdf").is_err());
        assert!(ro.add_delivery("x", "a.pdf", "").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
