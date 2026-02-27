use walkdir::WalkDir;

use crate::Result;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct Entry {
    pattern: String,
    source_dir: Option<PathBuf>,
}

impl Entry {
    fn new(pattern: String, source_dir: Option<PathBuf>) -> Self {
        Self {
            pattern,
            source_dir,
        }
    }
}

#[derive(Default)]
pub struct AgentIgnorePolicy {
    global_entries: Vec<Entry>,
    agent_entries: HashMap<String, Vec<Entry>>,
}

impl AgentIgnorePolicy {
    pub fn from_file(path: &Path) -> Result<Self> {
        let canonical_path = path.canonicalize()?;
        let file_content = std::fs::read_to_string(&canonical_path)?;
        let base_dir = canonical_path.parent().map(PathBuf::from);
        let mut policy = Self::default();
        policy.parse(&file_content, base_dir.as_deref());
        Ok(policy)
    }

    pub fn from_directory(root: &Path) -> Result<Self> {
        let mut merged_policy = Self::default();
        // `collect_ignore_files` returns a sorted list so merge order is stable.
        // This keeps generated sandbox profiles and tests deterministic.
        for path in collect_ignore_files(root) {
            merged_policy.merge(Self::from_file(&path)?);
        }
        Ok(merged_policy)
    }

    pub fn merge(&mut self, incoming_policy: Self) {
        self.global_entries.extend(incoming_policy.global_entries);
        for (agent, entries) in incoming_policy.agent_entries {
            self.agent_entries.entry(agent).or_default().extend(entries);
        }
    }

    fn parse(&mut self, content: &str, base_dir: Option<&Path>) {
        let source_dir = base_dir.map(PathBuf::from);

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("#") {
                continue;
            }

            if let Some(rest) = line.strip_prefix('@') {
                // Agent names are parsed as `[A-Za-z0-9_]+` directly after `@`.
                // Everything after that token is treated as the rule pattern.
                let agent_name_end = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let agent = &rest[..agent_name_end];
                let pattern = rest[agent_name_end..].trim();

                if !agent.is_empty() && !pattern.is_empty() {
                    self.agent_entries
                        .entry(agent.to_string())
                        .or_default()
                        .push(Entry::new(pattern.to_string(), source_dir.clone()));
                    continue;
                }
            }

            self.global_entries
                .push(Entry::new(line.to_string(), source_dir.clone()));
        }
    }

    pub fn entries_for(&self, agent: &str) -> Vec<(&str, Option<&Path>)> {
        let mut resolved_entries = Vec::new();
        // Global rules always apply, then agent-scoped rules are appended.
        resolved_entries.extend(
            self.global_entries
                .iter()
                .map(|entry| (entry.pattern.as_str(), entry.source_dir.as_deref())),
        );

        if let Some(agent_entries) = self.agent_entries.get(agent) {
            resolved_entries.extend(
                agent_entries
                    .iter()
                    .map(|entry| (entry.pattern.as_str(), entry.source_dir.as_deref())),
            );
        }

        resolved_entries
    }
}

pub fn collect_ignore_files(root: &Path) -> Vec<PathBuf> {
    WalkDir::new(root)
        // Stable ordering avoids non-deterministic merge behavior.
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.file_name() == ".agentignore")
        .map(|e| e.into_path())
        .collect()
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
    fn parse_includes_global_and_agent_specific_entries() {
        let base_dir = unique_temp_dir("policy-parse");
        fs::create_dir_all(&base_dir).expect("failed to create temporary test directory");

        let mut policy = AgentIgnorePolicy::default();
        policy.parse(
            r#"
# Ignore comments and blank lines.
secrets/
@claude *.key
@codex codex-only.txt
"#,
            Some(&base_dir),
        );

        let claude_entries = policy.entries_for("claude");
        assert!(claude_entries.iter().any(|(pattern, directory)| {
            *pattern == "secrets/" && *directory == Some(base_dir.as_path())
        }));
        assert!(claude_entries.iter().any(|(pattern, directory)| {
            *pattern == "*.key" && *directory == Some(base_dir.as_path())
        }));
        assert!(
            !claude_entries
                .iter()
                .any(|(pattern, _)| *pattern == "codex-only.txt")
        );

        fs::remove_dir_all(&base_dir).expect("failed to clean up temporary test directory");
    }

    #[test]
    fn from_directory_merges_files_and_preserves_source_dirs() {
        let root = unique_temp_dir("policy-merge");
        let nested = root.join("nested");
        fs::create_dir_all(&nested).expect("failed to create nested test directory");
        fs::write(root.join(".agentignore"), "root-secret.txt\n")
            .expect("failed to write root .agentignore");
        fs::write(
            nested.join(".agentignore"),
            "nested-secret.txt\n@claude nested-claude.txt\n",
        )
        .expect("failed to write nested .agentignore");

        let policy = AgentIgnorePolicy::from_directory(&root).expect("failed to parse policy");
        let entries = policy.entries_for("claude");
        let canonical_root = root
            .canonicalize()
            .expect("failed to canonicalize root test directory");
        let canonical_nested = nested
            .canonicalize()
            .expect("failed to canonicalize nested test directory");

        assert!(entries.iter().any(|(pattern, directory)| {
            *pattern == "root-secret.txt" && *directory == Some(canonical_root.as_path())
        }));
        assert!(entries.iter().any(|(pattern, directory)| {
            *pattern == "nested-secret.txt" && *directory == Some(canonical_nested.as_path())
        }));
        assert!(entries.iter().any(|(pattern, directory)| {
            *pattern == "nested-claude.txt" && *directory == Some(canonical_nested.as_path())
        }));

        fs::remove_dir_all(&root).expect("failed to clean up temporary test directory");
    }
}
