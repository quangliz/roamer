use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::config::Config;
use crate::paths::RuntimePaths;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub root: PathBuf,
}

pub fn discover(paths: &RuntimePaths, config: &Config) -> Result<Vec<Skill>> {
    if !config.skills_enabled {
        return Ok(Vec::new());
    }
    let mut skills = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut seen_names = HashSet::new();
    for configured_root in config.skill_dirs(paths) {
        let Ok(root) = configured_root.canonicalize() else {
            continue;
        };
        let Ok(children) = fs::read_dir(&root) else {
            continue;
        };
        for child in children.filter_map(|entry| entry.ok()) {
            let candidate = child.path().join("SKILL.md");
            let Ok(canonical) = candidate.canonicalize() else {
                continue;
            };
            if !canonical.starts_with(&root)
                || !canonical.is_file()
                || !seen_paths.insert(canonical.clone())
            {
                continue;
            }
            let metadata = fs::metadata(&canonical)?;
            if metadata.len() == 0 {
                continue;
            }
            let bytes = fs::read(&canonical)?;
            let prefix = &bytes[..bytes.len().min(config.skill_metadata_max_bytes)];
            let text = String::from_utf8_lossy(prefix);
            let (metadata, _) = parse_frontmatter(&text);
            let name = metadata
                .get("name")
                .cloned()
                .unwrap_or_else(|| child.file_name().to_string_lossy().to_string());
            let description = metadata.get("description").cloned().unwrap_or_default();
            if name.trim().is_empty()
                || description.trim().is_empty()
                || !seen_names.insert(name.clone())
            {
                continue;
            }
            skills.push(Skill {
                name,
                description,
                path: canonical,
                root: root.clone(),
            });
        }
    }
    skills.sort_by(|left, right| left.name.cmp(&right.name).then(left.path.cmp(&right.path)));
    Ok(skills)
}

pub fn read_skill(paths: &RuntimePaths, config: &Config, name: &str) -> Result<String> {
    let matches: Vec<_> = discover(paths, config)?
        .into_iter()
        .filter(|skill| skill.name == name)
        .collect();
    let skill = match matches.as_slice() {
        [] => return Err(anyhow!("unknown discovered skill: {name}")),
        [skill] => skill,
        _ => return Err(anyhow!("skill name is ambiguous: {name}")),
    };
    let canonical = skill.path.canonicalize()?;
    if !canonical.starts_with(&skill.root) {
        return Err(anyhow!("skill path escaped its discovered root"));
    }
    let bytes = fs::read(&canonical)?;
    if bytes.len() > config.skill_content_max_bytes {
        return Err(anyhow!(
            "skill exceeds skill_content_max_bytes ({})",
            config.skill_content_max_bytes
        ));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn format_list(skills: &[Skill]) -> String {
    if skills.is_empty() {
        return "No skills discovered.".to_string();
    }
    let mut lines = vec!["Discovered Roamer skills:".to_string()];
    lines.extend(skills.iter().map(|skill| {
        format!(
            "- {}: {} ({})",
            skill.name,
            skill.description,
            skill.path.display()
        )
    }));
    lines.join("\n")
}

pub fn prompt_context(paths: &RuntimePaths, config: &Config, cwd: &Path) -> Result<String> {
    let mut sections = Vec::new();
    let skills = discover(paths, config)?;
    if !skills.is_empty() {
        sections.push("Available local skills (use read_skill by exact discovered name before following one):".to_string());
        sections.extend(
            skills
                .iter()
                .map(|skill| format!("- {}: {}", skill.name, skill.description)),
        );
    }
    let docs = discover_project_docs(cwd, config)?;
    if !docs.is_empty() {
        sections.push("Active project guidance:".to_string());
        sections.extend(
            docs.into_iter()
                .map(|(path, text)| format!("--- {} ---\n{}", path.display(), text.trim())),
        );
    }
    Ok(sections.join("\n\n"))
}

pub fn discover_project_docs(cwd: &Path, config: &Config) -> Result<Vec<(PathBuf, String)>> {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let root = cwd
        .ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .unwrap_or(&cwd)
        .to_path_buf();
    let relative = cwd.strip_prefix(&root).unwrap_or(Path::new(""));
    let mut directories = vec![root.clone()];
    let mut current = root.clone();
    for component in relative.components() {
        current.push(component);
        directories.push(current.clone());
    }
    let mut remaining = config.project_doc_max_bytes;
    let mut docs = Vec::new();
    for directory in directories {
        let selected = config
            .project_doc_filenames
            .iter()
            .map(|name| directory.join(name))
            .find(|path| path.is_file());
        let Some(path) = selected else {
            continue;
        };
        let canonical = path
            .canonicalize()
            .with_context(|| format!("resolve {}", path.display()))?;
        if !canonical.starts_with(&root) {
            continue;
        }
        let bytes = fs::read(&canonical)?;
        if bytes.is_empty() || remaining == 0 {
            continue;
        }
        let take = bytes.len().min(remaining);
        docs.push((
            canonical,
            String::from_utf8_lossy(&bytes[..take]).into_owned(),
        ));
        remaining -= take;
    }
    Ok(docs)
}

fn parse_frontmatter(text: &str) -> (std::collections::BTreeMap<String, String>, &str) {
    let mut metadata = std::collections::BTreeMap::new();
    if !text.starts_with("---\n") {
        return (metadata, text);
    }
    let Some(end) = text[4..].find("\n---") else {
        return (metadata, text);
    };
    let end = end + 4;
    for line in text[4..end].lines() {
        if let Some((key, value)) = line.split_once(':') {
            metadata.insert(
                key.trim().to_string(),
                value.trim().trim_matches(['\'', '"']).to_string(),
            );
        }
    }
    let body_start = text[end..]
        .find('\n')
        .map(|offset| end + offset + 1)
        .unwrap_or(text.len());
    (metadata, &text[body_start..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    #[test]
    fn rejects_symlink_escape_and_only_reads_discovered_names() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path().join("home"));
        fs::create_dir_all(paths.skills.join("safe")).unwrap();
        fs::write(
            paths.skills.join("safe/SKILL.md"),
            "---\nname: safe\ndescription: safe skill\n---\nbody",
        )
        .unwrap();
        let outside = dir.path().join("outside.md");
        fs::write(&outside, "---\nname: escaped\ndescription: no\n---\nsecret").unwrap();
        fs::create_dir_all(paths.skills.join("escaped")).unwrap();
        symlink(&outside, paths.skills.join("escaped/SKILL.md")).unwrap();
        let config = Config::default();
        let skills = discover(&paths, &config).unwrap();
        assert!(skills.iter().any(|skill| skill.name == "safe"));
        assert!(!skills.iter().any(|skill| skill.name == "escaped"));
        assert!(read_skill(&paths, &config, "../escaped").is_err());
        assert!(
            read_skill(&paths, &config, "safe")
                .unwrap()
                .contains("body")
        );
    }

    #[test]
    fn installed_skill_name_overrides_the_source_tree_without_ambiguity() {
        let dir = tempdir().unwrap();
        let paths = RuntimePaths::from_home(dir.path().join("home"));
        fs::create_dir_all(paths.skills.join("debugging-note")).unwrap();
        fs::write(
            paths.skills.join("debugging-note/SKILL.md"),
            "---\nname: debugging-note\ndescription: installed override\n---\ninstalled body",
        )
        .unwrap();
        let config = Config::default();
        let skills = discover(&paths, &config).unwrap();
        assert_eq!(
            skills
                .iter()
                .filter(|skill| skill.name == "debugging-note")
                .count(),
            1
        );
        assert!(
            read_skill(&paths, &config, "debugging-note")
                .unwrap()
                .contains("installed body")
        );
    }

    #[test]
    fn override_instruction_wins_at_each_directory() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::create_dir_all(dir.path().join("nested")).unwrap();
        fs::write(dir.path().join("AGENTS.md"), "root").unwrap();
        fs::write(dir.path().join("nested/AGENTS.md"), "nested normal").unwrap();
        fs::write(
            dir.path().join("nested/AGENTS.override.md"),
            "nested override",
        )
        .unwrap();
        let docs = discover_project_docs(&dir.path().join("nested"), &Config::default()).unwrap();
        assert_eq!(docs.len(), 2);
        assert_eq!(docs[1].1, "nested override");
    }
}
