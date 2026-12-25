//! Fault injection (v0.9.1 R-39): export interruption, network
//! disconnect, Ollama timeout (mock server), multi-instance
//! preemption. Every case asserts the original project /
//! Markdown is unchanged afterwards.

use crate::ai;
use crate::export::{CancelToken, CompilePreset, ExportOptions};
use crate::store::Project;
use std::io::{Read, Write};
use std::path::PathBuf;

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("novel-studio-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample(tag: &str) -> (PathBuf, Project, String) {
    let root = temp_root(tag);
    let mut p = Project::create(&root, "故障注入", "", "中文", 0).unwrap();
    let ch = p.add_chapter("第一章").unwrap();
    let sc = p.add_scene(&ch.id, "抵达").unwrap();
    p.write_scene_body(&sc.id, "zh", "林晚舟望着雾港灯塔。").unwrap();
    (root, p, sc.id)
}

#[test]
fn fault_export_interruption_leaves_project_unchanged() {
    let (root, mut p, sc) = sample("fault-export-v091");
    let before = p.read_scene_body(&sc, "zh");
    let mut preset = CompilePreset::default();
    preset.formats = vec!["md".into(), "pdf".into()];
    preset.safety_snapshot = false;
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = p.compile(&preset, &ExportOptions::base(), false,
                           &cancel, &mut |_| {});
    assert!(result.is_err(), "cancelled compile must error");
    assert_eq!(p.read_scene_body(&sc, "zh"), before);
    // and a fresh compile of the same book still works
    let outcome = p.compile(&preset, &ExportOptions::base(), false,
                            &CancelToken::new(), &mut |_| {}).unwrap();
    assert_eq!(outcome.files.len(), 2);
    assert_eq!(p.read_scene_body(&sc, "zh"), before);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn fault_network_disconnect_classified_and_no_network_when_off() {
    // remote default off: refuses before any socket
    let off = ai::RemoteConfig::default();
    let err = ai::generate_remote(&off, "hi", 0.7, 2).unwrap_err();
    assert!(err.to_string().contains("默认关闭"), "{err}");
    // enabled but unreachable LAN address: classified, no hang
    let cfg = ai::RemoteConfig {
        enabled: true, base_url: "http://127.0.0.1:9/v1".into(),
        model: "m".into(), api_key: "sk-should-not-leak".into(),
    };
    let err = ai::generate_remote(&cfg, "hi", 0.7, 2).unwrap_err();
    assert!(!err.to_string().contains("sk-should-not-leak"),
            "key must never appear in errors: {err}");
    // Ollama disconnect
    let err = ai::list_models_at("127.0.0.1:9").unwrap_err();
    let kind = ai::classify_ai_failure(&err.to_string());
    assert!(matches!(kind, ai::AiFailureKind::NotConnected
                     | ai::AiFailureKind::Other), "{kind:?} {err}");
}

#[test]
fn fault_ollama_timeout_mock_server() {
    // Mock server that accepts then stalls past the client timeout.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            std::thread::sleep(std::time::Duration::from_secs(3));
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        }
    });
    let started = std::time::Instant::now();
    let err = ai::generate_at_timeout(&addr, "m", "hi", 1).unwrap_err();
    assert!(started.elapsed().as_secs() < 3,
            "client must time out, not wait for the server");
    let kind = ai::classify_ai_failure(&err.to_string());
    assert!(matches!(kind, ai::AiFailureKind::Timeout
                     | ai::AiFailureKind::Other), "{kind:?} {err}");
}

#[test]
fn fault_multi_instance_preemption_read_only_protects_original() {
    let (root, mut p, sc) = sample("fault-lock-v091");
    let before = p.read_scene_body(&sc, "zh");
    // second instance: read-only open succeeds, every new
    // v0.9.1 write path is rejected, original unchanged
    let mut second = Project::open_read_only(&p.dir).unwrap();
    assert!(second.is_read_only());
    assert!(second.write_scene_body(&sc, "zh", "篡改").is_err());
    assert!(second.start_revision_round("", "#c0392b", true).is_err());
    assert!(second.set_goal(&crate::store::WritingGoal {
        kind: "daily".into(), scope_id: String::new(), target: 100,
        deadline: 0, paused: false }).is_err());
    assert!(second.save_check_run(&[], 0, "").is_err());
    assert!(second.record_candidate(&ai::AiCandidate {
        scene_id: sc.clone(), lang: "zh".into(), original: "x".into(),
        candidate: "y".into(), ..Default::default() }).is_err());
    assert_eq!(p.read_scene_body(&sc, "zh"), before);
    drop(second);
    // holder still writable after the preemption attempt
    p.write_scene_body(&sc, "zh", "林晚舟望着雾港灯塔，雾散了。").unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
