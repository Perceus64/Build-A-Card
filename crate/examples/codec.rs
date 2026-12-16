//! cargo run --example codec -- decode <payload> | encode <json>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = match a.get(1).map(String::as_str) {
        Some("decode") => card_core::decode(&a[2]),
        Some("encode") => card_core::encode(&a[2]),
        _ => Err("usage: codec encode|decode <text>".into()),
    };
    match out { Ok(s) => println!("{s}"), Err(e) => { eprintln!("{e}"); std::process::exit(1) } }
}
