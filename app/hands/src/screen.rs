//! What is on the screen: windows and the things in them, and how that is told to an AI in few words.

use crate::desk::Node;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn middle(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn holds(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// A row of a long list that is not drawn now: programs give it no true place.
    pub fn nowhere(&self) -> bool {
        self.x < -1_000_000 || self.y < -1_000_000
    }
    pub fn empty(&self) -> bool {
        self.w <= 1 || self.h <= 1
    }
    /// What both have in common.
    pub fn and(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Rect { x, y, w: (self.x + self.w).min(o.x + o.w) - x, h: (self.y + self.h).min(o.y + o.h) - y }
    }
    /// Above or below the part that can be seen, so that scrolling up or down brings it there.
    pub fn off(&self, seen: &Rect) -> bool {
        self.x < seen.x + seen.w && self.x + self.w > seen.x && (self.y >= seen.y + seen.h || self.y + self.h <= seen.y)
    }
}

#[derive(Clone, Debug)]
pub struct Window {
    pub id: u64,
    pub pid: u32,
    pub title: String,
    pub app: String,
    pub rect: Rect,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Button,
    Link,
    Field,
    Check,
    Radio,
    List,
    Item,
    Tab,
    Menu,
    Slider,
    Cell,
    Image,
    Text,
    Other,
}

impl Role {
    /// Things that a click does something to.
    pub fn acts(self) -> bool {
        !matches!(self, Role::Text | Role::Image | Role::Other)
    }
}

#[derive(Clone, Debug)]
pub struct Element {
    pub role: Role,
    pub name: String,
    pub value: String,
    pub rect: Rect,
    /// Ticked or not, for what can be ticked.
    pub on: Option<bool>,
    pub selected: bool,
    pub focused: bool,
    pub enabled: bool,
    pub secret: bool,
    /// Of a thing in a page of the web: where in the window the page shows. The page itself may be much longer.
    pub page: Option<Rect>,
    pub node: Node,
}

pub fn in_sheet(name: &str) -> bool {
    let n = name.trim_start_matches(|c: char| c.is_ascii_uppercase());
    (1..=3).contains(&(name.len() - n.len())) && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
}

fn cut(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { s.chars().take(n).collect::<String>() + "…" }
}

impl Element {
    /// In the page, but scrolled out of view.
    pub fn away(&self) -> bool {
        self.page.is_some_and(|p| !p.holds(self.rect.middle()))
    }

    /// A letter typed while this has the keyboard is no text: a space presses it.
    pub fn pressed_by_space(&self) -> bool {
        matches!(self.role, Role::Button | Role::Check | Role::Radio)
    }

    /// A cell of a spreadsheet: it is called by its place, "B7".
    pub fn in_sheet(&self) -> bool {
        self.role == Role::Cell && in_sheet(&self.name)
    }

    pub fn text(&self) -> String {
        let n = cut(&self.name, if self.role == Role::Text { 300 } else { 80 });
        let mut t = match self.role {
            Role::Button => format!("[{n}]"),
            Role::Link => format!("<{n}>"),
            Role::Field => {
                let v = if self.secret { "***".into() } else { cut(&self.value, 200) };
                format!("{}={v:?}", if n.is_empty() { "unnamed field" } else { &n })
            }
            Role::Check => format!("☐ {n}"),
            Role::Radio => format!("○ {n}"),
            Role::List => format!("{n} (list: {})", cut(&self.value, 60)),
            Role::Item => format!("- {n}"),
            Role::Tab => format!("|{n}|"),
            Role::Menu => format!("≡ {n}"),
            Role::Slider => format!("{n} (slider: {})", cut(&self.value, 20)),
            Role::Cell if !self.value.is_empty() && self.value != self.name => format!("{n}={:?}", cut(&self.value, 60)),
            _ => n,
        };
        match self.on {
            Some(true) => t += "(on)",
            Some(false) if self.role == Role::Check => t += "(off)",
            _ => {}
        }
        if self.selected && self.role != Role::Text {
            t += "(selected)"
        }
        if self.focused {
            t += "*focused*"
        }
        if !self.enabled {
            t += "(disabled)"
        }
        t
    }
}

/// Fields and boxes that have no name of their own get the words beside or above them.
pub fn name_the_nameless(es: &mut [Element]) {
    let words: Vec<(String, Rect)> = es.iter().filter(|e| e.role == Role::Text && !e.name.trim().is_empty() && e.name.chars().count() < 80).map(|e| (e.name.clone(), e.rect)).collect();
    for e in es.iter_mut() {
        if !e.name.trim().is_empty() || !matches!(e.role, Role::Field | Role::Check | Role::Radio | Role::List | Role::Slider) {
            continue;
        }
        let r = e.rect;
        let far = |t: &Rect| -> Option<i32> {
            let row = t.y < r.y + r.h && t.y + t.h > r.y;
            let col = t.x < r.x + r.w && t.x + t.w > r.x;
            let small = matches!(e.role, Role::Check | Role::Radio);
            if row && t.x + t.w <= r.x + 4 {
                Some(r.x - t.x - t.w + if small { 60 } else { 0 })
            } else if row && t.x >= r.x + r.w - 4 {
                Some(t.x - r.x - r.w + if small { 0 } else { 60 })
            } else if col && t.y + t.h <= r.y + 4 {
                Some((r.y - t.y - t.h) * 2)
            } else {
                None
            }
        };
        if let Some((_, t)) = words.iter().filter_map(|(t, q)| far(q).filter(|d| *d < 220).map(|d| (d, t))).min_by_key(|p| p.0) {
            e.name = t.trim().trim_end_matches([':', '*', '：']).trim().to_string();
        }
    }
}

/// The screen in words, line by line as it stands there. `room`: how many letters at most.
pub fn told(windows: &[Window], front: Option<(&Window, &[Element])>, room: usize) -> String {
    let mut out = format!("system: {}\n", if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" });
    for w in windows {
        let here = front.is_some_and(|(f, _)| f.id == w.id);
        out += &format!("[window] {}{}{}\n", cut(&w.title, 90), if w.app.is_empty() || w.title.contains(&w.app) { String::new() } else { format!(" · {}", w.app) }, if w.active { "  (active)" } else { "" });
        if !here {
            continue;
        }
        let es = front.unwrap().1;
        let bare = |e: &Element| e.in_sheet() && e.value.is_empty() && !e.focused;
        let mut v: Vec<&Element> = es.iter().filter(|e| (!e.name.trim().is_empty() || matches!(e.role, Role::Field | Role::List)) && !bare(e)).collect();
        let hidden: Vec<String> = v.iter().filter(|e| e.rect.nowhere()).take(40).map(|e| cut(&e.name, 60)).collect();
        v.retain(|e| !e.rect.nowhere());
        let (above, below): (Vec<&Element>, Vec<&Element>) = v.iter().filter(|e| e.away()).partition(|e| e.rect.y < e.page.unwrap().y);
        v.retain(|e| !e.away());
        v.sort_by_key(|e| (e.rect.middle().1, e.rect.x));
        let mut rows: Vec<Vec<&Element>> = vec![];
        for e in v {
            let y = e.rect.middle().1;
            match rows.last_mut() {
                Some(r) if (r[0].rect.middle().1 - y).abs() < 9 => r.push(e),
                _ => rows.push(vec![e]),
            }
        }
        let start = out.len();
        for mut r in rows {
            r.sort_by_key(|e| e.rect.x);
            let mut said: Vec<String> = vec![];
            for e in &r {
                // a button's own label is often a thing of its own that says the same
                if e.role == Role::Text && r.iter().any(|o| o.role != Role::Text && o.name.trim() == e.name.trim()) {
                    continue;
                }
                let t = e.text();
                if said.last() != Some(&t) {
                    said.push(t)
                }
            }
            if !said.is_empty() {
                out += &format!("  {}\n", said.join("  "));
            }
            if out.len() - start > room {
                out += "  … (more below: scroll, or name what you look for)\n";
                break;
            }
        }
        for (mut part, words) in [(below, "further down"), (above, "further up")] {
            // the nearest first, what can be used before mere words
            part.sort_by_key(|e| (!e.role.acts(), (e.rect.y - e.page.unwrap().y).abs(), e.rect.x));
            let mut said: Vec<String> = vec![];
            for e in part {
                let t = e.text();
                if said.iter().map(|s| s.chars().count() + 2).sum::<usize>() > 1200 {
                    said.push("…".into());
                    break;
                }
                if !said.contains(&t) && !said.contains(&format!("[{t}]")) {
                    said.push(t)
                }
            }
            if !said.is_empty() {
                out += &format!("  {words} in the page (use it by its name, no scrolling needed): {}\n", said.join("  "));
            }
        }
        if !hidden.is_empty() {
            out += &format!("  further in the list, not in view (name one and it is brought into view): {}\n", hidden.join("; "))
        }
        if es.iter().any(bare) {
            out += "  (empty cells are not listed; every cell has its name, like \"B7\")\n"
        }
        if es.is_empty() {
            out += "  (this program names nothing: ask for a picture and use \"at\":[x,y])\n";
        }
    }
    if windows.is_empty() {
        out += "no window is open\n"
    }
    out
}
