//! From words to a place: "the Save button", "2nd Open link", "خانة الاسم".

use crate::screen::{Element, Role};

/// Small letters; Arabic without its marks and with one form for each letter.
pub fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{6d6}'..='\u{6ed}' | '\u{640}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => o.push('ا'),
            'ى' | 'ی' | 'ئ' => o.push('ي'),
            'ة' => o.push('ه'),
            'ؤ' => o.push('و'),
            'ک' => o.push('ك'),
            c if c.is_alphanumeric() || matches!(c, '+' | '%' | '$' | '#' | '@' | '&' | '.' | '/' | '-') => o.push(c),
            _ => o.push(' '),
        }
    }
    o.split_whitespace().map(|w| w.trim_matches('.')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

const KINDS: &[(&str, &[Role])] = &[
    ("button", &[Role::Button]),
    ("link", &[Role::Link]),
    ("field", &[Role::Field, Role::List]),
    ("textbox", &[Role::Field]),
    ("input", &[Role::Field]),
    ("checkbox", &[Role::Check]),
    ("box", &[Role::Check, Role::Field]),
    ("radio", &[Role::Radio]),
    ("tab", &[Role::Tab]),
    ("menu", &[Role::Menu]),
    ("list", &[Role::List]),
    ("dropdown", &[Role::List]),
    ("slider", &[Role::Slider]),
    ("cell", &[Role::Cell]),
    ("option", &[Role::Item, Role::Radio]),
    ("item", &[Role::Item, Role::Menu]),
    ("icon", &[Role::Button, Role::Image, Role::Item]),
    ("زر", &[Role::Button]),
    ("رابط", &[Role::Link]),
    ("حقل", &[Role::Field, Role::List]),
    ("خانه", &[Role::Field, Role::Check]),
    ("مربع", &[Role::Check, Role::Field]),
    ("تبويب", &[Role::Tab]),
    ("قائمه", &[Role::List, Role::Menu]),
];

/// What the words ask for: a name, perhaps a kind, perhaps which one.
struct Asked<'a> {
    name: String,
    whole: String,
    kind: Option<&'a [Role]>,
    nth: Option<usize>,
}

/// Signs that say the same: a "×" may be written "*" on the button.
fn sign(t: &str) -> Option<&'static str> {
    const SIGNS: &[(&str, &[&str])] = &[("*", &["*", "×", "✕", "∗"]), ("/", &["/", "÷", "∕"]), ("-", &["-", "−", "–"]), ("+", &["+", "＋"]), ("=", &["=", "＝"]), ("<", &["<", "‹", "◀", "←"]), (">", &[">", "›", "▶", "→"]), ("(", &["("]), (")", &[")"]), ("?", &["?", "؟"]), ("!", &["!"]), ("...", &["...", "…", "⋮", "⋯"]), ("√", &["√"]), ("±", &["±", "+/-"])];
    SIGNS.iter().find(|s| s.1.contains(&t.trim())).map(|s| s.0)
}

/// As the screen is told: "[Save]", "<Open>", "≡ File". Whoever repeats it that way means the same.
fn bare(t: &str) -> &str {
    let t = t.trim();
    for (a, b) in [('[', ']'), ('<', '>'), ('|', '|')] {
        if let Some(x) = t.strip_prefix(a).and_then(|x| x.strip_suffix(b)).filter(|x| !x.trim().is_empty() && !x.contains(b)) {
            return x.trim();
        }
    }
    t.strip_prefix('≡').map_or(t, str::trim)
}

fn read(target: &str) -> Asked<'static> {
    let whole = plain(target);
    let mut w: Vec<&str> = whole.split(' ').collect();
    if w.len() > 1 && w[0] == "the" {
        w.remove(0);
    }
    let mut nth = None;
    if w.len() > 1 {
        let n = match w[0] {
            "first" | "1st" => Some(1),
            "second" | "2nd" => Some(2),
            "third" | "3rd" => Some(3),
            x => x.strip_suffix("th").and_then(|d| d.parse().ok()),
        };
        if let Some(n) = n {
            nth = Some(n);
            w.remove(0);
        }
    }
    let mut kind = None;
    let of = |x: &str| KINDS.iter().find(|k| k.0 == x).map(|k| k.1);
    if let Some(k) = of(w[w.len() - 1]) {
        kind = Some(k);
        w.pop();
    } else if w.len() > 1 && let Some(k) = of(w[0]) {
        kind = Some(k);
        w.remove(0);
    }
    Asked { name: w.join(" "), whole, kind, nth }
}

fn words_in(needle: &str, hay: &str) -> bool {
    let h: Vec<&str> = hay.split(' ').collect();
    needle.split(' ').all(|n| h.contains(&n))
}

fn likeness(a: &Asked, e: &Element) -> i32 {
    // "unnamed field" is what the screen calls it
    if a.name == "unnamed" && e.name.trim().is_empty() && a.kind.is_some_and(|k| k.contains(&e.role)) {
        return 100;
    }
    let n = plain(&e.name);
    let fit = |want: &str| -> i32 {
        if want.is_empty() || n.is_empty() {
            0
        } else if n == want {
            100
        } else if n.starts_with(&format!("{want} ")) {
            84
        } else if format!(" {n} ").contains(&format!(" {want} ")) {
            76
        } else if words_in(want, &n) {
            66
        } else if want.chars().count() > 3 && n.contains(want) {
            58
        } else {
            0
        }
    };
    // "Send button" may be the whole name, too
    let mut s = fit(&a.name).max(if a.kind.is_some() && fit(&a.whole) == 100 { 100 } else { 0 });
    if a.name.is_empty() && a.kind.is_some_and(|k| k.contains(&e.role)) {
        s = 60;
    }
    if s == 0 {
        return 0;
    }
    if let Some(k) = a.kind {
        s += if k.contains(&e.role) { 12 } else { -22 };
    } else if !e.role.acts() {
        s -= 9;
    }
    if !e.enabled {
        s -= 6;
    }
    s
}

pub enum Found {
    One(usize),
    None(Vec<String>),
    Several(Vec<String>),
}

/// `only`: kinds that make sense for this step; empty: all.
pub fn find(target: &str, es: &[Element], only: &[Role]) -> Found {
    let raw = target.trim();
    let target = bare(raw);
    if let Some(s) = sign(target) {
        let hit: Vec<usize> = es.iter().enumerate().filter(|(_, e)| e.role.acts() && (only.is_empty() || only.contains(&e.role)) && sign(&e.name) == Some(s)).map(|p| p.0).collect();
        return match hit[..] {
            [] => Found::None(vec![]),
            [i] => Found::One(i),
            _ => Found::Several(hit.iter().take(6).map(|&i| { let (x, y) = es[i].rect.middle(); format!("{} at [{x},{y}]", es[i].text()) }).collect()),
        };
    }
    let a = read(target);
    let mut v: Vec<(i32, usize)> = es
        .iter()
        .enumerate()
        .filter(|(_, e)| only.is_empty() || only.contains(&e.role))
        .map(|(i, e)| (likeness(&a, e), i))
        .filter(|p| p.0 >= 50)
        .collect();
    v.sort_by_key(|&(s, i)| (-s, es[i].rect.y, es[i].rect.x));
    if v.is_empty() {
        let first: Vec<&str> = a.name.split(' ').filter(|w| w.chars().count() > 2).collect();
        let near = es.iter().filter(|e| e.role.acts() && { let n = plain(&e.name); first.iter().any(|w| n.contains(w)) }).take(6).map(|e| e.text()).collect();
        return Found::None(near);
    }
    let best = v[0].0;
    let mut top: Vec<usize> = v.iter().filter(|p| p.0 == best).map(|p| p.1).collect();
    if let Some(n) = a.nth {
        // counted from top to bottom among all that fit
        let mut all: Vec<usize> = v.iter().filter(|p| p.0 > best - 20).map(|p| p.1).collect();
        all.sort_by_key(|&i| (es[i].away(), es[i].rect.y / 8, es[i].rect.x)); // what can be seen is counted first
        return match all.get(n - 1) {
            Some(&i) => Found::One(i),
            None => Found::None(all.iter().map(|&i| es[i].text()).collect()),
        };
    }
    // of two with one name the one that can be seen is meant
    if top.iter().any(|&i| !es[i].away()) {
        top.retain(|&i| !es[i].away());
    }
    // the same thing told twice, one inside the other, is one thing
    let (first, keep) = (top[0], es[top[0]].rect);
    top.retain(|&i| i == first || !(keep.holds(es[i].rect.middle()) || es[i].rect.holds(keep.middle())));
    if top.len() == 1 {
        return Found::One(top[0]);
    }
    // "≡ Player" is the menu and not the box of the same name: said the way the screen is told, it is clear
    if let [i] = top.iter().copied().filter(|&i| raw != target && es[i].text().starts_with(raw)).collect::<Vec<_>>()[..] {
        return Found::One(i);
    }
    Found::Several(top.iter().take(6).map(|&i| { let (x, y) = es[i].rect.middle(); format!("{} at [{x},{y}]", es[i].text()) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Rect;

    fn e(role: Role, name: &str, x: i32, y: i32) -> Element {
        Element { role, name: name.into(), value: String::new(), rect: Rect { x, y, w: 80, h: 20 }, on: None, selected: false, focused: false, enabled: true, secret: false, page: None, node: Default::default() }
    }

    fn one(t: &str, es: &[Element]) -> Option<usize> {
        match find(t, es, &[]) {
            Found::One(i) => Some(i),
            _ => None,
        }
    }

    #[test]
    fn names_kinds_and_order() {
        let es = [e(Role::Text, "Save", 0, 0), e(Role::Button, "Save", 200, 0), e(Role::Button, "Save as…", 300, 0), e(Role::Link, "Open", 0, 50), e(Role::Link, "Open", 0, 90), e(Role::Field, "Full name", 0, 150)];
        assert_eq!(one("the Save button", &es), Some(1));
        assert_eq!(one("Save", &es), Some(1));
        assert_eq!(one("save as", &es), Some(2));
        assert_eq!(one("the 2nd Open link", &es), Some(4));
        assert_eq!(one("Full name field", &es), Some(5));
        assert!(matches!(find("Open", &es, &[]), Found::Several(_)));
        assert!(matches!(find("Print", &es, &[]), Found::None(_)));
    }

    #[test]
    fn what_can_be_seen_comes_first() {
        let page = Some(Rect { x: 0, y: 100, w: 800, h: 500 });
        let es = [Element { page, ..e(Role::Button, "Buy", 0, 40) }, Element { page, ..e(Role::Button, "Buy", 0, 300) }, Element { page, ..e(Role::Button, "Pens", 0, 1200) }];
        assert!(es[0].away() && !es[1].away() && es[2].away());
        assert_eq!(one("Buy", &es), Some(1));
        assert_eq!(one("1st Buy button", &es), Some(1));
        assert_eq!(one("Pens", &es), Some(2)); // scrolled away, and found all the same
        // what lies beside the page, such as a "skip" link far to the left, is not reached by scrolling
        assert!(!Rect { x: -900, y: 1200, w: 80, h: 20 }.off(&page.unwrap()));
        assert_eq!(Rect { x: 0, y: 0, w: 900, h: 300 }.and(&page.unwrap()), Rect { x: 0, y: 100, w: 800, h: 200 });
    }

    #[test]
    fn as_the_screen_tells_it() {
        let es = [e(Role::Button, "*", 0, 0), e(Role::Button, "=", 100, 0), e(Role::Field, "", 0, 50), e(Role::Button, "Save", 200, 0), e(Role::Text, "=", 0, 90)];
        for (t, i) in [("×", 0), ("[*]", 0), ("=", 1), ("unnamed field", 2), ("[Save]", 3), ("Save", 3)] {
            assert_eq!(one(t, &es), Some(i), "{t}");
        }
        assert_eq!(one("+", &es), None);
    }

    #[test]
    fn the_mark_tells_two_of_one_name_apart() {
        let es = [e(Role::Menu, "Player", 0, 0), e(Role::Check, "Player", 200, 0)];
        assert_eq!(one("≡ Player", &es), Some(0));
        assert!(matches!(find("Player", &es, &[]), Found::Several(_)));
        let two = [e(Role::Menu, "Player", 0, 0), e(Role::Menu, "Player", 200, 0)];
        assert!(matches!(find("≡ Player", &two, &[]), Found::Several(_)));
    }

    #[test]
    fn arabic() {
        let es = [e(Role::Button, "إرسال", 0, 0), e(Role::Field, "الاسم الكامل", 0, 50), e(Role::Check, "أوافق على الشروط", 0, 90)];
        assert_eq!(one("زر الارسال", &es), None); // not the same word: better to ask than to press
        assert_eq!(one("زر إرسال", &es), Some(0));
        assert_eq!(one("خانة الاسم الكامل", &es), Some(1));
        assert_eq!(one("اوافق على الشروط", &es), Some(2));
    }
}
