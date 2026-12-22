//! Biểu tượng nét mảnh.
use crate::raster::{Frame, P};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon { Quiet, Standard, Cool, Full, Auto, Custom, Ram, Ssd, Fan, Front, Tilt, Back, Heat, Port, Tag, LidOpen, LidShut }

/// Bán kính vòng xoáy cuối mỗi cơn gió (theo khung 0..1).
const CURL: f32 = 0.09;

/// Cung tròn từ góc `a0` đến `a1` (độ). Y hướng xuống nên góc tăng là xoay thuận chiều kim đồng hồ.
fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<P> {
    (0..=n).map(|i| {
        let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect()
}
/// Vòng tròn `n` điểm, không lặp điểm đầu.
fn ring(cx: f32, cy: f32, r: f32, n: usize) -> Vec<P> {
    (0..n).map(|i| {
        let a = (360.0 * i as f32 / n as f32).to_radians();
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect()
}
/// Đường khép kín: lặp lại điểm đầu ở cuối để `line` vẽ một nét liền.
fn closed(mut pts: Vec<P>) -> Vec<P> { pts.push(pts[0]); pts }

/// Một cơn gió: nét ngang từ `x0` đến `x1`, cuối cùng cuộn thành vòng xoáy.
fn gust(x0: f32, x1: f32, y: f32) -> Vec<P> {
    let mut pts = vec![(x0, y)];
    pts.extend(arc(x1 - CURL, y + CURL, CURL, -90.0, 180.0, 24));
    pts
}

/// Các nét của một biểu tượng, toạ độ trong khung 0..1 (y hướng xuống).
fn strokes(icon: Icon) -> Vec<Vec<P>> {
    match icon {
        Icon::Quiet => vec![gust(0.14, 0.80, 0.41)],
        Icon::Standard => vec![gust(0.12, 0.74, 0.31), gust(0.22, 0.86, 0.55)],
        Icon::Cool => vec![gust(0.14, 0.66, 0.16), gust(0.12, 0.86, 0.40), gust(0.22, 0.76, 0.64)],
        // Lốc xoáy: các vạch ngang ngắn dần xuống dưới, lệch nhẹ qua lại.
        Icon::Full => (0..5).map(|i| {
            let (half, y) = (0.40 - 0.08 * i as f32, 0.16 + 0.165 * i as f32);
            let cx = 0.5 + 0.02 * (i as f32 - 2.0);
            vec![(cx - half, y), (cx + half, y)]
        }).collect(),
        // Tự động: vòng tuần hoàn có hai mũi tên, chữ A ở giữa.
        Icon::Auto => {
            let mut v = vec![vec![(0.37, 0.66), (0.5, 0.33), (0.63, 0.66)], vec![(0.42, 0.55), (0.58, 0.55)]];
            for turn in [0.0f32, 180.0] {
                v.push(arc(0.5, 0.5, 0.38, turn - 150.0, turn - 8.0, 24));
                let a = (turn - 8.0).to_radians();
                let (x, y, s) = (0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin(), if turn == 0.0 { 1.0 } else { -1.0 });
                v.push(vec![(x - 0.12 * s, y - 0.05 * s), (x, y), (x + 0.07 * s, y - 0.13 * s)]);
            }
            v
        }
        // Tùy chỉnh: đường quạt với ba điểm kéo được.
        Icon::Custom => {
            let pts = [(0.24, 0.68), (0.5, 0.5), (0.8, 0.22)];
            let mut v = vec![vec![(0.1, 0.12), (0.1, 0.88), (0.92, 0.88)]];
            v.extend(pts.map(|(x, y)| closed(ring(x, y, 0.07, 14))));
            for w in pts.windows(2) {
                let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                let n = 0.07 / dx.hypot(dy);
                v.push(vec![(w[0].0 + dx * n, w[0].1 + dy * n), (w[1].0 - dx * n, w[1].1 - dy * n)]);
            }
            v
        }
        // Thanh RAM: thân dài, 3 chip, dãy chân tiếp xúc có khe khóa ở giữa.
        Icon::Ram => {
            let mut v = vec![closed(vec![(0.06, 0.22), (0.94, 0.22), (0.94, 0.62), (0.06, 0.62)])];
            for (x0, x1) in [(0.16, 0.34), (0.42, 0.58), (0.66, 0.84)] { v.push(closed(vec![(x0, 0.34), (x1, 0.34), (x1, 0.50), (x0, 0.50)])) }
            v.extend([0.14, 0.24, 0.34, 0.44, 0.56, 0.66, 0.76, 0.86].map(|x| vec![(x, 0.62), (x, 0.76)]));
            v
        }
        // Ổ M.2: thân dài, 2 chip, khuyết nửa tròn ở mép dưới bên phải.
        Icon::Ssd => {
            let mut body = vec![(0.08, 0.37), (0.92, 0.37), (0.92, 0.63), (0.79, 0.63)];
            body.extend(arc(0.74, 0.63, 0.05, 0.0, -180.0, 12).into_iter().skip(1));
            body.push((0.08, 0.63));
            let mut v = vec![closed(body)];
            for (x0, x1) in [(0.18, 0.38), (0.44, 0.62)] { v.push(closed(vec![(x0, 0.44), (x1, 0.44), (x1, 0.56), (x0, 0.56)])) }
            v
        }
        // Quạt: khung vuông cắt góc, 4 lỗ vít, 5 cánh cong.
        Icon::Fan => {
            let (lo, hi, c) = (0.12, 0.88, 0.10);
            let mut v = vec![closed(vec![(lo + c, lo), (hi - c, lo), (hi, lo + c), (hi, hi - c), (hi - c, hi), (lo + c, hi), (lo, hi - c), (lo, lo + c)])];
            for (x, y) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] { v.push(closed(ring(x, y, 0.045, 12))) }
            for k in 0..5 {
                let th = -90.0 + 72.0 * k as f32;
                v.push((0..=8).map(|i| {
                    let t = i as f32 / 8.0;
                    let (r, a) = (0.10 + 0.17 * t, (th + 55.0 * t).to_radians());
                    (0.5 + r * a.cos(), 0.5 + r * a.sin())
                }).collect());
            }
            v.push(closed(ring(0.5, 0.5, 0.05, 16)));
            v
        }
        // Main nhìn thẳng: khung vuông và đế CPU.
        Icon::Front => vec![closed(vec![(0.14, 0.14), (0.86, 0.14), (0.86, 0.86), (0.14, 0.86)]), closed(vec![(0.34, 0.28), (0.62, 0.28), (0.62, 0.56), (0.34, 0.56)]), vec![(0.74, 0.26), (0.74, 0.7)]],
        // Main nhìn nghiêng.
        Icon::Tilt => vec![closed(vec![(0.30, 0.26), (0.94, 0.26), (0.70, 0.74), (0.06, 0.74)]), closed(vec![(0.42, 0.38), (0.62, 0.38), (0.52, 0.58), (0.32, 0.58)])],
        // Mặt sau: khung vuông và bốn chấm hàn.
        Icon::Back => std::iter::once(closed(vec![(0.14, 0.14), (0.86, 0.14), (0.86, 0.86), (0.14, 0.86)])).chain([(0.32, 0.32), (0.68, 0.32), (0.32, 0.68), (0.68, 0.68)].map(|(x, y)| closed(ring(x, y, 0.06, 10)))).collect(),
        // Nhiệt kế.
        Icon::Heat => { let mut v = arc(0.5, 0.74, 0.17, -55.0, 235.0, 24); v.extend(arc(0.5, 0.2, 0.1, 180.0, 360.0, 10)); vec![closed(v), vec![(0.5, 0.36), (0.5, 0.78)]] }
        // Nhãn tên.
        Icon::Tag => vec![closed(vec![(0.1, 0.5), (0.32, 0.26), (0.9, 0.26), (0.9, 0.74), (0.32, 0.74)]), closed(ring(0.34, 0.5, 0.05, 10)), vec![(0.5, 0.42), (0.78, 0.42)], vec![(0.5, 0.58), (0.7, 0.58)]],
        // Laptop nhìn ngang: nắp mở, nắp đóng.
        Icon::LidOpen => vec![closed(vec![(0.1, 0.7), (0.78, 0.7), (0.78, 0.8), (0.1, 0.8)]), vec![(0.78, 0.7), (0.92, 0.18)]],
        Icon::LidShut => vec![closed(vec![(0.1, 0.56), (0.9, 0.56), (0.9, 0.66), (0.1, 0.66)]), vec![(0.1, 0.46), (0.9, 0.46)]],
        // Giắc cắm.
        Icon::Port => vec![closed(vec![(0.12, 0.3), (0.88, 0.3), (0.88, 0.7), (0.12, 0.7)]), vec![(0.3, 0.44), (0.3, 0.56)], vec![(0.43, 0.44), (0.43, 0.56)], vec![(0.57, 0.44), (0.57, 0.56)], vec![(0.7, 0.44), (0.7, 0.56)]],
    }
}

/// Vẽ biểu tượng tâm (x, y), cạnh `size` điểm ảnh thật, nét rộng `width`.
pub fn draw(f: &mut Frame, icon: Icon, x: f32, y: f32, size: f32, width: f32, color: u32, alpha: f32) {
    for s in strokes(icon) {
        let pts: Vec<P> = s.iter().map(|&(u, v)| (x + (u - 0.5) * size, y + (v - 0.5) * size)).collect();
        f.line(&pts, width, color, alpha);
    }
}
