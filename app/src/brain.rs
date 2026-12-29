//! Pursues a goal by itself. The screen becomes a set of closed questions (which of these? shall this be ticked? which words
//! of the goal belong here? what is to be pressed next?), and one look of the model answers all of them, each with how sure it is.
//!
//! It never makes anything up: it picks. What the goal does not say is handed back as `needs`.

use crate::mind::{Answer, Question};
use hands::find::plain;
use hands::{Element, Hands, Quick, Rect, Role, Window};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub type Think<'a> = dyn FnMut(&str, &[Question]) -> Result<Vec<Answer>, String> + 'a;

const SURE: f32 = 0.6;
/// below this a move is a guess: the AI above knows more, and asking it costs one turn
const DOUBT: f32 = 0.45;
/// enough when the goal itself names the option that the model picks, or for going on to another page while something is still open
const NAMED: f32 = 0.35;
const SILENT: &str = "nothing: it stays as it is";
const LEAVE: &str = "leave it as it is";
/// for a question that has no answer yet: with LEAVE there the model guessed in three of 24 cases (tests/chosen.jsonl), with this in one
const UNTOLD: &str = "the goal does not say";
const REACHED: &str = "nothing more: the goal is reached";
const ELSEWHERE: &str = "none of these: it is done, or it is not on this screen";
const HELP: &str = "nothing here helps";
const UNSAID: &str = "something the goal does not say";
const EMPTY: &str = "nothing: it may stay empty";
const RIGHT: &str = "what stands there is right";
/// What a screen that asks again at once can want; the order counts in `live`. Of four wordings this one was understood best.
const WANTS: [&str; 7] = ["to press one thing", "to choose several things", "to drag things or to draw lines between them", "to double-click", "to right-click", "to press and hold", "to press all things in a certain order"];
const DONE: &str = "Which of these says that all of it is done, and goes on?";
const BY_ITSELF: &str = "none of them: it goes on by itself";
/// The model says which order it is; putting numbers in order is work for a machine, not for a guess.
const ORDERS: [&str; 4] = ["from the smallest to the largest number", "from the largest to the smallest number", "in the order of the alphabet, from A to Z", "in the order that lies in their meaning, such as time, size or rank"];

fn cut(t: &str, n: usize) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n { t } else { t.chars().take(n - 1).collect::<String>() + "…" }
}

/// Of two things that go together, is the first the one that is taken? They stand on two sides, such as files above and folders
/// below; `from` surely is taken. The sides are above and below or left and right, whichever keeps all the pairs apart equally.
fn side(at: &[(i32, i32)], pairs: &[(usize, usize)], from: usize) -> impl Fn(usize, usize) -> bool + use<> {
    let (at, one) = (at.to_vec(), pairs.iter().all(|p| p.0 == from || p.1 == from));
    let uneven = |d: fn((i32, i32), (i32, i32)) -> i32| {
        let v: Vec<i32> = pairs.iter().map(|&(i, j)| d(at[i], at[j]).abs()).collect();
        let (least, most) = (v.iter().min().copied().unwrap_or(0), v.iter().max().copied().unwrap_or(0));
        if least < 12 { i32::MAX } else { most - least }
    };
    let above = uneven(|a, b| a.1 - b.1) <= uneven(|a, b| a.0 - b.0);
    move |i, j| {
        if one {
            return i == from;
        }
        let far = |k: usize| if above { (at[k].1 - at[from].1).abs() } else { (at[k].0 - at[from].0).abs() };
        far(i) <= far(j)
    }
}

/// A screen on which things were dragged, and which they were.
type Stuck = Option<(String, HashSet<String>)>;

/// What is dragged to what, the surest first, each thing once. Is it the same screen as after the last time, then nothing of that
/// has moved: now the other way round.
fn onto(mut by: Vec<(usize, usize, f32)>, names: &[String], screen: &str, stuck: &mut Stuck) -> Vec<(usize, usize)> {
    match stuck.take().filter(|s| s.0 == screen) {
        Some((_, was)) if by.iter().filter(|x| was.contains(&names[x.0])).count() * 2 > by.len() => by.iter_mut().for_each(|x| *x = (x.1, x.0, x.2)),
        Some(_) => {}
        None => *stuck = Some((screen.into(), by.iter().map(|x| names[x.0].clone()).collect())),
    }
    by.sort_by(|x, y| y.2.total_cmp(&x.2));
    let (mut gone, mut goals, mut out) = (HashSet::new(), HashSet::new(), vec![]);
    for (i, j, _) in by {
        if !gone.contains(&i) && !gone.contains(&j) && !goals.contains(&i) {
            gone.insert(i);
            goals.insert(j);
            out.push((i, j));
        }
    }
    out
}

/// The button that says "done", if there is one; else a place that no name has. One number among many is none.
fn goes_on(names: &[String], a: &Answer) -> usize {
    let number = |i: usize| names.get(i).is_some_and(|n| count(n).is_some());
    if a.sure < 0.6 || number(a.pick) && (0..names.len()).filter(|&i| number(i)).count() > 1 { names.len() } else { a.pick }
}

/// "1,250", "٤٢" or "-3.5" as a number; nothing if it is something else.
fn count(t: &str) -> Option<f64> {
    let digit = |c: char| match c {
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        '٫' => '.',
        c => c,
    };
    t.trim().chars().filter(|c| !matches!(c, ',' | '٬' | ' ')).map(digit).collect::<String>().parse().ok().filter(|n: &f64| n.is_finite())
}

/// Which of many numbers a screen asks for. The model says which rule it is; to go by it is work for a machine, not for a guess.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    Every,
    Even,
    Odd,
    More(f64),
    Less(f64),
    From(f64),
    UpTo(f64),
    Of(f64),
    Between(f64, f64),
    Up,
    Down,
    Prime,
    Other,
}

impl Rule {
    /// What it could be, with the numbers that the screen names.
    fn all(told: &str) -> Vec<(String, Rule)> {
        let mut n: Vec<f64> = vec![];
        for l in told.lines() {
            let x: Vec<f64> = l.split_whitespace().filter_map(|x| count(x.trim_matches(|c: char| !c.is_numeric()))).collect();
            // "Round 3 of 26" only counts
            if x.len() * 3 < l.split_whitespace().count() {
                n.extend(x)
            }
        }
        let mut seen = vec![];
        n.retain(|x| !seen.contains(x) && { seen.push(*x); true });
        // the question itself mostly stands last
        let n = &n[n.len().saturating_sub(5)..];
        let mut o = vec![("every number, whichever it is".to_string(), Rule::Every), ("the even numbers".into(), Rule::Even), ("the odd numbers".into(), Rule::Odd)];
        for &x in n {
            o.extend([(format!("the numbers greater than {x}"), Rule::More(x)), (format!("the numbers smaller than {x}"), Rule::Less(x)), (format!("{x} and what is greater"), Rule::From(x)), (format!("{x} and what is smaller"), Rule::UpTo(x)), (format!("the multiples of {x}"), Rule::Of(x))]);
        }
        o.extend(n.windows(2).filter(|w| w[0] < w[1]).map(|w| (format!("the numbers from {} to {}", w[0], w[1]), Rule::Between(w[0], w[1]))));
        o.extend([("all of them in order, from the smallest to the largest".into(), Rule::Up), ("all of them in order, from the largest to the smallest".into(), Rule::Down), ("the prime numbers".into(), Rule::Prime)]);
        // with a name of their own they are told apart far better than as one "another kind" (36 of 42 instead of 28 of 38)
        o.extend(["the numbers with a certain digit in them", "the numbers that stand there more than once", "the answer to a question or to a sum", "numbers of another kind"].map(|x| (x.to_string(), Rule::Other)));
        o
    }

    fn fits(self, n: f64) -> bool {
        match self {
            Rule::Every | Rule::Up | Rule::Down => true,
            Rule::Even => n % 2. == 0.,
            Rule::Odd => (n % 2.).abs() == 1.,
            Rule::More(x) => n > x,
            Rule::Less(x) => n < x,
            Rule::From(x) => n >= x,
            Rule::UpTo(x) => n <= x,
            Rule::Of(x) => x != 0. && n % x == 0.,
            Rule::Between(a, b) => (a..=b).contains(&n),
            Rule::Prime => n >= 2. && n % 1. == 0. && (2..).map(f64::from).take_while(|d| d * d <= n).all(|d| n % d != 0.),
            Rule::Other => false,
        }
    }
}

/// The most likely order of `n` things: `two(i, j)` says how likely i comes before j, `next(i, j)` how likely j follows
/// directly after i (`n` for j: i is the last), `first(i)` how likely it all begins with i. Each of them alone is often
/// wrong; the order that fits all of them best mostly is not.
fn in_order(n: usize, two: impl Fn(usize, usize) -> f32, next: impl Fn(usize, usize) -> f32, first: impl Fn(usize) -> f32) -> Vec<usize> {
    let l = |p: f32| f64::from(p.max(1e-3)).ln();
    // the best way to have placed exactly these things (a set in bits) with this one last
    let mut best: HashMap<(usize, usize), (f64, Vec<usize>)> = (0..n).map(|i| ((1 << i, i), (l(first(i)), vec![i]))).collect();
    for set in 1usize..1 << n {
        for last in 0..n {
            let Some((s, way)) = best.get(&(set, last)).cloned() else { continue };
            for j in (0..n).filter(|j| set & (1 << j) == 0) {
                let mut s = s + l(next(last, j)) + way.iter().map(|&i| l(two(i, j))).sum::<f64>() * 2. / n as f64;
                let to = set | 1 << j;
                if to == (1 << n) - 1 {
                    s += l(next(j, n))
                }
                if best.get(&(to, j)).is_none_or(|b| b.0 < s) {
                    best.insert((to, j), (s, way.iter().copied().chain([j]).collect()));
                }
            }
        }
    }
    (0..n).filter_map(|i| best.remove(&((1 << n) - 1, i))).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1).unwrap_or_default()
}

/// Do these stand in two rows, or in two columns, and nothing besides? Then what belongs together stands on opposite sides.
fn two_sides(at: &[(i32, i32)]) -> Option<(Vec<usize>, Vec<usize>)> {
    let split = |d: fn(&(i32, i32)) -> i32| {
        let first = d(at.first()?);
        let near = |a: i32, b: i32| (a - b).abs() < 12;
        let (a, b): (Vec<usize>, Vec<usize>) = (0..at.len()).partition(|&i| near(d(&at[i]), first));
        (a.len() > 1 && b.len() > 1 && b.iter().all(|&i| near(d(&at[i]), d(&at[b[0]])))).then_some((a, b))
    };
    match (split(|p| p.1), split(|p| p.0)) {
        (Some(x), None) | (None, Some(x)) => Some(x),
        _ => None,
    }
}

/// What of the words on a screen could belong into this field: lines, their pieces, the ends of short pieces ("the name is Sara
/// Khalid" ends in what is meant) and single words. What names the field itself does not belong into it.
fn could_be(field: &str, lines: &[&str]) -> Vec<String> {
    let mut o: Vec<String> = vec![];
    for l in lines {
        o.push(l.trim().into());
        for p in l.split([',', ';', ':', '،', '؛']).flat_map(|p| p.split(". ")) {
            let w: Vec<&str> = p.split_whitespace().collect();
            if w.len() < 8 {
                o.extend((0..w.len()).map(|i| w[i..].join(" ")));
            }
            o.extend(w.iter().map(|x| x.to_string()));
        }
    }
    let o: Vec<String> = o.iter().map(|x| x.trim_end_matches(['.', ',', '؟', '?']).to_string()).filter(|x| !x.is_empty()).collect();
    let of = words(field);
    let rest: Vec<String> = o.iter().filter(|x| of.is_empty() || !words(x).iter().any(|w| of.contains(w))).cloned().collect();
    if rest.is_empty() { o } else { rest }
}

/// Are there two kinds of things by their size, such as files and folders, however many rows they stand in?
fn two_shapes(size: &[(i32, i32)]) -> Option<(Vec<usize>, Vec<usize>)> {
    let first = *size.first()?;
    let like = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() < 4 && (a.1 - b.1).abs() < 4;
    let (a, b): (Vec<usize>, Vec<usize>) = (0..size.len()).partition(|&i| like(size[i], first));
    (a.len() > 1 && b.len() > 1 && b.iter().all(|&i| like(size[i], size[b[0]]))).then_some((a, b))
}

/// The rows in which things stand, from above to below, each from left to right.
fn rows(at: &[Rect]) -> Vec<Vec<usize>> {
    let mut by: Vec<usize> = (0..at.len()).collect();
    by.sort_by_key(|&i| at[i].middle().1);
    let mut rows: Vec<Vec<usize>> = vec![];
    for i in by {
        match rows.last_mut() {
            Some(r) if (at[r[0]].middle().1 - at[i].middle().1).abs() * 3 < at[i].h.min(at[r[0]].h) => r.push(i),
            _ => rows.push(vec![i]),
        }
    }
    for r in &mut rows {
        r.sort_by_key(|&i| at[i].middle().0)
    }
    rows
}

/// What a screen says, told line by line. Three rows and more with as many words in each are a table: there every row is
/// one line, and what stands in it twice counts twice.
fn said(es: &[&Element]) -> String {
    let mut words: Vec<&Element> = vec![];
    for e in es.iter().filter(|e| !e.name.trim().is_empty()) {
        // a cell and the words in it are the same thing twice
        if !words.iter().any(|w| w.name.trim() == e.name.trim() && (w.rect.holds(e.rect.middle()) || e.rect.holds(w.rect.middle()))) {
            words.push(e)
        }
    }
    let lines = rows(&words.iter().map(|e| e.rect).collect::<Vec<_>>());
    let mut table: Vec<&Vec<usize>> = vec![];
    for (k, r) in lines.iter().enumerate() {
        if r.len() > 1 && (k > 0 && lines[k - 1].len() == r.len() || lines.get(k + 1).is_some_and(|n| n.len() == r.len())) && table.first().is_none_or(|t| t.len() == r.len()) {
            table.push(r)
        }
    }
    if table.len() < 3 {
        table.clear()
    }
    let inside: HashSet<usize> = table.iter().flat_map(|r| r.iter().copied()).collect();
    let mut once = HashSet::new();
    let mut out: Vec<String> = words.iter().enumerate().filter(|(i, _)| !inside.contains(i)).map(|(_, e)| cut(&e.name, 300)).filter(|l| once.insert(l.clone())).collect();
    out.extend(table.iter().map(|r| r.iter().map(|&i| cut(&words[i].name, 100)).collect::<Vec<_>>().join(" | ")));
    out.join("\n")
}

const SIDES: [&str; 5] = ["the one directly above it", "the one directly below it", "the one directly to the right of it", "the one directly to the left of it", "that very one, or it does not matter where things stand"];

/// What stands directly above, below, right or left (0 to 3) of one of these things.
fn beside(at: &[Rect], from: usize, side: usize) -> Option<usize> {
    let rows = rows(at);
    let (r, k) = rows.iter().enumerate().find_map(|(r, l)| Some((r, l.iter().position(|&i| i == from)?)))?;
    match side {
        2 => rows[r].get(k + 1).copied(),
        3 => k.checked_sub(1).map(|k| rows[r][k]),
        _ => {
            let x = at[from].middle().0;
            let of = |l: &Vec<usize>| l.iter().copied().filter(|&i| at[i].x < at[from].x + at[from].w && at[from].x < at[i].x + at[i].w).min_by_key(|&i| (at[i].middle().0 - x).abs());
            if side == 0 { rows[..r].iter().rev().find_map(of) } else { rows[r + 1..].iter().find_map(of) }
        }
    }
}

/// "Press the button below Mail": the one thing that is named, and the one side. Nothing if it is not as plain as that.
fn placed_by(told: &str, names: &[String]) -> Option<(usize, usize)> {
    const TO: [&[&str]; 4] = [&["above", "over", "فوق"], &["below", "under", "beneath", "تحت", "اسفل"], &["right", "يمين", "اليمين"], &["left", "يسار", "اليسار"]];
    let l = words(told);
    let has = |n: &[String]| !n.is_empty() && l.windows(n.len()).any(|w| w == n);
    let mut named = (0..names.len()).filter(|&i| has(&words(&names[i])));
    let mut sides = (0..4).filter(|&k| TO[k].iter().any(|t| l.iter().any(|w| w == t)));
    match (named.next(), named.next(), sides.next(), sides.next()) {
        (Some(i), None, Some(k), None) => Some((i, k)),
        _ => None,
    }
}

/// Does a screen ask by where something stands? Then the model has to be told where things stand.
fn by_place(told: &str) -> bool {
    const PLACE: [&str; 36] = ["below", "above", "under", "beneath", "over", "left", "right", "beside", "next", "between", "row", "column", "top", "bottom", "corner", "middle", "تحت", "فوق", "يمين", "يسار", "اليمين", "اليسار", "لليمين", "لليسار", "بجانب", "جنب", "بين", "الصف", "صف", "العمود", "عمود", "اعلي", "اسفل", "الاعلي", "الاسفل", "الزاويه"];
    words(told).iter().any(|w| PLACE.contains(&w.as_str()))
}

/// A question that does not speak of an order is answered with one thing or several, never by pressing everything in turn.
fn in_turn(told: &str) -> bool {
    let t = plain(told);
    !told.contains(['?', '؟']) || ["order", "sort", "sequence", "one after", "ترتيب", "رتب", "تسلسل", "واحدا بعد"].iter().any(|w| t.contains(w))
}

/// How a screen asks, without what it asks about: "Press Video" and "Press Mail" want the same kind of thing.
fn manner(told: &str, names: &[String]) -> String {
    let about: HashSet<&str> = names.iter().flat_map(|n| n.split_whitespace()).collect();
    told.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty() && !about.contains(w) && !w.contains(char::is_numeric)).collect::<Vec<_>>().join(" ")
}

/// The frame of a browser is never what a goal is about.
fn frame(e: &Element, w: &Window) -> bool {
    let a = plain(&w.app);
    let t = plain(&w.title);
    let web = ["chrom", "edge", "firefox", "brave", "safari", "opera"].iter().any(|b| a.contains(b) || t.ends_with(b) || t.contains("google chrome"));
    // on macOS the menus belong to it, and it says what is in the page and what is not
    let around = cfg!(target_os = "macos") && e.page.is_none() && e.rect.y < w.rect.y + 80;
    web && e.rect.y < w.rect.y + 130 && (around || e.role == Role::Tab || ["minimize", "minimise", "maximize", "restore", "close", "tab search", "search tabs", "new tab", "view site information", "bookmark this tab", "you", "chromium", "google chrome", "reload", "side panel", "address and search bar", "back", "forward", "extensions"].contains(&plain(&e.name).as_str()))
}

/// What was read off the screen for one look.
#[derive(Default)]
struct View {
    text: String,
    /// what can be used, in the order of the text
    use_: Vec<Element>,
    /// the words that stand above each of them
    head: Vec<String>,
}

fn view(w: &Window, es: &[Element]) -> View {
    let mut v: Vec<&Element> = es.iter().filter(|e| (e.away() || !frame(e, w)) && e.page.is_none_or(|p| (e.rect.y - p.y).abs() < 4 * p.h) && !(e.in_sheet() && e.value.is_empty())).collect();
    v.sort_by_key(|e| e.rect.middle().1);
    let mut rows: Vec<Vec<&Element>> = vec![];
    for e in v {
        match rows.last_mut() {
            Some(r) if (r[0].rect.middle().1 - e.rect.middle().1).abs() < 9 => r.push(e),
            _ => rows.push(vec![e]),
        }
    }
    let (mut out, mut use_, mut head) = (String::new(), vec![], vec![]);
    let mut said = HashSet::new();
    let (mut last, mut closed): (Vec<String>, bool) = (vec![], true);
    for mut r in rows {
        r.sort_by_key(|e| e.rect.x);
        let mut words = vec![];
        for e in r {
            let name = cut(&e.name, if e.role.acts() { 90 } else { 160 });
            let fresh = !name.is_empty() && said.insert(plain(&name));
            if !e.role.acts() || !e.enabled {
                if fresh {
                    words.push(name.clone());
                    if std::mem::take(&mut closed) {
                        last.clear()
                    }
                    last.push(name);
                }
                continue;
            }
            closed = true;
            use_.push(e.clone());
            head.push(last[last.len().saturating_sub(3)..].join(" "));
            let n = use_.len();
            let before = if fresh && !name.is_empty() { format!("{name}: ") } else { String::new() };
            words.push(match e.role {
                Role::Check | Role::Radio => format!("{n} {} {name}", if e.on == Some(true) { "(x)" } else { "( )" }),
                Role::List => format!("{n} {before}[list] now: {}", cut(&e.value, 40)),
                Role::Field => format!("{n} {before}[{}]", if e.secret { "***".into() } else if e.value.trim().is_empty() { "empty field".into() } else { cut(&e.value, 200) }),
                Role::Link => format!("{n} <{name}>"),
                Role::Menu => format!("{n} /{name}/"),
                _ => format!("{n} [{name}]{}", if e.on == Some(true) || e.selected { "(on)" } else { "" }),
            });
        }
        if !words.is_empty() {
            out += &words.join("  ");
            out.push('\n');
        }
    }
    let mut text = format!("window: {}\n{out}", cut(&w.title, 90));
    if text.chars().count() > 9000 {
        text = text.chars().take(9000).collect::<String>() + "\n(there is more further down)"
    }
    View { text, use_, head }
}

/// The goal in its pieces, so that none is forgotten; never cut inside quotation marks.
fn parts(goal: &str, fine: bool) -> Vec<String> {
    let (mut out, mut now, mut inside) = (vec![], String::new(), false);
    let c: Vec<char> = goal.chars().collect();
    for (i, &x) in c.iter().enumerate() {
        match x {
            '"' | '“' | '”' | '«' | '»' => inside = !inside,
            '(' => inside = true,
            ')' => inside = false,
            _ => {}
        }
        let ends = c.get(i + 1).is_none_or(|n| n.is_whitespace());
        // "write it and save it as x" is two things; "one lamp and one book" is one: "one book" alone does not say what to do with it
        let link = !inside && fine && x == ' ' && {
            let rest: String = c[i..].iter().take(60).collect();
            let two = |r: &str| r.split_whitespace().nth(1).is_some_and(|w| ["it", "them", "the", "a", "an", "all", "this", "that", "my", "his", "her", "their"].contains(&w)) && !["the", "a", "an", "all"].iter().any(|b| r.trim_start().starts_with(&format!("{b} ")));
            rest.starts_with(" ثم ") || [" and ", " then "].iter().any(|b| rest.strip_prefix(b).is_some_and(two))
        };
        if link && now.split_whitespace().count() > 1 {
            out.push(std::mem::take(&mut now));
        } else if !inside && ends && matches!(x, ',' | ';' | '،' | '؛' | '.' | '!' | '?' | '؟' | ':') {
            out.push(std::mem::take(&mut now));
        } else {
            now.push(x)
        }
    }
    out.push(now);
    // "In the mouse settings, make it slower": where it is to be done is no piece of its own
    if fine && out.len() > 1 && ["In ", "On ", "With ", "في ", "على "].iter().any(|b| out[0].trim_start().starts_with(b)) {
        let place = out.remove(0);
        out[0] = format!("{place},{}", out[0]);
    }
    out.iter().map(|p| { let p = p.trim(); ["and then ", "And then ", "then ", "Then ", "and ", "And ", "ثم "].iter().find_map(|b| p.strip_prefix(b)).unwrap_or(p).to_string() }).filter(|p| !p.is_empty()).take(24).collect()
}

/// What could be written into a field without making it up.
fn phrases(goal: &str, with: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = with.values().map(word).collect();
    for (a, b) in [('"', '"'), ('“', '”'), ('«', '»')] {
        let mut rest = goal;
        while let Some(i) = rest.find(a) {
            let r = &rest[i + a.len_utf8()..];
            let Some(j) = r.find(b) else { break };
            out.push(r[..j].into());
            rest = &r[j + b.len_utf8()..];
        }
    }
    let given = out.len();
    // a path, a page or an e-mail address is a thing of its own
    let address = |x: &str| x.contains('@') || x.starts_with("http") || x.len() > 2 && (x.starts_with('/') || x.starts_with("~/") || x.contains(":\\"));
    for p in parts(goal, false) {
        let w: Vec<&str> = p.split_whitespace().collect();
        for (i, x) in w.iter().enumerate() {
            if address(x) || x.chars().all(|c| c.is_ascii_digit()) {
                out.push(x.to_string())
            }
            // what follows such a word is often the thing itself
            if ["is", "as", "to", "for", "from", "of", "in", "at", "on", "by", "called", "named", "titled", "has", "هو", "هي", "في", "الى", "إلى", "من", "باسم"].contains(x) {
                out.push(w[i + 1..].join(" "))
            }
            // numbers in groups, and names
            let run = |f: &dyn Fn(&str) -> bool| w[i..].iter().take_while(|x| f(x)).copied().collect::<Vec<_>>().join(" ");
            out.push(run(&|x| x.chars().all(|c| c.is_ascii_digit() || "+-()/.:".contains(c))));
            out.push(run(&|x| x.chars().next().is_some_and(char::is_uppercase)));
        }
        if w.len() < 7 {
            out.push(p)
        }
    }
    // "it as /home/a.txt" says no more than "/home/a.txt", and only takes away from its sureness
    let mut n = 0;
    out.retain(|t| {
        n += 1;
        n <= given || !t.split_whitespace().skip(1).any(address)
    });
    let mut seen = HashSet::new();
    out.into_iter().map(|t| t.trim_matches([' ', '"', '“', '”']).to_string()).filter(|t| !t.is_empty() && t.chars().count() < 200 && !t.contains('\n') && seen.insert(t.clone())).take(120).collect()
}

/// The programs that the goal could mean, of those that are installed. Whole names first ("Mouse and Touchpad"); a name that is
/// one word counts as it is written ("gedit") or with a capital letter; a capital word can stand for a longer name ("Chrome").
fn named(goal: &str, programs: &[String]) -> Vec<String> {
    let edge = |c: char| !c.is_alphanumeric();
    let words: Vec<&str> = goal.split_whitespace().map(|w| w.trim_matches(edge)).filter(|w| !w.is_empty()).collect();
    let all = format!(" {} ", words.iter().map(|w| plain(w)).collect::<Vec<_>>().join(" "));
    let big = |w: &str| w.chars().next().is_some_and(|c| c.is_uppercase() || !c.is_ascii());
    let mut out: Vec<String> = vec![];
    for p in programs {
        let n = plain(p);
        let whole = !n.is_empty() && all.contains(&format!(" {n} "));
        if whole && (n.contains(' ') || words.iter().any(|w| w == p || big(w) && plain(w) == n)) && !out.iter().any(|o| plain(o) == n) {
            out.push(p.clone())
        }
    }
    // "File Manager" is only a part of "Thunar File Manager"
    let full = out.clone();
    out.retain(|o| !full.iter().any(|f| f != o && format!(" {} ", plain(f)).contains(&format!(" {} ", plain(o)))));
    for (i, w) in words.iter().enumerate() {
        let w = plain(w);
        if i == 0 || !big(words[i]) || w.chars().count() < 3 || out.iter().any(|o| format!(" {} ", plain(o)).contains(&format!(" {w} "))) {
            continue;
        }
        if let Some(p) = programs.iter().filter(|p| format!(" {} ", plain(p)).contains(&format!(" {w} "))).min_by_key(|p| p.len()) {
            out.push(p.clone())
        }
    }
    out.truncate(12);
    out
}

/// Does the goal say that it is to be done in this program: "In the Keyboard settings", "in Geany", "افتح gedit"?
fn placed(goal: &str, program: &str) -> bool {
    let (g, p) = (words(goal), words(program));
    !p.is_empty()
        && (0..g.len()).filter(|&i| g[i..].starts_with(&p)).any(|i| {
            let before = g[..i].iter().rev().find(|w| !["the", "a", "my"].contains(&w.as_str()));
            before.is_some_and(|w| ["in", "with", "using", "open", "start", "launch", "في", "افتح", "شغل", "برنامج", "اعدادات"].contains(&w.as_str())) || g.get(i + p.len()).is_some_and(|w| ["settings", "preferences", "program", "app"].contains(&w.as_str()))
        })
}

fn shows_files(w: &Window) -> bool {
    ["thunar", "nautilus", "nemo", "caja", "dolphin", "pcmanfm", "explorer", "finder", "org.gnome.nautilus"].contains(&plain(&w.app).as_str())
}

/// The field of a file manager in which the open folder stands.
fn place_on_disk(e: &Element) -> bool {
    e.role == Role::Field && std::path::Path::new(e.value.trim()).is_absolute() && std::path::Path::new(e.value.trim()).is_dir()
}

/// What lies in this folder and is named in the goal.
fn inside(goal: &str, folder: &str) -> Vec<String> {
    let all = format!(" {} ", plain(goal));
    let mut out: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok()).filter(|n| !n.starts_with('.') && !plain(n).is_empty() && all.contains(&format!(" {} ", plain(n)))).collect();
    out.sort();
    out.truncate(12);
    out
}

fn shut(app: &str, ws: &[Window]) -> bool {
    !ws.iter().any(|w| plain(&w.app).contains(&plain(app)) || plain(&w.title).contains(&plain(app)))
}

/// "6 years of experience" says no more than "6" in a field called "Years of experience".
fn repeats(t: &str, label: &str) -> bool {
    let l = plain(label);
    let mut w = t.split_whitespace();
    w.next().is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())) && {
        let rest: Vec<String> = w.map(plain).collect();
        !rest.is_empty() && rest.iter().all(|r| l.split_whitespace().any(|x| x == r))
    }
}

fn word(v: &Value) -> String {
    v.as_str().map(String::from).unwrap_or(v.to_string())
}

/// Moves that close the work and are hard to take back: the goal is looked through once more before them.
fn closes(n: &str) -> bool {
    let n = format!(" {} ", plain(n));
    ["save", "send", "submit", "apply", "finish", "confirm", "order", "book", "publish", "post", "register", "sign up", "create account", "done", "حفظ", "ارسال", "ارسل", "تاكيد", "انهاء", "احجز", "تطبيق", "نشر", "تسجيل"].iter().any(|w| n.contains(&format!(" {w} ")))
}

/// How sure the model has to be to change what is set already: less if the goal has a word of it ("statistics"), nearly certain if
/// it has none. The words of the window's own title do not count: they are in every goal for this window.
fn bar(goal: &str, title: &str, about: &str) -> f32 {
    const EMPTY_WORDS: &[&str] = &["the", "and", "for", "with", "from", "that", "this", "when", "into", "all", "new", "use", "show", "set", "let", "enable", "then", "settings", "preferences", "options", "window", "close", "open", "opened", "change", "turn", "switch", "اعدادات", "النافذه", "اغلق", "افتح", "على", "هذا", "هذه", "الى", "التي"];
    let words = |s: &str| plain(s).split_whitespace().filter(|w| w.chars().count() > 2 && !EMPTY_WORDS.contains(w)).map(String::from).collect::<Vec<_>>();
    let kin = |a: &str, b: &str| a == b || a.chars().count() > 3 && b.chars().count() > 3 && (a.starts_with(b) || b.starts_with(a));
    let own = words(title);
    let goal: Vec<String> = words(goal).into_iter().filter(|g| !own.iter().any(|o| kin(o, g))).collect();
    if words(about).iter().any(|a| goal.iter().any(|g| kin(a, g))) { 0.7 } else { 0.96 }
}

/// Buttons that only lead to the next page of the same form.
fn onwards(n: &str) -> bool {
    ["continue", "next", "next step", "next page", "weiter", "suivant", "siguiente", "التالي", "متابعه", "استمرار"].contains(&words(n).join(" ").as_str())
}

/// Of the moves that close the work those that reach other people: here an open question is not passed over.
fn binds(n: &str) -> bool {
    closes(n) && !["save", "done", "finish", "حفظ", "انهاء"].iter().any(|w| format!(" {} ", plain(n)).contains(&format!(" {w} ")))
}

/// An empty field that keeps nothing from being sent: one that is there for some only, or one that the goal itself leaves empty.
fn may_stay_empty(goal: &str, label: &str) -> bool {
    const FOR_SOME: [&str; 21] = ["optional", "if any", "search", "cc", "bcc", "coupon", "promo", "voucher", "discount", "gift", "referral", "middle name", "address line 2", "اختياري", "ان وجد", "بحث", "نسخه", "كوبون", "قسيمه", "خصم", "هديه"];
    const EMPTY: [&str; 10] = ["empty", "blank", "leave out", "without", "no", "skip", "فارغ", "فاضي", "بدون", "اترك"];
    let words_of = |t: &str| format!(" {} ", words(t).join(" "));
    let (l, has) = (words_of(label), |t: &str, w: &str| t.contains(&format!(" {} ", words(w).join(" "))));
    if l.trim().is_empty() {
        return false;
    }
    // in one breath: "leave Phone empty", but not "no offers; fill in Phone"
    FOR_SOME.iter().any(|w| has(&l, w)) || goal.split([',', '.', ';', '،', '؛', '\n']).map(words_of).any(|g| g.contains(&l) && EMPTY.iter().any(|w| has(&g, w)))
}

/// What a list is set to: some tell it as their value, some as their name.
fn now_of<'a>(e: &'a Element, of: &[String]) -> &'a str {
    if e.value.is_empty() && of.contains(&e.name) { &e.name } else { &e.value }
}

/// What was handed over to be entered and has not been: neither its label nor its value is among what was given.
fn missing(with: &Map<String, Value>, given: &[(String, String)]) -> Vec<String> {
    with.iter()
        .filter(|(_, x)| x.is_string() || x.is_number())
        .filter(|(k, x)| {
            let (k, x) = (plain(k), plain(&word(x)));
            !x.is_empty() && !given.iter().any(|(label, value)| *label == k || value.contains(&x))
        })
        .map(|(k, _)| k.clone())
        .collect()
}

fn words(s: &str) -> Vec<String> {
    plain(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Is what stands at this place in the sentence spoken against?
fn against(clause: &[String], at: usize) -> bool {
    clause[at.saturating_sub(3)..at].iter().any(|w| ["not", "no", "without", "never", "don", "instead", "rather", "than", "except", "avoid", "from", "ليس", "بدون", "لا", "غير", "من"].contains(&w.as_str()))
}

fn clauses(goal: &str) -> Vec<Vec<String>> {
    goal.split(['.', ';', ',', '!', '?', '\n', '،', '؛', '؟']).map(words).filter(|c| !c.is_empty()).collect()
}

/// The only option that the goal names by a word of its own: "Standard, 3 days" for "choose standard delivery". Not one that it
/// speaks against, and none if two are named. And whether it stands right beside the words of the question: then nobody has to think.
fn says(goal: &str, head: &str, of: &[String]) -> Option<(usize, bool)> {
    let of: Vec<Vec<String>> = of.iter().map(|o| words(o)).collect();
    let head: Vec<String> = words(head).into_iter().filter(|w| w.chars().count() > 3).collect();
    let kin = |a: &str, b: &str| a == b || a.chars().count() > 3 && b.chars().count() > 3 && (a.starts_with(b) || b.starts_with(a));
    let goal = clauses(goal);
    let mut hits: Vec<(usize, bool)> = vec![];
    for (n, o) in of.iter().enumerate() {
        // its first word of its own is its name; "free" or "days" further on may belong to anything
        let Some(name) = o.iter().find(|w| w.chars().count() > 2 && w.chars().any(char::is_alphabetic) && !of.iter().enumerate().any(|(m, o)| m != n && o.contains(w))) else { continue };
        let at: Vec<bool> = goal.iter().flat_map(|c| c.iter().enumerate().filter(|(i, w)| *w == name && !against(c, *i)).map(|(i, _)| c[i.saturating_sub(4)..(i + 5).min(c.len())].iter().any(|w| w != name && head.iter().any(|h| kin(h, w))))).collect();
        if !at.is_empty() {
            hits.push((n, at.contains(&true)));
        }
    }
    if let [one] = hits[..] { Some(one) } else { None }
}

/// Of boxes that belong together those that the goal names in one breath: "about messages and offers only". One alone proves nothing.
fn listed(goal: &str, of: &[String]) -> Vec<usize> {
    let of: Vec<Vec<String>> = of.iter().map(|o| words(o)).collect();
    for c in clauses(goal) {
        if c.iter().any(|w| ["off", "not", "no", "without", "never", "don", "except", "untick", "remove", "stop", "disable", "بدون", "لا", "الغ", "اوقف", "عدا", "ليس"].contains(&w.as_str())) {
            continue;
        }
        let hits: Vec<usize> = (0..of.len()).filter(|&n| !of[n].is_empty() && c.windows(of[n].len()).any(|w| w == of[n])).collect();
        if hits.len() > 1 {
            return hits;
        }
    }
    vec![]
}

/// The options that were handed over under the very words of the question, {"City": "Riyadh"}: nothing to think about. "Part-time" is
/// "Part time", and "Arabic and English" are two. Nothing if one of them does not stand there.
fn handed(with: &Map<String, Value>, head: &str, of: &[String]) -> Option<Vec<usize>> {
    let norm = |t: &str| words(t).join(" ");
    let head = norm(head);
    if head.is_empty() {
        return None;
    }
    let x = with.iter().find(|(k, _)| norm(k) == head)?.1;
    let at = |t: &str| {
        let t = norm(t);
        let mut hits = (0..of.len()).filter(|&n| !t.is_empty() && norm(&of[n]) == t);
        hits.next().filter(|_| hits.next().is_none())
    };
    if let Some(all) = x.as_array() {
        return all.iter().map(|x| at(&word(x))).collect::<Option<Vec<_>>>().filter(|a| !a.is_empty());
    }
    let t = match x { Value::Bool(b) => if *b { "yes" } else { "no" }.to_string(), x => word(x) };
    at(&t).map(|n| vec![n]).or_else(|| t.replace(" and ", ",").replace(" & ", ",").replace('،', ",").split(',').map(at).collect::<Option<Vec<_>>>().filter(|a| a.len() > 1))
}

/// The boxes that the goal orders to be ticked in words of their own: "tick the box that the details are correct" for "I confirm that
/// these details are correct". Two words have to agree, and with no other box as many.
fn ordered(goal: &str, of: &[String]) -> Vec<usize> {
    let of: Vec<Vec<String>> = of.iter().map(|o| words(o)).collect();
    let mut out = vec![];
    for c in clauses(goal) {
        let is = |l: &[&str]| c.iter().any(|w| l.contains(&w.as_str()));
        if !is(&["tick", "check", "confirm", "accept", "agree", "اشر", "وافق", "اكد"]) || is(&["not", "no", "without", "never", "don", "untick", "uncheck", "empty", "unticked", "off", "except", "بدون", "لا", "عدا"]) {
            continue;
        }
        let own: Vec<&String> = c.iter().filter(|w| w.chars().count() > 3 && !["tick", "check", "that", "this", "these", "with", "accept"].contains(&w.as_str())).collect();
        let mut hits: Vec<(usize, usize)> = of.iter().enumerate().map(|(n, o)| (own.iter().filter(|w| o.contains(w)).count(), n)).collect();
        hits.sort_by(|a, b| b.cmp(a));
        if let Some(&(many, n)) = hits.first() && many > 1 && many * 2 >= own.len() && hits.get(1).is_none_or(|h| h.0 < many) {
            out.push(n);
        }
    }
    out
}

/// What a box is about: a short name needs the words above it, a long one speaks for itself.
fn known(head: &str, name: &str) -> String {
    if name.split_whitespace().count() > 2 { name.into() } else { format!("{head} {name}") }
}

/// The button of a small window that takes what was filled in: to be undone easily, unlike "Send".
fn keeps(n: &str) -> bool {
    let n = plain(n);
    ["save", "create", "ok", "حفظ", "انشاء", "موافق"].contains(&n.as_str())
}

/// Moves that throw away what has just been filled in.
fn undoes(n: &str) -> bool {
    let n = format!(" {} ", plain(n));
    ["cancel", "discard", "reset", "clear", "الغاء", "تجاهل", "مسح"].iter().any(|w| n.contains(&format!(" {w} ")))
}

/// "Remove Desk lamp" just after "Add to basket: Desk lamp": a step that takes back one of its own, though the goal speaks of no removing.
fn takes_back(goal: &str, step: &str, past: &[String]) -> bool {
    let away = |w: &String| ["remove", "delete", "undo", "حذف", "احذف", "ازاله", "ازل", "تراجع"].contains(&w.as_str());
    let name = |t: &str| words(t.split_once('"').map_or(t, |x| x.1));
    let (gone, thing): (Vec<String>, Vec<String>) = name(step).into_iter().partition(away);
    !gone.is_empty() && !thing.is_empty() && !words(goal).iter().any(away) && past.iter().filter(|p| !p.contains(": failed, ")).any(|p| { let p = name(p); !p.iter().any(away) && thing.iter().all(|w| p.contains(w)) })
}

fn blank(v: &str) -> bool {
    let v = plain(v);
    v.is_empty() || ["choose", "select", "pick", "please", "اختر"].iter().any(|b| v.starts_with(b)) || v.chars().all(|c| "-–—. …".contains(c))
}

enum What {
    One(Vec<usize>),
    Tick(usize),
    List(usize, Vec<String>),
    Write(usize, Vec<String>),
}

enum Move {
    Press(usize),
    Steps(String, Value),
}

pub struct Brain<'a> {
    /// the goal belongs to the window in front
    pub here: bool,
    pub hands: &'a mut Hands,
    pub think: &'a mut Think<'a>,
    /// told after every deed
    pub say: &'a dyn Fn(&str),
    /// pieces of the goal asked about in one look: more of them cost little on a graphics card and much on a processor
    pub ahead: usize,
    pub looks: u32,
    pub thought: u128,
}

impl Brain<'_> {
    /// The screen once it has come to rest.
    fn look(&self) -> Option<(Vec<Window>, Window, Vec<Element>)> {
        let sign = |v: &Option<(Vec<Window>, Window, Vec<Element>)>| v.as_ref().map(|(_, w, es)| (w.id, w.title.clone(), es.iter().map(|e| (e.name.clone(), e.rect.x, e.rect.y, e.enabled)).collect::<Vec<_>>()));
        let mut a = self.hands.front_view();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(60));
            let b = self.hands.front_view();
            let still = sign(&a) == sign(&b) && b.as_ref().is_some_and(|b| !b.2.is_empty());
            a = b;
            if still {
                break;
            }
        }
        a
    }

    /// Options that exclude each other: those that follow one another under the same words.
    fn groups(v: &View) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = vec![];
        for i in 0..v.use_.len() {
            if v.use_[i].role != Role::Radio {
                continue;
            }
            let joins = out.last().is_some_and(|g| {
                let j = *g.last().unwrap();
                j + 1 == i && (v.head[g[0]] == v.head[i] || (v.use_[i].rect.y - v.use_[j].rect.y).abs() < 60) && !g.iter().any(|&k| v.use_[k].name == v.use_[i].name)
            });
            if joins { out.last_mut().unwrap().push(i) } else { out.push(vec![i]) }
        }
        out
    }

    fn moves(&self, goal: &str, v: &View, ws: &[Window], w: &Window, with: &Map<String, Value>, used: &HashSet<String>, apps: &[String]) -> Vec<(String, Move)> {
        let mut out: Vec<(String, Move)> = vec![];
        let sheet = v.use_.iter().find(|e| e.role == Role::Field && !e.secret && e.rect.h > 110);
        if let Some(d) = sheet {
            for (k, t) in with {
                let t = word(t);
                let there = !d.value.is_empty() && d.value.contains(&t.chars().take(60).collect::<String>());
                if !used.contains(k) && !there && (t.contains(['\n', '\t']) || t.chars().count() > 25) {
                    out.push((format!("write \"{k}\" into this document"), Move::Steps(k.clone(), json!({"do": "type", "text": t}))));
                }
            }
            out.push(("save this document".into(), Move::Steps(String::new(), json!({"do": "key", "keys": "mod+s"}))));
        }
        // in a folder a thing is opened by two clicks, in a list one click chooses it
        let files = shows_files(w);
        // some of them do not tell what lies in the folder, but where they stand; and what is there the disk knows
        if let Some(e) = v.use_.iter().find(|e| files && place_on_disk(e)) {
            for n in inside(goal, e.value.trim()) {
                let path = std::path::Path::new(e.value.trim()).join(&n);
                out.push((format!("open \"{n}\""), Move::Steps(String::new(), json!({"do": "type", "at": [e.rect.middle().0, e.rect.middle().1], "clear": true, "text": path.to_string_lossy(), "enter": true}))));
            }
        }
        let mut rows = 0;
        for (i, e) in v.use_.iter().enumerate() {
            let (n, row) = (cut(&e.name, 80), matches!(e.role, Role::Item | Role::Cell));
            if e.name.trim().is_empty() || !row && !matches!(e.role, Role::Button | Role::Link | Role::Menu | Role::Tab) || e.in_sheet() || row && (rows > 80 || !n.chars().any(char::is_alphabetic)) {
                continue;
            }
            rows += row as usize;
            let (t, m) = if row && files {
                (format!("open \"{n}\""), Move::Steps(String::new(), json!({"do": "double_click", "at": [e.rect.middle().0, e.rect.middle().1]})))
            } else if e.role == Role::Cell {
                (format!("choose \"{n}\""), Move::Press(i))
            } else {
                (format!("press \"{n}\""), Move::Press(i))
            };
            if !(row && e.selected && !files) && !out.iter().any(|o| o.0 == t) {
                out.push((t, m));
            }
        }
        for o in ws.iter().filter(|o| o.id != w.id && !o.title.trim().is_empty()) {
            out.push((format!("go to the window \"{}\"", cut(&o.title, 60)), Move::Steps(String::new(), json!({"do": "window", "title": o.title}))));
        }
        out.truncate(200);
        for a in apps.iter().filter(|a| shut(a, ws)) {
            out.push((format!("open the program \"{a}\""), Move::Steps(String::new(), json!({"do": "open", "app": a}))));
        }
        out
    }

    /// Where has the goal to be done: here, in another window, or in a program that it names and that is not open yet?
    /// A name can also be a thing in a shop, so the model is asked. The screen it reads for this serves the next questions too.
    fn begin(&mut self, goal: &str, with: &Map<String, Value>, apps: &[String], past: &mut Vec<String>) -> Result<(), String> {
        let seen = self.look();
        let (ws, w, v) = match &seen { Some((ws, w, es)) => (&ws[..], Some(w), view(w, es)), None => (&[][..], None, View::default()) };
        let apps: Vec<&String> = apps.iter().filter(|a| shut(a, ws)).collect();
        let mut o: Vec<String> = w.iter().map(|w| format!("in the window that is open now: \"{}\"", cut(&w.title, 60))).collect();
        let here = o.len();
        let others: Vec<&Window> = ws.iter().filter(|x| w.is_none_or(|w| x.id != w.id) && !x.title.trim().is_empty()).take(20).collect();
        o.extend(others.iter().map(|x| format!("in the window \"{}\"", cut(&x.title, 60))));
        o.extend(apps.iter().map(|a| format!("in the program \"{a}\", which is not open yet")));
        if o.len() < 2 && here > 0 || o.is_empty() {
            return Ok(());
        }
        // the only one that is named, and named as the place: no window that happens to be open may be taken for it
        let place: Vec<&String> = apps.iter().copied().filter(|a| placed(goal, a)).collect();
        if let [one] = place[..] && !ws.iter().any(|x| format!(" {} ", plain(&x.title)).contains(&format!(" {} ", plain(one)))) {
            let t = format!("open the program \"{one}\"");
            let t = self.act(json!({"do": "open", "app": one}))?.map_or(t.clone(), |b| format!("{t}: failed, {}", cut(&b, 100)));
            (self.say)(&t);
            past.push(t);
            return Ok(());
        }
        let a = self.ask(&Self::state(goal, with, past, &v, ""), &[Question { ask: "In which program is the goal to be carried out?".into(), options: Some(o) }])?.remove(0);
        // a name of several words ("Window Manager") is hardly said by chance
        let long = a.pick.checked_sub(here + others.len()).and_then(|i| apps.get(i)).is_some_and(|a| a.contains(' ') && plain(goal).contains(&plain(a)));
        if a.sure < if long { 0.4 } else { 0.7 } || a.pick < here {
            return Ok(());
        }
        let i = a.pick - here;
        let (t, step) = match others.get(i) {
            Some(x) => (format!("go to the window \"{}\"", cut(&x.title, 60)), json!({"do": "window", "title": x.title})),
            None => (format!("open the program \"{}\"", apps[i - others.len()]), json!({"do": "open", "app": apps[i - others.len()]})),
        };
        let t = self.act(step)?.map_or(t.clone(), |b| format!("{t}: failed, {}", cut(&b, 100)));
        (self.say)(&t);
        past.push(t);
        Ok(())
    }

    /// What comes next, asked for the pieces of the goal that are still open, in their order.
    fn next(can: &[(String, Move)], open: &[&String]) -> Vec<Question> {
        let mut o: Vec<String> = can.iter().map(|c| c.0.clone()).collect();
        o.push(ELSEWHERE.into());
        if can.is_empty() { vec![] } else { open.iter().map(|p| Question { ask: format!("Which step carries out this piece of the goal: \"{}\"?", cut(p, 200)), options: Some(o.clone()) }).collect() }
    }

    /// The first piece that has a move here goes first. A move is made once for a piece: twice the same would be going in circles.
    fn choose(a: &[Answer], can: &[(String, Move)], open: &[&String], made: &HashSet<(String, String)>, served: &mut HashSet<String>, least: f32) -> Option<(Answer, String)> {
        for (x, p) in a.iter().zip(open) {
            if x.pick == can.len() && x.sure > 0.6 && made.iter().any(|m| m.0 == **p) {
                served.insert(p.to_string()); // it had its moves and wants no more
            }
        }
        for (x, p) in a.iter().zip(open) {
            if x.sure >= least && can.get(x.pick).is_some_and(|c| !made.contains(&(p.to_string(), c.0.clone()))) {
                return Some((Answer { pick: x.pick, sure: x.sure }, p.to_string()));
            }
        }
        None
    }

    fn state(goal: &str, with: &Map<String, Value>, past: &[String], v: &View, more: &str) -> String {
        let facts: String = with.iter().map(|(k, x)| format!("{k}: {}\n", word(x))).collect();
        let done = if past.is_empty() { String::new() } else { format!("Done so far: {}\n", past[past.len().saturating_sub(30)..].join("; ")) };
        format!("Goal: {goal}\n{facts}{done}Screen:\n{}{more}", v.text.trim_end())
    }

    fn onward(can: &[(String, Move)]) -> Question {
        let mut o: Vec<String> = can.iter().map(|c| c.0.clone()).collect();
        o.extend([REACHED.to_string(), HELP.to_string()]);
        Question { ask: "Everything on this screen that has to be filled in is filled in. What is to be done next to come closer to the goal?".into(), options: Some(o) }
    }

    fn ask(&mut self, state: &str, q: &[Question]) -> Result<Vec<Answer>, String> {
        if q.is_empty() {
            return Ok(vec![]);
        }
        let t = Instant::now();
        let r = (self.think)(state, q);
        self.thought += t.elapsed().as_millis();
        self.looks += 1;
        r
    }

    /// One step of the hands. Err: the person or the rules said no, so nothing goes on.
    fn act(&mut self, s: Value) -> Result<Option<String>, String> {
        let r = self.hands.run(&[s]);
        let x = &r["steps"][0];
        if x["ok"] == json!(true) {
            return Ok(None);
        }
        let why = x["why"].as_str().unwrap_or("it failed").to_string();
        if matches!(x["problem"].as_str(), Some("refused" | "stopped")) { Err(why) } else { Ok(Some(why)) }
    }

    /// A screen that asks again at once, such as a game: read, decide, act, and nothing in between. What belongs to one screen is
    /// decided in one look, be it one press or twenty, and then done in one go.
    /// It ends when nothing is left to press or to write in, or when the time is over.
    pub fn live(&mut self, goal: &str, seconds: f64) -> Value {
        let (t0, ms) = (Instant::now(), |t: Instant| (t.elapsed().as_micros() as f64 / 100.).round() / 10.);
        // the same words and the same things to press: the same screen, whatever is ticked on it
        let place = |v: &View| v.use_.iter().map(|e| e.name.as_str()).chain(v.text.lines().filter(|l| !l.contains('['))).collect::<Vec<_>>().join("\n");
        // all that stands there, wherever it stands: what moves about is still the same screen
        let all_of = |es: &[Element]| {
            let mut l: Vec<String> = es.iter().map(|e| format!("{:?} {} {} {:?}", e.role, e.name, e.value, e.on)).collect();
            l.sort();
            l.join("\n")
        };
        let (mut turns, mut did) = (vec![], vec![]);
        let (mut before, mut tried): (String, HashSet<String>) = Default::default();
        let mut since = Instant::now();
        // what stood there when several moves were made in one go, and when that was
        let mut old: Option<(HashSet<String>, Instant)> = None;
        self.hands.adrift = false;
        // where several were pressed and nothing was found that says "done": what is pressed there stays pressed
        let mut there: Option<String> = None;
        // one was pressed, stays marked, and the screen asks the same as before: it wants several
        let mut marked: Option<(String, String)> = None;
        // where all was dragged to its partner; the same screen again: nothing of it moved
        let mut stuck: Stuck = None;
        // what kind of thing a screen wants that asks in this manner
        let mut wants: HashMap<String, usize> = HashMap::new();
        // where things moved about
        let mut drifts: HashSet<String> = HashSet::new();
        let mut stood: Vec<Element> = vec![];
        // the screen on which something was done last, what kind of thing that was, and how often nothing came of it
        let (mut last, mut unsure): (Option<(String, usize)>, bool) = (None, false);
        let mut vain: HashMap<(String, usize), usize> = HashMap::new();
        // what the sliders were set to
        let mut set: HashMap<String, f64> = HashMap::new();
        let why = 'on: loop {
            if t0.elapsed().as_secs_f64() > seconds {
                break "the time is over".to_string();
            }
            if self.hands.halt.load(Ordering::Relaxed) {
                break "the person stopped it".into();
            }
            let t = Instant::now();
            let Some((w, es)) = self.hands.page_view() else { break "no window is open".into() };
            let v = view(&w, &es);
            // after several moves the screen goes through all that lies between: as long as nothing new stands there it is on its way
            if let Some((o, at)) = &old {
                if at.elapsed().as_millis() < 350 && es.iter().all(|e| o.contains(&e.name)) {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                old = None;
            }
            let now = all_of(&es);
            if now != before {
                // it may have been caught halfway through a change: only what stands there twice counts
                match self.hands.page_view() {
                    Some((_, es)) if all_of(&es) == now => {}
                    _ => continue,
                }
                (before, since) = (now, Instant::now());
                if there.as_ref().is_none_or(|t| *t != place(&v)) {
                    tried.clear();
                    there = None;
                }
            } else if !tried.is_empty() && since.elapsed().as_millis() < if self.hands.adrift { 250 } else { 1200 } {
                std::thread::sleep(Duration::from_millis(2)); // the answer to the last move is on its way
                continue;
            }
            // what moved away from under the mouse was not tried
            let moved = !tried.is_empty() && (self.hands.adrift || self.hands.drift(&stood));
            if moved {
                tried.clear()
            } else if let (false, Some((on, way))) = (tried.is_empty(), last.take()) && on == place(&v) {
                *vain.entry((on, way)).or_insert(0) += if unsure && way != 2 { 2 } else { 1 } // nothing came of it
            }
            if !tried.is_empty() && stuck.as_ref().is_some_and(|s| s.0 == place(&v)) {
                tried.clear() // once more, and then the other way round
            }
            let (fills, things): (Vec<&Element>, Vec<&Element>) = v.use_.iter().filter(|e| !e.secret && !matches!(e.role, Role::List | Role::Cell) && !tried.contains(&e.name)).partition(|e| matches!(e.role, Role::Field | Role::Slider));
            let words: Vec<&str> = es.iter().filter(|e| !e.role.acts() && !frame(e, &w)).map(|e| e.name.trim()).collect();
            // everything that is still to be filled in, each with what could go there: the lines of the screen, their pieces
            // and their single words, for a slider the numbers
            let mut fill: Vec<(&Element, Vec<String>)> = vec![];
            for f in fills.into_iter().filter(|e| if e.role == Role::Slider { set.get(&e.name).is_none_or(|n| count(&e.value) != Some(*n)) } else { e.value.trim().is_empty() }).take(12) {
                let o = if f.role == Role::Slider {
                    words.iter().flat_map(|l| l.split_whitespace()).map(|x| x.trim_matches(|c: char| !c.is_numeric()).to_string()).filter(|x| x.parse::<f64>().is_ok()).collect()
                } else {
                    could_be(&f.name, &words)
                };
                let mut seen = HashSet::new();
                let o: Vec<String> = o.into_iter().filter(|x| seen.insert(x.clone())).take(60).collect();
                if !o.is_empty() {
                    fill.push((f, o))
                }
            }
            let names: Vec<String> = things.iter().map(|e| e.name.clone()).collect();
            let read = ms(t);
            if fill.is_empty() && names.is_empty() {
                if since.elapsed().as_millis() > 1500 {
                    // all of it was tried and nothing came of it: from the beginning, in another way
                    if !tried.is_empty() && !vain.is_empty() && vain.values().sum::<usize>() < 2 * WANTS.len() {
                        tried.clear();
                        there = None;
                        since = Instant::now();
                        continue;
                    }
                    break String::new();
                }
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            // what can be pressed is told once, as the answers; where some of it is taken, as in a game on squares, its place counts
            let told: String = if es.iter().any(|e| e.role.acts() && !e.enabled) { v.text.clone() } else {
                said(&es.iter().filter(|e| !e.role.acts()).collect::<Vec<_>>())
            };
            // another screen may stand still again
            let kind = manner(&told, &v.use_.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            if moved {
                drifts.insert(kind.clone());
            }
            self.hands.adrift = drifts.contains(&kind);
            let mut state = format!("Goal: {goal}\nScreen:\n{}", told.trim_end());
            if things.len() > 2 && by_place(&told) {
                state += "\nThe buttons as they stand, from left to right:";
                for r in rows(&things.iter().map(|e| e.rect).collect::<Vec<_>>()) {
                    state += "\n";
                    state += &r.iter().map(|&i| cut(&names[i], 60)).collect::<Vec<_>>().join(" | ")
                }
            }
            let which = |ask: &str, o: &[String]| Question { ask: ask.into(), options: Some(o.to_vec()) };
            let t = Instant::now();
            let mut moves: Vec<(&Element, Quick, String)> = vec![];
            let mut next: Option<(&Element, Quick, String)> = None;
            if !fill.is_empty() {
                let mut q: Vec<Question> = fill.iter().map(|(f, o)| which(&format!("What does the screen want {} \"{}\"?", if f.role == Role::Slider { "set on the slider" } else { "written into the field" }, cut(&f.name, 100)), o)).collect();
                if !names.is_empty() {
                    q.push(which(DONE, &names.iter().cloned().chain([BY_ITSELF.to_string()]).collect::<Vec<_>>()));
                }
                let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => break e };
                next = a.get(fill.len()).and_then(|x| things.get(goes_on(&names, x))).map(|e| (*e, Quick::Click, format!("pressed \"{}\"", cut(&e.name, 40))));
                for (i, ((f, o), x)) in fill.iter().zip(&a).enumerate() {
                    let x = &o[x.pick];
                    moves.push((f, if f.role == Role::Slider {
                        let n = x.parse().unwrap_or(0.);
                        set.insert(f.name.clone(), n);
                        Quick::To(n)
                    } else {
                        Quick::Write(x, next.is_none() && i + 1 == fill.len()) // where no button takes it, Enter does
                    }, format!("wrote \"{}\"", cut(x, 40))));
                }
                moves.extend(next);
            } else {
                let mut q = vec![which("Which of these is to be pressed now?", &names)];
                let how = manner(&told, &names);
                if let Some((name, at)) = marked.take() && at == place(&v) && things.iter().any(|e| e.name == name && e.on == Some(true)) {
                    wants.insert(how.clone(), 1);
                }
                // what was done twice in vain is not what is wanted
                let here = place(&v);
                let mut could: Vec<usize> = (0..WANTS.len()).filter(|&k| (k != 6 || in_turn(&told)) && vain.get(&(here.clone(), k)).is_none_or(|n| *n < 2)).collect();
                if could.is_empty() {
                    vain.clear();
                    could = (0..WANTS.len()).collect()
                }
                let known = if names.len() > 1 { wants.get(&how).copied().filter(|k| could.contains(k)) } else { Some(0) };
                if known.is_none() {
                    q.push(which("What does the screen ask for?", &could.iter().map(|&k| WANTS[k].to_string()).collect::<Vec<_>>()));
                }
                // where things stand is reckoned, not guessed: the model says from which one, and to which side
                let from = (names.len() > 2 && by_place(&told)).then_some(q.len());
                if from.is_some() {
                    q.push(which("Which of these does the screen name, to say where the one that it wants stands?", &names));
                    q.push(which("The screen names one of these things. Which one is to be pressed?", &SIDES.map(String::from)));
                }
                let more = q.len();
                // many numbers: which of them it is, and what is pressed after them, is told in the same look
                let numbers: Vec<(usize, f64)> = names.iter().enumerate().filter_map(|(i, n)| Some((i, count(n)?))).collect();
                let mut others: Vec<usize> = (0..names.len()).filter(|&i| count(&names[i]).is_none()).collect();
                let rules = if known.is_none_or(|w| matches!(w, 1 | 6)) && numbers.len() > 4 && others.len() < 4 { Rule::all(&told) } else { vec![] };
                if !rules.is_empty() {
                    q.push(which("Which numbers does the screen ask for?", &rules.iter().map(|r| r.0.clone()).collect::<Vec<_>>()));
                    if !others.is_empty() {
                        q.push(which(DONE, &others.iter().map(|&i| names[i].clone()).chain([BY_ITSELF.to_string()]).collect::<Vec<_>>()));
                    }
                }
                let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => break e };
                let (mut one, asked) = (a[0].pick, known.is_none().then(|| Answer { pick: could[a[1].pick], sure: a[1].sure }));
                if let Some(k) = from
                    && let Some((i, side)) = if a[k + 1].pick == 4 { None } else { placed_by(&told, &names).or((a[k + 1].sure > SURE).then_some((a[k].pick, a[k + 1].pick))) }
                    && let Some(i) = beside(&things.iter().map(|e| e.rect).collect::<Vec<_>>(), i, side)
                {
                    one = i
                }
                // to hold it down or to press it twice is rare: that has to be surely meant
                // and where one thing is much surer than that there are several, it is one
                let single = |w: &Answer| w.sure < SURE && ((3..=5).contains(&w.pick) || a[0].sure > 0.88 || a[0].sure > SURE && w.sure < DOUBT && numbers.len() < 3);
                let way = known.or(asked.as_ref().map(|w| if single(w) { 0 } else { w.pick })).unwrap_or(0);
                last = Some((here, way));
                unsure = asked.as_ref().is_some_and(|w| w.sure < SURE);
                if let Some(x) = &asked && x.sure >= SURE {
                    wants.insert(how, way);
                }
                let rule = a.get(more).map_or((Rule::Other, 0.), |x| (rules[x.pick].1, x.sure));
                // a button that surely ends it speaks for several, too
                let ends = !others.is_empty() && a.last().is_some_and(|x| x.pick < others.len() && x.sure > 0.8);
                if rule.0 != Rule::Other && (matches!(way, 1 | 6) && rule.1 > 0.4 || way == 0 && asked.as_ref().is_some_and(|a| a.sure < SURE) && (rule.1 > SURE || rule.1 > DOUBT && ends)) {
                    let mut by: Vec<(usize, f64)> = numbers.into_iter().filter(|x| rule.0.fits(x.1) && (matches!(rule.0, Rule::Up | Rule::Down) || things[x.0].on != Some(true))).collect();
                    match rule.0 {
                        Rule::Up => by.sort_by(|a, b| a.1.total_cmp(&b.1)),
                        Rule::Down => by.sort_by(|a, b| b.1.total_cmp(&a.1)),
                        _ => {}
                    }
                    moves.extend(by.iter().map(|x| (things[x.0], Quick::Click, format!("pressed \"{}\"", cut(&names[x.0], 40)))));
                    others.push(names.len());
                    next = a.last().filter(|_| others.len() > 1).and_then(|x| things.get(others[x.pick])).map(|e| (*e, Quick::Click, format!("pressed \"{}\"", cut(&e.name, 40))));
                } else {
                let at: Vec<(i32, i32)> = things.iter().map(|e| e.rect.middle()).collect();
                // on two sides: each of the greater side is asked only about the other side, a quarter of the reading
                let sides = if way == 2 { two_shapes(&things.iter().map(|e| (e.rect.w, e.rect.h)).collect::<Vec<_>>()).or_else(|| two_sides(&at)).map(|(a, b)| if a.len() < b.len() { (b, a) } else { (a, b) }) } else { None };
                let mut paired = false;
                if let Some((here, over)) = &sides {
                    let o: Vec<String> = over.iter().map(|&j| names[j].clone()).chain(["with none of them".to_string()]).collect();
                    let mut q: Vec<Question> = here.iter().map(|&i| which(&format!("With which of these does \"{}\" go together?", cut(&names[i], 100)), &o)).collect();
                    q.push(which("Which of these is taken and dragged to another one?", &names));
                    let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => break e };
                    let (a, taken) = a.split_at(here.len());
                    let mut met = HashSet::new();
                    // as many on both sides: then every one has a partner of its own; if not, all is asked anew in full
                    paired = a.iter().all(|x| x.pick < over.len()) && (here.len() > over.len() || a.iter().all(|x| met.insert(x.pick)));
                    if paired {
                        // many onto few: mostly the many are dragged. As many on both sides: the model says which
                        let turned = here.len() == over.len() && over.contains(&taken[0].pick);
                        let by = here.iter().zip(a).map(|(&i, x)| if turned { (over[x.pick], i, x.sure) } else { (i, over[x.pick], x.sure) }).collect();
                        moves.extend(onto(by, &names, &place(&v), &mut stuck).into_iter().map(|(i, j)| (things[i], Quick::Onto(things[j]), format!("dragged \"{}\" to \"{}\"", cut(&names[i], 40), cut(&names[j], 40)))));
                    }
                }
                match way {
                    2 if paired => {}
                    // several, or dragged: each thing is asked about by itself, all in the same look
                    1 | 2 if names.len() <= 60 => {
                        let n = names.len();
                        let mut q: Vec<Question> = (0..n).map(|i| if way == 1 {
                            Question { ask: format!("Does \"{}\" fit what the screen asks for?", cut(&names[i], 100)), options: None }
                        } else {
                            let mut o: Vec<String> = names.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).collect();
                            o.push("with none of them".into());
                            which(&format!("With which of these does \"{}\" go together?", cut(&names[i], 100)), &o)
                        }).collect();
                        let mut o = names.clone();
                        o.push(BY_ITSELF.into());
                        q.push(which(DONE, &o));
                        q.push(if way == 1 {
                            which("Which of these does the screen ask for?", &["every single one, whatever is written on it", "only those that fit what is written on the screen"].map(String::from))
                        } else {
                            which("Which of these is taken and dragged to another one?", &names)
                        });
                        let there = names.iter().map(|x| cut(x, 100)).collect::<Vec<_>>().join(", ");
                        let a = match self.ask(&format!("{state}\nThere are: {there}"), &q) { Ok(a) => a, Err(e) => break e };
                        let last = goes_on(&names, &a[n]);
                        if way == 1 {
                            // each by itself says more than all at once: where some clearly do not fit and others clearly do, it is a choice
                            let mut each = (0..n).filter(|&i| i != last && a[i].sure > 0.7).map(|i| a[i].pick);
                            let mixed = each.clone().any(|x| x == 0) && each.any(|x| x == 1);
                            let every = a[n + 1].pick == 0 && a[n + 1].sure > 0.7 && !mixed || (0..n).all(|i| i == last || a[i].pick == 0); // nothing fits: then it is not a choice
                            moves.extend((0..n).filter(|&i| i != last && (every || a[i].pick == 1) && things[i].on != Some(true)).map(|i| (things[i], Quick::Click, format!("pressed \"{}\"", cut(&names[i], 40)))));
                        } else {
                            // what goes together is told by both; which of the two is dragged is told by where the one stands that
                            // surely is: the others of its kind stand on its side
                            let mut by: Vec<(usize, usize, f32)> = (0..n).filter(|&i| i != last && a[i].pick < n - 1).map(|i| (i, a[i].pick + usize::from(a[i].pick >= i), a[i].sure)).filter(|x| x.1 != last).collect();
                            let taken = side(&at, &by.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), a[n + 1].pick);
                            for x in &mut by {
                                if !taken(x.0, x.1) {
                                    *x = (x.1, x.0, x.2)
                                }
                            }
                            moves.extend(onto(by, &names, &place(&v), &mut stuck).into_iter().map(|(i, j)| (things[i], Quick::Onto(things[j]), format!("dragged \"{}\" to \"{}\"", cut(&names[i], 40), cut(&names[j], 40)))));
                        }
                        next = things.get(last).map(|e| (*e, Quick::Click, format!("pressed \"{}\"", cut(&names[last], 40))));
                    }
                    6 => {
                        let mut o = names.clone();
                        o.push(BY_ITSELF.into());
                        let q = [which("In which order?", &ORDERS.map(String::from)), which(DONE, &o)];
                        let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => break e };
                        let last = goes_on(&names, &a[1]);
                        let mine: Vec<usize> = (0..names.len()).filter(|&i| i != last).collect();
                        // words have no smallest number, and an alphabet that is not surely meant is mostly none
                        let order = match a[0].pick { 0 | 1 if mine.iter().any(|&i| count(&names[i]).is_none()) => 3, 2 if a[0].sure < 0.8 => 3, o => o };
                        let mut by: Vec<(f64, String, usize)> = (0..names.len()).filter(|&i| i != last).filter_map(|i| Some((if order < 2 { count(&names[i])? } else { 0. }, plain(&names[i]), i))).collect();
                        by.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                        if order == 1 {
                            by.reverse()
                        }
                        // an order that only their meaning gives: which of two comes first, what follows each, what it begins with
                        if order == 3 && (3..=8).contains(&mine.len()) {
                            let n = mine.len();
                            let o: Vec<String> = mine.iter().map(|&i| names[i].clone()).collect();
                            let two: Vec<(usize, usize)> = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).collect();
                            let mut q: Vec<Question> = (0..n).map(|i| which(&format!("What comes directly after \"{}\" in the order that the screen asks for?", cut(&o[i], 100)), &o.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).chain(["nothing: it is the last".to_string()]).collect::<Vec<_>>())).collect();
                            q.push(which("Which of these comes first in the order that the screen asks for?", &o));
                            q.extend(two.iter().map(|&(i, j)| which("Which of the two is to be pressed first?", &[o[i].clone(), o[j].clone()])));
                            // the things are not listed before the questions: the order of such a list was taken for the answer (11 of 24 right, without it 20)
                            let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => break e };
                            // what the model did not pick shares what is left
                            let of = |a: &Answer, k: usize, n: usize| if a.pick == k { a.sure } else { (1. - a.sure) / (n - 1) as f32 };
                            let way = in_order(n, |i, j| {
                                let x = &a[n + 1 + two.iter().position(|&t| t == (i.min(j), i.max(j))).unwrap_or(0)];
                                of(x, usize::from(i > j), 2)
                            }, |i, j| of(&a[i], j - usize::from(j > i), n), |i| of(&a[n], i, n));
                            by = way.iter().enumerate().map(|(k, &i)| (k as f64 - n as f64, String::new(), mine[i])).collect();
                        }
                        // more than that: one after the other, as the model sees it
                        if (order < 3 || by.first().is_some_and(|x| x.0 < 0.)) && by.len() > 1 {
                            moves.extend(by.iter().map(|x| (things[x.2], Quick::Click, format!("pressed \"{}\"", cut(&names[x.2], 40)))));
                            next = things.get(last).map(|e| (*e, Quick::Click, format!("pressed \"{}\"", cut(&names[last], 40))));
                        }
                    }
                    _ => {
                        let how = [Quick::Click, Quick::Click, Quick::Click, Quick::Double, Quick::Right, Quick::Hold][way];
                        moves.push((things[one], how, format!("pressed \"{}\"", cut(&names[one], 40))))
                    }
                }
                }
                if moves.len() > 1 && next.is_none() {
                    there = Some(place(&v));
                }
                moves.extend(next);
                if moves.is_empty() {
                    moves.push((things[one], Quick::Click, format!("pressed \"{}\"", cut(&names[one], 40))))
                }
            }
            if let [(e, Quick::Click, _)] = &moves[..] && e.role != Role::Radio && e.on == Some(false) {
                marked = Some((e.name.clone(), place(&v)))
            }
            let think = ms(t);
            // a slow machine may have thought about a screen that is long gone
            if think > 400. && self.hands.page_view().is_none_or(|(_, es)| all_of(&es) != before) {
                continue;
            }
            let t = Instant::now();
            let n = moves.len();
            if n > 1 {
                old = Some((es.iter().map(|e| e.name.clone()).collect(), t));
            }
            stood = es.clone();
            for (e, how, words) in moves {
                tried.insert(e.name.clone());
                let r = self.hands.quick(&w, e, &es, how);
                did.push(match &r { Ok(()) => words, Err((_, y)) => format!("could not: {words}: {y}") });
                if let Err((p, y)) = r && matches!(p, "refused" | "stopped") {
                    break 'on y;
                }
            }
            if self.hands.adrift {
                drifts.insert(kind);
            }
            since = Instant::now();
            if let Some(o) = &mut old {
                o.1 = since
            }
            turns.push(json!([read, think, ms(t), n]));
        };
        json!({"done": why.is_empty(), "why": why, "did": did, "turns": turns, "looks": self.looks})
    }

    /// `past` and `with` from an earlier call: it goes on where it was.
    pub fn pursue(&mut self, goal: &str, mut with: Map<String, Value>, mut past: Vec<String>, seconds: f64) -> Value {
        let t0 = Instant::now();
        let mut settled: HashSet<(String, String)> = HashSet::new();
        let mut used: HashSet<String> = HashSet::new();
        // the screen of the last move and that move; and the moves that changed nothing on this screen: they are not offered again
        let mut before = (String::new(), String::new());
        let mut idle: HashSet<String> = HashSet::new();
        let mut open_yet: Vec<String> = vec![];
        let mut finished: HashSet<String> = HashSet::new();
        let mut turns: HashMap<(String, String), u32> = HashMap::new();
        let mut wrote: HashMap<(String, String), (_, u32)> = HashMap::new();
        let mut needs: Vec<String> = vec![];
        // questions without an answer of which the goal says nothing: they matter only if something is sent off or nothing goes on
        let mut untold: BTreeSet<String> = BTreeSet::new();
        // label and value of everything that was entered or stood there already
        let mut given: Vec<(String, String)> = past.iter().filter(|p| !p.contains(": failed, ")).map(|p| (String::new(), plain(p))).collect();
        let (mut done, mut why) = (false, "stopped: too many screens".to_string());
        let began = past.len();
        // the window it was in last
        let mut worked_in: Option<Window> = None;
        // and all it was in: from the dialog of another program it comes back to its own
        let mut own: HashSet<u64> = HashSet::new();
        let steps = parts(goal, true);
        let pieces = steps.clone();
        let apps: Vec<String> = named(goal, &self.hands.desk.programs());
        // which moves were made for which piece; and the pieces that had a move and now want none
        let mut made: HashSet<(String, String)> = HashSet::new();
        let mut served: HashSet<String> = HashSet::new();
        // the AI has opened the right window already: then there is nothing to choose
        if !self.here && let Err(y) = self.begin(goal, &with, &apps, &mut past) {
            return json!({"done": false, "did": past[began..], "looks": self.looks, "why": y});
        }
        'all: for _ in 0..40 {
            if t0.elapsed().as_secs_f64() > seconds {
                why = "stopped: it took too long".into();
                break;
            }
            if self.hands.halt.load(Ordering::Relaxed) {
                why = "the person stopped it".into();
                break;
            }
            let mut seen = self.look();
            // a window needs a moment to close, a page to come: what looks like the screen before the move is looked at again
            let late = Instant::now() + Duration::from_millis(1000);
            while seen.as_ref().is_none_or(|(_, w, es)| view(w, es).text == before.0) && Instant::now() < late {
                std::thread::sleep(Duration::from_millis(30));
                seen = self.look();
            }
            let Some((ws, w, es_before)) = seen else { why = "no window is open".into(); break };
            let v = view(&w, &es_before);
            // its window has closed, and with it the program: what lies behind belongs to the person. What was done decides
            if past.len() > began && !own.contains(&w.id) && worked_in.is_some_and(|o: Window| !ws.iter().any(|x| x.id == o.id || x.pid == o.pid && x.app == o.app)) {
                let left: Vec<&String> = pieces.iter().filter(|p| !finished.contains(*p)).collect();
                let q: Vec<Question> = left.iter().map(|p| Question { ask: format!("Going by what was done so far: is this piece of the goal already carried out: \"{}\"?", cut(p, 160)), options: None }).collect();
                let a = match self.ask(&Self::state(goal, &with, &past, &View::default(), ""), &q) { Ok(a) => a, Err(e) => { why = e; break } };
                open_yet = a.iter().zip(&left).filter(|(a, _)| a.pick == 0 || a.sure < 0.6).map(|(_, p)| p.to_string()).collect();
                let lacks: Vec<String> = missing(&with, &given).into_iter().filter(|k| !used.contains(k)).collect();
                done = open_yet.is_empty() && lacks.is_empty();
                if done || apps.len() < 2 {
                    why = if done { String::new() } else { "its window has closed; look whether everything is done".into() };
                    open_yet.extend(lacks);
                    break;
                }
                open_yet.clear();
            }
            own.insert(w.id);
            worked_in = Some(w.clone());
            let mut can = self.moves(goal, &v, &ws, &w, &with, &used, &apps);
            if v.text != before.0 {
                idle.clear()
            } else if idle.insert(before.1.clone()) && idle.len() > 3 {
                why = format!("stuck: {} changed nothing", before.1);
                needs.extend(std::mem::take(&mut untold));
                break;
            }
            // and what was done twice on this very screen leads in circles
            let round = |m: &str| turns.get(&(v.text.clone(), m.to_string())).copied().unwrap_or(0) > 1;
            let filled_here = !undoes(goal) && wrote.values().any(|x| x.0 == w.id);
            can.retain(|c| !idle.contains(&c.0) && !round(&c.0) && !(filled_here && undoes(&c.0)) && !takes_back(goal, &c.0, &past));
            let key = |i: usize| (v.head[i].clone(), v.use_[i].name.clone());
            let about = |i: usize| if v.head[i].is_empty() { "this question".into() } else { format!("\"{}\"", cut(&v.head[i], 200)) };
            // 1. everything that this screen asks, and in the same look what comes after it
            let (mut qs, mut what) = (vec![], vec![]);
            let mut jobs: Vec<(usize, Value, String)> = vec![];
            // the goal without what is only to be written: "Standard Road 5" chooses nothing
            let bare = with.values().fold(goal.to_string(), |g, x| match x.as_str() { Some(x) if !x.trim().is_empty() => g.replace(x, " "), _ => g });
            for g in Self::groups(&v) {
                if settled.contains(&key(g[0])) {
                    continue;
                }
                let mut o: Vec<String> = g.iter().map(|&i| v.use_[i].name.clone()).collect();
                let told = handed(&with, &v.head[g[0]], &o).filter(|h| h.len() == 1).map(|h| (h[0], true));
                if let Some((n, true)) = told.or_else(|| says(&bare, &v.head[g[0]], &o)) {
                    settled.insert(key(g[0]));
                    if v.use_[g[n]].on != Some(true) {
                        jobs.push((g[n], json!(true), format!("chose \"{}\"", cut(&o[n], 50))));
                    }
                    continue;
                }
                o.push(if g.iter().any(|&i| v.use_[i].on == Some(true)) { LEAVE } else { UNTOLD }.into());
                qs.push(Question { ask: format!("The screen asks {} Which of the options is right for the goal?", about(g[0])), options: Some(o) });
                what.push(What::One(g));
            }
            let could = phrases(goal, &with);
            for (i, e) in v.use_.iter().enumerate() {
                // a window that was closed and opened again is empty again; in the same one, as after a search, it was emptied on purpose
                let lost = e.role == Role::Field && blank(&e.value) && wrote.get(&key(i)).is_some_and(|(id, n)| *id != w.id && *n < 3);
                if settled.contains(&key(i)) && !lost {
                    continue;
                }
                match e.role {
                    Role::Check => {
                        if e.on != Some(true) {
                            let all: Vec<usize> = (0..v.use_.len()).filter(|&j| v.use_[j].role == Role::Check).collect();
                            let of: Vec<String> = all.iter().map(|&j| v.use_[j].name.clone()).collect();
                            if ordered(&bare, &of).iter().any(|&n| all[n] == i) {
                                settled.insert(key(i));
                                jobs.push((i, json!(true), format!("ticked \"{}\"", cut(&e.name, 50))));
                                continue;
                            }
                        }
                        // short names belong to the words above them; a whole sentence speaks for itself, and what stands above it asks something else
                        let kin = v.use_.iter().enumerate().any(|(j, o)| j != i && o.role == Role::Check && v.head[j] == v.head[i]);
                        // a box of its own name, {"I agree": true}
                        if e.on != Some(true) && handed(&with, &e.name, &["yes".into(), "true".into(), "on".into()]).is_some() {
                            settled.insert(key(i));
                            jobs.push((i, json!(true), format!("ticked \"{}\"", cut(&e.name, 50))));
                            continue;
                        }
                        if kin && e.on != Some(true) {
                            let all: Vec<usize> = (0..v.use_.len()).filter(|&j| v.use_[j].role == Role::Check && v.head[j] == v.head[i]).collect();
                            let of: Vec<String> = all.iter().map(|&j| v.use_[j].name.clone()).collect();
                            let told = handed(&with, &v.head[i], &of);
                            if told.as_ref().is_some_and(|h| !h.iter().any(|&n| all[n] == i)) {
                                settled.insert(key(i)); // the others were named, this one was not
                                continue;
                            }
                            if told.is_some() || listed(&bare, &of).iter().any(|&n| all[n] == i) {
                                settled.insert(key(i));
                                jobs.push((i, json!(true), format!("ticked \"{}\"", cut(&e.name, 50))));
                                continue;
                            }
                        }
                        let under = if kin && !v.head[i].is_empty() && e.name.split_whitespace().count() < 5 { format!(" under \"{}\"", cut(&v.head[i], 120)) } else { String::new() };
                        // what is on already was wanted by someone: only a goal that speaks of it takes it away
                        qs.push(if e.on == Some(true) {
                            Question { ask: format!("The box \"{}\"{under} is ticked now. What does the goal say about it?", cut(&e.name, 120)), options: Some(vec![SILENT.into(), "it is to be off".into(), "it is to be on".into()]) }
                        } else {
                            Question { ask: format!("The screen has the box \"{}\"{under}. Should it be ticked to reach the goal?", cut(&e.name, 120)), options: None }
                        });
                        what.push(What::Tick(i));
                    }
                    Role::List => {
                        let c: Vec<String> = self.hands.desk.choices(e).into_iter().filter(|c| !blank(c)).take(200).collect();
                        let now = plain(if e.value.is_empty() { &e.name } else { &e.value });
                        // what stands under every list of files; whoever wants it otherwise says so
                        let dull = ["utf-8", "utf8", "unix/linux", "text files", "all files"].iter().any(|d| now.contains(d)) && !["encod", "ترميز", "format", "صيغة"].iter().any(|g| goal.to_lowercase().contains(g));
                        if c.len() < 2 || dull {
                            continue;
                        }
                        let about = if e.name.is_empty() || c.contains(&e.name) { &v.head[i] } else { &e.name };
                        let told = handed(&with, about, &c).filter(|h| h.len() == 1).map(|h| (h[0], true));
                        if let Some((n, true)) = told.or_else(|| says(&bare, about, &c)) {
                            settled.insert(key(i));
                            if plain(&c[n]) != now {
                                jobs.push((i, json!(c[n]), format!("chose \"{}\" in \"{}\"", cut(&c[n], 50), cut(about, 50))));
                            }
                            continue;
                        }
                        let mut o = c.clone();
                        o.push(if blank(now_of(e, &c)) { UNTOLD } else { LEAVE }.into());
                        qs.push(Question { ask: format!("The screen asks \"{}\". {} Which entry of the list is right for the goal?", cut(if e.name.is_empty() { &v.head[i] } else { &e.name }, 200), if blank(&e.value) { String::new() } else { format!(" Now it is \"{}\".", cut(&e.value, 60)) }), options: Some(o) });
                        what.push(What::List(i, c));
                    }
                    Role::Field if !e.secret && e.rect.h <= 110 && !(shows_files(&w) && place_on_disk(e)) => {
                        let label = if e.name.is_empty() { v.head[i].clone() } else { e.name.clone() };
                        let has = !e.value.trim().is_empty();
                        // handed over under this very name: nothing to think about
                        if !has && let Some(x) = with.iter().find(|(k, _)| plain(k) == plain(&label)) {
                            jobs.push((i, x.1.clone(), format!("wrote \"{}\" into \"{}\"", cut(&word(x.1), 50), cut(&label, 50))));
                            continue;
                        }
                        let could: Vec<String> = could.iter().filter(|t| !repeats(t, &label)).cloned().collect();
                        let mut o = could.clone();
                        o.extend(if has { vec![RIGHT.to_string()] } else { vec![UNSAID.to_string(), EMPTY.to_string()] });
                        let now = if has { format!(", where \"{}\" stands now?", cut(&e.value, 80)) } else { "?".into() };
                        qs.push(Question { ask: format!("What does the goal want written into the field \"{}\" of the window \"{}\"{now}", cut(&label, 160), cut(&w.title, 60)), options: Some(o) });
                        what.push(What::Write(i, could));
                    }
                    _ => {}
                }
            }
            let mut done_with = served.clone();
            let open: Vec<&String> = steps.iter().filter(|p| !served.contains(*p)).take(self.ahead).collect();
            let first = qs.len();
            // everything on this screen was handed over word for word: filled in first, looked at afterwards
            let blind = qs.is_empty() && !jobs.is_empty();
            if !blind {
                qs.extend(Self::next(&can, &open));
            }
            let a = match self.ask(&Self::state(goal, &with, &past, &v, ""), &qs) { Ok(a) => a, Err(e) => { why = e; break } };
            needs.clear();
            let mut a = a;
            let mut found = Self::choose(&a.split_off(first), &can, &open, &made, &mut done_with, 0.3);
            for (x, wh) in a.into_iter().zip(&what) {
                match wh {
                    What::One(g) => {
                        // real programs come with something chosen: what the goal does not clearly change stays
                        let chosen = g.iter().any(|&i| v.use_[i].on == Some(true));
                        let of: Vec<String> = g.iter().map(|&i| v.use_[i].name.clone()).collect();
                        let told = says(&bare, &v.head[g[0]], &of).map(|x| x.0);
                        let sure = if told == Some(x.pick) { NAMED } else { SURE };
                        let whole = format!("{} ({})", v.head[g[0]], of.join(" / "));
                        // the goal names one and the model picks another: neither is to be trusted
                        if x.sure < sure && !chosen || x.pick < g.len() && told.is_some_and(|t| t != x.pick) {
                            needs.push(whole);
                        } else {
                            if x.pick == g.len() && !chosen {
                                untold.insert(whole);
                            }
                            settled.insert(key(g[0]));
                            let least = |i: usize| if chosen { bar(goal, &w.title, &format!("{} {}", v.head[g[0]], v.use_[i].name)) } else { sure };
                            if let Some(&i) = g.get(x.pick).filter(|&&i| x.sure >= least(i) && v.use_[i].on != Some(true)) {
                                jobs.push((i, json!(true), format!("chose \"{}\"", cut(&v.use_[i].name, 50))));
                            }
                        }
                    }
                    What::Tick(i) => {
                        let was = v.use_[*i].on == Some(true);
                        let yes = if was { x.pick != 1 } else { x.pick == 1 };
                        if x.sure > 0.7 || was {
                            settled.insert(key(*i));
                            if Some(yes) != v.use_[*i].on && (!was || x.sure > bar(goal, &w.title, &known(&v.head[*i], &v.use_[*i].name))) {
                                jobs.push((*i, json!(yes), format!("{} \"{}\"", if yes { "ticked" } else { "unticked" }, cut(&v.use_[*i].name, 50))));
                            }
                        }
                    }
                    What::List(i, c) => {
                        let e = &v.use_[*i];
                        let now = now_of(e, c);
                        let sure = if says(&bare, &v.use_[*i].name, c).map(|x| x.0) == Some(x.pick) { NAMED } else { SURE };
                        let whole = format!("{} ({})", v.use_[*i].name, c.iter().take(30).cloned().collect::<Vec<_>>().join(" / "));
                        if x.sure < sure && blank(now) {
                            needs.push(whole);
                        } else {
                            if x.pick == c.len() && blank(now) {
                                untold.insert(whole);
                            }
                            settled.insert(key(*i));
                            let least = |t: &str| if blank(now) { sure } else { bar(goal, &w.title, &format!("{} {} {t}", v.head[*i], e.name)) };
                            if let Some(t) = c.get(x.pick).filter(|t| x.sure >= least(t) && plain(t) != plain(now)) {
                                jobs.push((*i, json!(t), format!("chose \"{t}\" in \"{}\"", cut(&v.use_[*i].name, 50))));
                            }
                        }
                    }
                    What::Write(i, c) => {
                        let e = &v.use_[*i];
                        let has = !e.value.trim().is_empty();
                        match c.get(x.pick) {
                            // what was handed over word for word needs less proof than what was read out of the goal
                            Some(t) if x.sure >= if with.values().any(|v| word(v) == *t) { DOUBT } else { SURE } => {
                                settled.insert(key(*i));
                                // over what stands there already only when surely meant, and never with what already found its place
                                let over = has && t.trim() != e.value.trim();
                                let spent = past[began..].iter().any(|d| d.starts_with(&format!("wrote \"{}\" into", cut(t, 50))));
                                if t.trim() != e.value.trim() && !(over && (x.sure < 0.8 || spent)) {
                                    jobs.push((*i, json!(t), format!("wrote \"{}\" into \"{}\"", cut(t, 50), cut(&e.name, 50))));
                                }
                            }
                            _ if has => {}
                            // the goal says nothing of it. In the settings of a program it stays as it is; before something is sent off
                            // the person is asked
                            None => {
                                settled.insert(key(*i));
                                let label = if e.name.is_empty() { v.head[*i].clone() } else { e.name.clone() };
                                // "it may stay empty" is only the model's opinion: of a form for which values were handed over, one is lacking
                                let lightly = x.pick == c.len() + 1 && x.sure >= SURE && with.len() < 2;
                                if !lightly && !may_stay_empty(goal, &label) {
                                    untold.insert(label);
                                }
                            }
                            _ => needs.push(if e.name.is_empty() { v.head[*i].clone() } else { e.name.clone() }),
                        }
                    }
                }
            }
            // 2. the hands: all of it in one go
            let filled = !jobs.is_empty();
            let mut sure_way = None;
            for (i, want, words) in jobs {
                let r = self.hands.give(&w, &v.use_[i], &want);
                let bad = match r {
                    Err((p, y)) if matches!(p, "refused" | "stopped") => { why = y; break 'all }
                    Err((_, y)) => { settled.remove(&key(i)); Some(y) }
                    Ok(()) => {
                        let e = &v.use_[i];
                        let value = if matches!(e.role, Role::Field | Role::List) { word(&want) } else { e.name.clone() };
                        given.push((plain(if matches!(e.role, Role::Field | Role::List) && !e.name.is_empty() { &e.name } else { &v.head[i] }), plain(&value)));
                        if v.use_[i].role == Role::Field {
                            let n = wrote.get(&key(i)).map_or(0, |x| x.1);
                            wrote.insert(key(i), (w.id, n + 1));
                        }
                        None
                    }
                };
                let t = bad.map_or(words.clone(), |b| format!("{words}: failed, {}", cut(&b, 100)));
                (self.say)(&t);
                past.push(t);
            }
            if !needs.is_empty() {
                needs.sort();
                needs.dedup();
                why = "only you can know what is in `needs`".into();
                break;
            }
            // 3. the move after it. Sure enough before the filling: no second look
            let (v, w, can) = if filled {
                let Some((mut ws, mut w, mut es)) = self.look() else { why = "the window is gone".into(); break };
                // "Save" often wakes up only a moment after the name has been written
                let late = Instant::now() + Duration::from_millis(750);
                while es.iter().any(|e| e.role == Role::Button && !e.enabled && closes(&e.name)) && Instant::now() < late {
                    std::thread::sleep(Duration::from_millis(30));
                    if let Some(n) = self.look() {
                        (ws, w, es) = n
                    }
                }
                let n = view(&w, &es);
                let mut c = self.moves(goal, &n, &ws, &w, &with, &used, &apps);
                if !undoes(goal) {
                    c.retain(|m| !undoes(&m.0))
                }
                c.retain(|m| !takes_back(goal, &m.0, &past));
                // the filling has woken the button that keeps it: that is the way on
                let asleep = |e: &Element| e.role == Role::Button && !e.enabled && keeps(&e.name);
                let woken: Vec<usize> = c.iter().enumerate().filter(|(_, m)| matches!(m.1, Move::Press(i) if n.use_[i].role == Role::Button && keeps(&n.use_[i].name) && es_before.iter().any(|e| asleep(e) && e.name == n.use_[i].name))).map(|x| x.0).collect();
                if let [one] = woken[..] {
                    sure_way = Some(one);
                }
                // more was handed over than this page asked for, and one button leads to the next page
                if sure_way.is_none() && untold.is_empty() && missing(&with, &given).iter().any(|k| !used.contains(k)) {
                    let on: Vec<usize> = c.iter().enumerate().filter(|(_, m)| matches!(m.1, Move::Press(i) if n.use_[i].role == Role::Button && onwards(&n.use_[i].name))).map(|x| x.0).collect();
                    if let [one] = on[..] {
                        sure_way = Some(one);
                    }
                }
                let same = c.iter().map(|x| &x.0).eq(can.iter().map(|x| &x.0));
                if sure_way.is_some() {
                    found = None;
                } else if blind || !same || found.as_ref().is_some_and(|f| f.0.sure < 0.9) {
                    found = match self.ask(&Self::state(goal, &with, &past, &n, ""), &Self::next(&c, &open)) { Ok(a) => Self::choose(&a, &c, &open, &made, &mut done_with, 0.4), Err(e) => { why = e; break } };
                }
                (n, w, c)
            } else {
                (v, w, can)
            };
            let state = Self::state(goal, &with, &past, &v, "");
            // no piece has its step here: then the goal as a whole is asked about
            let (mut next, piece) = match found {
                Some((a, p)) => (a, Some(p)),
                None if sure_way.is_some() => (Answer { pick: sure_way.unwrap(), sure: 1. }, None),
                None => match self.ask(&state, &[Self::onward(&can)]) { Ok(mut a) => (a.remove(0), None), Err(e) => { why = e; break } },
            };
            // before an end, before what cannot be taken back, or when in doubt: which piece of the goal is still open?
            let end = next.pick == can.len();
            let mut left: Vec<String> = vec![];
            if sure_way.is_none() && next.pick <= can.len() && (end || piece.is_none() && next.sure < 0.8 || closes(&can[next.pick].0)) {
                // what was surely done once is not asked about again
                let open: Vec<&String> = pieces.iter().filter(|p| !finished.contains(*p)).collect();
                let q: Vec<Question> = open.iter().map(|p| Question { ask: format!("Going by what was done so far and by the screen: is this piece of the goal already carried out: \"{}\"?", cut(p, 160)), options: None }).collect();
                let a = match self.ask(&state, &q) { Ok(a) => a, Err(e) => { why = e; break } };
                left = a.iter().zip(&open).filter(|(a, _)| a.pick == 0).map(|(_, p)| p.to_string()).collect();
                let new: Vec<String> = a.iter().zip(&open).filter(|(a, _)| a.pick == 1 && a.sure > 0.9).map(|(_, p)| p.to_string()).collect();
                finished.extend(new);
                if !left.is_empty() {
                    next = match self.ask(&Self::state(goal, &with, &past, &v, &format!("\nStill to do: {}", left.join("; "))), &[Self::onward(&can)]) { Ok(mut a) => a.remove(0), Err(e) => { why = e; break } };
                }
            }
            if !untold.is_empty() && can.get(next.pick).is_some_and(|c| binds(&c.0)) {
                needs.extend(std::mem::take(&mut untold));
                why = "only you can know what is in `needs`".into();
                break;
            }
            // a value that was handed over and stands nowhere: whatever the model thinks, nothing is finished and nothing is sent off
            for e in &v.use_ {
                if matches!(e.role, Role::Field | Role::List) && !blank(&e.value) || e.on == Some(true) {
                    given.push((String::new(), plain(if e.on == Some(true) { &e.name } else { &e.value })));
                }
            }
            given.sort();
            given.dedup();
            let form = v.use_.iter().any(|e| matches!(e.role, Role::Field | Role::List | Role::Check) || e.on.is_some());
            let lacks: Vec<String> = missing(&with, &given).into_iter().filter(|k| !used.contains(k)).collect();
            if !lacks.is_empty() && (next.pick == can.len() || form && can.get(next.pick).is_some_and(|c| closes(&c.0))) {
                let rest: Vec<usize> = (0..can.len()).filter(|&i| !closes(&can[i].0)).collect();
                let mut o: Vec<String> = rest.iter().map(|&i| can[i].0.clone()).collect();
                o.push(HELP.into());
                let still = format!("\nStill to be entered: {}", lacks.iter().map(|k| format!("{k}: {}", word(&with[k]))).collect::<Vec<_>>().join("; "));
                let q = Question { ask: "Something is still to be entered and there is no place for it on this screen. Which step leads to the place for it?".into(), options: Some(o) };
                let a = if rest.is_empty() { None } else { match self.ask(&Self::state(goal, &with, &past, &v, &still), &[q]) { Ok(mut a) => Some(a.remove(0)), Err(e) => { why = e; break } } };
                match a.filter(|a| a.pick < rest.len() && a.sure >= DOUBT) {
                    Some(a) => next = Answer { pick: rest[a.pick], sure: a.sure },
                    None => {
                        why = format!("not entered yet, and I see no place for it here: {}", lacks.join(", "));
                        open_yet = left;
                        break;
                    }
                }
            }
            if next.pick == can.len() {
                // nothing of the goal shows on the screen: then it is not called done
                done = left.len() < pieces.len();
                why = if done { String::new() } else { "it looks finished, but the screen does not show it: look yourself".into() };
                open_yet = left;
                break;
            }
            // to look at another page does no harm when it is known that something is still open
            let go = can.get(next.pick).map_or("", |c| &c.0);
            let least = match () {
                // and what was handed over and lies unused has to go somewhere
                _ if go.starts_with("write ") && lacks.iter().any(|k| go.contains(&format!("\"{k}\""))) => 0.25,
                _ if !left.is_empty() && !closes(go) => NAMED,
                _ => DOUBT,
            };
            if next.sure < least && next.pick < can.len() {
                why = format!("not sure what comes next in {:?}; most likely: {}", w.title, can[next.pick].0);
                break;
            }
            let Some((name, mv)) = can.get(next.pick) else { why = format!("nothing in {:?} leads on", w.title); break };
            served = done_with;
            if let Some(p) = piece {
                made.insert((p, name.clone()));
            }
            before = (v.text.clone(), name.clone());
            *turns.entry(before.clone()).or_insert(0) += 1;
            let r = match mv {
                Move::Press(i) => match self.hands.give(&w, &v.use_[*i], &Value::Null) {
                    Err((p, y)) if matches!(p, "refused" | "stopped") => Err(y),
                    Err((_, y)) => Ok(Some(y)),
                    Ok(()) => Ok(None),
                },
                Move::Steps(k, s) => {
                    used.insert(k.clone());
                    self.act(s.clone())
                }
            };
            let t = match r {
                Err(y) => { why = y; break }
                Ok(None) => name.clone(),
                Ok(Some(y)) => format!("{name}: failed, {}", cut(&y, 120)),
            };
            (self.say)(&t);
            past.push(t);
        }
        let mut r = json!({"done": done, "did": past[began..], "seconds": (t0.elapsed().as_millis() as f64 / 10.).round() / 100., "thinking": (self.thought as f64 / 10.).round() / 100., "looks": self.looks});
        // of a finished goal the screen often no longer shows the parts, so there the list would only mislead
        if !done && !open_yet.is_empty() {
            r["perhaps_open"] = json!(open_yet);
        }
        if !why.is_empty() {
            r["why"] = json!(why)
        }
        if !needs.is_empty() {
            r["needs"] = json!(needs)
        }
        with.clear();
        r["screen"] = json!(self.hands.look(3500));
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_next_page() {
        for (goal, label, may) in [
            ("Fill in the form and send it", "Phone", false), ("Fill in Phone and send it", "Phone", false), ("Send no offers; fill in Phone", "Phone", false),
            ("Leave Phone empty and send it", "Phone", true), ("Send it without phone", "Phone", true), ("اترك رقم الجوال فاضي وأرسل", "رقم الجوال", true),
            ("Send it", "Company (optional)", true), ("Send it", "Cc", true), ("Send it", "Account number", false), ("Send it", "الاسم (اختياري)", true), ("Send it", "", false),
        ] {
            assert_eq!(may_stay_empty(goal, label), may, "{goal} / {label}");
        }
        assert!(["Continue", "Next", "Next >", "التالي", "متابعة"].iter().all(|n| onwards(n)));
        assert!(!["Continue to payment", "Next month", "Send", "Continue shopping", ""].iter().any(|n| onwards(n)));
    }

    #[test]
    fn what_was_handed_over() {
        let with = json!({"City": "Riyadh", "Working hours": "Part-time", "Languages you speak": "Arabic and English", "Licence?": true, "Days": ["Monday", "Friday"], "Colour": "Mauve"});
        let with = with.as_object().unwrap();
        let of = |t: &str| t.split('|').map(String::from).collect::<Vec<_>>();
        assert_eq!(handed(with, "City *", &of("Choose…|Jeddah|Riyadh")), Some(vec![2]));
        assert_eq!(handed(with, "Working hours", &of("Full time|Part time|Weekends only")), Some(vec![1]));
        assert_eq!(handed(with, "Languages you speak", &of("Arabic|English|French")), Some(vec![0, 1]));
        assert_eq!(handed(with, "Licence?", &of("Yes|No")), Some(vec![0]));
        assert_eq!(handed(with, "Days", &of("Sunday|Monday|Friday")), Some(vec![1, 2]));
        assert_eq!(handed(with, "Colour", &of("Red|Blue")), None);
        assert_eq!(handed(with, "Position", &of("Riyadh|Blue")), None);
        assert_eq!(handed(with, "", &of("Riyadh")), None);
    }

    #[test]
    fn a_box_that_is_ordered() {
        let of: Vec<String> = ["I confirm that these details are correct", "Send me offers and news by e-mail", "Arabic"].map(String::from).to_vec();
        assert_eq!(ordered("Tick the box that the details are correct, leave the box for offers and news empty, send it", &of), [0]);
        assert_eq!(ordered("Fill in the form, tick the offers and news box", &of), [1]);
        for g in ["Do not tick the box for offers and news", "Send the application", "Check the news", "Tick everything"] {
            assert!(ordered(g, &of).is_empty(), "{g}");
        }
    }

    #[test]
    fn dragged_the_other_way_round() {
        let names = ["Music", "Documents", "Pictures", "Videos", "letter.docx", "film.mp4"].map(String::from);
        let by = || vec![(0, 5, 0.4), (1, 4, 0.9), (2, 5, 0.3), (3, 5, 0.8)];
        let mut stuck = None;
        assert_eq!(onto(by(), &names, "a", &mut stuck), [(1, 4), (3, 5), (0, 5), (2, 5)]);
        // nothing moved: the two files, each to the folder that is the surest
        assert_eq!(onto(by(), &names, "a", &mut stuck), [(4, 1), (5, 3)]);
        assert!(stuck.is_none());
        // another screen: nothing is turned
        onto(by(), &names, "a", &mut stuck);
        assert_eq!(onto(by(), &names, "b", &mut stuck).len(), 4);
    }

    #[test]
    fn rows_and_tables() {
        let e = |name: &str, x: i32, y: i32| Element { role: Role::Text, name: name.into(), value: String::new(), rect: Rect { x, y, w: 80, h: 30 }, on: None, selected: false, focused: false, enabled: true, secret: false, page: None, node: Default::default() };
        let mut es = vec![e("Who has most?", 0, 0), e("Who has most?", 2, 2)];
        for (k, l) in [["Name", "City", "Points"], ["Omar", "Jeddah", "41"], ["Lina", "Jeddah", "73"], ["Adam", "Riyadh", "41"]].iter().enumerate() {
            for (i, t) in l.iter().enumerate().rev() {
                es.push(e(t, 300 - 100 * i as i32, 60 + 40 * k as i32));
                es.push(e(t, 302 - 100 * i as i32, 61 + 40 * k as i32));
            }
        }
        assert_eq!(said(&es.iter().collect::<Vec<_>>()), "Who has most?\nPoints | City | Name\n41 | Jeddah | Omar\n73 | Jeddah | Lina\n41 | Riyadh | Adam");
        // a grid of three by two, and a wide thing under it
        let at: Vec<Rect> = [(0, 0), (100, 2), (200, 0), (0, 60), (100, 60), (200, 61)].iter().map(|p| Rect { x: p.0, y: p.1, w: 80, h: 40 }).chain([Rect { x: 0, y: 120, w: 280, h: 40 }]).collect();
        assert_eq!([0, 1, 2, 3].map(|s| beside(&at, 4, s)), [Some(1), Some(6), Some(5), Some(3)]);
        assert_eq!([0, 1, 2, 3].map(|s| beside(&at, 0, s)), [None, Some(3), Some(1), None]);
        assert_eq!(beside(&at, 6, 0), Some(4));
        let names = ["Mail", "Clock", "Red"].map(String::from);
        assert_eq!(placed_by("Press the button directly below \"Mail\".\nRound 3", &names), Some((0, 1)));
        assert_eq!(placed_by("Which of them is above Mail and left of Clock?", &names), None);
        // two words beside each other are no table, and what is said twice is told once
        let es = [e("Round 2", 0, 0), e("of 9", 100, 0), e("Press Blue", 0, 40), e("Press Blue", 0, 90)];
        assert_eq!(said(&es.iter().collect::<Vec<_>>()), "Round 2\nof 9\nPress Blue");
        assert!(!in_turn("What is 7 + 5?") && !in_turn("من صاحب ثاني أعلى نقاط؟") && in_turn("What is the right order?") && in_turn("رتّب الأيام، تعرف كيف؟") && in_turn("Press the days, Sunday first."));
        assert!(by_place("Press the button directly below \"Mail\".") && by_place("اضغط الزر الذي على يمين «ساعة»") && by_place("ما في أعلى الصفحة؟") && !by_place("Press Mail"));
    }

    #[test]
    fn what_is_dragged_stands_on_one_side() {
        // files above, folders below; the folder of the second stands right under the first
        let at = [(100, 50), (300, 50), (500, 50), (300, 250), (100, 250), (500, 250)];
        let pairs = [(0, 3), (4, 1), (1, 4), (5, 2)];
        let t = side(&at, &pairs, 0);
        assert!(t(0, 3) && !t(4, 1) && t(1, 4) && !t(5, 2));
        // the same turned: words on the left, words on the right
        let turned: Vec<(i32, i32)> = at.iter().map(|p| (p.1, p.0)).collect();
        let t = side(&turned, &pairs, 0);
        assert!(t(0, 3) && !t(4, 1) && t(1, 4));
        // one pair
        let t = side(&[(0, 0), (90, 90)], &[(0, 1), (1, 0)], 1);
        assert!(t(1, 0) && !t(0, 1));
    }

    #[test]
    fn the_order_that_fits_best() {
        // 2, 0, 3, 1: one pair is told the wrong way round, and one follower is wrong
        let right = [2, 0, 3, 1];
        let at = |i: usize| right.iter().position(|&x| x == i).unwrap_or(4);
        let two = |i: usize, j: usize| if (i, j) == (3, 0) || (at(i) < at(j) && (i, j) != (0, 3)) { 0.6 } else { 0.4 };
        let next = |i: usize, j: usize| if i == 1 { if j == 2 { 0.5 } else { 0.17 } } else if at(j) == at(i) + 1 { 0.7 } else { 0.1 };
        assert_eq!(in_order(4, two, next, |i| if i == 2 { 0.9 } else { 0.03 }), right);
        assert_eq!(in_order(1, |_, _| 0.5, |_, _| 0.5, |_| 1.), [0]);
    }

    #[test]
    fn two_rows_or_two_columns() {
        let files = [(100, 50), (300, 51), (500, 50), (200, 250), (400, 250)];
        assert_eq!(two_sides(&files), Some((vec![0, 1, 2], vec![3, 4])));
        let turned: Vec<(i32, i32)> = files.iter().map(|p| (p.1, p.0)).collect();
        assert_eq!(two_sides(&turned), Some((vec![0, 1, 2], vec![3, 4])));
        // a square could be either, and three rows are neither
        assert_eq!(two_sides(&[(0, 0), (90, 0), (0, 90), (90, 90)]), None);
        assert_eq!(two_sides(&[(0, 0), (90, 0), (20, 90), (70, 90), (40, 180)]), None);
        assert_eq!(two_sides(&[]), None);
        // six files in two rows and three folders below them
        assert_eq!(two_shapes(&[(180, 104), (180, 104), (181, 104), (180, 150), (180, 151)]), Some((vec![0, 1, 2], vec![3, 4])));
        assert_eq!(two_shapes(&[(180, 104), (60, 104), (90, 104), (120, 104)]), None);
    }

    #[test]
    fn which_numbers_are_meant() {
        let all = Rule::all("Round 3 of 26\nPress all the numbers from ٢٠ to 40, then Done.");
        let of = |r: Rule| all.iter().any(|x| x.1 == r);
        assert!(of(Rule::More(20.)) && of(Rule::Between(20., 40.)) && !of(Rule::Of(3.)));
        let these = |r: Rule| [-3., 0., 7., 20., 40.].into_iter().filter(|&n| r.fits(n)).collect::<Vec<f64>>();
        assert_eq!(these(Rule::Odd), [-3., 7.]);
        assert_eq!(these(Rule::More(20.)), [40.]);
        assert_eq!(these(Rule::From(20.)), [20., 40.]);
        assert_eq!(these(Rule::Between(0., 20.)), [0., 7., 20.]);
        assert!(these(Rule::Of(0.)).is_empty());
        assert_eq!(these(Rule::Prime), [7.]);
    }

    #[test]
    fn what_belongs_into_a_field() {
        let o = could_be("Name", &["Fill it in: the name is Sara Khalid, the city is Jeddah, the code is K7P-42. Then press Send."]);
        assert!(["Sara Khalid", "Jeddah", "K7P-42"].iter().all(|x| o.iter().any(|y| y == x)) && !o.iter().any(|x| x.contains("name")), "{o:?}");
        let o = could_be("الاسم", &["املأ النموذج: الاسم عمر حسن، المدينة الرياض"]);
        assert!(o.contains(&"عمر حسن".to_string()) && !o.iter().any(|x| x.contains("الاسم")), "{o:?}");
        assert!(could_be("الرمز", &["اكتب هذا الرمز ثم Enter", "CPDA-W3"]).contains(&"CPDA-W3".to_string()));
    }

    #[test]
    fn one_manner_of_asking() {
        let names = ["Video", "Rock", "Open"].map(String::from);
        assert_eq!(manner("Round 3 of 53\nPress Video.", &names), manner("Round 14 of 53\nPress Rock.", &names));
        assert_ne!(manner("Press Video", &names), manner("Double-click Video", &names));
        assert_ne!(manner("Press Video", &names), manner("Press all, then Open", &names));
    }

    #[test]
    fn numbers_as_people_write_them() {
        for (t, n) in [("1,250", Some(1250.)), ("٤٢", Some(42.)), (" -3.5 ", Some(-3.5)), ("Next", None), ("", None), ("inf", None)] {
            assert_eq!(count(t), n, "{t}");
        }
    }

    #[test]
    fn what_lies_in_a_folder() {
        let d = std::env::temp_dir().join(format!("basira-test-{}", std::process::id()));
        for n in ["Documents", "Music", ".Invoices"] {
            std::fs::create_dir_all(d.join(n)).unwrap();
        }
        assert_eq!(inside("Create a folder called Invoices in the Documents folder", d.to_str().unwrap()), ["Documents"]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_is_set_stays() {
        let goal = "In the File Manager Settings, let items be opened with a single click";
        assert!(bar(goal, "File Manager Preferences", "Show file size in binary format") > 0.9);
        assert!(bar(goal, "File Manager Preferences", &known("View Settings", "Show file size in binary format")) > 0.9);
        assert!(bar(goal, "File Manager Preferences", "Navigation Single click to activate items") < 0.8);
        assert!(bar("dark theme and no usage statistics", "Settings - Browser", "Send usage statistics") < 0.8);
    }

    #[test]
    fn what_was_done_is_not_taken_back() {
        let past = ["press \"Add to basket: Desk lamp, white\"".to_string(), "press \"Add to basket: Notebook\": failed, gone".to_string()];
        let goal = "Put one white desk lamp in the basket and place the order";
        assert!(takes_back(goal, "press \"Remove Desk lamp, white\"", &past));
        assert!(!takes_back(goal, "press \"Remove Desk lamp, black\"", &past)); // it lay there before: that may be in the way
        assert!(!takes_back(goal, "press \"Remove Notebook\"", &past)); // it was never put in
        assert!(!takes_back(goal, "press \"Go to checkout\"", &past));
        assert!(!takes_back("Add the white desk lamp, then remove it again", "press \"Remove Desk lamp, white\"", &past));
        assert!(takes_back("ضع المصباح في السلة", "press \"حذف المصباح\"", &["press \"أضف المصباح\"".to_string()]));
    }

    #[test]
    fn where_it_is_done() {
        assert!(placed("In the Keyboard settings, switch off the key repeat", "Keyboard"));
        assert!(placed("Write the program in Geany and save it", "Geany"));
        assert!(placed("في إعدادات Window Manager اختر السمة Daloa", "Window Manager"));
        assert!(!placed("Order a Keyboard and a mouse in the shop", "Keyboard"));
        assert!(!placed("Tell Omar that Geany is good", "Geany"));
    }

    #[test]
    fn what_is_missing() {
        let with = json!({"Home city": "Jeddah", "Full name": "Omar Hassan", "Language": "Turkish", "News": true});
        let g = |x: &[(&str, &str)]| missing(with.as_object().unwrap(), &x.iter().map(|x| (x.0.into(), x.1.into())).collect::<Vec<_>>());
        assert_eq!(g(&[]).len(), 3);
        assert_eq!(g(&[("name", "omar hassan"), ("language", "türkçe")]), ["Home city"]);
        assert!(g(&[("name", "omar hassan"), ("language", "türkçe"), ("", "jeddah")]).is_empty());
    }

    #[test]
    fn what_the_goal_names() {
        let of = ["Standard, 3 days, free", "Express, 1 day, 25 riyals", "Pick up in the shop"].map(String::from);
        let d = |g: &str| says(g, "Delivery", &of);
        assert_eq!(d("Put a lamp in the basket. Choose standard delivery and no gift wrapping."), Some((0, true)));
        assert_eq!(d("Order the lamp by express"), Some((1, false)));
        assert_eq!(d("Order the lamp, not express"), None);
        assert_eq!(d("Express delivery instead of standard"), Some((1, true)));
        assert_eq!(d("standard or express, as you like"), None);
        assert_eq!(d("Order the lamp, it is free for 3 days"), None);
        let sound = ["Loud", "Quiet", "Off"].map(String::from);
        assert_eq!(says("Sound off. The week begins on Saturday", "Sound", &sound), Some((2, true)));
        assert_eq!(says("Usage statistics off", "Sound", &sound), Some((2, false)));
        let size = ["Small", "Large", "Very large"].map(String::from);
        assert_eq!(says("the theme to dark and the text size to very large", "Text size", &size), Some((2, true)));
        assert_eq!(says("the text size to large", "Text size", &size), None);
        assert_eq!(says("اطلب المصباح بتوصيل سريع", "التوصيل", &["توصيل عادي", "توصيل سريع"].map(String::from)).map(|x| x.0), Some(1));
        let news = ["Messages", "Calls", "News", "Offers"].map(String::from);
        assert_eq!(listed("Notify me about messages and offers only. Sound off.", &news), [0, 3]);
        assert!(listed("Switch off news and offers", &news).is_empty());
        assert!(listed("Open the messages", &news).is_empty());
    }

    #[test]
    fn what_could_be_written() {
        let p = |g: &str| phrases(g, &Map::new());
        let a = p("Write the list in the editor and save it as /home/a/list.txt");
        assert!(a.contains(&"/home/a/list.txt".into()) && !a.iter().any(|t| t.contains("as /home")), "{a:?}");
        assert!(p("Save it as /home/a/My list.txt").contains(&"/home/a/My list.txt".into()));
        assert!(p("Say \"write to a@b.org today\" to him").contains(&"write to a@b.org today".into()));
    }

    #[test]
    fn pieces_of_a_goal() {
        assert_eq!(parts("Open the shop, then search for \"red, big shoes\" and order. Pay cash.", true), ["Open the shop", "search for \"red, big shoes\" and order", "Pay cash"]);
        assert_eq!(parts("Write the list in the editor and save it as /tmp/a.txt", true), ["Write the list in the editor", "save it as /tmp/a.txt"]);
        assert_eq!(parts("Buy one black lamp from the shop and one book about the sea. Put on large and dark letters", true), ["Buy one black lamp from the shop and one book about the sea", "Put on large and dark letters"]);
        assert_eq!(parts("In the mouse settings, make it slower. Close it", true), ["In the mouse settings, make it slower", "Close it"]);
        let all: Vec<String> = ["Mouse and Touchpad", "File Manager", "Thunar File Manager", "gedit", "Mail", "Google Chrome", "Print Editor", "Keyboard"].map(String::from).into();
        assert_eq!(named("In the Mouse and Touchpad settings make it slower", &all), ["Mouse and Touchpad"]);
        assert_eq!(named("Make a folder with the Thunar File Manager", &all), ["Thunar File Manager"]);
        assert_eq!(named("افتح gedit واكتب فيه", &all), ["gedit"]);
        assert_eq!(named("Print the page in Chrome", &all), ["Google Chrome"]);
        assert!(named("Answer the mail about the keyboard", &all).is_empty());
        let p = phrases("Write to omar@example.com with the subject \"Trip, June\". Name: Omar Hassan, phone: +966 55 123 4567", &Map::new());
        for x in ["omar@example.com", "Trip, June", "Omar Hassan", "+966 55 123 4567"] {
            assert!(p.iter().any(|y| y == x), "{x} is not in {p:?}");
        }
        assert!(repeats("6 years of experience", "Years of experience") && !repeats("6", "Years of experience") && !repeats("12 King Road", "Street"));
    }
}
