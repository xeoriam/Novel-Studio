//! v4.2.0 MCP local connection (案序 mechanism only, closed-source,
//! no code copied): external agents connect over stdio JSON-RPC
//! (the standard MCP transport) by launching
//! `novel-studio --mcp [--project <dir>]` as a subprocess.
//!
//! Safety model (red lines):
//! - **Default off**: layout.json `mcp_enabled` must be true, set by
//!   the user in Settings; otherwise `--mcp` refuses to serve.
//! - **No network port at all**: stdio only, local process only.
//! - **Tiered**: `mcp_level` = read (default) exposes read tools
//!   only; propose additionally exposes propose_scene_edit, which
//!   writes a proposal file under `Proposals/` and never touches
//!   the manuscript. The user accepts/rejects in the GUI; accepting
//!   snapshots first and is undoable. CLI flags can only downgrade.
//! - Project is opened read-only (concurrent with the GUI lock).
//! - Every tool call appends one line to
//!   `<data_root>/mcp-operations.jsonl` (tool/level/result summary,
//!   never manuscript text).

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::store::project::Project;
use crate::store::types::LayoutConfig;
use crate::store::util::{atomic_write, count_words, data_root, new_id, now_secs_pub};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpLevel {
    Read,
    Propose,
}

impl McpLevel {
    pub fn from_id(id: &str) -> Self {
        if id == "propose" { Self::Propose } else { Self::Read }
    }
    pub fn id(self) -> &'static str {
        match self { Self::Read => "read", Self::Propose => "propose" }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "只读",
            Self::Propose => "只读+提议写入",
        }
    }
    /// CLI may only downgrade the level the user granted in Settings.
    pub fn downgraded(self, requested: Option<&str>) -> Self {
        match (self, requested) {
            (Self::Propose, Some("read")) => Self::Read,
            (level, _) => level,
        }
    }
}

// ------------------------------------------------------------ proposals

/// One external-agent scene-edit proposal, stored as
/// `Proposals/<id>.json` in the project. The manuscript is only
/// changed when the user accepts in the GUI.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Proposal {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub scene_id: String,
    #[serde(default)]
    pub scene_title: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub new_body: String,
    /// pending / accepted / rejected / undone
    #[serde(default)]
    pub status: String,
    /// Body before acceptance (for undo), filled on accept.
    #[serde(default)]
    pub prev_body: String,
    #[serde(default)]
    pub decided_at: i64,
}

fn proposals_dir(project_dir: &Path) -> PathBuf {
    project_dir.join("Proposals")
}

pub fn write_proposal(project_dir: &Path, proposal: &Proposal) -> Result<PathBuf> {
    let path = proposals_dir(project_dir).join(format!("{}.json", proposal.id));
    atomic_write(&path, serde_json::to_string_pretty(proposal)?.as_bytes())
        .context("写入提议文件失败")?;
    Ok(path)
}

pub fn list_proposals(project_dir: &Path) -> Vec<Proposal> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(proposals_dir(project_dir)) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "json").unwrap_or(false) {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    if let Ok(prop) = serde_json::from_str::<Proposal>(&text) {
                        if !prop.id.is_empty() {
                            out.push(prop);
                        }
                    }
                }
            }
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.created_at));
    out
}

impl Project {
    pub fn proposals(&self) -> Vec<Proposal> {
        list_proposals(&self.dir)
    }

    fn load_proposal(&self, id: &str) -> Result<Proposal> {
        self.proposals()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| anyhow::anyhow!("提议不存在: {id}"))
    }

    /// Accept a pending proposal: snapshot current body first,
    /// record it for undo, then write the proposed body.
    /// Read-only instances are refused by ensure_writable.
    pub fn accept_proposal(&mut self, id: &str) -> Result<String> {
        self.ensure_writable("接受外部提议")?;
        let mut prop = self.load_proposal(id)?;
        anyhow::ensure!(prop.status == "pending",
            "提议状态为 {}，只有待确认提议可接受", prop.status);
        let lang = if prop.lang.is_empty() { "zh" } else { &prop.lang };
        let _ = self.snapshot_scene(&prop.scene_id, lang, "接受外部提议前自动快照");
        prop.prev_body = self.read_scene_body(&prop.scene_id, lang);
        self.write_scene_body(&prop.scene_id, lang, &prop.new_body)?;
        prop.status = "accepted".into();
        prop.decided_at = now_secs_pub();
        write_proposal(&self.dir, &prop)?;
        self.log_activity(&format!(
            "接受外部智能体提议：场景「{}」", prop.scene_title));
        Ok(prop.scene_title)
    }

    /// Reject a pending proposal (record kept, manuscript untouched).
    pub fn reject_proposal(&mut self, id: &str) -> Result<()> {
        self.ensure_writable("拒绝外部提议")?;
        let mut prop = self.load_proposal(id)?;
        anyhow::ensure!(prop.status == "pending",
            "提议状态为 {}，只有待确认提议可拒绝", prop.status);
        prop.status = "rejected".into();
        prop.decided_at = now_secs_pub();
        write_proposal(&self.dir, &prop)?;
        Ok(())
    }

    /// Undo an accepted proposal: restore the pre-accept body
    /// (current body is snapshotted first, so undo is reversible).
    pub fn undo_proposal(&mut self, id: &str) -> Result<String> {
        self.ensure_writable("撤销外部提议")?;
        let mut prop = self.load_proposal(id)?;
        anyhow::ensure!(prop.status == "accepted",
            "提议状态为 {}，只有已接受提议可撤销", prop.status);
        let lang = if prop.lang.is_empty() { "zh" } else { &prop.lang };
        let _ = self.snapshot_scene(&prop.scene_id, lang, "撤销外部提议前自动快照");
        let prev = prop.prev_body.clone();
        self.write_scene_body(&prop.scene_id, lang, &prev)?;
        prop.status = "undone".into();
        prop.decided_at = now_secs_pub();
        write_proposal(&self.dir, &prop)?;
        self.log_activity(&format!(
            "撤销外部智能体提议：场景「{}」", prop.scene_title));
        Ok(prop.scene_title)
    }
}

// ------------------------------------------------------------ MCP server

struct Server {
    project: Project,
    level: McpLevel,
    root: PathBuf,
}

fn tool_defs(level: McpLevel) -> serde_json::Value {
    let mut tools = vec![
        serde_json::json!({
            "name": "novel_project_info",
            "description": "项目信息：名称/简介/字数/章节场景人物设定计数",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        serde_json::json!({
            "name": "novel_list_structure",
            "description": "章节与场景结构（id/标题/状态/POV/地点/冲突）",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        serde_json::json!({
            "name": "novel_read_scene",
            "description": "读取一个场景正文（Markdown）",
            "inputSchema": {"type": "object", "properties": {
                "scene_id": {"type": "string"},
                "lang": {"type": "string", "enum": ["zh", "en"], "default": "zh"}
            }, "required": ["scene_id"]}
        }),
        serde_json::json!({
            "name": "novel_list_characters",
            "description": "人物档案列表",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        serde_json::json!({
            "name": "novel_list_world",
            "description": "世界观设定条目列表",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        serde_json::json!({
            "name": "novel_search",
            "description": "全文搜索场景/人物/设定",
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string"}
            }, "required": ["query"]}
        }),
    ];
    if level == McpLevel::Propose {
        tools.push(serde_json::json!({
            "name": "novel_propose_scene_edit",
            "description": "提议修改一个场景正文：只生成提议文件，不改原稿；用户在 Novel Studio 里确认后才落稿，接受可撤销",
            "inputSchema": {"type": "object", "properties": {
                "scene_id": {"type": "string"},
                "lang": {"type": "string", "enum": ["zh", "en"], "default": "zh"},
                "new_body": {"type": "string"},
                "note": {"type": "string"}
            }, "required": ["scene_id", "new_body"]}
        }));
    }
    serde_json::Value::Array(tools)
}

impl Server {
    fn log_op(&self, tool: &str, ok: bool, summary: &str) {
        let line = serde_json::json!({
            "at": now_secs_pub(),
            "tool": tool,
            "level": self.level.id(),
            "project": self.project.meta.name,
            "ok": ok,
            "summary": summary,
        });
        let path = self.root.join("mcp-operations.jsonl");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true).append(true).open(&path)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    fn call_tool(&mut self, name: &str, args: &serde_json::Value)
        -> std::result::Result<serde_json::Value, String>
    {
        let p = &self.project;
        match name {
            "novel_project_info" => {
                let s = p.stats();
                Ok(serde_json::json!({
                    "name": p.meta.name,
                    "description": p.meta.description,
                    "language": p.meta.language,
                    "status": p.meta.status,
                    "target_words": p.meta.target_words,
                    "total_words": s.total_words,
                    "chapters": s.chapter_count,
                    "scenes": s.scene_count,
                    "characters": s.character_count,
                    "world_entries": s.world_count,
                    "access_level": self.level.id(),
                }))
            }
            "novel_list_structure" => {
                let chapters: Vec<_> = p.chapters().iter().map(|ch| {
                    let scenes: Vec<_> = p.scenes(&ch.id).iter().map(|sc| {
                        serde_json::json!({
                            "scene_id": sc.id, "title": sc.title,
                            "status": sc.status, "pov": sc.pov,
                            "location": sc.location, "conflict": sc.conflict,
                        })
                    }).collect();
                    serde_json::json!({
                        "chapter_id": ch.id, "title": ch.title,
                        "status": ch.status, "scenes": scenes,
                    })
                }).collect();
                Ok(serde_json::json!({ "chapters": chapters }))
            }
            "novel_read_scene" => {
                let scene_id = args["scene_id"].as_str()
                    .ok_or("缺少 scene_id")?;
                let lang = args["lang"].as_str().unwrap_or("zh");
                let scene = p.all_scenes().into_iter()
                    .find(|s| s.id == scene_id)
                    .ok_or_else(|| format!("场景不存在: {scene_id}"))?;
                let body = p.read_scene_body(scene_id, lang);
                Ok(serde_json::json!({
                    "scene_id": scene.id, "title": scene.title,
                    "lang": lang, "words": count_words(&body),
                    "body": body,
                }))
            }
            "novel_list_characters" => {
                let list: Vec<_> = p.characters().iter().map(|c| {
                    serde_json::json!({
                        "id": c.id, "name": c.name, "aliases": c.aliases,
                        "identity": c.identity, "goal": c.goal,
                        "personality": c.personality,
                        "background": c.background,
                        "relationships": c.relationships,
                        "arc": c.arc, "status": c.status,
                    })
                }).collect();
                Ok(serde_json::json!({ "characters": list }))
            }
            "novel_list_world" => {
                let list: Vec<_> = p.world_entries().iter().map(|w| {
                    serde_json::json!({
                        "id": w.id, "category": w.category,
                        "title": w.title, "body": w.body,
                        "tags": w.tags, "status": w.status,
                    })
                }).collect();
                Ok(serde_json::json!({ "world_entries": list }))
            }
            "novel_search" => {
                let query = args["query"].as_str().ok_or("缺少 query")?;
                let hits: Vec<_> = p.search(query).iter().take(50).map(|h| {
                    serde_json::json!({
                        "kind": h.kind, "id": h.id,
                        "chapter_id": h.chapter_id, "title": h.title,
                        "snippet": h.snippet,
                    })
                }).collect();
                Ok(serde_json::json!({ "hits": hits }))
            }
            "novel_propose_scene_edit" => {
                if self.level != McpLevel::Propose {
                    return Err("当前 MCP 级别为只读，提议写入未开启\
                        （在 Novel Studio 设置里改级别）".into());
                }
                let scene_id = args["scene_id"].as_str()
                    .ok_or("缺少 scene_id")?;
                let new_body = args["new_body"].as_str()
                    .ok_or("缺少 new_body")?;
                let lang = args["lang"].as_str().unwrap_or("zh");
                let scene = p.all_scenes().into_iter()
                    .find(|s| s.id == scene_id)
                    .ok_or_else(|| format!("场景不存在: {scene_id}"))?;
                let prop = Proposal {
                    id: new_id("prop"),
                    created_at: now_secs_pub(),
                    scene_id: scene.id.clone(),
                    scene_title: scene.title.clone(),
                    lang: lang.to_string(),
                    note: args["note"].as_str().unwrap_or("").to_string(),
                    new_body: new_body.to_string(),
                    status: "pending".into(),
                    prev_body: String::new(),
                    decided_at: 0,
                };
                let id = prop.id.clone();
                write_proposal(&p.dir, &prop)
                    .map_err(|e| format!("提议写入失败: {e}"))?;
                Ok(serde_json::json!({
                    "proposal_id": id,
                    "status": "pending",
                    "scene_title": scene.title,
                    "note": "提议已生成，原稿未改动；请用户在 Novel Studio 书桌页「外部提议」确认",
                }))
            }
            other => Err(format!("未知工具: {other}")),
        }
    }

    /// Handle one JSON-RPC message; None = notification, no reply.
    fn handle(&mut self, msg: &serde_json::Value) -> Option<serde_json::Value> {
        let method = msg["method"].as_str().unwrap_or("");
        let id = msg.get("id").cloned();
        let reply = |result: serde_json::Value| {
            id.clone().map(|id| serde_json::json!({
                "jsonrpc": "2.0", "id": id, "result": result
            }))
        };
        let reply_err = |code: i64, message: String| {
            id.clone().map(|id| serde_json::json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": code, "message": message}
            }))
        };
        match method {
            "initialize" => {
                let version = msg["params"]["protocolVersion"]
                    .as_str().unwrap_or("2024-11-05");
                reply(serde_json::json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {
                        "name": "novel-studio",
                        "version": crate::doctor::VERSION,
                    },
                    "instructions": format!(
                        "Novel Studio 本地项目《{}》，访问级别：{}。{}",
                        self.project.meta.name,
                        self.level.label(),
                        if self.level == McpLevel::Propose {
                            "写入只能提议，用户确认才落稿。"
                        } else {
                            "只读，写入工具未开启。"
                        }),
                }))
            }
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => reply(serde_json::json!({})),
            "tools/list" => reply(serde_json::json!({
                "tools": tool_defs(self.level)
            })),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments")
                    .cloned().unwrap_or(serde_json::json!({}));
                match self.call_tool(name, &args) {
                    Ok(value) => {
                        self.log_op(name, true, "ok");
                        reply(serde_json::json!({
                            "content": [{
                                "type": "text",
                                "text": value.to_string(),
                            }],
                            "isError": false,
                        }))
                    }
                    Err(e) => {
                        self.log_op(name, false, &e);
                        reply(serde_json::json!({
                            "content": [{"type": "text", "text": e}],
                            "isError": true,
                        }))
                    }
                }
            }
            _ => reply_err(-32601, format!("未知方法: {method}")),
        }
    }
}

/// Entry point for `novel-studio --mcp [--project <dir>]
/// [--level read]`. Returns process exit code.
pub fn run_mcp(args: &[String]) -> i32 {
    let root = data_root();
    let layout = LayoutConfig::load(&root);
    if !layout.mcp_enabled {
        eprintln!(
            "MCP 本机连接默认关闭，未开启不服务。请在 Novel Studio \
             设置 → 数据与隐私 → MCP 本机连接 里开启（默认只读）。");
        return 2;
    }
    let mut project_dir: Option<PathBuf> = None;
    let mut requested_level: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => {
                i += 1;
                project_dir = args.get(i).map(PathBuf::from);
            }
            "--level" => {
                i += 1;
                requested_level = args.get(i).cloned();
            }
            other => {
                eprintln!("--mcp 未知参数: {other}");
                return 2;
            }
        }
        i += 1;
    }
    let dir = match project_dir {
        Some(d) => d,
        None => match crate::store::list_projects(&root).into_iter().next() {
            Some(info) => info.dir,
            None => {
                eprintln!("--mcp：数据目录下没有项目，请用 --project 指定项目目录");
                return 2;
            }
        },
    };
    let project = match Project::open_read_only(&dir) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("--mcp：只读打开项目失败 {}: {e}", dir.display());
            return 2;
        }
    };
    let level = McpLevel::from_id(&layout.mcp_level)
        .downgraded(requested_level.as_deref());
    let mut server = Server { project, level, root };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(resp) = server.handle(&msg) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_project(tag: &str) -> (PathBuf, Project) {
        let root = std::env::temp_dir()
            .join(format!("ns-mcp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut p = Project::create(&root, "MCP测试", "", "zh", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "开场").unwrap();
        p.write_scene_body(&sc.id, "zh", "雾港的灯塔亮了。").unwrap();
        (root, p)
    }

    #[test]
    fn level_downgrade_only() {
        assert_eq!(McpLevel::from_id("propose"), McpLevel::Propose);
        assert_eq!(McpLevel::from_id(""), McpLevel::Read);
        assert_eq!(McpLevel::Propose.downgraded(Some("read")), McpLevel::Read);
        assert_eq!(McpLevel::Read.downgraded(Some("propose")), McpLevel::Read,
            "CLI cannot elevate beyond Settings");
        let read_tools = tool_defs(McpLevel::Read).as_array().unwrap().len();
        let propose_tools = tool_defs(McpLevel::Propose).as_array().unwrap().len();
        assert_eq!(propose_tools, read_tools + 1);
    }

    #[test]
    fn protocol_initialize_list_call_and_readonly_refusal() {
        let (root, p) = test_project("proto");
        let dir = p.dir.clone();
        drop(p);
        let ro = Project::open_read_only(&dir).unwrap();
        let mut server = Server {
            project: ro, level: McpLevel::Read, root: root.clone(),
        };
        let init = server.handle(&serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2024-11-05"}
        })).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "novel-studio");
        let list = server.handle(&serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/list"
        })).unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap()
            .iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"novel_read_scene"));
        assert!(!names.contains(&"novel_propose_scene_edit"),
            "read level must not expose propose tool");
        let info = server.handle(&serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "novel_project_info", "arguments": {}}
        })).unwrap();
        assert_eq!(info["result"]["isError"], false);
        // propose call refused at read level even if invoked directly
        let refused = server.handle(&serde_json::json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": "novel_propose_scene_edit",
                       "arguments": {"scene_id": "x", "new_body": "y"}}
        })).unwrap();
        assert_eq!(refused["result"]["isError"], true);
        assert!(list_proposals(&dir).is_empty());
        // operation log written outside the project
        let log = std::fs::read_to_string(root.join("mcp-operations.jsonl"))
            .unwrap();
        assert!(log.contains("novel_project_info"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn proposal_accept_reject_undo_cycle() {
        let (root, mut p) = test_project("prop");
        let scene_id = p.all_scenes()[0].id.clone();
        let prop = Proposal {
            id: new_id("prop"),
            created_at: now_secs_pub(),
            scene_id: scene_id.clone(),
            scene_title: "开场".into(),
            lang: "zh".into(),
            note: "润色".into(),
            new_body: "雾港的灯塔在雨里亮了。".into(),
            status: "pending".into(),
            prev_body: String::new(),
            decided_at: 0,
        };
        write_proposal(&p.dir, &prop).unwrap();
        // manuscript untouched until accept
        assert_eq!(p.read_scene_body(&scene_id, "zh"), "雾港的灯塔亮了。");
        p.accept_proposal(&prop.id).unwrap();
        assert_eq!(p.read_scene_body(&scene_id, "zh"), "雾港的灯塔在雨里亮了。");
        assert!(p.accept_proposal(&prop.id).is_err(), "no double accept");
        p.undo_proposal(&prop.id).unwrap();
        assert_eq!(p.read_scene_body(&scene_id, "zh"), "雾港的灯塔亮了。");
        // reject path
        let prop2 = Proposal {
            id: new_id("prop"), status: "pending".into(),
            scene_id: scene_id.clone(), scene_title: "开场".into(),
            lang: "zh".into(), new_body: "别的".into(),
            ..Default::default()
        };
        write_proposal(&p.dir, &prop2).unwrap();
        p.reject_proposal(&prop2.id).unwrap();
        assert_eq!(p.read_scene_body(&scene_id, "zh"), "雾港的灯塔亮了。");
        // read-only instance cannot accept
        let prop3 = Proposal {
            id: new_id("prop"), status: "pending".into(),
            scene_id, scene_title: "开场".into(), lang: "zh".into(),
            new_body: "别的".into(), ..Default::default()
        };
        write_proposal(&p.dir, &prop3).unwrap();
        let mut ro = Project::open_read_only(&p.dir).unwrap();
        assert!(ro.accept_proposal(&prop3.id).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
