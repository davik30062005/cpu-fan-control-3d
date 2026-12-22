//! Quyết định khi nào ghi vào quạt VGA, ghi bao nhiêu, và khi nào trả quạt cho driver.
//! Chỉ tính toán: card và file đánh dấu được đưa vào từ ngoài.
use crate::gpu::FanControl;
use crate::{parse_curve_in, Config, Controller, Curve, GPU_CUSTOM_DEFAULT, GPU_FLOOR, GPU_MODES, GPU_TEMPS};
use std::time::SystemTime;

/// Đọc lại lệch quá chừng này điểm %, kéo dài `OFF_SECS`, thì ghi lại.
const CLOSE: f32 = 5.0;
const OFF_SECS: f32 = 8.0;
/// Ghi lại không ăn, hoặc ghi lỗi, liền bấy nhiêu lần thì thôi.
const TRIES: u32 = 3;
/// Trả quạt chưa được sau `TRIES` lần thì thử lại thưa hơn (số nhịp).
const RETRY_EVERY: u32 = 9;

/// Mức thấp nhất và cao nhất app được đặt, từ khoảng driver báo. `None`: khoảng không dùng được.
pub fn limits((min, max): (f32, f32)) -> Option<(f32, f32)> {
    let (floor, top) = (min.max(GPU_FLOOR).ceil(), max.min(100.0).floor());
    (min.is_finite() && max.is_finite() && floor <= top).then_some((floor, top))
}

/// File đánh dấu "app đang giữ quạt VGA".
pub trait Marker {
    /// Ghi (`true`) hoặc xóa (`false`). Trả về có làm được không.
    fn set(&self, on: bool) -> bool;
    /// File đánh dấu có còn không.
    fn exists(&self) -> bool { true }
}

/// Trạng thái để ghi vào nhật ký.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub mode: &'static str,
    /// Mức đang yêu cầu; NaN khi không chỉnh.
    pub asked: f32,
    /// 0 khi không chỉnh được.
    pub floor: f32,
    /// "card" driver tự chỉnh, "on" app đang chỉnh, "none" card không chỉnh được, "bad" card không nghe lời.
    pub state: &'static str,
}

pub struct GpuFan {
    mode: &'static str,
    ctl: Option<Controller>,
    using: (&'static str, Option<Curve>, f32),
    drawn: Option<Curve>,
    /// Có thể card đang bị đặt tay bởi app: phải trả.
    holding: bool,
    /// File đánh dấu còn từ lần trước: trả quạt trước khi làm gì khác.
    restore: bool,
    written: Option<f32>,
    off_for: f32,
    misses: u32,
    write_fails: u32,
    release_fails: u32,
    wait: u32,
    /// Card không nghe lời; kèm lúc file chế độ được lưu, lưu lại thì thử lại.
    bad: Option<Option<SystemTime>>,
    notes: Vec<String>,
}

impl GpuFan {
    /// `marked`: file đánh dấu đang có.
    pub fn new(marked: bool) -> Self {
        Self { mode: "", ctl: None, using: ("", None, 0.0), drawn: None, holding: marked, restore: marked,
            written: None, off_for: 0.0, misses: 0, write_fails: 0, release_fails: 0, wait: 0, bad: None, notes: vec![] }
    }
    pub fn holding(&self) -> bool { self.holding }
    /// Lần trả quạt gần nhất chưa được: nên mở lại card.
    pub fn release_failing(&self) -> bool { self.release_fails > 0 }
    /// Vừa mở lại card: ghi lại mức đang cần.
    pub fn reopened(&mut self) { (self.written, self.off_for) = (None, 0.0) }
    /// Lời cần ghi vào nhật ký.
    pub fn notes(&mut self) -> Vec<String> { std::mem::take(&mut self.notes) }

    /// Gọi mỗi giây. `wanted`, `curve` là nội dung file chế độ và đường tùy chỉnh, `saved` là lúc
    /// file chế độ được lưu. `card` là `None` nếu không chỉnh được.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, dt: f32, card: Option<&dyn FanControl>, temp: Option<f32>, wanted: &str, curve: &str, saved: Option<SystemTime>, marker: &dyn Marker) -> Report {
        // Máy vừa thức dậy thì một nhịp rất dài: không tính là nóng hay lệch lâu.
        let dt = if dt.is_finite() { dt.clamp(0.0, 2.0) } else { 0.0 };
        let name = wanted.trim();
        // File trống (đang ghi dở) thì giữ chế độ đang dùng; trống hoặc lạ từ đầu là "card".
        if !name.is_empty() || self.mode.is_empty() {
            self.mode = GPU_MODES.iter().find(|m| **m == name).copied().unwrap_or("card");
        }
        if self.bad.is_some_and(|at| at != saved) { self.bad = None }
        let Some((card, (floor, top))) = card.and_then(|c| Some((c, limits(c.range())?))) else {
            self.idle();
            return Report { mode: self.mode, asked: f32::NAN, floor: 0.0, state: "none" };
        };
        let mut asked = f32::NAN;
        if !self.restore && self.mode != "card" && self.bad.is_none() {
            asked = self.control(dt, card, temp, curve, saved, (floor, top), marker);
        }
        if self.restore || self.mode == "card" || self.bad.is_some() {
            asked = f32::NAN;
            self.idle();
            if self.holding {
                if self.wait > 0 { self.wait -= 1 } else { self.give_back(card, marker) }
            }
            self.restore &= self.holding;
        }
        let state = if self.bad.is_some() || self.release_fails >= TRIES { "bad" } else if self.holding { "on" } else { "card" };
        Report { mode: self.mode, asked, floor, state }
    }

    /// Bỏ trạng thái của việc đang chỉnh.
    fn idle(&mut self) {
        (self.ctl, self.written, self.off_for, self.misses, self.write_fails) = (None, None, 0.0, 0, 0);
    }

    /// Một nhịp chỉnh quạt. Trả về mức đang yêu cầu.
    #[allow(clippy::too_many_arguments)]
    fn control(&mut self, dt: f32, card: &dyn FanControl, temp: Option<f32>, curve: &str, saved: Option<SystemTime>, (floor, top): (f32, f32), marker: &dyn Marker) -> f32 {
        (self.release_fails, self.wait) = (0, 0);
        let custom = (self.mode == "tuychinh").then(|| {
            self.drawn = parse_curve_in(curve, GPU_TEMPS).or(self.drawn);
            self.drawn.unwrap_or(GPU_CUSTOM_DEFAULT)
        });
        let using = (self.mode, custom, floor);
        if self.ctl.is_none() || using != self.using {
            let cfg = match custom {
                Some(c) => Some(Config::gpu_custom(&c, floor)),
                None => Config::gpu(self.mode, floor).map(|c| c.1),
            };
            if let Some(cfg) = cfg {
                match &mut self.ctl {
                    Some(c) => { let _ = c.set_config(cfg); }
                    None => self.ctl = Controller::new(cfg).ok(),
                }
                self.using = using;
            }
        }
        // Không dựng được bộ điều khiển thì chạy hết cỡ.
        let want = self.ctl.as_mut().map_or(100.0, |c| c.step(dt, temp)).round().clamp(floor, top);

        // Luồng khác đã trả quạt và xóa dấu lúc driver khựng: đánh dấu lại, nếu không khi app hỏng sẽ không ai trả quạt.
        if self.holding && !marker.exists() {
            self.notes.push("file đánh dấu VGA bị mất, ghi lại".into());
            (self.holding, self.written) = (marker.set(true), None);
        }

        // Mức đã ghi lần trước có còn hiệu lực không (driver khởi động lại hay máy ngủ có thể trả về tự động).
        if let Some(w) = self.written {
            let now = card.state();
            if now.as_ref().is_ok_and(|s| (s.0 - w).abs() <= CLOSE) {
                (self.off_for, self.misses) = (0.0, 0);
            } else {
                self.off_for += dt;
                if self.off_for >= OFF_SECS {
                    self.off_for = 0.0;
                    self.misses += 1;
                    self.notes.push(format!("quạt VGA không khớp lần {}: {now:?}, đã đặt {w:.0}%", self.misses));
                    self.written = None;
                }
            }
        }
        if self.misses < TRIES && self.written != Some(want) {
            // Đánh dấu trước khi ghi: bị tắt ngang thì lần sau còn biết mà trả quạt.
            if !self.holding { self.holding = marker.set(true) }
            let r = if self.holding { card.set(want) } else { Err("không ghi được file đánh dấu".into()) };
            match r {
                Ok(()) => (self.written, self.write_fails) = (Some(want), 0),
                Err(e) => {
                    self.written = None;
                    self.write_fails += 1;
                    self.notes.push(format!("đặt quạt VGA {want:.0}% lỗi: {e}"));
                }
            }
        }
        if self.misses >= TRIES || self.write_fails >= TRIES {
            self.notes.push("card không nghe lời: trả quạt VGA cho driver".into());
            self.bad = Some(saved);
            return f32::NAN;
        }
        want
    }

    /// Một lần trả quạt, có đọc lại. Chỉ khi chắc đã trả mới xóa file đánh dấu.
    fn give_back(&mut self, card: &dyn FanControl, marker: &dyn Marker) {
        // Lần thứ ba: đặt hết cỡ rồi mới trả, để nếu lệnh trả không ăn thì quạt cũng không kẹt ở mức thấp.
        if self.release_fails >= TRIES - 1 {
            let top = limits(card.range()).map_or(100.0, |l| l.1);
            let r = card.set(top);
            if self.release_fails < TRIES { self.notes.push(format!("trả quạt VGA chưa được, đặt {top:.0}% trước khi thử tiếp: {r:?}")) }
        }
        match card.release().and_then(|_| card.state()) {
            Ok((p, false)) => {
                self.notes.push(format!("đã trả quạt VGA cho driver ({p:.0}%)"));
                marker.set(false);
                (self.holding, self.written, self.release_fails, self.wait) = (false, None, 0, 0);
            }
            other => {
                self.release_fails = self.release_fails.saturating_add(1);
                if self.release_fails <= TRIES { self.notes.push(format!("trả quạt VGA chưa được: {other:?}")) }
                if self.release_fails >= TRIES { self.wait = RETRY_EVERY }
            }
        }
    }

    /// Trả quạt trước khi thoát. `true` nếu app không còn giữ quạt.
    pub fn stop(&mut self, card: Option<&dyn FanControl>, marker: &dyn Marker, mut pause: impl FnMut()) -> bool {
        self.idle();
        if let Some(card) = card {
            for _ in 0..5 {
                if !self.holding { break }
                self.give_back(card, marker);
                if self.holding { pause() }
            }
        }
        !self.holding
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    /// Card giả: ghi lại mọi việc đã làm, chung danh sách với file đánh dấu.
    #[derive(Default)]
    struct Fake {
        events: RefCell<Vec<String>>,
        percent: Cell<f32>,
        manual: Cell<bool>,
        /// Nhận lệnh nhưng quạt không đổi.
        deaf: Cell<bool>,
        set_fails: Cell<bool>,
        release_ignored: Cell<bool>,
        marked: Cell<bool>,
        marker_fails: Cell<bool>,
        min: Cell<f32>,
    }
    impl FanControl for Fake {
        fn range(&self) -> (f32, f32) { (self.min.get(), 100.0) }
        fn set(&self, p: f32) -> Result<(), String> {
            self.events.borrow_mut().push(format!("set {p}"));
            if self.set_fails.get() { return Err("hỏng".into()) }
            self.manual.set(true);
            if !self.deaf.get() { self.percent.set(p) }
            Ok(())
        }
        fn state(&self) -> Result<(f32, bool), String> { Ok((self.percent.get(), self.manual.get())) }
        fn release(&self) -> Result<(), String> {
            self.events.borrow_mut().push("release".into());
            if !self.release_ignored.get() { self.manual.set(false); self.percent.set(20.0) }
            Ok(())
        }
    }
    impl Marker for Fake {
        fn set(&self, on: bool) -> bool {
            if self.marker_fails.get() { return false }
            self.events.borrow_mut().push(format!("mark {on}"));
            self.marked.set(on);
            true
        }
        fn exists(&self) -> bool { self.marked.get() }
    }
    impl Fake {
        fn sets(&self) -> Vec<f32> { self.events.borrow().iter().filter_map(|e| e.strip_prefix("set ")?.parse().ok()).collect() }
        fn count(&self, what: &str) -> usize { self.events.borrow().iter().filter(|e| *e == what).count() }
    }
    fn at(secs: u64) -> Option<SystemTime> { Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)) }
    fn run(f: &mut GpuFan, card: &Fake, secs: usize, temp: Option<f32>, mode: &str) -> Report {
        (0..secs).map(|_| f.step(1.0, Some(card), temp, mode, "", at(1), card)).last().unwrap()
    }

    #[test]
    fn card_mode_writes_nothing() {
        for mode in ["", "card\n", "tudong", "linh tinh"] {
            let (mut f, c) = (GpuFan::new(false), Fake::default());
            for t in [Some(30.0), Some(99.0), None] {
                let r = run(&mut f, &c, 30, t, mode);
                assert!(r.state == "card" && r.mode == "card" && r.asked.is_nan() && r.floor == 40.0);
            }
            assert!(f.stop(Some(&c), &c, || {}));
            assert!(c.events.borrow().is_empty(), "{mode}");
        }
        // Card không chỉnh được thì cũng không ghi gì.
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        let r = f.step(1.0, None, Some(60.0), "mat", "", at(1), &c);
        assert!(r.state == "none" && r.floor == 0.0 && c.events.borrow().is_empty());
    }

    #[test]
    fn marker_comes_before_the_first_write() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        let r = run(&mut f, &c, 30, Some(60.0), "chuan");
        assert!(r.state == "on" && r.asked == 55.0, "{r:?}");
        assert_eq!(*c.events.borrow(), ["mark true", "set 55"], "không ghi lại khi mức không đổi");
        // Không ghi được file đánh dấu thì không được đụng tới card.
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        c.marker_fails.set(true);
        assert_eq!(run(&mut f, &c, 10, Some(60.0), "chuan").state, "bad");
        assert!(c.events.borrow().is_empty());
    }

    #[test]
    fn a_lost_marker_is_written_again_while_holding() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        run(&mut f, &c, 5, Some(60.0), "chuan");
        // Luồng khác trả quạt và xóa dấu.
        let _ = c.release();
        c.marked.set(false);
        c.events.borrow_mut().clear();
        assert_eq!(run(&mut f, &c, 1, Some(60.0), "chuan").state, "on");
        assert_eq!(*c.events.borrow(), ["mark true", "set 55"]);
        assert!(c.marked.get() && f.stop(Some(&c), &c, || {}) && !c.marked.get() && !c.manual.get());
    }

    #[test]
    fn never_below_the_floor() {
        for (min, floor) in [(0.0, 40.0), (20.0, 40.0), (55.0, 55.0)] {
            let (mut f, c) = (GpuFan::new(false), Fake::default());
            c.min.set(min);
            for t in [10.0, 30.0, 50.0, 70.0] {
                for mode in ["em", "chuan", "mat", "toida", "tuychinh"] { run(&mut f, &c, 40, Some(t), mode); }
            }
            assert!(c.sets().iter().all(|p| (floor..=100.0).contains(p) && p.fract() == 0.0));
            assert_eq!(c.sets()[0], floor);
        }
        assert_eq!(limits((0.0, 30.0)), None);
    }

    #[test]
    fn custom_curve_is_followed_and_a_half_written_mode_is_kept() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        let step = |f: &mut GpuFan, mode: &str, curve: &str| f.step(1.0, Some(&c), Some(60.0), mode, curve, at(1), &c);
        assert_eq!(step(&mut f, "tuychinh", "45:50 55:60 65:70 74:80 80:90\n").asked, 65.0);
        let r = step(&mut f, "", "");
        assert!(r.mode == "tuychinh" && r.asked == 65.0);
    }

    #[test]
    fn overheat_and_lost_temperature_go_full() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        run(&mut f, &c, 60, Some(60.0), "em");
        assert!(run(&mut f, &c, 2, Some(86.0), "em").asked < 100.0);
        assert_eq!(run(&mut f, &c, 1, Some(86.0), "em").asked, 100.0);
        run(&mut f, &c, 60, Some(86.0), "em");
        assert_eq!(run(&mut f, &c, 3, Some(80.0), "em").asked, 100.0, "không được nhả ngay");
        assert!(run(&mut f, &c, 200, Some(60.0), "em").asked < 50.0);
        assert!(run(&mut f, &c, 2, None, "em").asked < 50.0);
        assert_eq!(run(&mut f, &c, 1, None, "em").asked, 100.0);
        assert_eq!(c.percent.get(), 100.0);
    }

    #[test]
    fn a_card_that_does_not_obey_is_given_back_until_saved_again() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        c.deaf.set(true);
        c.percent.set(20.0);
        assert_eq!(run(&mut f, &c, 24, Some(60.0), "chuan").state, "on");
        assert_eq!(c.sets().len(), 3, "ghi lại sau mỗi 8 giây");
        let r = run(&mut f, &c, 1, Some(60.0), "chuan");
        assert!(r.state == "bad" && r.asked.is_nan(), "{r:?}");
        assert!(!c.manual.get() && !c.marked.get() && !f.holding());
        let before = c.events.borrow().len();
        assert_eq!(run(&mut f, &c, 100, Some(90.0), "chuan").state, "bad");
        assert_eq!(c.events.borrow().len(), before, "không thử lại");
        // Người dùng lưu chế độ lần nữa.
        c.deaf.set(false);
        let r = f.step(1.0, Some(&c), Some(60.0), "chuan", "", at(2), &c);
        assert!(r.state == "on" && c.manual.get() && c.marked.get());
    }

    #[test]
    fn three_failed_writes_give_the_fan_back() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        c.set_fails.set(true);
        assert_eq!(run(&mut f, &c, 2, Some(60.0), "mat").state, "on");
        assert_eq!(run(&mut f, &c, 1, Some(60.0), "mat").state, "bad");
        assert!(c.count("release") == 1 && !c.marked.get());
    }

    #[test]
    fn a_driver_reset_is_written_again() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        run(&mut f, &c, 20, Some(70.0), "chuan");
        for _ in 0..5 {
            c.percent.set(20.0);
            c.manual.set(false);
            run(&mut f, &c, 7, Some(70.0), "chuan");
            assert_eq!(c.percent.get(), 20.0, "cho quạt thời gian đổi tốc độ");
            assert_eq!(run(&mut f, &c, 1, Some(70.0), "chuan").state, "on");
            assert_eq!(c.percent.get(), 68.0);
            run(&mut f, &c, 2, Some(70.0), "chuan");
        }
    }

    #[test]
    fn card_mode_and_stop_give_the_fan_back_then_remove_the_marker() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        run(&mut f, &c, 5, Some(60.0), "mat");
        assert_eq!(run(&mut f, &c, 1, Some(60.0), "card").state, "card");
        assert_eq!(c.events.borrow()[c.events.borrow().len() - 2..], ["release", "mark false"]);
        run(&mut f, &c, 5, Some(60.0), "mat");
        assert!(f.stop(Some(&c), &c, || {}) && !c.manual.get() && !c.marked.get());
        assert_eq!(c.events.borrow().last().unwrap(), "mark false");
    }

    #[test]
    fn a_leftover_marker_is_cleared_first() {
        let (mut f, c) = (GpuFan::new(true), Fake::default());
        c.manual.set(true);
        // Chưa mở được card: nhớ để lát nữa trả.
        assert_eq!(f.step(1.0, None, None, "mat", "", at(1), &c).state, "none");
        assert!(f.holding() && !f.stop(None, &c, || {}));
        run(&mut f, &c, 1, Some(60.0), "mat");
        assert_eq!(*c.events.borrow(), ["release", "mark false"]);
        run(&mut f, &c, 1, Some(60.0), "mat");
        assert_eq!(c.events.borrow()[2], "mark true");
    }

    #[test]
    fn a_hand_back_that_does_not_take_keeps_the_marker_and_goes_full() {
        let (mut f, c) = (GpuFan::new(false), Fake::default());
        run(&mut f, &c, 5, Some(60.0), "chuan");
        c.release_ignored.set(true);
        let r = run(&mut f, &c, 3, Some(60.0), "card");
        assert!(r.state == "bad" && f.holding() && c.marked.get() && f.release_failing());
        assert_eq!(c.percent.get(), 100.0);
        assert!(!f.stop(Some(&c), &c, || {}) && c.marked.get());
        // Lệnh trả ăn lại thì vẫn trả được.
        c.release_ignored.set(false);
        assert_eq!(run(&mut f, &c, 20, Some(60.0), "card").state, "card");
        assert!(!c.marked.get() && !c.manual.get());
    }
}
