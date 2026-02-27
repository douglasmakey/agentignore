mod sandbox;

pub use crate::Result;
pub use sandbox::generate_sandbox;

pub(crate) fn run_agent(agent: &str, agent_args: &[String]) -> Result<()> {
    sandbox::run_sandbox(agent, agent_args)
}
