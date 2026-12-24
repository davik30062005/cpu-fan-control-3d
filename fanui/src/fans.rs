//! Hai quạt app chỉnh được, CPU và VGA: mọi chỗ khác nhau giữa chúng nằm ở đây, phần còn lại dùng chung.
use crate::scene::{GPU_VIEW_MODES, LAPTOP_VIEW_MODES, MODES, THINKPAD_VGA_MODES, THINKPAD_VIEW_MODES};
use crate::icons::Icon;
use crate::status::{Gpu, Laptop, Status};
use fancore::{Config, Curve, Point};

pub const CPU: usize = 0;
pub const VGA: usize = 1;
/// Quạt laptop MSI: thay chỗ thẻ CPU khi app chạy trên laptop.
pub const LAPTOP: usize = 2;
/// Quạt ThinkPad: cùng chỗ và cùng file với `LAPTOP`, nhưng có đường quạt.
pub const THINKPAD: usize = 3;
/// Quạt VGA của ThinkPad: thay chỗ thẻ VGA.
pub const THINKPAD_VGA: usize = 4;

/// Phần không đổi của một quạt.
pub struct Kind {
    pub name: &'static str,
    /// Tên chế độ trong file, tên hiện ra, biểu tượng.
    pub modes: [(&'static str, &'static str, Icon); 6],
    /// Chế độ dùng khi file trống hoặc ghi tên lạ, giống như fand.
    fallback: usize,
    mode_file: &'static str,
    curve_file: &'static str,
    /// Khoảng nhiệt độ được đặt điểm, và điểm cuối cố định của đường tùy chỉnh.
    pub temps: (f32, f32),
    pub last: Point,
    floor: f32,
}
pub const KINDS: [Kind; 5] = [
    Kind { name: "CPU", modes: MODES, fallback: 2, mode_file: "mode", curve_file: "curve", temps: fancore::CUSTOM_TEMPS, last: (88.0, 100.0), floor: fancore::MIN_DUTY },
    Kind { name: "VGA", modes: GPU_VIEW_MODES, fallback: 0, mode_file: "gmode", curve_file: "gcurve", temps: fancore::GPU_TEMPS, last: fancore::GPU_LAST, floor: fancore::GPU_FLOOR },
    // Chỉ có chế độ sẵn của máy, không có đường quạt.
    Kind { name: "laptop", modes: LAPTOP_VIEW_MODES, fallback: 0, mode_file: "lmode", curve_file: "lcurve", temps: fancore::CUSTOM_TEMPS, last: (88.0, 100.0), floor: fancore::MIN_DUTY },
    Kind { name: "CPU", modes: THINKPAD_VIEW_MODES, fallback: 0, mode_file: "lmode", curve_file: "lcurve", temps: fancore::CUSTOM_TEMPS, last: (88.0, 100.0), floor: fancore::LAPTOP_FLOOR },
    Kind { name: "VGA", modes: THINKPAD_VGA_MODES, fallback: 0, mode_file: "l2mode", curve_file: "l2curve", temps: fancore::CUSTOM_TEMPS, last: (88.0, 100.0), floor: fancore::LAPTOP_FLOOR },
];

impl Kind {
    /// Số thứ tự của chế độ có tên này.
    pub fn mode_index(&self, name: &str) -> usize {
        self.modes.iter().position(|m| !m.0.is_empty() && m.0 == name.trim()).unwrap_or(self.fallback)
    }
    /// Chế độ fand đang dùng theo nhật ký; None nếu nhật ký không nói.
    pub fn reported_mode(&self, s: &Status) -> Option<usize> {
        let name = match self.mode_file { "mode" => &s.profile, "gmode" => &s.gpu_mode, "l2mode" => &s.lap2_mode, _ => &s.lap_mode };
        self.modes.iter().position(|m| !name.is_empty() && m.0 == name)
    }
    /// Mức thấp nhất fand báo; None nếu nó không báo.
    pub fn reported_floor(&self, s: &Status) -> Option<f32> {
        if self.mode_file == "mode" { return Some(s.floor) }
        if self.mode_file != "gmode" { return None }
        (s.gpu_floor > 0.0).then(|| s.gpu_floor.max(self.floor))
    }
    fn default_curve(&self, floor: f32) -> Curve {
        if self.mode_file != "gmode" { fancore::custom_default(floor) } else { above(fancore::GPU_CUSTOM_DEFAULT, floor) }
    }
    fn saved(&self, log: &str, floor: f32) -> Curve {
        std::fs::read_to_string(format!("{log}.{}", self.curve_file)).ok().and_then(|s| fancore::parse_curve_in(&s, self.temps)).unwrap_or(self.default_curve(floor))
    }
}

/// Đường quạt thật sự được dùng: điểm nào thấp hơn mức thấp nhất thì nâng lên.
fn above(c: Curve, floor: f32) -> Curve { c.map(|(t, d)| (t, d.max(floor))) }

/// Phần thay đổi được của một quạt.
#[derive(Clone, Debug, PartialEq)]
pub struct FanSet {
    pub mode: usize,
    /// Đường quạt của chế độ Tùy chỉnh.
    pub curve: Curve,
    /// Mức thấp nhất của quạt, theo lần cuối fand báo.
    pub floor: f32,
    /// Số giây còn chờ fand nhận chế độ mới, trong lúc đó chưa tin vào nhật ký.
    pub wait: u32,
}

impl FanSet {
    pub fn new(which: usize, mode: usize) -> Self {
        let k = &KINDS[which];
        Self { mode, curve: k.default_curve(k.floor), floor: k.floor, wait: 0 }
    }
    /// Lúc mở app: chế độ đã chọn, đường quạt đã lưu, và những gì fand đang báo.
    pub fn load(which: usize, log: &str, status: Option<&Status>) -> Self {
        let k = &KINDS[which];
        let mode = k.mode_index(&std::fs::read_to_string(format!("{log}.{}", k.mode_file)).unwrap_or_default());
        let floor = status.and_then(|s| k.reported_floor(s)).unwrap_or(k.floor);
        Self { mode, curve: above(k.saved(log, floor), floor), floor, wait: 0 }
    }
    /// Số liệu mới mỗi giây. `dragging`: đang kéo một điểm của quạt này thì không đổi đường dưới tay người dùng.
    pub fn follow(&mut self, which: usize, log: &str, status: Option<&Status>, dragging: bool) {
        let k = &KINDS[which];
        if let Some(i) = status.and_then(|s| k.reported_mode(s)) { if self.wait == 0 { self.mode = i } }
        if let Some(floor) = status.and_then(|s| k.reported_floor(s)).filter(|f| *f != self.floor && !dragging) {
            self.floor = floor;
            self.curve = above(k.saved(log, floor), floor);
        }
        self.wait = self.wait.saturating_sub(1);
    }
    pub fn custom(&self, which: usize) -> bool { KINDS[which].modes[self.mode].0 == "tuychinh" }
    /// Ghi chế độ mới cho fand. false nếu không ghi được.
    pub fn choose(&mut self, which: usize, log: &str, i: usize) -> bool {
        let k = &KINDS[which];
        let ok = std::fs::write(format!("{log}.{}", k.mode_file), k.modes[i].0).is_ok();
        // Chờ fand nhận chế độ mới rồi mới tin vào nhật ký.
        if ok { self.mode = i; self.wait = 4 }
        ok
    }
    /// Lưu đường quạt; fand tự nhận trong vòng một giây.
    pub fn save(&self, which: usize, log: &str) -> bool {
        let k = &KINDS[which];
        // Điểm chỉ bị nâng lên để hiện, người dùng không đụng tới, thì giữ số cũ: mức thấp nhất có thể hạ xuống lại sau.
        let old = k.saved(log, self.floor);
        let (shown, mut c) = (above(old, self.floor), self.curve);
        for i in 0..c.len() { if c[i] == shown[i] { c[i] = old[i] } }
        std::fs::write(format!("{log}.{}", k.curve_file), fancore::curve_text(&c)).is_ok()
    }
    pub fn reset(&mut self, which: usize) { self.curve = KINDS[which].default_curve(self.floor) }
    pub fn move_point(&mut self, which: usize, i: usize, to: Point) {
        fancore::move_point_in(&mut self.curve, i, to, self.floor, KINDS[which].temps)
    }
    /// Đường quạt của chế độ đang chọn; None là để driver của card tự chỉnh.
    pub fn config(&self, which: usize) -> Option<Config> {
        let name = KINDS[which].modes[self.mode].0;
        match (which, self.custom(which)) {
            (LAPTOP, _) => None,
            (THINKPAD | THINKPAD_VGA, true) => Some(Config::laptop_custom(&self.curve)),
            (THINKPAD | THINKPAD_VGA, false) => Config::laptop(name),
            (CPU, true) => Some(Config::custom(&self.curve, self.floor)),
            (CPU, false) => Some(Config::fitted(name, self.floor).1),
            (_, true) => Some(Config::gpu_custom(&self.curve, self.floor)),
            (_, false) => Config::gpu(name, self.floor).map(|c| c.1),
        }
    }
}

/// App có chỉnh được quạt VGA lúc này không: fand đang chạy và card cho chỉnh.
pub fn vga_ready(status: Option<&Status>) -> bool {
    status.is_some_and(|s| matches!(s.gpu, Gpu::Card | Gpu::On | Gpu::Bad))
}

/// App có chỉnh được quạt laptop lúc này không.
pub fn laptop_ready(status: Option<&Status>) -> bool { status.is_some_and(|s| s.lap != Laptop::None) }

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_log(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("fanui-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("quat.log").to_string_lossy().into_owned()
    }

    #[test]
    fn cpu_and_vga_files_never_mix() {
        let log = temp_log("mix");
        let read = |ext: &str| std::fs::read_to_string(format!("{log}.{ext}")).unwrap_or_default();
        let mut cpu = FanSet::new(CPU, 2);
        let mut vga = FanSet::new(VGA, 0);
        assert!(vga.choose(VGA, &log, 5) && vga.custom(VGA) && vga.wait == 4);
        assert_eq!((read("gmode").as_str(), read("mode").as_str()), ("tuychinh", ""));
        vga.move_point(VGA, 4, (99.0, 95.0));
        assert_eq!(vga.curve[4], (83.0, 95.0), "điểm VGA không được quá 83 °C");
        assert!(vga.save(VGA, &log));
        assert!(read("curve").is_empty());
        assert_eq!(fancore::parse_curve_in(&read("gcurve"), fancore::GPU_TEMPS), Some(vga.curve));
        cpu.move_point(CPU, 0, (50.0, 61.0));
        assert!(cpu.save(CPU, &log) && cpu.choose(CPU, &log, 1));
        assert_eq!(FanSet::load(CPU, &log, None), FanSet { wait: 0, ..cpu.clone() });
        assert_eq!(FanSet::load(VGA, &log, None), FanSet { wait: 0, ..vga.clone() });
        vga.reset(VGA);
        assert_eq!(vga.curve, fancore::GPU_CUSTOM_DEFAULT);
        assert!(vga.save(VGA, &log));
        assert_eq!(FanSet::load(CPU, &log, None).curve, cpu.curve);
        let _ = std::fs::remove_dir_all(std::path::Path::new(&log).parent().unwrap());
    }

    #[test]
    fn missing_or_strange_mode_file_means_card() {
        let log = temp_log("none");
        assert_eq!(FanSet::load(VGA, &log, None).mode, 0);
        for bad in ["", "tudong", "linh tinh"] { assert_eq!(KINDS[VGA].mode_index(bad), 0) }
        assert_eq!(KINDS[CPU].mode_index(""), 2);
        let _ = std::fs::remove_dir_all(std::path::Path::new(&log).parent().unwrap());
    }

    #[test]
    fn names_agree_with_fancore() {
        assert_eq!(KINDS[LAPTOP].modes[..3].iter().map(|m| m.0).collect::<Vec<_>>(), fancore::msi::LAPTOP_MODES);
        assert!(KINDS[LAPTOP].modes[3..].iter().all(|m| m.0.is_empty()) && KINDS[LAPTOP].mode_index("") == 0 && KINDS[LAPTOP].mode_index("chuan") == 0);
        assert_eq!(KINDS[THINKPAD].modes.map(|m| m.0), fancore::thinkpad::THINKPAD_MODES);
        assert_eq!(KINDS[THINKPAD_VGA].modes.map(|m| m.0), fancore::thinkpad::THINKPAD_MODES);
        for (i, m) in KINDS[THINKPAD].modes.iter().enumerate() {
            let f = FanSet::new(THINKPAD, i);
            assert_eq!(f.config(THINKPAD).is_none(), m.0 == "may");
            if let Some(c) = f.config(THINKPAD) { assert!(c.validate().is_ok() && c.duty_at(88.0) == 100.0 && c.duty_at(20.0) >= 30.0) }
        }
        assert_eq!(KINDS[VGA].modes.map(|m| m.0), fancore::GPU_MODES);
        for (i, m) in KINDS[VGA].modes.iter().enumerate() {
            let f = FanSet::new(VGA, i);
            assert_eq!(f.config(VGA).is_none(), m.0 == "card");
            if let Some(c) = f.config(VGA) { assert!(c.validate().is_ok() && c.duty_at(85.0) == 100.0 && c.duty_at(20.0) >= 40.0) }
        }
    }
}
