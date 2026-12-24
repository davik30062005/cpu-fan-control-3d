//! App chỉnh quạt CPU chạy ngầm (cần quyền admin).
//!   fand run <file log> [số giây]   chạy; không ghi số giây thì chạy mãi (và nhớ là người dùng đã bật)
//!   fand stop                       dừng và trả quạt về BIOS (người dùng tắt: lần sau mở máy không tự bật, kể cả
//!                                   khi fand đang không chạy)
//!   fand quit                       dừng và trả quạt về BIOS nhưng vẫn nhớ trạng thái bật (bộ cài đặt dùng)
//!   fand boot                       Task Scheduler gọi lúc đăng nhập: chỉ chạy nếu người dùng đang bật
//!   fand install-startup [tài khoản]  tạo task chạy `fand boot` bằng quyền cao nhất (TÊN, MÁY\TÊN hoặc SID;
//!                                     không ghi thì lấy tài khoản đang chạy lệnh). Chỉ khi fand nằm trong Program Files.
//!   fand remove-startup             xóa task đó
//! Main nào không biết trước quạt CPU cắm ở đâu thì chỉ đọc, cho tới khi người dùng chọn cổng (file `<log>.fan`)
//! và quạt ở cổng đó qua được bước thử.
//! Tiến trình chính canh tiến trình con `worker`. Con chết hoặc treo thì trả quạt về BIOS.
//! Quạt VGA mặc định do driver tự chỉnh; chỉ khi người dùng chọn chế độ khác (file `<log>.gmode`) app mới ghi vào card.
//! Laptop MSI và Lenovo đã biết: đổi chế độ có sẵn của máy theo file `<log>.lmode`; mặc định không ghi gì.
//! ThinkPad P1 Gen 2: đặt mức quạt theo nhiệt độ, đường tùy chỉnh ở file `<log>.lcurve`.
//! Quạt VGA của nó có file riêng: `<log>.l2mode` và `<log>.l2curve`.
//! Mọi lệnh tới card chạy ở luồng riêng, để driver VGA chậm hay treo không làm trễ quạt CPU.
#![windows_subsystem = "windows"]
use fancore::pilot::{chosen, tested, Floor, Trial, Verdict};
use fancore::{custom_default, gpu::{FanControl, Gpu}, gpufan::{GpuFan, Marker, Report}, hw::{local_app_data, program_files, wanted_file, Cpu}, lenovo::{known_laptop, Laptop}, msi::{self, LaptopFan, Memory, Setting}, parse_curve, smbus::Ram, superio::Board, Config, Controller, MIN_DUTY};
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{exit, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type Handle = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(a: *const c_void, manual: i32, initial: i32, name: *const u16) -> Handle;
    fn SetEvent(h: Handle) -> i32;
    fn ResetEvent(h: Handle) -> i32;
    fn CreateMutexW(a: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn SetProcessMitigationPolicy(policy: i32, data: *const c_void, len: usize) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn GetCurrentProcess() -> Handle;
    fn GetProcessTimes(h: Handle, c: *mut u64, e: *mut u64, k: *mut u64, u: *mut u64) -> i32;
}
#[repr(C)]
struct WndClass { style: u32, proc: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize, extra: [i32; 2], inst: Handle, icon: Handle, cursor: Handle, back: Handle, menu: *const u16, name: *const u16 }
#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WndClass) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, inst: Handle, arg: *mut c_void) -> Handle;
    fn GetMessageW(m: *mut c_void, h: Handle, min: u32, max: u32) -> i32;
    fn DispatchMessageW(m: *const c_void) -> isize;
    fn DefWindowProcW(h: Handle, m: u32, w: usize, l: isize) -> isize;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn stop_event() -> Handle {
    unsafe { CreateEventW(std::ptr::null(), 1, 0, wide("Global\\FanCoreStop").as_ptr()) }
}

const MAX_LOG: u64 = 2_000_000;
struct Log(String);
impl Log {
    /// File ghi cổng quạt CPU mà người dùng chọn, và lúc nó được ghi.
    fn pick(&self) -> String { format!("{}.fan", self.0) }
    fn picked_at(&self) -> Option<SystemTime> { std::fs::metadata(self.pick()).and_then(|m| m.modified()).ok() }
    fn line(&self, s: &str) {
        if std::fs::metadata(&self.0).is_ok_and(|m| m.len() > MAX_LOG) {
            let _ = std::fs::rename(&self.0, format!("{}.old", self.0));
        }
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.0) {
            // Ghi một lần, để dòng của hai luồng không chen vào nhau.
            let _ = f.write_all(format!("{t},{s}\n").as_bytes());
        }
    }
}

/// Đọc một file nhỏ do giao diện ghi. Không có hoặc không đọc được thì là chuỗi rỗng.
fn read_small(path: &str) -> String {
    let mut s = String::new();
    let _ = std::fs::File::open(path).and_then(|f| f.take(200).read_to_string(&mut s));
    s
}

/// Mở chip quạt và nhớ trạng thái gốc của các cổng vào file trong thư mục chỉ admin ghi được,
/// để lần chạy sau vẫn trả được quạt về BIOS nếu lần này bị tắt ngang.
fn open_board() -> Result<Board, String> {
    let b = Board::open(None)?;
    if !(0..b.channels()).any(|i| b.writable(i)) { return Ok(b) }
    let dir = program_files().join("CPU Fan Control 3D");
    if std::fs::create_dir_all(&dir).is_err() { return Ok(b) }
    drop(b);
    Board::open(Some(&dir.join("bios.txt")))
}

/// Trả quạt ở cổng `i` về BIOS và kiểm tra. Không được thì giữ 100%.
fn hand_back(b: &Board, i: usize, log: &Log, who: &str) -> bool {
    for _ in 0..5 {
        let r = b.release(i).and_then(|_| b.fan(i));
        match r {
            // Cổng mà từ đầu BIOS đã giữ ở một mức cố định thì về đúng mức đó là được, miễn không quá chậm.
            Ok(f) if !f.manual || !b.original_is_auto(i) && f.duty >= MIN_DUTY => {
                log.line(&format!("{who}: đã trả quạt về BIOS ({:.0}%)", f.duty));
                return true;
            }
            other => log.line(&format!("{who}: trả quyền chưa được: {other:?}")),
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let r = b.set_manual(i, 100.0);
    log.line(&format!("{who}: KHÔNG trả được quyền, đặt 100%: {r:?}"));
    false
}

/// Đọc nhiệt độ RAM mỗi 5 giây ở luồng riêng, để bus chậm không làm trễ việc chỉnh quạt.
fn watch_ram() -> Arc<Mutex<Vec<f32>>> {
    let shared = Arc::new(Mutex::new(vec![]));
    let out = shared.clone();
    std::thread::spawn(move || {
        let wait = || std::thread::sleep(Duration::from_secs(5));
        let Some(ram) = (0..4).find_map(|_| Ram::open().ok().or_else(|| { wait(); None })) else { return };
        let mut failed = 0;
        while failed < 12 {
            let t = ram.temperatures();
            failed = if t.iter().all(|t| t.1.is_none()) { failed + 1 } else { 0 };
            if let Ok(mut o) = out.lock() { *o = t.iter().map(|t| t.1.unwrap_or(f32::NAN)).collect() }
            wait();
        }
    });
    shared
}

/// File đánh dấu "app đang giữ quạt VGA", cùng thư mục chỉ admin ghi được với bios.txt.
struct GpuMarker(PathBuf);
impl GpuMarker {
    fn new() -> Self { Self(program_files().join("CPU Fan Control 3D").join("gpu.txt")) }
}
impl Marker for GpuMarker {
    fn exists(&self) -> bool { self.0.exists() }
    fn set(&self, on: bool) -> bool {
        if !on { return std::fs::remove_file(&self.0).is_ok() }
        let _ = self.0.parent().map(std::fs::create_dir_all);
        std::fs::File::create(&self.0).and_then(|mut f| f.write_all(b"1\n").and_then(|_| f.sync_all())).is_ok()
    }
}

/// Số đo và trạng thái mới nhất của VGA, do luồng VGA ghi.
#[derive(Clone, Copy)]
struct Seen { beat: u64, temp: f32, fan: f32, report: Report }
/// Luồng VGA nhìn từ worker.
struct GpuThread {
    seen: Arc<Mutex<Seen>>,
    /// Bỏ đi là bảo luồng VGA trả quạt rồi thoát.
    stop: Sender<()>,
    done: Receiver<bool>,
}

/// Đọc và chỉnh VGA mỗi giây ở luồng riêng.
fn watch_gpu(log: Log) -> GpuThread {
    let none = Report { mode: "card", asked: f32::NAN, floor: 0.0, state: "none" };
    let seen = Arc::new(Mutex::new(Seen { beat: 0, temp: f32::NAN, fan: f32::NAN, report: none }));
    let out = seen.clone();
    let (stop, stopped) = channel::<()>();
    let (finished, done) = channel();
    let (ready, first) = channel();
    std::thread::spawn(move || {
        let (mode_file, curve_file) = (format!("{}.gmode", log.0), format!("{}.gcurve", log.0));
        let marker = GpuMarker::new();
        let mut gpu = Gpu::open().ok();
        let mut fan = GpuFan::new(marker.exists());
        if fan.holding() { log.line("worker: lần trước chưa trả quạt VGA, trả ngay") }
        let (mut lost, mut beat) = (0u32, 0u64);
        let mut last = Instant::now();
        loop {
            let now = Instant::now();
            let dt = (now - last).as_secs_f32();
            last = now;
            let temp = gpu.as_ref().and_then(|g| g.temperature().ok());
            // Driver VGA vừa cập nhật hoặc máy vừa thức dậy, hoặc trả quạt không được: mở lại.
            lost = if temp.is_none() { lost + 1 } else { 0 };
            // Mở lúc driver chưa sẵn sàng thì card có thể đọc được mà chưa chỉnh được: mở lại.
            let stuck = beat > 0 && gpu.as_ref().is_none_or(|g| g.control().is_none())
                && (fan.holding() && beat % 5 == 0 || beat % 30 == 0 && !matches!(read_small(&mode_file).trim(), "" | "card"));
            if lost >= 30 || stuck || fan.release_failing() && beat % 5 == 0 {
                lost = 0;
                // Đang giữ quạt thì chỉ nhận đúng card cũ.
                if let Some(new) = Gpu::open().ok().filter(|n| !fan.holding() || gpu.as_ref().is_none_or(|old| old.id() == n.id())) {
                    gpu = Some(new);
                    fan.reopened();
                }
            }
            let card = gpu.as_ref().and_then(|g| g.control());
            let saved = std::fs::metadata(&mode_file).and_then(|m| m.modified()).ok();
            let report = fan.step(dt, card, temp, &read_small(&mode_file), &read_small(&curve_file), saved, &marker);
            for n in fan.notes() { log.line(&format!("worker: {n}")) }
            let percent = gpu.as_ref().and_then(|g| g.fan_percent().ok()).unwrap_or(f32::NAN);
            beat += 1;
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Seen { beat, temp: temp.unwrap_or(f32::NAN), fan: percent, report };
            let _ = ready.send(());
            if stopped.recv_timeout(Duration::from_secs(1)) != Err(RecvTimeoutError::Timeout) { break }
        }
        let clean = fan.stop(gpu.as_ref().and_then(|g| g.control()), &marker, || std::thread::sleep(Duration::from_millis(200)));
        for n in fan.notes() { log.line(&format!("worker: {n}")) }
        let _ = finished.send(clean);
    });
    // Chờ số đo đầu tiên một chút; driver chậm thì quạt CPU không chờ.
    let _ = first.recv_timeout(Duration::from_secs(2));
    GpuThread { seen, stop, done }
}

/// Trả quạt VGA nếu file đánh dấu còn, ở luồng riêng và không chờ quá `limit`.
/// Dùng khi không còn ai đang chỉnh nó nữa (worker hỏng) hoặc luồng VGA của worker bị treo.
fn give_back_gpu(log: Log, who: &'static str) -> Option<Receiver<bool>> {
    if !GpuMarker::new().exists() { return None }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let marker = GpuMarker::new();
        let mut fan = GpuFan::new(true);
        // Driver có thể đang khởi động lại: thử mở vài lần.
        let clean = (0..6).any(|_| {
            let gpu = Gpu::open().ok();
            let card: Option<&dyn FanControl> = gpu.as_ref().and_then(|g| g.control());
            let done = fan.stop(card, &marker, || std::thread::sleep(Duration::from_millis(200)));
            if !done { std::thread::sleep(Duration::from_millis(500)) }
            done
        });
        for n in fan.notes() { log.line(&format!("{who}: {n}")) }
        if !clean { log.line(&format!("{who}: CHƯA trả được quạt VGA cho driver")) }
        let _ = tx.send(clean);
    });
    Some(rx)
}

/// File nhớ trạng thái gốc của laptop, cùng thư mục chỉ admin ghi được với bios.txt.
struct LaptopMemory(PathBuf);
impl LaptopMemory {
    fn new() -> Self { Self(program_files().join("CPU Fan Control 3D").join("laptop.txt")) }
}
impl Memory for LaptopMemory {
    fn load(&self) -> Option<Setting> { self.0.exists().then(|| Setting::parse(&read_small(&self.0.to_string_lossy()))) }
    fn save(&self, s: Option<Setting>) -> bool {
        let Some(s) = s else { return std::fs::remove_file(&self.0).is_ok() || !self.0.exists() };
        let _ = self.0.parent().map(std::fs::create_dir_all);
        std::fs::File::create(&self.0).and_then(|mut f| f.write_all(s.text().as_bytes()).and_then(|_| f.sync_all())).is_ok()
    }
}
#[derive(Clone, Copy)]
struct LaptopSeen { beat: u64, rpm: f32, second: Option<(&'static str, f32)>, report: msi::Report }
struct LaptopThread { seen: Arc<Mutex<LaptopSeen>>, stop: Sender<()>, done: Receiver<bool> }

/// Đọc và chỉnh quạt laptop mỗi 2 giây ở luồng riêng. Máy khác thì không làm gì.
fn watch_laptop(log: Log) -> Option<LaptopThread> {
    if !known_laptop() { return None }
    let seen = Arc::new(Mutex::new(LaptopSeen { beat: 0, rpm: f32::NAN, second: None, report: msi::Report { mode: "may", state: "none", temp: f32::NAN } }));
    let out = seen.clone();
    let (stop, stopped) = channel::<()>();
    let (finished, done) = channel();
    let (ready, first) = channel();
    std::thread::spawn(move || {
        let file = |ext: &str| format!("{}.{ext}", log.0);
        let (mode_files, curve_files) = ([file("lmode"), file("l2mode")], [file("lcurve"), file("l2curve")]);
        let memory = LaptopMemory::new();
        let mut fan = LaptopFan::new(&memory);
        if fan.holding() { log.line("worker: lần trước chưa trả quạt laptop, trả ngay") }
        let (mut laptop, mut forever, mut beat, mut lost) = (None, false, 0u64, 0u32);
        let mut last = Instant::now();
        loop {
            // Dịch vụ WMI có thể chưa sẵn sàng lúc mới mở máy: thử lại mỗi 30 giây.
            if laptop.is_none() && !forever && beat % 15 == 0 {
                match Laptop::open() {
                    Ok(l) => { log.line(&format!("worker: laptop {}", l.name())); (laptop, lost) = (Some(l), 0) }
                    Err(e) => { forever = e.forever; log.line(&format!("worker: chưa chỉnh được quạt laptop: {}", e.why)) }
                }
            }
            let now = Instant::now();
            let dt = (now - last).as_secs_f32();
            last = now;
            // Lần lưu gần nhất của một trong hai file: chọn lại ở quạt nào cũng là thử lại.
            let saved = mode_files.iter().filter_map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok()).max();
            let [m1, m2] = mode_files.each_ref().map(|f| read_small(f));
            let [c1, c2] = curve_files.each_ref().map(|f| read_small(f));
            let wanted = laptop.as_ref().map_or(m1.clone(), |l| l.choose([&m1, &m2], [&c1, &c2]));
            let mut report = fan.step(dt, laptop.as_ref().map(|l| l as &dyn msi::Panel), &wanted, saved, &memory);
            // Chỉ giữ quạt VGA: với giao diện thì quạt CPU vẫn là máy tự lo.
            if report.mode == "rieng" { report.mode = "may" }
            for n in fan.notes() { log.line(&format!("worker: {n}")) }
            let rpm = laptop.as_ref().map_or(f32::NAN, |l| l.rpm());
            beat += 1;
            *out.lock().unwrap_or_else(|e| e.into_inner()) = LaptopSeen { beat, rpm, second: laptop.as_ref().and_then(|l| l.second()), report };
            // Mất cả nhiệt độ lẫn tốc độ quạt một lúc lâu: mở lại.
            lost = if report.temp.is_nan() && rpm.is_nan() { lost + 1 } else { 0 };
            if lost >= 15 { laptop = None }
            let _ = ready.send(());
            if stopped.recv_timeout(Duration::from_secs(2)) != Err(RecvTimeoutError::Timeout) { break }
        }
        let clean = fan.stop(laptop.as_ref().map(|l| l as &dyn msi::Panel), &memory, || std::thread::sleep(Duration::from_millis(150)));
        for n in fan.notes() { log.line(&format!("worker: {n}")) }
        let _ = finished.send(clean);
    });
    let _ = first.recv_timeout(Duration::from_secs(3));
    Some(LaptopThread { seen, stop, done })
}
/// Trả quạt laptop nếu worker chưa trả được. Không chờ quá 8 giây.
fn give_back_laptop(log: Log) {
    if LaptopMemory::new().load().is_none() { return }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let memory = LaptopMemory::new();
        let mut fan = LaptopFan::new(&memory);
        let clean = (0..6).any(|_| {
            let laptop = Laptop::open().ok();
            let done = fan.stop(laptop.as_ref().map(|l| l as &dyn msi::Panel), &memory, || std::thread::sleep(Duration::from_millis(150)));
            if !done { std::thread::sleep(Duration::from_millis(500)) }
            done
        });
        for n in fan.notes() { log.line(&format!("canh: {n}")) }
        if !clean { log.line("canh: CHƯA trả được quạt laptop, hãy khởi động lại máy") }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(8));
}

/// Quạt đã về tay BIOS, worker sắp thoát.
static HANDED: AtomicBool = AtomicBool::new(false);
/// Windows tắt mọi chương trình khi người dùng đăng xuất hoặc tắt máy, chỉ báo trước cho chương trình có cửa sổ.
/// Cửa sổ ẩn này nhận lời báo đó, dừng worker và giữ chân Windows tới khi quạt về BIOS (Windows cho tối đa 5 giây).
fn watch_session() {
    unsafe extern "system" fn proc(h: Handle, m: u32, w: usize, l: isize) -> isize {
        const WM_QUERYENDSESSION: u32 = 0x11;
        const WM_ENDSESSION: u32 = 0x16;
        match m {
            WM_QUERYENDSESSION => 1,
            WM_ENDSESSION => {
                if w != 0 {
                    SetEvent(stop_event());
                    let from = Instant::now();
                    while !HANDED.load(SeqCst) && from.elapsed() < Duration::from_millis(4500) { std::thread::sleep(Duration::from_millis(20)) }
                }
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
    unsafe {
        let class = wide("FanCoreSession");
        let null = std::ptr::null_mut();
        let wc = WndClass { style: 0, proc, extra: [0; 2], inst: GetModuleHandleW(std::ptr::null()), icon: null, cursor: null, back: null, menu: std::ptr::null(), name: class.as_ptr() };
        RegisterClassW(&wc);
        if CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null, null, wc.inst, null).is_null() { return }
        let mut msg = [0usize; 8];
        while GetMessageW(msg.as_mut_ptr().cast(), null, 0, 0) > 0 { DispatchMessageW(msg.as_ptr().cast()); }
    }
}

/// Đang làm gì với quạt CPU.
enum Phase {
    /// Đang chỉnh cổng này.
    On(usize, Floor),
    /// Đang thử cổng này.
    Test(usize, Trial),
    /// Chưa biết cổng nào.
    Pick,
    /// Cổng này đã thử nhưng quạt không nghe lời; kèm lúc người dùng chọn nó, để chọn lại thì thử lại.
    Bad(usize, Option<SystemTime>),
    /// Chip chỉ đọc được, hoặc không có.
    ReadOnly,
}
impl Phase {
    fn channel(&self) -> Option<usize> { match self { Phase::On(i, _) | Phase::Test(i, _) => Some(*i), _ => None } }
    fn code(&self) -> &'static str { match self { Phase::On(..) => "on", Phase::Test(..) => "test", Phase::Pick => "pick", Phase::Bad(..) => "bad", Phase::ReadOnly => "none" } }
}
/// Việc cần làm với cổng người dùng đã chọn. `before` là việc đang làm.
fn decide(board: &Board, log: &Log, before: Phase) -> Phase {
    if !(0..board.channels()).any(|i| board.writable(i)) { return Phase::ReadOnly }
    let known = board.known_cpu_channel().filter(|i| board.writable(*i));
    let text = read_small(&log.pick());
    match (chosen(&text, board.chip(), board.channels()).filter(|i| board.writable(*i)), before) {
        // Người dùng chưa chọn gì, hoặc file đang ghi dở: main biết trước cổng thì dùng cổng đó, không thì giữ việc đang làm.
        (None, before) if text.trim().is_empty() => match (before, known) { (Phase::Pick, Some(i)) => Phase::On(i, Floor::new(MIN_DUTY)), (before, _) => before },
        // Chữ khác, như "bios": người dùng không muốn app chỉnh.
        (None, _) => Phase::Pick,
        (Some(i), Phase::Bad(j, at)) if i == j && at == log.picked_at() => Phase::Bad(j, at),
        (Some(i), before) if before.channel() == Some(i) => before,
        (Some(i), _) if known == Some(i) => Phase::On(i, Floor::new(MIN_DUTY)),
        (Some(i), _) => match tested(&read_small(&format!("{}.tested", log.0)), board.chip(), i) {
            Some(floor) => Phase::On(i, Floor::new(floor)),
            None => Phase::Test(i, Trial::default()),
        },
    }
}

fn worker(log: &Log, secs: u64, fault: &str) -> i32 {
    let stop = stop_event();
    std::thread::spawn(watch_session);
    let cpu = match Cpu::open() {
        Ok(c) => Some(c),
        // Laptop đã biết có đường đọc riêng, không cần PawnIO.
        Err(e) if known_laptop() => { log.line(&format!("worker: không đọc được cảm biến CPU, dùng số của laptop: {e}")); None }
        Err(e) => { log.line(&format!("lỗi: {e}")); return 2 }
    };
    let laptop = watch_laptop(Log(log.0.clone()));
    let (mut lap_beat, mut lap_stale) = (0u64, 0u32);
    let board = open_board().map_err(|e| log.line(&format!("worker: không có chip quạt dùng được: {e}"))).ok();
    let gpu = watch_gpu(Log(log.0.clone()));
    let (mut gpu_beat, mut gpu_stale) = (0u64, 0u32);
    let ram = watch_ram();
    let mut ctl = Controller::new(Config::cpu_7800x3d()).expect("cấu hình mặc định hợp lệ");
    let start = Instant::now();
    let mut last = start;
    let mut phase = if board.is_some() { Phase::Pick } else { Phase::ReadOnly };
    let mut written: Option<f32> = None;
    let mut bad = 0u32;
    let mode_file = format!("{}.mode", log.0);
    let curve_file = format!("{}.curve", log.0);
    // Chế độ, đường tùy chỉnh và mức thấp nhất đang áp dụng.
    let mut using = ("", None, 0.0f32);
    // Đường quạt hợp lệ gần nhất mà người dùng đã lưu.
    let mut drawn = None;
    let mut clean = true;
    let mut out = std::io::stdout();
    log.line("giây,CPU °C,đặt %,đọc lại %,trạng thái,VGA °C,quạt VGA %,hệ thống °C,VRM °C,chipset °C,quạt chipset RPM,+12V,+5V,+3.3V,VCore,PUMP_FAN1 RPM,SYS_FAN1 RPM,chế độ,đế CPU °C,PCIe °C,CCD °C,RAM °C,các cổng quạt,cổng CPU,mức thấp nhất,chip,việc,chế độ VGA,quạt VGA đặt %,mức thấp nhất VGA,quạt VGA,chế độ laptop,quạt laptop,chế độ quạt VGA laptop");
    let mut tick = 0u64;
    let ok = loop {
        if secs > 0 && start.elapsed().as_secs() >= secs { break true }
        match (fault, start.elapsed().as_secs()) {
            ("crash", 12..) => std::process::abort(),
            ("hang", 12..) => loop { std::thread::sleep(Duration::from_secs(1)) },
            _ => {}
        }
        if let Some(b) = &board {
            let old = phase.channel();
            phase = decide(b, log, phase);
            // Người dùng đổi cổng: trả cổng cũ về BIOS trước.
            if let Some(i) = old.filter(|i| phase.channel() != Some(*i)) { clean &= hand_back(b, i, log, "worker") }
            if old != phase.channel() { (written, bad) = (None, 0); b.set_floor(MIN_DUTY) }
        }
        let mut lap = laptop.as_ref().map(|l| *l.seen.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(l) = &mut lap {
            lap_stale = if l.beat == lap_beat { lap_stale + 1 } else { 0 };
            lap_beat = l.beat;
            // Máy không trả lời: số cũ không còn đúng.
            if lap_stale > 10 { (l.rpm, l.report.temp, l.report.state) = (f32::NAN, f32::NAN, "bad") }
            if lap_stale == 11 { log.line("worker: laptop không trả lời") }
        }
        let temp = cpu.as_ref().and_then(|c| c.temperature().ok()).or(lap.map(|l| l.report.temp).filter(|t| t.is_finite()));
        let now = Instant::now();
        let dt = (now - last).as_secs_f32();
        last = now;
        let fan = match (&board, phase.channel()) { (Some(b), Some(i)) => Some(b.fan(i)), _ => None };
        let rpm = fan.as_ref().and_then(|f| f.as_ref().ok()).and_then(|f| f.rpm);
        let (mut floor, mut force, mut next) = (MIN_DUTY, None, None);
        match &mut phase {
            Phase::On(_, f) => {
                let (before, stalled) = (f.value(), f.step(dt, rpm));
                if before != f.value() { log.line(&format!("worker: mức thấp nhất của quạt đổi từ {before:.0}% sang {:.0}%{}", f.value(), if stalled { " vì quạt bị đứng" } else { "" })) }
                if stalled { force = Some(100.0) }
                floor = f.value();
            }
            Phase::Test(i, t) => match t.step(dt, temp, rpm) {
                Verdict::Trying(d) => force = Some(d),
                Verdict::Good(f) => {
                    log.line(&format!("worker: thử xong, quạt ở cổng {i} chỉnh được, mức thấp nhất {f:.0}%"));
                    if let Some(b) = &board { let _ = std::fs::write(format!("{}.tested", log.0), format!("{}:{i}:{f:.0}", b.chip())); }
                    (floor, next) = (f, Some(Phase::On(*i, Floor::new(f))));
                }
                Verdict::Bad => {
                    log.line(&format!("worker: thử xong, quạt ở cổng {i} không đổi tốc độ theo lệnh"));
                    next = Some(Phase::Bad(*i, log.picked_at()));
                }
            },
            _ => {}
        }
        if let Some(n) = next {
            if let (Some(b), Some(i), None) = (&board, phase.channel(), n.channel()) { clean &= hand_back(b, i, log, "worker"); written = None }
            phase = n;
        }
        // Giao diện ghi tên chế độ và đường quạt vào hai file này. Chỉ nhận tên đã định sẵn và
        // đường quạt trong giới hạn an toàn; file trống (đang ghi dở) hoặc hỏng thì giữ cái đang dùng.
        let wanted = read_small(&mode_file);
        let name = if wanted.trim().is_empty() && !using.0.is_empty() { using.0 } else { Config::profile(&wanted).0 };
        let curve = (name == "tuychinh").then(|| {
            drawn = parse_curve(&read_small(&curve_file)).or(drawn);
            drawn.unwrap_or_else(|| custom_default(floor))
        });
        if (name, curve, floor) != using {
            let cfg = curve.map_or_else(|| Config::fitted(name, floor).1, |c| Config::custom(&c, floor));
            if ctl.set_config(cfg).is_ok() { using = (name, curve, floor) }
        }
        let mut seen = *gpu.seen.lock().unwrap_or_else(|e| e.into_inner());
        gpu_stale = if seen.beat == gpu_beat { gpu_stale + 1 } else { 0 };
        gpu_beat = seen.beat;
        // Luồng VGA đứng: số đo cũ không còn đúng. Đang giữ quạt thì thử trả bằng một luồng khác.
        if gpu_stale > 5 { (seen.temp, seen.fan, seen.report.state) = (f32::NAN, f32::NAN, "bad") }
        if gpu_stale % 60 == 10 {
            log.line("worker: driver VGA không trả lời");
            let _ = give_back_gpu(Log(log.0.clone()), "worker");
        }
        ctl.set_gpu(Some(seen.temp));
        let mut want = ctl.step(dt, temp);
        if let Some(d) = force { want = want.max(d).min(if d < 100.0 && ctl.mode() == fancore::Mode::Normal { d } else { 100.0 }) }
        if let (Some(b), Some(i), Some(fan)) = (&board, phase.channel(), &fan) {
            b.set_floor(floor);
            // Kiểm tra mức đã ghi lần trước có còn hiệu lực không.
            let holds = match (fan, written) {
                (_, None) => true,
                (Ok(f), Some(w)) => f.manual && (f.duty - w).abs() <= 3.0,
                (Err(_), _) => false,
            };
            bad = if holds { 0 } else { bad + 1 };
            if bad > 0 { log.line(&format!("worker: mức quạt không khớp lần {bad}: {fan:?}, đã đặt {written:?}")) }
            if bad >= 3 { want = 100.0 }
            if !holds || written.is_none_or(|w| (w - want).abs() >= 0.5) {
                match b.set_manual(i, want) {
                    Ok(()) => written = Some(want),
                    Err(e) => log.line(&format!("worker: ghi lỗi: {e}")),
                }
            }
        }
        if tick % 2 == 0 {
            const NAN: f32 = f32::NAN;
            let (gt, gf, g) = (seen.temp, seen.fan, seen.report);
            let b = board.as_ref();
            let t = b.and_then(|b| b.temperatures().ok());
            let [sys, vrm, pch, socket, pcie] = t.map_or([NAN; 5], |t| [t.system, t.vrm, t.chipset, t.socket, t.pcie]);
            let [v12, v5, v33, vcore] = b.and_then(|b| b.voltages().ok()).unwrap_or([NAN; 4]);
            let ccd = cpu.as_ref().and_then(|c| c.ccd()).unwrap_or(NAN);
            let ram = ram.lock().map_or(String::new(), |r| r.iter().map(|t| format!("{t:.1}")).collect::<Vec<_>>().join(";"));
            let fans: Vec<(String, Option<fancore::superio::Fan>, bool)> = b.map_or(vec![], |b| (0..b.channels()).map(|i| (b.name(i), b.fan(i).ok(), b.writable(i))).collect());
            let speed = |name: &str| fans.iter().find(|f| f.0 == name).and_then(|f| f.1?.rpm).unwrap_or(NAN);
            let (rpm, pump, sysfan) = (speed("Quạt chipset"), speed("PUMP_FAN"), speed("SYS_FAN"));
            let list = fans.iter().map(|(n, f, w)| format!("{}|{:.0}|{:.0}|{}", n.replace([',', ';', '|'], " "), f.and_then(|f| f.rpm).unwrap_or(NAN), f.map_or(NAN, |f| f.duty), *w as u8)).chain(lap.filter(|l| l.rpm.is_finite()).map(|l| format!("Quạt laptop|{:.0}|NaN|0", l.rpm))).chain(lap.and_then(|l| l.second).filter(|s| s.1.is_finite()).map(|s| format!("Quạt VGA laptop|{:.0}|NaN|0", s.1))).collect::<Vec<_>>().join(";");
            let duty = fan.and_then(|f| f.ok()).map_or(NAN, |f| f.duty);
            let mode = match &phase { Phase::On(..) | Phase::Test(..) => format!("{:?}", ctl.mode()), _ => "Watch".into() };
            log.line(&format!("{},{:.1},{want:.0},{duty:.0},{mode},{gt:.0},{gf:.0},{sys:.1},{vrm:.1},{pch:.1},{rpm:.0},{v12:.2},{v5:.2},{v33:.2},{vcore:.3},{pump:.0},{sysfan:.0},{name},{socket:.1},{pcie:.1},{ccd:.1},{ram},{list},{},{floor:.0},{},{},{},{:.0},{:.0},{},{},{},{}",
                start.elapsed().as_secs(), temp.unwrap_or(NAN), phase.channel().map_or("-".into(), |i| i.to_string()), b.map_or("", |b| b.chip()), phase.code(), g.mode, g.asked, g.floor, g.state, lap.map_or("", |l| l.report.mode), lap.map_or("", |l| l.report.state), lap.and_then(|l| l.second).map_or("", |s| s.0)));
        }
        tick += 1;
        // Nhịp báo còn sống. Ghi lỗi nghĩa là tiến trình canh đã chết: dừng luôn cho an toàn.
        if out.write_all(b".").and_then(|_| out.flush()).is_err() {
            log.line("worker: mất tiến trình canh, dừng");
            break true;
        }
        if unsafe { WaitForSingleObject(stop, 1000) } == 0 { break true }
    };
    let (mut c, mut e, mut k, mut u) = (0, 0, 0, 0);
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    let ms = (k + u) as f64 / 1e4;
    log.line(&format!("worker: dùng {ms:.0} ms CPU trong {} giây", start.elapsed().as_secs()));
    // Bảo luồng VGA trả quạt ngay, trả quạt CPU trong lúc đó, rồi mới chờ (Windows chỉ cho vài giây khi tắt máy).
    let GpuThread { stop: gpu_stop, done: gpu_done, .. } = gpu;
    drop(gpu_stop);
    let lap_done = laptop.map(|LaptopThread { stop, done, .. }| { drop(stop); done });
    let asked = Instant::now();
    if let (Some(b), Some(i)) = (&board, phase.channel()) { clean &= hand_back(b, i, log, "worker") }
    // Không trả được thì file đánh dấu còn đó, tiến trình canh sẽ làm tiếp.
    if gpu_done.recv_timeout(Duration::from_secs(3).saturating_sub(asked.elapsed())) != Ok(true) && GpuMarker::new().exists() {
        log.line("worker: chưa trả được quạt VGA");
    }
    if let Some(d) = lap_done {
        if d.recv_timeout(Duration::from_millis(3800).saturating_sub(asked.elapsed())) != Ok(true) { log.line("worker: chưa trả được quạt laptop") }
    }
    HANDED.store(true, SeqCst);
    if clean && ok { 0 } else { 1 }
}

fn supervise(log: &Log, args: &[String]) -> i32 {
    let _single = unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, wide("Global\\FanCoreSingle").as_ptr());
        if h.is_null() || GetLastError() == 183 {
            log.line("canh: app đang chạy rồi, thoát");
            return 3;
        }
        h
    };
    unsafe { ResetEvent(stop_event()) };
    let board = open_board().ok();
    let exe = std::env::current_exe().expect("đường dẫn chương trình");
    let mut child = match Command::new(exe).arg("worker").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => { log.line(&format!("canh: không chạy được worker: {e}")); return 2 }
    };
    let mut pipe = child.stdout.take().expect("có pipe");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut b = [0u8; 64];
        while matches!(pipe.read(&mut b), Ok(n) if n > 0) {
            if tx.send(()).is_err() { break }
        }
    });
    loop {
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => {
                log.line("canh: worker bị treo, tắt nó");
                let _ = child.kill();
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // Worker kẹt trong driver VGA có thể không chịu tắt hẳn: chờ có hạn, quạt CPU không được chờ theo.
    let status = (0..25).find_map(|i| {
        if i > 0 { std::thread::sleep(Duration::from_millis(200)) }
        child.try_wait().transpose()
    }).unwrap_or_else(|| Err(std::io::ErrorKind::TimedOut.into()));
    // Quạt CPU luôn được lo trước; sau đó mới tới quạt VGA, có giới hạn thời gian.
    let gpu_back = || {
        give_back_laptop(Log(log.0.clone()));
        if let Some(rx) = give_back_gpu(Log(log.0.clone()), "canh") { let _ = rx.recv_timeout(Duration::from_secs(8)); }
    };
    if matches!(&status, Ok(s) if s.success()) {
        log.line("canh: worker thoát bình thường");
        gpu_back();
        return 0;
    }
    log.line(&format!("canh: worker hỏng ({status:?}), giành lại quạt"));
    // Lúc đầu có thể chip đang bận nên không mở được: thử lại.
    let retry = || { std::thread::sleep(Duration::from_millis(500)); open_board().ok() };
    let Some(b) = board.or_else(|| (0..6).find_map(|_| retry())) else { gpu_back(); return 1 };
    // Cổng app đang chỉnh: phải trả dù BIOS vốn giữ nó ở một mức cố định.
    let text = read_small(&log.pick());
    let ours = chosen(&text, b.chip(), b.channels()).or(b.known_cpu_channel().filter(|_| text.trim().is_empty()));
    let mut fine = true;
    // Và mọi cổng mà BIOS vốn tự chỉnh, giờ lại không phải BIOS chỉnh nữa.
    for i in (0..b.channels()).filter(|&i| b.writable(i) && (ours == Some(i) || b.original_is_auto(i))) {
        if ours == Some(i) || !b.fan(i).is_ok_and(|f| !f.manual) { fine &= hand_back(&b, i, log, "canh") }
    }
    gpu_back();
    if fine { 1 } else { 4 }
}

/// Ghi hoặc xóa file nhớ trạng thái bật. Trả về có làm được không (xóa file vốn không có là được).
fn remember(on: bool) -> bool {
    let file = wanted_file();
    if !on { return std::fs::remove_file(file).map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, |_| true) }
    let _ = file.parent().map(std::fs::create_dir_all);
    std::fs::write(file, "1\n").is_ok()
}

/// Mở máy: không bật gì nếu người dùng chưa bật trong app. File log giống chỗ fanui dùng.
fn boot() -> i32 {
    if !wanted_file().exists() { return 0 }
    let Some(dir) = local_app_data().map(|d| d.join("CpuFanControl3D")) else { return 2 };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("quat.log").to_string_lossy().into_owned();
    let log = Log(path.clone());
    let code = supervise(&log, &[path]);
    log.line(&format!("KẾT THÚC {code}"));
    code
}

const TASK: &str = "CpuFanControl3D";
/// Tên tài khoản ("TÊN" hoặc "MÁY\TÊN") hay SID mà Windows chấp nhận.
fn valid_account(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s.matches('\\').count() <= 1 && !s.starts_with('\\') && !s.ends_with('\\')
        && !s.chars().any(|c| c.is_control() || "<>\"/[]:;|=,+*?".contains(c))
}
fn schtasks(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = fancore::hw::system32("schtasks.exe");
    Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).output().is_ok_and(|o| o.status.success())
}
/// Tạo (hoặc thay) task chạy `fand boot` lúc đăng nhập bằng quyền cao nhất, không hỏi UAC.
/// Không giới hạn thời gian chạy và không cho Task Scheduler tắt ngang, vì tắt ngang thì không ai trả quạt.
fn install_startup(user: Option<&str>) -> bool {
    let xml_escape = |s: String| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let user = match user {
        Some(u) if valid_account(u) => u.to_string(),
        Some(_) => return false,
        None => format!("{}\\{}", var("USERDOMAIN"), var("USERNAME")),
    };
    let user = xml_escape(user);
    let Ok(exe) = std::env::current_exe() else { return false };
    // Task chạy quyền cao nhất: chỉ trỏ vào file trong Program Files, nơi người dùng thường không sửa được.
    let (Ok(real), Ok(safe)) = (exe.canonicalize(), program_files().canonicalize()) else { return false };
    if !real.starts_with(safe) { return false }
    let exe = xml_escape(exe.display().to_string());
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT10S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>boot</Arguments></Exec></Actions>
</Task>"#
    );
    // File tạm nằm trong thư mục chỉ admin ghi được, để không ai tráo nội dung trước khi schtasks đọc.
    let path = program_files().join("CPU Fan Control 3D").join("task.xml");
    let _ = path.parent().map(std::fs::create_dir_all);
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() { bytes.extend_from_slice(&u.to_le_bytes()) }
    if std::fs::write(&path, bytes).is_err() { return false }
    let ok = schtasks(&["/Create", "/TN", TASK, "/XML", &path.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(path);
    ok
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // Không đi theo đường nối thư mục do chương trình không có quyền admin tạo, vì file nhật ký nằm trong thư mục
    // người dùng thường ghi được (chính sách 16, Windows cũ không có thì bỏ qua).
    unsafe { SetProcessMitigationPolicy(16, (&1u32 as *const u32).cast(), 4) };
    let log = Log(a.get(1).cloned().unwrap_or_else(|| "fand.log".into()));
    let code = match a.first().map(String::as_str) {
        Some("run") if a.len() >= 2 => {
            // Có số giây là chạy thử, không tính là người dùng bật.
            if a.len() == 2 && !remember(true) { log.line("canh: không ghi được trạng thái bật, mở máy sẽ không tự bật") }
            let c = supervise(&log, &a[1..]);
            log.line(&format!("KẾT THÚC {c}"));
            c
        }
        Some("worker") if a.len() >= 2 => {
            let secs = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            worker(&log, secs, a.get(3).map_or("", |s| s.as_str()))
        }
        Some("stop") => {
            let forgotten = remember(false);
            let sent = unsafe { SetEvent(stop_event()) != 0 };
            !(forgotten && sent) as i32
        }
        Some("quit") => unsafe { (SetEvent(stop_event()) == 0) as i32 },
        Some("boot") => boot(),
        Some("install-startup") => !install_startup(a.get(1).map(String::as_str)) as i32,
        Some("remove-startup") => !schtasks(&["/Delete", "/TN", TASK, "/F"]) as i32,
        _ => 64,
    };
    exit(code)
}
