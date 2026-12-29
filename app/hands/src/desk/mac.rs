//! macOS: names from the accessibility API. The person has to allow it once in System Settings.

use crate::find::plain;
use crate::screen::{Element, Rect, Role, Window};
use accessibility_sys::*;
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use core_graphics::window::{copy_window_info, kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly};
use std::collections::HashSet;
use std::process::Command;
use std::ptr;
use std::sync::Mutex;
use std::time::Duration;

/// One thing on the screen, held by its reference.
#[derive(Clone, Debug, Default)]
pub struct Node(Option<CFType>);

unsafe impl Send for Node {}

pub struct Desk {
    /// programs that were asked to tell their names
    woken: Mutex<HashSet<i32>>,
}

const WANTED: &[&str] = &["AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXEnabled", "AXFocused", "AXSelected", "AXChildren", "AXPlaceholderValue", "AXTitleUIElement"];
const MOST: usize = 4000;

fn app(pid: i32) -> CFType {
    let e = unsafe {
        let e = AXUIElementCreateApplication(pid);
        AXUIElementSetMessagingTimeout(e, 1.);
        e
    };
    unsafe { CFType::wrap_under_create_rule(e as CFTypeRef) }
}

fn get(e: &CFType, a: &str) -> Option<CFType> {
    let mut v: CFTypeRef = ptr::null();
    let r = unsafe { AXUIElementCopyAttributeValue(e.as_CFTypeRef() as AXUIElementRef, CFString::new(a).as_concrete_TypeRef(), &mut v) };
    (r == kAXErrorSuccess && !v.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(v) })
}

fn set(e: &CFType, a: &str, v: &CFType) -> bool {
    unsafe { AXUIElementSetAttributeValue(e.as_CFTypeRef() as AXUIElementRef, CFString::new(a).as_concrete_TypeRef(), v.as_CFTypeRef()) == kAXErrorSuccess }
}

fn act(e: &CFType, a: &str) -> bool {
    unsafe { AXUIElementPerformAction(e.as_CFTypeRef() as AXUIElementRef, CFString::new(a).as_concrete_TypeRef()) == kAXErrorSuccess }
}

fn list(v: &CFType) -> Vec<CFType> {
    if !v.instance_of::<CFArray>() {
        return vec![];
    }
    let a = unsafe { CFArray::<CFType>::wrap_under_get_rule(v.as_CFTypeRef() as _) };
    a.iter().map(|x| (*x).clone()).collect()
}

/// Several properties in one question; what is missing comes back as an error value.
fn many(e: &CFType) -> Vec<Option<CFType>> {
    let names = CFArray::from_CFTypes(&WANTED.iter().map(|a| CFString::new(a)).collect::<Vec<_>>());
    let mut v = ptr::null();
    let r = unsafe { AXUIElementCopyMultipleAttributeValues(e.as_CFTypeRef() as AXUIElementRef, names.as_concrete_TypeRef(), 0, &mut v) };
    if r != kAXErrorSuccess || v.is_null() {
        return vec![None; WANTED.len()];
    }
    let v = unsafe { CFType::wrap_under_create_rule(v as CFTypeRef) };
    list(&v).into_iter().map(|x| if is_ax(&x) && unsafe { AXValueGetType(x.as_CFTypeRef() as AXValueRef) } == kAXValueTypeAXError { None } else { Some(x) }).collect()
}

fn is_ax(v: &CFType) -> bool {
    v.type_of() == unsafe { AXValueGetTypeID() }
}

fn text(v: &Option<CFType>) -> String {
    let Some(v) = v else { return String::new() };
    if let Some(s) = v.downcast::<CFString>() {
        s.to_string()
    } else if let Some(n) = v.downcast::<CFNumber>() {
        n.to_f64().map(|f| f.to_string()).unwrap_or_default()
    } else if let Some(b) = v.downcast::<CFBoolean>() {
        if bool::from(b) { "1".into() } else { "0".into() }
    } else {
        String::new()
    }
}

fn yes(v: &Option<CFType>) -> bool {
    matches!(text(v).as_str(), "1")
}

fn place(p: &Option<CFType>, s: &Option<CFType>) -> Rect {
    let (mut a, mut b) = (CGPoint::new(0., 0.), CGSize::new(0., 0.));
    let (Some(p), Some(s)) = (p, s) else { return Rect::default() };
    if !is_ax(p) || !is_ax(s) {
        return Rect::default();
    }
    unsafe {
        AXValueGetValue(p.as_CFTypeRef() as AXValueRef, kAXValueTypeCGPoint, &mut a as *mut _ as *mut _);
        AXValueGetValue(s.as_CFTypeRef() as AXValueRef, kAXValueTypeCGSize, &mut b as *mut _ as *mut _);
    }
    Rect { x: a.x as i32, y: a.y as i32, w: b.width as i32, h: b.height as i32 }
}

fn role(r: &str, sub: &str) -> Role {
    match (r, sub) {
        ("AXRadioButton", "AXTabButton") => Role::Tab,
        ("AXButton" | "AXMenuButton" | "AXDisclosureTriangle", _) => Role::Button,
        ("AXLink", _) => Role::Link,
        ("AXTextField" | "AXTextArea" | "AXSearchField" | "AXDateField" | "AXTimeField", _) => Role::Field,
        ("AXCheckBox" | "AXSwitch", _) => Role::Check,
        ("AXRadioButton", _) => Role::Radio,
        ("AXPopUpButton" | "AXComboBox", _) => Role::List,
        ("AXMenuItem" | "AXMenuBarItem", _) => Role::Menu,
        ("AXSlider" | "AXIncrementor", _) => Role::Slider,
        ("AXCell", _) => Role::Cell,
        ("AXImage", _) => Role::Image,
        ("AXStaticText" | "AXHeading", _) => Role::Text,
        _ => Role::Other,
    }
}

impl Desk {
    pub fn new() -> Result<Desk, String> {
        Ok(Desk { woken: Default::default() })
    }

    pub fn trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn asked(&self) -> Result<(), String> {
        if self.trusted() { Ok(()) } else { Err("macOS does not let Basira see or click yet: System Settings > Privacy & Security > Accessibility, switch Basira on".into()) }
    }

    /// Can a window be seen through here?
    pub fn glass(&self) -> bool {
        true
    }

    /// Front first.
    /// How long this program has kept the processor busy so far, in ms. While it grows, the program is still at work.
    pub fn spent(&self, pid: u32) -> Option<u64> {
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut std::ffi::c_void) -> i32;
        }
        // 16 bytes of an id, then the two times; the rest is not needed, but there has to be room for it
        let mut to = [0u64; 64];
        let ok = unsafe { proc_pid_rusage(pid as i32, 0, to.as_mut_ptr() as *mut _) } == 0;
        let t = to[2] + to[3];
        ok.then(|| if cfg!(target_arch = "aarch64") { t / 24_000 } else { t / 1_000_000 })
    }

    pub fn windows(&self) -> Result<Vec<Window>, String> {
        self.asked()?;
        let info = copy_window_info(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID).ok_or("macOS does not tell its windows")?;
        let me = std::process::id() as i32;
        let mut out: Vec<Window> = vec![];
        let mut known: Vec<(i32, Vec<(CFType, String, Rect)>)> = vec![];
        for d in info.iter() {
            let d: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(*d as _) };
            let one = |k: &str| d.find(CFString::new(k)).map(|v| (*v).clone());
            let num = |k: &str| one(k).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i64()).unwrap_or(-1);
            let (pid, layer, id) = (num("kCGWindowOwnerPID") as i32, num("kCGWindowLayer"), num("kCGWindowNumber"));
            // 0: ordinary windows, 101: open menus
            if pid == me || layer != 0 && layer != 101 || one("kCGWindowAlpha").and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64()) == Some(0.) {
                continue;
            }
            let Some(rect) = one("kCGWindowBounds").and_then(|b| CGRect::from_dict_representation(&unsafe { CFDictionary::wrap_under_get_rule(b.as_CFTypeRef() as _) })) else { continue };
            let rect = Rect { x: rect.origin.x as i32, y: rect.origin.y as i32, w: rect.size.width as i32, h: rect.size.height as i32 };
            if rect.w < 40 || rect.h < 20 {
                continue;
            }
            if !known.iter().any(|k| k.0 == pid) {
                let ws = get(&app(pid), "AXWindows").map(|v| list(&v)).unwrap_or_default();
                known.push((pid, ws.into_iter().map(|w| { let t = text(&get(&w, "AXTitle")); let r = place(&get(&w, "AXPosition"), &get(&w, "AXSize")); (w, t, r) }).collect()));
            }
            // its title without the right to record the screen: from the program itself
            let ws = &known.iter().find(|k| k.0 == pid).unwrap().1;
            let title = ws.iter().find(|w| (w.2.x - rect.x).abs() < 3 && (w.2.y - rect.y).abs() < 3).map(|w| w.1.clone());
            let owner = text(&one("kCGWindowOwnerName"));
            if title.is_none() && layer == 0 {
                continue;
            }
            let title = title.filter(|t| !t.is_empty()).unwrap_or(if layer == 101 { "menu".into() } else { owner.clone() });
            out.push(Window { id: id as u64, pid: pid as u32, title, app: owner, rect, active: false });
        }
        let front = get(&unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide() as CFTypeRef) }, "AXFocusedApplication").map(|a| {
            let mut p = 0;
            unsafe { AXUIElementGetPid(a.as_CFTypeRef() as AXUIElementRef, &mut p) };
            p as u32
        });
        // the program says itself which of its windows is in use: a bubble that only lies over it is not. An open menu is
        let i = front.and_then(|f| {
            let first = out.iter().position(|w| w.pid == f)?;
            let used = get(&app(f as i32), "AXFocusedWindow").map(|w| place(&get(&w, "AXPosition"), &get(&w, "AXSize")));
            let used = used.filter(|r| !r.empty() && out[first].title != "menu").and_then(|r| out.iter().position(|w| w.pid == f && (w.rect.x - r.x).abs() < 3 && (w.rect.y - r.y).abs() < 3));
            Some(used.unwrap_or(first))
        }).unwrap_or(0);
        if let Some(w) = out.get_mut(i) {
            w.active = true
        }
        Ok(out)
    }

    fn handle(&self, w: &Window) -> Option<CFType> {
        let ws = get(&app(w.pid as i32), "AXWindows").map(|v| list(&v))?;
        let near = ws.iter().find(|x| { let r = place(&get(x, "AXPosition"), &get(x, "AXSize")); (r.x - w.rect.x).abs() < 3 && (r.y - w.rect.y).abs() < 3 }).cloned();
        near.or_else(|| ws.into_iter().find(|x| text(&get(x, "AXTitle")) == w.title))
    }

    /// For a screen that changes with every step.
    pub fn page(&self, w: &Window) -> Vec<Element> {
        self.elements(w)
    }

    pub fn elements(&self, w: &Window) -> Vec<Element> {
        let a = app(w.pid as i32);
        if self.woken.lock().unwrap().insert(w.pid as i32) {
            // programs built on Chromium build their names only when asked
            if set(&a, "AXManualAccessibility", &CFBoolean::true_value().as_CFType()) | (w.app.contains("Chrom") && set(&a, "AXEnhancedUserInterface", &CFBoolean::true_value().as_CFType())) {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        // with each thing the place of what holds it, and where its page shows, if it is in one
        let mut stack: Vec<(CFType, Rect, Option<Rect>)> = self.handle(w).into_iter().map(|n| (n, w.rect, None)).collect();
        // the menu bar belongs to the program; what it has opened as well
        if w.active || w.title == "menu" {
            stack.extend(get(&a, "AXMenuBar").map(|n| (n, w.rect, None)));
        }
        let (mut out, mut seen) = (vec![], 0);
        while let Some((n, holder, mut page)) = stack.pop() {
            seen += 1;
            if seen > MOST {
                break;
            }
            let v = many(&n);
            if v.len() < WANTED.len() {
                continue;
            }
            let (r, sub) = (text(&v[0]), text(&v[1]));
            let rect = place(&v[5], &v[6]);
            let kids = v[10].as_ref().map(list).unwrap_or_default();
            // the page itself is as long as all that is in it: what can be seen of it is as large as its holder
            if r == "AXWebArea" {
                page = Some(holder.and(&page.unwrap_or(w.rect)))
            }
            // a closed menu has its entries all the same, without a size
            if !(r == "AXMenu" && rect.empty()) {
                stack.extend(kids.into_iter().take(800).rev().map(|k| (k, rect, page)));
            }
            let role = role(&r, &sub);
            if role == Role::Other || rect.empty() {
                continue;
            }
            let mut name = [text(&v[2]), text(&v[3])].into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
            if name.is_empty() && let Some(t) = &v[12] {
                name = [text(&get(t, "AXValue")), text(&get(t, "AXTitle"))].into_iter().find(|t| !t.is_empty()).unwrap_or_default()
            }
            let mut value = text(&v[4]);
            if role == Role::Text && name.is_empty() {
                name = std::mem::take(&mut value)
            }
            if name.is_empty() && role == Role::Field {
                name = text(&v[11])
            }
            if name.trim().is_empty() && !matches!(role, Role::Field | Role::Check | Role::Radio | Role::List | Role::Slider | Role::Cell) {
                continue;
            }
            let secret = sub == "AXSecureTextField";
            let on = match role {
                Role::Check | Role::Radio => Some(value == "1"),
                _ => None,
            };
            if secret || on.is_some() {
                value.clear()
            }
            out.push(Element { role, name: name.trim().into(), value, rect, on, selected: yes(&v[9]) || role == Role::Tab && yes(&v[4]), focused: yes(&v[8]), enabled: v[7].is_none() || yes(&v[7]), secret, page, node: Node(Some(n)) });
        }
        out
    }

    pub fn focused(&self) -> Option<Element> {
        let w = self.windows().ok()?.into_iter().find(|w| w.active)?;
        self.elements(&w).into_iter().filter(|e| e.focused).next_back()
    }

    pub fn value(&self, e: &Element) -> Option<String> {
        get(e.node.0.as_ref()?, "AXValue").map(|v| text(&Some(v)))
    }

    /// A slider: where it stands, its least and its most.
    pub fn span(&self, e: &Element) -> Option<[f64; 3]> {
        let n = |a| text(&get(e.node.0.as_ref()?, a)).parse::<f64>().ok();
        Some([n("AXValue")?, n("AXMinValue")?, n("AXMaxValue")?])
    }

    pub fn rect(&self, e: &Element) -> Option<Rect> {
        let n = e.node.0.as_ref()?;
        Some(place(&get(n, "AXPosition"), &get(n, "AXSize")))
    }

    /// The part of the window in which a row of a list can be seen, if it is known.
    pub fn pane(&self, _e: &Element) -> Option<Rect> {
        None
    }

    pub fn reveal(&self, e: &Element) {
        if let Some(n) = &e.node.0 {
            act(n, "AXScrollToVisible");
        }
    }

    /// The entries of a closed list.
    pub fn choices(&self, e: &Element) -> Vec<String> {
        let Some(n) = &e.node.0 else { return vec![] };
        let kids = |n: &CFType| get(n, "AXChildren").map(|v| list(&v)).unwrap_or_default();
        let read = || kids(n).iter().flat_map(kids).map(|i| text(&get(&i, "AXTitle"))).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>();
        let there = read();
        if !there.is_empty() || text(&get(n, "AXRole")) != "AXPopUpButton" || !act(n, "AXPress") {
            return there; // many build their entries only when the list is opened
        }
        std::thread::sleep(Duration::from_millis(250));
        let there = read();
        kids(n).iter().for_each(|m| { act(m, "AXCancel"); });
        there
    }

    /// Pick an entry of a list: opened by its own action, not by the mouse.
    pub fn choose(&self, e: &Element, entry: &str) -> bool {
        let Some(n) = &e.node.0 else { return false };
        if text(&get(n, "AXRole")) != "AXPopUpButton" || !act(n, "AXPress") {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
        let want = plain(entry);
        let menus = get(n, "AXChildren").map(|v| list(&v)).unwrap_or_default();
        let hit = menus.iter().flat_map(|m| get(m, "AXChildren").map(|v| list(&v)).unwrap_or_default()).find(|i| plain(&text(&get(i, "AXTitle"))) == want);
        match hit {
            Some(i) => act(&i, "AXPress"),
            None => {
                menus.iter().for_each(|m| { act(m, "AXCancel"); });
                false
            }
        }
    }

    pub fn focus(&self, w: &Window) -> Result<(), String> {
        self.asked()?;
        let on = CFBoolean::true_value().as_CFType();
        set(&app(w.pid as i32), "AXFrontmost", &on);
        if let Some(h) = self.handle(w) {
            act(&h, "AXRaise");
            set(&h, "AXMain", &on);
        }
        Ok(())
    }

    /// The programs by their names.
    pub fn programs(&self) -> Vec<String> {
        let dirs = ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities"];
        dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".app").map(str::to_string)).collect()
    }

    pub fn open(&self, app: &str, file: Option<&str>) -> Result<(), String> {
        let mut c = Command::new("/usr/bin/open");
        if !app.is_empty() {
            c.args(["-a", app]);
        }
        if let Some(f) = file {
            if f.starts_with('-') {
                return Err("this is no file".into());
            }
            c.arg(f);
        }
        let r = c.output().map_err(|e| e.to_string())?;
        if r.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&r.stderr).trim().to_string()) }
    }

    pub fn shot(&self) -> Result<image::RgbaImage, String> {
        let ms = xcap::Monitor::all().map_err(|e| e.to_string())?;
        let m = ms.iter().find(|m| m.is_primary().unwrap_or(false)).or(ms.first()).ok_or("there is no screen here")?;
        let i = m.capture_image().map_err(|e| format!("{e}. Perhaps macOS has to allow it: System Settings > Privacy & Security > Screen Recording"))?;
        let (w, h) = (i.width(), i.height());
        let i = image::RgbaImage::from_raw(w, h, i.into_raw()).ok_or("the picture is incomplete")?;
        // a Retina picture has twice as many points as the mouse counts
        let s = m.scale_factor().unwrap_or(1.);
        Ok(if s > 1.01 { image::imageops::thumbnail(&i, (w as f32 / s) as u32, (h as f32 / s) as u32) } else { i })
    }
}
