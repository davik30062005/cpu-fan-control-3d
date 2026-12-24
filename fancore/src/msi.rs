//! Quạt laptop MSI: chỉ đổi giữa các chế độ có sẵn trong máy (êm, Cooler Boost), không đụng tới bảng tốc độ quạt.
//! Firmware của máy vẫn tự chỉnh quạt trong từng chế độ. Trạng thái gốc được nhớ trước lần ghi đầu và trả lại khi dừng.
//! Địa chỉ thanh ghi: tài liệu công khai của msi-ec và GhostDeck cho bo 14P1.
use crate::msiwmi::{explain, Call, Msi};
use std::time::SystemTime;

pub(crate) type Pack = [u8; 32];
/// Tên chế độ trong file `.lmode`; "may" là để máy tự lo, app không ghi gì.
pub const LAPTOP_MODES: [&str; 3] = ["may", "em", "toida"];

const CPU_TEMP: u8 = 0x68;
const BOOST: u8 = 0x98;
const BOOST_BIT: u8 = 0x80;
const FAN_MODE: u8 = 0xD4;
const AUTO: u8 = 0x0D;
const SILENT: u8 = 0x1D;
const ADVANCED: u8 = 0x8D;
/// Đang êm mà CPU nóng từ mức này (°C) trong `HOT_SECS` giây thì về tự động, nguội hẳn mới êm lại.
const HOT: f32 = 90.0;
const HOT_SECS: f32 = 4.0;
const COOL: f32 = 75.0;
const COOL_SECS: f32 = 60.0;
/// Ghi không ăn, hoặc bị phần mềm khác đổi, bấy nhiêu lần thì thôi. Yên được `CALM_SECS` giây thì đếm lại.
const TRIES: u32 = 3;
const CALM_SECS: f32 = 60.0;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Machine { pub maker: String, pub name: String, pub bios: String, pub chassis: u8 }
/// Chỉ lấy hãng, tên máy, bản BIOS và loại vỏ từ bảng SMBIOS.
pub(crate) fn machine(t: &[u8]) -> Machine {
    let (mut m, mut at, mut seen) = (Machine::default(), 0, [false; 4]);
    while let Some(&len) = t.get(at + 1) {
        let (kind, len) = (t[at], len as usize);
        if len < 4 || at + len > t.len() || kind == 127 { break }
        let s = &t[at..at + len];
        let end = t[at + len..].windows(2).position(|w| w == [0, 0]).map_or(t.len(), |p| at + len + p);
        let text = |o: usize| s.get(o).filter(|n| **n > 0).and_then(|n| t[at + len..end].split(|c| *c == 0).nth(*n as usize - 1)).map(clean).unwrap_or_default();
        if kind < 4 && !std::mem::replace(&mut seen[kind as usize], true) {
            match kind {
                0 => m.bios = text(5),
                1 => (m.maker, m.name) = (text(4), text(6)),
                3 => m.chassis = s.get(5).map_or(0, |c| c & 0x7F),
                _ => {}
            }
        }
        at = end + 2;
    }
    m
}
fn clean(b: &[u8]) -> String { b.iter().filter(|c| (32..127).contains(*c)).map(|c| *c as char).collect::<String>().trim().into() }
pub(crate) fn is_portable(m: &Machine) -> bool { matches!(m.chassis, 8..=10 | 14 | 31 | 32) }
fn is_msi_laptop(m: &Machine) -> bool { m.maker.to_ascii_lowercase().starts_with("micro-star") && is_portable(m) }
pub(crate) fn smbios() -> Vec<u8> {
    #[link(name = "kernel32")]
    extern "system" { fn GetSystemFirmwareTable(sig: u32, id: u32, buf: *mut u8, n: u32) -> u32; }
    let sig = u32::from_be_bytes(*b"RSMB");
    // SAFETY: lần đầu chỉ hỏi độ dài, lần sau bộ đệm dài đúng chừng đó.
    unsafe {
        let n = GetSystemFirmwareTable(sig, 0, std::ptr::null_mut(), 0);
        let mut b = vec![0; n as usize];
        let got = GetSystemFirmwareTable(sig, 0, b.as_mut_ptr(), n);
        if got > n || got < 8 { return vec![] }
        b.truncate(got as usize);
        b.split_off(8)
    }
}
/// Máy này có phải laptop MSI không. Chưa nói là chỉnh được quạt.
pub fn msi_laptop() -> bool { is_msi_laptop(&machine(&smbios())) }

fn firmware(p: &Pack) -> String { clean(p[2..30].split(|&c| c == 0).next().unwrap_or_default()) }
/// Chỉ ghi trên đúng dòng bo đã có tài liệu: Cyborg 14 (14P1IMS1) và Creator M14 cùng bo (14P1IWS1).
fn supported(fw: &str) -> bool { fw.starts_with("14P1IMS1.1") || fw.starts_with("14P1IWS1.1") }

/// Bộ nhớ của chip điều khiển trong laptop (EC).
pub trait Ec {
    fn get(&self, at: u8) -> Result<u8, String>;
    fn set(&self, at: u8, v: u8) -> Result<(), String>;
}
/// Laptop đã qua mọi bước nhận dạng. Chỉ dùng trên luồng đã mở nó.
pub struct Laptop { msi: Msi, pub firmware: String }
/// Không mở được; `forever`: máy không hợp, thử lại cũng vậy.
#[derive(Debug)]
pub struct Refused { pub forever: bool, pub why: String }
impl Laptop {
    pub fn open() -> Result<Laptop, Refused> {
        let no = |forever, why: String| Refused { forever, why };
        if !msi_laptop() { return Err(no(true, "không phải laptop MSI".into())) }
        let wmi = |e: u32| no(false, format!("{} (0x{e:08X})", explain(e)));
        let msi = Msi::open().map_err(wmi)?;
        let p = msi.call(Call::Wmi).map_err(wmi)?;
        if p[0] == 0 { return Err(no(false, "máy không cho biết phiên bản giao diện".into())) }
        if p[1] != 2 { return Err(no(true, format!("giao diện MSI phiên bản {}.{}, app chỉ biết phiên bản 2", p[1], p[2]))) }
        let p = msi.call(Call::Ec).map_err(wmi)?;
        if p[0] == 0 { return Err(no(false, "máy không cho biết firmware".into())) }
        let firmware = firmware(&p);
        if !supported(&firmware) { return Err(no(true, format!("firmware {firmware} chưa có trong danh sách hỗ trợ"))) }
        Ok(Laptop { msi, firmware })
    }
    /// Tốc độ quạt (vòng/phút); NaN nếu không đọc được.
    pub fn rpm(&self) -> f32 { self.msi.call(Call::Fan).map_or(f32::NAN, |p| rpm(&p)) }
}
impl Ec for Laptop {
    fn get(&self, at: u8) -> Result<u8, String> {
        let p = self.msi.call(Call::Get(at)).map_err(|e| explain(e).to_string())?;
        if p[0] == 0 { Err(format!("máy không cho đọc 0x{at:02X}")) } else { Ok(p[1]) }
    }
    fn set(&self, at: u8, v: u8) -> Result<(), String> {
        // Chốt chặn cuối: không bao giờ ghi ra ngoài hai chỗ này.
        if !matches!(at, BOOST | FAN_MODE) { return Err(format!("không được ghi 0x{at:02X}")) }
        let p = self.msi.call(Call::Set(at, v)).map_err(|e| explain(e).to_string())?;
        if p[0] == 0 { Err(format!("máy không nhận lệnh ghi 0x{at:02X}")) } else { Ok(()) }
    }
}
/// Quạt nhanh nhất trong bốn số đo 16 bit, byte cao trước, từ byte 1.
fn rpm(p: &Pack) -> f32 {
    if p[0] == 0 { return f32::NAN }
    (0..4).map(|i| match u16::from_be_bytes([p[1 + i * 2], p[2 + i * 2]]) as u32 { 0 => 0.0, n if 480_000 / n > 10_000 => f32::NAN, n => (480_000 / n) as f32 }).fold(f32::NAN, f32::max)
}

/// Thứ app đổi: chế độ quạt và Cooler Boost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting { pub(crate) mode: u8, pub(crate) boost: bool }
impl Setting {
    pub fn text(self) -> String { format!("{:02X} {}\n", self.mode, self.boost as u8) }
    /// Đọc file đánh dấu. Hỏng thì coi như máy vốn tự động.
    pub fn parse(s: &str) -> Setting {
        let read = || { let (m, b) = s.trim().split_once(' ')?; Some(Setting { mode: u8::from_str_radix(m, 16).ok().filter(|m| known_mode(*m) || (1..=3).contains(m))?, boost: match b { "0" => false, "1" => true, _ => return None } }) };
        read().unwrap_or(Setting { mode: AUTO, boost: false })
    }
}
fn known_mode(m: u8) -> bool { matches!(m, AUTO | SILENT | ADVANCED) }

/// Phần khác nhau giữa các hãng laptop.
pub trait Panel {
    fn temp(&self) -> Option<f32>;
    fn now(&self) -> Result<Setting, String>;
    fn put(&self, now: Setting, want: Setting) -> Result<(), String>;
    /// Trạng thái ứng với tên chế độ; `hot` là đang quá nóng để chạy êm.
    fn want(&self, mode: &str, hot: bool) -> Setting;
    fn known(&self, s: Setting) -> bool;
    /// Không đọc được nhiệt độ thì có phải bỏ chế độ êm không.
    fn needs_temp(&self) -> bool { true }
    /// Các chế độ của máy này; tên khác coi như "may".
    fn modes(&self) -> &'static [&'static str] { &LAPTOP_MODES }
    /// Máy có tự lo lúc nóng trong mọi chế độ không; có thì không cần tạm bỏ chế độ êm.
    fn guards_heat(&self) -> bool { false }
    /// Trạng thái để trả lại khi thôi chỉnh. Không hiểu trạng thái gốc thì về tự động.
    fn home(&self, original: Setting) -> Setting { if self.known(original) { original } else { self.want("em", true) } }
    /// Gọi mỗi bước, trước `want`: cho máy mà mức quạt đổi theo nhiệt độ.
    fn tick(&self, _mode: &'static str, _dt: f32, _temp: Option<f32>) {}
}
impl<T: Ec> Panel for T {
    fn temp(&self) -> Option<f32> { self.get(CPU_TEMP).ok().filter(|t| (1..=110).contains(t)).map(f32::from) }
    fn now(&self) -> Result<Setting, String> { read(self).map(|r| r.0) }
    fn put(&self, _: Setting, want: Setting) -> Result<(), String> { let (now, raw) = read(self)?; write(self, now, raw, want) }
    fn want(&self, mode: &str, hot: bool) -> Setting { Setting { mode: if mode == "em" && !hot { SILENT } else { AUTO }, boost: mode == "toida" } }
    fn known(&self, s: Setting) -> bool { known_mode(s.mode) }
}

/// File nhớ trạng thái gốc; còn file nghĩa là app chưa trả quạt.
pub trait Memory {
    fn load(&self) -> Option<Setting>;
    /// `None` là xóa. Trả về có làm được không.
    fn save(&self, s: Option<Setting>) -> bool;
}

/// Trạng thái để ghi vào nhật ký.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub mode: &'static str,
    /// "none" không chỉnh được, "may" máy tự lo, "on" app đang giữ chế độ, "hot" tạm về tự động vì nóng, "bad" máy không nghe lời.
    pub state: &'static str,
    pub temp: f32,
}

pub struct LaptopFan {
    mode: &'static str,
    /// Trạng thái gốc, có khi app đang giữ quạt.
    original: Option<Setting>,
    /// Lần trước chưa trả quạt: trả xong mới làm gì khác.
    restore: bool,
    applied: Option<Setting>,
    misses: u32,
    calm: f32,
    hot: bool,
    heat_for: f32,
    release_fails: u32,
    /// Máy không nghe lời; kèm lúc file chế độ được lưu, lưu lại thì thử lại.
    bad: Option<Option<SystemTime>>,
    notes: Vec<String>,
}
impl LaptopFan {
    pub fn new(memory: &dyn Memory) -> Self {
        let original = memory.load();
        Self { mode: "", original, restore: original.is_some(), applied: None, misses: 0, calm: 0.0, hot: false, heat_for: 0.0, release_fails: 0, bad: None, notes: vec![] }
    }
    pub fn holding(&self) -> bool { self.original.is_some() }
    pub fn notes(&mut self) -> Vec<String> { std::mem::take(&mut self.notes) }

    /// Gọi đều đặn, cách nhau `dt` giây. `wanted` là nội dung file chế độ, `saved` là lúc nó được lưu.
    pub fn step(&mut self, dt: f32, ec: Option<&dyn Panel>, wanted: &str, saved: Option<SystemTime>, memory: &dyn Memory) -> Report {
        let dt = if dt.is_finite() { dt.clamp(0.0, 5.0) } else { 0.0 };
        let name = wanted.trim();
        // File trống (đang ghi dở) thì giữ chế độ đang dùng; trống hoặc lạ từ đầu là để máy tự lo.
        if !name.is_empty() || self.mode.is_empty() {
            let new = ec.map_or(&LAPTOP_MODES[..], |e| e.modes()).iter().find(|m| **m == name).copied().unwrap_or("may");
            if new != self.mode { (self.mode, self.misses, self.calm, self.hot, self.heat_for) = (new, 0, 0.0, false, 0.0) }
        }
        if self.bad.is_some_and(|at| at != saved) { (self.bad, self.misses) = (None, 0) }
        let Some(ec) = ec else { return Report { mode: self.mode, state: "none", temp: f32::NAN } };
        let temp = ec.temp();
        ec.tick(self.mode, dt, temp);
        if self.mode == "em" && !ec.guards_heat() { self.watch_heat(dt, temp, ec.needs_temp()) }
        if !self.restore && self.mode != "may" && self.bad.is_none() {
            if let Err(e) = self.drive(dt, ec, memory) {
                self.notes.push(format!("quạt laptop: {e}"));
                self.misses += 1;
            }
            if self.misses >= TRIES {
                self.notes.push("quạt laptop: máy không làm theo hoặc phần mềm khác đang chỉnh, app thôi chỉnh".into());
                self.bad = Some(saved);
            }
        }
        if self.restore || self.mode == "may" || self.bad.is_some() { self.give_back(ec, memory); }
        let state = if self.bad.is_some() || self.release_fails >= TRIES { "bad" } else if !self.holding() { "may" } else if self.hot { "hot" } else { "on" };
        Report { mode: self.mode, state, temp: temp.unwrap_or(f32::NAN) }
    }

    /// Chế độ êm: nóng, hoặc không đọc được nhiệt độ, thì tạm về tự động.
    fn watch_heat(&mut self, dt: f32, temp: Option<f32>, needed: bool) {
        let turn = if self.hot { temp.is_some_and(|t| t <= COOL) } else { temp.map_or(needed, |t| t >= HOT) };
        self.heat_for = if turn { self.heat_for + dt } else { 0.0 };
        if self.heat_for >= if self.hot { COOL_SECS } else { HOT_SECS } {
            (self.hot, self.heat_for) = (!self.hot, 0.0);
            self.notes.push(format!("quạt laptop: {}", if self.hot { "CPU nóng hoặc mất số đo, tạm bỏ chế độ êm" } else { "CPU đã nguội, êm trở lại" }));
        }
    }
    fn drive(&mut self, dt: f32, ec: &dyn Panel, memory: &dyn Memory) -> Result<(), String> {
        let now = ec.now()?;
        if self.original.is_none() {
            if !ec.known(now) { return Err(format!("chế độ quạt đang là 0x{:02X}, app không biết nên không đụng vào", now.mode)) }
            if !memory.save(Some(now)) { return Err("không ghi được file nhớ trạng thái gốc".into()) }
            self.original = Some(now);
        }
        let want = ec.want(self.mode, self.hot);
        if now == want {
            self.applied = Some(want);
            self.calm += dt;
            if self.calm >= CALM_SECS { self.misses = 0 }
            return Ok(());
        }
        // Đã đặt rồi mà giờ lại khác: ghi không ăn, hoặc phần mềm khác vừa đổi.
        if self.applied == Some(want) {
            self.misses += 1;
            self.calm = 0.0;
            self.notes.push(format!("quạt laptop: đọc lại lệch lần {}: {now:?}", self.misses));
            if self.misses >= TRIES { return Ok(()) }
        }
        self.applied = Some(want);
        ec.put(now, want)
    }
    /// Một lần thử trả máy về trạng thái gốc. true khi đã đọc lại đúng.
    fn give_back(&mut self, ec: &dyn Panel, memory: &dyn Memory) -> bool {
        self.applied = None;
        let Some(original) = self.original else { self.release_fails = 0; return true };
        let original = ec.home(original);
        let r = ec.now().and_then(|now| if now == original { Ok(true) } else { ec.put(now, original).map(|_| false) });
        match r {
            Ok(true) if memory.save(None) => {
                self.notes.push("quạt laptop: đã trả quạt cho máy".into());
                (self.original, self.restore, self.release_fails) = (None, false, 0);
                return true;
            }
            Ok(true) => self.notes.push("quạt laptop: đã trả quạt nhưng không xóa được file đánh dấu".into()),
            Ok(false) => {}
            Err(e) => self.notes.push(format!("quạt laptop: trả chưa được: {e}")),
        }
        self.release_fails += 1;
        false
    }
    /// Trả quạt trước khi thoát.
    pub fn stop(&mut self, ec: Option<&dyn Panel>, memory: &dyn Memory, pause: impl Fn()) -> bool {
        let Some(ec) = ec else { return !self.holding() };
        (0..8).any(|i| { if i > 0 { pause() } self.give_back(ec, memory) })
    }
}
/// Đọc trạng thái, kèm nguyên byte chứa bit Cooler Boost để giữ các bit khác.
fn read<T: Ec + ?Sized>(ec: &T) -> Result<(Setting, u8), String> {
    let (mode, raw) = (ec.get(FAN_MODE)?, ec.get(BOOST)?);
    Ok((Setting { mode, boost: raw & BOOST_BIT != 0 }, raw))
}
fn write<T: Ec + ?Sized>(ec: &T, now: Setting, raw: u8, want: Setting) -> Result<(), String> {
    // Cooler Boost chỉ tắt sau khi đã đổi chế độ, và bật trước, để quạt không chậm đi giữa chừng.
    let boost = || if now.boost == want.boost { Ok(()) } else { ec.set(BOOST, if want.boost { raw | BOOST_BIT } else { raw & !BOOST_BIT }) };
    if want.boost { boost()? }
    if now.mode != want.mode { ec.set(FAN_MODE, want.mode)? }
    if want.boost { Ok(()) } else { boost() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    struct Fake { mem: RefCell<[u8; 256]>, deaf: Cell<bool>, broken: Cell<bool>, writes: RefCell<Vec<(u8, u8)>> }
    impl Fake {
        fn new(mode: u8, boost: u8, temp: u8) -> Self {
            let mut m = [0; 256];
            (m[FAN_MODE as usize], m[BOOST as usize], m[CPU_TEMP as usize]) = (mode, boost, temp);
            Fake { mem: RefCell::new(m), deaf: Cell::new(false), broken: Cell::new(false), writes: RefCell::default() }
        }
        fn poke(&self, at: u8, v: u8) { self.mem.borrow_mut()[at as usize] = v }
        fn state(&self) -> (u8, u8) { let m = self.mem.borrow(); (m[FAN_MODE as usize], m[BOOST as usize]) }
    }
    impl Ec for Fake {
        fn get(&self, at: u8) -> Result<u8, String> { if self.broken.get() { Err("hỏng".into()) } else { Ok(self.mem.borrow()[at as usize]) } }
        fn set(&self, at: u8, v: u8) -> Result<(), String> {
            if self.broken.get() { return Err("hỏng".into()) }
            self.writes.borrow_mut().push((at, v));
            if !self.deaf.get() { self.poke(at, v) }
            Ok(())
        }
    }
    #[derive(Default)]
    struct Mem { s: Cell<Option<Setting>>, locked: Cell<bool> }
    impl Memory for Mem {
        fn load(&self) -> Option<Setting> { self.s.get() }
        fn save(&self, s: Option<Setting>) -> bool { if self.locked.get() { return false } self.s.set(s); true }
    }
    fn at(n: u64) -> Option<SystemTime> { Some(SystemTime::UNIX_EPOCH + Duration::from_secs(n)) }

    #[test]
    fn writes_nothing_until_asked() {
        let (ec, mem) = (Fake::new(ADVANCED, 0x02, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        for text in ["", "may", "chuan", "tuychinh", "linh tinh"] { assert_eq!(f.step(2.0, Some(&ec), text, None, &mem).state, "may") }
        assert!(f.stop(Some(&ec), &mem, || {}));
        assert!(ec.writes.borrow().is_empty() && mem.load().is_none());
    }
    #[test]
    fn each_mode_and_back_to_the_original() {
        for original in [AUTO, SILENT, ADVANCED] {
            // Bit khác của byte Cooler Boost phải còn nguyên.
            let (ec, mem) = (Fake::new(original, 0x02, 60), Mem::default());
            let mut f = LaptopFan::new(&mem);
            assert_eq!(f.step(2.0, Some(&ec), "em", at(1), &mem).state, "on");
            assert_eq!((ec.state(), mem.load()), ((SILENT, 0x02), Some(Setting { mode: original, boost: false })));
            f.step(2.0, Some(&ec), "toida", at(2), &mem);
            assert_eq!(ec.state(), (AUTO, 0x82));
            f.step(2.0, Some(&ec), "", at(2), &mem);
            assert_eq!(ec.state(), (AUTO, 0x82), "file trống giữ chế độ cũ");
            f.step(2.0, Some(&ec), "may", at(3), &mem);
            assert_eq!(f.step(2.0, Some(&ec), "may", at(3), &mem).state, "may");
            assert_eq!((ec.state(), mem.load()), ((original, 0x02), None));
            assert!(ec.writes.borrow().iter().all(|w| matches!(w.0, BOOST | FAN_MODE)));
        }
    }
    #[test]
    fn stop_and_crash_restore() {
        let (ec, mem) = (Fake::new(AUTO, 0, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        f.step(2.0, Some(&ec), "toida", None, &mem);
        // Chết ngang: tiến trình khác đọc file nhớ rồi trả.
        drop(f);
        let mut g = LaptopFan::new(&mem);
        assert!(g.holding() && g.stop(Some(&ec), &mem, || {}));
        assert_eq!((ec.state(), mem.load()), ((AUTO, 0), None));
        // Mở lại sau khi chết: trả trước, rồi mới theo chế độ người dùng chọn.
        mem.s.set(Some(Setting { mode: ADVANCED, boost: false }));
        let mut h = LaptopFan::new(&mem);
        for _ in 0..4 { h.step(2.0, Some(&ec), "em", None, &mem); }
        assert_eq!((ec.state().0, mem.load()), (SILENT, Some(Setting { mode: ADVANCED, boost: false })));
        assert!(!LaptopFan::new(&mem).stop(None, &mem, || {}));
    }
    #[test]
    fn heat_leaves_silent_and_comes_back() {
        let (ec, mem) = (Fake::new(AUTO, 0, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        let mut run = |n: usize| { let mut r = "";  for _ in 0..n { r = f.step(2.0, Some(&ec), "em", None, &mem).state } r };
        assert_eq!(run(3), "on");
        ec.poke(CPU_TEMP, 92);
        assert_eq!((run(1), run(2), ec.state().0), ("on", "hot", AUTO));
        ec.poke(CPU_TEMP, 80);
        assert_eq!(run(60), "hot", "chưa đủ nguội");
        ec.poke(CPU_TEMP, 70);
        assert_eq!((run(10), run(25), ec.state().0), ("hot", "on", SILENT));
        ec.poke(CPU_TEMP, 0);
        assert_eq!((run(3), ec.state().0), ("hot", AUTO), "mất số đo cũng bỏ êm");
    }
    #[test]
    fn gives_up_when_ignored_or_overridden() {
        let (ec, mem) = (Fake::new(AUTO, 0, 60), Mem::default());
        ec.deaf.set(true);
        let mut f = LaptopFan::new(&mem);
        let r: Vec<_> = (0..6).map(|_| f.step(2.0, Some(&ec), "em", at(1), &mem).state).collect();
        assert_eq!(r[5], "bad");
        let n = ec.writes.borrow().len();
        for _ in 0..20 { f.step(2.0, Some(&ec), "em", at(1), &mem); }
        assert_eq!((ec.writes.borrow().len(), mem.load()), (n, None), "thôi hẳn, không ghi nữa");
        ec.deaf.set(false);
        assert_eq!(f.step(2.0, Some(&ec), "em", at(2), &mem).state, "on", "chọn lại thì thử lại");
        // MSI Center cứ đổi lại.
        let r: Vec<_> = (0..8).map(|_| { let s = f.step(2.0, Some(&ec), "em", at(2), &mem).state; ec.poke(FAN_MODE, ADVANCED); s }).collect();
        assert_eq!(r[7], "bad");
    }
    #[test]
    fn refuses_unknown_mode_and_missing_memory() {
        let (ec, mem) = (Fake::new(0x00, 0, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        for _ in 0..5 { f.step(2.0, Some(&ec), "toida", None, &mem); }
        assert!(ec.writes.borrow().is_empty());
        let (ec, mem) = (Fake::new(AUTO, 0, 60), Mem::default());
        mem.locked.set(true);
        let mut f = LaptopFan::new(&mem);
        for _ in 0..5 { f.step(2.0, Some(&ec), "toida", None, &mem); }
        assert!(ec.writes.borrow().is_empty(), "không nhớ được trạng thái gốc thì không ghi");
        assert_eq!(f.step(2.0, None, "toida", None, &mem).state, "none");
    }
    #[test]
    fn keeps_trying_to_give_back_when_broken() {
        let (ec, mem) = (Fake::new(AUTO, 0, 60), Mem::default());
        let mut f = LaptopFan::new(&mem);
        f.step(2.0, Some(&ec), "toida", None, &mem);
        ec.broken.set(true);
        assert!(!f.stop(Some(&ec), &mem, || {}) && mem.load().is_some());
        ec.broken.set(false);
        assert!(f.stop(Some(&ec), &mem, || {}) && mem.load().is_none() && ec.state() == (AUTO, 0));
    }
    #[test]
    fn memory_text() {
        for s in [Setting { mode: ADVANCED, boost: true }, Setting { mode: SILENT, boost: false }] { assert_eq!(Setting::parse(&s.text()), s) }
        for bad in ["", "FF 0", "0D", "0D 7", "xx"] { assert_eq!(Setting::parse(bad), Setting { mode: AUTO, boost: false }) }
    }
    fn table(maker: &str, chassis: u8) -> Vec<u8> {
        let mut t = vec![0, 6, 0, 0, 0, 1]; t.extend(b"E14P1IMS.105\0\0");
        t.extend([1, 8, 0, 0, 1, 2, 0, 3]); t.extend(maker.bytes()); t.extend(b"\0Cyborg 14 A13VF\0X\0\0");
        t.extend([3, 6, 0, 0, 0, chassis, 0, 0, 127, 4, 0, 0, 0, 0]); t
    }
    #[test]
    fn only_msi_laptops_with_a_known_board() {
        let yes = |maker, c| is_msi_laptop(&machine(&table(maker, c)));
        assert!(yes("Micro-Star International Co., Ltd.", 10));
        assert!(!yes("Micro-Star International Co., Ltd.", 3) && !yes("ASUS", 10) && !is_msi_laptop(&machine(&[])));
        for n in 0..60 { machine(&table("X", 10)[..n]); }
        // Hai bản EC công khai: msi-ec #379 và #642.
        for fw in [b"14P1IMS1.10602192024 8:13:10", b"14P1IMS1.1040108202413:55:08"] { let mut p = [0; 32]; p[2..30].copy_from_slice(fw); assert!(supported(&firmware(&p))) }
        assert!(!supported("17S1IMS1.114") && !supported(""));
        let mut p = [0; 32]; (p[0], p[2]) = (1, 0xDE);
        assert_eq!(rpm(&p), 2162.0);
        assert!(rpm(&[0; 32]).is_nan());
    }
}
