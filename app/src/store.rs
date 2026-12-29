//! What is kept between two starts: settings and the list of what was done. All of it stays on this computer.

use hands::Rules;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

pub fn home() -> PathBuf {
    let d = std::env::var_os("BASIRA_HOME").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Basira"));
    let _ = fs::create_dir_all(&d);
    #[cfg(unix)]
    let _ = fs::set_permissions(&d, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    d
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    pub rules: Rules,
    /// show the eye while the hands are at work
    pub eye: bool,
    /// stop when the person moves the mouse
    pub mouse: bool,
    pub stop_key: String,
    pub lang: String,
    pub model: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: true, rules: Rules::default(), eye: true, mouse: true, stop_key: "Ctrl+Alt+B".into(), lang: "ar".into(), model: None }
    }
}

/// Written beside and put in place in one go: a crash leaves the old one whole.
pub fn write(name: &str, text: &str) -> Result<(), String> {
    let (p, new) = (home().join(name), home().join(format!("{name}.new")));
    fs::write(&new, text).and_then(|_| private(&new)).and_then(|_| fs::rename(&new, p)).map_err(|e| e.to_string())
}

fn private(_p: &PathBuf) -> std::io::Result<()> {
    #[cfg(unix)]
    fs::set_permissions(_p, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(())
}

impl Settings {
    pub fn load() -> Settings {
        fs::read_to_string(home().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        write("settings.json", &serde_json::to_string_pretty(self).unwrap())
    }
}

pub fn note(v: &Value) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(home().join("log.jsonl")) {
        let _ = writeln!(f, "{v}");
    }
}

/// The newest first.
pub fn log(n: usize) -> Vec<Value> {
    let t = fs::read_to_string(home().join("log.jsonl")).unwrap_or_default();
    t.lines().rev().take(n).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

pub fn forget() -> Value {
    let _ = fs::remove_file(home().join("log.jsonl"));
    json!(true)
}
