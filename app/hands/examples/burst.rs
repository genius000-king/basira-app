//! Many presses in one go: does a single one get lost? On bench/race.html?level=2&parts=many,dots
//! cargo run --release -p hands --example burst
use hands::{Element, Quick, Role};
fn main() {
    let mut h = hands::Hands::new().unwrap();
    h.page_view(); // the first look finds the page inside the window
    let (mut lost, mut all) = (0, 0);
    for _ in 0..9 {
        let Some((w, es)) = h.page_view() else { continue };
        let b: Vec<&Element> = es.iter().filter(|e| e.role == Role::Button && e.enabled).collect();
        let Some((last, rest)) = b.split_last() else { break };
        let t = std::time::Instant::now();
        for e in rest.iter().chain([last]) {
            h.quick(&w, e, &es, Quick::Click).unwrap();
        }
        let ms = t.elapsed().as_micros() as f64 / 1000.;
        std::thread::sleep(std::time::Duration::from_millis(700));
        let still = h.page_view().is_some_and(|p| p.1.iter().any(|e| e.name == rest.first().map_or("", |e| &e.name)));
        all += b.len();
        lost += usize::from(still && rest.len() > 1);
        println!("{} presses in {ms:.0} ms, the last one {}", b.len(), if still && rest.len() > 1 { "LOST" } else { "arrived" });
    }
    println!("{all} presses, {lost} screens without their last one");
}
