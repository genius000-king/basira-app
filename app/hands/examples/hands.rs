//! cargo run -p hands --example hands -- look | '[steps]'
fn main() {
    let mut h = hands::Hands::new().unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(1) });
    let a = std::env::args().nth(1).unwrap_or("look".into());
    if a == "look" {
        let t = std::time::Instant::now();
        println!("{}\n{} ms", h.look(6000), t.elapsed().as_millis());
    } else {
        h.yield_to_mouse = false;
        println!("{}", serde_json::to_string_pretty(&h.run(&serde_json::from_str::<Vec<_>>(&a).expect("a list of steps"))).unwrap().replace("\\n", "\n"));
    }
}
