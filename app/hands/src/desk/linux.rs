//! Linux: names from the accessibility bus (AT-SPI), windows from X11.

use crate::screen::{Element, Rect, Role, Window};
use std::collections::{HashMap, HashSet};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, ImageFormat, MapState, StackMode};
use x11rb::rust_connection::RustConnection;
use zbus::names::BusName;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, block_on};

/// Bus name and path of one thing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Node(pub String, pub String);

type Ref = (String, OwnedObjectPath);

pub struct Desk {
    x: RustConnection,
    root: u32,
    atoms: HashMap<&'static str, u32>,
    bus: Option<Connection>,
    /// process of each program on the bus
    pids: Mutex<HashMap<String, u32>>,
    front: Mutex<Option<Node>>,
    /// the page in a browser window, by the window it was seen in
    page: Mutex<Option<(u64, Node)>>,
    /// programs that have been asked to tell their parts
    woken: Mutex<HashSet<String>>,
}

const A11Y: &str = "org.a11y.atspi.Accessible";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const MOST: usize = 4000;

fn s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(c: &Connection, n: &Node, face: &str, method: &str, body: &B) -> Option<zbus::Message> {
    let ask = c.call_method(Some(BusName::try_from(n.0.as_str()).ok()?), ObjectPath::try_from(n.1.as_str()).ok()?, Some(face), method, body);
    // a program that hangs must not hold up the hands
    let late = async {
        async_io::Timer::after(std::time::Duration::from_millis(900)).await;
        None
    };
    either(async { ask.await.ok() }, late).await
}

/// Whichever is ready first.
async fn either<T>(a: impl Future<Output = Option<T>>, b: impl Future<Output = Option<T>>) -> Option<T> {
    let (mut a, mut b) = (std::pin::pin!(a), std::pin::pin!(b));
    std::future::poll_fn(move |cx| match a.as_mut().poll(cx) {
        std::task::Poll::Ready(v) => std::task::Poll::Ready(v),
        _ => b.as_mut().poll(cx),
    })
    .await
}

async fn property(c: &Connection, n: &Node, face: &str, name: &str) -> Option<OwnedValue> {
    call(c, n, "org.freedesktop.DBus.Properties", "Get", &(face, name)).await?.body().deserialize::<OwnedValue>().ok()
}

/// The numbers of atspi-constants.h.
fn role(n: u32) -> Role {
    match n {
        43 | 62 | 129 => Role::Button,                       // push button, toggle button, button with a menu
        88 => Role::Link,
        79 | 61 | 40 | 52 | 12 | 76 | 60 => Role::Field,     // entry, text, password, spin button, date, autocomplete, terminal
        7 => Role::Check,
        44 => Role::Radio,
        11 => Role::List,                                    // combo box
        32 | 91 | 13 | 26 => Role::Item,                     // entry of a list or tree, icon on the desktop or in a folder
        37 => Role::Tab,
        33 | 35 | 8 | 45 => Role::Menu,                      // menu and its entries, also those with a tick
        51 => Role::Slider,
        56 | 57 | 10 => Role::Cell,
        27 => Role::Image,
        29 | 83 | 73 | 116 | 81 => Role::Text,               // label, heading, paragraph, static, caption
        _ => Role::Other,
    }
}

/// An entry of an open list hangs below or above its list. Chrome tells it one width too far to the left when the page is written
/// from right to left.
fn under(entry: Rect, list: Rect) -> Rect {
    let beside = entry.x + entry.w <= list.x || entry.x >= list.x + list.w;
    if beside && !entry.empty() && !list.empty() { Rect { x: list.x, w: list.w, ..entry } } else { entry }
}

struct Told {
    node: Node,
    role: u32,
    state: u64,
    name: String,
    rect: Rect,
    value: String,
    children: Vec<Node>,
}

const ACTIVE: u64 = 1 << 1;
const CHECKED: u64 = 1 << 4;
const DEFUNCT: u64 = 1 << 6;
const EDITABLE: u64 = 1 << 7;
const ENABLED: u64 = 1 << 8;
const FOCUSED: u64 = 1 << 12;
const PRESSED: u64 = 1 << 20;
const SELECTED: u64 = 1 << 23;
const SENSITIVE: u64 = 1 << 24;
const SHOWING: u64 = 1 << 25;
const VISIBLE: u64 = 1 << 30;
const CHECKABLE: u64 = 1 << 41;

async fn state(c: &Connection, n: &Node) -> Option<u64> {
    let v: Vec<u32> = call(c, n, A11Y, "GetState", &()).await?.body().deserialize().ok()?;
    Some(v.first().copied().unwrap_or(0) as u64 | (v.get(1).copied().unwrap_or(0) as u64) << 32)
}

/// GTK 4 does not know where on the screen its windows are and says 0,0 for everything. In the window it does know. So here is, for each
/// such program on the bus, where the window begins that is being read.
static BEGINS: Mutex<Vec<(String, i32, i32)>> = Mutex::new(vec![]);

async fn rect(c: &Connection, n: &Node) -> Option<Rect> {
    let begins = BEGINS.lock().unwrap().iter().find(|b| b.0 == n.0).map(|b| (b.1, b.2));
    let (x, y, w, h): (i32, i32, i32, i32) = call(c, n, "org.a11y.atspi.Component", "GetExtents", &(begins.is_some() as u32)).await?.body().deserialize::<((i32, i32, i32, i32),)>().ok()?.0;
    let (a, b) = begins.unwrap_or_default();
    Some(Rect { x: x + a, y: y + b, w, h })
}

/// Is this program made with GTK 4?
async fn gtk4(c: &Connection, n: &Node) -> bool {
    let root = &Node(n.0.clone(), ROOT.into());
    let of = |what: &'static str| async move { String::try_from(property(c, root, "org.a11y.atspi.Application", what).await?).ok() };
    of("ToolkitName").await.is_some_and(|t| t.eq_ignore_ascii_case("gtk")) && of("ToolkitVersion").await.or(of("Version").await).is_some_and(|v| v.starts_with("4."))
}

async fn content(c: &Connection, n: &Node) -> Option<String> {
    const TEXT: &str = "org.a11y.atspi.Text";
    let get = |to: i32| async move { call(c, n, TEXT, "GetText", &(0i32, to)).await?.body().deserialize::<String>().ok() };
    let mut t = get(20000).await.unwrap_or_default();
    if t.is_empty() {
        // LibreOffice gives nothing at all if more is asked for than there is
        let long = property(c, n, TEXT, "CharacterCount").await.and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
        if long > 0 {
            t = get(long.min(20000)).await?;
        }
    }
    Some(t.replace('\u{fffc}', ""))
}

/// What a thing is made of. A sheet of LibreOffice has a thousand million cells, and to ask it for all of them stops the program
/// for minutes: so first how many, and of a sheet only those that can be seen.
async fn parts(c: &Connection, n: &Node) -> Vec<Node> {
    let many = property(c, n, A11Y, "ChildCount").await.and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
    if many <= 0 {
        return vec![];
    }
    if many <= 4000 {
        let all: Option<Vec<Ref>> = async { call(c, n, A11Y, "GetChildren", &()).await?.body().deserialize().ok() }.await;
        return all.unwrap_or_default().into_iter().map(|r| Node(r.0, r.1.to_string())).collect();
    }
    const TABLE: &str = "org.a11y.atspi.Table";
    let place = |x: i32, y: i32| async move {
        let at: Ref = call(c, n, "org.a11y.atspi.Component", "GetAccessibleAtPoint", &(x, y, 0u32)).await?.body().deserialize::<(Ref,)>().ok()?.0;
        let i: i32 = call(c, &Node(at.0, at.1.to_string()), A11Y, "GetIndexInParent", &()).await?.body().deserialize().ok()?;
        let of = |what: &'static str| async move { call(c, n, TABLE, what, &i).await?.body().deserialize::<i32>().ok() };
        let (row, col) = pair(of("GetRowAtIndex"), of("GetColumnAtIndex")).await;
        Some((row?, col?))
    };
    let Some(r) = rect(c, n).await else { return vec![] };
    let (a, b) = pair(place(r.x + 4, r.y + 4), place(r.x + r.w - 6, r.y + r.h - 6)).await;
    let Some((top, left)) = a else { return vec![] };
    let (bottom, right) = b.unwrap_or((top + 40, left + 12));
    let cells = (top..=bottom.min(top + 50)).flat_map(|y| (left..=right.min(left + 20)).map(move |x| (y, x)));
    let get = |at: (i32, i32)| async move {
        let r: Ref = call(c, n, TABLE, "GetAccessibleAt", &at).await?.body().deserialize::<(Ref,)>().ok()?.0;
        Some(Node(r.0, r.1.to_string()))
    };
    all(cells.map(get).collect()).await.into_iter().flatten().collect()
}

/// `web`: a part of a page, of which also what is scrolled away is to be told.
async fn tell(c: &Connection, node: Node, web: bool) -> Option<Told> {
    let ((st, role), (name, children)) = pair(
        pair(state(c, &node), async { call(c, &node, A11Y, "GetRole", &()).await?.body().deserialize::<u32>().ok() }),
        pair(async { String::try_from(property(c, &node, A11Y, "Name").await?).ok() }, parts(c, &node)),
    )
    .await;
    let (st, role) = (st?, role?);
    if st & DEFUNCT != 0 {
        return None;
    }
    let seen = st & SHOWING != 0 || web && st & VISIBLE != 0;
    let r = if seen { rect(c, &node).await.unwrap_or_default() } else { Rect::default() };
    let mut value = String::new();
    let kind = self::role(role);
    let name = name.unwrap_or_default();
    if seen && (kind == Role::Field || kind == Role::Cell && crate::screen::in_sheet(&name) || st & EDITABLE != 0 || kind == Role::List && st & EDITABLE != 0) && role != 40 {
        value = content(c, &node).await.unwrap_or_default();
    } else if seen && kind == Role::Slider {
        value = property(c, &node, "org.a11y.atspi.Value", "CurrentValue").await.and_then(|v| f64::try_from(v).ok()).map(|v| v.to_string()).unwrap_or_default();
    }
    if seen && kind == Role::List && value.is_empty() {
        value = chosen(c, &children).await.unwrap_or_default();
    }
    Some(Told { node, role, state: st, name, rect: r, value, children })
}

/// What a closed list stands on: the marked one of its hidden entries.
async fn chosen(c: &Connection, first: &[Node]) -> Option<String> {
    let mut level = first.to_vec();
    for _ in 0..2 {
        let st = all(level.iter().map(|n| state(c, n)).collect()).await;
        if let Some(i) = st.iter().position(|s| s.is_some_and(|s| s & (SELECTED | CHECKED) != 0)) {
            return String::try_from(property(c, &level[i], A11Y, "Name").await?).ok();
        }
        level = all(level.iter().take(4).map(|n| async move { call(c, n, A11Y, "GetChildren", &()).await?.body().deserialize::<Vec<Ref>>().ok() }).collect()).await.into_iter().flatten().flatten().take(300).map(|r| Node(r.0, r.1.to_string())).collect();
    }
    None
}

/// Both at the same time.
async fn pair<A, B>(a: impl Future<Output = A>, b: impl Future<Output = B>) -> (A, B) {
    let (mut a, mut b) = (std::pin::pin!(a), std::pin::pin!(b));
    let (mut x, mut y) = (None, None);
    std::future::poll_fn(move |cx| {
        use std::task::Poll::*;
        if x.is_none() && let Ready(v) = a.as_mut().poll(cx) {
            x = Some(v)
        }
        if y.is_none() && let Ready(v) = b.as_mut().poll(cx) {
            y = Some(v)
        }
        if x.is_some() && y.is_some() { Ready((x.take().unwrap(), y.take().unwrap())) } else { Pending }
    })
    .await
}

/// All at the same time.
async fn all<T>(fs: Vec<impl Future<Output = T>>) -> Vec<T> {
    let mut fs: Vec<_> = fs.into_iter().map(|f| (Box::pin(f), None)).collect();
    std::future::poll_fn(move |cx| {
        let mut wait = false;
        for (f, v) in fs.iter_mut() {
            if v.is_none() {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(r) => *v = Some(r),
                    _ => wait = true,
                }
            }
        }
        if wait { std::task::Poll::Pending } else { std::task::Poll::Ready(fs.iter_mut().map(|p| p.1.take().unwrap()).collect()) }
    })
    .await
}

impl Desk {
    pub fn new() -> Result<Desk, String> {
        if std::env::var_os("DISPLAY").is_none() {
            return Err(if std::env::var_os("WAYLAND_DISPLAY").is_some() { "Wayland lets no program click in another one: log out and choose a session with \"X11\" or \"Xorg\" in its name".into() } else { "there is no screen here (DISPLAY is not set)".into() });
        }
        let (x, n) = x11rb::connect(None).map_err(|e| format!("the screen: {e}"))?;
        let root = x.setup().roots[n].root;
        let mut atoms = HashMap::new();
        for a in ["_NET_CLIENT_LIST_STACKING", "_NET_CLIENT_LIST", "_NET_ACTIVE_WINDOW", "_NET_WM_NAME", "_NET_WM_PID", "UTF8_STRING", "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DOCK", "_NET_WM_WINDOW_TYPE_DESKTOP", "_GTK_FRAME_EXTENTS"] {
            atoms.insert(a, x.intern_atom(false, a.as_bytes()).map_err(s)?.reply().map_err(s)?.atom);
        }
        let bus = block_on(async {
            let c = Connection::session().await.ok()?;
            // tell programs that somebody reads their names; many start only then
            let status = Node("org.a11y.Bus".into(), "/org/a11y/bus".into());
            for p in ["IsEnabled", "ScreenReaderEnabled"] {
                let _ = call(&c, &status, "org.freedesktop.DBus.Properties", "Set", &("org.a11y.Status", p, Value::from(true))).await;
            }
            let at: String = call(&c, &status, "org.a11y.Bus", "GetAddress", &()).await?.body().deserialize().ok()?;
            zbus::connection::Builder::address(at.as_str()).ok()?.build().await.ok()
        });
        Ok(Desk { x, root, atoms, bus, pids: Default::default(), front: Default::default(), page: Default::default(), woken: Default::default() })
    }

    /// Does the system let us? On Linux: is there a bus that names things.
    pub fn trusted(&self) -> bool {
        self.bus.is_some()
    }

    /// Can a window be seen through here? Without a compositor it would be a black box.
    pub fn glass(&self) -> bool {
        let owner = || -> Option<u32> {
            let a = self.x.intern_atom(false, b"_NET_WM_CM_S0").ok()?.reply().ok()?.atom;
            Some(self.x.get_selection_owner(a).ok()?.reply().ok()?.owner)
        };
        owner().is_some_and(|o| o != 0)
    }

    fn prop32(&self, w: u32, a: u32) -> Vec<u32> {
        self.x.get_property(false, w, a, AtomEnum::ANY, 0, 4096).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
    }

    fn prop_text(&self, w: u32, a: u32) -> String {
        self.x.get_property(false, w, a, AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default()
    }

    fn place_of(&self, w: u32) -> Option<Rect> {
        let g = self.x.get_geometry(w).ok()?.reply().ok()?;
        let t = self.x.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        Some(Rect { x: t.dst_x as i32, y: t.dst_y as i32, w: g.width as i32, h: g.height as i32 })
    }

    /// Front first.
    /// How long this program has kept the processor busy so far, in ms. While it grows, the program is still at work.
    pub fn spent(&self, pid: u32) -> Option<u64> {
        let t = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // the name in brackets may hold spaces; behind it the times are the 12th and the 13th, in hundredths of a second
        let v: Vec<u64> = t.rsplit(')').next()?.split_whitespace().skip(11).take(2).filter_map(|x| x.parse().ok()).collect();
        (v.len() == 2).then(|| (v[0] + v[1]) * 10)
    }

    pub fn windows(&self) -> Result<Vec<Window>, String> {
        let mut ids = self.prop32(self.root, self.atoms["_NET_CLIENT_LIST_STACKING"]);
        if ids.is_empty() {
            ids = self.prop32(self.root, self.atoms["_NET_CLIENT_LIST"])
        }
        if ids.is_empty() {
            // no window manager: whatever is shown and has a name
            ids = self.x.query_tree(self.root).map_err(s)?.reply().map_err(s)?.children
        }
        let active = self.prop32(self.root, self.atoms["_NET_ACTIVE_WINDOW"]).first().copied().unwrap_or(0);
        let me = std::process::id();
        let mut out = vec![];
        for id in ids.into_iter().rev() {
            let shown = self.x.get_window_attributes(id).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
            let kind = self.prop32(id, self.atoms["_NET_WM_WINDOW_TYPE"]);
            if !shown && id != active || kind.contains(&self.atoms["_NET_WM_WINDOW_TYPE_DOCK"]) || kind.contains(&self.atoms["_NET_WM_WINDOW_TYPE_DESKTOP"]) {
                continue;
            }
            let mut title = self.prop_text(id, self.atoms["_NET_WM_NAME"]);
            if title.is_empty() {
                title = self.prop_text(id, AtomEnum::WM_NAME.into())
            }
            let class = self.prop_text(id, AtomEnum::WM_CLASS.into());
            let app = class.split('\0').filter(|c| !c.is_empty()).next_back().unwrap_or("").to_string();
            let pid = self.prop32(id, self.atoms["_NET_WM_PID"]).first().copied().unwrap_or(0);
            let Some(rect) = self.place_of(id) else { continue };
            if title.is_empty() && app.is_empty() || pid == me || rect.empty() {
                continue;
            }
            out.push(Window { id: id as u64, pid, title, app, rect, active: id == active });
        }
        Ok(out)
    }

    async fn pid(&self, c: &Connection, name: &str) -> u32 {
        if let Some(p) = self.pids.lock().unwrap().get(name) {
            return *p;
        }
        let dbus = Node("org.freedesktop.DBus".into(), "/org/freedesktop/DBus".into());
        let p = match call(c, &dbus, "org.freedesktop.DBus", "GetConnectionUnixProcessID", &name).await {
            Some(m) => m.body().deserialize::<u32>().unwrap_or(0),
            None => 0,
        };
        self.pids.lock().unwrap().insert(name.into(), p);
        p
    }

    /// The window as the accessibility bus knows it.
    async fn frame(&self, c: &Connection, w: &Window) -> Vec<Node> {
        let top = Node("org.a11y.atspi.Registry".into(), ROOT.into());
        let Some(apps) = call(c, &top, A11Y, "GetChildren", &()).await.and_then(|m| m.body().deserialize::<Vec<Ref>>().ok()) else { return vec![] };
        let pids = all(apps.iter().map(|a| self.pid(c, &a.0)).collect()).await;
        let mut found: Vec<(i32, Node)> = vec![];
        let tops = all(apps.iter().zip(&pids).map(|(a, p)| async move {
            let n = Node(a.0.clone(), a.1.to_string());
            if w.pid != 0 && *p != 0 && *p != w.pid && !child_of(*p, w.pid) && !child_of(w.pid, *p) {
                return vec![];
            }
            let kids = call(c, &n, A11Y, "GetChildren", &()).await.and_then(|m| m.body().deserialize::<Vec<Ref>>().ok()).unwrap_or_default();
            all(kids.into_iter().map(|k| async move {
                let k = Node(k.0, k.1.to_string());
                let name = property(c, &k, A11Y, "Name").await.and_then(|v| String::try_from(v).ok()).unwrap_or_default();
                let st = state(c, &k).await.unwrap_or(0);
                let r = rect(c, &k).await.unwrap_or_default();
                (k, name, st, r)
            }).collect()).await
        }).collect()).await;
        for (k, name, st, r) in tops.into_iter().flatten() {
            let mut score = 0;
            if !name.is_empty() && name == w.title { score += 8 } else if !name.is_empty() && (w.title.starts_with(&name) || name.starts_with(&w.title)) { score += 5 }
            if (r.x - w.rect.x).abs() < 40 && (r.y - w.rect.y).abs() < 60 && (r.w - w.rect.w).abs() < 80 { score += 4 }
            if w.active && st & ACTIVE != 0 { score += 2 }
            if st & SHOWING == 0 { score -= 3 }
            if score > 0 {
                found.push((score, k));
            }
        }
        found.sort_by_key(|f| -f.0);
        let one: Vec<Node> = found.into_iter().take(1).map(|f| f.1).collect();
        if let Some(n) = one.first() && gtk4(c, n).await {
            // round the window it draws a shadow that belongs to it
            let edge = self.prop32(w.id as u32, self.atoms["_GTK_FRAME_EXTENTS"]);
            let at = |i: usize| edge.get(i).copied().unwrap_or(0) as i32;
            let mut b = BEGINS.lock().unwrap();
            b.retain(|b| b.0 != n.0);
            b.push((n.0.clone(), w.rect.x + at(0), w.rect.y + at(2)));
        }
        one
    }

    /// Chrome and what is built on it tells its parts only after it has been asked for the attributes of one. A program that was open
    /// before Basira would otherwise stay blank. Asked once for each program; says whether this was the first time.
    async fn wake(&self, c: &Connection, n: &Node) -> bool {
        if !self.woken.lock().unwrap().insert(n.0.clone()) {
            return false;
        }
        call(c, n, A11Y, "GetAttributes", &()).await;
        true
    }

    pub fn elements(&self, w: &Window) -> Vec<Element> {
        let first = self.read(w);
        let new = match (&self.bus, self.front.lock().unwrap().clone()) {
            (Some(c), Some(n)) => block_on(self.wake(c, &n)),
            _ => false,
        };
        if !new || first.iter().any(|e| !e.name.is_empty()) {
            return first;
        }
        // it needs a moment to put its parts together
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let now = self.read(w);
            if now.iter().any(|e| !e.name.is_empty()) {
                return now;
            }
        }
        first
    }

    fn read(&self, w: &Window) -> Vec<Element> {
        let Some(c) = &self.bus else { return vec![] };
        block_on(async {
            let top = self.frame(c, w).await;
            *self.front.lock().unwrap() = top.first().cloned();
            self.gather(c, w, top, true).await
        })
    }

    /// Only the page, without the browser around it: half the way, for a screen that changes with every step.
    pub fn page(&self, w: &Window) -> Vec<Element> {
        let known = self.page.lock().unwrap().clone().filter(|p| p.0 == w.id);
        if let (Some(c), Some((_, n))) = (&self.bus, known) {
            let es = block_on(self.gather(c, w, vec![n], false));
            if !es.is_empty() {
                return es;
            }
            *self.page.lock().unwrap() = None;
        }
        self.elements(w)
    }

    /// `whole`: of a page also what is scrolled out of view.
    async fn gather(&self, c: &Connection, w: &Window, top: Vec<Node>, whole: bool) -> Vec<Element> {
        // with each thing the place of the list it belongs to, and where its page shows, if it is in one
        let mut level: Vec<(Node, Option<Rect>, Option<Rect>)> = top.into_iter().map(|n| (n, None, None)).collect();
        let mut out: Vec<Element> = vec![];
        let mut seen = 0;
        // level by level, a whole level in one go: a thousand questions take little longer than one
        while !level.is_empty() && seen < MOST {
            let mut next = vec![];
            for part in level.chunks(256) {
                for (t, (list, mut page)) in all(part.iter().map(|n| tell(c, n.0.clone(), whole && n.2.is_some())).collect()).await.into_iter().zip(part.iter().map(|n| (n.1, n.2))) {
                    let Some(mut t) = t else { continue };
                    seen += 1;
                    let hidden = t.state & SHOWING == 0;
                    // a page of the web that can be seen
                    if t.role == 95 && !hidden {
                        *self.page.lock().unwrap() = Some((w.id, t.node.clone()));
                        page = Some(t.rect.and(&page.unwrap_or(w.rect)));
                    }
                    // a closed menu tells its entries too; what is scrolled away in a page is kept
                    let shut = hidden && matches!(t.role, 33 | 41 | 16 | 23 | 69 | 48)
                        // Qt says of a closed list that it shows, with all its entries, and those claim a place on top of other things: only the list itself has none
                        || t.role == 31 && page.is_none() && t.rect.empty();
                    if !shut {
                        let list = if t.role == 11 && !hidden { Some(t.rect) } else { list };
                        next.extend(t.children.iter().cloned().map(|n| (n, list, page)));
                    }
                    if let Some(l) = list {
                        t.rect = under(t.rect, l);
                    }
                    // what is scrolled out of view in a page is told as well: nobody has to scroll to find it
                    if (!hidden || list.is_none() && page.is_some_and(|p| t.rect.off(&p))) && let Some(mut e) = element(&t) {
                        e.page = page.filter(|_| list.is_none()); // the entries of an open list lie over the page
                        out.push(e);
                    }
                }
            }
            level = next;
        }
        merge(out)
    }

    pub fn focused(&self) -> Option<Element> {
        let w = self.windows().ok()?.into_iter().find(|w| w.active)?;
        self.elements(&w).into_iter().filter(|e| e.focused).next_back()
    }

    pub fn value(&self, e: &Element) -> Option<String> {
        block_on(content(self.bus.as_ref()?, &e.node))
    }

    /// A slider: where it stands, its least and its most.
    pub fn span(&self, e: &Element) -> Option<[f64; 3]> {
        let c = self.bus.as_ref()?;
        let n = |name: &'static str| async move { property(c, &e.node, "org.a11y.atspi.Value", name).await.and_then(|v| f64::try_from(v).ok()) };
        block_on(async { Some([n("CurrentValue").await?, n("MinimumValue").await?, n("MaximumValue").await?]) })
    }

    pub fn rect(&self, e: &Element) -> Option<Rect> {
        block_on(rect(self.bus.as_ref()?, &e.node))
    }

    /// The part of the window in which a row of a list can be seen, if it is known.
    pub fn pane(&self, e: &Element) -> Option<Rect> {
        let c = self.bus.as_ref()?;
        if !matches!(e.role, Role::Cell | Role::Item) {
            return None;
        }
        block_on(async {
            let mut n = Node(e.node.0.clone(), e.node.1.clone());
            for _ in 0..6 {
                let r = Ref::try_from(property(c, &n, A11Y, "Parent").await?).ok()?;
                n = Node(r.0, r.1.to_string());
                // a scroll pane or a viewport
                if [49, 68].contains(&call(c, &n, A11Y, "GetRole", &()).await?.body().deserialize::<u32>().ok()?) {
                    return rect(c, &n).await.filter(|r| !r.empty() && !r.nowhere());
                }
            }
            None
        })
    }

    pub fn reveal(&self, e: &Element) {
        if let Some(c) = &self.bus {
            block_on(call(c, &e.node, "org.a11y.atspi.Component", "ScrollTo", &6u32));
        }
    }

    /// The entries of a closed list.
    pub fn choices(&self, e: &Element) -> Vec<String> {
        let Some(c) = &self.bus else { return vec![] };
        block_on(async {
            let mut level = vec![e.node.clone()];
            for _ in 0..4 {
                let told: Vec<Told> = all(level.iter().take(300).cloned().map(|n| tell(c, n, false)).collect()).await.into_iter().flatten().collect();
                let out: Vec<String> = told.iter().filter(|t| matches!(role(t.role), Role::Item | Role::Menu) && t.node != e.node && !t.name.trim().is_empty()).map(|t| t.name.trim().to_string()).collect();
                if !out.is_empty() {
                    return out;
                }
                level = told.into_iter().flat_map(|t| t.children).collect();
            }
            vec![]
        })
    }

    pub fn choose(&self, _e: &Element, _entry: &str) -> bool {
        false
    }

    pub fn focus(&self, w: &Window) -> Result<(), String> {
        let id = w.id as u32;
        let m = ClientMessageEvent::new(32, id, self.atoms["_NET_ACTIVE_WINDOW"], [2u32, 0, 0, 0, 0]);
        self.x.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, m).map_err(s)?;
        self.x.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).map_err(s)?;
        self.x.flush().map_err(s)?;
        for _ in 0..25 {
            if self.prop32(self.root, self.atoms["_NET_ACTIVE_WINDOW"]).first() == Some(&id) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(())
    }

    /// The programs in the menu by their names, in every language they have one.
    pub fn programs(&self) -> Vec<String> {
        let mut out = vec![];
        for head in entries() {
            if head.lines().any(|l| l.starts_with("Exec=")) && !head.lines().any(|l| l == "NoDisplay=true") {
                out.extend(head.lines().filter(|l| l.starts_with("Name=") || l.starts_with("Name[")).filter_map(|l| l.split_once('=')).map(|n| n.1.to_string()));
            }
        }
        out
    }

    pub fn open(&self, app: &str, file: Option<&str>) -> Result<(), String> {
        let mut c = if app.is_empty() {
            let mut c = Command::new("xdg-open");
            c.arg(file.unwrap_or("."));
            c
        } else {
            let exe = which(app).or_else(|| entry(app)).ok_or(format!("there is no program called {app:?}"))?;
            let mut c = Command::new(&exe[0]);
            c.args(&exe[1..]);
            if exe[0].contains("chrom") {
                c.arg("--force-renderer-accessibility");
            }
            c.args(file);
            c
        };
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // as if it had been started from the menu: in the person's own folder
        if file.is_none_or(|f| f.starts_with('/') || f.contains("://")) && let Some(h) = std::env::var_os("HOME") {
            c.current_dir(h);
        }
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let mut p = c.spawn().map_err(|e| format!("cannot start it: {e}"))?;
        std::thread::spawn(move || p.wait());
        Ok(())
    }

    pub fn shot(&self) -> Result<image::RgbaImage, String> {
        let g = self.x.get_geometry(self.root).map_err(s)?.reply().map_err(s)?;
        let i = self.x.get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, g.width, g.height, !0).map_err(s)?.reply().map_err(s)?;
        let mut d = i.data;
        if d.len() < g.width as usize * g.height as usize * 4 {
            return Err("this screen has too few colours".into());
        }
        d.chunks_exact_mut(4).for_each(|p| {
            p.swap(0, 2);
            p[3] = 255
        });
        image::RgbaImage::from_raw(g.width as u32, g.height as u32, d).ok_or("the picture is incomplete".into())
    }
}

fn element(t: &Told) -> Option<Element> {
    let mut role = self::role(t.role);
    if t.state & EDITABLE != 0 && !matches!(role, Role::Cell | Role::List) {
        role = Role::Field
    }
    let name = t.name.trim().to_string();
    if t.rect.empty() && role != Role::Cell || role == Role::Other || name.is_empty() && !matches!(role, Role::Field | Role::Check | Role::Radio | Role::List | Role::Slider | Role::Cell) {
        return None;
    }
    let on = match role {
        Role::Check | Role::Radio => Some(t.state & CHECKED != 0),
        Role::Button if t.role == 62 => Some(t.state & (PRESSED | CHECKED) != 0),
        Role::Menu | Role::Item if t.state & CHECKABLE != 0 || matches!(t.role, 8 | 45) => Some(t.state & CHECKED != 0),
        _ => None,
    };
    Some(Element { role, name, value: t.value.clone(), rect: t.rect, on, selected: t.state & SELECTED != 0, focused: t.state & FOCUSED != 0, enabled: t.state & (ENABLED | SENSITIVE) != 0, secret: t.role == 40, page: None, node: t.node.clone() })
}

/// A list tells what is chosen by the entry inside it.
fn merge(mut v: Vec<Element>) -> Vec<Element> {
    for i in 0..v.len() {
        if v[i].role == Role::List && v[i].value.is_empty() {
            let r = v[i].rect;
            if let Some(x) = v.iter().find(|e| matches!(e.role, Role::Item | Role::Menu) && e.selected && (r.holds(e.rect.middle()) || e.rect.empty())).map(|e| e.name.clone()) {
                v[i].value = x
            }
        }
    }
    v
}

fn child_of(mut p: u32, of: u32) -> bool {
    for _ in 0..6 {
        let Some(up) = std::fs::read_to_string(format!("/proc/{p}/stat")).ok().and_then(|t| t.rsplit(')').next()?.split_whitespace().nth(1)?.parse::<u32>().ok()) else { return false };
        if up == of {
            return true;
        }
        if up < 2 {
            return false;
        }
        p = up
    }
    false
}

fn which(app: &str) -> Option<Vec<String>> {
    if app.contains('/') {
        return std::path::Path::new(app).is_file().then(|| vec![app.into()]);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(app)).find(|p| p.is_file()).map(|p| vec![p.to_string_lossy().into_owned()])
}

/// What the files of the menu say about each program.
fn entries() -> impl Iterator<Item = String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = ["/usr/share/applications".to_string(), "/usr/local/share/applications".into(), "/var/lib/flatpak/exports/share/applications".into(), "/var/lib/snapd/desktop/applications".into(), format!("{home}/.local/share/applications")];
    dirs.into_iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter_map(|f| std::fs::read_to_string(f.path()).ok()).filter_map(|t| {
        // only its first part: the others are for single tasks of the program. Remarks may stand before it
        let t = &t[t.find("[Desktop Entry]")? + 15..];
        Some(t.split("\n[").next().unwrap_or("").to_string())
    })
}

/// By the name that stands in the menu: "Text Editor".
fn entry(app: &str) -> Option<Vec<String>> {
    let want = crate::find::plain(app);
    let mut best: Option<(i32, Vec<String>)> = None;
    for head in entries() {
        let get = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)).map(str::to_string);
        let Some(run) = get("Exec=") else { continue };
        if get("NoDisplay=").as_deref() == Some("true") {
            continue;
        }
        let names = head.lines().filter(|l| l.starts_with("Name") || l.starts_with("GenericName")).filter_map(|l| l.split_once('=')).map(|p| crate::find::plain(p.1));
        let s = names.map(|n| if n == want { 3 } else if format!(" {n} ").contains(&format!(" {want} ")) { 2 } else { 0 }).max().unwrap_or(0);
        if s > best.as_ref().map_or(0, |b| b.0) {
            let words = run.split_whitespace().filter(|w| !w.starts_with('%') && !w.starts_with("@@")).map(|w| w.trim_matches('"').to_string()).collect();
            best = Some((s, words));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_hangs_under_its_list() {
        let list = Rect { x: 511, y: 577, w: 898, h: 40 };
        assert_eq!(under(Rect { x: 419, y: 675, w: 91, h: 29 }, list), Rect { x: 511, y: 675, w: 898, h: 29 });
        let right = Rect { x: 505, y: 675, w: 910, h: 29 };
        assert_eq!(under(right, list), right);
    }
}
