use std::path::PathBuf;
use thiserror::Error as ThisError;

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Debug, ThisError)]
pub enum Error {
    // Internal
    #[error("no .agentignore files were found under {root}")]
    NoIgnoreFilesDetected { root: PathBuf },
    #[error("missing agent command")]
    MissingAgentCommand,
    #[error("agent binary '{agent}' was not found in PATH")]
    AgentNotFound {
        agent: String,
        #[source]
        source: which::Error,
    },
    #[error("operation '{operation}' is not supported on platform '{platform}'")]
    UnsupportedPlatform {
        platform: String,
        operation: &'static str,
    },
    #[error("sandbox runtime '{tool}' was not found in PATH")]
    SandboxToolNotFound {
        tool: &'static str,
        #[source]
        source: which::Error,
    },
    // macOS
    #[error("failed to create sandbox profile at {path}")]
    FailedToCreateSandboxProfile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to execute sandbox command '{command}'")]
    FailedToRunSandbox {
        command: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to execute agent command '{command}'")]
    FailedToRunAgent {
        command: String,
        #[source]
        source: std::io::Error,
    },

    // External
    #[error("I/O operation failed")]
    Io(#[from] std::io::Error),
    #[error("environment variable operation failed")]
    Env(#[from] std::env::VarError),
}
