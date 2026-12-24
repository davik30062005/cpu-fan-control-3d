//! Lõi điều khiển quạt: chỉ tính toán, không truy cập phần cứng.

pub mod cpu;
pub mod gpu;
pub mod gpufan;
pub mod hw;
pub mod lenovo;
pub mod msi;
mod msiwmi;
pub mod pilot;
pub mod smbus;
pub mod superio;
pub mod thinkpad;

/// Một điểm của đường quạt: nhiệt độ (°C), mức quạt (%).
pub type Point = (f32, f32);
/// Đường quạt người dùng tự chỉnh. Điểm cuối (88 °C, 100%) được thêm sẵn, không sửa được.
pub type Curve = [Point; 5];
pub const CUSTOM_DEFAULT: Curve = [(60.0, 60.0), (70.0, 64.0), (76.0, 70.0), (81.0, 78.0), (85.0, 88.0)];
/// Khoảng nhiệt độ được đặt điểm, và hai điểm liền nhau cách nhau ít nhất bấy nhiêu độ.
pub const CUSTOM_TEMPS: (f32, f32) = (40.0, 86.0);
pub const CUSTOM_GAP: f32 = 2.0;
/// Quạt không báo tốc độ (như quạt Delta 3 dây) không bao giờ chạy dưới mức này (%): nếu nó đứng thì app không biết.
pub const MIN_DUTY: f32 = 60.0;
/// Quạt có báo tốc độ được chạy chậm tới mức này (%): nó mà đứng thì app thấy ngay và cho chạy 100%.
pub const LOW_DUTY: f32 = 30.0;

/// Mức thấp nhất của quạt ThinkPad (%), ứng với mức 1 trên 7; quạt laptop không bao giờ bị tắt.
pub const LAPTOP_FLOOR: f32 = LOW_DUTY;

/// Quạt VGA không bao giờ bị đặt dưới mức này (%), kể cả khi driver cho thấp hơn.
pub const GPU_FLOOR: f32 = 40.0;
/// Điểm cuối cố định của đường tùy chỉnh VGA.
pub const GPU_LAST: Point = (85.0, 100.0);
/// Khoảng nhiệt độ được đặt điểm cho VGA.
pub const GPU_TEMPS: (f32, f32) = (40.0, 83.0);
pub const GPU_CUSTOM_DEFAULT: Curve = [(45.0, 45.0), (55.0, 52.0), (65.0, 62.0), (74.0, 76.0), (80.0, 90.0)];
/// Chế độ quạt VGA; "card" là để driver tự chỉnh, app không ghi gì vào card.
pub const GPU_MODES: [&str; 6] = ["card", "em", "chuan", "mat", "toida", "tuychinh"];

/// Đọc đường quạt từ nội dung file `.curve`: "60:60 70:64 ..." và dấu xuống dòng ở cuối.
/// Thiếu, thừa hoặc ra ngoài giới hạn an toàn thì không nhận.
pub fn parse_curve(text: &str) -> Option<Curve> {
    parse_curve_in(text, CUSTOM_TEMPS)
}
/// Như trên, với khoảng nhiệt độ được đặt điểm cho trước.
pub fn parse_curve_in(text: &str, temps: (f32, f32)) -> Option<Curve> {
    let line = text.strip_suffix('\n')?;
    let mut c = Curve::default();
    let mut n = 0;
    for part in line.split_whitespace() {
        let (t, d) = part.split_once(':')?;
        *c.get_mut(n)? = (t.parse().ok()?, d.parse().ok()?);
        n += 1;
    }
    let inside = |&(t, d): &Point| (temps.0..=temps.1).contains(&t) && (LOW_DUTY..=100.0).contains(&d);
    let rising = c.windows(2).all(|w| w[1].0 - w[0].0 >= CUSTOM_GAP && w[1].1 >= w[0].1);
    (n == c.len() && c.iter().all(inside) && rising).then_some(c)
}
pub fn curve_text(c: &Curve) -> String {
    c.map(|(t, d)| format!("{t:.0}:{d:.0}")).join(" ") + "\n"
}
/// Kéo điểm `i` tới chỗ mới. Nhiệt độ dừng lại sát điểm bên cạnh; mức quạt thì đẩy các điểm khác theo,
/// để đường quạt không bao giờ đi xuống khi nóng lên.
pub fn move_point(c: &mut Curve, i: usize, to: Point, floor: f32) {
    move_point_in(c, i, to, floor, CUSTOM_TEMPS)
}
pub fn move_point_in(c: &mut Curve, i: usize, to: Point, floor: f32, temps: (f32, f32)) {
    let gap = |n: usize| n as f32 * CUSTOM_GAP;
    let low = if i == 0 { temps.0 } else { c[i - 1].0 + CUSTOM_GAP }.max(temps.0 + gap(i));
    let high = if i + 1 == c.len() { temps.1 } else { c[i + 1].0 - CUSTOM_GAP }.min(temps.1 - gap(c.len() - 1 - i));
    if !to.0.is_finite() || !to.1.is_finite() || low > high { return }
    let d = to.1.round().clamp(floor, 100.0);
    c[i] = (to.0.round().clamp(low, high), d);
    for p in &mut c[..i] { p.1 = p.1.min(d) }
    for p in &mut c[i + 1..] { p.1 = p.1.max(d) }
}

/// Đưa mức quạt của các chế độ có sẵn (viết cho quạt chạy từ 60%) về khoảng từ `floor` tới 100%.
fn stretch(d: f32, floor: f32) -> f32 { floor + (d - MIN_DUTY) * (100.0 - floor) / (100.0 - MIN_DUTY) }
/// Đường tùy chỉnh khi người dùng chưa sửa gì, cho quạt có mức thấp nhất là `floor`.
pub fn custom_default(floor: f32) -> Curve { CUSTOM_DEFAULT.map(|(t, d)| (t, stretch(d, floor).round())) }

/// Cấu hình cho một quạt.
#[derive(Clone, Debug)]
pub struct Config {
    /// Các điểm (nhiệt độ °C, mức quạt %), nhiệt độ tăng dần, mức quạt không giảm.
    pub curve: Vec<Point>,
    /// Chế độ tự động: đường quạt mạnh hơn, được trộn dần vào khi CPU hoặc VGA nóng lâu. Rỗng là không dùng.
    pub strong: Vec<Point>,
    /// Không bao giờ xuống dưới mức này.
    pub min_duty: f32,
    /// Từ nhiệt độ này trở lên, kéo dài `critical_secs`, thì chạy 100%.
    pub critical_temp: f32,
    pub critical_secs: f32,
    /// Chỉ thôi chạy 100% khi nhiệt độ đã làm mượt xuống dưới mức này.
    pub release_temp: f32,
    /// Hằng số thời gian làm mượt khi nóng lên / nguội đi (giây).
    pub tau_up: f32,
    pub tau_down: f32,
    /// Bỏ qua thay đổi nhỏ hơn mức này để quạt không đổi tiếng liên tục.
    pub deadband: f32,
    /// Mất cảm biến lâu hơn thời gian này thì chạy 100%.
    pub sensor_timeout: f32,
}

impl Config {
    /// 7800X3D + tản mỏng AXP90-47 + quạt Delta AFB0912HD.
    pub fn cpu_7800x3d() -> Self {
        Self {
            curve: vec![(65.0, 60.0), (75.0, 68.0), (82.0, 78.0), (86.0, 90.0), (88.0, 100.0)],
            strong: vec![],
            min_duty: MIN_DUTY,
            critical_temp: 88.0,
            critical_secs: 3.0,
            release_temp: 82.0,
            tau_up: 8.0,
            tau_down: 20.0,
            deadband: 3.0,
            sensor_timeout: 3.0,
        }
    }

    /// Chế độ quạt theo tên; tên lạ thì dùng chế độ chuẩn. Mọi chế độ đều giữ mức tối thiểu 60%
    /// và đều lên 100% khi quá nóng.
    pub fn profile(name: &str) -> (&'static str, Self) {
        let base = Self::cpu_7800x3d();
        match name.trim() {
            "em" => ("em", Self { curve: vec![(70.0, 60.0), (78.0, 66.0), (84.0, 78.0), (87.0, 90.0), (88.0, 100.0)], ..base }),
            "mat" => ("mat", Self { curve: vec![(55.0, 65.0), (65.0, 72.0), (75.0, 84.0), (82.0, 95.0), (86.0, 100.0)], ..base }),
            "tudong" => ("tudong", Self { strong: Self::profile("mat").1.curve, ..Self::profile("em").1 }),
            "tuychinh" => ("tuychinh", Self::custom(&CUSTOM_DEFAULT, MIN_DUTY)),
            "toida" => ("toida", Self { curve: vec![(0.0, 100.0)], ..base }),
            _ => ("chuan", base),
        }
    }

    /// Chế độ có sẵn cho quạt có mức thấp nhất là `floor`.
    pub fn fitted(name: &str, floor: f32) -> (&'static str, Self) {
        let (name, mut c) = Self::profile(name);
        for p in c.curve.iter_mut().chain(&mut c.strong) { p.1 = stretch(p.1, floor) }
        (name, Self { min_duty: floor, ..c })
    }
    /// Chế độ tùy chỉnh. Mức tối thiểu và chạy 100% khi quá nóng vẫn giữ như mọi chế độ khác.
    pub fn custom(c: &Curve, floor: f32) -> Self {
        Self { curve: c.iter().copied().chain([(88.0, 100.0)]).collect(), min_duty: floor, ..Self::cpu_7800x3d() }
    }

    /// Chế độ quạt VGA, cho card có mức thấp nhất là `floor`. `None` là để card tự chỉnh
    /// ("card", tên lạ hoặc rỗng).
    pub fn gpu(name: &str, floor: f32) -> Option<(&'static str, Self)> {
        let (name, curve): (_, &[Point]) = match name.trim() {
            "em" => ("em", &[(60.0, 40.0), (70.0, 50.0), (78.0, 65.0), (83.0, 85.0), (85.0, 100.0)]),
            "chuan" => ("chuan", &[(50.0, 45.0), (60.0, 55.0), (70.0, 68.0), (78.0, 85.0), (85.0, 100.0)]),
            "mat" => ("mat", &[(45.0, 55.0), (55.0, 65.0), (65.0, 80.0), (75.0, 95.0), (80.0, 100.0)]),
            "toida" => ("toida", &[(0.0, 100.0)]),
            "tuychinh" => return Some(("tuychinh", Self::gpu_custom(&GPU_CUSTOM_DEFAULT, floor))),
            _ => return None,
        };
        Some((name, Self::gpu_with(curve.to_vec(), floor)))
    }
    /// Đường tùy chỉnh của VGA; điểm (85 °C, 100%) được thêm sẵn.
    pub fn gpu_custom(c: &Curve, floor: f32) -> Self {
        Self::gpu_with(c.iter().copied().chain([GPU_LAST]).collect(), floor)
    }
    fn gpu_with(mut curve: Vec<Point>, floor: f32) -> Self {
        for p in &mut curve { p.1 = p.1.max(floor).min(100.0) }
        Self {
            curve,
            strong: vec![],
            min_duty: floor,
            critical_temp: 85.0,
            critical_secs: 3.0,
            release_temp: 78.0,
            tau_up: 6.0,
            tau_down: 20.0,
            deadband: 3.0,
            sensor_timeout: 3.0,
        }
    }

    /// Chế độ quạt ThinkPad. `None` là để máy tự chỉnh ("may", tên lạ hoặc rỗng).
    pub fn laptop(name: &str) -> Option<Self> {
        let curve: &[Point] = match name.trim() {
            "em" => &[(55.0, 30.0), (65.0, 42.0), (75.0, 60.0), (82.0, 80.0), (88.0, 100.0)],
            "chuan" => &[(45.0, 30.0), (55.0, 45.0), (65.0, 60.0), (75.0, 80.0), (85.0, 100.0)],
            "mat" => &[(40.0, 42.0), (50.0, 60.0), (60.0, 77.0), (70.0, 90.0), (80.0, 100.0)],
            "toida" => &[(0.0, 100.0)],
            "tuychinh" => return Some(Self::laptop_custom(&custom_default(LAPTOP_FLOOR))),
            _ => return None,
        };
        Some(Self { curve: curve.to_vec(), min_duty: LAPTOP_FLOOR, ..Self::cpu_7800x3d() })
    }
    /// Đường tùy chỉnh của ThinkPad; điểm (88 °C, 100%) được thêm sẵn.
    pub fn laptop_custom(c: &Curve) -> Self { Self::custom(c, LAPTOP_FLOOR) }

    pub fn validate(&self) -> Result<(), String> {
        if self.curve.is_empty() {
            return Err("đường cong rỗng".into());
        }
        if self.curve.iter().chain(&self.strong).any(|&(t, d)| !t.is_finite() || !(0.0..=100.0).contains(&d)) {
            return Err("đường cong có giá trị không hợp lệ".into());
        }
        if self.curve.windows(2).chain(self.strong.windows(2)).any(|w| w[1].0 <= w[0].0 || w[1].1 < w[0].1) {
            return Err("nhiệt độ phải tăng dần và mức quạt không được giảm".into());
        }
        if !(0.0..=100.0).contains(&self.min_duty) {
            return Err("mức tối thiểu phải từ 0 đến 100".into());
        }
        let positive = [self.tau_up, self.tau_down];
        let non_negative = [self.critical_secs, self.deadband, self.sensor_timeout];
        if positive.iter().any(|v| !v.is_finite() || *v <= 0.0)
            || non_negative.iter().any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err("thông số thời gian không hợp lệ".into());
        }
        if !self.critical_temp.is_finite() || !(self.release_temp < self.critical_temp) {
            return Err("release_temp phải thấp hơn critical_temp".into());
        }
        Ok(())
    }

    /// Mức quạt (%) của đường cong tại một nhiệt độ.
    pub fn duty_at(&self, temp: f32) -> f32 {
        self.blend_at(temp, 0.0)
    }
    /// Như trên, trộn thêm đường mạnh theo tỉ lệ `boost` (0 đến 1).
    fn blend_at(&self, temp: f32, boost: f32) -> f32 {
        let base = along(&self.curve, temp);
        let duty = if self.strong.is_empty() { base } else { base + (along(&self.strong, temp) - base) * boost };
        duty.clamp(self.min_duty, 100.0)
    }
}

/// Giá trị của đường gấp khúc `c` (không rỗng) tại một nhiệt độ.
fn along(c: &[Point], temp: f32) -> f32 {
    if temp <= c[0].0 {
        c[0].1
    } else if let Some(w) = c.windows(2).find(|w| temp <= w[1].0) {
        let k = (temp - w[0].0) / (w[1].0 - w[0].0);
        w[0].1 + k * (w[1].1 - w[0].1)
    } else {
        c[c.len() - 1].1
    }
}

/// Chế độ tự động cần mạnh tới đâu (0 đến 1): xét thứ nóng hơn trong CPU và VGA.
fn heat(cpu: f32, gpu: Option<f32>) -> f32 {
    let part = |t: f32, from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
    part(cpu, 74.0, 84.0).max(gpu.map_or(0.0, |t| part(t, 65.0, 80.0)))
}
/// Tự động mạnh lên và dịu xuống chậm rãi (giây), để tiếng quạt không lên xuống theo từng việc nhỏ.
const BOOST_UP: f32 = 40.0;
const BOOST_DOWN: f32 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Overheat,
    SensorLost,
}

pub struct Controller {
    cfg: Config,
    smooth: Option<f32>,
    duty: f32,
    hot_for: f32,
    missing_for: f32,
    mode: Mode,
    gpu: Option<f32>,
    boost: f32,
    /// Vừa đổi cấu hình hoặc vừa có số đo: áp dụng mức mới ngay, không chờ vượt `deadband`.
    fresh: bool,
}

impl Controller {
    pub fn new(cfg: Config) -> Result<Self, String> {
        cfg.validate()?;
        // Bắt đầu ở 100% cho đến khi có số đo đầu tiên.
        Ok(Self { cfg, smooth: None, duty: 100.0, hot_for: 0.0, missing_for: 0.0, mode: Mode::SensorLost, gpu: None, boost: 0.0, fresh: true })
    }

    /// Đổi đường cong khi đang chạy, giữ nguyên nhiệt độ đã làm mượt và trạng thái quá nhiệt.
    pub fn set_config(&mut self, cfg: Config) -> Result<(), String> {
        cfg.validate()?;
        self.cfg = cfg;
        self.fresh = true;
        Ok(())
    }

    /// Nhiệt độ VGA mới nhất, chỉ dùng cho chế độ tự động. Không đọc được thì chỉ xét CPU.
    pub fn set_gpu(&mut self, temp: Option<f32>) {
        self.gpu = temp.filter(|t| *t > 5.0 && *t < 125.0);
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Gọi đều đặn. `dt` là số giây từ lần trước; `temp` là `None` nếu không đọc được.
    /// Trả về mức quạt cần đặt (%).
    pub fn step(&mut self, dt: f32, temp: Option<f32>) -> f32 {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        // Khi thiếu quyền, cảm biến trả về 0°C: phải coi là mất tín hiệu, không phải CPU mát.
        let Some(t) = temp.filter(|t| *t > 5.0 && *t < 125.0) else {
            self.missing_for += dt;
            if self.smooth.is_none() || self.missing_for >= self.cfg.sensor_timeout {
                self.mode = Mode::SensorLost;
                self.smooth = None;
                self.duty = 100.0;
            }
            return self.duty;
        };
        self.missing_for = 0.0;

        self.fresh |= self.smooth.is_none();
        let s = match self.smooth {
            None => t,
            Some(s) => {
                let tau = if t > s { self.cfg.tau_up } else { self.cfg.tau_down };
                s + (t - s) * (1.0 - (-dt / tau).exp())
            }
        };
        self.smooth = Some(s);

        let need = heat(s, self.gpu);
        let tau = if need > self.boost { BOOST_UP } else { BOOST_DOWN };
        self.boost = if self.fresh { need } else { self.boost + (need - self.boost) * (1.0 - (-dt / tau).exp()) };

        self.hot_for = if t >= self.cfg.critical_temp { self.hot_for + dt } else { 0.0 };
        let hot = t >= self.cfg.critical_temp && self.hot_for >= self.cfg.critical_secs;
        if hot || (self.mode == Mode::Overheat && s >= self.cfg.release_temp) {
            self.mode = Mode::Overheat;
            self.duty = 100.0;
            return self.duty;
        }
        self.mode = Mode::Normal;

        let target = self.cfg.blend_at(s, self.boost);
        let at_limit = target >= 100.0 || target <= self.cfg.min_duty;
        if self.fresh || at_limit || (target - self.duty).abs() >= self.cfg.deadband {
            self.duty = target;
        }
        self.fresh = false;
        self.duty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctl() -> Controller {
        Controller::new(Config::cpu_7800x3d()).unwrap()
    }
    fn run(c: &mut Controller, secs: usize, t: Option<f32>) -> f32 {
        (0..secs).map(|_| c.step(1.0, t)).last().unwrap()
    }

    #[test]
    fn never_below_minimum() {
        let mut c = ctl();
        for i in 0..2000 {
            let t = 6.0 + (i * 37 % 100) as f32;
            assert!(c.step(1.0, Some(t)) >= 60.0);
        }
        assert_eq!(run(&mut ctl(), 100, Some(30.0)), 60.0);
    }

    #[test]
    fn sustained_heat_goes_full_then_releases() {
        let mut c = ctl();
        run(&mut c, 60, Some(70.0));
        assert!(run(&mut c, 2, Some(89.0)) < 100.0);
        assert_eq!(run(&mut c, 1, Some(89.0)), 100.0);
        assert_eq!(c.mode(), Mode::Overheat);
        run(&mut c, 60, Some(89.0));
        assert_eq!(run(&mut c, 1, Some(80.0)), 100.0, "không được nhả ngay");
        assert!(run(&mut c, 120, Some(70.0)) < 70.0);
        assert_eq!(c.mode(), Mode::Normal);
    }

    #[test]
    fn short_spike_does_not_scream() {
        let mut c = ctl();
        run(&mut c, 120, Some(70.0));
        assert!(run(&mut c, 2, Some(86.0)) < 75.0);
    }

    #[test]
    fn lost_sensor_goes_full() {
        for bad in [None, Some(0.0), Some(f32::NAN), Some(200.0)] {
            assert_eq!(ctl().step(1.0, bad), 100.0, "chưa từng có số đo: {bad:?}");
            let mut c = ctl();
            let before = run(&mut c, 60, Some(70.0));
            assert_eq!(run(&mut c, 2, bad), before, "mất 1-2 mẫu thì giữ nguyên");
            assert_eq!(run(&mut c, 1, bad), 100.0);
            assert_eq!(c.mode(), Mode::SensorLost);
            assert!(c.step(1.0, Some(70.0)) < 100.0, "có lại số đo thì phục hồi");
        }
    }

    #[test]
    fn profiles_are_safe_and_ordered() {
        let duty = |name: &str, t: f32| {
            let mut c = ctl();
            run(&mut c, 60, Some(t));
            c.set_config(Config::profile(name).1).unwrap();
            run(&mut c, 5, Some(t))
        };
        for t in [40.0, 60.0, 72.0, 80.0, 85.0] {
            let d = ["em", "chuan", "mat", "toida"].map(|n| duty(n, t));
            assert!(d[0] >= 60.0 && d[0] <= d[1] && d[1] <= d[2] && d[2] <= d[3], "{t}: {d:?}");
            assert_eq!(d[3], 100.0);
        }
        for n in ["em", "chuan", "mat", "toida", "tudong", "tuychinh"] {
            assert_eq!(duty(n, 89.0), 100.0);
            assert_eq!(Config::profile(n).0, n);
        }
        assert_eq!(Config::profile("linh tinh").0, "chuan");
    }

    #[test]
    fn auto_is_quiet_when_cool_and_stronger_when_hot_for_long() {
        let at = |name: &str, t: f32| Config::profile(name).1.duty_at(t);
        let mut c = Controller::new(Config::profile("tudong").1).unwrap();
        assert_eq!(run(&mut c, 300, Some(70.0)), at("em", 70.0));
        // Nóng một lát: gần như chưa mạnh lên. Nóng lâu: lên nhiều, nhưng không quá chế độ Mát.
        let short = run(&mut c, 8, Some(80.0));
        assert!(short < at("em", 80.0) + 3.0, "{short}");
        let long = run(&mut c, 300, Some(80.0));
        assert!(long > at("em", 80.0) + 8.0 && long <= at("mat", 80.0), "{long}");
        assert!(run(&mut c, 600, Some(70.0)) <= at("em", 70.0) + 3.0);
        // VGA nóng cũng làm quạt mạnh lên; số đo hỏng thì bỏ qua.
        c.set_gpu(Some(80.0));
        assert!(run(&mut c, 400, Some(70.0)) > at("mat", 70.0) - 3.0);
        for bad in [None, Some(f32::NAN), Some(0.0), Some(300.0)] {
            c.set_gpu(bad);
            assert!(run(&mut c, 900, Some(70.0)) <= at("em", 70.0) + 3.0, "{bad:?}");
        }
    }

    #[test]
    fn auto_stays_between_quiet_and_cool() {
        let at = |name: &str, t: f32| Config::profile(name).1.duty_at(t);
        let mut c = Controller::new(Config::profile("tudong").1).unwrap();
        for i in 0..5000u32 {
            let t = 45.0 + (i / 7 * 13 % 42) as f32;
            c.set_gpu(Some(40.0 + (i / 11 % 50) as f32));
            let d = c.step(1.0, Some(t));
            let s = c.smooth.unwrap();
            assert!(c.mode() != Mode::Normal || (at("em", s) - 3.1..=at("mat", s) + 3.1).contains(&d), "{t} {s}: {d}");
            assert!(d >= MIN_DUTY && (0.0..=1.0).contains(&c.boost));
        }
    }

    #[test]
    fn custom_curve_is_followed_and_stays_safe() {
        let curve = [(50.0, 60.0), (60.0, 70.0), (70.0, 80.0), (80.0, 98.0), (86.0, 98.0)];
        let mut c = ctl();
        run(&mut c, 200, Some(60.0));
        c.set_config(Config::custom(&curve, MIN_DUTY)).unwrap();
        for (t, d) in [(40.0, 60.0), (65.0, 75.0), (80.0, 98.0)] {
            run(&mut c, 400, Some(t));
            c.set_config(Config::custom(&curve, MIN_DUTY)).unwrap();
            assert!((c.step(1.0, Some(t)) - d).abs() < 0.2, "{t}");
        }
        let lazy = Config::custom(&[(40.0, 60.0), (50.0, 60.0), (60.0, 60.0), (70.0, 60.0), (86.0, 60.0)], MIN_DUTY);
        c.set_config(lazy).unwrap();
        run(&mut c, 100, Some(75.0));
        assert_eq!(run(&mut c, 3, Some(88.0)), 100.0);
        assert_eq!(c.mode(), Mode::Overheat);
    }

    #[test]
    fn fitted_profiles_keep_their_shape_and_limits() {
        for floor in [30.0, 45.0, 60.0] {
            for n in ["em", "chuan", "mat", "toida", "tudong"] {
                let (name, c) = Config::fitted(n, floor);
                assert!(name == n && c.validate().is_ok() && c.min_duty == floor);
                assert_eq!((c.duty_at(88.0), c.critical_temp), (100.0, 88.0));
                for t in 30..100 { assert!((floor..=100.0).contains(&c.duty_at(t as f32))) }
            }
            assert!(Config::custom(&custom_default(floor), floor).validate().is_ok());
            assert_eq!(parse_curve(&curve_text(&custom_default(floor))), Some(custom_default(floor)));
        }
        assert_eq!(Config::fitted("chuan", MIN_DUTY).1.curve, Config::profile("chuan").1.curve);
        assert_eq!(custom_default(MIN_DUTY), CUSTOM_DEFAULT);
        // Đường vẽ thấp hơn mức cho phép của quạt vẫn không kéo quạt xuống dưới mức đó.
        assert_eq!(Config::custom(&custom_default(30.0), 60.0).duty_at(40.0), 60.0);
    }

    #[test]
    fn curve_file_round_trips_and_bad_ones_are_refused() {
        assert_eq!(parse_curve(&curve_text(&CUSTOM_DEFAULT)), Some(CUSTOM_DEFAULT));
        for bad in ["", "\n", "60:60 70:64 76:70 81:78 85:88", "60:60 70:64 76:70 81:78\n", "60:60 70:64 76:70 81:78 85:88 86:90\n", "60:20 70:64 76:70 81:78 85:88\n",
            "60:60 70:64 76:70 81:78 95:88\n", "60:60 70:64 71:70 81:78 85:88\n", "60:60 70:64 76:63 81:78 85:88\n", "60:60 70:64 76:70 81:78 85:NaN\n", "60:60 70:64 76:70 81:78 85:inf\n", "a:b\n"] {
            assert_eq!(parse_curve(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn moving_points_always_gives_a_valid_curve() {
        let mut c = CUSTOM_DEFAULT;
        for i in 0..20_000u32 {
            let r = |n: u32| (i.wrapping_mul(2_654_435_761).rotate_left(n) % 1000) as f32;
            move_point(&mut c, (i % 5) as usize, (r(3) * 0.15 - 10.0, r(17) * 0.15 - 10.0), MIN_DUTY);
            assert_eq!(parse_curve(&curve_text(&c)), Some(c), "{c:?}");
        }
        let before = c;
        move_point(&mut c, 2, (f32::NAN, 70.0), MIN_DUTY);
        assert_eq!(c, before);
        let mut c = CUSTOM_DEFAULT;
        move_point(&mut c, 1, (70.0, 85.0), MIN_DUTY);
        assert_eq!(c.map(|p| p.1), [60.0, 85.0, 85.0, 85.0, 88.0], "đẩy các điểm sau lên theo");
        move_point(&mut c, 3, (81.0, 62.0), MIN_DUTY);
        assert_eq!(c.map(|p| p.1), [60.0, 62.0, 62.0, 62.0, 88.0], "kéo các điểm trước xuống theo");
    }

    #[test]
    fn gpu_curves_are_valid_and_never_below_the_quiet_one() {
        for floor in [40.0, 55.0, 100.0] {
            let em = Config::gpu("em", floor).unwrap().1;
            for name in &GPU_MODES[1..] {
                let (n, c) = Config::gpu(name, floor).unwrap();
                assert!(n == *name && c.validate().is_ok() && c.min_duty == floor, "{name}");
                assert_eq!((c.critical_temp, c.critical_secs, c.release_temp), (85.0, 3.0, 78.0));
                assert_eq!((c.tau_up, c.tau_down, c.deadband, c.sensor_timeout), (6.0, 20.0, 3.0, 3.0));
                for t in 0..=120 {
                    let d = c.duty_at(t as f32);
                    assert!(d >= floor && d <= 100.0 && d >= em.duty_at(t as f32), "{name} {t}: {d}");
                }
                assert_eq!(c.duty_at(85.0), 100.0);
            }
        }
        for card in ["card", "", "linh tinh", "tudong"] { assert!(Config::gpu(card, 40.0).is_none()) }
        assert_eq!(Config::gpu(" mat\n", 40.0).unwrap().0, "mat");
    }

    #[test]
    fn gpu_custom_curve_has_its_own_temperatures() {
        assert_eq!(parse_curve_in(&curve_text(&GPU_CUSTOM_DEFAULT), GPU_TEMPS), Some(GPU_CUSTOM_DEFAULT));
        assert_eq!(parse_curve_in("45:45 55:52 65:62 74:76 85:90\n", GPU_TEMPS), None);
        let mut c = GPU_CUSTOM_DEFAULT;
        for i in 0..20_000u32 {
            let r = |n: u32| (i.wrapping_mul(2_654_435_761).rotate_left(n) % 1000) as f32;
            move_point_in(&mut c, (i % 5) as usize, (r(3) * 0.15 - 10.0, r(17) * 0.15 - 10.0), GPU_FLOOR, GPU_TEMPS);
            assert_eq!(parse_curve_in(&curve_text(&c), GPU_TEMPS), Some(c), "{c:?}");
            assert!(c.iter().all(|p| p.1 >= GPU_FLOOR) && Config::gpu_custom(&c, GPU_FLOOR).validate().is_ok());
        }
    }

    #[test]
    fn rejects_bad_config() {
        let base = Config::cpu_7800x3d();
        for curve in [vec![], vec![(80.0, 60.0), (70.0, 90.0)], vec![(60.0, 80.0), (70.0, 60.0)], vec![(60.0, 120.0)]] {
            assert!(Controller::new(Config { curve, ..base.clone() }).is_err());
        }
        assert!(Controller::new(Config { release_temp: 90.0, ..base.clone() }).is_err());
        assert!(Controller::new(Config { tau_up: 0.0, ..base }).is_err());
    }
}
