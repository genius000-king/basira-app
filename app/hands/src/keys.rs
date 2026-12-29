//! Mouse and keyboard.

use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use std::{thread::sleep, time::Duration};

pub struct Keys {
    e: Enigo,
    #[cfg(target_os = "linux")]
    letters: Option<crate::letters::Letters>,
    /// Where the pointer was left; if it is elsewhere, the person has moved it.
    pub left: Option<(i32, i32)>,
}

fn ms(n: u64) {
    sleep(Duration::from_millis(n))
}

fn err(e: impl std::fmt::Display) -> String {
    format!("mouse and keyboard: {e}")
}

fn key(name: &str) -> Result<Key, String> {
    Ok(match name {
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" | "option" => Key::Alt,
        "cmd" | "command" | "super" | "win" | "meta" => Key::Meta,
        // the key that goes with C for copying
        "mod" => if cfg!(target_os = "macos") { Key::Meta } else { Key::Control },
        "enter" | "return" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "page_up" => Key::PageUp,
        "pagedown" | "page_down" => Key::PageDown,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        "plus" | "add" => letter('+'),
        "minus" | "hyphen" | "dash" => letter('-'),
        "asterisk" | "star" | "multiply" | "times" | "×" => letter('*'),
        "slash" | "divide" | "÷" => letter('/'),
        "equal" | "equals" => letter('='),
        "comma" => letter(','),
        "period" | "dot" => letter('.'),
        "percent" => letter('%'),
        n if n.chars().count() == 1 => letter(n.chars().next().unwrap()),
        n => return Err(format!("there is no key called {n:?}")),
    })
}

#[cfg(not(target_os = "macos"))]
fn letter(c: char) -> Key {
    Key::Unicode(c)
}

/// By their place on the keyboard: asking macOS which key gives a letter is allowed on the main thread only.
#[cfg(target_os = "macos")]
fn letter(c: char) -> Key {
    const AT: &[(char, u32)] = &[
        ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7), ('c', 8), ('v', 9), ('b', 11), ('q', 12), ('w', 13), ('e', 14), ('r', 15), ('y', 16), ('t', 17), ('1', 18), ('2', 19), ('3', 20), ('4', 21), ('6', 22), ('5', 23), ('=', 24), ('+', 24), ('9', 25), ('7', 26), ('-', 27), ('8', 28), ('0', 29), (']', 30), ('o', 31), ('u', 32), ('[', 33), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('\'', 39), ('k', 40), (';', 41), ('\\', 42), (',', 43), ('/', 44), ('n', 45), ('m', 46), ('.', 47), ('`', 50),
    ];
    AT.iter().find(|p| p.0 == c).map_or(Key::Unicode(c), |p| Key::Other(p.1))
}

/// Does the way from `a` over `b` to `c` bend by more than 25 degrees?
fn turns(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> bool {
    let (u, v) = (((b.0 - a.0) as f32, (b.1 - a.1) as f32), ((c.0 - b.0) as f32, (c.1 - b.1) as f32));
    u.0 * v.0 + u.1 * v.1 < 0.906 * u.0.hypot(u.1) * v.0.hypot(v.1)
}

impl Keys {
    pub fn new() -> Result<Keys, String> {
        let set = Settings { open_prompt_to_get_permissions: false, ..Settings::default() };
        // first: it takes back what an earlier run has left on the keyboard, or there may be no key free for the other
        #[cfg(target_os = "linux")]
        let letters = crate::letters::Letters::new().ok();
        Ok(Keys {
            e: Enigo::new(&set).map_err(err)?,
            #[cfg(target_os = "linux")]
            letters,
            left: None,
        })
    }

    pub fn at(&self) -> Option<(i32, i32)> {
        self.e.location().ok()
    }

    /// Has a person moved the mouse since we left it?
    pub fn taken(&self) -> bool {
        match (self.left, self.at()) {
            (Some(a), Some(b)) => (a.0 - b.0).abs() + (a.1 - b.1).abs() > 24,
            _ => false,
        }
    }

    pub fn to(&mut self, p: (i32, i32)) -> Result<(), String> {
        self.e.move_mouse(p.0, p.1, Coordinate::Abs).map_err(err)?;
        ms(6);
        self.left = self.at();
        Ok(())
    }

    pub fn click(&mut self, p: (i32, i32), b: Button, times: u32) -> Result<(), String> {
        self.to(p)?;
        for _ in 0..times {
            self.e.button(b, Direction::Press).map_err(err)?;
            ms(12);
            self.e.button(b, Direction::Release).map_err(err)?;
            ms(20);
        }
        Ok(())
    }

    /// The library rests 12 ms after every move of its own accord; for a screen that asks again at once that is too long.
    fn swift(&mut self, f: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        self.e.set_delay(1);
        let r = f(self);
        #[cfg(target_os = "linux")]
        self.e.set_delay(12);
        r
    }

    /// Clicks as short as programs still notice them, the button held down for `held` ms.
    pub fn tap(&mut self, p: (i32, i32), b: Button, times: u32, held: u64) -> Result<(), String> {
        self.swift(|k| {
            k.e.move_mouse(p.0, p.1, Coordinate::Abs).map_err(err)?;
            k.left = Some(p);
            for _ in 0..times {
                k.e.button(b, Direction::Press).map_err(err)?;
                ms(held);
                k.e.button(b, Direction::Release).map_err(err)?;
            }
            Ok(())
        })
    }

    /// The same for dragging: only as many places on the way as a program needs to see that something is dragged.
    pub fn pull(&mut self, a: (i32, i32), b: (i32, i32)) -> Result<(), String> {
        self.swift(|k| {
            k.e.move_mouse(a.0, a.1, Coordinate::Abs).map_err(err)?;
            k.e.button(Button::Left, Direction::Press).map_err(err)?;
            // macOS needs a moment to know that the button is down; what moves before that is not dragged
            let slow = cfg!(target_os = "macos");
            ms(if slow { 25 } else { 0 });
            let go = (1..=6).try_for_each(|i| {
                ms(3);
                k.left = Some((a.0 + (b.0 - a.0) * i / 6, a.1 + (b.1 - a.1) * i / 6));
                k.e.move_mouse(a.0 + (b.0 - a.0) * i / 6, a.1 + (b.1 - a.1) * i / 6, Coordinate::Abs).map_err(err)
            });
            ms(4);
            k.e.button(Button::Left, Direction::Release).map_err(err)?; // never left held down
            ms(if slow { 25 } else { 0 });
            go
        })
    }

    pub fn drag(&mut self, a: (i32, i32), b: (i32, i32)) -> Result<(), String> {
        self.to(a)?;
        self.e.button(Button::Left, Direction::Press).map_err(err)?;
        ms(60);
        let go = (|| {
            for i in 1..=16 {
                self.to((a.0 + (b.0 - a.0) * i / 16, a.1 + (b.1 - a.1) * i / 16))?;
                ms(8);
            }
            ms(60);
            Ok(())
        })();
        self.e.button(Button::Left, Direction::Release).map_err(err)?; // never left held down
        go
    }

    /// Draws a line without lifting the pen; a line of one point is a click. The other end can stop it.
    pub fn trace(&mut self, line: &[(i32, i32)], stop: impl Fn() -> bool) -> Result<(), String> {
        let Some((&a, rest)) = line.split_first() else { return Ok(()) };
        self.swift(|k| {
            k.e.move_mouse(a.0, a.1, Coordinate::Abs).map_err(err)?;
            k.left = Some(a);
            ms(8);
            k.e.button(Button::Left, Direction::Press).map_err(err)?;
            ms(if cfg!(target_os = "macos") { 25 } else { 10 });
            let go = rest.iter().enumerate().take_while(|_| !stop()).try_for_each(|(i, &p)| {
                k.left = Some(p);
                k.e.move_mouse(p.0, p.1, Coordinate::Abs).map_err(err)?;
                // many programs take only the last of several moves that wait for them: none may be lost where the line turns
                ms(if rest.get(i + 1).is_none_or(|n| turns(line[i], p, *n)) { 6 } else { 1 });
                Ok(())
            });
            ms(8);
            k.e.button(Button::Left, Direction::Release).map_err(err)?; // never left held down
            ms(6);
            go
        })
    }

    /// Down is positive, in turns of the wheel.
    pub fn wheel(&mut self, n: i32) -> Result<(), String> {
        self.e.scroll(n, Axis::Vertical).map_err(err)
    }

    pub fn text(&mut self, t: &str) -> Result<(), String> {
        for (i, line) in t.split('\n').enumerate() {
            if i > 0 {
                self.e.key(Key::Return, Direction::Click).map_err(err)?;
            }
            for (j, part) in line.split('\t').enumerate() {
                if j > 0 {
                    self.e.key(Key::Tab, Direction::Click).map_err(err)?;
                }
                if !part.is_empty() {
                    self.line(part)?;
                }
            }
        }
        Ok(())
    }

    fn line(&mut self, t: &str) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        if let Some(l) = &mut self.letters && l.text(t)? {
            return Ok(());
        }
        self.e.text(t).map_err(err)
    }

    /// "ctrl+s", or several one after the other: "Tab Tab Enter"
    pub fn press(&mut self, keys: &str) -> Result<(), String> {
        for chord in keys.split_whitespace() {
            let low = chord.to_lowercase();
            let ks = if low == "+" { vec![letter('+')] } else { low.split('+').filter(|k| !k.is_empty()).map(key).collect::<Result<Vec<_>, _>>()? };
            let Some((last, held)) = ks.split_last() else { continue };
            let mut down = vec![];
            let mut r = Ok(());
            for k in held {
                r = self.e.key(*k, Direction::Press).map_err(err);
                if r.is_err() {
                    break;
                }
                down.push(*k);
                ms(8);
            }
            if r.is_ok() {
                r = self.e.key(*last, Direction::Click).map_err(err);
            }
            ms(8);
            for k in down.into_iter().rev() {
                let _ = self.e.key(k, Direction::Release);
            }
            r?;
            ms(12);
        }
        Ok(())
    }
}
