//! Carries out steps one after the other and stops at the first that fails, saying why.

use crate::desk::Desk;
use crate::draw;
use crate::find::{Found, find, plain};
use crate::gate::{self, Kind, Rule, Rules};
use crate::keys::Keys;
use crate::palette;
use crate::screen::{Element, Role, Window, name_the_nameless, told};
use crate::spots;
use enigo::Button;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Asks the person: may this be done? (kind, words)
pub type Ask = Arc<dyn Fn(Kind, &str) -> bool + Send + Sync>;
/// Told where the hands are, for the eye on the screen.
pub type Seen = Arc<dyn Fn(i32, i32) + Send + Sync>;

/// Draws a ring, an arrow and words over the screen for the person; null takes everything away.
pub type Mark = Arc<dyn Fn(Value) + Send + Sync>;
/// Is this place on a window of Basira itself? There nobody but the person clicks.
pub type Own = Arc<dyn Fn(i32, i32) -> bool + Send + Sync>;

/// The small model beside the hands. (what is known, the question, the things to choose from) -> which one, how sure.
/// None: there is none, it is too slow here for so many, or it is not sure enough.
pub type Meant = Arc<dyn Fn(&str, &str, &[String]) -> Option<(usize, f32)> + Send + Sync>;

/// The eyes of the model. (a picture, what is looked for, what is asked) -> for each question how likely each answer is, as
/// `spots::seek` wants it. None: it has no eyes.
pub type Eyes = Arc<dyn Fn(&image::RgbImage, &str, spots::Look) -> Option<Vec<Vec<f32>>> + Send + Sync>;

pub struct Hands {
    pub desk: Desk,
    keys: Keys,
    pub rules: Rules,
    /// stop as soon as the person moves the mouse
    pub yield_to_mouse: bool,
    pub ask: Ask,
    pub seen: Seen,
    pub mark: Mark,
    pub own: Own,
    pub meant: Meant,
    pub eyes: Eyes,
    /// what was taken for what, to be told
    took: std::cell::RefCell<Vec<String>>,
    marked: bool,
    /// what is pressed moves about by itself: it is pressed where it is, not where it was
    pub adrift: bool,
    pub halt: Arc<AtomicBool>,
    /// where was drawn last: the window, and the paper in it. Once something is drawn on it, it is empty no more
    paper: Option<(u64, crate::Rect, crate::Rect)>,
    /// points on the lines drawn last: there the colour of the lines can be seen
    pen: Vec<(i32, i32)>,
    /// nothing with a name lies on the paper: known since it was looked at last, and true till something is clicked
    bare: bool,
    /// the next steps are on their way already: nobody reads the screen in between
    pub onward: bool,
    /// the window that was read last, and how many milliseconds that took
    cost: std::cell::Cell<(u64, u64)>,
}

struct Fail {
    problem: &'static str,
    why: String,
    maybe: Vec<String>,
}

enum Thing {
    Named(Window, Vec<Element>, usize),
    Seen(Window, (i32, i32)),
}

impl From<String> for Fail {
    fn from(why: String) -> Fail {
        Fail { problem: "failed", why, maybe: vec![] }
    }
}

fn fail<T>(problem: &'static str, why: impl Into<String>) -> Result<T, Fail> {
    Err(Fail { problem, why: why.into(), maybe: vec![] })
}

const FILL: &[Role] = &[Role::Field, Role::Check, Role::Radio, Role::List, Role::Slider];

fn text(s: &Value, k: &str) -> Option<String> {
    match s.get(k)? {
        Value::String(t) => Some(t.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn point(v: Option<&Value>) -> Option<(i32, i32)> {
    let a = v?.as_array()?;
    Some((a.first()?.as_f64()? as i32, a.get(1)?.as_f64()? as i32))
}

/// One move of the hands on a screen that has just been read.
#[derive(Clone, Copy, Debug)]
pub enum Quick<'a> {
    Click,
    Double,
    Right,
    Hold,
    /// this text into the field, and Enter if so wished
    Write(&'a str, bool),
    /// dragged onto this
    Onto(&'a Element),
    /// a slider to this value
    To(f64),
}

/// What can be pressed and lies on the paper: it came there after the paper was found.
fn covers<'a>(es: &'a [Element], paper: &crate::Rect) -> Vec<&'a Element> {
    es.iter().filter(|e| e.role.acts() && !e.rect.empty() && e.rect.w < paper.w && e.rect.h < paper.h && paper.holds(e.rect.middle())).collect()
}

impl Hands {
    pub fn new() -> Result<Hands, String> {
        Ok(Hands { desk: Desk::new()?, keys: Keys::new()?, rules: Rules::default(), yield_to_mouse: true, ask: Arc::new(|_, _| false), seen: Arc::new(|_, _| {}), mark: Arc::new(|_| {}), own: Arc::new(|_, _| false), meant: Arc::new(|_, _, _| None), eyes: Arc::new(|_, _, _| None), took: Default::default(), marked: false, adrift: false, halt: Arc::new(AtomicBool::new(false)), paper: None, pen: vec![], bare: false, onward: false, cost: Default::default() })
    }

    fn window(&self, part: Option<&str>) -> Result<Window, Fail> {
        let ws = self.desk.windows()?;
        let hit = match part {
            Some(p) => {
                let p = plain(p);
                ws.iter().find(|w| plain(&w.title).contains(&p) || plain(&w.app).contains(&p))
            }
            None => ws.iter().find(|w| w.active).or(ws.first()),
        };
        // "in" may name what stands at the top of the page instead of the title
        let hit = hit.or_else(|| {
            let (p, w) = (plain(part?), ws.iter().find(|w| w.active)?);
            (!p.is_empty() && self.elements(w).iter().any(|e| plain(&e.name).contains(&p))).then_some(w)
        });
        match hit {
            Some(w) => Ok(w.clone()),
            None => Err(Fail { problem: "no_window", why: part.map_or("no window is open".into(), |p| format!("no window has {p:?} in its title")), maybe: ws.iter().take(8).map(|w| w.title.clone()).collect() }),
        }
    }

    fn elements(&self, w: &Window) -> Vec<Element> {
        let t = Instant::now();
        let mut es = self.desk.elements(w);
        self.cost.set((w.id, t.elapsed().as_millis() as u64));
        name_the_nameless(&mut es);
        es
    }

    /// The screen in words.
    pub fn look(&self, room: usize) -> String {
        let ws = match self.desk.windows() {
            Ok(w) => w,
            Err(e) => return e,
        };
        let front = ws.iter().find(|w| w.active).or(ws.first());
        let es = front.map(|w| self.elements(w)).unwrap_or_default();
        told(&ws, front.map(|w| (w, es.as_slice())), room)
    }

    /// What is in the window in front, for the model.
    pub fn front_view(&self) -> Option<(Vec<Window>, Window, Vec<Element>)> {
        let ws = self.desk.windows().ok()?;
        let w = ws.iter().find(|w| w.active).or(ws.first())?.clone();
        let es = self.elements(&w);
        Some((ws, w, es))
    }

    /// The same for a screen that changes with every step: of a browser only the page.
    pub fn page_view(&self) -> Option<(Window, Vec<Element>)> {
        let w = self.desk.windows().ok()?.into_iter().find(|w| w.active)?;
        let mut es = self.desk.page(&w);
        es.retain(|e| !e.away());
        name_the_nameless(&mut es);
        Some((w, es))
    }

    pub fn picture(&self) -> Result<image::RgbaImage, String> {
        self.desk.shot()
    }

    fn may(&self, k: Kind, words: &str) -> Result<(), Fail> {
        match self.rules.of(k) {
            Rule::Allow => Ok(()),
            Rule::Ask if (self.ask)(k, words) => Ok(()),
            Rule::Ask => fail("refused", format!("the person did not agree to this: {words}")),
            Rule::Deny => fail("refused", format!("the person has forbidden this ({}). Tell them; do not look for a way around it", serde_json::to_value(k).unwrap().as_str().unwrap_or(""))),
        }
    }

    /// The thing with this name; and if nothing has this name, the one that is surely meant by it.
    fn seek(&self, step: &Value, target: &str, only: &[Role]) -> Result<(Window, Vec<Element>, usize), Fail> {
        let e = match self.exact(step, target, only) {
            Err(e) if e.problem == "not_found" => e,
            r => return r,
        };
        let w = self.window(text(step, "in").as_deref())?;
        let es = self.elements(&w);
        let mut c: Vec<usize> = vec![];
        for (i, x) in es.iter().enumerate() {
            let fits = if only.is_empty() { x.role.acts() } else { only.contains(&x.role) };
            if fits && x.enabled && !x.secret && !plain(&x.name).is_empty() && !c.iter().any(|&j| es[j].name == x.name) {
                c.push(i)
            }
        }
        let names: Vec<String> = c.iter().map(|&i| es[i].text()).collect();
        let Some((k, _)) = (self.meant)(&format!("Window: {}", w.title), &format!("Somebody wants to use {target:?}, but nothing here has just this name. Which of these is meant?"), &names) else { return Err(e) };
        let x = &es[c[k]];
        // sending, buying and deleting are never guessed
        if gate::click(Some(x), target, &w, &es) != Kind::Act {
            return Err(Fail { maybe: vec![x.text()], ..e });
        }
        self.took.borrow_mut().push(format!("{target} -> {}", x.name));
        Ok((w, es, c[k]))
    }

    /// First by its name; and where nothing has that name, by its look.
    fn named_or_seen(&self, step: &Value, target: &str) -> Result<Thing, Fail> {
        // the red one of a paint program
        if let Some(c) = palette::meant(target) {
            // while something is being drawn, a colour is meant, and to ask a large program for all its names takes longer than the picture
            let draws = |w: &Window| self.paper.as_ref().is_some_and(|p| p.0 == w.id && p.1 == w.rect);
            if let Ok(w) = self.window(text(step, "in").as_deref()) && (draws(&w) || self.slow(&w) || self.exact(&with(step, "within", json!(0)), target, &[]).is_err()) {
                self.front(&w)?;
                let p = image::DynamicImage::from(self.desk.shot()?).into_rgb8();
                let r = w.rect.and(&crate::Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
                if !r.empty() && let Some(q) = palette::swatch(&image::imageops::crop_imm(&p, r.x as u32, r.y as u32, r.w as u32, r.h as u32).to_image(), c) {
                    let m = q.middle();
                    return Ok(Thing::Seen(w, (r.x + m.0, r.y + m.1)));
                }
            }
        }
        // a page that names nothing will not name this one in three seconds either. The bar of a browser above it has names, but
        // not the page's
        let names = |w: &Window| self.desk.page(w).iter().filter(|e| e.role.acts() && !e.name.trim().is_empty() && e.rect.middle().1 > w.rect.y + w.rect.h / 6).count();
        let own = step.get("within").is_some() && step.get("quick").is_none();
        let blind = !own && self.window(text(step, "in").as_deref()).is_ok_and(|w| names(&w) < 2);
        let first = if blind { self.exact(&with(step, "within", json!(0)), target, &[]) } else { self.seek(step, target, &[]) };
        if first.as_ref().err().is_some_and(|e| e.problem == "not_found") {
            if let Some((w, p)) = self.by_eye(step, target) {
                return Ok(Thing::Seen(w, p));
            }
            if blind {
                return self.seek(step, target, &[]).map(|(w, es, i)| Thing::Named(w, es, i));
            }
        }
        first.map(|(w, es, i)| Thing::Named(w, es, i))
    }

    /// Where a thing stands that has no name in the system, only a look. What sends, buys or deletes is never guessed.
    fn by_eye(&self, step: &Value, target: &str) -> Option<(Window, (i32, i32))> {
        let w = self.window(text(step, "in").as_deref()).ok()?;
        if gate::click(None, target, &w, &[]) != Kind::Act {
            return None;
        }
        self.front(&w).ok()?;
        let mut p = self.desk.shot().ok()?;
        // after another step the screen may still be changing
        for _ in 0..if step.get("quick").is_some() { 0 } else { 10 } {
            sleep(Duration::from_millis(120));
            let now = self.desk.shot().ok()?;
            if std::mem::replace(&mut p, now) == p {
                break;
            }
        }
        let p = image::DynamicImage::from(p).into_rgb8();
        let r = w.rect.and(&crate::Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
        if r.empty() {
            return None;
        }
        let p = image::imageops::crop_imm(&p, r.x as u32, r.y as u32, r.w as u32, r.h as u32).to_image();
        let named: Vec<crate::Rect> = self.elements(&w).iter().filter(|e| (e.role.acts() || e.role == Role::Text) && !e.name.trim().is_empty()).map(|e| crate::Rect { x: e.rect.x - r.x, y: e.rect.y - r.y, ..e.rect }).collect();
        let at = spots::seek(&p, &named, |p, ask| (self.eyes)(p, target, ask))?.middle();
        self.took.borrow_mut().push(format!("{target} -> seen at {}, {}", r.x + at.0, r.y + at.1));
        Some((w, (r.x + at.0, r.y + at.1)))
    }

    /// Wait until the thing is there: programs take their time.
    fn exact(&self, step: &Value, target: &str, only: &[Role]) -> Result<(Window, Vec<Element>, usize), Fail> {
        let part = text(step, "in");
        let end = Instant::now() + Duration::from_secs_f64(step.get("within").and_then(Value::as_f64).unwrap_or(3.).clamp(0., 120.));
        loop {
            let (w, found) = match self.window(part.as_deref()) {
                Ok(w) => {
                    let es = self.elements(&w);
                    let f = find(target, &es, only);
                    if let Found::One(i) = f {
                        return Ok((w, es, i));
                    }
                    (Some((w, es)), Ok(f))
                }
                Err(e) => (None, Err(e)),
            };
            let several = matches!(found, Ok(Found::Several(_)));
            if Instant::now() > end || several || self.halt.load(Ordering::Relaxed) {
                return match found {
                    Err(e) => Err(e),
                    Ok(Found::Several(maybe)) => Err(Fail { problem: "unsure", why: format!("{target:?} stands in several places; say which, like \"2nd {target}\", or use \"at\""), maybe }),
                    Ok(Found::None(maybe)) => Err(Fail { problem: "not_found", why: format!("{target:?} is not in {:?}", w.map(|w| w.0.title).unwrap_or_default()), maybe }),
                    Ok(Found::One(_)) => unreachable!(),
                };
            }
            sleep(Duration::from_millis(90));
        }
    }

    fn front(&self, w: &Window) -> Result<(), Fail> {
        if !w.active {
            self.desk.focus(w)?;
            sleep(Duration::from_millis(120));
        }
        Ok(())
    }

    /// The place of a thing, after it has been brought into view.
    fn place(&mut self, w: &Window, e: &Element, target: &str) -> Result<(i32, i32), Fail> {
        // on macOS the menus stand at the top of the screen, outside of every window
        let menu = cfg!(target_os = "macos") && e.role == Role::Menu && !e.rect.empty();
        let frame = self.desk.pane(e).or(e.page).unwrap_or(if menu { e.rect } else { w.rect });
        // the page may have been scrolled for the thing before
        let mut r = if e.page.is_some() { self.desk.rect(e).unwrap_or(e.rect) } else { e.rect };
        if r.empty() || !frame.holds(r.middle()) {
            self.desk.reveal(e);
            sleep(Duration::from_millis(160));
            r = self.desk.rect(e).unwrap_or(r);
        }
        // not every program does what it is asked there: then with the wheel over its nearest neighbour that can be seen
        if r.empty() || !frame.holds(r.middle()) {
            r = self.wheel_to(w, e, frame)?.unwrap_or(r);
        }
        if r.empty() || !frame.holds(r.middle()) {
            return fail("out_of_view", format!("{target:?} is there but not in view: scroll to it first"));
        }
        Ok(r.middle())
    }

    /// Turn the wheel till the thing is in view. Where it stands is known by its neighbours: hidden rows often give no place at all.
    fn wheel_to(&mut self, w: &Window, e: &Element, frame: crate::Rect) -> Result<Option<crate::Rect>, Fail> {
        let (mut before, mut still) = (None, 0);
        for _ in 0..60 {
            if let Some(r) = self.desk.rect(e).filter(|r| !r.empty() && frame.holds(r.middle())) {
                return Ok(Some(r));
            }
            let es = self.elements(w);
            let like: Vec<&Element> = es.iter().filter(|o| o.role == e.role && o.name.is_empty() == e.name.is_empty()).collect();
            let Some(me) = like.iter().position(|o| o.name == e.name && o.value == e.value) else { return Ok(None) };
            let seen = |o: &Element| !o.rect.empty() && frame.holds(o.rect.middle());
            let Some(near) = (0..like.len()).filter(|i| seen(like[*i])).min_by_key(|i| i.abs_diff(me)) else { return Ok(None) };
            let at = like[near].rect.middle();
            // GTK does not count the first turn after the mouse has come in
            still = if before == Some((near, at)) { still + 1 } else { 0 };
            if still > 2 || self.halt.load(Ordering::Relaxed) {
                return Ok(None);
            }
            before = Some((near, at));
            self.not_ours(at)?;
            self.keys.to(at)?;
            self.keys.wheel(if me < near { -3 } else { 3 })?;
            sleep(Duration::from_millis(120));
        }
        Ok(None)
    }

    fn not_ours(&self, p: (i32, i32)) -> Result<(), Fail> {
        if (self.own)(p.0, p.1) { fail("covered", "Basira's own window lies there, and only the person may use it: ask them to close it") } else { Ok(()) }
    }

    fn click_at(&mut self, p: (i32, i32), b: Button, n: u32) -> Result<(), Fail> {
        self.not_ours(p)?;
        (self.seen)(p.0, p.1);
        Ok(self.keys.click(p, b, n)?)
    }

    fn step(&mut self, s: &Value) -> Result<Map<String, Value>, Fail> {
        let mut out = Map::new();
        let Some(act) = text(s, "do") else { return fail("unclear", "a step needs \"do\"") };
        let target = text(s, "target").or_else(|| text(s, "into")).map(|t| if act == "show" { t } else { nth(&t, s) });
        if !matches!(act.as_str(), "show" | "wait" | "read") && self.marked {
            (self.mark)(Value::Null);
            self.marked = false;
        }
        match act.as_str() {
            "click" | "double_click" | "triple_click" | "right_click" | "middle_click" | "hover" => {
                let (b, n) = match act.as_str() {
                    "double_click" => (Button::Left, 2),
                    "triple_click" => (Button::Left, 3),
                    "right_click" => (Button::Right, 1),
                    "middle_click" => (Button::Middle, 1),
                    _ => (Button::Left, 1),
                };
                let p = if let Some(p) = point(s.get("at")) {
                    // even without a name: what lies there decides whether it is allowed
                    self.bare = false;
                    let w = self.desk.windows()?.into_iter().find(|w| w.rect.holds(p)).map_or_else(|| self.window(None), Ok)?;
                    let es = self.elements(&w);
                    let under = es.iter().filter(|e| e.rect.holds(p)).min_by_key(|e| (e.rect.w as i64) * (e.rect.h as i64));
                    if act != "hover" {
                        let name = under.map(|e| e.name.clone()).or(target).unwrap_or_default();
                        self.may(gate::click(under, &name, &w, &es), &format!("{act} {name:?} · {}", w.title))?;
                    }
                    self.front(&w)?;
                    p
                } else {
                    let Some(t) = target else { return fail("unclear", "say what to click: \"target\" or \"at\":[x,y]") };
                    match self.named_or_seen(s, &t)? {
                        Thing::Named(w, es, i) => {
                            self.bare = false;
                            if !es[i].enabled {
                                return fail("disabled", format!("{t:?} cannot be used just now"));
                            }
                            if act != "hover" {
                                self.may(gate::click(Some(&es[i]), &t, &w, &es), &format!("{act} {:?} · {}", es[i].name, w.title))?;
                            }
                            self.front(&w)?;
                            self.place(&w, &es[i], &t)?
                        }
                        Thing::Seen(w, p) => {
                            if act != "hover" {
                                self.may(Kind::Act, &format!("{act} {t:?} · {}", w.title))?;
                            }
                            p
                        }
                    }
                };
                if act == "hover" { self.keys.to(p)? } else { self.click_at(p, b, n)? }
                out.insert("at".into(), json!([p.0, p.1]));
            }
            "type" => {
                let Some(t) = text(s, "text") else { return fail("unclear", "\"type\" needs \"text\"") };
                let clear = s.get("clear").and_then(Value::as_bool).unwrap_or(false);
                let field;
                let mut sheet = false;
                if let Some(target) = target {
                    // a field before the head of a column that has the same name
                    let (w, es, i) = match self.exact(s, &target, &[Role::Field, Role::List, Role::Cell]).or_else(|e| if e.problem == "unsure" { self.exact(&with(s, "within", json!(0)), &target, &[Role::Field]).map_err(|_| e) } else { Err(e) }) {
                        Err(Fail { problem: "not_found", .. }) => self.seek(&with(s, "within", json!(0)), &target, &[])?,
                        r => r?,
                    };
                    self.may(gate::write(Some(&es[i]), &target, &w), &format!("type into {:?} · {}", es[i].name, w.title))?;
                    self.front(&w)?;
                    let p = self.place(&w, &es[i], &target)?;
                    self.click_at(p, Button::Left, 1)?;
                    sleep(Duration::from_millis(40));
                    field = Some(es[i].clone());
                } else {
                    let mut w = self.window(text(s, "in").as_deref())?;
                    if let Some(p) = point(s.get("at")) {
                        w = self.desk.windows()?.into_iter().find(|w| w.rect.holds(p)).unwrap_or(w);
                        let es = self.elements(&w);
                        let under = es.iter().filter(|e| e.rect.holds(p)).min_by_key(|e| (e.rect.w as i64) * (e.rect.h as i64));
                        let name = under.map(|e| e.name.clone()).unwrap_or_default();
                        self.may(gate::click(under, &name, &w, &es), &format!("click {name:?} · {}", w.title))?;
                        self.front(&w)?;
                        self.click_at(p, Button::Left, 1)?;
                        sleep(Duration::from_millis(60));
                    }
                    self.front(&w)?;
                    let mut f = self.desk.focused();
                    // on a button the space in a text would press it: "restore the lost work?" would be answered unread.
                    // What was clicked last may still be handing the keyboard on
                    for _ in 0..6 {
                        if !f.as_ref().is_some_and(Element::pressed_by_space) {
                            break;
                        }
                        sleep(Duration::from_millis(60));
                        f = self.desk.focused();
                    }
                    // the greeting that office programs lay over an empty page asks nothing: it is shut, and what lies under it is meant
                    if f.as_ref().is_some_and(Element::pressed_by_space) && greets(&w.title) {
                        self.keys.press("Escape")?;
                        for _ in 0..25 {
                            sleep(Duration::from_millis(40));
                            let n = self.window(None)?;
                            if n.id != w.id {
                                w = n;
                                break;
                            }
                        }
                        self.front(&w)?;
                        f = self.desk.focused();
                    }
                    if let Some(b) = f.as_ref().filter(|b| b.pressed_by_space()) {
                        return fail("no_field", format!("nothing was typed: the keyboard is on the button {:?} of the window {:?}, not in a field. If it asks something, answer that first; else click the field", b.name, w.title));
                    }
                    self.may(gate::write(f.as_ref(), "", &w), &format!("type · {}", w.title))?;
                    sheet = f.as_ref().is_some_and(Element::in_sheet);
                    field = f.filter(|f| f.role == Role::Field && !f.in_sheet());
                }
                if clear {
                    self.keys.press("mod+a")?;
                }
                self.keys.text(&t)?;
                if s.get("enter").and_then(Value::as_bool).unwrap_or(false) || sheet && left_open(&t) {
                    self.keys.press("enter")?;
                } else if let Some(f) = field && !f.secret && !t.contains(['\n', '\t']) {
                    // did it arrive as it was meant?
                    let mut now = None;
                    for _ in 0..8 {
                        sleep(Duration::from_millis(40));
                        now = self.desk.value(&f);
                        if now.as_deref().is_none_or(|v| v.contains(&t)) {
                            break;
                        }
                    }
                    // of a very long text only the beginning is known
                    if let Some(v) = now && !v.contains(&t) && v.chars().count() < 5000 {
                        out.insert("now".into(), json!(v.chars().take(400).collect::<String>()));
                    }
                }
            }
            "answer" => {
                let Some(Value::Object(a)) = s.get("answers") else { return fail("unclear", "\"answer\" needs \"answers\": {label: value}") };
                // one line that cannot be filled does not keep the others from it
                let (mut bad, mut good): (Vec<Fail>, Vec<&str>) = (vec![], vec![]);
                for (label, want) in a {
                    match self.fill(s, label, want) {
                        Err(e) if matches!(e.problem, "refused" | "stopped") => return Err(e),
                        Err(e) => bad.push(e),
                        Ok(()) => good.push(label),
                    }
                }
                if !bad.is_empty() {
                    let why = bad.iter().map(|b| b.why.as_str()).collect::<Vec<_>>().join("; ");
                    let done = if good.is_empty() { String::new() } else { format!(". Filled: {}", good.join(", ")) };
                    return Err(Fail { problem: bad[0].problem, why: why + &done, maybe: bad.into_iter().flat_map(|b| b.maybe).collect() });
                }
                out.insert("filled".into(), json!(a.len()));
            }
            "key" => {
                let Some(k) = text(s, "keys") else { return fail("unclear", "\"key\" needs \"keys\"") };
                let w = self.window(text(s, "in").as_deref())?;
                self.front(&w)?;
                // a large program needs half a second to say what has the focus, and for most keys it does not matter
                let f = if gate::asks_focus(&k) { self.desk.focused() } else { None };
                self.may(gate::press(&k, Some(&w), f.as_ref()), &format!("key {k} · {}", w.title))?;
                self.keys.press(&k)?;
            }
            "scroll" => {
                let w = self.window(text(s, "in").as_deref())?;
                self.front(&w)?;
                let p = match &target {
                    Some(t) => { let (w, es, i) = self.seek(s, t, &[])?; self.place(&w, &es[i], t)? }
                    None => point(s.get("at")).unwrap_or(w.rect.middle()),
                };
                self.keys.to(p)?;
                (self.seen)(p.0, p.1);
                let up = text(s, "direction").as_deref() == Some("up");
                let n = s.get("amount").and_then(Value::as_i64).unwrap_or(5).clamp(1, 100) as i32;
                if let Some(u) = text(s, "until") {
                    let mut hit = false;
                    for _ in 0..40 {
                        let es = self.elements(&w);
                        if let Found::One(i) = find(&u, &es, &[]) && !es[i].away() && w.rect.holds(es[i].rect.middle()) {
                            hit = true;
                            break;
                        }
                        self.keys.wheel(if up { -4 } else { 4 })?;
                        sleep(Duration::from_millis(110));
                        if self.halt.load(Ordering::Relaxed) {
                            break;
                        }
                    }
                    if !hit {
                        return fail("not_found", format!("{u:?} did not come into view"));
                    }
                } else {
                    self.keys.wheel(if up { -n } else { n })?;
                    sleep(Duration::from_millis(80));
                }
            }
            "drag" => {
                let a = match point(s.get("at")).or(point(s.get("from"))) {
                    Some(p) => p,
                    None => { let Some(t) = &target else { return fail("unclear", "\"drag\" needs \"target\" and \"to\"") }; let (w, es, i) = self.seek(s, t, &[])?; self.front(&w)?; self.place(&w, &es[i], t)? }
                };
                let b = match (point(s.get("to")), text(s, "to")) {
                    (Some(p), _) => p,
                    (_, Some(t)) => { let (w, es, i) = self.seek(s, &t, &[])?; self.may(gate::click(Some(&es[i]), &t, &w, &es).max_drag(&es[i].name), &format!("drag to {:?} · {}", es[i].name, w.title))?; self.place(&w, &es[i], &t)? }
                    _ => return fail("unclear", "\"drag\" needs \"to\""),
                };
                self.may(Kind::Act, "drag")?;
                self.not_ours(a)?;
                self.not_ours(b)?;
                (self.seen)(b.0, b.1);
                self.keys.drag(a, b)?;
            }
            "draw" => {
                let of = |k: &str| {
                    let ps: Vec<&str> = match s.get(k) {
                        Some(Value::String(p)) => vec![p],
                        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
                        _ => vec![],
                    };
                    ps.into_iter().map(|p| draw::lines(p).map_err(|e| Fail { problem: "unclear", why: format!("{e}: {p:?}"), maybe: vec![] })).collect::<Result<Vec<_>, _>>().map(|l| l.concat())
                };
                let mut ls = of("paths")?;
                for l in of("both")? {
                    ls.push(l.iter().map(|p| (100. - p.0, p.1)).collect());
                    ls.push(l);
                }
                if ls.is_empty() {
                    return fail("unclear", "\"draw\" needs \"paths\", such as [\"M20 80 L50 20 L80 80 Z\"]; the paper is 100 wide and 100 high");
                }
                let w = self.window(text(s, "in").as_deref())?;
                self.may(Kind::Act, &format!("draw · {}", w.title))?;
                self.front(&w)?;
                let paper = match self.paper {
                    Some((id, at, p)) if id == w.id && at == w.rect && target.is_none() => p,
                    _ => {
                        let r = match &target {
                            Some(t) => { let (_, es, i) = self.seek(s, t, &[])?; es[i].rect }
                            None => w.rect,
                        };
                        // a window that is still growing has its paper elsewhere a moment later
                        self.still(120, 3000);
                        let p = image::DynamicImage::from(self.desk.shot()?).into_rgb8();
                        let r = r.and(&crate::Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
                        let p = image::imageops::crop_imm(&p, r.x as u32, r.y as u32, r.w.max(0) as u32, r.h.max(0) as u32).to_image();
                        let Some(q) = draw::paper(&p) else { return fail("not_found", "there is no empty place here that is large enough to draw on") };
                        self.pen.clear();
                        self.bare = false;
                        crate::Rect { x: r.x + q.x, y: r.y + q.y, ..q }
                    }
                };
                self.paper = Some((w.id, w.rect, paper));
                let es = if self.bare { vec![] } else { self.elements(&w) };
                let over = covers(&es, &paper);
                self.bare = over.is_empty();
                self.pen.extend(ls.iter().filter(|l| l.len() > 1).filter_map(|l| { let w = draw::way(&paper, l, 12.); w.get(w.len() / 2).copied() }));
                for l in &ls {
                    let way = draw::way(&paper, l, 12.);
                    self.not_ours(way[0])?;
                    if let Some(e) = over.iter().find(|e| e.rect.holds(way[0])) {
                        return fail("covered", format!("{:?} lies on the paper; close it first", e.name));
                    }
                    if self.halt.load(Ordering::Relaxed) || self.yield_to_mouse && self.keys.taken() {
                        break;
                    }
                    (self.seen)(way[0].0, way[0].1);
                    let halt = self.halt.clone();
                    self.keys.trace(&way, || halt.load(Ordering::Relaxed))?;
                }
                out.insert("paper".into(), json!([paper.x, paper.y, paper.w, paper.h]));
            }
            "fill" => {
                let Some(with) = s.get("with").and_then(Value::as_object).filter(|m| !m.is_empty()) else { return fail("unclear", "\"fill\" needs \"with\": {\"orange\": [[50,30]]}, points inside shut areas; choose the program's fill tool before") };
                let mut pours: Vec<(&String, [i32; 3], Vec<(f32, f32, bool)>)> = vec![];
                for (name, at) in with {
                    let Some(c) = palette::meant(name) else { return fail("unclear", format!("{name:?} is not a colour I know: use a plain name or \"#rrggbb\"")) };
                    let one = |v: &Value| -> Option<(f32, f32)> { let a = v.as_array()?; Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)) };
                    let ps: Vec<_> = match one(at) { Some(p) => vec![p], None => at.as_array().map(|a| a.iter().filter_map(one).collect()).unwrap_or_default() };
                    let both = s["both"] == true;
                    let ps: Vec<_> = ps.iter().flat_map(|p| [Some((p.0, p.1, false)), (both && (p.0 - 50.).abs() >= 2.).then_some((100. - p.0, p.1, true))]).flatten().collect();
                    if ps.is_empty() {
                        return fail("unclear", format!("{name:?} needs points, such as [[50,30],[20,80]]"));
                    }
                    pours.push((name, c, ps));
                }
                let w = self.window(text(s, "in").as_deref())?;
                self.may(Kind::Act, &format!("fill · {}", w.title))?;
                self.front(&w)?;
                let Some(paper) = self.paper.as_ref().filter(|p| p.0 == w.id && p.1 == w.rect).map(|p| p.2) else {
                    let had = self.paper.as_ref().is_some_and(|p| p.0 == w.id);
                    return fail("not_found", if had { "the window has another place or size since the lines were drawn, so the points no longer fit: undo, and draw again" } else { "nothing was drawn in this window yet: \"draw\" the lines first" });
                };
                let es = if self.bare { vec![] } else { self.elements(&w) };
                let over = covers(&es, &paper);
                self.bare = over.is_empty();
                // the program may still be painting the last lines
                self.still(100, 3000);
                let whole = image::DynamicImage::from(self.desk.shot()?).into_rgb8();
                let cut = |r: &crate::Rect| image::imageops::crop_imm(&whole, r.x.max(0) as u32, r.y.max(0) as u32, r.w as u32, r.h as u32).to_image();
                let now = cut(&paper);
                let frame = w.rect.and(&crate::Rect { x: 0, y: 0, w: whole.width() as i32, h: whole.height() as i32 });
                let colours = cut(&frame);
                // the colour in which most of the lines were drawn
                let inks: Vec<[u8; 3]> = self.pen.iter().filter(|p| paper.holds(**p)).map(|p| now.get_pixel((p.0 - paper.x) as u32, (p.1 - paper.y) as u32).0).collect();
                let ink = inks.iter().max_by_key(|c| inks.iter().filter(|d| d == c).count()).copied();
                let (mut done, mut left) = (0, vec![]);
                // every point with its area. One that lies on a line takes the area beside it only if no other colour wants that
                let mut areas: Vec<(usize, usize)> = vec![]; // the area, and the colour that has it
                let mut to: Vec<Vec<(i32, i32)>> = vec![vec![]; pours.len()];
                for direct in [true, false] {
                    for (n, (name, c, ps)) in pours.iter().enumerate() {
                        for p in ps {
                            let q = draw::place(&paper, (p.0, p.1));
                            let i = (q.0 - paper.x, q.1 - paper.y);
                            let same = |a: [u8; 3]| (0..3).all(|k| (a[k] as i32 - c[k]).abs() < 24);
                            let (at, area) = match draw::pour(&now, i, ink) {
                                draw::Pour::Shut(k) if direct => (q, k),
                                draw::Pour::Line if direct || ink.is_some_and(same) => continue, // a black pupil in black is there already
                                draw::Pour::Line => match draw::beside(&now, i, ink, paper.w.min(paper.h) / 25) {
                                    Some((b, k)) => ((b.0 + paper.x, b.1 + paper.y), k),
                                    None => { left.push(format!("{name} {} {}: on a line", p.0, p.1)); continue }
                                },
                                draw::Pour::Open if direct && !p.2 => { left.push(format!("{name} {} {}: this area is open to the edge, the colour would run over the whole paper", p.0, p.1)); continue }
                                _ => continue,
                            };
                            match areas.iter().find(|a| a.0 == area) {
                                Some(a) if a.1 == n => done += 1, // it has this colour from another point
                                Some(a) => left.push(format!("{name} {} {}: lies in an area that is {} already", p.0, p.1, pours[a.1].0)),
                                None => { areas.push((area, n)); to[n].push(at) }
                            }
                        }
                    }
                }
                for ((name, c, _), at) in pours.into_iter().zip(to) {
                    if at.is_empty() {
                        continue;
                    }
                    let Some(r) = palette::swatch(&colours, c) else { return fail("not_found", format!("there is no palette here with a colour near {name:?}")) };
                    let m = r.middle();
                    for q in std::iter::once((frame.x + m.0, frame.y + m.1)).chain(at.iter().copied()) {
                        self.not_ours(q)?;
                        if let Some(e) = over.iter().find(|e| e.rect.holds(q)) {
                            return fail("covered", format!("{:?} lies on the paper; close it first", e.name));
                        }
                        if self.halt.load(Ordering::Relaxed) || self.yield_to_mouse && self.keys.taken() {
                            break;
                        }
                        (self.seen)(q.0, q.1);
                        self.keys.trace(&[q], || false)?;
                        sleep(Duration::from_millis(40));
                    }
                    done += at.len();
                }
                out.insert("filled".into(), json!(done));
                if !left.is_empty() {
                    out.insert("left_out".into(), json!(left));
                }
            }
            "show" => {
                if s.get("clear").and_then(Value::as_bool).unwrap_or(false) {
                    (self.mark)(Value::Null);
                    return Ok(out);
                }
                let Some(t) = target else { return fail("unclear", "\"show\" needs \"target\"") };
                let (w, es, i) = self.seek(s, &t, &[])?;
                self.front(&w)?;
                self.place(&w, &es[i], &t)?;
                let r = self.desk.rect(&es[i]).unwrap_or(es[i].rect);
                (self.mark)(json!({"box": [r.x, r.y, r.w, r.h], "text": text(s, "text"), "as": text(s, "as"), "number": s.get("number"), "seconds": s.get("seconds").and_then(Value::as_f64).unwrap_or(12.)}));
                self.marked = true;
            }
            "open" => {
                let (app, file) = (text(s, "app").unwrap_or_default(), text(s, "file").map(at_home));
                if app.is_empty() && file.is_none() {
                    return fail("unclear", "\"open\" needs \"app\" or \"file\"");
                }
                let what = file.as_deref().map(gate::open_file).filter(|k| *k == Kind::System).unwrap_or(gate::open(&app));
                self.may(what, &format!("open {}", if app.is_empty() { file.as_deref().unwrap_or("") } else { &app }))?;
                let was = self.desk.windows()?;
                let front = was.iter().find(|w| w.active).map(|w| w.id);
                let before: Vec<(u64, String)> = was.into_iter().map(|w| (w.id, w.title)).collect();
                let began = Instant::now();
                if let Err(why) = self.desk.open(&app, file.as_deref()) {
                    // "keyboard settings" stands in the menu as "Keyboard"
                    let (one, maybe) = if app.is_empty() { (None, vec![]) } else { program(&app, self.desk.programs()) };
                    let Some(name) = one else { return Err(Fail { problem: "failed", why, maybe }) };
                    self.may(gate::open(&name), &format!("open {name}"))?;
                    self.desk.open(&name, file.as_deref())?;
                    self.took.borrow_mut().push(format!("{app} -> {name}"));
                }
                let end = Instant::now() + Duration::from_secs_f64(s.get("within").and_then(Value::as_f64).unwrap_or(20.));
                let called: Vec<String> = std::iter::once(app.clone()).chain(self.took.borrow().last().cloned()).collect();
                loop {
                    let ws = self.desk.windows()?;
                    // a new window; or one that was there and has another title now, as when a file opens in a tab. But the page of
                    // the browser may change its title at this very moment: then it is not the program that was meant
                    let last = Instant::now() > end;
                    let new = ws.iter().find(|w| !w.title.is_empty() && !before.iter().any(|b| b.0 == w.id));
                    let other = || ws.iter().find(|w| !w.title.is_empty() && !before.contains(&(w.id, w.title.clone())) && (app.is_empty() || last || called.iter().any(|c| akin(c, w))));
                    // a page in a new tab may have the very title of the one before: then its window has come to the front, or was there
                    let same = || ws.iter().find(|w| w.active && file.is_some() && called.iter().any(|c| akin(c, w)) && began.elapsed().as_millis() > if front == Some(w.id) { 1500 } else { 300 });
                    if let Some(w) = new.or_else(other).or_else(same) {
                        if !w.active {
                            let _ = self.desk.focus(w);
                        }
                        // its window is there before its content is
                        for _ in 0..40 {
                            if !self.elements(w).is_empty() || Instant::now() > end {
                                break;
                            }
                            sleep(Duration::from_millis(100));
                        }
                        // a page of the browser is read by what comes after; a program has to be ready, or its keys and lines are lost
                        if !file.as_deref().is_some_and(|f| f.contains("://")) {
                            self.ready(w.pid, file.is_some(), end);
                        }
                        out.insert("window".into(), json!(w.title));
                        break;
                    }
                    if Instant::now() > end {
                        return fail("failed", "it was started, but no new window came. Perhaps it is open already: use \"window\"");
                    }
                    if self.halt.load(Ordering::Relaxed) {
                        return fail("stopped", "the person stopped it");
                    }
                    sleep(Duration::from_millis(100));
                }
            }
            "window" => {
                let Some(t) = text(s, "title").or(text(s, "in")) else { return fail("unclear", "\"window\" needs \"title\"") };
                let w = self.window(Some(&t))?;
                self.desk.focus(&w)?;
                sleep(Duration::from_millis(120));
            }
            "wait" => {
                if let Some(t) = text(s, "for").or(target) {
                    self.exact(&with(s, "within", s.get("within").cloned().unwrap_or(json!(15))), &t, &[]).map(|_| ()).or_else(|e| if e.problem == "unsure" { Ok(()) } else { Err(e) })?;
                } else {
                    let long = s.get("seconds").and_then(Value::as_f64).unwrap_or(1.).clamp(0., 120.);
                    if long <= 2. {
                        // out of caution, after nearly every step: a third of the time went into it. What it is for has happened when the screen rests
                        self.rest((long * 1000.) as u128);
                        return Ok(out);
                    }
                    let end = Instant::now() + Duration::from_secs_f64(long);
                    while Instant::now() < end && !self.halt.load(Ordering::Relaxed) {
                        sleep(Duration::from_millis(40));
                    }
                }
            }
            "read" => {
                let w = self.window(text(s, "in").as_deref())?;
                let es = self.elements(&w);
                let t: Vec<String> = match target {
                    Some(t) => { let (_, es, i) = self.seek(s, &t, &[])?; vec![if es[i].secret { "***".into() } else { self.desk.value(&es[i]).filter(|v| !v.is_empty()).unwrap_or(es[i].name.clone()) }] }
                    None => es.iter().filter(|e| !e.secret).filter_map(|e| if e.role == Role::Text { Some(e.name.clone()) } else if e.role == Role::Field { self.desk.value(e) } else { None }).filter(|t| !t.trim().is_empty()).collect(),
                };
                out.insert("text".into(), json!(t.join("\n").chars().take(20000).collect::<String>()));
            }
            a => return fail("unclear", format!("there is no step {a:?}. There are: click, double_click, right_click, hover, type, answer, key, scroll, drag, open, window, wait, read, show")),
        }
        Ok(out)
    }

    /// The answer that belongs to this question: the nearest one below it, not the "Yes" of another.
    fn below(&self, s: &Value, question: &str, answer: &str) -> Option<(Window, Vec<Element>, usize)> {
        let w = self.window(text(s, "in").as_deref()).ok()?;
        let es = self.elements(&w);
        let Found::One(q) = find(question, &es, &[Role::Text]) else { return None };
        let (q, a) = (es[q].rect, plain(answer));
        let i = (0..es.len()).filter(|&i| matches!(es[i].role, Role::Radio | Role::Check) && plain(&es[i].name) == a && es[i].rect.y + es[i].rect.h > q.y).min_by_key(|&i| es[i].rect.y - q.y)?;
        Some((w, es, i))
    }

    /// One line of a form, whatever it is made of.
    fn fill(&mut self, s: &Value, label: &str, want: &Value) -> Result<(), Fail> {
        if let Value::Array(many) = want {
            for one in many {
                let t = one.as_str().map(String::from).unwrap_or(one.to_string());
                self.fill(s, &t, &json!(true))?;
            }
            return Ok(());
        }
        // the label may be a question, with its answers as round buttons below it
        let now = |v: f64| with(s, "within", json!(v));
        let quick = self.exact(&now(0.), label, FILL).or_else(|e| match want {
            Value::String(t) => self.below(s, label, t).ok_or(e),
            _ => Err(e),
        });
        let (w, es, i) = quick.or_else(|_| self.seek(&now(1.5), label, FILL))?;
        let e = es[i].clone();
        self.put(&w, &e, label, want)
    }

    /// For the model, which already knows which thing it means. Null presses it; anything else is its answer.
    pub fn give(&mut self, w: &Window, e: &Element, want: &Value) -> Result<(), (&'static str, String)> {
        let r = if self.halt.load(Ordering::Relaxed) {
            fail("stopped", "the person stopped it")
        } else if self.yield_to_mouse && self.keys.taken() {
            fail("stopped", "the person took the mouse. Ask before you go on")
        } else if want.is_null() {
            self.press(w, e)
        } else {
            self.put(w, e, &e.name, want)
        };
        r.map_err(|f| (f.problem, f.why))
    }

    /// For a screen that asks again at once: what was just read is not read a second time, and nothing is waited for.
    /// The rules are the same as everywhere.
    pub fn quick(&mut self, w: &Window, e: &Element, es: &[Element], how: Quick) -> Result<(), (&'static str, String)> {
        let r = if self.halt.load(Ordering::Relaxed) {
            fail("stopped", "the person stopped it")
        } else if self.yield_to_mouse && self.keys.taken() {
            fail("stopped", "the person took the mouse. Ask before you go on")
        } else {
            self.quickly(w, e, es, how)
        };
        r.map_err(|f| (f.problem, f.why))
    }

    /// Where a thing that moves stands at this moment. Browsers tell the place of a thing only now and then (Chrome twice a
    /// second), but then it is fresh: so the news is waited for. A place where another thing lies over it is passed over.
    fn catch(&self, e: &Element, es: &[Element]) -> Option<(i32, i32)> {
        let mut r = self.desk.rect(e)?;
        for _ in 0..3 {
            let (t, old) = (Instant::now(), r);
            while r == old {
                if t.elapsed().as_millis() > 700 || self.halt.load(Ordering::Relaxed) {
                    return None;
                }
                sleep(Duration::from_millis(1));
                r = self.desk.rect(e)?;
            }
            let over: Vec<crate::Rect> = es.iter().filter(|o| o.role.acts() && o.name != e.name).filter_map(|o| self.desk.rect(o)).filter(|o| !(o.x <= r.x && o.y <= r.y && o.x + o.w >= r.x + r.w && o.y + o.h >= r.y + r.h)).collect();
            let (m, a, b) = (r.middle(), r.w / 4, r.h / 4);
            if let Some(p) = [(0, 0), (a, 0), (-a, 0), (0, b), (0, -b)].iter().map(|d| (m.0 + d.0, m.1 + d.1)).find(|p| !over.iter().any(|o| o.holds(*p))) {
                return Some(p);
            }
        }
        None
    }

    /// Do these things move about, each in its own way? What is only scrolled moves all the same way.
    pub fn drift(&self, old: &[Element]) -> bool {
        let by: Vec<(i32, i32)> = old.iter().filter(|e| e.role.acts()).take(12).filter_map(|e| self.desk.rect(e).map(|r| (r.x - e.rect.x, r.y - e.rect.y))).collect();
        by.iter().any(|d| (d.0 - by[0].0).abs() + (d.1 - by[0].1).abs() > 3)
    }

    fn quickly(&mut self, w: &Window, e: &Element, es: &[Element], how: Quick) -> Result<(), Fail> {
        match how {
            Quick::Write(..) | Quick::To(_) => self.may(gate::write(Some(e), &e.name, w), &format!("fill {:?} · {}", e.name, w.title))?,
            Quick::Onto(t) => self.may(gate::click(Some(t), &t.name, w, es).max_drag(&e.name), &format!("drag {:?} to {:?} · {}", e.name, t.name, w.title))?,
            _ => self.may(gate::click(Some(e), &e.name, w, es), &format!("click {:?} · {}", e.name, w.title))?,
        }
        self.front(w)?;
        let mut p = self.place(w, e, &e.name)?;
        if matches!(how, Quick::Click | Quick::Double | Quick::Right) {
            self.adrift |= p != e.rect.middle() && self.drift(es);
            if self.adrift {
                p = self.catch(e, es).unwrap_or(p)
            }
        }
        self.not_ours(p)?;
        let mut at = p;
        match how {
            Quick::Click => self.keys.tap(p, Button::Left, 1, 2)?,
            Quick::Double => self.keys.tap(p, Button::Left, 2, 2)?,
            Quick::Right => self.keys.tap(p, Button::Right, 1, 2)?,
            Quick::Hold => self.keys.tap(p, Button::Left, 1, 600)?, // the longest that a program asks for is half a second
            Quick::Write(t, enter) => {
                if !e.focused {
                    self.keys.tap(p, Button::Left, 1, 2)?;
                }
                self.keys.text(t)?;
                if enter {
                    self.keys.press("Enter")?;
                }
                return Ok(());
            }
            Quick::Onto(t) => {
                at = self.place(w, t, &t.name)?;
                self.not_ours(at)?;
                self.keys.pull(p, at)?;
            }
            Quick::To(n) => self.slide(e, n)?,
        }
        (self.seen)(at.0, at.1);
        Ok(())
    }

    /// The handle of a slider is taken and pulled to where the value must be. Is it not quite there, what the pull has done tells
    /// where the values really lie.
    fn slide(&mut self, e: &Element, want: f64) -> Result<(), Fail> {
        let Some([mut now, least, most]) = self.desk.span(e).filter(|s| s[2] > s[1]) else { return fail("failed", format!("{:?} does not tell its least and its most", e.name)) };
        if want < least || want > most {
            return fail("unclear", format!("{:?} goes from {least} to {most}, not to {want}", e.name));
        }
        let r = self.desk.rect(e).unwrap_or(e.rect);
        let (m, up) = (r.middle(), r.h > r.w); // one that stands upright has its most at the top
        let edge = 8f64; // half a handle, about the same everywhere
        let long = if up { r.h } else { r.w } as f64 - 2. * edge;
        let put = |v: f64| edge + (v - least) / (most - least) * long;
        let spot = |d: f64| if up { (m.0, r.y + r.h - d.round() as i32) } else { (r.x + d.round() as i32, m.1) };
        let (mut from, mut to) = (put(now), put(want));
        let there = |v: f64| (v - want).abs() < (most - least) / 1000.;
        for _ in 0..3 {
            if there(now) {
                return Ok(());
            }
            self.keys.pull(spot(from), spot(to))?;
            now = self.rested(e, now, want)?;
            (from, to) = (put(now), (to + put(want) - put(now)).clamp(0., long + 2. * edge));
        }
        // a short slider with many values: the last bit by the keys, whose step the first one shows
        let mut keys = 1;
        for _ in 0..6 {
            if there(now) {
                return Ok(());
            }
            self.keys.press("shift+tab")?;
            self.keys.press(&vec![if now < want { "right" } else { "left" }; keys].join(" "))?;
            let before = now;
            now = self.rested(e, now, want)?;
            let step = (now - before).abs() / keys as f64;
            if step > 0. {
                keys = (((now - want).abs() / step).round() as usize).clamp(1, 60);
            }
        }
        if there(now) { Ok(()) } else { fail("failed", format!("{:?} stands at {now}, not at {want}", e.name)) }
    }

    /// What a slider says once it has come to rest. Programs tell it late, and on the way they tell what it was in between.
    fn rested(&mut self, e: &Element, before: f64, want: f64) -> Result<f64, Fail> {
        let (t, mut now, mut same, mut woken) = (Instant::now(), before, 0, false);
        while t.elapsed().as_millis() < 400 {
            sleep(Duration::from_millis(5));
            let last = std::mem::replace(&mut now, self.desk.span(e).map_or(want, |s| s[0])); // gone with its screen: it was accepted
            same = if now == last { same + 1 } else { 0 };
            if now == want && same > 0 || woken && now != before && same > 11 {
                break;
            }
            // Chrome goes on telling a value from halfway for as long as the slider is the thing in use: on to the next one
            if !woken && t.elapsed().as_millis() > 60 {
                self.keys.press("tab")?;
                (woken, same) = (true, 0);
            }
        }
        Ok(now)
    }

    fn press(&mut self, w: &Window, e: &Element) -> Result<(), Fail> {
        let es = self.elements(w);
        self.may(gate::click(Some(e), &e.name, w, &es), &format!("click {:?} · {}", e.name, w.title))?;
        self.front(w)?;
        let p = self.place(w, e, &e.name)?;
        self.click_at(p, Button::Left, 1)
    }

    fn put(&mut self, w: &Window, e: &Element, label: &str, want: &Value) -> Result<(), Fail> {
        self.may(gate::write(Some(e), label, w), &format!("fill {:?} · {}", e.name, w.title))?;
        self.front(w)?;
        match e.role {
            Role::Check | Role::Radio => {
                let yes = match want {
                    Value::Bool(b) => *b,
                    Value::String(t) => !matches!(plain(t).as_str(), "no" | "off" | "false" | "لا") || plain(t) == plain(&e.name),
                    _ => true,
                };
                if e.on != Some(yes) {
                    let p = self.place(w, e, label)?;
                    self.click_at(p, Button::Left, 1)?;
                    sleep(Duration::from_millis(60));
                }
            }
            Role::List => {
                let mut t = want.as_str().map(String::from).unwrap_or(want.to_string());
                if plain(&e.value) == plain(&t) {
                    return Ok(());
                }
                let c: Vec<String> = self.desk.choices(e).into_iter().filter(|c| !plain(c).is_empty()).collect();
                if !c.is_empty() && !c.iter().any(|x| plain(x) == plain(&t)) {
                    // "Riyadh" for "Riyadh (RUH)", when only one entry has it
                    let has: Vec<&String> = c.iter().filter(|x| format!(" {} ", plain(x)).contains(&format!(" {} ", plain(&t)))).collect();
                    let one = if let [x] = has[..] { Some(x.clone()) } else { (self.meant)(&format!("List: {label}"), &format!("The list {label:?} is to be set to {t:?}. Which entry is that?"), &c).map(|(i, _)| c[i].clone()) };
                    let Some(x) = one else { return Err(Fail { problem: "not_found", why: format!("the list {label:?} has no entry {t:?}"), maybe: c.into_iter().take(40).collect() }) };
                    self.took.borrow_mut().push(format!("{t} -> {x}"));
                    t = x;
                }
                if self.desk.choose(e, &t) {
                    return Ok(());
                }
                let p = self.place(w, e, label)?;
                self.click_at(p, Button::Left, 1)?;
                sleep(Duration::from_millis(180));
                // the opened list may be a window of its own
                let pick = self.desk.windows()?.iter().filter(|x| x.pid == w.pid).find_map(|x| { let es = self.elements(x); match find(&t, &es, &[Role::Item, Role::Menu]) { Found::One(i) if !es[i].rect.empty() => Some(es[i].rect.middle()), _ => None } });
                match pick {
                    Some(p) => self.click_at(p, Button::Left, 1)?,
                    None => { self.keys.text(&t)?; self.keys.press("enter")? }
                }
                // never say that it is done when it is not
                let mut v = String::new();
                for _ in 0..8 {
                    sleep(Duration::from_millis(60));
                    let es = self.elements(w);
                    // gone with its window, or without a name to know it by: then there is nothing to compare
                    let Some(x) = es.iter().filter(|x| x.role == Role::List && x.name == e.name).min_by_key(|x| (x.rect.x - e.rect.x).abs() + (x.rect.y - e.rect.y).abs()) else { return Ok(()) };
                    v = if x.value.is_empty() { x.name.clone() } else { x.value.clone() };
                    if plain(&v).contains(&plain(&t)) {
                        return Ok(());
                    }
                }
                return Err(Fail { problem: "failed", why: format!("the list {label:?} still says {v:?}, not {t:?}"), maybe: c.into_iter().take(40).collect() });
            }
            Role::Slider => {
                let t = text(&json!({"v": want}), "v").unwrap_or_default();
                let Ok(n) = t.trim().trim_end_matches('%').trim().parse() else { return fail("unclear", format!("the slider {label:?} needs a number")) };
                self.place(w, e, label)?;
                self.slide(e, n)?;
            }
            _ => {
                let t = want.as_str().map(String::from).unwrap_or(want.to_string());
                let p = self.place(w, e, label)?;
                self.click_at(p, Button::Left, 1)?;
                sleep(Duration::from_millis(30));
                self.keys.press("mod+a")?;
                self.keys.text(&t)?;
                // a field that counts takes its number only when it is left
                let number = |t: &str| !t.trim().is_empty() && t.trim().parse::<f64>().is_ok();
                if number(&e.value) && number(&t) && !e.in_sheet() {
                    self.keys.press("tab")?;
                }
            }
        }
        Ok(())
    }

    /// The screen as soon as it has come to rest. Whoever has to guess how long to wait waits too long.
    fn settled(&self) -> String {
        self.rest(3000)
    }

    /// Does it take long to read all names of this window?
    fn slow(&self, w: &Window) -> bool {
        let (id, ms) = self.cost.get();
        id == w.id && ms > 150
    }

    /// The picture of the window in front as soon as it stays the same for `still` milliseconds; nothing if it does not.
    /// To take one needs a hundredth of a second, to read all names of a large program half a second.
    fn still(&self, still: u128, most: u128) -> Option<image::RgbImage> {
        let t = Instant::now();
        let one = || {
            let w = self.window(None).ok()?;
            let p = self.desk.shot().ok()?;
            let r = w.rect.and(&crate::Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
            (!r.empty()).then(|| image::DynamicImage::from(image::imageops::crop_imm(&p, r.x as u32, r.y as u32, r.w as u32, r.h as u32).to_image()).into_rgb8())
        };
        let (mut last, mut since) = (one()?, Instant::now());
        while t.elapsed().as_millis() < most && !self.halt.load(Ordering::Relaxed) {
            if since.elapsed().as_millis() >= still {
                return Some(last);
            }
            sleep(Duration::from_millis(20));
            let now = one()?;
            if now != last {
                (last, since) = (now, Instant::now());
            }
        }
        None
    }

    /// Waits until a program that has just shown its window has read its file and built itself up: large ones show the window long
    /// before that, and grow once more afterwards. While it loads it keeps the processor busy, so it is ready when it has rested
    /// for a moment and its picture has not changed either.
    fn ready(&self, pid: u32, file: bool, end: Instant) {
        let end = end.min(Instant::now() + Duration::from_secs(12));
        let Some(mut spent) = self.desk.spent(pid) else { self.still(400, 5000); return };
        // small programs are there with their window
        let mut since = Instant::now();
        let mut last = None;
        while Instant::now() < end && !self.halt.load(Ordering::Relaxed) {
            sleep(Duration::from_millis(40));
            let now = self.desk.spent(pid).unwrap_or(spent);
            let calm = if now < 1000 && !file { 80 } else { 320 };
            // a caret that blinks or a small picture that moves costs little; loading takes all there is
            if now > spent + 10 + since.elapsed().as_millis() as u64 / 8 {
                (spent, since, last) = (now, Instant::now(), None);
            } else if since.elapsed().as_millis() >= calm / 2 && last.is_none() {
                last = Some(self.window(None).map(|w| (w.id, w.rect)).ok());
            } else if since.elapsed().as_millis() >= calm {
                if last == Some(self.window(None).map(|w| (w.id, w.rect)).ok()) && self.still(60, 400).is_some() {
                    return;
                }
                (since, last) = (Instant::now(), None);
            }
        }
    }

    fn rest(&self, most: u128) -> String {
        let t = Instant::now();
        // a large program is watched by its picture and read once
        if self.window(None).is_ok_and(|w| self.slow(&w)) && self.still(200, most.min(1500)).is_some() {
            return self.look(3500);
        }
        let first = self.look(3500);
        let (mut last, mut same) = (first.clone(), 0);
        loop {
            sleep(Duration::from_millis(80));
            let now = self.look(3500);
            same = if now == last { same + 1 } else { 0 };
            last = now;
            let ms = t.elapsed().as_millis();
            // nothing has changed yet: it may still be on its way. After a change a short rest is enough
            if ms > most || self.halt.load(Ordering::Relaxed) || same >= 2 && (last != first || ms > 600) {
                return last;
            }
        }
    }

    /// Before a new order from an AI: an older wish to stop is over.
    pub fn begin(&mut self) {
        self.halt.store(false, Ordering::Relaxed);
        self.keys.left = None;
    }

    /// All steps, up to the first that fails. The person's wish to stop is looked for before every one of them.
    pub fn run(&mut self, steps: &[Value]) -> Value {
        let t = Instant::now();
        let (mut done, mut told) = (0usize, vec![]);
        let mut r = Map::new();
        for (i, s) in steps.iter().enumerate() {
            let t1 = Instant::now();
            self.took.borrow_mut().clear();
            self.bare &= matches!(s["do"].as_str(), Some("draw" | "fill" | "key" | "click"));
            // the screen that the first step speaks of has been read already: nothing is on its way
            let quick = i == 0 && s.get("within").is_none() && !matches!(s["do"].as_str(), Some("open" | "wait"));
            let s = &if quick { with(&with(s, "within", json!(1.2)), "quick", json!(true)) } else { s.clone() };
            let res = if self.halt.load(Ordering::Relaxed) {
                fail("stopped", "the person stopped it")
            } else if self.yield_to_mouse && self.keys.taken() {
                fail("stopped", "the person took the mouse. Ask before you go on")
            } else {
                self.step(s)
            };
            let took = t1.elapsed().as_millis() as u64;
            match res {
                Ok(mut o) => { done += 1; if !self.took.borrow().is_empty() { o.insert("took".into(), json!(self.took.borrow().clone())); } o.insert("ok".into(), json!(true)); o.insert("ms".into(), json!(took)); told.push(Value::Object(o)) }
                Err(f) => {
                    let mut o = json!({"ok": false, "ms": took, "problem": f.problem, "why": f.why});
                    if !f.maybe.is_empty() {
                        o["maybe"] = json!(f.maybe)
                    }
                    told.push(o);
                    r.insert("stopped_at".into(), json!(i));
                    break;
                }
            }
        }
        let moved = steps.get(done.saturating_sub(1)).is_some_and(|s| done > 0 && !matches!(s["do"].as_str(), Some("wait" | "read" | "show" | "hover")));
        // after a failure the screen is always told
        let screen = if self.onward && done == steps.len() { String::new() } else if moved { self.settled() } else { self.look(3500) };
        r.insert("done".into(), json!(format!("{done}/{}", steps.len())));
        r.insert("seconds".into(), json!((t.elapsed().as_millis() as f64 / 10.).round() / 100.));
        r.insert("steps".into(), json!(told));
        r.insert("screen".into(), json!(screen));
        Value::Object(r)
    }
}

/// "~/Documents" is what a person writes; programs do not know it.
fn at_home(f: String) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    match f.strip_prefix('~') {
        Some(r) if !home.is_empty() && (r.is_empty() || r.starts_with(['/', '\\'])) => home + r,
        _ => f,
    }
}

/// The program whose whole name stands in what was asked for, the longest if there are several; and those that come near.
fn program(asked: &str, all: Vec<String>) -> (Option<String>, Vec<String>) {
    const SAY_NOTHING: &[&str] = &["the", "app", "application", "program", "settings", "setting", "preferences", "editor", "برنامج", "تطبيق", "اعدادات"];
    let a = plain(asked);
    let words: Vec<&str> = a.split(' ').filter(|w| w.chars().count() > 2 && !SAY_NOTHING.contains(w)).collect();
    let mut near: Vec<String> = vec![];
    let mut whole: Vec<String> = vec![];
    for n in all {
        let p = plain(&n);
        let its: Vec<&str> = p.split(' ').collect();
        // every word that says something must be in the name, or "Text Editor" would do for "Photo Editor"
        if !words.is_empty() && words.iter().all(|w| its.contains(w)) && its.iter().all(|w| a.split(' ').any(|x| x == *w)) && !whole.contains(&n) {
            whole.push(n.clone())
        }
        if words.iter().any(|w| p.contains(w)) && !near.contains(&n) && near.len() < 8 {
            near.push(n)
        }
    }
    whole.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    (whole.into_iter().next(), near)
}

fn with(s: &Value, k: &str, v: Value) -> Value {
    let mut s = s.clone();
    s[k] = v;
    s
}

impl Kind {
    /// Dropping something on the bin throws it away.
    fn max_drag(self, name: &str) -> Kind {
        let n = plain(name);
        if self == Kind::Act && ["trash", "bin", "recycle bin", "سله المحذوفات", "سله المهملات"].contains(&n.as_str()) { Kind::Delete } else { self }
    }
}

/// {"target":"Append","number":2} is the 2nd Append.
fn nth(target: &str, step: &Value) -> String {
    match step.get("number").and_then(Value::as_u64) {
        Some(n) if n > 0 => format!("{} {target}", match n { 1 => "1st".into(), 2 => "2nd".into(), 3 => "3rd".into(), n => format!("{n}th") }),
        _ => target.into(),
    }
}

/// Does this window belong to the program of this name? "Google Chrome" and "chromium-browser", "notepad" and "Untitled - Notepad".
fn akin(app: &str, w: &Window) -> bool {
    let of = |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(|w| w.chars().take(5).collect::<String>()).collect::<Vec<_>>();
    let (a, name) = (of(app), of(&w.app));
    let title = of(w.title.rsplit([" - ", " — "].iter().find(|s| w.title.contains(**s)).copied().unwrap_or(" - ")).next().unwrap_or(""));
    a.iter().any(|x| name.contains(x) || title.contains(x))
}

/// A table or a formula whose last cell would stay open: it is not in the sheet until Enter, and the next key would go into it.
fn left_open(t: &str) -> bool {
    !t.ends_with(['\n', '\t']) && (t.contains('\t') || t.lines().last().is_some_and(|l| l.starts_with('=')))
}

/// A window that only wishes a good start and holds no question.
fn greets(title: &str) -> bool {
    let t = title.to_lowercase();
    ["tip of the day", "نصيحة اليوم", "تلميح اليوم", "astuce du jour", "tipp des tages", "consejo del día", "günün ipucu"].iter().any(|g| t.starts_with(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_window() {
        let w = |app: &str, title: &str| Window { id: 1, pid: 1, app: app.into(), title: title.into(), rect: crate::Rect { x: 0, y: 0, w: 9, h: 9 }, active: true };
        assert!(akin("Google Chrome", &w("Chromium-browser", "Inbox - Mail - Google Chrome for Testing")));
        assert!(akin("chrome", &w("chrome", "Shop")) && akin("Notepad", &w("Notepad", "a.txt - Notepad")) && akin("LibreOffice Calc", &w("soffice", "a.ods — LibreOffice Calc")));
        assert!(!akin("Krita", &w("Chromium-browser", "Inbox - Mail - Google Chrome for Testing")));
        assert!(!akin("Krita", &w("Chromium-browser", "Krita is great - Blog - Google Chrome")), "only the end of a title names the program");
    }

    #[test]
    fn a_table_is_closed() {
        assert!(left_open("Item\tPrice\nTotal\t=SUM(B2:B6)") && left_open("=1+2") && left_open("a\nb\tc"));
        assert!(!left_open("Item\tPrice\n") && !left_open("hello") && !left_open("two\nlines") && !left_open("a\t") && !left_open(""));
    }

    #[test]
    fn only_a_greeting_is_shut() {
        assert!(greets("Tip of the Day: 1/225") && greets("نصيحة اليوم: 3/225"));
        assert!(!greets("Document Recovery") && !greets("Save the tip of the day?") && !greets(""));
    }

    #[test]
    fn a_number_picks_one_of_several() {
        assert_eq!(nth("Append", &json!({"number": 2})), "2nd Append");
        assert_eq!(nth("Append", &json!({"number": 11})), "11th Append");
        assert_eq!(nth("Append", &json!({})), "Append");
    }

    #[test]
    fn programs_by_what_people_call_them() {
        let all = || ["Keyboard", "File Manager", "File Manager Settings", "Text Editor", "Mouse and Touchpad"].map(String::from).to_vec();
        assert_eq!(program("keyboard settings", all()).0.as_deref(), Some("Keyboard"));
        assert_eq!(program("the File Manager settings", all()).0.as_deref(), Some("File Manager Settings"));
        assert_eq!(program("photo editor", all()).0, None);
        assert_eq!(program("mouse settings", all()), (None, vec!["Mouse and Touchpad".to_string()]));
    }
}
