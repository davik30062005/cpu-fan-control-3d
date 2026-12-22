//! Chuyển động của cánh quạt chipset trên hình 3D: tốc độ hiển thị tỉ lệ thuận với RPM đo được.
//! Quay đúng tốc độ thật thì mỗi khung hình cánh đi hơn một vòng, mắt thấy đứng yên hoặc quay ngược,
//! nên mọi RPM đều được giảm cùng một hệ số, chọn sao cho ở RPM cao nhất vẫn không bị ảo giác quay ngược.

/// Số cánh của quạt chipset trên ảnh.
pub const BLADES: f32 = 7.0;
/// RPM cao nhất còn tỉ lệ thuận; cao hơn thì giữ nguyên tốc độ của mức này.
pub const RPM_MAX: f32 = 10_000.0;
/// Mỗi lần cập nhật chỉ tính tối đa chừng này giây; nhịp hẹn giờ thật thường nằm trong 24-44 ms.
pub const MAX_STEP: f32 = 0.035;
/// Bước quay lớn nhất so với khoảng cách giữa hai cánh; dưới 0,5 thì mắt không thấy quay ngược.
pub const SAFE: f32 = 0.45;
/// Độ quay hiển thị mỗi giây ứng với mỗi vòng/phút.
pub const DEG_PER_RPM: f32 = 360.0 / BLADES * SAFE / (MAX_STEP * RPM_MAX);
/// Độ dài phơi sáng của vệt mờ (giây), khoảng 0,7 khung hình 60 Hz: phơi cả khung hình thì cánh mờ thành một đĩa liền.
pub const SHUTTER: f32 = 0.7 / 60.0;
/// Chu kỳ hẹn giờ (ms); đồng hồ Windows làm tròn lên bội của 15,6 ms nên thực tế ra khoảng 31 ms (30 Hz), vừa với ngân sách CPU.
pub const TICK_MS: u32 = 20;
/// Cập nhật gần hơn chừng này giây thì bỏ qua, để khi đồng hồ hệ thống chạy mịn hơn thì vẫn không vẽ quá chừng 30 Hz.
pub const MIN_GAP: f32 = 0.025;

/// Tốc độ quay hiển thị (độ/giây); RPM không hợp lệ hoặc không dương thì đứng yên.
pub fn rate(rpm: f32) -> f32 { if rpm > 0.0 { rpm.min(RPM_MAX) * DEG_PER_RPM } else { 0.0 } }

/// Góc quay và độ dài vệt mờ (độ) của cánh quạt.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Spin { pub angle: f32, pub blur: f32 }
impl Spin {
    /// Quay tiếp theo thời gian thật đã trôi qua. `blur` là cung quét được trong thời gian phơi sáng.
    pub fn step(&mut self, rpm: f32, seconds: f32) {
        let w = rate(rpm);
        let dt = if seconds > 0.0 { seconds.min(MAX_STEP) } else { 0.0 };
        let a = (self.angle + w * dt) % 360.0;
        self.angle = if a >= 0.0 { a } else { 0.0 };
        self.blur = w * SHUTTER;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HALF: f32 = 360.0 / BLADES / 2.0;
    fn run(rpm: f32, ticks: usize, dt: f32) -> Spin { let mut s = Spin::default(); for _ in 0..ticks { s.step(rpm, dt) } s }

    #[test]
    fn proportional_to_rpm() {
        let (a, b) = (run(2000.0, 10, 0.016), run(4000.0, 10, 0.016));
        assert!((b.angle - 2.0 * a.angle).abs() < 1e-3, "{} {}", a.angle, b.angle);
        assert!((b.blur - 2.0 * a.blur).abs() < 1e-4);
    }
    #[test]
    fn stops_at_zero_and_invalid() {
        for rpm in [0.0, -5.0, f32::NAN, f32::NEG_INFINITY] {
            let s = run(rpm, 20, 0.016);
            assert_eq!((s.angle, s.blur), (0.0, 0.0), "{rpm}");
        }
    }
    #[test]
    fn never_reverses_at_tick() {
        for rpm in [8500.0, 10_000.0, 1e6, f32::INFINITY] {
            for dt in [TICK_MS as f32 / 1000.0, 0.0312, MAX_STEP, 0.5, 1e9, f32::INFINITY] {
                let s = run(rpm, 1, dt);
                assert!(s.angle < HALF, "{rpm} {dt}: {}", s.angle);
                assert!((0.0..360.0).contains(&s.angle));
            }
        }
        assert!(rate(RPM_MAX) * MAX_STEP < HALF);
    }
    #[test]
    fn independent_of_tick_length() {
        let (a, b, c) = (run(8500.0, 10, 0.003), run(8500.0, 5, 0.006), run(8500.0, 1, 0.03));
        assert!((a.angle - b.angle).abs() < 1e-2 && (a.angle - c.angle).abs() < 1e-2, "{a:?} {b:?} {c:?}");
    }
    #[test]
    fn stays_in_range_and_blur_is_shutter_arc() {
        let s = run(7777.0, 100_000, 0.0166);
        assert!((0.0..360.0).contains(&s.angle));
        assert!((s.blur - rate(7777.0) * SHUTTER).abs() < 1e-4);
        assert!(s.blur < HALF);
    }
}
