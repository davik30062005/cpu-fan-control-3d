//! Quạt ThinkPad P1 Gen 2 và X1 Extreme Gen 2 (BIOS N2O...): đặt mức 1 đến 7 cho cả hai quạt qua chip điều khiển (EC).
//! Thanh ghi và thứ tự ghi: thinkpad_acpi của nhân Linux (máy này nằm trong danh sách "hai quạt chỉnh riêng"),
//! TPFanCtrl2 trên Windows cũng làm vậy. App không bao giờ tắt quạt (mức 0) và không dùng chế độ không giới hạn (0x40).
//! Chế độ "Theo máy" không ghi gì; mọi lần trả quạt đều là trả về tự động của máy.
use crate::hw::{Module, Mutex};
use crate::msi::{self, smbios, Panel, Refused, Setting};
use crate::{custom_default, parse_curve, Config, Controller, Curve, LAPTOP_FLOOR};
use std::cell::{Cell, RefCell};
use std::time::Duration;

/// Chế độ trong file `.lmode`; "may" là để máy tự lo.
pub const THINKPAD_MODES: [&str; 6] = ["may", "em", "chuan", "mat", "toida", "tuychinh"];

/// Quạt CPU để máy lo, app chỉ giữ quạt VGA. Chỉ dùng bên trong, không có trong file.
const SECOND_ONLY: &str = "rieng";
const ALL_MODES: [&str; 7] = ["may", "em", "chuan", "mat", "toida", "tuychinh", SECOND_ONLY];

/// Mức quạt: bit 7 là tự động, bit 6 là chạy không giới hạn, còn lại là mức 0 đến 7.
const FAN: u8 = 0x2F;
/// Bit 0: thanh ghi quạt đang nói về quạt nào.
const SELECT: u8 = 0x31;
/// Vòng/phút của quạt đang được chọn, byte thấp trước.
const RPM: u8 = 0x84;
const CPU_TEMP: u8 = 0x78;
const GPU_TEMP: u8 = 0x79;
const AUTO: u8 = 0x80;
const FULL: u8 = 0x40;
/// Máy không hiểu bit tự động thì ít nhất cũng chạy mức 4, như nhân Linux.
const AUTO_SAFE: u8 = AUTO | 4;
/// Trong `Setting`, mỗi quạt chiếm 4 bit (quạt 1 ở nửa thấp): 0 đến 7 là mức, còn lại là hai số này.
const OWN: u8 = 8;
const UNLIMITED: u8 = 9;
const BOTH_AUTO: u8 = OWN << 4 | OWN;
/// Đổi quạt xong phải chờ chip nhận, như TPFanCtrl2; không thì lệnh có thể rơi vào quạt kia.
const SETTLE: Duration = Duration::from_millis(100);

/// ThinkPad mà app biết cách chỉnh quạt.
pub fn thinkpad() -> bool { supported(&msi::machine(&smbios())) }
fn supported(m: &msi::Machine) -> bool {
    m.maker.to_ascii_lowercase().starts_with("lenovo") && m.name.to_ascii_lowercase().starts_with("thinkpad") && m.bios.starts_with("N2O") && msi::is_portable(m)
}

/// Hai cổng 0x62 (dữ liệu) và 0x66 (lệnh, trạng thái) của EC.
trait Ports {
    fn inb(&self, port: u16) -> Result<u8, String>;
    fn outb(&self, port: u16, v: u8) -> Result<(), String>;
    fn pause(&self, d: Duration);
}
struct Pawn(Module);
impl Ports for Pawn {
    fn inb(&self, port: u16) -> Result<u8, String> { self.0.get(c"ioctl_pio_read", port as u64).map(|v| v as u8) }
    fn outb(&self, port: u16, v: u8) -> Result<(), String> { self.0.call(c"ioctl_pio_write", &[port as u64, v as u64], &mut []) }
    fn pause(&self, d: Duration) { std::thread::sleep(d) }
}

const DATA: u16 = 0x62;
const COMMAND: u16 = 0x66;
const OUT_FULL: u8 = 1;
const IN_FULL: u8 = 2;
/// Windows cũng nói chuyện với EC mà không chờ app, nên một lần có thể hỏng: thử lại bấy nhiêu lần.
const TRIES: usize = 3;

struct Chip<P>(P);
impl<P: Ports> Chip<P> {
    fn wait(&self, mask: u8, want: u8) -> Result<(), String> {
        for i in 0..250 {
            if self.0.inb(COMMAND)? & mask == want { return Ok(()) }
            // EC thường trả lời trong vài chục micro giây.
            if i >= 50 { self.0.pause(Duration::from_millis(1)) }
        }
        Err("chip điều khiển của máy không trả lời".into())
    }
    fn begin(&self, command: u8, at: u8) -> Result<(), String> {
        if let Err(e) = self.wait(IN_FULL | OUT_FULL, 0) {
            // Một byte cũ không ai lấy: bỏ nó đi để lần sau dùng được.
            let _ = self.0.inb(DATA);
            return Err(e);
        }
        self.0.outb(COMMAND, command)?;
        self.wait(IN_FULL, 0)?;
        self.0.outb(DATA, at)?;
        self.wait(IN_FULL, 0)
    }
    fn retry<T>(&self, f: impl Fn() -> Result<T, String>) -> Result<T, String> {
        let mut r = f();
        for _ in 1..TRIES {
            if r.is_ok() { break }
            self.0.pause(Duration::from_millis(5));
            r = f();
        }
        r
    }
    fn get(&self, at: u8) -> Result<u8, String> {
        self.retry(|| { self.begin(0x80, at)?; self.wait(OUT_FULL, OUT_FULL)?; self.0.inb(DATA) })
    }
    fn set(&self, at: u8, v: u8) -> Result<(), String> {
        // Chốt chặn cuối: chỉ hai chỗ này, và không bao giờ tắt quạt hay chạy không giới hạn.
        let fine = match at { SELECT => true, FAN => v == AUTO_SAFE || (1..=7).contains(&v), _ => false };
        if !fine { return Err(format!("không được ghi 0x{v:02X} vào 0x{at:02X}")) }
        self.retry(|| { self.begin(0x81, at)?; self.0.outb(DATA, v)?; self.wait(IN_FULL, 0) })
    }
    /// Chọn quạt 1 hoặc 2, giữ nguyên các bit khác.
    fn select(&self, second: bool) -> Result<(), String> {
        let old = self.get(SELECT)?;
        // Đọc nhầm một lần là ghi nhầm các bit khác: phải hai lần giống nhau.
        if self.get(SELECT)? != old { return Err("đọc chip điều khiển không ổn định".into()) }
        let new = old & 0xFE | second as u8;
        if new != old { self.set(SELECT, new)?; self.0.pause(SETTLE) }
        Ok(())
    }
    /// Làm cùng một việc với quạt 2 rồi quạt 1; dù lỗi vẫn trả ô chọn về quạt 1.
    fn both<T>(&self, f: impl Fn(bool) -> Result<T, String>) -> Result<[T; 2], String> {
        let second = self.select(true).and_then(|_| f(true));
        self.select(false).or_else(|_| self.select(false))?;
        Ok([f(false)?, second?])
    }
    /// Chế độ của hai quạt, và vòng/phút của quạt thứ hai.
    fn mode(&self) -> Result<(u8, f32), String> {
        let [a, b] = self.both(|second| Ok((self.get(FAN)?, if second { self.rpm() } else { f32::NAN })))?;
        Ok((meaning(b.0) << 4 | meaning(a.0), b.1))
    }
    fn set_mode(&self, mode: u8) -> Result<(), String> {
        let byte = |v: u8| if v == OWN { AUTO_SAFE } else { v };
        self.both(|second| {
            self.set(FAN, byte(if second { mode >> 4 } else { mode & 15 }))?;
            if second { self.0.pause(SETTLE) }
            Ok(())
        }).map(|_| ())
    }
    /// Thứ nóng hơn trong CPU và VGA, vì hai quạt làm mát chung cả hai. Không có số của CPU thì coi như mất cảm biến.
    fn temp(&self) -> Option<f32> {
        let read = |at| self.get(at).ok().filter(|t| (1..=110).contains(t)).map(f32::from);
        read(CPU_TEMP).map(|c| c.max(read(GPU_TEMP).unwrap_or(0.0)))
    }
    fn rpm(&self) -> f32 {
        let read = || Some(u16::from_le_bytes([self.get(RPM).ok()?, self.get(RPM + 1).ok()?]));
        read().filter(|v| *v <= 10_000).map_or(f32::NAN, f32::from)
    }
}
/// Byte quạt nghĩa là gì: chạy không giới hạn, tự động, hay một mức.
fn meaning(v: u8) -> u8 { if v & FULL != 0 { UNLIMITED } else if v & AUTO != 0 { OWN } else { (v & 0x3F).min(7) } }

/// Mức 1 đến 7 ứng với 30% đến 100%. Đang ở mức `now` thì phải lệch rõ mới đổi, để tiếng quạt không nhảy qua lại.
fn level(duty: f32, now: Option<u8>) -> u8 {
    let x = 1.0 + (duty - LAPTOP_FLOOR) / (100.0 - LAPTOP_FLOOR) * 6.0;
    match now { Some(n) if (x - n as f32).abs() < 0.75 => n, _ => x.round().clamp(1.0, 7.0) as u8 }
}

/// Tính mức quạt từ nhiệt độ, theo chế độ và đường quạt đang chọn.
#[derive(Default)]
struct Governor {
    mode: &'static str,
    /// Đường quạt hợp lệ gần nhất mà người dùng đã lưu.
    drawn: Option<Curve>,
    using: Option<Curve>,
    ctl: Option<Controller>,
    level: Option<u8>,
}
impl Governor {
    fn tick(&mut self, mode: &'static str, dt: f32, temp: Option<f32>) {
        let curve = (mode == "tuychinh").then(|| self.drawn.unwrap_or_else(|| custom_default(LAPTOP_FLOOR)));
        if mode != self.mode || curve != self.using {
            (self.mode, self.using, self.level) = (mode, curve, None);
            let cfg = curve.map(|c| Config::laptop_custom(&c)).or_else(|| Config::laptop(mode));
            match (cfg, &mut self.ctl) {
                (None, _) => self.ctl = None,
                (Some(c), Some(ctl)) => { let _ = ctl.set_config(c); }
                (Some(c), None) => self.ctl = Controller::new(c).ok(),
            }
        }
        if let Some(ctl) = &mut self.ctl { self.level = Some(level(ctl.step(dt, temp), self.level)) }
    }
    /// Không tính được thì để máy tự lo.
    fn wanted(&self) -> u8 { self.level.unwrap_or(OWN) }
}
/// Hai quạt, mỗi quạt một chế độ. Chế độ "may" của quạt VGA là chạy theo quạt CPU.
struct Pair { first: Governor, second: Governor, names: [&'static str; 2] }
impl Default for Pair { fn default() -> Self { Self { first: Governor::default(), second: Governor::default(), names: ["may"; 2] } } }
impl Pair {
    /// Nhận nội dung hai file chế độ, trả về chế độ chung cho `LaptopFan`. File trống (đang ghi dở) thì giữ tên cũ.
    fn choose(&mut self, texts: [&str; 2]) -> &'static str {
        for (name, text) in self.names.iter_mut().zip(texts) {
            if !text.trim().is_empty() { *name = THINKPAD_MODES.iter().find(|m| **m == text.trim()).copied().unwrap_or("may") }
        }
        if self.names[0] == "may" && self.names[1] != "may" { SECOND_ONLY } else { self.names[0] }
    }
    fn tick(&mut self, mode: &'static str, dt: f32, temp: Option<f32>) {
        self.first.tick(if mode == SECOND_ONLY { "may" } else { mode }, dt, temp);
        self.second.tick(if mode == "may" { "may" } else { self.names[1] }, dt, temp);
    }
    fn wanted(&self) -> u8 {
        let first = self.first.wanted();
        (if self.second.mode == "may" { first } else { self.second.wanted() }) << 4 | first
    }
}

/// Máy đã nhận dạng xong. Chỉ dùng trên luồng đã mở nó.
pub struct ThinkPad { ec: Chip<Pawn>, lock: Mutex, pair: RefCell<Pair>, second_rpm: Cell<f32>, name: String }
impl ThinkPad {
    pub(crate) fn open() -> Result<ThinkPad, Refused> {
        let m = msi::machine(&smbios());
        if !supported(&m) { return Err(Refused { forever: true, why: "không phải ThinkPad P1 Gen 2".into() }) }
        let later = |why: String| Refused { forever: false, why };
        let ec = Chip(Pawn(Module::load(include_bytes!("../pawnio/LpcACPIEC.bin")).map_err(later)?));
        // Tên mutex mà LibreHardwareMonitor và các phần mềm khác cùng dùng cho EC.
        let lock = Mutex::new("Global\\Access_EC").map_err(later)?;
        let (fan, temp) = { let _g = lock.lock().map_err(later)?; (ec.get(FAN).map_err(later)?, ec.temp()) };
        if temp.is_none() { return Err(later("chip điều khiển không cho biết nhiệt độ CPU".into())) }
        Ok(ThinkPad { ec, lock, pair: RefCell::default(), second_rpm: Cell::new(f32::NAN), name: format!("{} BIOS {}, quạt đang là 0x{fan:02X}", m.name, m.bios) })
    }
    pub fn name(&self) -> String { self.name.clone() }
    pub fn rpm(&self) -> f32 { self.lock.lock().map_or(f32::NAN, |_g| self.ec.rpm()) }
    /// Vòng/phút của quạt VGA; chỉ có khi app đang giữ quạt.
    pub fn second_rpm(&self) -> f32 { self.second_rpm.get() }
    /// Chế độ đang dùng của quạt VGA.
    pub fn second_mode(&self) -> &'static str { self.pair.borrow().names[1] }
    /// Nội dung file chế độ và file đường quạt của quạt CPU rồi quạt VGA; trả về chế độ chung.
    /// Đường quạt hỏng hoặc đang ghi dở thì giữ đường đang dùng.
    pub fn choose(&self, modes: [&str; 2], curves: [&str; 2]) -> &'static str {
        let mut p = self.pair.borrow_mut();
        if let Some(c) = parse_curve(curves[0]) { p.first.drawn = Some(c) }
        if let Some(c) = parse_curve(curves[1]) { p.second.drawn = Some(c) }
        p.choose(modes)
    }
}
impl Panel for ThinkPad {
    fn temp(&self) -> Option<f32> { let _g = self.lock.lock().ok()?; self.ec.temp() }
    fn now(&self) -> Result<Setting, String> {
        let _g = self.lock.lock()?;
        self.second_rpm.set(f32::NAN);
        let (mode, rpm) = self.ec.mode()?;
        self.second_rpm.set(rpm);
        Ok(setting(mode))
    }
    fn put(&self, _: Setting, want: Setting) -> Result<(), String> { let _g = self.lock.lock()?; self.ec.set_mode(want.mode) }
    fn want(&self, _: &str, _: bool) -> Setting { setting(self.pair.borrow().wanted()) }
    fn known(&self, _: Setting) -> bool { true }
    fn modes(&self) -> &'static [&'static str] { &ALL_MODES }
    fn guards_heat(&self) -> bool { true }
    fn home(&self, _: Setting) -> Setting { setting(BOTH_AUTO) }
    fn tick(&self, mode: &'static str, dt: f32, temp: Option<f32>) {
        // Để máy tự lo thì app không chuyển quạt, nên không đo được quạt thứ hai.
        if mode == "may" { self.second_rpm.set(f32::NAN) }
        self.pair.borrow_mut().tick(mode, dt, temp)
    }
}
/// Kiểm tra từng bước mà app cần, chỉ đọc. Dùng cho công cụ thinkpadinfo.
pub fn diagnose() -> Vec<String> {
    let m = msi::machine(&smbios());
    let mut out = vec![
        format!("Hãng: {} | Tên: {} | BIOS: {} | Vỏ: {}", m.maker, m.name, m.bios, m.chassis),
        format!("App nhận ra ThinkPad này: {}", supported(&m)),
        format!("Có PawnIO: {}", crate::hw::pawnio_dll().exists()),
    ];
    // Máy khác có thể dùng hai cổng này cho việc khác.
    if !m.maker.to_ascii_lowercase().starts_with("lenovo") { return out }
    let ec = match Module::load(include_bytes!("../pawnio/LpcACPIEC.bin")) {
        Ok(module) => Chip(Pawn(module)),
        Err(e) => { out.push(format!("Nạp module EC: LỖI {e}")); return out }
    };
    out.push("Nạp module EC: được".into());
    let lock = match Mutex::new("Global\\Access_EC") { Ok(l) => l, Err(e) => { out.push(format!("Khóa EC: LỖI {e}")); return out } };
    let _g = match lock.lock() { Ok(g) => g, Err(e) => { out.push(format!("Khóa EC: LỖI {e}")); return out } };
    out.push(format!("Cổng trạng thái: {:02X?}", ec.0.inb(COMMAND)));
    for (name, from, n) in [("quạt", FAN, 1), ("chọn quạt", SELECT, 1), ("nhiệt độ", CPU_TEMP, 8), ("tốc độ", RPM, 2), ("nhiệt độ thêm", 0xC0, 8)] {
        let v: Vec<String> = (from..from + n).map(|at| ec.get(at).map_or_else(|e| format!("({e})"), |v| format!("{v:02X}"))).collect();
        out.push(format!("0x{from:02X} {name}: {}", v.join(" ")));
    }
    out
}
fn setting(mode: u8) -> Setting { Setting { mode, boost: false } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msi::{LaptopFan, Memory};

    /// EC giả: nói đúng giao thức hai cổng, hai quạt có thanh ghi riêng.
    struct Fake { mem: RefCell<[u8; 256]>, fans: RefCell<[u8; 2]>, step: Cell<(u8, u8)>, out: Cell<Option<u8>>, dead: Cell<bool>, deaf: Cell<bool>, lose: Cell<u32>, writes: RefCell<Vec<(u8, u8)>> }
    impl Fake {
        fn new(fan: u8, cpu: u8) -> Self {
            let mut m = [0; 256];
            (m[SELECT as usize], m[CPU_TEMP as usize], m[GPU_TEMP as usize]) = (0xA4, cpu, 0x80);
            (m[RPM as usize], m[RPM as usize + 1]) = (0x10, 0x0E);
            Fake { mem: RefCell::new(m), fans: RefCell::new([fan; 2]), step: Cell::default(), out: Cell::default(), dead: Cell::default(), deaf: Cell::default(), lose: Cell::default(), writes: RefCell::default() }
        }
        fn poke(&self, at: u8, v: u8) { self.mem.borrow_mut()[at as usize] = v }
        fn picked(&self) -> usize { (self.mem.borrow()[SELECT as usize] & 1) as usize }
    }
    impl Ports for Fake {
        fn inb(&self, port: u16) -> Result<u8, String> {
            if self.dead.get() { return Ok(0xFF) }
            Ok(if port == COMMAND { self.out.get().is_some() as u8 } else { self.out.take().unwrap_or(0) })
        }
        fn outb(&self, port: u16, v: u8) -> Result<(), String> {
            assert!(self.out.get().is_none(), "ghi khi còn byte chưa lấy");
            let (command, at) = self.step.get();
            match (port, command) {
                (COMMAND, _) => self.step.set((v, 0)),
                (_, 0x80) => {
                    self.step.set((0, 0));
                    if self.lose.get() > 0 { self.lose.set(self.lose.get() - 1); return Ok(()) }
                    self.out.set(Some(if v == FAN { self.fans.borrow()[self.picked()] } else { self.mem.borrow()[v as usize] }));
                }
                (_, 0x81) => self.step.set((0x01, v)),
                (_, 0x01) => {
                    self.step.set((0, 0));
                    self.writes.borrow_mut().push((at, v));
                    if at == FAN { if !self.deaf.get() { let i = self.picked(); self.fans.borrow_mut()[i] = v } } else { self.poke(at, v) }
                }
                _ => panic!("byte lạc: {port:02X} {v:02X}"),
            }
            Ok(())
        }
        fn pause(&self, _: Duration) {}
    }
    /// Như `ThinkPad`, trên EC giả.
    struct Sim { ec: Chip<Fake>, pair: RefCell<Pair> }
    fn sim(fan: u8, cpu: u8) -> Sim { Sim { ec: Chip(Fake::new(fan, cpu)), pair: RefCell::default() } }
    impl Sim { fn fans(&self) -> [u8; 2] { *self.ec.0.fans.borrow() } fn heat(&self, t: u8) { self.ec.0.poke(CPU_TEMP, t) } }
    impl Panel for Sim {
        fn temp(&self) -> Option<f32> { self.ec.temp() }
        fn now(&self) -> Result<Setting, String> { self.ec.mode().map(|m| setting(m.0)) }
        fn put(&self, _: Setting, want: Setting) -> Result<(), String> { self.ec.set_mode(want.mode) }
        fn want(&self, _: &str, _: bool) -> Setting { setting(self.pair.borrow().wanted()) }
        fn known(&self, _: Setting) -> bool { true }
        fn modes(&self) -> &'static [&'static str] { &ALL_MODES }
        fn guards_heat(&self) -> bool { true }
        fn home(&self, _: Setting) -> Setting { setting(BOTH_AUTO) }
        fn tick(&self, mode: &'static str, dt: f32, temp: Option<f32>) { self.pair.borrow_mut().tick(mode, dt, temp) }
    }
    #[derive(Default)]
    struct Mem(Cell<Option<Setting>>);
    impl Memory for Mem {
        fn load(&self) -> Option<Setting> { self.0.get() }
        fn save(&self, s: Option<Setting>) -> bool { self.0.set(s); true }
    }
    fn run(f: &mut LaptopFan, s: &Sim, mem: &Mem, mode: &str, n: usize) -> &'static str {
        (0..n).map(|_| f.step(2.0, Some(s), mode, None, mem).state).last().unwrap()
    }

    #[test]
    fn own_mode_writes_nothing() {
        let (s, mem) = (sim(0x80, 55), Mem::default());
        let mut f = LaptopFan::new(&mem);
        for mode in ["", "may", "linh tinh"] { assert_eq!(run(&mut f, &s, &mem, mode, 5), "may") }
        assert_eq!(s.ec.rpm(), 3600.0);
        assert!(f.stop(Some(&s), &mem, || {}) && s.ec.0.writes.borrow().is_empty() && mem.load().is_none());
    }
    #[test]
    fn every_mode_sets_both_fans_and_gives_them_back() {
        // Kể cả khi phần mềm khác bỏ quên quạt ở một mức cố định, app luôn trả về tự động.
        for original in [0x80, 0x84, 0x07, 0x00, 0x47] {
            let (s, mem) = (sim(original, 60), Mem::default());
            let mut f = LaptopFan::new(&mem);
            for (mode, want) in [("em", 2), ("chuan", 3), ("mat", 5), ("toida", 7), ("tuychinh", 1)] {
                assert_eq!(run(&mut f, &s, &mem, mode, 3), "on", "{mode}");
                assert_eq!(s.fans(), [want; 2], "{mode}");
            }
            assert_eq!(run(&mut f, &s, &mem, "may", 2), "may");
            assert_eq!((s.fans(), mem.load()), ([0x84; 2], None));
            assert_eq!(s.ec.0.mem.borrow()[SELECT as usize], 0xA4, "ô chọn quạt về như cũ");
            assert!(s.ec.0.writes.borrow().iter().all(|w| matches!(w, (SELECT, 0xA4 | 0xA5) | (FAN, 0x84 | 1..=7))));
        }
    }
    #[test]
    fn follows_heat_and_never_quiet_when_hot() {
        for mode in THINKPAD_MODES.iter().skip(1) {
            let (s, mem) = (sim(0x80, 50), Mem::default());
            let mut f = LaptopFan::new(&mem);
            run(&mut f, &s, &mem, mode, 5);
            let cool = s.fans()[0];
            s.heat(91);
            assert_eq!(run(&mut f, &s, &mem, mode, 3), "on");
            assert_eq!(s.fans(), [7; 2], "{mode}: 91 °C trong 6 giây");
            run(&mut f, &s, &mem, mode, 40);
            s.heat(50);
            run(&mut f, &s, &mem, mode, 90);
            assert_eq!(s.fans(), [cool; 2], "{mode}: nguội lại");
            // VGA nóng cũng tính; mất cảm biến thì chạy hết mức.
            s.ec.0.poke(GPU_TEMP, 92);
            run(&mut f, &s, &mem, mode, 3);
            assert_eq!(s.fans(), [7; 2]);
            s.ec.0.poke(GPU_TEMP, 0);
            run(&mut f, &s, &mem, mode, 90);
            s.heat(0);
            run(&mut f, &s, &mem, mode, 3);
            assert_eq!(s.fans(), [7; 2], "{mode}: mất số đo");
        }
    }
    #[test]
    fn custom_curve_is_used_and_a_broken_one_ignored() {
        let (s, mem) = (sim(0x80, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        s.pair.borrow_mut().first.drawn = parse_curve("50:65 60:65 70:77 80:88 86:100\n");
        run(&mut f, &s, &mem, "tuychinh", 2);
        assert_eq!(s.fans(), [4; 2]);
        assert!(parse_curve("50:10 60:20 70:30 80:40 86:50\n").is_none());
    }
    #[test]
    fn crash_leaves_a_note_and_the_next_run_restores() {
        let (s, mem) = (sim(0x80, 60), Mem::default());
        run(&mut LaptopFan::new(&mem), &s, &mem, "em", 2);
        assert!(mem.load().is_some() && s.fans() == [2; 2]);
        // File đọc lại từ đĩa có thể không hiểu được: vẫn trả về tự động.
        mem.0.set(mem.load().map(|m| Setting::parse(&m.text())));
        assert!(LaptopFan::new(&mem).stop(Some(&s), &mem, || {}));
        assert_eq!((s.fans(), mem.load()), ([0x84; 2], None));
    }
    #[test]
    fn gives_up_when_the_chip_ignores_or_dies() {
        let (s, mem) = (sim(0x80, 60), Mem::default());
        s.ec.0.deaf.set(true);
        let mut f = LaptopFan::new(&mem);
        assert_eq!(run(&mut f, &s, &mem, "mat", 8), "bad");
        assert_eq!(s.fans(), [0x80; 2]);
        let (s, mem) = (sim(0x80, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        run(&mut f, &s, &mem, "em", 2);
        s.ec.0.dead.set(true);
        assert_eq!(run(&mut f, &s, &mem, "em", 6), "bad");
        assert!(!f.stop(Some(&s), &mem, || {}) && mem.load().is_some(), "chưa trả được thì vẫn nhớ");
        s.ec.0.dead.set(false);
        assert!(f.stop(Some(&s), &mem, || {}) && s.fans() == [0x84; 2]);
    }
    #[test]
    fn only_one_fan_changed_by_someone_else_is_noticed() {
        let (s, mem) = (sim(0x80, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        run(&mut f, &s, &mem, "mat", 3);
        s.ec.0.fans.borrow_mut()[1] = 0x80;
        assert_eq!(s.ec.mode().unwrap().0, OWN << 4 | 5);
        run(&mut f, &s, &mem, "mat", 1);
        assert_eq!(s.fans(), [5; 2]);
    }
    #[test]
    fn each_fan_has_its_own_mode() {
        let (s, mem) = (sim(0x80, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        let mut go = |first: &str, second: &str| { let m = s.pair.borrow_mut().choose([first, second]); (run(&mut f, &s, &mem, m, 3), s.fans()) };
        assert_eq!(go("may", "may"), ("may", [0x80; 2]));
        assert_eq!(go("may", "toida"), ("on", [0x84, 7]), "chỉ quạt VGA");
        assert_eq!(go("em", "toida"), ("on", [2, 7]));
        assert_eq!(go("", ""), ("on", [2, 7]), "file đang ghi dở");
        assert_eq!(go("toida", "em"), ("on", [7, 2]));
        assert_eq!(go("mat", "may"), ("on", [5, 5]), "quạt VGA theo quạt CPU");
        assert_eq!(go("mat", "linh tinh"), ("on", [5, 5]));
        assert_eq!(go("may", "may"), ("may", [0x84; 2]));
        s.heat(92);
        assert_eq!(go("may", "em"), ("on", [0x84, 7]));
        assert!(mem.load().is_some() && s.ec.mode().unwrap().1 == 3600.0);
    }
    #[test]
    fn chip_retries_and_refuses_other_registers() {
        let s = sim(0x80, 61);
        s.ec.0.lose.set(2);
        assert_eq!(s.ec.get(CPU_TEMP), Ok(61));
        for (at, v) in [(FAN, 0), (FAN, 0x40), (FAN, 0x47), (FAN, 0x80), (FAN, 8), (0x30, 1), (0x78, 1)] { assert!(s.ec.set(at, v).is_err(), "{at:02X} {v:02X}") }
        assert!(s.ec.0.writes.borrow().is_empty());
    }
    #[test]
    fn levels() {
        assert_eq!([0.0, 30.0, 42.0, 53.0, 65.0, 77.0, 88.0, 100.0].map(|d| level(d, None)), [1, 1, 2, 3, 4, 5, 6, 7]);
        for now in 1..=7 { assert_eq!((level(100.0, Some(now)), level(30.0, Some(now))), (7, 1)) }
        assert_eq!((level(48.0, Some(2)), level(48.0, Some(3))), (2, 3), "ở giữa thì giữ mức cũ");
    }
    #[test]
    fn only_this_thinkpad() {
        let m = |maker: &str, name: &str, bios: &str, chassis| msi::Machine { maker: maker.into(), name: name.into(), bios: bios.into(), chassis };
        assert!(supported(&m("LENOVO", "ThinkPad P1 Gen 2", "N2OET54W (1.41 )", 10)) && supported(&m("LENOVO", "ThinkPad X1 Extreme 2nd", "N2OET41W (1.28 )", 10)));
        for bad in [m("LENOVO", "ThinkPad P1 Gen 3", "N2VET30W", 10), m("LENOVO", "ThinkPad P1", "N2EET50W", 10), m("LENOVO", "ThinkPad P1 Gen 2", "", 10), m("LENOVO", "ThinkPad P1 Gen 2", "N2OET54W", 3), m("ASUS", "ThinkPad", "N2OET54W", 10)] { assert!(!supported(&bad)) }
    }
}
