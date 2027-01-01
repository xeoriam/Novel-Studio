//! Novel Studio v4.4.0 — Local-first novel creation workspace.
//! Rust + GPUI native desktop app (Linux / Wayland / Niri first). No WebView.
//!
//! Module map: `ui` (GPUI pages/components), `store` (local-first
//! storage), `checks` (consistency rules), `export` (book export),
//! `ai` (Ollama / prompts / RAG primitives), `tools` (Git / Restic),
//! `doctor` (`--doctor` self-check), `theme` (design tokens).

mod a11y;
mod canvas;
mod closeout;
mod commands;
mod delivery;
mod guide;
mod mcp;
mod ai;
mod checks;
mod doctor;
mod editor_kernel;
mod export;
mod graph;
mod nocturne;
mod paging;
mod presentation;
#[cfg(test)]
mod fault_tests;
#[cfg(test)]
mod smoke_logic;
mod store;
mod theme;
mod tools;
mod ui;
mod update;
mod v2;
mod v3;

use gpui::prelude::*;
use gpui::*;
use gpui_component::{
    Root,
    theme::{Theme, ThemeMode},
};
use gpui_platform::application;

use ui::NovelStudio;

fn main() {
    // CLI (v0.6.0 起): --doctor / --version / --help run without a GUI.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|a| a.as_str()) {
        Some("--doctor") => std::process::exit(doctor::run_doctor()),
        Some("--contrast-audit") => std::process::exit(doctor::run_contrast_audit()),
        Some("--check-update") => {
            // Manual file check; v2.1.0 also checks on startup
            // in background when enabled (silent on failure).
            match args.get(1) {
                Some(path) => std::process::exit(doctor::run_check_update(path)),
                None => {
                    eprintln!("用法: novel-studio --check-update <更新清单.json>（手动检查本地清单）");
                    std::process::exit(2);
                }
            }
        }
        Some("--closeout-report") => {
            std::process::exit(closeout::run_closeout_report());
        }
        Some("--export-sample-epub") => {
            match args.get(1) {
                Some(path) => std::process::exit(closeout::run_export_sample_epub(path)),
                None => {
                    eprintln!("用法: novel-studio --export-sample-epub <输出.epub>");
                    std::process::exit(2);
                }
            }
        }
        Some("--mcp") => {
            // v4.3.0 MCP local connection (stdio, default off).
            std::process::exit(mcp::run_mcp(&args[1..]));
        }
        Some("--version") | Some("-V") => {
            println!("novel-studio {}", doctor::VERSION);
            return;
        }
        Some("--help") | Some("-h") => {
            doctor::print_help();
            return;
        }
        Some(other) => {
            eprintln!("未知参数: {other}\n");
            doctor::print_help();
            std::process::exit(2);
        }
        None => {}
    }
    application().run(|cx: &mut App| {
        gpui_component::init(cx);
        // Default Auto: start dark, then sync to system appearance on open.
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("Novel Studio {}", doctor::VERSION).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx| NovelStudio::new(window, cx));
                view.update(cx, |this, cx| this.sync_component_theme(window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
