use crate::Result;
use crate::policy::AgentIgnorePolicy;
use glob::glob;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct DeniedPath {
    pub path: PathBuf,
    pub is_dir: bool,
}

fn push_denied(
    denied: &mut Vec<DeniedPath>,
    seen_denied_paths: &mut HashSet<(PathBuf, bool)>,
    path: PathBuf,
    is_dir: bool,
) {
    if seen_denied_paths.insert((path.clone(), is_dir)) {
        denied.push(DeniedPath { path, is_dir });
    }
}

pub(crate) fn build_denied_paths(agent: &str, root: &Path) -> Result<Vec<DeniedPath>> {
    let policy = AgentIgnorePolicy::from_directory(root)?;
    let mut denied = Vec::new();
    let mut seen_denied_paths: HashSet<(PathBuf, bool)> = HashSet::new();

    for (pattern, base_dir) in policy.entries_for(agent) {
        let pattern_root = base_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| root.to_path_buf());

        let is_dir_pattern = pattern.ends_with('/');
        let normalized_pattern = pattern.trim_end_matches('/');
        let has_wildcards = normalized_pattern.contains(['*', '?', '[']);

        if has_wildcards {
            let abs_glob = if Path::new(normalized_pattern).is_absolute() {
                normalized_pattern.to_string()
            } else if !normalized_pattern.contains('/') {
                // Bare basename pattern (e.g. `*.key`) - match recursively under rule root.
                format!("{}/**/{}", pattern_root.display(), normalized_pattern)
            } else {
                pattern_root
                    .join(normalized_pattern)
                    .to_string_lossy()
                    .into_owned()
            };

            let mut matched_paths: Vec<PathBuf> = glob(&abs_glob)
                .into_iter()
                .flatten()
                .filter_map(|result| result.ok())
                .collect();
            matched_paths.sort();

            for matched in matched_paths {
                push_denied(
                    &mut denied,
                    &mut seen_denied_paths,
                    matched.clone(),
                    matched.is_dir(),
                );
            }
            continue;
        }

        let abs_path = if Path::new(normalized_pattern).is_absolute() {
            PathBuf::from(normalized_pattern)
        } else {
            pattern_root
                .join(normalized_pattern)
                .canonicalize()
                .unwrap_or_else(|_| pattern_root.join(normalized_pattern))
        };

        // Bubblewrap can only over-mount existing targets.
        if !abs_path.exists() {
            continue;
        }

        let is_dir = is_dir_pattern || abs_path.is_dir();
        push_denied(&mut denied, &mut seen_denied_paths, abs_path, is_dir);
    }

    Ok(denied)
}
