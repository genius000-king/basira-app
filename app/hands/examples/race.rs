//! The hands alone on bench/race.html, with a rule where the model would be: how fast could it be at most?
//! cargo run --release -p hands --example race
use hands::{Element, Role, Window};
fn main() {
    let mut h = hands::Hands::new().unwrap();
    h.rules.send = hands::gate::Rule::Allow; // one of the answers is called "Send"
    let (mut before, mut n, mut t) = (String::new(), 0, vec![]);
    let start = std::time::Instant::now();
    let mut last = start;
    let sign = |es: &[Element]| es.iter().map(|e| format!("{}{}{}", e.name, e.enabled, e.value)).collect::<Vec<_>>().join("|");
    while last.elapsed().as_millis() < 2500 {
        let t0 = std::time::Instant::now();
        let Some((w, es)): Option<(Window, Vec<Element>)> = h.page_view() else { continue };
        let s = sign(&es);
        if s == before && last.elapsed().as_millis() < 1200 { continue }
        if h.page_view().is_none_or(|p| sign(&p.1) != s) { continue }
        let read = t0.elapsed().as_micros() as f64 / 1000.;
        before = s;
        let said: Vec<&str> = es.iter().filter(|e| !e.role.acts()).map(|e| e.name.as_str()).collect();
        let all = said.join(" ");
        let beats = [("pressed Rock", "Paper"), ("pressed Paper", "Scissors"), ("pressed Scissors", "Rock")];
        let hit = if let Some(f) = es.iter().find(|e| e.role == Role::Field && e.value.is_empty()) {
            said.iter().find(|x| x.len() == 7 && x.contains('-')).map(|c| (f, Some(*c)))
        } else {
            let b: Vec<&Element> = es.iter().filter(|e| e.role == Role::Button && e.enabled).collect();
            beats.iter().find(|x| all.contains(x.0)).and_then(|x| b.iter().find(|e| e.name == x.1)).or_else(|| b.iter().find(|e| all.contains(&format!("Press {}", e.name)) || all.contains(&format!("اضغط {}", e.name)))).or(b.first()).map(|e| (*e, None))
        };
        let Some((e, write)) = hit else { continue };
        let t1 = std::time::Instant::now();
        if let Err(x) = h.quick(&w, e, &es, write.map_or(hands::Quick::Click, |t| hands::Quick::Write(t, true))) { println!("{x:?}"); break }
        t.push((read, t1.elapsed().as_micros() as f64 / 1000.));
        n += 1;
        last = std::time::Instant::now();
    }
    let mid = |k: usize| { let mut v: Vec<f64> = t.iter().map(|x| if k == 0 { x.0 } else { x.1 }).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
    println!("{n} moves, {:.1} s, read {:.1} ms, act {:.1} ms", (last - start).as_secs_f64(), mid(0), mid(1));
}
