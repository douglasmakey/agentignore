# agentignore

`agentignore` is a small Rust CLI that enforces `.agentignore` rules by launching an agent command inside an OS sandbox.

It lets you keep local paths visible to you but hidden from specific AI agents (or all agents), using rules that live in `.agentignore` files across your project tree.

## Why I built this

In my workflow, I use different agents for internal analysis, proposal notes, and PoC features. I wanted a simple way to keep those contexts separated, so one agent does not accidentally read or mix another agent's working context.

## What it does

- Recursively finds `.agentignore` files under the current working directory.
- Parses global rules and agent-specific rules (`@agent pattern`).
- Resolves matching paths.
- Applies sandboxing only when at least one `.agentignore` file exists.
- Runs the agent normally (no sandbox) when no `.agentignore` files are found.

## Supported platforms

- `macOS`: supported via `sandbox-exec`.
- `Linux`: supported via `bubblewrap` (`bwrap`).
- Other platforms: currently unsupported.

## Installation

Download the binary from the [releases](https://github.com/douglasmakey/agentignore/releases) page and place it in a directory that’s included in your `$PATH`.

Alternatively, on macOS or Linux with Homebrew installed, you can install it by running:

```bash
brew install douglasmakey/tap/agentignore
```

To build from source:

```bash
cargo build --release
```

Binary path:

```text
target/release/agentignore
```

## Quick start

1. Add one or more `.agentignore` files to your repository.
2. Add rules:

```text
# Global (applies to every agent)
.privates/
secrets.env
*.key

# Agent-specific
@claude .internals/codex/
@codex .internals/claude/

# branch/worktree
@codex ../myrepo-gemini-feature1/
@gemini ../myrepo-codex-feature1/
```

3. Run the agent through the wrapper; ideally, use aliases.

```bash
agentignore claude --help
agentignore codex chat "summarize this repo"
```

4. Add shell aliases so you can keep using the original command names:

```bash
alias claude='agentignore claude'
alias codex='agentignore codex'
```

After this, calling `claude ...` or `codex ...` automatically runs through `agentignore`.

## Use aliases (recommended)

The intended daily workflow is to alias each agent command once in your shell config
(`~/.zshrc`, `~/.bashrc`, etc.) so you do not need to type `agentignore` every time.

Example:

```bash
alias claude='agentignore claude'
alias codex='agentignore codex'
```

Then use agents normally:

```bash
claude --help
codex chat "summarize this repo"
```

## Rule syntax

- Blank lines and `# comments` are ignored.
- `@agent pattern` applies only to that agent.
- `pattern` without `@agent` applies globally.
- Trailing `/` means directory intent.
- Wildcards (`*`, `?`, `[]`) are supported.

Rules are evaluated relative to the directory that contains the `.agentignore` file where the rule was declared.

## When sandboxing is applied

- If one or more `.agentignore` files exist under the current directory: `agentignore` applies sandbox restrictions.
- If no `.agentignore` files exist: `agentignore` directly runs the target agent command without sandboxing.
- This behavior is the same on macOS and Linux.

Example (no policy files in current directory):

```bash
agentignore claude
# behaves like: claude
```

## Command reference

Run an agent command with automatic sandbox behavior:

```bash
agentignore <agent> [args...]
```

Generate a macOS sandbox profile without running an agent:

```bash
agentignore generate-sandbox <agent> [--output <file>]
```

Notes:

- `generate-sandbox` is only available on macOS.
- `agentignore <agent> ...` only sandboxes when `.agentignore` files are present.
- If no `.agentignore` files are found, it runs the agent normally.

## Linux requirements

- `bwrap` must be available in `PATH`.

Example installation:

```bash
# Debian/Ubuntu
sudo apt-get install bubblewrap

# Fedora
sudo dnf install bubblewrap
```

## macOS requirements

- `sandbox-exec` should already be available in your `PATH`.

## Development

Run tests:

```bash
cargo test
```

Format and lint (recommended):

```bash
cargo fmt
cargo clippy --all-targets --all-features
```

## Troubleshooting

- `missing agent command`: pass an agent binary name after `agentignore`.
- `agent binary 'X' was not found in PATH`: install the agent CLI or fix `PATH`.
- `no .agentignore files were found`: this applies to `generate-sandbox` only. For `agentignore <agent> ...`, no policy files means normal (unsandboxed) execution.
- `sandbox runtime 'bwrap' was not found in PATH`: install bubblewrap on Linux.
