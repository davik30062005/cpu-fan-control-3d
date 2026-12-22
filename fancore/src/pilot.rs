//! Thử cổng quạt người dùng đã chọn, và canh quạt có bị đứng không. Chỉ tính toán, không truy cập phần cứng.
use crate::{LOW_DUTY, MIN_DUTY};

/// Quạt phải nhanh lên ít nhất chừng này lần khi đi từ 60% lên 100% thì mới tính là nghe lời.
const RISE: f32 = 1.12;
/// Chạy 100% trong bấy nhiêu giây đầu, rồi 60% cho tới hết giờ; chỉ đo ở 3 giây cuối của mỗi chặng.
const FAST: f32 = 8.0;
const END: f32 = 20.0;
const LOOK: f32 = 3.0;
/// CPU nóng từ mức này thì chưa thử, cứ chạy 100%.
const TOO_HOT: f32 = 85.0;
/// Chờ lâu quá mà CPU không nguội thì thôi.
const GIVE_UP: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Đang thử: đặt quạt ở mức này.
    Trying(f32),
    /// Dùng được, mức thấp nhất là bao nhiêu.
    Good(f32),
    /// Quạt không đổi tốc độ theo lệnh.
    Bad,
}

/// Một lần thử: cho quạt chạy nhanh rồi chậm lại, xem số vòng có đổi theo không.
#[derive(Default)]
pub struct Trial { time: f32, total: f32, fast: Vec<f32>, slow: Vec<f32> }
impl Trial {
    pub fn step(&mut self, dt: f32, temp: Option<f32>, rpm: Option<f32>) -> Verdict {
        self.total += dt;
        if self.total > GIVE_UP { return Verdict::Bad }
        if temp.is_none_or(|t| !(t > 5.0 && t < TOO_HOT)) {
            *self = Self { total: self.total, ..Self::default() };
            return Verdict::Trying(100.0);
        }
        self.time += dt;
        let r = rpm.filter(|r| r.is_finite()).unwrap_or(0.0);
        if (FAST - LOOK..FAST).contains(&self.time) { self.fast.push(r) }
        if (END - LOOK..END).contains(&self.time) { self.slow.push(r) }
        if self.time < FAST { return Verdict::Trying(100.0) }
        if self.time < END { return Verdict::Trying(MIN_DUTY) }
        let (Some(fast), Some(slow)) = (middle(&mut self.fast), middle(&mut self.slow)) else { return Verdict::Bad };
        match (fast > 0.0, slow > 0.0) {
            // Không có dây báo tốc độ thì không kiểm được: giữ mức thấp nhất an toàn.
            (false, false) => Verdict::Good(MIN_DUTY),
            (true, true) if fast >= slow * RISE => Verdict::Good(LOW_DUTY),
            _ => Verdict::Bad,
        }
    }
}
/// Số đứng giữa, để một lần đọc sai không làm lệch kết quả.
fn middle(v: &mut [f32]) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Mức thấp nhất đang áp dụng cho quạt. Quạt có báo tốc độ thì được xuống 30%; nó mà đứng thì
/// chạy 100% cho tới khi quay lại, và từ đó không xuống dưới 60% nữa. `wired` là đã chắc quạt có báo tốc độ.
pub struct Floor { value: f32, seen: f32, still: f32, wired: bool, locked: bool, stalled: bool }
impl Floor {
    pub fn new(value: f32) -> Self {
        let value = if value.is_finite() { value.clamp(LOW_DUTY, MIN_DUTY) } else { MIN_DUTY };
        Self { value, wired: value < MIN_DUTY, seen: 0.0, still: 0.0, locked: false, stalled: false }
    }
    pub fn value(&self) -> f32 { self.value }
    /// Gọi đều đặn với số vòng đọc được. Trả về `true` nếu quạt đang đứng và phải chạy 100%.
    pub fn step(&mut self, dt: f32, rpm: Option<f32>) -> bool {
        let turning = rpm.is_some_and(|r| r.is_finite() && r > 100.0);
        if turning {
            (self.seen, self.still, self.stalled) = (self.seen + dt, 0.0, false);
            // Đo được đều trong 10 giây thì tin là quạt có dây báo tốc độ.
            self.wired |= self.seen >= 10.0;
            if self.seen >= 10.0 && !self.locked { self.value = LOW_DUTY }
        } else {
            (self.seen, self.still) = (0.0, self.still + dt);
            if self.wired && self.still >= 3.0 { (self.value, self.locked, self.stalled) = (MIN_DUTY, true, true) }
        }
        self.stalled
    }
}

/// Cổng quạt người dùng đã chọn, đọc từ file `.fan`: "tên chip:số thứ tự". Khác chip (đổi main) thì bỏ qua.
pub fn chosen(text: &str, chip: &str, channels: usize) -> Option<usize> {
    let (name, i) = text.trim().rsplit_once(':')?;
    i.parse().ok().filter(|i| name == chip && *i < channels)
}
/// Kết quả thử đã lưu cho đúng cổng này: mức thấp nhất được dùng.
pub fn tested(text: &str, chip: &str, channel: usize) -> Option<f32> {
    let rest = text.trim().strip_prefix(chip)?.strip_prefix(':')?.strip_prefix(&channel.to_string())?.strip_prefix(':')?;
    rest.parse::<f32>().ok().filter(|f| (LOW_DUTY..=MIN_DUTY).contains(f))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Thử với một quạt giả: số vòng theo mức đang đặt.
    fn run(temp: impl Fn(u32) -> Option<f32>, fan: impl Fn(f32) -> Option<f32>) -> (Verdict, u32, Vec<f32>) {
        let (mut t, mut duty, mut set) = (Trial::default(), 100.0, vec![]);
        for i in 0..1000 {
            match t.step(1.0, temp(i), fan(duty)) { Verdict::Trying(d) => { duty = d; set.push(d) } v => return (v, i, set) }
        }
        panic!("thử mãi không xong")
    }
    #[test]
    fn trial_tells_good_from_bad() {
        let cool = |_| Some(50.0);
        let (v, n, set) = run(cool, |d| Some(d * 20.0));
        assert!(v == Verdict::Good(30.0) && n <= 21 && set.iter().all(|d| *d >= 60.0));
        assert_eq!(run(cool, |_| Some(1200.0)).0, Verdict::Bad);
        assert_eq!(run(cool, |d| Some(2000.0 - d * 5.0)).0, Verdict::Bad);
        assert_eq!(run(cool, |d| Some(if d > 90.0 { 900.0 } else { 0.0 })).0, Verdict::Bad);
        for none in [None, Some(0.0), Some(f32::NAN)] { assert_eq!(run(cool, |_| none).0, Verdict::Good(60.0)) }
    }
    #[test]
    fn trial_waits_for_a_cool_cpu() {
        let (v, n, set) = run(|i| Some(if i < 30 { 90.0 } else { 60.0 }), |d| Some(d * 20.0));
        assert!(v == Verdict::Good(30.0) && n >= 49 && set[..30].iter().all(|d| *d == 100.0));
        assert_eq!(run(|_| Some(95.0), |d| Some(d)).0, Verdict::Bad);
        assert_eq!(run(|_| None, |d| Some(d)).0, Verdict::Bad);
    }
    #[test]
    fn a_silent_fan_never_goes_below_the_safe_level() {
        let mut f = Floor::new(60.0);
        for _ in 0..100_000 { assert!(!f.step(1.0, Some(0.0)) && f.value() == 60.0) }
        for _ in 0..1000 { assert!(!f.step(1.0, None) && f.value() == 60.0) }
        // Vài số lạc không đủ để tin.
        for i in 0..1000 { f.step(1.0, Some(if i % 9 == 0 { 0.0 } else { 700.0 })); assert_eq!(f.value(), 60.0) }
    }
    #[test]
    fn a_stalled_fan_gets_full_power_then_a_higher_floor() {
        let mut f = Floor::new(60.0);
        for _ in 0..10 { f.step(1.0, Some(800.0)); }
        assert_eq!(f.value(), 30.0);
        assert!(!f.step(1.0, Some(0.0)) && !f.step(1.0, Some(0.0)) && f.step(1.0, Some(0.0)));
        assert!(f.step(1.0, Some(0.0)) && f.value() == 60.0);
        assert!(!f.step(1.0, Some(900.0)));
        for _ in 0..100 { f.step(1.0, Some(900.0)); }
        assert_eq!(f.value(), 60.0);
        // Đứng lần nữa thì vẫn phải chạy 100%.
        assert!(!f.step(1.0, Some(0.0)) && !f.step(1.0, None) && f.step(1.0, Some(0.0)) && f.value() == 60.0);
        // Quạt đã thử là có báo tốc độ mà đứng ngay từ đầu.
        let mut f = Floor::new(30.0);
        assert!(!f.step(1.0, Some(0.0)) && !f.step(1.0, Some(0.0)) && f.step(1.0, Some(0.0)));
        assert_eq!(Floor::new(f32::NAN).value(), 60.0);
    }
    #[test]
    fn choice_files() {
        assert_eq!(chosen("NCT6798D:1\n", "NCT6798D", 7), Some(1));
        for bad in ["", "NCT6798D", "NCT6798D:7", "NCT6798D:-1", "IT8689E:1", ":1"] { assert_eq!(chosen(bad, "NCT6798D", 7), None, "{bad}") }
        assert_eq!(tested("NCT6798D:1:30", "NCT6798D", 1), Some(30.0));
        for bad in ["", "NCT6798D:1:10", "NCT6798D:11:30", "NCT6798D:1:", "IT:1:30", "NCT6798D:1:NaN"] { assert_eq!(tested(bad, "NCT6798D", 1), None, "{bad}") }
    }
}
