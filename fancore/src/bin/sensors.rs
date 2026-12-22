//! Đọc cảm biến mỗi giây rồi in thống kê. Cách dùng: sensors [file kết quả] [số giây]
use fancore::{gpu::Gpu, hw::*};
use std::fmt::Write;

fn main() {
    let path = std::env::args().nth(1);
    let secs: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(5);
    let (cpu, board, gpu) = (Cpu::open(), Board::open(), Gpu::open());
    let names = ["CPU °C", "Quạt CPU %", "Quạt chipset RPM", "Quạt chipset %", "VGA °C", "Quạt VGA %"];
    let mut data: [Vec<f32>; 6] = Default::default();
    let mut errors: Vec<String> = vec![];
    let mut last = None;
    for _ in 0..secs {
        let c = cpu.as_ref().map_err(Clone::clone).and_then(|c| c.temperature());
        let f = board.as_ref().map_err(Clone::clone).and_then(|b| Ok((b.fan(CPU_FAN)?, b.fan(CHIPSET_FAN)?)));
        let g = gpu.as_ref().map_err(Clone::clone).and_then(|g| Ok((g.temperature()?, g.fan_percent()?)));
        match c { Ok(v) => data[0].push(v), Err(e) => errors.push(format!("CPU: {e}")) }
        match f {
            Ok((a, b)) => {
                for (i, v) in [(1, a.duty), (2, b.rpm as f32), (3, b.duty)] { data[i].push(v) }
                last = Some((a, b));
            }
            Err(e) => errors.push(format!("Main: {e}")),
        }
        match g { Ok((t, p)) => { data[4].push(t); data[5].push(p) } Err(e) => errors.push(format!("VGA: {e}")) }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let mut out = String::new();
    for (n, v) in names.iter().zip(&data) {
        if v.is_empty() { let _ = writeln!(out, "{n:<18} không đọc được"); continue; }
        let _ = writeln!(out, "{n:<18} TB {:7.1} | thấp nhất {:7.1} | cao nhất {:7.1} | {} mẫu", v.iter().sum::<f32>() / v.len() as f32,
            v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max), v.len());
    }
    if let Some((a, b)) = last { let _ = writeln!(out, "CPU fan: {a:?}\nChipset: {b:?}"); }
    let _ = writeln!(out, "Số lỗi: {}", errors.len());
    errors.dedup();
    for e in errors.iter().take(6) { let _ = writeln!(out, "  {e}"); }
    print!("{out}");
    if let Some(p) = path { if let Err(e) = std::fs::write(&p, out) { eprintln!("không ghi được {p}: {e}") } }
}
