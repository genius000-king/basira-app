//! Ties Basira to the AI programs on this computer: one switch each. What stood in their settings stays, and a copy is kept.

use serde_json::{Map, Value, json};
use std::fs;
use std::path::PathBuf;

struct Client {
    id: &'static str,
    name: &'static str,
    /// is it here?
    sign: PathBuf,
    file: PathBuf,
    /// where in the file its servers stand; empty: Codex, whose file is TOML
    key: &'static str,
}

fn clients() -> Vec<Client> {
    let h = dirs::home_dir().unwrap_or_default();
    let c = dirs::config_dir().unwrap_or_default(); // ~/.config, AppData\Roaming, Library/Application Support
    vec![
        Client { id: "claude-desktop", name: "Claude", sign: c.join("Claude"), file: c.join("Claude/claude_desktop_config.json"), key: "mcpServers" },
        Client { id: "claude-code", name: "Claude Code", sign: h.join(".claude"), file: h.join(".claude.json"), key: "mcpServers" },
        Client { id: "codex", name: "Codex", sign: h.join(".codex"), file: h.join(".codex/config.toml"), key: "" },
        Client { id: "cursor", name: "Cursor", sign: h.join(".cursor"), file: h.join(".cursor/mcp.json"), key: "mcpServers" },
        Client { id: "gemini", name: "Gemini CLI", sign: h.join(".gemini"), file: h.join(".gemini/settings.json"), key: "mcpServers" },
        Client { id: "vscode", name: "VS Code", sign: c.join("Code/User"), file: c.join("Code/User/mcp.json"), key: "servers" },
        Client { id: "windsurf", name: "Windsurf", sign: h.join(".codeium/windsurf"), file: h.join(".codeium/windsurf/mcp_config.json"), key: "mcpServers" },
    ]
}

/// The program that others start. An AppImage lies in a folder of its own that is gone when it is closed.
pub fn command() -> String {
    std::env::var("APPIMAGE").ok().or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())).unwrap_or("basira".into())
}

fn on(c: &Client) -> bool {
    let t = fs::read_to_string(&c.file).unwrap_or_default();
    if c.key.is_empty() { t.contains("[mcp_servers.basira]") } else { serde_json::from_str::<Value>(&t).is_ok_and(|v| v[c.key].get("basira").is_some()) }
}

pub fn list() -> Value {
    clients().iter().filter(|c| c.sign.exists()).map(|c| json!({"id": c.id, "name": c.name, "on": on(c)})).collect()
}

/// Without the lines from [mcp_servers.basira] to the next heading.
fn toml_without(t: &str) -> String {
    let mut skip = false;
    let mut o = String::new();
    for l in t.lines() {
        if l.trim_start().starts_with('[') {
            skip = l.trim() == "[mcp_servers.basira]" || l.trim_start().starts_with("[mcp_servers.basira.");
        }
        if !skip {
            o += l;
            o.push('\n');
        }
    }
    o
}

fn changed(c: &Client, old: &str, want: bool, cmd: &str) -> Result<String, String> {
    if c.key.is_empty() {
        let mut t = toml_without(old);
        if want {
            t = format!("{}\n[mcp_servers.basira]\ncommand = {}\nargs = [\"mcp\"]\ntool_timeout_sec = 600\n", t.trim_end(), json!(cmd)).trim_start().to_string()
        }
        return Ok(t);
    }
    let bad = || format!("{} is not plain JSON, so it was left alone. Add Basira there by hand", c.file.display());
    let mut v: Value = if old.trim().is_empty() { json!({}) } else { serde_json::from_str(old).map_err(|_| bad())? };
    let all = v.as_object_mut().ok_or_else(bad)?.entry(c.key).or_insert(Value::Object(Map::new())).as_object_mut().ok_or_else(bad)?;
    if want {
        all.insert("basira".into(), json!({"command": cmd, "args": ["mcp"]}));
    } else {
        all.shift_remove("basira");
    }
    Ok(serde_json::to_string_pretty(&v).unwrap() + "\n")
}

pub fn set(id: &str, want: bool) -> Result<(), String> {
    let all = clients();
    let c = all.iter().find(|c| c.id == id).ok_or("unknown program")?;
    let old = fs::read_to_string(&c.file).unwrap_or_default();
    let new = changed(c, &old, want, &command())?;
    if new == old {
        return Ok(());
    }
    let e = |e: std::io::Error| format!("{}: {e}", c.file.display());
    let real = fs::canonicalize(&c.file).unwrap_or(c.file.clone()); // some keep it as a link to another place
    if let Some(d) = real.parent() {
        fs::create_dir_all(d).map_err(e)?
    }
    let beside = |x: &str| PathBuf::from(format!("{}.{x}", real.display()));
    if !old.is_empty() && !beside("before-basira").exists() {
        fs::copy(&real, beside("before-basira")).map_err(e)?;
    }
    fs::write(beside("new"), new).map_err(e)?;
    if let Ok(m) = fs::metadata(&real) {
        let _ = fs::set_permissions(beside("new"), m.permissions());
    }
    fs::rename(beside("new"), &real).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(key: &'static str) -> Client {
        Client { id: "x", name: "X", sign: "".into(), file: "x".into(), key }
    }

    #[test]
    fn json_keeps_what_is_there() {
        let old = r#"{"b":1,"mcpServers":{"other":{"command":"o"}},"a":2}"#;
        let on = changed(&c("mcpServers"), old, true, "/x/basira").unwrap();
        let v: Value = serde_json::from_str(&on).unwrap();
        assert_eq!(v["mcpServers"]["basira"]["command"], "/x/basira");
        assert_eq!(v["mcpServers"]["other"]["command"], "o");
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["b", "mcpServers", "a"]);
        let off: Value = serde_json::from_str(&changed(&c("mcpServers"), &on, false, "").unwrap()).unwrap();
        assert_eq!(off, serde_json::from_str::<Value>(old).unwrap());
        assert!(changed(&c("mcpServers"), "{ // words\n}", true, "x").is_err());
    }

    #[test]
    fn toml_keeps_what_is_there() {
        let old = "model = \"m\"\n\n[mcp_servers.other]\ncommand = \"o\"\n";
        let on = changed(&c(""), old, true, "C:\\a b\\basira.exe").unwrap();
        assert!(on.contains("[mcp_servers.other]\ncommand = \"o\"") && on.contains(r#"command = "C:\\a b\\basira.exe""#));
        assert_eq!(changed(&c(""), &on, true, "C:\\a b\\basira.exe").unwrap(), on);
        assert_eq!(changed(&c(""), &on, false, "").unwrap().trim_end(), old.trim_end());
    }
}
