//! How an AI program reaches the app: `basira mcp` runs inside that program and hands everything over to the app that is open here.
//!
//! Only from this computer, and only with the word that stands in a file which nobody but this user can read.

use crate::store;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn serve(answer: impl Fn(Value) -> Value + Send + Sync + 'static) -> Result<(), String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let word: String = b.iter().map(|x| format!("{x:02x}")).collect();
    store::write("link.json", &json!({"port": l.local_addr().map_err(|e| e.to_string())?.port(), "word": word}).to_string())?;
    let answer = Arc::new(answer);
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let (answer, word) = (answer.clone(), word.clone());
            std::thread::spawn(move || {
                let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
                let mut line = String::new();
                let Ok(r) = c.try_clone() else { return };
                if BufReader::new(std::io::Read::take(r, 4 << 20)).read_line(&mut line).is_err() {
                    return;
                }
                let q: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                if q["word"].as_str() != Some(&word) {
                    return;
                }
                let a = answer(q);
                let mut c = c;
                let _ = writeln!(c, "{a}");
            });
        }
    });
    Ok(())
}

fn connect() -> Option<(TcpStream, String)> {
    let l: Value = serde_json::from_str(&std::fs::read_to_string(store::home().join("link.json")).ok()?).ok()?;
    let c = TcpStream::connect_timeout(&([127, 0, 0, 1], l["port"].as_u64()? as u16).into(), Duration::from_millis(400)).ok()?;
    Some((c, l["word"].as_str()?.into()))
}

/// Ask the app; start it, out of sight, if it is not open.
pub fn ask(mut q: Value) -> Result<Value, String> {
    let mut there = connect();
    if there.is_none() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Command::new(exe).arg("--hidden").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot start Basira: {e}"))?;
        let end = Instant::now() + Duration::from_secs(20);
        while there.is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(80));
            there = connect();
        }
    }
    let (mut c, word) = there.ok_or("Basira does not answer: open the app")?;
    q["word"] = json!(word);
    writeln!(c, "{q}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(c).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|_| "Basira was closed in the middle of it".into())
}
