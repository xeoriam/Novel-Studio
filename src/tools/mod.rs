//! External local tools integration (v0.5.0): system `git` CLI for
//! project version control and system `restic` CLI for encrypted
//! backup. Both are detected for real; when a tool is missing the UI
//! says so and shows install guidance — success is never faked.
//! Restic passwords are never written into project files or logs:
//! they come from a password file or the RESTIC_PASSWORD env var,
//! passed through the child process environment only.


use anyhow::{Result, bail};
use std::process::Command;


#[derive(Clone, Debug)]
pub struct ToolStatus {
    pub available: bool,
    pub version: String,
}

pub fn detect(tool: &str) -> ToolStatus {
    match Command::new(tool).arg("--version").output() {
        Ok(out) if out.status.success() => ToolStatus {
            available: true,
            version: String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
        },
        _ => ToolStatus { available: false, version: String::new() },
    }
}

pub(crate) fn run(cmd: &mut Command, what: &str) -> Result<String> {
    let out = cmd.output().map_err(|e| anyhow::anyhow!("{what} 无法执行: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("{what} 失败: {}", stderr.trim().lines().last().unwrap_or("未知错误"));
    }
}

pub(crate) mod git;
pub(crate) mod restic;

pub use git::*;
pub use restic::*;
