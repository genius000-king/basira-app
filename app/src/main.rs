//! Basira: the app. It holds the hands, the model and the rules; an AI program reaches it through `basira mcp`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod queue;
mod brain;
mod connect;
mod link;
mod mcp;
#[cfg(feature = "mind")]
mod mind;
#[cfg(not(feature = "mind"))]
#[path = "mind_none.rs"]
mod mind;
mod models;
mod store;

use base64::Engine;
use hands::{Hands, Rule};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use store::Settings;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, ShortcutState};

/// What is going on just now.
struct Now {
    who: String,
    what: String,
    since: Instant,
}

#[derive(Default)]
struct Question {
    /// number and words of the open question, and the answer once it is there
    open: Mutex<(u64, Option<Value>, Option<bool>)>,
    bell: Condvar,
}

struct App {
    set: Mutex<Settings>,
    hands: Mutex<Result<Hands, String>>,
    glass: AtomicBool,
    mind: Mutex<Option<(String, mind::Mind)>>,
    /// what the model in memory runs on: a graphics card, or "cpu"
    runs: Mutex<String>,
    /// what the model page shows: loading, or why it does not work
    model: Mutex<(bool, String)>,
    fetch: Mutex<HashMap<String, (f64, Arc<AtomicBool>)>>,
    halt: Arc<AtomicBool>,
    now: Mutex<Option<Now>>,
    who: Mutex<Option<String>>,
    ask: Question,
    asked: AtomicU64,
    /// what is drawn just now; its window asks for it when it is ready
    marks: Mutex<Vec<Value>>,
    /// milliseconds that the model has thought for the steps of this call
    thought: AtomicU64,
    queue: queue::Queue,
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn changed(app: &AppHandle) {
    let _ = app.emit("changed", ());
}

/// How sure the model must be before the hands act on its word. Of the 69 questions in tests/meant.jsonl it settles 33 at this
/// bar, none wrong; at 0.8 it would be 41 and two wrong. A wrong one costs more than asking the AI.
const CERTAIN: f32 = 0.9;

// ------------------------------------------------------------------ what the AI program asks for

fn answer(app: &AppHandle, q: Value) -> Value {
    let s = app.state::<App>();
    let steps = steps(&q);
    let stopped = |mut r: Value, left: u32| {
        let screen = r["screen"].take();
        json!({"stopped_before": r, "not_begun": left + 1, "why": "something you sent ahead has stopped, so nothing after it was done, this neither. Go on from the screen as it is", "screen": screen})
    };
    if q["op"] == "hello" || !s.set.lock().unwrap().on || q["op"] == "do" && steps.is_empty() {
        return work(app, q, true, false);
    }
    if q["op"] == "do" && q["go"] == true {
        if let Some((r, left)) = s.queue.stopped() {
            return stopped(r, left);
        }
        let (t, a, n) = (s.queue.take(), app.clone(), steps.len());
        std::thread::spawn(move || {
            let fresh = t.fresh;
            a.state::<App>().queue.ahead(t, || {
                let t = Instant::now();
                let r = work(&a, q, fresh, true);
                if r.get("error").is_none() && r.get("stopped_at").is_none() { {
                    // what the small model did in a piece of its own: the AI has not seen it
                    let goals: Vec<String> = steps.iter().zip(r["steps"].as_array().into_iter().flatten()).filter(|(s, _)| s["do"] == "goal").map(|(s, o)| format!("; reached: {} [{}]", s["goal"].as_str().unwrap_or(""), o["did"].as_array().into_iter().flatten().filter_map(|d| d.as_str()).collect::<Vec<_>>().join(", "))).collect();
                    (true, json!(format!("{} (all {} steps, {:.1} s){}", title(&steps), steps.len(), t.elapsed().as_secs_f32(), goals.concat())))
                } } else { (false, r) }
            })
        });
        return json!({"taken": n});
    }
    let t = s.queue.take();
    let fresh = t.fresh;
    s.queue.after(t, |before| match before {
        queue::Before::Stopped(r, left) if q["op"] != "look" => stopped(r, left),
        queue::Before::Stopped(r, left) => { let mut a = stopped(r, left); a["screen"] = work(app, q, fresh, false)["screen"].take(); a }
        queue::Before::Well(went) => {
            let mut a = work(app, q, fresh, false);
            if !went.is_empty() {
                a["all_done_before"] = json!(went);
            }
            a
        }
    })
}

fn steps(q: &Value) -> Vec<Value> {
    q["steps"].as_array().cloned().or_else(|| q["steps"].as_str().and_then(|t| serde_json::from_str(t).ok())).unwrap_or_default()
}

/// `fresh`: nothing else is under way. `onward`: the next is on its way already, so nobody reads the screen after this one.
fn work(app: &AppHandle, q: Value, fresh: bool, onward: bool) -> Value {
    let s = app.state::<App>();
    let who = q["who"].as_str().unwrap_or("AI").to_string();
    let op = q["op"].as_str().unwrap_or("").to_string();
    *s.who.lock().unwrap() = Some(who.clone());
    if op == "hello" {
        changed(app);
        return json!({"model": s.set.lock().unwrap().model.is_some(), "runs": *s.runs.lock().unwrap()});
    }
    if !s.set.lock().unwrap().on {
        return json!({"error": "the person has switched Basira off. Ask them to switch it on in the app"});
    }
    let mut g = s.hands.lock().unwrap();
    if g.is_err() {
        *g = make(app); // perhaps the screen or the permission is there by now
    }
    let h = match &mut *g {
        Ok(h) => h,
        Err(e) => return json!({"error": *e}),
    };
    if !h.desk.trusted() && cfg!(target_os = "macos") {
        return json!({"error": "macOS does not let Basira see and click yet. The person has to allow it: System Settings > Privacy & Security > Accessibility > Basira"});
    }
    let image = q["image"].as_bool().unwrap_or(false);
    let picture = |h: &Hands, r: &mut Value| {
        if image {
            match h.picture().and_then(|i| {
                let mut b = std::io::Cursor::new(vec![]);
                image::DynamicImage::ImageRgba8(i).to_rgb8().write_to(&mut b, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                Ok(base64::engine::general_purpose::STANDARD.encode(b.into_inner()))
            }) {
                Ok(i) => r["image"] = json!(i),
                Err(e) => r["no_image"] = json!(e),
            }
        }
    };
    if op == "look" {
        let mut r = json!({"screen": h.look(9000)});
        picture(h, &mut r);
        return r;
    }
    {
        let set = s.set.lock().unwrap();
        h.rules = set.rules.clone();
        h.yield_to_mouse = set.mouse;
    }
    if fresh {
        h.begin();
    }
    h.onward = onward;
    let steps = steps(&q);
    let goal = q["goal"].as_str().unwrap_or("").to_string();
    if op == "do" && steps.is_empty() || op == "goal" && goal.is_empty() {
        return json!({"error": if op == "do" { "\"steps\" is empty" } else { "\"goal\" is empty" }});
    }
    let what = if op == "goal" { goal.clone() } else { title(&steps) };
    *s.now.lock().unwrap() = Some(Now { who: who.clone(), what: what.clone(), since: Instant::now() });
    changed(app);
    eye(app, true);
    let t = Instant::now();
    let mut r = if op == "goal" { pursue(app, h, &goal, &q, false) } else { mixed(app, h, &steps) };
    h.onward = false;
    let thought = s.thought.swap(0, Ordering::Relaxed);
    if thought > 0 {
        r["thinking"] = json!((thought as f64 / 10.).round() / 100.); // part of "seconds": the rest is the hands
    }
    picture(h, &mut r);
    drop(g);
    let ok = r.get("error").is_none() && r.get("stopped_at").is_none() && r["done"] != json!(false);
    let last = r["steps"].as_array().and_then(|a| a.last()).cloned().unwrap_or(Value::Null);
    let why = [&r["error"], &r["why"], &last["why"]].iter().find_map(|w| w.as_str()).unwrap_or("").to_string();
    store::note(&json!({"t": seconds(), "who": who, "what": what, "ok": ok, "s": (t.elapsed().as_millis() as f64 / 100.).round() / 10., "why": why, "did": if op == "goal" { r["did"].clone() } else { steps.iter().map(line).collect() }}));
    *s.now.lock().unwrap() = None;
    eye(app, false);
    changed(app);
    r
}

/// Steps with whole pieces for the small model among them, {"do":"goal"}: so the AI can send its plan at once instead of coming
/// back for every page. It stops at the first that is not done, like any other list of steps.
fn mixed(app: &AppHandle, h: &mut Hands, steps: &[Value]) -> Value {
    let is_goal = |s: &Value| s["do"] == "goal";
    if !steps.iter().any(is_goal) {
        return h.run(steps);
    }
    let t = Instant::now();
    let (mut done, mut told, mut thinking) = (0, vec![], 0.);
    let mut r = json!({});
    let mut i = 0;
    while i < steps.len() {
        let n = if is_goal(&steps[i]) { 1 } else { steps[i..].iter().position(is_goal).unwrap_or(steps.len() - i) };
        let ok = if is_goal(&steps[i]) {
            let t = Instant::now();
            let mut g = pursue(app, h, steps[i]["goal"].as_str().unwrap_or(""), &steps[i], i > 0 && matches!(steps[i - 1]["do"].as_str(), Some("open" | "window")));
            thinking += g["thinking"].as_f64().unwrap_or(0.);
            r["screen"] = g["screen"].take();
            let ok = g["done"] == true;
            let mut o = json!({"ok": ok, "ms": t.elapsed().as_millis() as u64});
            for k in ["did", "looks", "thinking", "why", "error", "needs", "perhaps_open"] {
                if !g[k].is_null() {
                    o[k] = g[k].take()
                }
            }
            told.push(o);
            done += ok as usize;
            ok
        } else {
            let mut p = h.run(&steps[i..i + n]);
            r["screen"] = p["screen"].take();
            let some = p["steps"].as_array().cloned().unwrap_or_default();
            done += some.iter().filter(|s| s["ok"] == true).count();
            told.extend(some);
            p.get("stopped_at").is_none()
        };
        if !ok {
            r["stopped_at"] = json!(told.len() - 1);
            break;
        }
        i += n;
    }
    r["done"] = json!(format!("{done}/{}", steps.len()));
    r["seconds"] = json!((t.elapsed().as_millis() as f64 / 10.).round() / 100.);
    r["steps"] = json!(told);
    app.state::<App>().thought.fetch_add((thinking * 1000.) as u64, Ordering::Relaxed);
    r
}

/// A step in few words, without what was written: that may be private.
fn line(s: &Value) -> Value {
    let t = |k: &str| s[k].as_str().map(|t| t.chars().take(60).collect::<String>());
    let what = t("target").or(t("app")).or(t("keys")).or(t("title")).or(t("file")).or(t("for")).or(t("goal")).or_else(|| s["answers"].as_object().map(|a| a.keys().take(8).cloned().collect::<Vec<_>>().join(", "))).unwrap_or_default();
    json!(format!("{} {what}", s["do"].as_str().unwrap_or("?")).trim())
}

fn title(steps: &[Value]) -> String {
    let mut v: Vec<String> = steps.iter().filter_map(|s| line(s).as_str().map(String::from)).collect();
    let n = v.len();
    v.truncate(3);
    v.join(" · ") + if n > 3 { " …" } else { "" }
}

fn pursue(app: &AppHandle, h: &mut Hands, goal: &str, q: &Value, here: bool) -> Value {
    let s = app.state::<App>();
    let id = s.set.lock().unwrap().model.clone();
    let Some(id) = id else { return json!({"error": "no model is chosen in the app, so `goal` does not work. Use `do`"}) };
    if let Err(e) = load(app, &id) {
        return json!({"error": e});
    }
    let mut m = s.mind.lock().unwrap();
    let Some((_, m)) = m.as_mut() else { return json!({"error": "the model was taken away"}) };
    let ahead = if m.on.is_some() { 3 } else { 1 };
    let mut think = |state: &str, qs: &[mind::Question]| m.decide(state, qs);
    let say = |t: &str| {
        let _ = app.emit("said", t);
    };
    let with: Map<String, Value> = q["with"].as_object().cloned().unwrap_or_default();
    let seconds = q["seconds"].as_f64().unwrap_or(600.).clamp(5., 3600.);
    let mut b = brain::Brain { here, hands: h, think: &mut think, say: &say, ahead, looks: 0, thought: 0 };
    if q["live"] == true { b.live(goal, seconds) } else { b.pursue(goal, with, vec![], seconds) }
}

/// Has this card carried this model once? Tried a single time for each pair and version, and kept.
fn proven(card: &str, model: &std::path::Path) -> bool {
    let file = store::home().join("card.json");
    let pair = format!("{} | {card} | {}", env!("CARGO_PKG_VERSION"), model.display());
    let mut known: Map<String, Value> = std::fs::read(&file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    if let Some(v) = known.get(&pair) {
        return v == true;
    }
    let Ok(mut c) = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("probe").arg(model).spawn()) else { return false };
    // a large file takes minutes to come from a slow disk: two minutes, and one second more for each 40 MB
    let most = 120 + std::fs::metadata(model).map_or(0, |m| m.len() / 40_000_000);
    let mut said = None;
    for _ in 0..most * 10 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(Some(s)) = c.try_wait() {
            said = Some(s.success());
            break;
        }
    }
    let _ = c.kill();
    let _ = c.wait();
    // no answer in time is not a no: it is asked again at the next start
    let Some(ok) = said else { return false };
    known.insert(pair, json!(ok));
    let _ = std::fs::write(file, json!(known).to_string());
    ok
}

fn load(app: &AppHandle, id: &str) -> Result<(), String> {
    let s = app.state::<App>();
    let mut m = s.mind.lock().unwrap();
    if m.as_ref().is_some_and(|m| m.0 == id) {
        return Ok(());
    }
    *m = None; // the old one gives its memory back first
    s.runs.lock().unwrap().clear();
    let p = models::path(id).ok_or("the file of the model is gone: choose it again in the app")?;
    *s.model.lock().unwrap() = (true, String::new());
    changed(app);
    let r = mind::Mind::load(&p, |card| proven(card, &p));
    let e = r.as_ref().err().cloned().unwrap_or_default();
    *s.model.lock().unwrap() = (false, e.clone());
    *s.runs.lock().unwrap() = r.as_ref().map(|m| m.on.clone().unwrap_or("cpu".into())).unwrap_or_default();
    changed(app);
    *m = Some((id.into(), r?));
    Ok(())
}

// ------------------------------------------------------------------ the hands and what they tell

fn make(app: &AppHandle) -> Result<Hands, String> {
    let mut h = Hands::new()?;
    let s = app.state::<App>();
    s.glass.store(h.desk.glass(), Ordering::Relaxed);
    h.halt = s.halt.clone();
    let a = app.clone();
    h.seen = Arc::new(move |x, y| {
        let _ = a.emit_to("eye", "seen", (x, y));
    });
    let a = app.clone();
    h.mark = Arc::new(move |m| mark(&a, m));
    let a = app.clone();
    h.own = Arc::new(move |x, y| {
        ["main", "ask"].iter().filter_map(|n| a.get_webview_window(n)).any(|w| {
            let (Ok(true), Ok(p), Ok(z)) = (w.is_visible(), w.outer_position(), w.outer_size()) else { return false };
            let k = if cfg!(target_os = "macos") { w.scale_factor().unwrap_or(1.) } else { 1. };
            let (x, y) = (x as f64 * k - p.x as f64, y as f64 * k - p.y as f64);
            // behind another window it does not matter, but only the one in front can be asked for that
            w.is_focused().unwrap_or(false) && x >= 0. && y >= 0. && x < z.width as f64 && y < z.height as f64 || *n_ask(&w) && x >= 0. && y >= 0. && x < z.width as f64 && y < z.height as f64
        })
    });
    let a = app.clone();
    h.meant = Arc::new(move |known, ask, of| meant(&a, known, ask, of));
    let a = app.clone();
    h.eyes = Arc::new(move |p, what, ask| look_for(&a, p, what, ask));
    let a = app.clone();
    h.ask = Arc::new(move |k, words| ask(&a, json!({"kind": k, "words": words})));
    Ok(h)
}

/// One narrow question for the model beside the hands: which of these is meant? It answers only when it is nearly certain.
/// All else goes back to the AI, which knows why it is doing this.
fn meant(app: &AppHandle, known: &str, ask: &str, of: &[String]) -> Option<(usize, f32)> {
    const NONE: &str = "none of these";
    let s = app.state::<App>();
    let mut g = s.mind.try_lock().ok()?; // while it pursues a goal it asks for itself
    let (_, m) = g.as_mut()?;
    // a turn of the AI takes about three seconds: a processor that needs longer than that is no help
    let most = if m.on.is_some() { 6000 } else { 260 };
    if of.is_empty() || of.iter().map(|o| o.chars().count() + 6).sum::<usize>() > most {
        return None;
    }
    let mut o = of.to_vec();
    o.push(NONE.into());
    let t = Instant::now();
    let a = m.decide(known, &[mind::Question { ask: ask.into(), options: Some(o) }]);
    s.thought.fetch_add(t.elapsed().as_millis() as u64, Ordering::Relaxed);
    let a = a.ok()?.remove(0);
    (a.pick < of.len() && a.sure >= CERTAIN).then_some((a.pick, a.sure))
}

/// The words in which the eyes are asked for a thing.
fn about(what: &str, ask: hands::spots::Look) -> (String, Vec<mind::Question>) {
    use hands::spots::Look::*;
    let which = |n: usize| mind::Question { ask: format!("Which number is at {what:?}?"), options: Some((1..=n).map(|i| i.to_string()).chain(["it is not in the picture".to_string()]).collect()) };
    let is = |it: String| mind::Question { ask: format!("Is {it} {what}?"), options: None };
    match ask {
        Which(n) => ("A picture of the screen. Every thing in it has a number in an orange box at its upper left corner.".into(), vec![which(n)]),
        WhichAndEach(n, ruler) => (format!("Things from the screen, enlarged. Each has a number in an orange box at its upper left corner.{ruler}"), std::iter::once(which(n)).chain((1..=n).map(|k| is(format!("number {k}")))).collect()),
        Framed => ("A part of the screen, enlarged. One thing in it has an orange frame.".into(), vec![is("the thing in the orange frame".into())]),
        This(ruler) => (format!("One thing from the screen, enlarged.{ruler}"), vec![is("this".into())]),
    }
}

/// What is looked for by its look. Only on a graphics card: a processor needs two minutes.
fn look_for(app: &AppHandle, p: &image::RgbImage, what: &str, ask: hands::spots::Look) -> Option<Vec<Vec<f32>>> {
    let s = app.state::<App>();
    let mut g = s.mind.try_lock().ok()?;
    let (_, m) = g.as_mut()?;
    if m.on.is_none() || !m.sees() {
        return None;
    }
    let (state, qs) = about(what, ask);
    let t = Instant::now();
    let a = m.see(p, &state, &qs);
    s.thought.fetch_add(t.elapsed().as_millis() as u64, Ordering::Relaxed);
    a.map_err(|e| eprintln!("the eyes: {e}")).ok()?;
    Some(m.odds.clone())
}

/// The question always lies on top.
fn n_ask(w: &tauri::WebviewWindow) -> &'static bool {
    if w.label() == "ask" { &true } else { &false }
}

/// The person decides, in a window of our own. No answer within a minute is a no.
fn ask(app: &AppHandle, q: Value) -> bool {
    let s = app.state::<App>();
    let n = s.asked.fetch_add(1, Ordering::Relaxed) + 1;
    let who = s.now.lock().unwrap().as_ref().map(|n| n.who.clone()).unwrap_or_default();
    let mut q = q;
    q["n"] = json!(n);
    q["who"] = json!(who);
    *s.ask.open.lock().unwrap() = (n, Some(q), None);
    let old = app.get_webview_window("ask");
    match old {
        Some(w) => {
            let _ = w.emit("changed", ());
            let _ = w.center();
            let _ = w.show();
            let _ = w.set_focus();
        }
        None => {
            let _ = WebviewWindowBuilder::new(app, "ask", WebviewUrl::App("ask.html".into())).title("بصيرة").inner_size(420., 236.).resizable(false).minimizable(false).maximizable(false).always_on_top(true).center().theme(Some(tauri::Theme::Dark)).background_color(tauri::window::Color(20, 21, 24, 255)).build();
        }
    }
    let end = Instant::now() + Duration::from_secs(60);
    let mut g = s.ask.open.lock().unwrap();
    while g.2.is_none() && !s.halt.load(Ordering::Relaxed) && Instant::now() < end {
        g = s.ask.bell.wait_timeout(g, Duration::from_millis(200)).unwrap().0;
    }
    let yes = g.2 == Some(true) && !s.halt.load(Ordering::Relaxed);
    *g = (n, None, None);
    drop(g);
    if let Some(w) = app.get_webview_window("ask") {
        let _ = w.hide();
    }
    std::thread::sleep(Duration::from_millis(150)); // the window below gets the keyboard back
    yes
}

fn over(app: &AppHandle, name: &str, page: &str, w: f64, h: f64, at: (f64, f64)) -> Option<tauri::WebviewWindow> {
    if !app.state::<App>().glass.load(Ordering::Relaxed) {
        return None;
    }
    if let Some(w) = app.get_webview_window(name) {
        return Some(w);
    }
    let b = WebviewWindowBuilder::new(app, name, WebviewUrl::App(page.into())).title("Basira").inner_size(w, h).position(at.0, at.1).decorations(false).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible_on_all_workspaces(true).visible(cfg!(target_os = "linux"));
    let w = b.build().ok()?;
    if cfg!(target_os = "linux") {
        std::thread::sleep(Duration::from_millis(120)); // X11 lets clicks through only a window that is there
    }
    let _ = w.set_ignore_cursor_events(true); // clicks go through
    Some(w)
}

/// Size of the first screen as the windows count it.
fn screen(app: &AppHandle) -> (f64, f64, f64) {
    app.primary_monitor().ok().flatten().map_or((1280., 800., 1.), |m| (m.size().width as f64 / m.scale_factor(), m.size().height as f64 / m.scale_factor(), m.scale_factor()))
}

/// The eye is drawn by a thread of its own: the hands never wait for it.
fn eye(app: &AppHandle, on: bool) {
    static TO: std::sync::OnceLock<std::sync::mpsc::Sender<bool>> = std::sync::OnceLock::new();
    let to = TO.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let a = app.clone();
        std::thread::spawn(move || rx.iter().for_each(|on| draw_eye(&a, on)));
        tx
    });
    let _ = to.send(on);
}

fn draw_eye(app: &AppHandle, on: bool) {
    if !on {
        let _ = app.emit_to("eye", "rest", ());
        return;
    }
    if !app.state::<App>().set.lock().unwrap().eye {
        return;
    }
    let (w, _, _) = screen(app);
    if let Some(e) = over(app, "eye", "eye.html", 150., 96., ((w - 150.) / 2., 0.)) {
        let _ = e.show();
        let _ = app.emit_to("eye", "wake", ());
    }
}

fn mark(app: &AppHandle, mut m: Value) {
    let (w, h, k) = screen(app);
    let s = app.state::<App>();
    if m.is_null() {
        s.marks.lock().unwrap().clear();
        if let Some(o) = app.get_webview_window("marks") {
            let _ = app.emit_to("marks", "marks", ());
            let _ = o.hide();
        }
        return;
    }
    m["scale"] = json!(if cfg!(target_os = "macos") { 1. } else { k });
    m["until"] = json!(seconds() as f64 + m["seconds"].as_f64().unwrap_or(12.));
    {
        let mut all = s.marks.lock().unwrap();
        if m["number"].is_null() {
            all.clear() // numbered ones stand side by side
        }
        all.push(m);
    }
    if let Some(o) = over(app, "marks", "marks.html", w, h, (0., 0.)) {
        let _ = o.show();
        let _ = app.emit_to("marks", "marks", ());
    }
}

#[tauri::command]
fn marks(w: tauri::WebviewWindow, s: State<App>) -> Value {
    // a panel may have pushed the window aside
    let p = w.inner_position().unwrap_or_default();
    let k = w.scale_factor().unwrap_or(1.);
    json!({"all": *s.marks.lock().unwrap(), "x": p.x as f64 / k, "y": p.y as f64 / k})
}

fn halt(app: &AppHandle) {
    app.state::<App>().halt.store(true, Ordering::Relaxed);
    changed(app);
}

// ------------------------------------------------------------------ what the windows ask for

#[tauri::command]
fn state(app: AppHandle, s: State<App>) -> Value {
    let set = s.set.lock().unwrap().clone();
    let now = s.now.lock().unwrap().as_ref().map(|n| json!({"who": n.who, "what": n.what, "s": n.since.elapsed().as_secs()}));
    let m = s.model.lock().unwrap().clone();
    let f: Map<String, Value> = s.fetch.lock().unwrap().iter().map(|(k, v)| (k.clone(), json!(v.0))).collect();
    // the hands may be at work; then all is well
    let trouble = match s.hands.try_lock() {
        Ok(h) => match &*h {
            Err(e) => json!({"why": e}),
            Ok(h) if !h.desk.trusted() => json!({"why": if cfg!(target_os = "macos") { "trust" } else { "names" }}),
            _ => Value::Null,
        },
        _ => Value::Null,
    };
    let own = set.model.clone();
    json!({"set": set, "now": now, "who": *s.who.lock().unwrap(), "models": models::list(own.as_deref()), "loading": m.0, "model_error": m.1, "runs": *s.runs.lock().unwrap(), "fetching": f, "clients": connect::list(), "command": connect::command(), "autostart": app.autolaunch().is_enabled().unwrap_or(false), "trouble": trouble, "version": env!("CARGO_PKG_VERSION"), "mind": cfg!(feature = "mind")})
}

#[tauri::command]
fn log() -> Vec<Value> {
    store::log(200)
}

#[tauri::command]
fn forget() {
    store::forget();
}

#[tauri::command]
fn change(app: AppHandle, s: State<App>, key: String, value: Value) -> Result<(), String> {
    let mut set = s.set.lock().unwrap();
    match key.as_str() {
        "on" => {
            set.on = value.as_bool().unwrap_or(true);
            if !set.on {
                s.halt.store(true, Ordering::Relaxed)
            }
        }
        "eye" => set.eye = value.as_bool().unwrap_or(true),
        "mouse" => set.mouse = value.as_bool().unwrap_or(true),
        "lang" => set.lang = value.as_str().unwrap_or("ar").into(),
        "autostart" => {
            let a = app.autolaunch();
            if value.as_bool().unwrap_or(false) { a.enable() } else { a.disable() }.map_err(|e| e.to_string())?
        }
        "stop_key" => {
            let k = value.as_str().unwrap_or("").to_string();
            let g = app.global_shortcut();
            g.register(k.as_str()).map_err(|_| "this key is taken by another program".to_string())?;
            let _ = g.unregister(set.stop_key.as_str());
            set.stop_key = k;
        }
        k => {
            let r: Rule = serde_json::from_value(value).map_err(|e| e.to_string())?;
            let x = &mut set.rules;
            *match k {
                "act" => &mut x.act,
                "open" => &mut x.open,
                "send" => &mut x.send,
                "delete" => &mut x.delete,
                "secret" => &mut x.secret,
                "system" => &mut x.system,
                _ => return Err(format!("unknown: {k}")),
            } = r;
        }
    }
    set.save()?;
    drop(set);
    changed(&app);
    Ok(())
}

#[tauri::command]
fn stop(app: AppHandle) {
    halt(&app)
}

#[tauri::command]
fn tie(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    connect::set(&id, on)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
fn asked(s: State<App>) -> Option<Value> {
    s.ask.open.lock().unwrap().1.clone()
}

#[tauri::command]
fn decide(s: State<App>, n: u64, yes: bool) {
    let mut g = s.ask.open.lock().unwrap();
    if g.0 == n && g.1.is_some() {
        g.2 = Some(yes);
        s.ask.bell.notify_all();
    }
}

#[tauri::command]
fn fetch(app: AppHandle, s: State<App>, id: String) {
    let mut f = s.fetch.lock().unwrap();
    if let Some((_, stop)) = f.remove(&id) {
        stop.store(true, Ordering::Relaxed); // pressed again: stop. What is here stays
        changed(&app);
        return;
    }
    let halt = Arc::new(AtomicBool::new(false));
    f.insert(id.clone(), (0., halt.clone()));
    drop(f);
    std::thread::spawn(move || {
        let s = app.state::<App>();
        let r = models::fetch(&id, &halt, |p| {
            if let Some(x) = s.fetch.lock().unwrap().get_mut(&id) {
                x.0 = p
            }
            let _ = app.emit("fetching", (&id, p));
        });
        if !halt.load(Ordering::Relaxed) {
            s.fetch.lock().unwrap().remove(&id);
        }
        match r {
            Ok(()) => take(&app, &id),
            Err(e) => s.model.lock().unwrap().1 = e,
        }
        changed(&app);
    });
}

fn take(app: &AppHandle, id: &str) {
    let s = app.state::<App>();
    {
        let mut set = s.set.lock().unwrap();
        set.model = Some(id.into());
        let _ = set.save();
    }
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || load(&app, &id));
}

#[tauri::command]
fn choose(app: AppHandle, id: String) {
    take(&app, &id);
    changed(&app);
}

#[tauri::command]
fn unload(app: AppHandle, s: State<App>, id: String) -> Result<(), String> {
    if s.set.lock().unwrap().model.as_deref() == Some(&id) {
        let Ok(mut m) = s.mind.try_lock() else { return Err("the model is at work: stop it first".into()) };
        *m = None;
        let mut set = s.set.lock().unwrap();
        set.model = None;
        set.save()?;
    }
    let r = if models::ALL.iter().any(|m| m.id == id) { models::remove(&id) } else { Ok(()) }; // a file of the person's own stays where it is
    changed(&app);
    r
}

#[tauri::command]
fn bring(app: AppHandle) {
    use tauri_plugin_dialog::DialogExt;
    let a = app.clone();
    app.dialog().file().add_filter("GGUF", &["gguf"]).pick_file(move |f| {
        if let Some(p) = f.and_then(|f| f.into_path().ok()) {
            take(&a, &p.to_string_lossy());
            changed(&a);
        }
    });
}

/// Where the person allows it: macOS asks for this by itself only once.
#[tauri::command]
fn trust() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").spawn();
}

// ------------------------------------------------------------------

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).title("بصيرة").inner_size(1040., 700.).min_inner_size(820., 560.).center().theme(Some(tauri::Theme::Dark)).background_color(tauri::window::Color(12, 13, 15, 255)).build();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => return mcp::run(),
        Some("probe") => std::process::exit(!args.get(1).is_some_and(|p| mind::Mind::probe(std::path::Path::new(p))) as i32),
        Some("--version") => return println!("basira {}", env!("CARGO_PKG_VERSION")),
        _ => {}
    }
    // without its first thread the app is dead, whatever the others do: then a new one can start
    let tell = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        tell(p);
        // without a console nobody would see it
        let _ = std::fs::write(store::home().join("crash.txt"), format!("{} {}\n{p}\n", env!("CARGO_PKG_VERSION"), std::env::consts::OS));
        if std::thread::current().name() == Some("main") {
            std::process::exit(101)
        }
    }));
    let hidden = args.iter().any(|a| a == "--hidden");
    let r = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == "--hidden") {
                show(app)
            }
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, _, e| if e.state() == ShortcutState::Pressed { halt(app) }).build())
        .invoke_handler(tauri::generate_handler![state, log, forget, change, stop, tie, asked, decide, fetch, choose, unload, bring, trust, marks])
        .setup(move |app| {
            let a = app.handle().clone();
            let set = Settings::load();
            let _ = a.global_shortcut().register(set.stop_key.as_str());
            let ar = set.lang == "ar";
            let model = set.model.clone();
            app.manage(App { set: Mutex::new(set), hands: Mutex::new(Err("…".into())), glass: AtomicBool::new(false), mind: Mutex::new(None), model: Default::default(), fetch: Default::default(), halt: Default::default(), now: Default::default(), who: Default::default(), ask: Default::default(), asked: AtomicU64::new(0), marks: Default::default(), thought: Default::default(), runs: Default::default(), queue: Default::default() });
            // The hands are made on a thread of their own that never ends. On Windows they need COM in its free form, the windows
            // need it bound to theirs: one thread cannot have both, and the free form lasts as long as a thread that has it.
            let (b, (tx, rx)) = (a.clone(), std::sync::mpsc::channel());
            std::thread::spawn(move || {
                let _ = tx.send(make(&b));
                loop {
                    std::thread::park()
                }
            });
            *a.state::<App>().hands.lock().unwrap() = rx.recv().unwrap_or(Err("the hands could not be made".into()));
            let b = a.clone();
            link::serve(move |q| answer(&b, q))?;
            let m = Menu::with_items(app, &[&MenuItem::with_id(app, "stop", if ar { "إيقاف" } else { "Stop" }, true, None::<&str>)?, &MenuItem::with_id(app, "open", if ar { "فتح" } else { "Open" }, true, None::<&str>)?, &MenuItem::with_id(app, "quit", if ar { "إغلاق" } else { "Quit" }, true, None::<&str>)?])?;
            let t = TrayIconBuilder::with_id("tray").icon(app.default_window_icon().cloned().ok_or("no icon")?).menu(&m).show_menu_on_left_click(cfg!(target_os = "linux")).tooltip("Basira").on_menu_event(|app, e| match e.id().as_ref() {
                "stop" => halt(app),
                "open" => show(app),
                _ => app.exit(0),
            }).on_tray_icon_event(|t, e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    show(t.app_handle())
                }
            }).build(app);
            if let Err(e) = t {
                eprintln!("no tray here: {e}");
            }
            if !hidden {
                show(&a)
            }
            if let Some(id) = model {
                std::thread::spawn(move || load(&a, &id));
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                // it goes on beside the clock; "Quit" there ends it
                api.prevent_close();
                let _ = w.hide();
                if w.label() == "ask" {
                    let s = w.state::<App>();
                    s.ask.open.lock().unwrap().2 = Some(false);
                    s.ask.bell.notify_all();
                }
            }
        })
        .build(tauri::generate_context!());
    match r {
        Ok(a) => a.run(|_, _| {}),
        Err(e) => {
            eprintln!("Basira cannot start: {e}");
            std::process::exit(1)
        }
    }
}
