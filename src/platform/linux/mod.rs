mod denylist;
mod sandbox;

pub use crate::Result;

pub(crate) fn run_agent(agent: &str, agent_args: &[String]) -> Result<()> {
    sandbox::run_sandbox(agent, agent_args)
}
