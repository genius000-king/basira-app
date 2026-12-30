//! The one model of the app: which there are, fetching one, taking another in its place.

use crate::store;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    url: &'static str,
    /// 0: one file stands there. Else it stands there in pieces of this many bytes, url.0, url.1 and so on
    piece: u64,
    size: u64,
    sha: &'static str,
    /// memory it takes, in GB
    ram: u32,
}

/// Only open decision models, each fixed by its fingerprint: what arrives is what was tried.
pub const ALL: &[Model] = &[
    // brain and eyes in one file, made by .github/workflows/weights.yml
    Model { id: "decider-12b", name: "Decider 12B", file: "basira-12b.gguf", url: "https://github.com/genius000-king/basira-app/releases/download/model-12b/basira-12b.gguf", piece: 1_000_000_000, size: 7556499120, sha: "3b8f903b4c11fe1fa6c119ac83452f5f8daea203603143dd966d165c41be5125", ram: 12 },
    Model { id: "decider-4b", name: "Decider 4B", file: "decider-4b-v3-Q4_K_M.gguf", url: "https://huggingface.co/Mapika/decider-4b-GGUF/resolve/main/decider-4b-v3-Q4_K_M.gguf", piece: 0, size: 2708804000, sha: "fc6e32a39ca74a4201f7a7b2393bde16b83b7c26957465f257ca75c5c3fc3b3a", ram: 6 },
    Model { id: "jev-35b", name: "JEV 35B", file: "JEV-35B.Q4_K_M.gguf", url: "https://huggingface.co/mradermacher/JEV-35B-GGUF/resolve/main/JEV-35B.Q4_K_M.gguf", piece: 0, size: 21713463520, sha: "656c2286164b4eda64a815e7e576575a8e28f3cf3cc1854d52e9f0818f8c0f58", ram: 24 },
];

pub fn dir() -> PathBuf {
    let d = store::home().join("models");
    let _ = fs::create_dir_all(&d);
    d
}

/// The file behind a choice: one of the list, or one the person brought along.
pub fn path(id: &str) -> Option<PathBuf> {
    let p = match ALL.iter().find(|m| m.id == id) {
        Some(m) => dir().join(m.file),
        None => PathBuf::from(id),
    };
    p.is_file().then_some(p)
}

pub fn list(own: Option<&str>) -> Vec<Value> {
    let mut v: Vec<Value> = ALL.iter().filter(|m| !m.url.is_empty() || path(m.id).is_some()).map(|m| json!({"id": m.id, "name": m.name, "gb": gb(m.size), "ram": m.ram, "here": path(m.id).is_some()})).collect();
    if let Some(p) = own.filter(|o| !ALL.iter().any(|m| m.id == *o)).and_then(path) {
        v.push(json!({"id": p.to_string_lossy(), "name": p.file_stem().unwrap_or_default().to_string_lossy(), "gb": gb(p.metadata().map_or(0, |m| m.len())), "here": true, "own": true}));
    }
    v
}

fn gb(n: u64) -> f64 {
    (n as f64 / 1e8).round() / 10.
}

/// Goes on where it was broken off. `tell`: how much is here, from 0 to 1.
pub fn fetch(id: &str, stop: &AtomicBool, tell: impl Fn(f64)) -> Result<(), String> {
    get(ALL.iter().find(|m| m.id == id).ok_or("unknown model")?, &dir(), stop, tell)
}

fn get(m: &Model, to: &Path, stop: &AtomicBool, tell: impl Fn(f64)) -> Result<(), String> {
    let part = to.join(format!("{}.part", m.file));
    let e = |e: std::io::Error| e.to_string();
    let mut f = fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(&part).map_err(e)?;
    let mut sum = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut have = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(e)?;
        if n == 0 {
            break;
        }
        sum.update(&buf[..n]);
        have += n as u64;
    }
    if have > m.size {
        let _ = fs::remove_file(&part);
        return Err("the file was damaged; try again".into());
    }
    f.seek(SeekFrom::Start(have)).map_err(e)?;
    let mut last = std::time::Instant::now();
    while have < m.size {
        // the piece in which it goes on, where in it, and where the piece ends
        let (url, from, end) = match m.piece {
            0 => (m.url.to_string(), have, m.size),
            p => (format!("{}.{}", m.url, have / p), have % p, m.size.min((have / p + 1) * p)),
        };
        let r = ureq::get(&url).header("Range", format!("bytes={from}-")).call().map_err(|e| format!("the network: {e}"))?;
        if from > 0 && r.status() != 206 {
            return Err("the server does not go on where it stopped; try again".into());
        }
        let mut body = r.into_body().into_reader().take(end - have);
        while have < end {
            if stop.load(Ordering::Relaxed) {
                return Err(String::new());
            }
            let n = body.read(&mut buf).map_err(|e| format!("the network: {e}"))?;
            if n == 0 {
                return Err("the connection broke; press again to go on".into());
            }
            f.write_all(&buf[..n]).map_err(e)?;
            sum.update(&buf[..n]);
            have += n as u64;
            if last.elapsed().as_millis() > 200 {
                last = std::time::Instant::now();
                tell(have as f64 / m.size as f64);
            }
        }
    }
    drop(f);
    let got: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if have != m.size || got != m.sha {
        let _ = fs::remove_file(&part);
        return Err("what arrived is not the model that was tried; it was thrown away".into());
    }
    fs::rename(part, to.join(m.file)).map_err(e)
}

pub fn remove(id: &str) -> Result<(), String> {
    let m = ALL.iter().find(|m| m.id == id).ok_or("only models that Basira fetched are deleted here")?;
    fs::remove_file(dir().join(m.file)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// The real thing, as a person gets it who presses Download: 7.6 GB, so only before a release.
    #[test]
    #[ignore]
    fn the_12b_arrives() {
        let d = std::env::temp_dir().join("basira-12b");
        fs::create_dir_all(&d).unwrap();
        let m = ALL.iter().find(|m| m.id == "decider-12b").unwrap();
        get(m, &d, &AtomicBool::new(false), |_| ()).unwrap();
        assert_eq!(fs::metadata(d.join(m.file)).unwrap().len(), m.size);
    }

    /// A server that has `all` in pieces of ten bytes.
    fn serve(all: &'static [u8]) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/m", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let head: Vec<String> = BufReader::new(&c).lines().map(|l| l.unwrap()).take_while(|l| !l.is_empty()).collect();
                let k: usize = head[0].split(' ').nth(1).unwrap().rsplit('.').next().unwrap().parse().unwrap();
                let from: usize = head.iter().find_map(|h| h.to_lowercase().strip_prefix("range: bytes=").map(|r| r.trim_end_matches('-').parse().unwrap())).unwrap();
                let body = &all.chunks(10).nth(k).unwrap()[from..];
                write!(c, "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                c.write_all(body).unwrap();
            }
        });
        at
    }

    #[test]
    fn a_model_in_pieces() {
        let all: &[u8] = b"0123456789abcdefghijKLMNO";
        let sha: String = Sha256::digest(all).iter().map(|b| format!("{b:02x}")).collect();
        let m = Model { id: "m", name: "M", file: "m.gguf", url: serve(all).leak(), piece: 10, size: 25, sha: sha.leak(), ram: 1 };
        let d = std::env::temp_dir().join(format!("basira-pieces-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        // from nothing, from the middle of a piece, from the end of one, and with all of it here
        for have in [0, 4, 10, 13, 20, 25] {
            fs::write(d.join("m.gguf.part"), &all[..have]).unwrap();
            get(&m, &d, &AtomicBool::new(false), |_| ()).unwrap();
            assert_eq!(fs::read(d.join("m.gguf")).unwrap(), all, "{have}");
        }
        // what is wrong is thrown away
        fs::write(d.join("m.gguf.part"), b"xxxx").unwrap();
        assert!(get(&m, &d, &AtomicBool::new(false), |_| ()).is_err());
        assert!(!d.join("m.gguf.part").exists());
        fs::remove_dir_all(d).unwrap();
    }
}
