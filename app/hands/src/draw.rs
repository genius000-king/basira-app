//! Drawing by hand: paths as SVG writes them, on a paper that is 100 wide and 100 high, whatever its real size.

use crate::Rect;
use image::RgbImage;

type P = (f32, f32);

/// The lines that a path stands for, as points that lie close together. `M` begins a new line; a line of one point is a click.
pub fn lines(d: &str) -> Result<Vec<Vec<P>>, String> {
    let mut words: Vec<Result<char, f32>> = vec![];
    let mut n = String::new();
    let mut arc = None; // in an arc the two flags may stand without a space: "0 01"
    let end = |n: &mut String, words: &mut Vec<Result<char, f32>>| -> Result<bool, String> {
        if n.is_empty() {
            return Ok(false);
        }
        words.push(Err(n.parse().map_err(|_| format!("{n:?} is no number"))?));
        n.clear();
        Ok(true)
    };
    for c in d.chars() {
        let flag = matches!(arc, Some(k) if (k % 7 == 3 || k % 7 == 4) && n.is_empty());
        match c {
            '0' | '1' if flag => {
                words.push(Err((c == '1') as u8 as f32));
                arc = arc.map(|k| k + 1);
            }
            '0'..='9' => n.push(c),
            '.' if n.contains('.') => {
                end(&mut n, &mut words)?;
                arc = arc.map(|k| k + 1);
                n.push(c)
            }
            '.' => n.push(c),
            'e' | 'E' if !n.is_empty() => n.push('e'),
            '-' | '+' if n.ends_with('e') => n.push(c),
            _ => {
                if end(&mut n, &mut words)? {
                    arc = arc.map(|k| k + 1);
                }
                match c {
                    '-' => n.push(c),
                    '+' | ',' => {}
                    c if c.is_whitespace() => {}
                    c if "MLHVCSQTAZ".contains(c.to_ascii_uppercase()) => {
                        words.push(Ok(c));
                        arc = c.eq_ignore_ascii_case(&'a').then_some(0);
                    }
                    c => return Err(format!("a path has no {c:?}")),
                }
            }
        }
    }
    end(&mut n, &mut words)?;
    let mut out: Vec<Vec<P>> = vec![];
    let (mut at, mut from): (P, P) = ((0., 0.), (0., 0.));
    let (mut cmd, mut hand): (char, Option<(char, P)>) = (' ', None);
    let (mut i, mut closed) = (0, false);
    while i < words.len() {
        if let Ok(c) = words[i] {
            cmd = c;
            i += 1;
            if c.eq_ignore_ascii_case(&'z') {
                if let Some(l) = out.last_mut() {
                    l.push(from)
                }
                (at, hand, closed) = (from, None, true);
                continue;
            }
        }
        let up = cmd.to_ascii_uppercase();
        let many = match up { 'M' | 'L' | 'T' => 2, 'H' | 'V' => 1, 'S' | 'Q' => 4, 'C' => 6, 'A' => 7, _ => return Err("a path begins with M".into()) };
        let v: Vec<f32> = words[i..].iter().take(many).map_while(|w| w.err()).collect();
        if v.len() < many {
            return Err(format!("{cmd:?} needs {many} numbers"));
        }
        i += many;
        let (dx, dy) = if cmd.is_ascii_lowercase() { at } else { (0., 0.) };
        let p = |k: usize| (v[k] + dx, v[k + 1] + dy);
        if up == 'M' {
            (at, from, closed) = (p(0), p(0), false);
            out.push(vec![at]);
            // more pairs behind it are lines
            (cmd, hand) = (if cmd == 'm' { 'l' } else { 'L' }, None);
            continue;
        }
        if out.is_empty() {
            return Err("a path begins with M".into());
        }
        if std::mem::take(&mut closed) {
            out.push(vec![at]); // behind a Z without an M
        }
        let l = out.last_mut().expect("begun above");
        let back = |k: char| match hand { Some((h, q)) if h == k => (2. * at.0 - q.0, 2. * at.1 - q.1), _ => at };
        let bend = |l: &mut Vec<P>, a: P, b: P, c: P, d: P| {
            for t in 1..=24 {
                let (t, u) = (t as f32 / 24., 1. - t as f32 / 24.);
                let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
                l.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
            }
        };
        let quad = |l: &mut Vec<P>, q: P, to: P| bend(l, at, (at.0 + (q.0 - at.0) * 2. / 3., at.1 + (q.1 - at.1) * 2. / 3.), (to.0 + (q.0 - to.0) * 2. / 3., to.1 + (q.1 - to.1) * 2. / 3.), to);
        let (to, h) = match up {
            'H' => ((v[0] + dx, at.1), None),
            'V' => ((at.0, v[0] + dy), None),
            'L' => (p(0), None),
            'C' => { bend(l, at, p(0), p(2), p(4)); (p(4), Some(('C', p(2)))) }
            'S' => { bend(l, at, back('C'), p(0), p(2)); (p(2), Some(('C', p(0)))) }
            'Q' => { quad(l, p(0), p(2)); (p(2), Some(('Q', p(0)))) }
            'T' => { let q = back('Q'); quad(l, q, p(0)); (p(0), Some(('Q', q))) }
            _ => { bow(l, at, (v[0].abs(), v[1].abs()), v[2], v[3] != 0., v[4] != 0., p(5)); (p(5), None) }
        };
        l.push(to);
        (at, hand) = (to, h);
    }
    Ok(out)
}

/// A piece of an ellipse, as the SVG standard reckons it (F.6.5).
fn bow(l: &mut Vec<P>, a: P, r: P, turn: f32, large: bool, sweep: bool, b: P) {
    if r.0 < 1e-3 || r.1 < 1e-3 || a == b {
        return;
    }
    let (s, c) = turn.to_radians().sin_cos();
    let (mx, my) = ((a.0 - b.0) / 2., (a.1 - b.1) / 2.);
    let (x, y) = (c * mx + s * my, -s * mx + c * my);
    let grow = ((x / r.0).powi(2) + (y / r.1).powi(2)).sqrt().max(1.);
    let (rx, ry) = (r.0 * grow, r.1 * grow);
    let below = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (((rx * ry).powi(2) - below).max(0.) / below).sqrt() * if large == sweep { -1. } else { 1. };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let (from, to) = (((y - cy) / ry).atan2((x - cx) / rx), ((-y - cy) / ry).atan2((-x - cx) / rx));
    let full = std::f32::consts::TAU;
    let mut by = (to - from) % full;
    if sweep && by < 0. { by += full } else if !sweep && by > 0. { by -= full }
    for i in 1..=36 {
        let (v, u) = (from + by * i as f32 / 36.).sin_cos();
        let (x, y) = (rx * u + cx, ry * v + cy);
        l.push((c * x - s * y + (a.0 + b.0) / 2., s * x + c * y + (a.1 + b.1) / 2.));
    }
}

/// The largest empty place of one colour in a picture: that is where one draws.
pub fn paper(p: &RgbImage) -> Option<Rect> {
    const STEP: u32 = 4;
    let (w, h) = ((p.width() / STEP) as usize, (p.height() / STEP) as usize);
    let at = |x: usize, y: usize| p.get_pixel(x as u32 * STEP, y as u32 * STEP).0;
    let mut high = vec![0usize; w]; // how far the colour of this point goes on upwards
    let mut best = (0, Rect { x: 0, y: 0, w: 0, h: 0 });
    for y in 0..h {
        for x in 0..w {
            high[x] = if y > 0 && at(x, y) == at(x, y - 1) { high[x] + 1 } else { 1 };
        }
        let mut open: Vec<(usize, usize)> = vec![]; // from, height
        for x in 0..=w {
            let new = x == w || x > 0 && at(x, y) != at(x - 1, y);
            let mut from = x;
            while let Some(&(f, t)) = open.last() {
                if !new && t <= high[x] {
                    break;
                }
                if t * (x - f) > best.0 {
                    best = (t * (x - f), Rect { x: (f as u32 * STEP) as i32, y: ((y + 1 - t) as u32 * STEP) as i32, w: ((x - f) as u32 * STEP) as i32, h: (t as u32 * STEP) as i32 });
                }
                open.pop();
                from = f;
            }
            if x < w {
                let from = if new { x } else { from };
                if open.last().is_none_or(|o| o.1 < high[x]) {
                    open.push((from, high[x]))
                }
            }
        }
    }
    let r = best.1;
    // not the rim: it may already belong to what lies beside it
    (r.w >= 100 && r.h >= 100).then(|| Rect { x: r.x + 3, y: r.y + 3, w: r.w - 8, h: r.h - 8 })
}

/// From the paper of 100 by 100, the largest square in the middle, to the screen. What goes beyond it stays on the paper.
pub fn place(r: &Rect, p: P) -> (i32, i32) {
    let k = r.w.min(r.h) as f32 / 100.;
    let (x, y) = (r.x as f32 + r.w as f32 / 2. + (p.0 - 50.) * k, r.y as f32 + r.h as f32 / 2. + (p.1 - 50.) * k);
    ((x.round() as i32).clamp(r.x, r.x + r.w - 1), (y.round() as i32).clamp(r.y, r.y + r.h - 1))
}

/// The way of the pointer: a point every few pixels and none twice.
pub fn way(r: &Rect, l: &[P], every: f32) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = vec![];
    for p in l.iter().map(|p| place(r, *p)) {
        let Some(&a) = out.last() else { out.push(p); continue };
        let far = ((p.0 - a.0) as f32).hypot((p.1 - a.1) as f32);
        // of the many points of a small curve not every one is needed
        if far < every / 3. {
            continue;
        }
        let n = (far / every).ceil() as i32;
        out.extend((1..=n).map(|i| (a.0 + (p.0 - a.0) * i / n, a.1 + (p.1 - a.1) * i / n)));
    }
    if let Some(end) = l.last().map(|p| place(r, *p)) && l.len() > 1 && out.last() != Some(&end) {
        out.push(end)
    }
    out
}

/// What a pour of colour at this point would meet.
#[derive(Debug, PartialEq)]
pub enum Pour {
    /// an area with a line all around it, and the first of its dots: the same for every point in it
    Shut(usize),
    /// it reaches the edge of the paper: the colour would run over everything
    Open,
    /// the line itself
    Line,
}

const LIKE: i32 = 40 * 40;
fn far(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).pow(2)).sum()
}

/// `p` is the paper as it looks now, `ink` the colour of the lines.
pub fn pour(p: &RgbImage, at: (i32, i32), ink: Option<[u8; 3]>) -> Pour {
    let (w, h) = (p.width() as i32, p.height() as i32);
    let c = p.get_pixel(at.0.clamp(0, w - 1) as u32, at.1.clamp(0, h - 1) as u32).0;
    if ink.is_some_and(|i| far(i, c) <= LIKE) {
        return Pour::Line;
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut todo = vec![(at.0.clamp(0, w - 1), at.1.clamp(0, h - 1))];
    let (mut many, mut first) = (0, usize::MAX);
    while let Some((x, y)) = todo.pop() {
        if x < 0 || y < 0 || x >= w || y >= h {
            return Pour::Open;
        }
        let k = (y * w + x) as usize;
        if seen[k] || far(p.get_pixel(x as u32, y as u32).0, c) > LIKE {
            continue;
        }
        seen[k] = true;
        many += 1;
        first = first.min(k);
        todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    // the soft rim of a line is no area
    if many < 30 { Pour::Line } else { Pour::Shut(first) }
}

/// The area that was meant when the point lies on a line: the nearest one that is shut, not farther than this.
pub fn beside(p: &RgbImage, at: (i32, i32), ink: Option<[u8; 3]>, most: i32) -> Option<((i32, i32), usize)> {
    (3..=most).step_by(3).find_map(|r| {
        (0..16).map(|k| k as f32 * std::f32::consts::TAU / 16.).map(|a| (at.0 + (r as f32 * a.cos()) as i32, at.1 + (r as f32 * a.sin()) as i32)).filter(|q| q.0 > 0 && q.1 > 0 && q.0 < p.width() as i32 && q.1 < p.height() as i32).find_map(|q| if let Pour::Shut(k) = pour(p, q, ink) { Some((q, k)) } else { None })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn near(a: P, b: P) -> bool {
        (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
    }

    #[test]
    fn paths() {
        assert_eq!(lines("M10 20 30,40l5-5h10V0z").unwrap(), [vec![(10., 20.), (30., 40.), (35., 35.), (45., 35.), (45., 0.), (10., 20.)]]);
        assert_eq!(lines("M50 60").unwrap(), [vec![(50., 60.)]]);
        assert_eq!(lines("M1 1L2 2M5 5L6 6").unwrap().len(), 2);
        assert_eq!(lines("M1 1L2 2zL9 9").unwrap(), [vec![(1., 1.), (2., 2.), (1., 1.)], vec![(1., 1.), (9., 9.)]]);
        assert_eq!(lines("M.5.5-1-1").unwrap(), [vec![(0.5, 0.5), (-1., -1.)]]);
        for bad in ["L1 2", "M1", "M1 2 C3 4", "M1 2 X", "hello", "M1 2 3-"] {
            assert!(lines(bad).is_err(), "{bad}")
        }
        // two half circles: every point is as far from the middle as it should be
        for d in ["M40 50a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M40 50a10 10 0 1020 0a10 10 0 10-20 0"] {
            let l = lines(d).unwrap().remove(0);
            assert!(l.iter().all(|p| ((p.0 - 50.).hypot(p.1 - 50.) - 10.).abs() < 0.01), "{l:?}");
            assert!(l.iter().any(|p| near(*p, (50., 60.))) && l.iter().any(|p| near(*p, (50., 40.))), "{l:?}");
        }
        let c = lines("M0 0C0 10 10 10 10 0S20-10 20 0").unwrap().remove(0);
        assert!(c.iter().any(|p| near(*p, (5., 7.5))) && c.iter().any(|p| near(*p, (15., -7.5))), "{c:?}");
        let q = lines("M0 0Q5 10 10 0T20 0").unwrap().remove(0);
        assert!(q.iter().any(|p| near(*p, (5., 5.))) && q.iter().any(|p| near(*p, (15., -5.))), "{q:?}");
    }

    #[test]
    fn the_paper() {
        let mut p = RgbImage::from_pixel(800, 600, Rgb([230, 230, 230]));
        let sheet = Rect { x: 200, y: 80, w: 560, h: 480 };
        for y in sheet.y..sheet.y + sheet.h {
            for x in sheet.x..sheet.x + sheet.w {
                p.put_pixel(x as u32, y as u32, Rgb([255; 3]))
            }
        }
        for x in 0..200 {
            for y in (0..600).step_by(24) {
                p.put_pixel(x, y, Rgb([0; 3]))
            }
        }
        let r = paper(&p).unwrap();
        assert!((r.x - 203).abs() <= 4 && (r.y - 83).abs() <= 4 && (r.w - 552).abs() <= 8 && (r.h - 472).abs() <= 8, "{r:?}");
        assert!(paper(&RgbImage::from_pixel(90, 90, Rgb([1; 3]))).is_none());
        let mid = place(&r, (50., 50.));
        assert!((mid.0 - 480).abs() < 5 && (mid.1 - 320).abs() < 5, "{mid:?}");
        assert!(r.holds(place(&r, (-900., 900.))), "never beside the paper");
        let w = way(&r, &[(10., 10.), (90., 10.)], 5.);
        assert!(w.len() > 60 && w.windows(2).all(|p| (p[1].0 - p[0].0) <= 5 && p[1].1 == p[0].1), "{w:?}");
        assert_eq!(way(&r, &[(50., 50.)], 5.).len(), 1);
    }

    #[test]
    fn colour_stays_inside() {
        let mut p = RgbImage::from_pixel(300, 300, image::Rgb([255; 3]));
        let mut put = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| for b in y..y + h { for a in x..x + w { p.put_pixel(a, b, image::Rgb(c)) } };
        // a shut box, and one with a gap below
        put(50, 50, 80, 80, [0; 3]);
        put(58, 58, 64, 64, [255; 3]);
        put(180, 50, 80, 80, [0; 3]);
        put(188, 58, 64, 72, [255; 3]);
        let ink = Some([0; 3]);
        assert_eq!((pour(&p, (90, 90), ink), pour(&p, (220, 90), ink), pour(&p, (20, 20), ink), pour(&p, (54, 90), ink)), (Pour::Shut(58 * 300 + 58), Pour::Open, Pour::Open, Pour::Line));
        let (near, area) = beside(&p, (54, 90), ink, 12).unwrap();
        assert_eq!(Pour::Shut(area), pour(&p, (120, 120), ink));
        assert!((58..122).contains(&near.0) && (58..122).contains(&near.1));
        assert_eq!(beside(&p, (184, 90), ink, 12), None, "no shut area near the open box");
    }
}
