//! Thử chỉnh quạt VGA: `gpufan <mức % 40..100> <số giây 5..60>`.
//! In nhiệt độ và mức quạt mỗi giây, đặt mức, rồi LUÔN trả quạt cho driver (kể cả khi lỗi hoặc bấm Ctrl+C),
//! dừng sớm khi card tới 80 °C, và in thêm 8 giây sau khi trả.
use fancore::gpu::Gpu;
use fancore::gpufan::{limits, Marker};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

const TOO_HOT: f32 = 80.0;

#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(f: unsafe extern "system" fn(u32) -> i32, add: i32) -> i32;
}
static STOP: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
/// Ctrl+C thì vòng lặp tự dừng. Đóng cửa sổ thì Windows tắt chương trình khi hàm này trả về: chờ trả quạt xong.
unsafe extern "system" fn on_ctrl(event: u32) -> i32 {
    STOP.store(true, SeqCst);
    if event >= 2 {
        for _ in 0..200 {
            if DONE.load(SeqCst) { break }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    1
}

/// Cùng file đánh dấu với fand: bị tắt ngang thì lần sau fand trả quạt giúp.
struct File(std::path::PathBuf);
impl Marker for File {
    fn set(&self, on: bool) -> bool {
        if on { std::fs::write(&self.0, "1\n").is_ok() } else { std::fs::remove_file(&self.0).is_ok() }
    }
}

/// Trả quạt khi ra khỏi phạm vi, kể cả khi chương trình hỏng giữa chừng.
struct Held<'a> { gpu: &'a Gpu, marker: File, marked: bool }
impl Drop for Held<'_> {
    fn drop(&mut self) {
        let done = (0..5).any(|i| {
            if i > 0 { std::thread::sleep(Duration::from_millis(300)) }
            // Lần thứ ba: đặt hết cỡ rồi mới trả, để nếu lệnh trả không ăn thì quạt không kẹt ở mức thấp.
            if i == 2 { println!("đặt 100% rồi thử trả tiếp: {:?}", self.gpu.set_fan(100.0)) }
            let r = self.gpu.release_fan().and_then(|_| self.gpu.control().ok_or("mất card".to_string())?.state());
            println!("trả quạt cho driver: {r:?}");
            matches!(r, Ok((_, false)))
        });
        if !done { println!("CHƯA CHẮC đã trả được quạt: khởi động lại máy để chắc chắn") }
        else if self.marked { self.marker.set(false); }
    }
}

fn show(gpu: &Gpu, label: &str) -> Option<f32> {
    let temp = gpu.temperature().ok();
    let fan = gpu.control().map(|c| c.state());
    let rpm = gpu.fan_rpm().map_or("-".into(), |r| format!("{r:.0}"));
    let fan = match fan { Some(Ok((p, user))) => format!("{p:.0}% (đặt tay: {})", if user { "có" } else { "không" }), other => format!("{other:?}") };
    println!("{label:>6}: {} °C, quạt {fan}, {rpm} vòng/phút", temp.map_or("?".into(), |t| format!("{t:.0}")));
    temp
}

fn run(percent: f32, secs: u32) -> Result<(), String> {
    let gpu = Gpu::open()?;
    let control = gpu.control().ok_or_else(|| format!("{}: card này chưa chỉnh được quạt", gpu.name()))?;
    let (floor, top) = limits(control.range()).ok_or("khoảng quạt của card không dùng được")?;
    let marker = File(fancore::hw::program_files().join("CPU Fan Control 3D").join("gpu.txt"));
    if marker.0.exists() { return Err("app đang giữ quạt VGA (hoặc lần trước chưa trả): để card tự chỉnh trong app, hoặc dừng app trước".into()) }
    println!("{}: chỉnh được {floor:.0}..{top:.0}%", gpu.name());
    if show(&gpu, "trước").is_none_or(|t| t >= TOO_HOT) { return Err(format!("không đọc được nhiệt độ, hoặc đã từ {TOO_HOT:.0} °C: không thử")) }
    unsafe { SetConsoleCtrlHandler(on_ctrl, 1) };
    {
        let marked = marker.set(true);
        if !marked { println!("(không ghi được file đánh dấu vì không có quyền admin)") }
        let _held = Held { gpu: &gpu, marker, marked };
        gpu.set_fan(percent)?;
        println!("đã đặt {:.0}%", percent.clamp(floor, top));
        for i in 1..=secs {
            std::thread::sleep(Duration::from_secs(1));
            if STOP.load(SeqCst) { println!("dừng theo yêu cầu"); break }
            if show(&gpu, &format!("{i} s")).is_none_or(|t| t >= TOO_HOT) { println!("dừng sớm: nóng từ {TOO_HOT:.0} °C hoặc mất số đo nhiệt độ"); break }
        }
    }
    DONE.store(true, SeqCst);
    for i in 1..=8 {
        std::thread::sleep(Duration::from_secs(1));
        show(&gpu, &format!("sau {i}"));
    }
    Ok(())
}

fn main() {
    let mut a = std::env::args().skip(1).map(|s| s.parse::<u32>().ok());
    let (Some(Some(percent @ 40..=100)), Some(Some(secs @ 5..=60)), None) = (a.next(), a.next(), a.next()) else {
        eprintln!("cách dùng: gpufan <mức % 40..100> <số giây 5..60>");
        std::process::exit(64)
    };
    if let Err(e) = run(percent as f32, secs) {
        eprintln!("lỗi: {e}");
        std::process::exit(1)
    }
}
