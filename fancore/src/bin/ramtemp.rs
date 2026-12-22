//! In vị trí các cảm biến nhiệt trên RAM và nhiệt độ của chúng (chỉ đọc, cần quyền admin).
use fancore::smbus::Ram;
use std::time::Duration;

fn main() {
    let ram = match Ram::open() {
        Ok(r) => r,
        Err(e) => return eprintln!("{e}"),
    };
    for slot in ram.addresses() {
        println!("cảm biến ở vị trí {slot}");
    }
    for i in 0..3 {
        if i > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let row: Vec<String> = ram
            .temperatures()
            .into_iter()
            .map(|(slot, t)| format!("vị trí {slot}: {}", t.map_or("--".into(), |t| format!("{t:.2} °C"))))
            .collect();
        println!("{}", row.join("   "));
    }
}
