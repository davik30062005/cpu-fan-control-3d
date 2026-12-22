//! In chip điều khiển quạt, các cổng quạt và nhiệt độ của main để người dùng gửi báo cáo (cần quyền admin).
//! Không chỉnh quạt. Cách dùng: boardinfo [file kết quả]
use fancore::superio::Board;
use std::fmt::Write;

fn report(b: &Board) -> String {
    let mut out = format!("chip: {}\nsố cổng: {}\nquạt CPU biết trước: {:?}\n", b.chip(), b.channels(), b.known_cpu_channel());
    for i in 0..b.channels() {
        let kind = if b.writable(i) { "chỉnh được" } else { "chỉ đọc" };
        let _ = match b.fan(i) {
            Ok(f) => writeln!(out, "{i:>2} {:<16} {kind:<10} rpm {:?}  mức {:.0}%  chỉnh tay {}", b.name(i), f.rpm, f.duty, f.manual),
            Err(e) => writeln!(out, "{i:>2} {:<16} {kind:<10} {e}", b.name(i)),
        };
    }
    let _ = match b.temperatures() {
        Ok(t) => writeln!(out, "nhiệt độ: {t:?}"),
        Err(e) => writeln!(out, "nhiệt độ: {e}"),
    };
    let _ = match b.voltages() {
        Ok(v) => writeln!(out, "điện áp (+12V, +5V, +3.3V, VCore): {v:?}"),
        Err(e) => writeln!(out, "điện áp: {e}"),
    };
    out
}

fn main() {
    let out = Board::open(None).map_or_else(|e| format!("lỗi: {e}\n"), |b| report(&b));
    print!("{out}");
    if let Some(p) = std::env::args().nth(1) {
        if let Err(e) = std::fs::write(&p, out) { eprintln!("không ghi được {p}: {e}") }
    }
}
