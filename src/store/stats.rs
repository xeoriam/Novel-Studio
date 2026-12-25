//! Project statistics and daily word-count deltas.

use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;

/// Daily new-word estimate from version snapshots (v0.4.0): input is
/// (created_at, word_count) for ONE scene+lang in any order; positive
/// deltas between consecutive snapshots are attributed to the later
/// snapshot's date. Pure and unit-tested.
pub fn daily_word_deltas(mut versions: Vec<(i64, usize)>) -> Vec<(String, usize)> {
    versions.sort_by_key(|v| v.0);
    let mut out: Vec<(String, usize)> = Vec::new();
    for w in versions.windows(2) {
        let delta = w[1].1.saturating_sub(w[0].1);
        if delta == 0 { continue; }
        let date = format_time(w[1].0)[..10].to_string();
        match out.iter_mut().find(|(d, _)| *d == date) {
            Some((_, n)) => *n += delta,
            None => out.push((date, delta)),
        }
    }
    out.sort();
    out
}

impl Project {
    pub fn stats(&self) -> ProjectStats {
        let chapters = self.chapters();
        let mut total = 0usize;
        let mut scene_count = 0usize;
        let mut last = self.meta.updated_at;
        for ch in &chapters {
            last = last.max(ch.updated_at);
            for sc in self.scenes(&ch.id) {
                scene_count += 1;
                last = last.max(sc.updated_at);
                total += count_words(&self.read_scene_body(&sc.id, "zh"));
                total += count_words(&self.read_scene_body(&sc.id, "en"));
            }
        }
        ProjectStats {
            total_words: total,
            chapter_count: chapters.len(),
            scene_count,
            character_count: self.characters().len(),
            world_count: self.world_entries().len(),
            last_edited: last,
        }
    }
}

impl Project {
    pub fn detailed_stats(&self) -> DetailedStats {
        let mut stats = DetailedStats::default();
        let scenes = self.scene_bodies();
        for ch in self.chapters() {
            let mut words = 0;
            let mut count = 0;
            for (_c, sc, zh, en) in scenes.iter().filter(|(c, _, _, _)| c.id == ch.id) {
                let _ = sc;
                words += count_words(zh) + count_words(en);
                count += 1;
            }
            stats.chapter_words.push((ch.title.clone(), words, count));
        }
        for (_ch, _sc, zh, en) in &scenes {
            stats.zh_words += count_words(zh);
            stats.en_words += count_words(en);
            let status = if _sc.status.trim().is_empty() { "未设置".to_string() }
                else { _sc.status.clone() };
            match stats.scene_status.iter_mut().find(|(s, _)| *s == status) {
                Some((_, n)) => *n += 1,
                None => stats.scene_status.push((status, 1)),
            }
        }
        for c in self.characters() {
            let mut names = vec![c.name.clone()];
            names.extend(split_names(&c.aliases));
            let mut scene_count = 0;
            let mut mentions = 0;
            for (_ch, _sc, zh, _en) in &scenes {
                let n: usize = count_occurrences(zh, &c.name)
                    + split_names(&c.aliases).iter()
                        .map(|a| count_alias_occurrences(zh, &c.name, a)).sum::<usize>();
                let _ = &names;
                if n > 0 { scene_count += 1; mentions += n; }
            }
            stats.character_appearances.push((c.name.clone(), scene_count, mentions));
        }
        stats.character_appearances.sort_by_key(|x| std::cmp::Reverse(x.2));
        // daily words from version snapshots, grouped per scene+lang
        let mut groups: Vec<((String, String), Vec<(i64, usize)>)> = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT scene_id, lang, body, created_at FROM scene_versions ORDER BY created_at") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((
                r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                r.get::<_, String>(2)?, r.get::<_, i64>(3)?))) {
                for (sid, lang, body, at) in rows.flatten() {
                    let key = (sid, lang);
                    let entry = (at, count_words(&body));
                    match groups.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, v)) => v.push(entry),
                        None => groups.push((key, vec![entry])),
                    }
                }
            }
        }
        let mut daily: Vec<(String, usize)> = Vec::new();
        for (_k, versions) in groups {
            for (date, n) in daily_word_deltas(versions) {
                match daily.iter_mut().find(|(d, _)| *d == date) {
                    Some((_, total)) => *total += n,
                    None => daily.push((date, n)),
                }
            }
        }
        daily.sort();
        stats.daily_words = daily.into_iter().rev().take(14).collect::<Vec<_>>()
            .into_iter().rev().collect();
        // activity per day (last 14 days with entries)
        let mut act: Vec<(String, usize)> = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT at FROM activity ORDER BY at") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
                for at in rows.flatten() {
                    let date = format_time(at)[..10].to_string();
                    match act.iter_mut().find(|(d, _)| *d == date) {
                        Some((_, n)) => *n += 1,
                        None => act.push((date, 1)),
                    }
                }
            }
        }
        act.sort();
        stats.daily_activity = act.into_iter().rev().take(14).collect::<Vec<_>>()
            .into_iter().rev().collect();
        stats
    }

    // ---- PDF export (v0.4.0, hand-written, CJK via Adobe-GB1) ----
}

#[cfg(test)]
mod tests {
    use super::*;
    
    
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detailed_stats_and_daily_deltas() {
        // pure daily delta derivation
        let day = 86400;
        let base = 1_700_000_000;
        let deltas = daily_word_deltas(vec![
            (base, 100), (base + 3600, 160), (base + day, 150), (base + day + 3600, 230),
        ]);
        assert_eq!(deltas.len(), 2);
        assert_eq!(deltas[0].1, 60);
        assert_eq!(deltas[1].1, 80);
        // project statistics from real storage
        let root = temp_root("stats");
        let mut p = Project::create(&root, "统计", "", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let mut sc = p.add_scene(&ch.id, "抵达").unwrap();
        sc.status = "Draft".into();
        p.update_scene_meta(&sc).unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟站在防波堤，林晚舟望着灯塔。").unwrap();
        p.snapshot_scene(&sc.id, "zh", "快照一").unwrap();
        p.write_scene_body(&sc.id, "zh",
            "林晚舟站在防波堤，林晚舟望着灯塔。雾从海面上漫过来，船票有三张。").unwrap();
        p.snapshot_scene(&sc.id, "zh", "快照二").unwrap();
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        let d = p.detailed_stats();
        assert!(d.zh_words > 10);
        assert_eq!(d.chapter_words.len(), 1);
        assert_eq!(d.chapter_words[0].2, 1);
        assert_eq!(d.character_appearances[0], ("林晚舟".into(), 1, 2));
        assert!(d.scene_status.contains(&("Draft".into(), 1)));
        assert_eq!(d.daily_words.len(), 1);
        assert!(d.daily_words[0].1 > 0);
        assert!(!d.daily_activity.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
