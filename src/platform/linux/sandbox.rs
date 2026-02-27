use super::denylist::build_denied_paths;
use std::path::PathBuf;
use std::{fs, os::unix::process::CommandExt, path::Path, process::Command};

use crate::platform::{exec_agent, project_root};
use crate::policy::collect_ignore_files;
use crate::{Error, Result};

const BWRAP_BINARY: &str = "bwrap";

fn ensure_placeholder_paths() -> Result<(PathBuf, PathBuf)> {
    let scratch_root = std::env::temp_dir().join("agentignore-bwrap");
    fs::create_dir_all(&scratch_root)?;

    // Bubblewrap bind-mounts require an existing source path. We reuse one
    // empty directory and one empty file as neutral placeholders.
    let empty_dir = scratch_root.join("empty-dir");
    fs::create_dir_all(&empty_dir)?;

    let empty_file = scratch_root.join("empty-file");
    if !empty_file.exists() {
        std::fs::File::create(&empty_file)?;
    }

    Ok((empty_dir, empty_file))
}

fn add_deny_mount(
    cmd: &mut Command,
    path: &Path,
    is_dir: bool,
    empty_dir: &Path,
    empty_file: &Path,
) {
    if is_dir {
        cmd.arg("--bind").arg(empty_dir).arg(path);
    } else {
        cmd.arg("--bind").arg(empty_file).arg(path);
    }
}

pub(crate) fn run_sandbox(agent: &str, agent_args: &[String]) -> Result<()> {
    let binary = which::which(agent).map_err(|source| Error::AgentNotFound {
        agent: agent.to_string(),
        source,
    })?;

    let root = project_root()?;
    if collect_ignore_files(&root).is_empty() {
        // No policy files means no restrictions, so execute the agent normally.
        return exec_agent(&binary, agent_args);
    }

    let bwrap = which::which(BWRAP_BINARY).map_err(|source| Error::SandboxToolNotFound {
        tool: BWRAP_BINARY,
        source,
    })?;

    let denied_paths = build_denied_paths(agent, &root)?;
    let current_dir = std::env::current_dir()?;
    let (empty_dir, empty_file) = ensure_placeholder_paths()?;

    let mut command = Command::new(&bwrap);
    command
        .arg("--die-with-parent")
        // Start from the host filesystem, then over-mount denied paths with
        // empty placeholders so they appear absent/unreadable to the agent.
        .arg("--bind")
        .arg("/")
        .arg("/")
        .arg("--proc")
        .arg("/proc")
        .arg("--dev")
        .arg("/dev")
        .arg("--chdir")
        .arg(&current_dir);

    for denied in denied_paths {
        add_deny_mount(
            &mut command,
            &denied.path,
            denied.is_dir,
            &empty_dir,
            &empty_file,
        );
    }

    let exec_error = command.arg(&binary).args(agent_args).exec();
    // `exec` only returns if process replacement failed.
    Err(Error::FailedToRunSandbox {
        command: bwrap.display().to_string(),
        source: exec_error,
    })
}
