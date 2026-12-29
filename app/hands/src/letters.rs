//! Writing any text on X11, whatever the keyboard is.
//!
//! What the keyboard can give is typed on it. For all other letters a key that is not used gets the letter for a while, and a
//! usual keyboard has fewer than thirty of those: so each takes two letters, all that a text needs are set before the first is
//! typed, and programs get time to hear of it. If the keys change while they are typed, a program reads the wrong letter.

use std::{collections::HashMap, thread::sleep, time::Duration, time::Instant};
use x11rb::{
    connection::Connection as _,
    protocol::{
        xkb::{self, ConnectionExt as _},
        xproto::{AtomEnum, ConnectionExt as _, KeyButMask, PropMode},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const HEAR: Duration = Duration::from_millis(90);

pub struct Letters {
    x: RustConnection,
    root: u32,
    shift: u8,
    /// a letter that the keyboard has: its key, whether with shift; for each of the first two layouts
    own: [HashMap<u32, (u8, bool)>; 2],
    /// the keys that are lent, with their two letters (0: none)
    lent: Vec<(u8, [u32; 2])>,
    last: Instant,
}

fn sym(c: char) -> u32 {
    match c as u32 {
        n @ (0x20..=0x7e | 0xa0..=0xff) => n,
        n => 0x0100_0000 | n,
    }
}

fn say(e: impl std::fmt::Display) -> String {
    format!("the keyboard: {e}")
}

impl Letters {
    pub fn new() -> Result<Letters, String> {
        let (x, n) = x11rb::connect(None).map_err(say)?;
        let root = x.setup().roots[n].root;
        let (min, max) = (x.setup().min_keycode, x.setup().max_keycode);
        let mark = x.intern_atom(false, b"_BASIRA_KEYS").map_err(say)?.reply().map_err(say)?.atom;
        // an earlier run that was ended by force could not give its keys back
        let old = x.get_property(true, root, mark, AtomEnum::CARDINAL, 0, 256).map_err(say)?.reply().map_err(say)?.value;
        for k in old.into_iter().filter(|k| (min..=max).contains(k)) {
            x.change_keyboard_mapping(1, k, 1, &[0]).map_err(say)?;
        }
        x.sync().map_err(say)?;
        let map = x.get_keyboard_mapping(min, max - min + 1).map_err(say)?.reply().map_err(say)?;
        let (mut own, mut free) = ([HashMap::new(), HashMap::new()], vec![]);
        for (i, s) in map.keysyms.chunks(map.keysyms_per_keycode.max(1) as usize).enumerate() {
            let k = min + i as u8;
            if s.iter().all(|s| *s == 0) {
                free.push(k);
            }
            for (g, own) in own.iter_mut().enumerate() {
                for level in 0..2 {
                    if let Some(s) = s.get(g * 2 + level).filter(|s| **s != 0) {
                        own.entry(*s).or_insert((k, level == 1));
                    }
                }
            }
        }
        let m = x.get_modifier_mapping().map_err(say)?.reply().map_err(say)?;
        let shift = m.keycodes.iter().take(m.keycodes_per_modifier() as usize).copied().find(|k| *k != 0).ok_or("the keyboard has no shift key")?;
        x.xkb_use_extension(1, 0).map_err(say)?.reply().map_err(say)?;
        x.change_property8(PropMode::REPLACE, root, mark, AtomEnum::CARDINAL, &free).map_err(say)?;
        x.sync().map_err(say)?;
        // a few are left to the library that presses single keys
        let left = (free.len() / 4).clamp(1, 3);
        let lent = free.into_iter().skip(left).map(|k| (k, [0, 0])).collect();
        Ok(Letters { x, root, shift, own, lent, last: Instant::now() - HEAR })
    }

    /// Two letters on each of these keys, the same in both layouts.
    fn lend(&self, keys: &[(u8, [u32; 2])]) -> Result<(), String> {
        for (k, [a, b]) in keys {
            let (a, b) = (if *a == 0 { *b } else { *a }, if *b == 0 { *a } else { *b });
            self.x.change_keyboard_mapping(1, *k, 4, &[a, b, a, b]).map_err(say)?;
        }
        self.x.sync().map_err(say)
    }

    fn lent(&self, s: u32) -> Option<(u8, bool)> {
        self.lent.iter().find_map(|(k, two)| two.iter().position(|t| *t == s).map(|i| (*k, i == 1)))
    }

    /// Every one of these letters has a key after this. There are never more of them than places.
    fn ready(&mut self, need: &[u32]) -> Result<(), String> {
        let missing: Vec<u32> = need.iter().copied().filter(|s| self.lent(*s).is_none()).collect();
        if missing.is_empty() {
            return Ok(());
        }
        let places = |l: &[(u8, [u32; 2])], free: &dyn Fn(u32) -> bool| -> Vec<(usize, usize)> { (0..2).flat_map(|j| (0..l.len()).map(move |i| (i, j))).filter(|&(i, j)| free(l[i].1[j])).collect() };
        let mut at = places(&self.lent, &|s| s == 0);
        if at.len() < missing.len() {
            // letters of earlier texts make room; whoever still reads them is given the time
            sleep(HEAR.saturating_sub(self.last.elapsed()));
            at.extend(places(&self.lent, &|s| s != 0 && !need.contains(&s)));
        }
        let mut new: Vec<usize> = vec![];
        for (s, (i, j)) in missing.into_iter().zip(at) {
            self.lent[i].1[j] = s;
            if !new.contains(&i) {
                new.push(i)
            }
        }
        self.lend(&new.into_iter().map(|i| self.lent[i]).collect::<Vec<_>>())?;
        sleep(HEAR);
        Ok(())
    }

    /// Types a line. `Ok(false)`: this keyboard has no key to lend, and the text needs one.
    pub fn text(&mut self, t: &str) -> Result<bool, String> {
        let layout = self.x.xkb_get_state(xkb::ID::USE_CORE_KBD.into()).map_err(say)?.reply().map_err(say)?.group;
        let layout = u8::from(layout) as usize;
        let caps = self.x.query_pointer(self.root).map_err(say)?.reply().map_err(say)?.mask.contains(KeyButMask::LOCK);
        let own = |l: &Letters, s: u32| l.own.get(layout).and_then(|o| o.get(&s)).copied();
        let all: Vec<char> = t.chars().filter(|c| !c.is_control()).collect();
        let room = self.lent.len() * 2;
        let mut from = 0;
        while from < all.len() {
            let (mut need, mut to) = (vec![], from);
            while to < all.len() {
                let s = sym(all[to]);
                if own(self, s).is_none() && !need.contains(&s) {
                    if need.len() == room {
                        break;
                    }
                    need.push(s);
                }
                to += 1;
            }
            if to == from {
                return Ok(false);
            }
            self.ready(&need)?;
            let mut held = false;
            for c in &all[from..to] {
                let s = sym(*c);
                let mine = own(self, s);
                let Some((k, mut up)) = mine.or_else(|| self.lent(s)) else { return Err(say("a letter has no key")) };
                if caps && mine.is_some() && c.is_alphabetic() {
                    up = !up;
                }
                if up != held {
                    self.send(self.shift, up)?;
                    held = up;
                }
                self.send(k, true)?;
                self.send(k, false)?;
                self.x.flush().map_err(say)?;
                sleep(Duration::from_millis(2));
            }
            if held {
                self.send(self.shift, false)?;
            }
            self.x.sync().map_err(say)?;
            self.last = Instant::now();
            from = to;
        }
        Ok(true)
    }

    fn send(&self, k: u8, down: bool) -> Result<(), String> {
        self.x.xtest_fake_input(if down { 2 } else { 3 }, k, 0, x11rb::NONE, 0, 0, 0).map_err(say)?;
        Ok(())
    }
}

impl Drop for Letters {
    fn drop(&mut self) {
        let used: Vec<u8> = self.lent.iter().filter(|(_, t)| *t != [0, 0]).map(|l| l.0).collect();
        if !used.is_empty() {
            sleep((HEAR * 2).saturating_sub(self.last.elapsed()));
        }
        for k in used {
            let _ = self.x.change_keyboard_mapping(1, k, 1, &[0]);
        }
        let _ = self.x.sync();
    }
}
