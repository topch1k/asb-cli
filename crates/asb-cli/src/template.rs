use std::path::Path;

use anyhow::{bail, Context, Result};

pub fn list_templates(dir: &Path) -> Result<Vec<String>> {
    if !dir.exists() {
        bail!("template directory does not exist: {}", dir.display());
    }

    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).context("failed to read template directory")? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            if let Some(stem) = path.file_stem() {
                names.push(stem.to_string_lossy().to_string());
            }
        }
    }

    names.sort();
    Ok(names)
}

pub fn load_template(dir: &Path, name: &str) -> Result<String> {
    let file_name = if name.ends_with(".json") {
        name.to_string()
    } else {
        format!("{name}.json")
    };

    let path = dir.join(&file_name);
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read template: {}", path.display()))?;

    // Validate it's valid JSON
    serde_json::from_str::<serde_json::Value>(&contents)
        .with_context(|| format!("template is not valid JSON: {}", path.display()))?;

    Ok(contents)
}
