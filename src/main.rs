mod error;
mod platform;
mod policy;

use clap::{Parser, Subcommand};
pub use error::{Error, Result};
use std::error::Error as _;
use std::path::PathBuf;

#[derive(Subcommand)]
enum Command {
    // macOS sandbox profile command (explicitly unsupported on other platforms).
    #[command(name = "generate-sandbox")]
    GenerateSandbox {
        agent: String,
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    // Pass-through command for agent execution.
    /// `agentignore <agent> [args...]` — resolves the binary from PATH and runs it sandboxed.
    ///
    /// Set up shell aliases to use this wrapper transparently:
    ///   alias claude="agentignore claude"
    #[command(external_subcommand)]
    Agent(Vec<String>),
}

#[derive(Parser)]
#[command(
    name = "agentignore",
    about = "Enforce .agentignore rules.",
    allow_external_subcommands = true,
    after_help = ""
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[cfg(target_os = "macos")]
fn run_agent(agent: &str, agent_args: &[String]) -> std::result::Result<(), Error> {
    platform::macos::run_agent(agent, agent_args)
}

#[cfg(target_os = "linux")]
fn run_agent(agent: &str, agent_args: &[String]) -> std::result::Result<(), Error> {
    platform::linux::run_agent(agent, agent_args)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn run_agent(_agent: &str, _agent_args: &[String]) -> std::result::Result<(), Error> {
    Err(Error::UnsupportedPlatform {
        platform: std::env::consts::OS.to_string(),
        operation: "sandboxed agent execution",
    })
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::GenerateSandbox { agent, output } => {
            #[cfg(target_os = "macos")]
            {
                platform::macos::generate_sandbox(&agent, output.as_deref())
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (agent, output);
                Err(Error::UnsupportedPlatform {
                    platform: std::env::consts::OS.to_string(),
                    operation: "sandbox profile generation",
                })
            }
        }
        Command::Agent(args) => {
            let (agent, agent_args) = args.split_first().ok_or(Error::MissingAgentCommand)?;
            run_agent(agent, agent_args)
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");

        let mut source = error.source();
        while let Some(cause) = source {
            eprintln!("  caused by: {cause}");
            source = cause.source();
        }

        std::process::exit(1);
    }
}
