//! The colours of a paint program are seldom named by it. They can be measured: no model is needed to find the red one.

use crate::Rect;
use image::RgbImage;

const NAMES: &[(&str, [i32; 3])] = &[
    ("black", [0; 3]), ("white", [255; 3]), ("grey", [128; 3]), ("gray", [128; 3]), ("light grey", [200; 3]), ("light gray", [200; 3]), ("dark grey", [80; 3]), ("dark gray", [80; 3]), ("silver", [192; 3]),
    ("red", [255, 0, 0]), ("dark red", [128, 0, 0]), ("maroon", [128, 0, 0]), ("orange", [255, 140, 0]), ("brown", [130, 66, 10]), ("yellow", [255, 255, 0]), ("light yellow", [255, 255, 128]), ("gold", [255, 215, 0]), ("beige", [245, 245, 220]), ("olive", [128, 128, 0]),
    ("green", [0, 170, 0]), ("dark green", [0, 100, 0]), ("light green", [128, 255, 128]), ("lime", [0, 255, 0]), ("cyan", [0, 255, 255]), ("turquoise", [64, 224, 208]), ("teal", [0, 128, 128]),
    ("blue", [0, 0, 255]), ("dark blue", [0, 0, 128]), ("navy", [0, 0, 128]), ("light blue", [128, 170, 255]), ("purple", [128, 0, 128]), ("violet", [150, 60, 220]), ("magenta", [255, 0, 255]), ("pink", [255, 150, 180]),
    ("أسود", [0; 3]), ("أبيض", [255; 3]), ("رمادي", [128; 3]), ("أحمر", [255, 0, 0]), ("برتقالي", [255, 140, 0]), ("بني", [130, 66, 10]), ("أصفر", [255, 255, 0]), ("أخضر", [0, 170, 0]), ("أزرق", [0, 0, 255]), ("بنفسجي", [128, 0, 128]), ("وردي", [255, 150, 180]),
];

/// "the orange colour", "dark red", "#ff8000": the colour, if the words say one and nothing else.
pub fn meant(words: &str) -> Option<[i32; 3]> {
    let w = words.trim().to_lowercase();
    if let Some(h) = w.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii()) {
        let n = i32::from_str_radix(h, 16).ok()?;
        return Some([n >> 16, n >> 8 & 255, n & 255]);
    }
    let rest: Vec<&str> = w.split_whitespace().filter(|w| !["the", "colour", "color", "swatch", "اللون", "لون"].contains(w)).collect();
    let rest = rest.join(" ");
    let bare = rest.strip_prefix("ال").map(|r| [r.to_string(), format!("أ{}", r.trim_start_matches('أ'))]);
    NAMES.iter().find(|n| n.0 == rest || bare.as_ref().is_some_and(|b| b.contains(&n.0.to_string()))).map(|n| n.1)
}

/// Fields of one size and many colours in a row: a palette. The field in it that comes nearest to this colour.
pub fn swatch(p: &RgbImage, want: [i32; 3]) -> Option<Rect> {
    let (w, h) = (p.width() as i32, p.height() as i32);
    let at = |x: i32, y: i32| p.get_pixel(x as u32, y as u32).0;
    const MOST: i32 = 72;
    let mut cells: Vec<(Rect, [u8; 3])> = vec![];
    for y in (3..h).step_by(6) {
        let mut x = 3;
        while x < w {
            let c = at(x, y);
            let far = |dx: i32, dy: i32| (1..=MOST).take_while(|k| { let (a, b) = (x + dx * k, y + dy * k); a >= 0 && b >= 0 && a < w && b < h && at(a, b) == c }).count() as i32;
            let right = far(1, 0);
            let wide = if right < MOST { right + far(-1, 0) + 1 } else { MOST };
            if (10..MOST).contains(&wide) {
                let (up, down) = (far(0, -1), far(0, 1));
                let r = Rect { x: x + right + 1 - wide, y: y - up, w: wide, h: up + down + 1 };
                // full of the one colour, corner to corner
                let full = (10..MOST).contains(&r.h) && r.w < r.h * 3 && r.h < r.w * 3 && [(2, 2), (r.w - 3, 2), (2, r.h - 3), (r.w - 3, r.h - 3)].iter().all(|q| at(r.x + q.0, r.y + q.1) == c);
                if full && !cells.iter().any(|q| q.0 == r) {
                    cells.push((r, c))
                }
            }
            x += right.max(5) + 1;
        }
    }
    let same = |a: &Rect, b: &Rect| (a.w - b.w).abs() <= 2 && (a.h - b.h).abs() <= 2;
    let mates = |r: &Rect| {
        let mut row: Vec<[u8; 3]> = cells.iter().filter(|q| same(&q.0, r) && ((q.0.y - r.y).abs() <= 2 || (q.0.x - r.x).abs() <= 2)).map(|q| q.1).collect();
        row.sort();
        row.dedup();
        row.len()
    };
    let far = |c: &[u8; 3]| (0..3).map(|i| (c[i] as i32 - want[i]).pow(2)).sum::<i32>();
    cells.iter().filter(|q| far(&q.1) <= 100 * 100 && mates(&q.0) >= 5).min_by_key(|q| far(&q.1)).map(|q| q.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn the_red_one() {
        assert_eq!(meant("the Orange colour"), Some([255, 140, 0]));
        assert_eq!(meant("#0a0B10"), Some([10, 11, 16]));
        assert_eq!((meant("dark red"), meant("اللون الأحمر"), meant("برتقالي")), (Some([128, 0, 0]), Some([255, 0, 0]), Some([255, 140, 0])));
        assert!([ "the red square", "Orange juice", "Colors", "#12", ""].iter().all(|w| meant(w).is_none()));
        let mut p = RgbImage::from_pixel(700, 400, Rgb([240; 3]));
        let mut put = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| for b in y..y + h { for a in x..x + w { p.put_pixel(a, b, Rgb(c)) } };
        // a drawing with a large red field and a small red mark, and below it the palette, field beside field
        put(100, 40, 300, 200, [255, 0, 0]);
        put(500, 60, 24, 24, [255, 0, 0]);
        for (k, c) in [[0; 3], [128; 3], [255, 0, 0], [255, 128, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [128, 64, 0]].into_iter().enumerate() {
            put(200 + k as u32 * 26, 330, 26, 24, c)
        }
        let find = |w: &str| swatch(&p, meant(w).unwrap()).map(|r| ((r.x - 200) / 26, r.y));
        assert_eq!((find("red"), find("orange"), find("brown"), find("black")), (Some((2, 330)), Some((3, 330)), Some((7, 330)), Some((0, 330))));
        assert_eq!(find("violet"), None, "nothing that comes near");
        assert_eq!(swatch(&RgbImage::from_pixel(300, 300, Rgb([255, 0, 0])), [255, 0, 0]), None);
    }
}
