use crate::platform::{exec_agent, project_root};
use crate::policy::{AgentIgnorePolicy, collect_ignore_files};
use crate::{Error, Result};
use glob::glob;
use std::collections::HashSet;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Regex special characters that must be escaped inside a macOS sandbox regex.
const REGEX_SPECIAL: &[char] = &['\\', '.', '+', '^', '$', '{', '}', '(', ')', '|', '[', ']'];

/// Convert a glob pattern to a macOS sandbox-compatible regex string.
fn glob_to_sandbox_regex(pattern: &str) -> String {
    let mut result = String::with_capacity(pattern.len() * 2);
    let mut chars = pattern.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '*' if chars.peek() == Some(&'*') => {
                // `**` — match any path segment sequence.
                chars.next(); // consume second `*`
                result.push_str(".*");
                if chars.peek() == Some(&'/') {
                    chars.next(); // consume trailing `/`
                }
            }
            '*' => result.push_str("[^/]*"),
            '?' => result.push_str("[^/]"),
            c if REGEX_SPECIAL.contains(&c) => {
                result.push('\\');
                result.push(c);
            }
            c => result.push(c),
        }
    }

    result
}

/// Translate a gitignore-style pattern into macOS sandbox path expressions.
///
/// `base_dir` is the directory of the `.agentignore` file that defined the
/// pattern; relative patterns are resolved against it.  When `base_dir` is
/// `None` (pattern came from raw text) relative patterns are resolved against
/// the current working directory.
fn pattern_to_sandbox_exprs(pattern: &str, base_dir: Option<&Path>) -> Vec<String> {
    let pattern_root = base_dir
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));

    let is_dir_pattern = pattern.ends_with('/');
    let normalized_pattern = pattern.trim_end_matches('/');

    let has_wildcards = normalized_pattern.contains(['*', '?', '[']);

    // No wildcards — resolve to a concrete path.
    if !has_wildcards {
        let abs_path = if Path::new(normalized_pattern).is_absolute() {
            PathBuf::from(normalized_pattern)
        } else {
            // Attempt a canonical resolve; fall back to the joined path if the
            // target does not yet exist on disk.
            pattern_root
                .join(normalized_pattern)
                .canonicalize()
                .unwrap_or_else(|_| pattern_root.join(normalized_pattern))
        };

        return if is_dir_pattern || abs_path.is_dir() {
            vec![format!("    (subpath \"{}\")", abs_path.display())]
        } else {
            vec![format!("    (literal \"{}\")", abs_path.display())]
        };
    }

    // Has wildcards — try expanding via the filesystem first.
    let glob_pattern = if Path::new(normalized_pattern).is_absolute() {
        normalized_pattern.to_string()
    } else {
        pattern_root
            .join(normalized_pattern)
            .to_string_lossy()
            .into_owned()
    };

    let mut glob_matches: Vec<PathBuf> = glob(&glob_pattern)
        .into_iter()
        .flatten()
        .filter_map(|r| r.ok())
        .collect();

    glob_matches.sort();

    if !glob_matches.is_empty() {
        return glob_matches
            .iter()
            .map(|m| {
                if m.is_dir() {
                    format!("    (subpath \"{}\")", m.display())
                } else {
                    format!("    (literal \"{}\")", m.display())
                }
            })
            .collect();
    }

    // No filesystem matches — fall back to a sandbox regex.
    //
    // All regexes are anchored to `pattern_root`, mirroring gitignore
    // semantics: a pattern like `*.key` scopes to the directory that owns
    // the `.agentignore`, not the entire filesystem.
    let regex = if !Path::new(normalized_pattern).is_absolute() && !normalized_pattern.contains('/')
    {
        // Bare basename pattern (e.g. `*.key`) — match at any depth under root.
        let escaped_root = glob_to_sandbox_regex(&pattern_root.to_string_lossy());
        let filename_re = glob_to_sandbox_regex(normalized_pattern);
        format!("^{}/(.*/)?{}$", escaped_root, filename_re)
    } else {
        let abs_glob = if Path::new(normalized_pattern).is_absolute() {
            normalized_pattern.to_string()
        } else {
            pattern_root
                .join(normalized_pattern)
                .to_string_lossy()
                .into_owned()
        };
        format!("^{}$", glob_to_sandbox_regex(&abs_glob))
    };

    vec![format!("    (regex #\"{}\")", regex)]
}

fn build_profile(agent: &str) -> Result<(String, PathBuf)> {
    let root = project_root()?;
    let ignore_files = collect_ignore_files(&root);
    if ignore_files.is_empty() {
        return Err(Error::NoIgnoreFilesDetected { root });
    }

    let policy = AgentIgnorePolicy::from_directory(&root)?;

    // Collect deny expressions, de-duplicating by exact expression string.
    let mut deny_expressions: Vec<String> = Vec::new();
    let mut seen_expressions: HashSet<String> = HashSet::new();

    for (pattern, base_dir) in policy.entries_for(agent) {
        for expr in pattern_to_sandbox_exprs(pattern, base_dir) {
            if seen_expressions.insert(expr.clone()) {
                deny_expressions.push(expr);
            }
        }
    }

    // Assemble the profile text.
    let mut profile_lines: Vec<String> = vec![
        "(version 1)".into(),
        String::new(),
        ";; Sandbox profile generated by agentignore".into(),
        format!(";; Agent   : {}", agent),
        format!(";; Root    : {}", root.display()),
        format!(";; Files   : {} .agentignore file(s)", ignore_files.len()),
    ];

    for src in &ignore_files {
        profile_lines.push(format!(";;   {}", src.display()));
    }

    profile_lines.extend([
        String::new(),
        ";; Permit all operations not explicitly restricted below.".into(),
        "(allow default)".into(),
        String::new(),
    ]);

    if !deny_expressions.is_empty() {
        profile_lines
            .push(";; Deny all file access (read, write, metadata) to protected paths.".into());
        profile_lines.push("(deny file-read* file-write* file-read-metadata".into());
        profile_lines.extend(deny_expressions);
        profile_lines.push(")".into());
    } else {
        profile_lines.push(format!(
            ";; No protected paths found for agent '{}'.",
            agent
        ));
    }

    profile_lines.push(String::new());

    Ok((profile_lines.join("\n"), root))
}

pub fn generate_sandbox(agent: &str, output: Option<&Path>) -> Result<()> {
    let (profile, _) = build_profile(agent)?;
    match output {
        Some(path) => std::fs::write(path, &profile)?,
        None => println!("{}", profile),
    }
    Ok(())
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

    let (profile, _) = build_profile(agent)?;
    let profile_path = std::env::temp_dir().join(format!("agentignore-{}.sb", agent));
    std::fs::write(&profile_path, &profile).map_err(|source| {
        Error::FailedToCreateSandboxProfile {
            path: profile_path.to_path_buf(),
            source,
        }
    })?;

    let exec_error = Command::new("sandbox-exec")
        .arg("-f")
        .arg(&profile_path)
        .arg(&binary)
        .args(agent_args)
        .exec(); // replaces this process; only returns on failure

    Err(Error::FailedToRunSandbox {
        command: "sandbox-exec".to_string(),
        source: exec_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after UNIX_EPOCH")
            .as_nanos();

        std::env::temp_dir().join(format!(
            "agentignore-{prefix}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn relative_pattern_resolves_against_base_dir() {
        let base_dir = unique_temp_dir("sandbox-relative");
        fs::create_dir_all(&base_dir).expect("failed to create temporary test directory");
        let secret_path = base_dir.join("secrets.txt");
        fs::write(&secret_path, "top-secret").expect("failed to create test file");

        let expected_literal = format!(
            "    (literal \"{}\")",
            secret_path
                .canonicalize()
                .expect("failed to canonicalize test file")
                .display()
        );
        let exprs = pattern_to_sandbox_exprs("secrets.txt", Some(&base_dir));

        assert_eq!(exprs, vec![expected_literal]);
        fs::remove_dir_all(&base_dir).expect("failed to clean up temporary test directory");
    }

    #[test]
    fn wildcard_pattern_with_matches_prefers_filesystem_expansion() {
        let base_dir = unique_temp_dir("sandbox-glob");
        fs::create_dir_all(&base_dir).expect("failed to create temporary test directory");
        let key_path = base_dir.join("id.key");
        fs::write(&key_path, "private-key").expect("failed to create test file");

        let expected_literal = format!("    (literal \"{}\")", key_path.display());
        let exprs = pattern_to_sandbox_exprs("*.key", Some(&base_dir));

        assert_eq!(exprs, vec![expected_literal]);
        fs::remove_dir_all(&base_dir).expect("failed to clean up temporary test directory");
    }

    #[test]
    fn wildcard_pattern_without_matches_falls_back_to_regex() {
        let base_dir = unique_temp_dir("sandbox-regex");
        fs::create_dir_all(&base_dir).expect("failed to create temporary test directory");

        let escaped_root = glob_to_sandbox_regex(&base_dir.to_string_lossy());
        let expected_regex = format!(
            "^{}/(.*/)?{}$",
            escaped_root,
            glob_to_sandbox_regex("*.key")
        );
        let exprs = pattern_to_sandbox_exprs("*.key", Some(&base_dir));

        assert_eq!(exprs, vec![format!("    (regex #\"{}\")", expected_regex)]);
        fs::remove_dir_all(&base_dir).expect("failed to clean up temporary test directory");
    }
}
