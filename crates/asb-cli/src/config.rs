use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct AppConfig {
    pub connection_string: String,
    #[serde(default = "default_template_dir")]
    pub template_dir: String,
    #[serde(default = "default_timeout")]
    pub default_timeout_secs: u64,
}

fn default_template_dir() -> String {
    "./templates".to_string()
}

fn default_timeout() -> u64 {
    30
}

pub fn load_config(path: Option<&str>) -> Result<AppConfig> {
    let config_path = match path {
        Some(p) => PathBuf::from(p),
        None => default_config_path()?,
    };

    let contents = std::fs::read_to_string(&config_path)
        .with_context(|| format!("failed to read config file: {}", config_path.display()))?;

    let config: AppConfig =
        serde_yaml::from_str(&contents).context("failed to parse config YAML")?;

    Ok(config)
}

fn default_config_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("could not determine home directory")?;
    Ok(home.join(".asb-cli").join("config.yaml"))
}

pub fn resolve_template_dir(config: &AppConfig, config_path: Option<&str>) -> PathBuf {
    let template_dir = Path::new(&config.template_dir);
    if template_dir.is_absolute() {
        return template_dir.to_path_buf();
    }

    // Resolve relative to config file directory
    if let Some(cp) = config_path {
        if let Some(parent) = Path::new(cp).parent() {
            return parent.join(template_dir);
        }
    }

    // Fallback: resolve relative to CWD
    template_dir.to_path_buf()
}
