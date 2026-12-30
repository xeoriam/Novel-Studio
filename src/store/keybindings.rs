//! Configurable keybindings: defaults, normalization, conflicts.

use std::collections::HashMap;

/// Default keybindings (command -> binding). User overrides live in
/// layout.json; conflicts are detected, never silently accepted.
pub fn default_keybindings() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("palette", "命令面板", "ctrl+k"),
        ("search", "项目搜索", "ctrl+p"),
        ("find", "当前场景查找", "ctrl+f"),
        ("save", "保存快照", "ctrl+s"),
        ("focus", "专注模式", "ctrl+shift+f"),
        ("explorer", "显示/隐藏 Explorer", "ctrl+b"),
        ("inspector", "显示/隐藏 Inspector", "ctrl+j"),
        ("settings", "设置", "ctrl+,"),
        ("help", "快捷键速查", "ctrl+/"),
    ]
}

pub fn normalize_binding(s: &str) -> String {
    let mut mods: Vec<&str> = Vec::new();
    let mut key = "";
    let lowered = s.to_lowercase();
    for part in lowered.split('+') {
        match part.trim() {
            "ctrl" | "control" => mods.push("ctrl"),
            "shift" => mods.push("shift"),
            "alt" => mods.push("alt"),
            "cmd" | "meta" | "super" => mods.push("meta"),
            other => key = other,
        }
    }
    mods.sort();
    mods.dedup();
    if key.is_empty() {
        return String::new();
    }
    if mods.is_empty() {
        key.to_string()
    } else {
        format!("{}+{}", mods.join("+"), key)
    }
}

/// Effective bindings = defaults merged with user overrides.
/// Returns (command, label, binding) rows.
pub fn effective_keybindings(
    overrides: &HashMap<String, String>,
) -> Vec<(String, String, String)> {
    default_keybindings()
        .into_iter()
        .map(|(cmd, label, def)| {
            let binding = overrides
                .get(cmd)
                .map(|b| normalize_binding(b))
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| def.to_string());
            (cmd.to_string(), label.to_string(), binding)
        })
        .collect()
}

/// Commands sharing one binding (conflicts to warn about).
pub fn keybinding_conflicts(rows: &[(String, String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..rows.len() {
        for j in (i + 1)..rows.len() {
            if rows[i].2 == rows[j].2 && !rows[i].2.is_empty() {
                out.push(format!(
                    "「{}」与「{}」都绑定了 {}",
                    rows[i].1, rows[j].1, rows[i].2
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::*;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keybindings_and_reorder_pure() {
        assert_eq!(normalize_binding("Control+Shift+F"), "ctrl+shift+f");
        assert_eq!(normalize_binding("ctrl + k"), "ctrl+k");
        assert_eq!(normalize_binding(""), "");
        let mut overrides = HashMap::new();
        overrides.insert("palette".to_string(), "ctrl+shift+p".to_string());
        overrides.insert("search".to_string(), "ctrl+shift+p".to_string());
        let rows = effective_keybindings(&overrides);
        assert_eq!(rows.iter().find(|r| r.0 == "palette").unwrap().2, "ctrl+shift+p");
        assert_eq!(keybinding_conflicts(&rows).len(), 1);
        assert!(keybinding_conflicts(&effective_keybindings(&HashMap::new())).is_empty());
        let ids = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(reorder_ids(&ids, "c", 0), vec!["c", "a", "b"]);
        assert_eq!(reorder_ids(&ids, "a", 99), vec!["b", "c", "a"]);
        assert_eq!(reorder_ids(&ids, "x", 0), ids);
        // layout v0.5 fields roundtrip + old json still loads
        let root = temp_root("layout-v05");
        let mut cfg = LayoutConfig::default();
        cfg.keybindings.insert("palette".into(), "ctrl+shift+p".into());
        cfg.tab_order = vec!["scene:c:s".into()];
        cfg.embed_model = "bge-m3".into();
        cfg.save(&root).unwrap();
        let loaded = LayoutConfig::load(&root);
        assert_eq!(loaded.keybindings["palette"], "ctrl+shift+p");
        assert_eq!(loaded.tab_order.len(), 1);
        std::fs::write(root.join("layout.json"), r#"{"theme":"dark"}"#).unwrap();
        let old = LayoutConfig::load(&root);
        assert_eq!(old.theme, "dark");
        assert!(old.keybindings.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
