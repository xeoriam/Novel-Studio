//! GUI smoke flow, logic-layer equivalent (v0.7.0 category 6).
//!
//! The real GUI cannot be driven in headless CI (no Wayland/GPU), so
//! the user-visible smoke path — first launch opens the sample
//! project, switch modules, edit + save, export, AI Diff Review
//! accept/reject — is exercised here against the exact store/ai/
//! export APIs the GPUI pages call, in the same order the UI calls
//! them. Process-level checks (binary starts, stays alive, sample
//! project lands on disk) live in `scripts/smoke.sh`; what neither
//! layer can prove (window really displays, IME, drag feel) is
//! listed as manual real-device items in `docs/REGRESSION.md`.
//! Nothing here fakes a GUI pass.

#[cfg(test)]
mod tests {
    use crate::ai::{Selection, apply_selection_rewrite, parse_rewrite_suggestion};
    use crate::store::{
        AiHistoryEntry, ExportOptions, Project, ensure_sample_project, input_summary,
        list_projects,
    };
    use crate::store::parse_tab_key;
    use crate::ui::{Module, TabKind};
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("novel-studio-smoke-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// First launch: sample project is seeded once and opened, with
    /// the content every module page expects to render.
    #[test]
    fn smoke_open_sample_project() {
        let root = temp_root("open-sample");
        // NovelStudio::new does exactly this sequence.
        let seeded = ensure_sample_project(&root).unwrap();
        assert!(seeded.is_some(), "first launch seeds the sample");
        assert!(ensure_sample_project(&root).unwrap().is_none(), "seeded once");
        let projects = list_projects(&root);
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].meta.name, "雾港来信");
        let p = Project::open(&projects[0].dir).unwrap();
        assert_eq!(p.chapters().len(), 2);
        assert_eq!(p.all_scenes().len(), 3);
        assert_eq!(p.characters().len(), 3);
        assert_eq!(p.relations().len(), 3);
        assert_eq!(p.world_entries().len(), 3);
        assert_eq!(p.world_links().len(), 2);
        assert_eq!(p.timeline_events().len(), 2);
        assert_eq!(p.terms().len(), 3);
        assert_eq!(p.scene_deps().len(), 2);
        let first = &p.all_scenes()[0];
        assert!(p.read_scene_body(&first.id, "zh").contains("林晚舟"));
        assert!(p.read_scene_body(&first.id, "en").contains("Lin Wanzhou"));
        assert!(p.stats().total_words > 100);
        // On-disk layout the smoke script also asserts.
        assert!(p.dir.join("project.json").is_file());
        assert!(p.dir.join("project.db").is_file());
        assert!(p.dir.join("Manuscript/Chinese").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Module switching state machine: Ctrl+1..9,0 walks NAV in order,
    /// unknown keys leave the module unchanged, Settings is reached
    /// outside the digit map, labels/icons are present for all.
    #[test]
    fn smoke_module_switching_state_machine() {
        let mut current = Module::Dashboard; // NovelStudio::new default
        for (i, expected) in Module::NAV.iter().enumerate() {
            let key = if i == 9 { "0".to_string() } else { (i + 1).to_string() };
            let next = Module::from_shortcut_key(&key).expect("digit maps to module");
            assert_eq!(next, *expected, "Ctrl+{key}");
            current = next;
        }
        assert_eq!(current, Module::Professional);
        for bad in ["", "a", "escape", ","] {
            assert_eq!(Module::from_shortcut_key(bad), None, "key {bad:?}");
            // UI only assigns on Some(..): state is unchanged.
        }
        assert!(!Module::NAV.contains(&Module::Settings));
        assert_eq!(Module::ALL.len(), 11);
        let mut labels: Vec<&str> = Module::ALL.iter().map(|m| m.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), 11, "labels unique (nav ids/tooltips)");
        for m in Module::ALL {
            let icon = m.icon();
            assert!(icon.len() > 100, "{} icon embedded", m.label());
            assert!(
                String::from_utf8_lossy(icon).contains("<svg"),
                "{} icon is SVG",
                m.label()
            );
        }
    }

    /// Edit + save roundtrip: typing in Manuscript (debounced
    /// queue_save flushes to write_scene_body) persists across a
    /// full project reopen, both languages, with a version snapshot
    /// of the pre-edit body.
    #[test]
    fn smoke_edit_save_roundtrip() {
        let root = temp_root("edit-save");
        ensure_sample_project(&root).unwrap();
        let dir = list_projects(&root)[0].dir.clone();
        let scene_id = {
            let mut p = Project::open(&dir).unwrap();
            let sc = p.all_scenes()[0].clone();
            let before = p.read_scene_body(&sc.id, "zh");
            let edited = format!("{before}\n\n雾钟敲了三下，船票在口袋里发烫。");
            p.write_scene_body(&sc.id, "zh", &edited).unwrap();
            p.write_scene_body(&sc.id, "en", "The fog bell rang three times.")
                .unwrap();
            assert_eq!(p.read_scene_body(&sc.id, "zh"), edited);
            sc.id
        };
        // Reopen = app restart: edits are on disk, not just in memory.
        let p = Project::open(&dir).unwrap();
        assert!(p.read_scene_body(&scene_id, "zh").contains("雾钟敲了三下"));
        assert_eq!(
            p.read_scene_body(&scene_id, "en"),
            "The fog bell rang three times."
        );
        assert!(
            !p.scene_versions(&scene_id, "zh").is_empty(),
            "pre-edit snapshot kept for version history"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Export from the sample project: preview counts, then MD /
    /// DOCX / ODT files land in Exports/ with the edited text.
    /// (PDF needs a system CJK font and is covered by export tests;
    /// not asserted here so font-less machines still pass smoke.)
    #[test]
    fn smoke_export_sample_project() {
        let root = temp_root("export");
        ensure_sample_project(&root).unwrap();
        let dir = list_projects(&root)[0].dir.clone();
        let mut p = Project::open(&dir).unwrap();
        let preview = p.export_preview(&ExportOptions::default());
        assert_eq!(preview.chapter_count, 2);
        assert_eq!(preview.scene_count, 3);
        assert!(preview.total_words > 100);
        assert!(preview.estimated_pages >= 1);

        let md = p.export_book("md").unwrap();
        let text = std::fs::read_to_string(&md).unwrap();
        assert!(text.contains("# 雾港来信"), "md title");
        assert!(text.contains("林晚舟"), "md body");
        assert!(md.starts_with(p.dir.join("Exports")));

        for path in [p.export_docx().unwrap(), p.export_odt().unwrap()] {
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() > 1000, "{} non-trivial", path.display());
            assert_eq!(&bytes[..2], b"PK", "{} is a zip package", path.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// AI Diff Review accept path (whole-scene revision, as the AI
    /// page does it): suggestion is recorded, NOT applied until
    /// accept; accept writes it, marks history adopted with the
    /// pre-adoption snapshot, and rollback restores the original.
    #[test]
    fn smoke_ai_diff_review_accept_and_rollback() {
        let root = temp_root("diff-accept");
        ensure_sample_project(&root).unwrap();
        let dir = list_projects(&root)[0].dir.clone();
        let mut p = Project::open(&dir).unwrap();
        let sc = p.all_scenes()[0].clone();
        let original = p.read_scene_body(&sc.id, "zh");
        let suggestion = "雾漫过防波堤，林晚舟数着三张船票，灯塔在雾里呼吸。".to_string();

        let hid = p
            .record_ai_history(&AiHistoryEntry {
                kind: "revision".into(),
                model: "smoke-test".into(),
                prompt_id: "revision".into(),
                instruction: "更凝练".into(),
                input_summary: input_summary(&original),
                original_text: original.clone(),
                output: suggestion.clone(),
                scene_id: sc.id.clone(),
                lang: "zh".into(),
                ..Default::default()
            })
            .unwrap();
        // Pending review: manuscript untouched.
        assert_eq!(p.read_scene_body(&sc.id, "zh"), original);
        assert_eq!(p.ai_history_entry(&hid).unwrap().adopted, 0);

        // Accept (ai_page.rs: mark_history(1, before) + set body +
        // autosave flush to write_scene_body).
        p.set_ai_history_adopted(&hid, 1, Some(&original)).unwrap();
        p.write_scene_body(&sc.id, "zh", &suggestion).unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), suggestion);
        assert_eq!(p.ai_history_entry(&hid).unwrap().adopted, 1);

        // Rollback from AI history restores the original.
        let (_, _, restored) = p.rollback_ai_history(&hid).unwrap();
        assert_eq!(restored, original);
        assert_eq!(p.read_scene_body(&sc.id, "zh"), original);
        assert_eq!(p.ai_history_entry(&hid).unwrap().adopted, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// AI Diff Review reject path + selection rewrite: rejecting
    /// leaves the manuscript byte-identical and marks history -1;
    /// accepting a selection suggestion replaces only the captured
    /// range, and a drifted document refuses the apply.
    #[test]
    fn smoke_ai_diff_review_reject_and_selection() {
        let root = temp_root("diff-reject");
        ensure_sample_project(&root).unwrap();
        let dir = list_projects(&root)[0].dir.clone();
        let mut p = Project::open(&dir).unwrap();
        let sc = p.all_scenes()[0].clone();
        let original = p.read_scene_body(&sc.id, "zh");

        let (suggestion, reason) =
            parse_rewrite_suggestion("【建议】灯塔的光明灭如呼吸。\n【原因】意象更具体。");
        assert_eq!(suggestion, "灯塔的光明灭如呼吸。");
        assert_eq!(reason, "意象更具体。");
        let hid = p
            .record_ai_history(&AiHistoryEntry {
                kind: "revision".into(),
                model: "smoke-test".into(),
                original_text: original.clone(),
                output: suggestion,
                reason,
                scene_id: sc.id.clone(),
                lang: "zh".into(),
                ..Default::default()
            })
            .unwrap();
        // Reject (ai_page.rs: mark_history(-1, None), body untouched).
        p.set_ai_history_adopted(&hid, -1, None).unwrap();
        assert_eq!(p.read_scene_body(&sc.id, "zh"), original);
        assert_eq!(p.ai_history_entry(&hid).unwrap().adopted, -1);
        assert!(p.rollback_ai_history(&hid).is_err(), "rejected: no rollback");

        // Selection accept replaces only the captured range.
        let needle = "灯塔的光一明一灭";
        let start = original.find(needle).expect("sample text");
        let sel = Selection::capture(&sc.id, "zh", &original, start, start + needle.len())
            .unwrap();
        let new_body = apply_selection_rewrite(&original, &sel, "灯塔的光明灭如呼吸").unwrap();
        assert!(new_body.contains("灯塔的光明灭如呼吸"));
        assert_eq!(new_body.len(), original.len() - needle.len() + "灯塔的光明灭如呼吸".len());
        // Drifted document: apply refused, nothing guessed.
        let drifted = format!("序章。{original}");
        assert!(apply_selection_rewrite(&drifted, &sel, "x").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn smoke_theme_pref_toggle_cycle() {
        // v2.0.0 appearance cycle replaces the modern theme cycle
        assert_eq!(crate::v2::Appearance::DayStudy.next(),
                   crate::v2::Appearance::NightStudy);
        assert_eq!(crate::v2::Appearance::NightStudy.next(),
                   crate::v2::Appearance::HighContrast);
        assert_eq!(crate::v2::Appearance::HighContrast.next(),
                   crate::v2::Appearance::DayStudy);
    }

    #[test]
    fn smoke_tab_kind_keys_are_distinct_and_stable() {
        let scene = TabKind::Scene { chapter_id: "ch1".into(), scene_id: "sc1".into() };
        let character = TabKind::Character { id: "sc1".into() };
        let world = TabKind::World { id: "sc1".into() };
        assert_ne!(scene.key(), character.key());
        assert_ne!(character.key(), world.key());
        assert_eq!(scene.key(), scene.clone().key());
        let (kind, a, b) = parse_tab_key(&scene.key()).expect("scene key parses");
        assert_eq!((kind.as_str(), a.as_str(), b.as_str()), ("scene", "ch1", "sc1"));
    }
    /// v0.9.1 workbench core path (logic layer): revision round,
    /// annotation thread, footnote, find/replace + rollback,
    /// styles/goals, check run + history, AI candidate
    /// adopt/rollback without a model, export modes. GUI
    /// rendering/IME/drag remain real-device items.
    #[test]
    fn smoke_workbench_core_path_v091() {
        use crate::store::{FindQuery, WritingGoal};
        use std::sync::atomic::AtomicBool;
        let root = temp_root("workbench-v091");
        let mut p = Project::create(&root, "工作台冒烟", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟望着灯塔。").unwrap();
        // revision round records the edit
        p.start_revision_round("", "#c0392b", true).unwrap();
        p.write_scene_body(&sc.id, "zh", "林晚舟望着雾港灯塔。").unwrap();
        p.close_revision_round().unwrap();
        assert!(!p.revision_ops(Some(&sc.id)).is_empty());
        assert!(p.export_body_text(&sc.id, "zh", "show", "all").contains("【+"));
        // annotation thread + status + report
        let body = p.read_scene_body(&sc.id, "zh");
        let pos = body.find("灯塔").unwrap();
        let ann = p.add_annotation(&sc.id, "zh", pos, pos + 6, "意象").unwrap();
        p.reply_annotation(&ann.id, "作者", "呼应结尾").unwrap();
        p.set_annotation_status(&ann.id, "resolved", "作者").unwrap();
        assert!(p.annotation_review_report().contains("呼应结尾"));
        // footnote insert/edit
        let end = p.read_scene_body(&sc.id, "zh").len();
        let note = p.insert_footnote(&sc.id, "zh", end, "雾港为虚构地名。", "footnote").unwrap();
        assert_eq!(p.footnotes(&sc.id, "zh")[0].label, note.label);
        // find/replace preview + rollback
        let query = FindQuery { pattern: "雾港".into(), scope: "project".into(),
            lang: "zh".into(), ..Default::default() };
        let matches = p.find_matches(&query, None, None).unwrap();
        assert!(!matches.is_empty());
        let report = p.apply_replace(&query, "雾城", &matches, &[]).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("雾城"));
        p.rollback_replace(&report.op_id).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("雾港"));
        // styles + goals + history
        let mut set = p.style_set();
        set.styles[0].font_size = 15.0;
        p.save_style_set(&set).unwrap();
        assert_eq!(p.style_set().styles[0].font_size, 15.0);
        p.set_goal(&WritingGoal { kind: "daily".into(), scope_id: String::new(),
            target: 500, deadline: 0, paused: false }).unwrap();
        assert!(p.goal_progresses(0, 0).iter().any(|g| g.kind == "daily"));
        assert_eq!(p.writing_history(7).len(), 7);
        // checks run + history compare
        let cancel = AtomicBool::new(false);
        let (issues, ms, cancelled) = p.run_all_checks(&cancel, &mut |_, _, _| {});
        assert!(!cancelled);
        p.save_check_run(&issues, ms, "smoke").unwrap();
        assert_eq!(p.check_runs(5).len(), 1);
        // AI candidate adopt/rollback (no model needed: candidate
        // recorded directly, adoption is the guarded write path)
        let body = p.read_scene_body(&sc.id, "zh");
        let start = body.find("望着").unwrap();
        let cid = p.record_candidate(&crate::ai::AiCandidate {
            group_id: "g".into(), scene_id: sc.id.clone(), lang: "zh".into(),
            sel_start: start as i64, sel_end: (start + 6) as i64,
            original: "望着".into(), candidate: "凝望".into(),
            model: "smoke".into(), ..Default::default() }).unwrap();
        p.adopt_candidate(&cid, &[]).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("凝望"));
        assert!(!p.ai_export_text(&sc.id, "zh", "exclude").contains("凝望"));
        p.rollback_candidate(&cid).unwrap();
        assert!(p.read_scene_body(&sc.id, "zh").contains("望着"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
