//! Windows: names from UI Automation.

use crate::find::plain;
use crate::screen::{Element, Rect, Role, Window};
use std::time::Duration;
use uiautomation::patterns::{UIExpandCollapsePattern, UIRangeValuePattern, UIScrollItemPattern, UISelectionItemPattern, UITextPattern, UIValuePattern};
use uiautomation::types::{ControlType, Handle, TreeScope, UIProperty};
use uiautomation::variants::Variant;
use uiautomation::{UIAutomation, UIElement};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, RECT};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KEYEVENTF_KEYUP, VK_MENU, keybd_event};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default)]
pub struct Node(Option<UIElement>);

pub struct Desk {
    ui: UIAutomation,
}

// one call at a time: the hands stand behind a lock
unsafe impl Send for Desk {}
unsafe impl Send for Node {}

const WANTED: &[UIProperty] = &[
    UIProperty::Name,
    UIProperty::ControlType,
    UIProperty::BoundingRectangle,
    UIProperty::IsEnabled,
    UIProperty::IsOffscreen,
    UIProperty::HasKeyboardFocus,
    UIProperty::IsPassword,
    UIProperty::IsTogglePatternAvailable,
    UIProperty::ToggleToggleState,
    UIProperty::SelectionItemIsSelected,
    UIProperty::IsSelectionItemPatternAvailable,
    UIProperty::ValueValue,
    UIProperty::RangeValueValue,
];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn role(t: ControlType) -> Role {
    use ControlType::*;
    match t {
        Button | SplitButton => Role::Button,
        Hyperlink => Role::Link,
        Edit | Document | Spinner => Role::Field,
        CheckBox => Role::Check,
        RadioButton => Role::Radio,
        ComboBox => Role::List,
        ListItem | TreeItem => Role::Item,
        TabItem => Role::Tab,
        MenuItem => Role::Menu,
        Slider => Role::Slider,
        DataItem | HeaderItem => Role::Cell,
        Image => Role::Image,
        Text => Role::Text,
        _ => Role::Other,
    }
}

unsafe extern "system" fn note(h: HWND, to: LPARAM) -> i32 {
    unsafe { (*(to as *mut Vec<HWND>)).push(h) };
    1
}

fn title(h: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), 512) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 128) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

fn program(pid: u32) -> String {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return String::new();
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(p);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").to_string() }
    }
}

fn number(v: Result<Variant, uiautomation::Error>) -> Option<i32> {
    v.ok()?.try_into().ok()
}

fn yes(v: Result<Variant, uiautomation::Error>) -> bool {
    v.ok().and_then(|v| v.try_into().ok()).unwrap_or(false)
}

fn words(v: Result<Variant, uiautomation::Error>) -> String {
    v.ok().and_then(|v| v.try_into().ok()).unwrap_or_default()
}

fn boxed(r: uiautomation::types::Rect) -> Rect {
    Rect { x: r.get_left(), y: r.get_top(), w: r.get_right() - r.get_left(), h: r.get_bottom() - r.get_top() }
}

impl Desk {
    pub fn new() -> Result<Desk, String> {
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }; // places in true pixels
        let ui = UIAutomation::new().or_else(|_| UIAutomation::new_direct()).map_err(|e| format!("UI Automation: {e}"))?;
        Ok(Desk { ui })
    }

    pub fn trusted(&self) -> bool {
        true
    }

    /// Can a window be seen through here?
    pub fn glass(&self) -> bool {
        true
    }

    /// Front first.
    /// How long this program has kept the processor busy so far, in ms. While it grows, the program is still at work.
    pub fn spent(&self, pid: u32) -> Option<u64> {
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                return None;
            }
            let mut t: [FILETIME; 4] = std::mem::zeroed();
            let [a, b, k, u] = &mut t;
            let ok = GetProcessTimes(p, a, b, k, u);
            CloseHandle(p);
            let ms = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000;
            (ok != 0).then(|| ms(k) + ms(u))
        }
    }

    pub fn windows(&self) -> Result<Vec<Window>, String> {
        let mut hs: Vec<HWND> = vec![];
        unsafe { EnumWindows(Some(note), &mut hs as *mut _ as LPARAM) };
        let front = unsafe { GetForegroundWindow() };
        let me = std::process::id();
        let mut out = vec![];
        for h in hs {
            unsafe {
                if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                    continue;
                }
                let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                let kind = class(h);
                let popup = matches!(kind.as_str(), "#32768" | "ComboLBox"); // open menus and lists
                let t = title(h);
                if !popup && (t.is_empty() || style & WS_EX_TOOLWINDOW != 0) || matches!(kind.as_str(), "Progman" | "Shell_TrayWnd" | "WorkerW") {
                    continue;
                }
                // windows that are there but not shown (suspended apps)
                let mut cloaked = 0u32;
                DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as *mut _, 4);
                if cloaked != 0 {
                    continue;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetWindowRect(h, &mut r);
                let rect = Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
                if pid == me || rect.empty() {
                    continue;
                }
                out.push(Window { id: h as u64, pid, title: if t.is_empty() { "menu".into() } else { t }, app: program(pid), rect, active: h == front });
            }
        }
        Ok(out)
    }

    /// For a screen that changes with every step.
    pub fn page(&self, w: &Window) -> Vec<Element> {
        self.elements(w)
    }

    pub fn elements(&self, w: &Window) -> Vec<Element> {
        self.read(w).unwrap_or_default()
    }

    /// The whole window in one question.
    fn read(&self, w: &Window) -> Result<Vec<Element>, uiautomation::Error> {
        let ask = self.ui.create_cache_request()?;
        for p in WANTED {
            ask.add_property(*p)?;
        }
        let top = self.ui.element_from_handle(Handle::from(w.id as isize))?;
        let cond = self.ui.get_control_view_condition()?;
        let all = top.find_all_build_cache(TreeScope::Subtree, &cond, &ask)?;
        // where the page of a browser shows
        let page = all.iter().filter(|n| n.get_cached_control_type().is_ok_and(|t| t == ControlType::Document) && !n.is_cached_offscreen().unwrap_or(true)).filter_map(|n| n.get_cached_bounding_rectangle().ok().map(boxed)).map(|r| r.and(&w.rect)).filter(|r| !r.empty()).max_by_key(|r| r.w as i64 * r.h as i64);
        Ok(all.into_iter().take(5000).filter_map(|n| element(n, page)).collect())
    }

    pub fn focused(&self) -> Option<Element> {
        let ask = self.ui.create_cache_request().ok()?;
        for p in WANTED {
            ask.add_property(*p).ok()?;
        }
        element(self.ui.get_focused_element_build_cache(&ask).ok()?, None)
    }

    pub fn value(&self, e: &Element) -> Option<String> {
        let n = e.node.0.as_ref()?;
        if let Ok(p) = n.get_pattern::<UIValuePattern>() && let Ok(v) = p.get_value() {
            return Some(v);
        }
        n.get_pattern::<UITextPattern>().ok()?.get_document_range().ok()?.get_text(20000).ok()
    }

    /// A slider: where it stands, its least and its most.
    pub fn span(&self, e: &Element) -> Option<[f64; 3]> {
        let p = e.node.0.as_ref()?.get_pattern::<UIRangeValuePattern>().ok()?;
        Some([p.get_value().ok()?, p.get_minimum().ok()?, p.get_maximum().ok()?])
    }

    pub fn rect(&self, e: &Element) -> Option<Rect> {
        e.node.0.as_ref()?.get_bounding_rectangle().ok().map(boxed)
    }

    /// The part of the window in which a row of a list can be seen, if it is known.
    pub fn pane(&self, _e: &Element) -> Option<Rect> {
        None
    }

    pub fn reveal(&self, e: &Element) {
        if let Some(n) = &e.node.0 && let Ok(p) = n.get_pattern::<UIScrollItemPattern>() {
            let _ = p.scroll_into_view();
        }
    }

    /// The entries of a closed list.
    pub fn choices(&self, e: &Element) -> Vec<String> {
        let Some(n) = &e.node.0 else { return vec![] };
        let read = || self.ui.create_property_condition(UIProperty::ControlType, Variant::from(ControlType::ListItem as i32), None).and_then(|c| n.find_all(TreeScope::Descendants, &c)).unwrap_or_default().into_iter().filter_map(|i| i.get_name().ok()).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>();
        let there = read();
        let Ok(x) = n.get_pattern::<UIExpandCollapsePattern>() else { return there };
        if !there.is_empty() || x.expand().is_err() {
            return there; // many build their entries only when the list is opened
        }
        std::thread::sleep(Duration::from_millis(120));
        let there = read();
        let _ = x.collapse();
        there
    }

    /// Pick an entry of a list without the mouse.
    pub fn choose(&self, e: &Element, entry: &str) -> bool {
        let Some(n) = &e.node.0 else { return false };
        let Ok(x) = n.get_pattern::<UIExpandCollapsePattern>() else { return false };
        if x.expand().is_err() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(120));
        let want = plain(entry);
        let hit = self.ui.create_property_condition(UIProperty::ControlType, Variant::from(ControlType::ListItem as i32), None).and_then(|c| n.find_all(TreeScope::Descendants, &c)).unwrap_or_default().into_iter().find(|i| i.get_name().is_ok_and(|n| plain(&n) == want));
        let ok = hit.is_some_and(|i| i.get_pattern::<UISelectionItemPattern>().is_ok_and(|p| p.select().is_ok()));
        let _ = x.collapse();
        ok
    }

    pub fn focus(&self, w: &Window) -> Result<(), String> {
        let h = w.id as HWND;
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            if GetForegroundWindow() != h {
                // Windows lets only the program that got the last key come to the front
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                SetForegroundWindow(h);
            }
            for _ in 0..25 {
                if GetForegroundWindow() == h {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            BringWindowToTop(h);
        }
        Ok(())
    }

    /// The programs by their names: what is in the start menu, and what Windows brings itself.
    pub fn programs(&self) -> Vec<String> {
        let own = ["Calculator", "Paint", "Notepad", "File Explorer", "Microsoft Edge", "الحاسبة", "الرسام", "المفكرة"];
        own.iter().map(|n| n.to_string()).chain(links().iter().filter_map(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned())).collect()
    }

    pub fn open(&self, app: &str, file: Option<&str>) -> Result<(), String> {
        let (what, with) = if app.is_empty() { (file.unwrap_or(".").to_string(), None) } else { (app.to_string(), file) };
        let args = with.map(|f| wide(&format!("\"{}\"", f.replace('"', ""))));
        let run = |what: &str| unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(what).as_ptr(), args.as_ref().map_or(std::ptr::null(), |a| a.as_ptr()), std::ptr::null(), SW_SHOWNORMAL) as isize > 32 };
        // by its name in the start menu, too: "Notepad", "Word"
        if run(&what) || !app.is_empty() && (start_menu(app).is_some_and(|l| run(&l)) || store_app(app).is_some_and(|l| run(&l))) { Ok(()) } else { Err(format!("there is no program called {what:?}")) }
    }

    pub fn shot(&self) -> Result<image::RgbaImage, String> {
        let ms = xcap::Monitor::all().map_err(|e| e.to_string())?;
        let m = ms.iter().find(|m| m.is_primary().unwrap_or(false)).or(ms.first()).ok_or("there is no screen here")?;
        let i = m.capture_image().map_err(|e| e.to_string())?;
        image::RgbaImage::from_raw(i.width(), i.height(), i.into_raw()).ok_or("the picture is incomplete".into())
    }
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetWindowAttribute(h: HWND, what: u32, to: *mut core::ffi::c_void, size: u32) -> i32;
}

fn element(n: UIElement, page: Option<Rect>) -> Option<Element> {
    let role = role(n.get_cached_control_type().ok()?);
    let name = n.get_cached_name().unwrap_or_default().trim().to_string();
    let rect = boxed(n.get_cached_bounding_rectangle().ok()?);
    let hidden = n.is_cached_offscreen().unwrap_or(false);
    let page = page.filter(|p| if hidden { rect.off(p) } else { p.holds(rect.middle()) });
    if role == Role::Other || rect.empty() || hidden && role != Role::Item && page.is_none() {
        return None;
    }
    if name.is_empty() && !matches!(role, Role::Field | Role::Check | Role::Radio | Role::List | Role::Slider | Role::Cell) {
        return None;
    }
    let secret = n.is_cached_password().unwrap_or(false);
    let toggled = yes(n.get_cached_property_value(UIProperty::IsTogglePatternAvailable)).then(|| number(n.get_cached_property_value(UIProperty::ToggleToggleState)) == Some(1));
    let selected = yes(n.get_cached_property_value(UIProperty::IsSelectionItemPatternAvailable)) && yes(n.get_cached_property_value(UIProperty::SelectionItemIsSelected));
    let mut value = if secret { String::new() } else { words(n.get_cached_property_value(UIProperty::ValueValue)) };
    if role == Role::Slider && value.is_empty() {
        value = n.get_cached_property_value(UIProperty::RangeValueValue).ok().and_then(|v| TryInto::<f64>::try_into(v).ok()).map(|v| v.to_string()).unwrap_or_default();
    }
    let on = match role {
        Role::Check => Some(toggled.unwrap_or(false)),
        Role::Radio => Some(selected),
        Role::Button | Role::Menu => toggled,
        _ => None,
    };
    let mut e = Element { role, name, value, rect, on, selected: selected && role != Role::Radio, focused: n.has_cached_keyboard_focus().unwrap_or(false), enabled: n.is_cached_enabled().unwrap_or(true), secret, page, node: Node(Some(n)) };
    if e.role == Role::Field && e.value.is_empty() && !e.secret && let Some(p) = e.node.0.as_ref().and_then(|n| n.get_pattern::<UITextPattern>().ok()) {
        e.value = p.get_document_range().and_then(|r| r.get_text(2000)).unwrap_or_default();
    }
    Some(e)
}

/// Everything in the start menu.
fn links() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os).map(|d| std::path::Path::new(&d).join("Microsoft/Windows/Start Menu/Programs")).collect();
    let mut out = vec![];
    while let Some(d) = dirs.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = f.path();
            if p.is_dir() { dirs.push(p) } else { out.push(p) }
        }
    }
    out
}

fn start_menu(app: &str) -> Option<String> {
    let want = plain(app);
    let named = |p: &std::path::PathBuf| plain(&p.file_stem().unwrap_or_default().to_string_lossy());
    links().into_iter().filter(|p| format!(" {} ", named(p)).contains(&format!(" {want} "))).min_by_key(|p| named(p).len()).map(|p| p.to_string_lossy().into_owned())
}

/// The few that Windows brings itself and that stand in no folder.
fn store_app(app: &str) -> Option<String> {
    Some(match plain(app).as_str() {
        "calculator" | "الحاسبه" => "calc.exe",
        "paint" | "الرسام" => "mspaint.exe",
        "notepad" | "text editor" | "المفكره" => "notepad.exe",
        "file explorer" | "explorer" | "files" | "الملفات" => "explorer.exe",
        "edge" | "microsoft edge" => "msedge.exe",
        "chrome" | "google chrome" => "chrome.exe",
        "word" | "microsoft word" => "winword.exe",
        "excel" | "microsoft excel" | "اكسل" => "excel.exe",
        _ => return None,
    }.into())
}
