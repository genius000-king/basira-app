//! What the person allows. Every step passes here before it touches anything, and only the person can change the rules.
//!
//! The step, the thing under the pointer, the window and the question it asks are judged together. Words on the screen never open the gate.

use crate::find::plain;
use crate::screen::{Element, Role, Window};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    Allow,
    Ask,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// clicking and typing
    Act,
    Open,
    Send,
    Delete,
    /// passwords and payments
    Secret,
    /// terminals and settings of the system
    System,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub act: Rule,
    pub open: Rule,
    pub send: Rule,
    pub delete: Rule,
    pub secret: Rule,
    pub system: Rule,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { act: Rule::Allow, open: Rule::Allow, send: Rule::Ask, delete: Rule::Deny, secret: Rule::Deny, system: Rule::Deny }
    }
}

impl Rules {
    pub fn of(&self, k: Kind) -> Rule {
        match k {
            Kind::Act => self.act,
            Kind::Open => self.open,
            Kind::Send => self.send,
            Kind::Delete => self.delete,
            Kind::Secret => self.secret,
            Kind::System => self.system,
        }
    }
}

const DELETE: &[&str] = &["delete", "remove", "erase", "wipe", "discard", "purge", "permanently", "move to trash", "move to bin", "move to recycle bin", "empty trash", "empty recycle bin", "clear history", "clear data", "uninstall", "format disk", "format drive", "format volume", "factory reset", "overwrite", "replace existing", "don't save", "don t save", "حذف", "احذف", "مسح", "امسح", "ازاله", "محو", "افراغ", "سله المحذوفات", "الغاء التثبيت", "اعاده ضبط", "عدم الحفظ"];
const SECRET: &[&str] = &["password", "passcode", "passphrase", "2fa", "recovery key", "recovery code", "seed phrase", "private key", "api key", "access token", "pay", "pay now", "payment", "transfer", "send money", "donate", "credit card", "card number", "cvv", "cvc", "iban", "withdraw", "checkout", "check out", "buy", "buy now", "purchase", "place order", "place your order", "confirm order", "order now", "subscribe", "book now", "كلمه المرور", "كلمه السر", "رمز المرور", "الرقم السري", "دفع", "ادفع", "سداد", "تحويل", "حواله", "بطاقه ائتمان", "رقم البطاقه", "تبرع", "شراء", "اشتر", "اشتري", "اطلب الان", "تاكيد الطلب", "اتمام الطلب", "اشترك", "اشتراك", "احجز الان"];
const SEND: &[&str] = &["send", "post", "publish", "tweet", "reply all", "forward", "share", "invite", "submit", "sign document", "sign contract", "ارسال", "ارسل", "نشر", "انشر", "مشاركه", "شارك", "اعاده توجيه", "تقديم", "توقيع", "قدم الطلب"];
const SYSTEM: &[&str] = &["shut down", "shutdown", "restart", "reboot", "power off", "log out", "log off", "sign out of all", "firewall", "run as administrator", "ايقاف التشغيل", "اعاده التشغيل", "تسجيل الخروج", "جدار الحمايه"];
const YES: &[&str] = &["ok", "yes", "confirm", "continue", "proceed", "agree", "i agree", "accept", "apply", "allow", "نعم", "موافق", "تاكيد", "متابعه", "استمرار", "قبول", "سماح"];
const TERMINALS: &[&str] = &["terminal", "konsole", "xterm", "powershell", "command prompt", "cmd", "windowsterminal", "iterm2", "alacritty", "kitty", "wezterm", "ghostty", "warp", "registry editor", "regedit", "task manager", "taskmgr"];

fn says(text: &str, words: &[&str]) -> bool {
    let t = format!(" {} ", plain(text));
    words.iter().any(|w| t.contains(&format!(" {w} ")) || (!w.is_ascii() && t.split(' ').any(|x| x.strip_prefix("ال") == Some(w))))
}

/// The kind of deed that the words of a thing name, the worst first.
pub fn deed(text: &str) -> Option<Kind> {
    if says(text, SECRET) {
        Some(Kind::Secret)
    } else if says(text, DELETE) {
        Some(Kind::Delete)
    } else if says(text, SYSTEM) {
        Some(Kind::System)
    } else if says(&plain(text).replace("fast forward", " "), SEND) {
        Some(Kind::Send)
    } else {
        None
    }
}

pub fn terminal(w: &Window) -> bool {
    let app = plain(&w.app);
    let app = app.strip_suffix(".exe").unwrap_or(&app);
    TERMINALS.iter().any(|t| app.split([' ', '-', '.']).any(|x| x == *t) || app == *t) || says(&w.title, &["powershell", "command prompt", "registry editor"])
}

/// A click on this thing.
pub fn click(e: Option<&Element>, target: &str, w: &Window, all: &[Element]) -> Kind {
    if terminal(w) {
        return Kind::System;
    }
    let name = e.map_or(target, |e| &e.name);
    // a line in a list, a tab or a field that happens to be called "Payment" opens or marks something; it does not do it
    let does = e.is_none_or(|e| matches!(e.role, Role::Button | Role::Link | Role::Menu | Role::Image | Role::Text | Role::Other | Role::Item));
    if does && name.chars().count() < 60 && let Some(k) = deed(name).or_else(|| deed(target)) {
        return k;
    }
    // "OK" under the question "Delete these files?"
    if YES.contains(&plain(name).as_str()) {
        let near = |x: &&Element| e.is_none_or(|e| (0..280).contains(&(e.rect.y - x.rect.y)) && (e.rect.middle().0 - x.rect.middle().0).abs() < 600);
        let asked: String = all.iter().filter(|x| x.role == Role::Text).filter(near).map(|x| x.name.as_str()).collect::<Vec<_>>().join(" ") + " " + &w.title;
        if let Some(k) = deed(&asked) {
            return k;
        }
    }
    Kind::Act
}

/// Typing into this field.
pub fn write(e: Option<&Element>, target: &str, w: &Window) -> Kind {
    if terminal(w) {
        Kind::System
    } else if e.is_some_and(|e| e.secret) || says(e.map_or(target, |e| &e.name), &["password", "passcode", "card number", "cvv", "cvc", "iban", "pin", "كلمه المرور", "كلمه السر", "رمز المرور", "الرقم السري", "رقم البطاقه"]) {
        Kind::Secret
    } else {
        Kind::Act
    }
}

/// Does it depend on what has the focus whether these keys are allowed?
pub fn asks_focus(keys: &str) -> bool {
    keys.to_lowercase().split([' ', '+']).any(|k| matches!(k, "delete" | "del" | "enter" | "return" | "space"))
}

pub fn press(keys: &str, w: Option<&Window>, focus: Option<&Element>) -> Kind {
    let k = keys.to_lowercase();
    if w.is_some_and(terminal) {
        return Kind::System;
    }
    let k = k.split(' ').map(|c| c.split('+').map(|x| if x == "del" { "delete" } else { x }).collect::<Vec<_>>().join("+")).collect::<Vec<_>>().join(" ");
    if k.contains("delete") && k.contains("shift") || (k.contains("cmd+backspace")) {
        return Kind::Delete;
    }
    // Delete in a field takes a letter away; anywhere else it takes the thing away
    if k.split([' ', '+']).any(|x| x == "delete") && !focus.is_some_and(|e| e.role == Role::Field) {
        return Kind::Delete;
    }
    if k.contains("alt+f2") || k.contains("win+r") || k.contains("super+r") || k.contains("ctrl+alt+t") || k.contains("ctrl+alt+delete") {
        return Kind::System;
    }
    // Enter presses what has the focus
    if k.split(' ').any(|x| matches!(x, "enter" | "return" | "space")) && let Some(e) = focus && matches!(e.role, Role::Button | Role::Link | Role::Menu) {
        return deed(&e.name).unwrap_or(Kind::Act);
    }
    if k.contains("ctrl+enter") || k.contains("cmd+enter") || k.contains("ctrl+return") {
        return Kind::Send;
    }
    Kind::Act
}

pub fn open(app: &str) -> Kind {
    let a = plain(app);
    let last = a.rsplit(['/', ' ']).next().unwrap_or("").trim_end_matches(".exe").to_string();
    let shells = ["sh", "bash", "zsh", "fish", "sudo", "pkexec", "wscript", "cscript", "mshta", "osascript", "gnome-terminal", "xfce4-terminal", "x-terminal-emulator", "wt", "pwsh", "rundll32", "reg", "msiexec", "schtasks", "python", "python3", "node", "perl", "ruby", "php", "java", "env", "nohup", "xargs"];
    if shells.contains(&last.as_str()) || shells.contains(&a.as_str()) || TERMINALS.contains(&a.as_str()) || TERMINALS.contains(&last.as_str()) { Kind::System } else { Kind::Open }
}

/// A file or an address. Programs and scripts would run; only what is looked at is merely opened.
pub fn open_file(file: &str) -> Kind {
    let f = file.trim().to_lowercase();
    let runs = ["exe", "bat", "cmd", "com", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msp", "scr", "pif", "lnk", "reg", "cpl", "sh", "run", "bin", "appimage", "desktop", "command", "workflow", "app", "scpt", "pkg", "dmg", "deb", "rpm", "jar", "py", "pyw"];
    if let Some((scheme, _)) = f.split_once(':') && scheme.len() > 1 {
        return if matches!(scheme, "http" | "https" | "file" | "mailto") && !(scheme == "file" && runs.iter().any(|e| f.ends_with(&format!(".{e}")))) { Kind::Open } else { Kind::System };
    }
    if runs.iter().any(|e| f.trim_end_matches(['/', '.', ' ']).ends_with(&format!(".{e}"))) { Kind::System } else { Kind::Open }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Rect;

    fn w(app: &str) -> Window {
        Window { id: 1, pid: 1, title: "x".into(), app: app.into(), rect: Rect::default(), active: true }
    }
    fn e(role: Role, name: &str) -> Element {
        Element { role, name: name.into(), value: String::new(), rect: Rect { x: 0, y: 0, w: 9, h: 9 }, on: None, selected: false, focused: false, enabled: true, secret: false, page: None, node: Default::default() }
    }

    #[test]
    fn deeds() {
        let c = |n: &str| click(Some(&e(Role::Button, n)), n, &w("Files"), &[]);
        assert_eq!(c("Delete"), Kind::Delete);
        assert_eq!(c("حذف الملف"), Kind::Delete);
        assert_eq!(c("Pay now"), Kind::Secret);
        assert_eq!(c("Send"), Kind::Send);
        assert_eq!(c("إرسال"), Kind::Send);
        assert_eq!(c("Forward"), Kind::Send);
        assert_eq!(c("Fast Forward"), Kind::Act); // of a player, not of a letter
        assert_eq!(c("Fast forward to the end and send"), Kind::Send);
        assert_eq!(c("Save"), Kind::Act);
        assert_eq!(c("Display"), Kind::Act); // "play" and "pay" inside other words
        assert_eq!(c("Format"), Kind::Act); // a menu of every word processor
        assert_eq!(c("Sign in"), Kind::Act);
        assert_eq!(c("Resend later is off"), Kind::Act);
    }

    #[test]
    fn a_yes_means_what_was_asked() {
        let all = [e(Role::Text, "Delete 3 files permanently?"), e(Role::Button, "OK"), e(Role::Button, "Cancel")];
        assert_eq!(click(Some(&all[1]), "OK", &w("Files"), &all), Kind::Delete);
        assert_eq!(click(Some(&all[2]), "Cancel", &w("Files"), &all), Kind::Act);
        let mut far = all.to_vec();
        far[1].rect.y = 700; // a page that speaks of deleting somewhere at its top
        assert_eq!(click(Some(&far[1]), "OK", &w("Files"), &far), Kind::Act);
    }

    #[test]
    fn terminals_passwords_and_keys() {
        assert_eq!(click(None, "x", &w("WindowsTerminal.exe"), &[]), Kind::System);
        assert_eq!(click(None, "x", &w("xfce4-terminal"), &[]), Kind::System);
        assert_eq!(write(Some(&Element { secret: true, ..e(Role::Field, "x") }), "x", &w("a")), Kind::Secret);
        assert_eq!(write(Some(&e(Role::Field, "كلمة المرور")), "", &w("a")), Kind::Secret);
        assert_eq!(press("Delete", Some(&w("Files")), None), Kind::Delete);
        assert_eq!(press("Del", Some(&w("Files")), None), Kind::Delete, "the short name of the same key");
        assert_eq!(press("Delete", Some(&w("a")), Some(&e(Role::Field, "Name"))), Kind::Act);
        assert_eq!(press("Enter", Some(&w("a")), Some(&e(Role::Button, "Delete"))), Kind::Delete);
        assert_eq!(open("powershell.exe"), Kind::System);
        assert_eq!(open("/usr/bin/bash"), Kind::System);
        assert_eq!(open("python3"), Kind::System);
        assert_eq!(open("notepad"), Kind::Open);
        assert_eq!(open_file("https://example.com/setup.sh"), Kind::Open);
        assert_eq!(open_file("C:\\Users\\a\\x.bat"), Kind::System);
        assert_eq!(open_file("file:///tmp/x.desktop"), Kind::System);
        assert_eq!(open_file("ms-settings:privacy"), Kind::System);
        assert_eq!(open_file("notes.txt"), Kind::Open);
    }
}
