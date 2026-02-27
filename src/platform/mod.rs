#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;

pub(crate) fn project_root() -> crate::Result<std::path::PathBuf> {
    let current_dir = std::env::current_dir()?;
    Ok(current_dir.canonicalize().unwrap_or(current_dir))
}

#[cfg(unix)]
pub(crate) fn exec_agent(binary: &std::path::Path, agent_args: &[String]) -> crate::Result<()> {
    use std::os::unix::process::CommandExt;

    let exec_error = std::process::Command::new(binary).args(agent_args).exec();
    Err(crate::Error::FailedToRunAgent {
        command: binary.display().to_string(),
        source: exec_error,
    })
}
