//! For a screen that tells no names: a game, a picture, another computer in a window. What stands out in the picture is found
//! by its edges and gets a number; a model with eyes then says which number is meant.

use crate::Rect;
use image::{Rgb, RgbImage};

/// the least step between two neighbours that counts as an edge
const EDGE: i32 = 22;
/// the same for the outline of a card: around a soft corner the colour changes in small steps
const SOFT: i32 = 9;
const MOST: usize = 220;

/// The pieces of a map of marked points that hang together when gaps of up to `dx`, `dy` are closed.
fn pieces(on: &[bool], w: usize, h: usize, dx: usize, dy: usize) -> Vec<Rect> {
    // runs of every line, closed over the gaps; then runs that touch from line to line are one
    let mut runs: Vec<(usize, usize, usize)> = vec![]; // line, from, to
    let mut starts = vec![0; h + 1];
    for y in 0..h {
        starts[y] = runs.len();
        let mut x = 0;
        while x < w {
            if on[y * w + x] {
                let (from, mut to) = (x, x);
                while x < w && x <= to + dx + 1 {
                    if on[y * w + x] {
                        to = x
                    }
                    x += 1;
                }
                runs.push((y, from, to));
                x = to + 1;
            } else {
                x += 1;
            }
        }
    }
    starts[h] = runs.len();
    let mut up: Vec<usize> = (0..runs.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for y in 0..h {
        for i in starts[y]..starts[y + 1] {
            for j in starts[(y + 1).min(h)]..starts[(y + 2 + dy).min(h)] {
                if runs[i].1 <= runs[j].2 + 1 + dx && runs[j].1 <= runs[i].2 + 1 + dx {
                    let (a, b) = (root(&mut up, i), root(&mut up, j));
                    up[a.max(b)] = a.min(b);
                }
            }
        }
    }
    let mut at = vec![usize::MAX; runs.len()];
    let mut out: Vec<[usize; 4]> = vec![];
    for i in 0..runs.len() {
        let r = root(&mut up, i);
        let (y, a, b) = runs[i];
        if at[r] == usize::MAX {
            at[r] = out.len();
            out.push([a, y, b, y]);
        }
        let o = &mut out[at[r]];
        *o = [o[0].min(a), o[1].min(y), o[2].max(b), o[3].max(y)];
    }
    out.into_iter().map(|o| Rect { x: o[0] as i32, y: o[1] as i32, w: (o[2] - o[0] + 1) as i32, h: (o[3] - o[1] + 1) as i32 }).collect()
}

fn within(a: &Rect, b: &Rect) -> bool {
    a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h
}

/// What could be meant: buttons and other outlines with little in them, and the words and signs that stand free.
/// In the order in which one reads.
pub fn spots(p: &RgbImage) -> Vec<Rect> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    if w < 8 || h < 8 {
        return vec![];
    }
    let d = p.as_raw();
    let far = |a: usize, b: usize, least: i32| (0..3).any(|c| (d[a * 3 + c] as i32 - d[b * 3 + c] as i32).abs() > least);
    let edges = |least: i32| -> Vec<bool> { (0..w * h).map(|i| (i + 1) % w != 0 && far(i, i + 1, least) || i + w < w * h && far(i, i + w, least)).collect() };
    let on = edges(EDGE);
    let fine = pieces(&on, w, h, 0, 0);
    let words: Vec<Rect> = pieces(&on, w, h, 9, 2).into_iter().filter(|r| r.w >= 6 && r.h >= 6).collect();
    // an outline holds something, but is no page and no panel
    let mut out: Vec<Rect> = vec![];
    for o in fine.iter().filter(|r| r.w >= 16 && r.h >= 14 && (r.w * r.h) as usize <= w * h / 5) {
        let holds = words.iter().filter(|x| **x != *o && within(x, o) && x.w < o.w - 3 && x.h < o.h - 3).count();
        let letters = fine.iter().filter(|x| **x != *o && within(x, o) && x.w < o.w - 3 && x.h < o.h - 3).count();
        if letters > 0 && holds <= 4 && (o.w >= 24 || o.h >= 24) {
            out.push(*o)
        }
    }
    // a letter with its dots looks like that too: it stands in a longer line and has no straight edge above and below
    let straight = |r: &Rect| [r.y, r.y + r.h - 1].iter().all(|&y| (r.x..r.x + r.w).filter(|&x| on[y as usize * w + x as usize]).count() * 2 > r.w as usize);
    out.retain(|s| straight(s) || !words.iter().any(|r| within(s, r) && r.w * 10 > s.w * 11 && r.h * 10 < s.h * 18));
    // of two outlines around the same the inner one goes: a button and its glow
    let all = out.clone();
    out.retain(|a| !all.iter().any(|b| b != a && within(a, b) && b.w * b.h < a.w * a.h * 2));
    let shapes = out.clone();
    // the closing of gaps runs over the edge of a button; such a piece is made of what lies in and around it
    out.extend(words.iter().filter(|r| r.w * r.h <= (w * h / 5) as i32 && !shapes.iter().any(|s| within(r, s) || within(s, r) || s.holds(r.middle()))));
    // a card with several things on it can be meant as a whole, and each of the things by itself
    let soft = pieces(&edges(SOFT), w, h, 0, 0);
    let near = |a: &Rect, b: &Rect| (a.x - b.x).abs() < 9 && (a.y - b.y).abs() < 9 && (a.w - b.w).abs() < 18 && (a.h - b.h).abs() < 18;
    for c in soft.iter().filter(|r| r.w >= 60 && r.h >= 40 && (r.w * r.h) as usize <= w * h / 5 && straight(r)) {
        if (2..=12).contains(&words.iter().filter(|x| within(x, c) && !near(x, c)).count()) && !out.iter().any(|o| near(o, c)) {
            out.push(*c)
        }
    }
    out.dedup();
    out.sort_by_key(|r| (r.y / 24, r.x));
    out.truncate(MOST);
    out
}

const DIGITS: [[u8; 7]; 10] = [
    [14, 17, 19, 21, 25, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [31, 2, 4, 2, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12],
];

/// Every spot gets a frame and its number, from 1 on, at the upper left corner.
pub fn numbered(p: &RgbImage, spots: &[Rect]) -> RgbImage {
    let mut o = p.clone();
    let (w, h) = (o.width() as i32, o.height() as i32);
    let mut dot = |x: i32, y: i32, c: Rgb<u8>| if x >= 0 && y >= 0 && x < w && y < h { o.put_pixel(x as u32, y as u32, c) };
    let (sign, ink) = (Rgb([255, 90, 30]), Rgb([0, 0, 0]));
    for r in spots {
        for x in r.x - 2..r.x + r.w + 2 {
            dot(x, r.y - 2, sign);
            dot(x, r.y + r.h + 1, sign);
        }
        for y in r.y - 2..r.y + r.h + 2 {
            dot(r.x - 2, y, sign);
            dot(r.x + r.w + 1, y, sign);
        }
    }
    for (i, r) in spots.iter().enumerate() {
        let n = (i + 1).to_string();
        let (tw, th) = (n.len() as i32 * 12 + 2, 18);
        // beside the frame if there is room, so that nothing is covered
        let (x0, y0) = ((r.x - 2 - tw).clamp(0, (w - tw).max(0)), (r.y - 2).clamp(0, (h - th).max(0)));
        for y in 0..th {
            for x in 0..tw {
                dot(x0 + x, y0 + y, sign)
            }
        }
        for (k, c) in n.bytes().enumerate() {
            for (y, line) in DIGITS[(c - b'0') as usize].iter().enumerate() {
                for x in (0..5).filter(|x| line >> (4 - x) & 1 == 1) {
                    for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        dot(x0 + 2 + k as i32 * 12 + x * 2 + a, y0 + 2 + y as i32 * 2 + b, ink)
                    }
                }
            }
        }
    }
    o
}

/// What the system knows by name is not looked for by eye: the buttons of a browser around a page that is only drawn.
pub fn unnamed(spots: Vec<Rect>, named: &[Rect]) -> Vec<Rect> {
    spots.into_iter().filter(|s| !named.iter().any(|n| n.holds(s.middle()) && n.w * n.h <= s.w * s.h * 40)).collect()
}

/// The spots that could have been meant when the first look was at `pick`: not what lies on them, only what is of its kind,
/// for instance all clocks and none of the headings.
pub fn alike(spots: &[Rect], pick: usize) -> Vec<usize> {
    let outer = |i: usize| (0..spots.len()).filter(|&k| spots[k] != spots[i] && within(&spots[i], &spots[k])).max_by_key(|&k| spots[k].w * spots[k].h);
    let a = spots[outer(pick).unwrap_or(pick)];
    let near = |x: f32, y: f32, k: f32| x <= y * k && y <= x * k;
    let like = |b: &Rect| {
        let (w, h, x, y) = (a.w as f32, a.h as f32, b.w as f32, b.h as f32);
        // as wide, as high, or of one shape, also when it is turned: an arrow up and one to the left
        near(w, x, 6.) && near(h, y, 6.) && (near(w, x, 1.35) || near(h, y, 1.35) || near(w * y, x * h, 1.35)) || near(w, y, 1.35) && near(h, x, 1.35)
    };
    (0..spots.len()).filter(|&i| like(&spots[i]) && outer(i).is_none()).collect()
}

/// These spots alone, larger and side by side, for a second look: the hands of a clock or the dots of a die are too small in
/// the whole window. All grow alike, so that what is larger stays larger. Nothing if they are too many or too large for it.
pub fn enlarged(p: &RgbImage, of: &[Rect]) -> Option<RgbImage> {
    const GAP: i32 = 44;
    let large = of.iter().map(|r| r.w.max(r.h) + 8).max()?;
    let across = (of.len() as f32).sqrt().ceil() as i32;
    let down = (of.len() as i32 + across - 1) / across;
    let cell = (1100 / across - GAP).min(330);
    let grow = (cell as f32 / large as f32).min(6.);
    if of.len() > 20 || grow < 0.75 {
        return None;
    }
    let side = cell + GAP;
    let mut o = RgbImage::from_pixel((across * side) as u32, (down * side) as u32, Rgb([128, 128, 128]));
    let mut at = vec![];
    for (i, r) in of.iter().enumerate() {
        let c = Rect { x: r.x - 4, y: r.y - 4, w: r.w + 8, h: r.h + 8 }.and(&Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
        let (w, h) = (((c.w as f32 * grow) as u32).max(1), ((c.h as f32 * grow) as u32).max(1));
        let one = image::imageops::crop_imm(p, c.x as u32, c.y as u32, c.w as u32, c.h as u32).to_image();
        let one = image::imageops::resize(&one, w, h, image::imageops::FilterType::CatmullRom);
        let (x, y) = (i as i32 % across * side + 34, i as i32 / across * side + 6);
        image::imageops::replace(&mut o, &one, x as i64, y as i64);
        at.push(Rect { x, y, w: w as i32, h: h as i32 });
    }
    Some(numbered(&o, &at))
}

/// What is asked about a picture: which of so many numbers in it is the thing; that, and of each of them whether it is the thing;
/// or whether the picture as a whole is the thing.
/// The two near ones come with what was measured in the picture: colours and the order of sizes.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Which(usize),
    WhichAndEach(usize, String),
    This(String),
    Framed,
}

/// The colour of a spot that is one plain shape, such as a bar or a disc: this colour, what lies around it and nothing else.
fn plain(p: &RgbImage, r: &Rect) -> Option<[f32; 3]> {
    let at = |x: i32, y: i32| p.get_pixel(x.clamp(0, p.width() as i32 - 1) as u32, y.clamp(0, p.height() as i32 - 1) as u32).0.map(|v| v as f32);
    let (fill, around) = (at(r.x + r.w / 2, r.y + r.h / 2), at(r.x - 6, r.y - 6));
    let to: [f32; 3] = std::array::from_fn(|i| fill[i] - around[i]);
    let far = to.iter().map(|v| v * v).sum::<f32>();
    if far < 900. {
        return None;
    }
    let (mut all, mut full, mut other) = (0, 0, 0);
    for y in (r.y..r.y + r.h).step_by(2) {
        for x in (r.x..r.x + r.w).step_by(2) {
            let c = at(x, y);
            // the soft rim is a mixture of the two
            let t = (0..3).map(|i| (c[i] - around[i]) * to[i]).sum::<f32>() / far;
            let off = (0..3).map(|i| (c[i] - around[i] - t.clamp(0., 1.) * to[i]).powi(2)).sum::<f32>();
            all += 1;
            full += (t > 0.8 && off < 900.) as i32;
            other += (off >= 900.) as i32;
        }
    }
    (full * 100 >= all * 45 && other * 50 <= all).then_some(fill)
}

fn colour([a, b, c]: [f32; 3]) -> &'static str {
    const ROUND: [&str; 12] = ["red", "orange", "yellow", "green", "green", "green", "cyan", "blue", "blue", "purple", "pink", "pink"];
    let (most, least) = (a.max(b).max(c), a.min(b).min(c));
    if most - least < most * 0.25 {
        return if most > 200. { "white" } else if most > 60. { "grey" } else { "black" };
    }
    let turn = if most == a { (b - c) / (most - least) } else if most == b { 2. + (c - a) / (most - least) } else { 4. + (a - b) / (most - least) };
    ROUND[(turn * 2. + 12.5) as usize % 12]
}

/// What a ruler says about these spots, for the eyes are bad at comparing: which is the largest, the tallest, the widest and so on,
/// each colour by itself. For all together, and for each alone. Only for plain shapes that are not all of one size; the size of a
/// word or a button says nothing.
pub fn measured(p: &RgbImage, of: &[Rect]) -> (String, Vec<String>) {
    let nothing = (String::new(), vec![String::new(); of.len()]);
    let Some(colours) = of.iter().map(|r| plain(p, r).map(colour)).collect::<Option<Vec<_>>>() else { return nothing };
    let mut kinds: Vec<&str> = vec![];
    for c in &colours {
        if !kinds.contains(c) {
            kinds.push(*c)
        }
    }
    let differ = |f: &dyn Fn(&Rect) -> i32| { let v = || of.iter().map(f); v().max().unwrap_or(0) as f32 > 1.08 * v().min().unwrap_or(0) as f32 + 2. };
    let (high, wide) = (differ(&|r| r.h), differ(&|r| r.w));
    let (most, least, size): (&str, &str, fn(&Rect) -> i32) = match (high, wide) {
        (false, false) => return nothing,
        (true, false) => ("tallest", "shortest", |r| r.h),
        (false, true) => ("widest", "narrowest", |r| r.w),
        _ => ("largest", "smallest", |r| r.w.max(r.h)),
    };
    let nth = |k: usize| match k { 0 => String::new(), 1 => "second ".into(), 2 => "third ".into(), k => format!("{}th ", k + 1) };
    let (mut all, mut each) = (String::new(), vec![String::new(); of.len()]);
    for c in &kinds {
        let mut of_it: Vec<usize> = (0..of.len()).filter(|&i| colours[i] == *c).collect();
        of_it.sort_by_key(|&i| -size(&of[i]));
        let name = if kinds.len() > 1 { format!("{c} ") } else { String::new() };
        all += &format!(" Measured, the {name}ones from the {most} to the {least}: {}.", of_it.iter().map(|i| format!("number {}", i + 1)).collect::<Vec<_>>().join(", "));
        for (k, &i) in of_it.iter().enumerate() {
            each[i] = if of_it.len() == 1 { format!(" Measured: the only {name}one.") } else { format!(" Measured among all {} {name}ones: the {}{most} and the {}{least}.", of_it.len(), nth(k), nth(of_it.len() - 1 - k)) };
        }
    }
    (all, each)
}

/// One spot alone, as large as the eyes see well.
fn alone(p: &RgbImage, r: &Rect) -> RgbImage {
    let c = Rect { x: r.x - 4, y: r.y - 4, w: r.w + 8, h: r.h + 8 }.and(&Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
    let grow = (336. / c.w.max(c.h).max(1) as f32).min(6.);
    let one = image::imageops::crop_imm(p, c.x as u32, c.y as u32, c.w as u32, c.h as u32).to_image();
    image::imageops::resize(&one, ((c.w as f32 * grow) as u32).max(1), ((c.h as f32 * grow) as u32).max(1), image::imageops::FilterType::CatmullRom)
}

/// One spot with what lies around it, from near, and an orange frame about it: what is beside a thing says what it is for.
fn framed(p: &RgbImage, r: &Rect) -> RgbImage {
    let (pw, ph) = (p.width() as i32, p.height() as i32);
    let (w, h) = ((r.w + 240).max(420).min(pw), (r.h + 160).max(280).min(ph));
    let (x, y) = ((r.x + r.w / 2 - w / 2).clamp(0, pw - w), (r.y + r.h / 2 - h / 2).clamp(0, ph - h));
    let mut o = image::imageops::crop_imm(p, x as u32, y as u32, w as u32, h as u32).to_image();
    let (r, all) = (Rect { x: r.x - x, y: r.y - y, w: r.w, h: r.h }, Rect { x: 0, y: 0, w, h });
    for d in 1..=4 {
        let c = Rect { x: r.x - d, y: r.y - d, w: r.w + 2 * d, h: r.h + 2 * d };
        let mut dot = |x: i32, y: i32| if all.holds((x, y)) { o.put_pixel(x as u32, y as u32, Rgb([255, 120, 0])) };
        for x in c.x..c.x + c.w {
            dot(x, c.y);
            dot(x, c.y + c.h - 1);
        }
        for y in c.y..c.y + c.h {
            dot(c.x, y);
            dot(c.x + c.w - 1, y);
        }
    }
    let grow = (900. / w as f32).min(2.);
    image::imageops::resize(&o, ((w as f32 * grow) as u32).max(1), ((h as f32 * grow) as u32).max(1), image::imageops::FilterType::CatmullRom)
}

/// Things of any kind and size side by side, each as large as its place allows.
fn sheet(p: &RgbImage, of: &[Rect]) -> RgbImage {
    const CELL: i32 = 300;
    const GAP: i32 = 40;
    let across = (of.len() as f32).sqrt().ceil().max(1.) as i32;
    let down = (of.len() as i32 + across - 1) / across;
    let mut o = RgbImage::from_pixel((across * (CELL + GAP)) as u32, (down.max(1) * (CELL + GAP)) as u32, Rgb([128, 128, 128]));
    let mut at = vec![];
    for (i, r) in of.iter().enumerate() {
        let c = Rect { x: r.x - 14, y: r.y - 14, w: r.w + 28, h: r.h + 28 }.and(&Rect { x: 0, y: 0, w: p.width() as i32, h: p.height() as i32 });
        let grow = (CELL as f32 / c.w.max(c.h).max(1) as f32).min(4.);
        let one = image::imageops::crop_imm(p, c.x as u32, c.y as u32, c.w as u32, c.h as u32).to_image();
        let one = image::imageops::resize(&one, ((c.w as f32 * grow) as u32).max(1), ((c.h as f32 * grow) as u32).max(1), image::imageops::FilterType::CatmullRom);
        let (x, y) = (i as i32 % across * (CELL + GAP) + 34, i as i32 / across * (CELL + GAP) + 6);
        image::imageops::replace(&mut o, &one, x as i64, y as i64);
        at.push(Rect { x, y, w: one.width() as i32, h: one.height() as i32 });
    }
    numbered(&o, &at)
}

/// The window at a glance is enough from here on; where sizes were measured, only from the second on.
const GLANCE: f32 = 0.7;
const SURE_GLANCE: f32 = 0.9;
/// One thing looked at with what lies around it is it, if "yes" is ahead of "no" by this much (a difference of logarithms).
const YES: f32 = 1.5;
/// The sheet is enough if it says so this clearly.
const CLEAR: f32 = 0.7;
/// So much better than the next one has to be what is taken after all looks (a difference of logarithms).
const AHEAD: f32 = 0.5;

/// Looks for a thing by what it looks like. For `Which`, `eyes` says how likely each number is and last that it is none of them;
/// then, for each yes-or-no question, how likely "no" and "yes" are. A glance at the whole window does if it is
/// clear. If not, the best three are looked at one after the other with what lies around them, until one of them clearly is it; and
/// only then the best twelve side by side. Shapes of different sizes, such as bars, are compared side by side at once.
pub fn seek(p: &RgbImage, named: &[Rect], eyes: impl Fn(&RgbImage, Look) -> Option<Vec<Vec<f32>>>) -> Option<Rect> {
    let ln = |x: f32| x.max(1e-6).ln();
    let yes = |v: &[f32]| ln(v[1]) - ln(v[0]);
    let s = unnamed(spots(p), named);
    if s.is_empty() {
        return None;
    }
    let first = eyes(&numbered(p, &s), Look::Which(s.len()))?.into_iter().next()?;
    let k = (0..s.len()).max_by(|&a, &b| first[a].total_cmp(&first[b]))?;
    if first[k] >= SURE_GLANCE {
        return Some(s[k]);
    }
    let of: Vec<Rect> = alike(&s, k).into_iter().map(|i| s[i]).collect();
    let (all, one) = measured(p, &of);
    let Some(large) = enlarged(p, &of).filter(|_| !all.is_empty()) else {
        // what is on most screens: things of many kinds and sizes
        if first[k] >= GLANCE {
            return Some(s[k]);
        }
        let mut best: Vec<usize> = (0..s.len()).collect();
        best.sort_by(|&a, &b| first[b].total_cmp(&first[a]));
        best.truncate(12);
        let of: Vec<Rect> = best.iter().map(|&i| s[i]).collect();
        let mut c: Vec<(usize, f32)> = vec![];
        for (i, r) in of.iter().enumerate().take(3) {
            let a = yes(eyes(&framed(p, r), Look::Framed)?.first()?);
            if a >= YES {
                return Some(*r);
            }
            c.push((i, 1.5 * ln(first[best[i]]) + a));
        }
        // none was clear: the best twelve side by side
        let near = eyes(&sheet(p, &of), Look::WhichAndEach(of.len(), String::new()))?;
        let (which, each) = near.split_first()?;
        let (i, _) = c.into_iter().map(|(i, v)| (i, v + ln(which[i]) + 0.5 * yes(&each[i]))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        return (yes(&each[i]) >= 0.).then(|| of[i]);
    };
    let near = eyes(&large, Look::WhichAndEach(of.len(), all))?;
    let (which, each) = near.split_first()?;
    let mut c: Vec<(usize, f32, f32)> = (0..of.len()).map(|i| (i, ln(which[i]) + 2. * yes(&each[i]), yes(&each[i]))).collect();
    c.sort_by(|a, b| b.1.total_cmp(&a.1));
    if which[c[0].0] >= CLEAR && c[0].2 > 1. && c.get(1).is_none_or(|n| n.2 < 0.) {
        return Some(of[c[0].0]);
    }
    // none of them comes near it: no need to look at each
    if c.iter().all(|c| c.2 < -2.) {
        return None;
    }
    c.truncate(3);
    for k in 0..c.len() {
        let a = yes(eyes(&alone(p, &of[c[k].0]), Look::This(one[c[k].0].clone()))?.first()?);
        c[k].1 += 2. * a;
        c[k].2 += a;
        // the first is it, and the others are too far behind to come level
        if k == 0 && a > 1. && c[k].2 >= 0. && c.get(1).is_none_or(|n| c[0].1 - n.1 >= 5.) {
            return Some(of[c[0].0]);
        }
    }
    c.sort_by(|a, b| b.1.total_cmp(&a.1));
    // it has to be more likely the thing than not, and not one of two that look the same
    (c[0].2 >= 0. && c.get(1).is_none_or(|n| c[0].1 - n.1 >= AHEAD)).then(|| of[c[0].0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(p: &mut RgbImage, r: Rect, c: u8) {
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                p.put_pixel(x as u32, y as u32, Rgb([c, c, c]))
            }
        }
    }

    #[test]
    fn a_card_and_what_is_on_it() {
        let mut p = RgbImage::from_pixel(900, 600, Rgb([23, 24, 28]));
        fill(&mut p, Rect { x: 100, y: 100, w: 190, h: 130 }, 50);
        // soft corners
        for (x, y) in [(100, 100), (289, 100), (100, 229), (289, 229)] {
            fill(&mut p, Rect { x, y, w: 1, h: 1 }, 38)
        }
        for k in 0..6 {
            fill(&mut p, Rect { x: 115 + k % 3 * 60, y: 115 + k / 3 * 60, w: 22, h: 22 }, 240);
        }
        let s = spots(&p);
        assert_eq!(s.iter().filter(|r| r.w > 180 && r.h > 120).count(), 1, "{s:?}");
        assert_eq!(s.iter().filter(|r| r.w < 30).count(), 6, "{s:?}");
    }

    #[test]
    fn buttons_and_words() {
        let mut p = RgbImage::from_pixel(400, 300, Rgb([20, 20, 24]));
        // a button with three letters in it, and two letters that stand free
        let button = Rect { x: 50, y: 40, w: 120, h: 40 };
        fill(&mut p, button, 60);
        for x in [90, 104, 118] {
            fill(&mut p, Rect { x, y: 52, w: 8, h: 14 }, 240)
        }
        for x in [250, 262] {
            fill(&mut p, Rect { x, y: 200, w: 8, h: 14 }, 240)
        }
        let s = spots(&p);
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(s[0].holds(button.middle()) && (s[0].w - 120).abs() < 4, "{s:?}");
        assert!(s[1].holds((260, 207)) && s[1].w < 30);
        assert_ne!(numbered(&p, &s), p);
        assert!(spots(&RgbImage::new(200, 100)).is_empty());
        // the button grows, and the letters beside it by as much
        let big = enlarged(&p, &s).unwrap();
        assert_eq!((big.width(), big.height()), (748, 374));
        assert!(enlarged(&p, &[]).is_none() && enlarged(&p, &[Rect { x: 0, y: 0, w: 340, h: 2000 }]).is_none());
    }

    #[test]
    fn the_second_look() {
        // six cards with a sign on each, under a long heading and a button that has a name
        let mut p = RgbImage::from_pixel(1200, 800, Rgb([20, 20, 24]));
        for k in 0..90 {
            fill(&mut p, Rect { x: 100 + k * 9, y: 60, w: 6, h: 14 }, 240)
        }
        let known = Rect { x: 40, y: 10, w: 40, h: 30 };
        fill(&mut p, known, 90);
        fill(&mut p, Rect { x: 50, y: 18, w: 14, h: 14 }, 240);
        let cards: Vec<Rect> = (0..6).map(|k| Rect { x: 150 + k % 3 * 300, y: 200 + k / 3 * 250, w: 120, h: 120 }).collect();
        for c in &cards {
            fill(&mut p, *c, 60);
            fill(&mut p, Rect { x: c.x + 50, y: c.y + 40, w: 20, h: 30 }, 240);
        }
        let looks = std::cell::RefCell::new(vec![]);
        // at a glance they take the last card for it; `one`: the "yes" of the best three, each with what lies around it;
        // `near`: which number on the sheet, in the order of the first look, and `each`: the "yes" of each
        let eyes = |glance: f32, one: [f32; 3], near: usize, each: f32| {
            looks.take();
            let looks = &looks;
            move |_: &RgbImage, ask: Look| {
                let n = looks.borrow().len();
                looks.borrow_mut().push(ask.clone());
                let is = |y: f32| vec![1. - y, y];
                Some(match ask {
                    Look::Which(n) => {
                        let mut v: Vec<f32> = (0..=n).map(|i| 0.01 + i as f32 / 1000.).collect();
                        v[n - 1] = glance;
                        vec![v]
                    }
                    Look::Framed => vec![is(one[n - 1])],
                    Look::WhichAndEach(n, _) => {
                        let mut v = vec![0.02; n + 1];
                        v[near] = 0.9;
                        [vec![v], (0..n).map(|i| is(if i == near { each } else { 0.1 })).collect()].concat()
                    }
                    Look::This(_) => unreachable!("nothing was measured"),
                })
            }
        };
        let which = |r: Option<Rect>| r.map(|r| cards.iter().position(|c| c.holds(r.middle())));
        assert_eq!(which(seek(&p, &[known], eyes(0.75, [0.; 3], 0, 0.))), Some(Some(5)), "a glance is enough");
        assert_eq!(looks.borrow().len(), 1);
        // the first one looked at settles it; or the second
        assert_eq!(which(seek(&p, &[known], eyes(0.5, [0.95, 0., 0.], 0, 0.))), Some(Some(5)));
        assert_eq!(*looks.borrow(), [Look::Which(7), Look::Framed]);
        assert_eq!(which(seek(&p, &[known], eyes(0.4, [0.1, 0.95, 0.], 0, 0.))), Some(Some(4)));
        assert_eq!(looks.borrow().len(), 3);
        // none is clear: the sheet decides, and says so if it is none of them
        assert_eq!(which(seek(&p, &[known], eyes(0.1, [0.5, 0.5, 0.5], 1, 0.9))), Some(Some(4)));
        assert_eq!(looks.borrow().last(), Some(&Look::WhichAndEach(7, String::new())));
        assert_eq!(seek(&p, &[known], eyes(0.1, [0.2; 3], 7, 0.1)), None, "it is not there");
    }

    /// Bars of different heights are measured and compared side by side, then each by itself.
    #[test]
    fn shapes_are_compared() {
        let mut p = RgbImage::from_pixel(1200, 800, Rgb([20, 20, 24]));
        let bars: Vec<Rect> = [120, 200, 60, 160, 90, 140].iter().enumerate().map(|(k, &h)| Rect { x: 100 + k as i32 * 120, y: 500 - h, w: 80, h }).collect();
        for b in &bars {
            fill(&mut p, *b, 200);
        }
        let looks = std::cell::RefCell::new(vec![]);
        // `near`: which number, and the "yes" of each; `alone`: the "yes" of the best three
        let eyes = |glance: f32, near: Vec<f32>, each: [f32; 6], alone: [f32; 3]| {
            looks.take();
            let looks = &looks;
            move |_: &RgbImage, ask: Look| {
                let n = looks.borrow().len();
                looks.borrow_mut().push(ask.clone());
                let one = |y: f32| vec![1. - y, y];
                Some(match ask {
                    Look::Which(n) => {
                        let mut v = vec![0.01; n + 1];
                        v[n - 1] = glance;
                        vec![v]
                    }
                    Look::WhichAndEach(..) => [vec![near.clone()], each.map(one).to_vec()].concat(),
                    Look::This(_) => vec![one(alone[n - 2])],
                    Look::Framed => unreachable!("these were measured"),
                })
            }
        };
        let to = |k: usize, sure: f32| { let mut v = vec![0.02; 7]; v[k] = sure; v };
        let only = |k: usize, y: f32| { let mut v = [0.1; 6]; v[k] = y; v };
        // in the order in which the spots were found
        let s = unnamed(spots(&p), &[]);
        assert_eq!(s.len(), 6);
        let which = |r: Option<Rect>| r.map(|r| s.iter().position(|c| *c == r).unwrap());
        assert_eq!(which(seek(&p, &[], eyes(0.95, vec![], [0.; 6], [0.; 3]))), Some(5), "a glance is enough");
        assert_eq!(looks.borrow().len(), 1);
        assert_eq!(which(seek(&p, &[], eyes(0.8, to(2, 0.9), only(2, 0.9), [0.; 3]))), Some(2));
        assert!(matches!(&looks.borrow()[1], Look::WhichAndEach(6, all) if all.contains("tallest")));
        // the sheet leans to one, each by itself says another
        assert_eq!(which(seek(&p, &[], eyes(0.5, to(2, 0.4), [0.1, 0.1, 0.5, 0.4, 0.3, 0.1], [0.05, 0.9, 0.1]))), Some(3));
        assert_eq!(looks.borrow().len(), 5);
        // the first one looked at alone settles it, or nothing on the sheet comes near
        assert_eq!(which(seek(&p, &[], eyes(0.5, to(2, 0.6), only(2, 0.6), [0.95, 0., 0.]))), Some(2));
        assert_eq!(looks.borrow().len(), 3);
        assert_eq!(seek(&p, &[], eyes(0.5, to(6, 0.9), [0.05; 6], [0.; 3])), None);
        assert_eq!(looks.borrow().len(), 2);
        assert_eq!(seek(&p, &[], eyes(0.5, to(6, 0.9), [0.2; 6], [0.1, 0.05, 0.05])), None, "none of them");
        assert_eq!(seek(&p, &[], eyes(0.5, to(2, 0.02), [0.6; 6], [0.7; 3])), None, "all the same");
    }

    /// Forty things of one kind, or one as large as the window: once this ended the search, though the first look knew the place.
    #[test]
    fn many_or_large_do_not_end_it() {
        let mut p = RgbImage::from_pixel(1200, 800, Rgb([20, 20, 24]));
        let cards: Vec<Rect> = (0..40).map(|k| Rect { x: 40 + k % 8 * 140, y: 40 + k / 8 * 140, w: 60, h: 60 }).collect();
        for c in &cards {
            fill(&mut p, *c, 60);
            fill(&mut p, Rect { x: c.x + 20, y: c.y + 15, w: 12, h: 24 }, 240);
        }
        let at = seek(&p, &[], |_, ask| Some(match ask {
            Look::Which(n) => { let mut v = vec![0.01; n + 1]; v[17] = 0.4; vec![v] }
            _ => vec![vec![0.1, 0.9]],
        }));
        assert_eq!(at.map(|r| cards.iter().position(|c| c.holds(r.middle()))), Some(Some(17)));
        // the frame lies about the thing, also at the edge of the window
        for r in [Rect { x: 0, y: 0, w: 30, h: 30 }, Rect { x: 1100, y: 700, w: 100, h: 100 }, Rect { x: 0, y: 0, w: 1200, h: 800 }] {
            assert!(framed(&p, &r).width() >= 840);
        }
        assert!(sheet(&p, &cards[..12]).dimensions() == (1360, 1020) && sheet(&p, &[Rect { x: 0, y: 0, w: 1200, h: 800 }]).width() == 340);
    }

    #[test]
    fn the_ruler() {
        let mut p = RgbImage::from_pixel(900, 400, Rgb([20, 20, 24]));
        let mut put = |r: Rect, c: [u8; 3]| { for y in r.y..r.y + r.h { for x in r.x..r.x + r.w { p.put_pixel(x as u32, y as u32, Rgb(c)) } } r };
        let blue = [60, 140, 255];
        let bars: Vec<Rect> = [120, 200, 60].iter().enumerate().map(|(k, &h)| put(Rect { x: 40 + k as i32 * 60, y: 300 - h, w: 40, h }, blue)).collect();
        let dots: Vec<Rect> = [(40, [230, 60, 60]), (90, [60, 190, 80]), (60, [60, 190, 80])].iter().enumerate().map(|(k, &(w, c))| put(Rect { x: 400 + k as i32 * 120, y: 100, w, h: w }, c)).collect();
        let (all, each) = measured(&p, &bars);
        assert_eq!(all, " Measured, the ones from the tallest to the shortest: number 2, number 1, number 3.");
        assert_eq!(each[0], " Measured among all 3 ones: the second tallest and the second shortest.");
        let (all, each) = measured(&p, &dots);
        assert_eq!(all, " Measured, the red ones from the largest to the smallest: number 1. Measured, the green ones from the largest to the smallest: number 2, number 3.");
        assert_eq!(each[2], " Measured among all 2 green ones: the second largest and the smallest.");
        assert_eq!(measured(&p, &[bars[0], bars[0]]), (String::new(), vec![String::new(); 2]), "one size, nothing to say");
        for c in [[230, 60, 60], [240, 150, 30], [250, 220, 40], [60, 190, 80], [60, 140, 255], [150, 80, 220], [240, 120, 190], [250; 3], [130; 3]].map(|c: [u8; 3]| c.map(|v| v as f32)).iter().zip(["red", "orange", "yellow", "green", "blue", "purple", "pink", "white", "grey"]) {
            assert_eq!(colour(*c.0), c.1);
        }
        // a card with a sign on it is no plain shape
        fill(&mut p, Rect { x: bars[1].x + 10, y: 200, w: 14, h: 20 }, 250);
        assert_eq!(measured(&p, &bars).0, "");
    }

    /// BASIRA_PICTURE=in.png cargo test -p hands what_stands_out -- --ignored
    #[test]
    #[ignore = "needs a picture"]
    fn what_stands_out() {
        let f = std::env::var("BASIRA_PICTURE").unwrap();
        let p = image::open(&f).unwrap().to_rgb8();
        let t = std::time::Instant::now();
        let s = spots(&p);
        println!("{} spots in {} ms", s.len(), t.elapsed().as_millis());
        s.iter().enumerate().for_each(|(i, r)| println!("{}: {} {} {} {}", i + 1, r.x, r.y, r.w, r.h));
        numbered(&p, &s).save(f.replace(".png", "-numbers.png")).unwrap();
    }
}
