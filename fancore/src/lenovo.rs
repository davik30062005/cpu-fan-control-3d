//! Quạt laptop Lenovo IdeaPad Gaming 3: chỉ đổi giữa ba chế độ của phím Fn+Q (tiết kiệm, cân bằng, hiệu năng).
//! Firmware của máy vẫn tự chỉnh quạt trong từng chế độ. Lệnh và giá trị: tài liệu công khai của nhân Linux và ArchWiki.
use crate::msi::{self, smbios, Panel, Refused, Setting};
use crate::msiwmi::{explain, Ask, Zone};
use crate::thinkpad::{thinkpad, ThinkPad};

const QUIET: u8 = 1;
const BALANCED: u8 = 2;
const PERFORMANCE: u8 = 3;

/// Laptop Lenovo mà app biết cách đổi chế độ.
pub fn lenovo_laptop() -> bool { supported(&msi::machine(&smbios())) }
fn supported(m: &msi::Machine) -> bool {
    m.maker.to_ascii_lowercase().starts_with("lenovo") && m.name.to_ascii_lowercase().contains("ideapad gaming 3") && msi::is_portable(m)
}
/// Laptop của một hãng mà app có đường điều khiển riêng.
pub fn known_laptop() -> bool { needs_no_pawnio() || thinkpad() }
/// Laptop đọc và chỉnh quạt qua Windows, không cần PawnIO. ThinkPad thì cần.
pub fn needs_no_pawnio() -> bool { msi::msi_laptop() || lenovo_laptop() }

/// Ba lệnh app cần từ máy.
trait Modes {
    fn mode(&self) -> Result<u8, String>;
    fn set_mode(&self, v: u8) -> Result<(), String>;
    fn temperature(&self) -> Option<f32>;
    fn on_battery(&self) -> bool;
    fn pause(&self);
}
pub struct Lenovo { zone: Zone, name: String }
impl Lenovo {
    fn open() -> Result<Lenovo, Refused> {
        let m = msi::machine(&smbios());
        let no = |forever, why: String| Refused { forever, why };
        if !supported(&m) { return Err(no(true, "không phải IdeaPad Gaming 3".into())) }
        let wmi = |e: u32| no(false, format!("{} (0x{e:08X})", explain(e)));
        let zone = Zone::open().map_err(wmi)?;
        if zone.ask(Ask::Supported).map_err(wmi)? == 0 { return Err(no(true, "máy báo không hỗ trợ đổi chế độ quạt".into())) }
        Ok(Lenovo { zone, name: format!("{} BIOS {}", m.name, m.bios) })
    }
    fn rpm(&self) -> f32 {
        (0..2).filter_map(|i| self.zone.ask(Ask::Speed(i)).ok()).filter(|v| *v <= 10_000).map(|v| v as f32).fold(f32::NAN, f32::max)
    }
}
impl Modes for Lenovo {
    fn mode(&self) -> Result<u8, String> { self.zone.ask(Ask::Mode).map(|v| v.min(255) as u8).map_err(|e| explain(e).into()) }
    fn set_mode(&self, v: u8) -> Result<(), String> {
        // Chốt chặn cuối: chỉ ba chế độ của phím Fn+Q.
        if !(QUIET..=PERFORMANCE).contains(&v) { return Err(format!("không được đặt chế độ {v}")) }
        self.zone.set_mode(v).map_err(|e| explain(e).into())
    }
    fn temperature(&self) -> Option<f32> { self.zone.ask(Ask::Temp(3)).ok().filter(|t| (1..=110).contains(t)).map(|t| t as f32) }
    fn on_battery(&self) -> bool {
        #[link(name = "kernel32")]
        extern "system" { fn GetSystemPowerStatus(s: *mut [u32; 3]) -> i32; }
        let mut s = [0u32; 3];
        // Byte đầu: 0 là đang chạy pin.
        unsafe { GetSystemPowerStatus(&mut s) != 0 && s[0] & 0xFF == 0 }
    }
    fn pause(&self) { std::thread::sleep(std::time::Duration::from_millis(500)) }
}

struct Keys<'a>(&'a dyn Modes);
impl Panel for Keys<'_> {
    fn temp(&self) -> Option<f32> { self.0.temperature() }
    fn now(&self) -> Result<Setting, String> { Ok(Setting { mode: self.0.mode()?, boost: false }) }
    fn put(&self, now: Setting, want: Setting) -> Result<(), String> {
        // Vài máy cùng họ bị lỗi khi nhảy thẳng từ tiết kiệm sang hiệu năng: đi qua cân bằng.
        if (now.mode, want.mode) == (QUIET, PERFORMANCE) { self.0.set_mode(BALANCED)?; self.0.pause() }
        self.0.set_mode(want.mode)
    }
    fn want(&self, mode: &str, hot: bool) -> Setting {
        let mode = match mode { "em" if !hot => QUIET, "toida" if !self.0.on_battery() => PERFORMANCE, _ => BALANCED };
        Setting { mode, boost: false }
    }
    fn known(&self, s: Setting) -> bool { (QUIET..=PERFORMANCE).contains(&s.mode) && !s.boost }
    // Chế độ tiết kiệm là của hãng, ai cũng bật được bằng Fn+Q: thiếu số đo thì không coi là nóng.
    fn needs_temp(&self) -> bool { false }
}

/// Laptop đã nhận dạng xong. Chỉ dùng trên luồng đã mở nó.
pub enum Laptop { Msi(msi::Laptop), Lenovo(Lenovo), Think(ThinkPad) }
impl Laptop {
    pub fn open() -> Result<Laptop, Refused> {
        if thinkpad() { ThinkPad::open().map(Laptop::Think) } else if lenovo_laptop() { Lenovo::open().map(Laptop::Lenovo) } else { msi::Laptop::open().map(Laptop::Msi) }
    }
    pub fn name(&self) -> String { match self { Laptop::Msi(l) => format!("MSI, firmware {}", l.firmware), Laptop::Lenovo(l) => l.name.clone(), Laptop::Think(l) => l.name() } }
    pub fn rpm(&self) -> f32 { match self { Laptop::Msi(l) => l.rpm(), Laptop::Lenovo(l) => l.rpm(), Laptop::Think(l) => l.rpm() } }
    /// Quạt VGA chỉnh riêng được (ThinkPad): chế độ và vòng/phút của nó.
    pub fn second(&self) -> Option<(&'static str, f32)> { match self { Laptop::Think(l) => Some((l.second_mode(), l.second_rpm())), _ => None } }
    /// Chế độ để đưa cho `LaptopFan`, từ nội dung các file của hai quạt.
    pub fn choose(&self, modes: [&str; 2], curves: [&str; 2]) -> String { match self { Laptop::Think(l) => l.choose(modes, curves).into(), _ => modes[0].into() } }
}
impl Laptop {
    /// Làm một việc với đúng loại máy.
    fn on<R>(&self, f: impl FnOnce(&dyn Panel) -> R) -> R { match self { Laptop::Msi(l) => f(l), Laptop::Lenovo(l) => f(&Keys(l)), Laptop::Think(l) => f(l) } }
}
impl Panel for Laptop {
    fn temp(&self) -> Option<f32> { self.on(|p| p.temp()) }
    fn now(&self) -> Result<Setting, String> { self.on(|p| p.now()) }
    fn put(&self, a: Setting, b: Setting) -> Result<(), String> { self.on(|p| p.put(a, b)) }
    fn want(&self, m: &str, hot: bool) -> Setting { self.on(|p| p.want(m, hot)) }
    fn known(&self, s: Setting) -> bool { self.on(|p| p.known(s)) }
    fn needs_temp(&self) -> bool { self.on(|p| p.needs_temp()) }
    fn modes(&self) -> &'static [&'static str] { self.on(|p| p.modes()) }
    fn guards_heat(&self) -> bool { self.on(|p| p.guards_heat()) }
    fn home(&self, s: Setting) -> Setting { self.on(|p| p.home(s)) }
    fn tick(&self, mode: &'static str, dt: f32, temp: Option<f32>) { self.on(|p| p.tick(mode, dt, temp)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msi::{LaptopFan, Memory};
    use std::cell::{Cell, RefCell};
    use std::time::{Duration, SystemTime};

    struct Fake { mode: Cell<u8>, temp: Cell<Option<f32>>, battery: Cell<bool>, deaf: Cell<bool>, writes: RefCell<Vec<u8>> }
    fn fake(mode: u8) -> Fake { Fake { mode: Cell::new(mode), temp: Cell::new(Some(60.0)), battery: Cell::new(false), deaf: Cell::new(false), writes: RefCell::default() } }
    impl Modes for Fake {
        fn mode(&self) -> Result<u8, String> { Ok(self.mode.get()) }
        fn set_mode(&self, v: u8) -> Result<(), String> { self.writes.borrow_mut().push(v); if !self.deaf.get() { self.mode.set(v) } Ok(()) }
        fn temperature(&self) -> Option<f32> { self.temp.get() }
        fn on_battery(&self) -> bool { self.battery.get() }
        fn pause(&self) {}
    }
    #[derive(Default)]
    struct Mem(Cell<Option<Setting>>);
    impl Memory for Mem {
        fn load(&self) -> Option<Setting> { self.0.get() }
        fn save(&self, s: Option<Setting>) -> bool { self.0.set(s); true }
    }
    fn at(n: u64) -> Option<SystemTime> { Some(SystemTime::UNIX_EPOCH + Duration::from_secs(n)) }

    #[test]
    fn modes_and_back() {
        for original in 1..=3 {
            let (m, mem) = (fake(original), Mem::default());
            let mut f = LaptopFan::new(&mem);
            assert_eq!(f.step(2.0, Some(&Keys(&m)), "may", at(1), &mem).state, "may");
            assert!(m.writes.borrow().is_empty());
            f.step(2.0, Some(&Keys(&m)), "em", at(2), &mem);
            assert_eq!(m.mode.get(), 1);
            m.writes.borrow_mut().clear();
            f.step(2.0, Some(&Keys(&m)), "toida", at(3), &mem);
            assert_eq!(*m.writes.borrow(), [2, 3], "đi qua cân bằng");
            assert!(f.stop(Some(&Keys(&m)), &mem, || {}));
            assert_eq!((m.mode.get(), mem.load()), (original, None));
        }
    }
    #[test]
    fn battery_heat_and_missing_sensor() {
        let (m, mem) = (fake(2), Mem::default());
        let mut f = LaptopFan::new(&mem);
        m.battery.set(true);
        f.step(2.0, Some(&Keys(&m)), "toida", at(1), &mem);
        assert_eq!(m.mode.get(), 2, "chạy pin thì không lên hiệu năng");
        m.battery.set(false);
        f.step(2.0, Some(&Keys(&m)), "toida", at(1), &mem);
        assert_eq!(m.mode.get(), 3);
        m.temp.set(None);
        for _ in 0..20 { assert_eq!(f.step(2.0, Some(&Keys(&m)), "em", at(2), &mem).state, "on") }
        assert_eq!(m.mode.get(), 1, "không có số đo thì vẫn êm");
        m.temp.set(Some(95.0));
        for _ in 0..3 { f.step(2.0, Some(&Keys(&m)), "em", at(2), &mem); }
        assert_eq!(m.mode.get(), 2);
    }
    #[test]
    fn unknown_modes_and_deaf_machines_are_left_alone() {
        for odd in [0, 4, 224, 255] {
            let (m, mem) = (fake(odd), Mem::default());
            let mut f = LaptopFan::new(&mem);
            for _ in 0..5 { f.step(2.0, Some(&Keys(&m)), "em", at(1), &mem); }
            assert!(m.writes.borrow().is_empty() && mem.load().is_none(), "{odd}");
        }
        let (m, mem) = (fake(2), Mem::default());
        m.deaf.set(true);
        let mut f = LaptopFan::new(&mem);
        for _ in 0..6 { f.step(2.0, Some(&Keys(&m)), "em", at(1), &mem); }
        assert_eq!(f.step(2.0, Some(&Keys(&m)), "em", at(1), &mem).state, "bad");
        // File nhớ hỏng: về cân bằng.
        let (m, mem) = (fake(3), Mem(Cell::new(Some(Setting::parse("hỏng")))));
        assert!(LaptopFan::new(&mem).stop(Some(&Keys(&m)), &mem, || {}) && m.mode.get() == 2);
        assert_eq!(Setting::parse(&Setting { mode: 3, boost: false }.text()), Setting { mode: 3, boost: false });
    }
    #[test]
    fn only_ideapad_gaming_3() {
        let m = |maker: &str, name: &str, chassis| msi::Machine { maker: maker.into(), name: name.into(), bios: String::new(), chassis };
        assert!(supported(&m("LENOVO", "IdeaPad Gaming 3 15ACH6", 10)));
        for bad in [m("LENOVO", "Legion 5 15ACH6", 10), m("LENOVO", "ThinkPad T14", 10), m("LENOVO", "IdeaPad Gaming 3", 3), m("ASUS", "IdeaPad Gaming 3", 10)] { assert!(!supported(&bad)) }
    }
}
