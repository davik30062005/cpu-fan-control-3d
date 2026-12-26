//! Máy xách tay vẽ tay, thay cho main khi app chạy trên laptop: thân mỏng góc vát, viền nhựa mờ khói,
//! bàn phím có cụm WASD, nắp mở được. Đơn vị mm như `model`, thân máy rộng 170 mm đặt giữa `MIDDLE`.
//! Mặt phím nằm trong mặt x-y quay về +z, bản lề ở mép trên; nắp vẽ lúc đóng, úp lên mặt phím,
//! và quay quanh `HINGE` theo `Look::lid`.
use crate::model::*;
use crate::raster::P;

/// Góc nắp khi mở (độ).
pub const OPEN: f32 = 112.0;
/// Các góc nhìn có sẵn: tên, máy xoay trên mặt bàn, góc ngả và góc nắp (độ).
pub const ANGLES: [(&str, f32, f32, f32); 4] =
    [("Nhìn thẳng", 0.0, 58.0, OPEN), ("Nhìn nghiêng", 32.0, 56.0, OPEN), ("Phía sau", 150.0, 60.0, OPEN), ("Gập máy", 32.0, 50.0, 0.0)];

pub(crate) const X0: f32 = MIDDLE.0 - 85.0;
pub(crate) const X1: f32 = MIDDLE.0 + 85.0;
pub(crate) const Y0: f32 = MIDDLE.1 - 63.5;
pub(crate) const Y1: f32 = MIDDLE.1 + 63.5;
/// Mép trên của viền nhựa mờ, mặt phím, đáy chân cao su.
pub(crate) const BAND: f32 = 5.6;
pub(crate) const DECK: f32 = 8.0;
pub(crate) const FOOT: f32 = -0.9;
/// Nửa bề dày nắp; mặt màn hình và mặt lưng nắp lúc đóng.
pub(crate) const HALF: f32 = 1.6;
pub(crate) const SCREEN: f32 = HINGE.1 - HALF;
pub(crate) const COVER: f32 = HINGE.1 + HALF;
/// Mép sau của mặt phím, mép trước của nắp.
pub(crate) const REAR: f32 = HINGE.0 + 2.2;
pub(crate) const FRONT: f32 = Y1 - 1.2;
/// Bề ngang khối góc phía sau, mép trái của hai khối bản lề.
const CORNER: f32 = 15.0;
const HINGES: [f32; 2] = [X0 + CORNER + 1.0, X1 - CORNER - 12.0];
/// Bước phím, góc trái trên của bàn phím.
const U: f32 = 9.75;
const KX: f32 = MIDDLE.0 - 7.5 * U;
const KY: f32 = 36.5;
const FN_ROW: f32 = 0.62 * U;
/// Vùng hiện hình của màn hình (lúc đóng): y nhỏ là mép dưới khi mở.
pub(crate) const SX: [f32; 2] = [X0 + 4.6, X1 - 4.6];
pub(crate) const SY: [f32; 2] = [HINGE.0 + 12.0, FRONT - 4.4];

pub(crate) const SHELL: u32 = 0x1E1F22;
pub(crate) const LID: u32 = 0x1C1D20;
pub(crate) const SMOKE: u32 = 0x2C3034;
pub(crate) const RIB: u32 = 0x60656C;
pub(crate) const KEY: u32 = 0x151517;
pub(crate) const SKIRT: u32 = 0x40171C;
const LEGEND: u32 = 0x8E3A42;
pub(crate) const RUBBER: u32 = 0x0D0D0E;
pub(crate) const HOLE: u32 = 0x060607;
pub(crate) const LINE: u32 = 0xB4B6BB;
pub(crate) const GLASS: u32 = 0x070708;
pub(crate) const BEZEL: u32 = 0x0C0C0D;
pub(crate) const DIM: u32 = 0x2E2F33;

pub(crate) fn edge(a: f32) -> Ink { ink(LINE, 1.0, a) }
fn mirror(x: f32) -> f32 { 2.0 * MIDDLE.0 - x }
/// Đa giác thu vào `d` mm (đa giác lồi, đỉnh theo chiều kim đồng hồ hay ngược đều được).
pub(crate) fn inset(p: &[P], d: f32) -> Vec<P> {
    let n = p.len();
    let s = if p.iter().enumerate().map(|(i, a)| { let b = p[(i + 1) % n]; a.0 * b.1 - b.0 * a.1 }).sum::<f32>() > 0.0 { 1.0 } else { -1.0 };
    let line = |i: usize| {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        let nrm = (-(b.1 - a.1) / l * s, (b.0 - a.0) / l * s);
        ((a.0 + nrm.0 * d, a.1 + nrm.1 * d), (b.0 - a.0, b.1 - a.1))
    };
    (0..n).map(|i| {
        let ((p0, d0), (p1, d1)) = (line((i + n - 1) % n), line(i));
        let den = d0.0 * d1.1 - d0.1 * d1.0;
        if den.abs() < 1e-6 { return p1 }
        let t = ((p1.0 - p0.0) * d1.1 - (p1.1 - p0.1) * d1.0) / den;
        (p0.0 + d0.0 * t, p0.1 + d0.1 * t)
    }).collect()
}
/// Mảng màu trên mặt bên trái hoặc phải (x cố định); `pts` là (y, z).
pub(crate) fn on_side(m: &mut Model, x: f32, pts: &[P], color: u32, alpha: f32) {
    let x = x + if x < MIDDLE.0 { -0.02 } else { 0.02 };
    m.decal3(&pts.iter().map(|p| [x, p.0, p.1]).collect::<Vec<_>>(), color, alpha);
}
pub(crate) fn side_line(m: &mut Model, x: f32, pts: &[P], ink: Ink) {
    let x = x + if x < MIDDLE.0 { -0.03 } else { 0.03 };
    m.line3(&pts.iter().map(|p| [x, p.0, p.1]).collect::<Vec<_>>(), ink);
}
/// Mảng màu trên mặt trước hoặc sau (y cố định); `pts` là (x, z).
pub(crate) fn on_face(m: &mut Model, y: f32, out: f32, pts: &[P], color: u32, alpha: f32) {
    m.decal3(&pts.iter().map(|p| [p.0, y + out * 0.02, p.1]).collect::<Vec<_>>(), color, alpha);
}
pub(crate) fn face_line(m: &mut Model, y: f32, out: f32, pts: &[P], ink: Ink) {
    m.line3(&pts.iter().map(|p| [p.0, y + out * 0.03, p.1]).collect::<Vec<_>>(), ink);
}
pub(crate) fn ring(c: P, r: f32, n: usize) -> Vec<P> { circle(c, r, n) }
/// Hình viên thuốc nằm ngang.
pub(crate) fn rounded(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P> {
    let (r, m) = ((y1 - y0) / 2.0, (y0 + y1) / 2.0);
    let arc = |c: f32, a: f32| (0..=6).map(move |i| { let a = (a + i as f32 * 30.0).to_radians(); (c + r * a.cos(), m + r * a.sin()) });
    arc(x1 - r, -90.0).chain(arc(x0 + r, 90.0)).collect()
}

pub fn build() -> Model {
    let mut m = Model::default();
    body(&mut m);
    rear(&mut m);
    sides(&mut m);
    deck(&mut m);
    keyboard(&mut m);
    under(&mut m);
    lid(&mut m);
    screen(&mut m);
    m
}

/// Hình chiếu của thân máy: góc sau vát lớn, góc trước vát nhỏ.
fn outline() -> [P; 8] {
    [(X0 + 7.0, Y0), (X1 - 7.0, Y0), (X1, Y0 + 7.0), (X1, Y1 - 2.0), (X1 - 2.0, Y1), (X0 + 2.0, Y1), (X0, Y1 - 2.0), (X0, Y0 + 7.0)]
}

/// Viền nhựa mờ khói ở dưới, vỏ mặt phím đen nhám ở trên, hai khối góc phía sau.
fn body(m: &mut Model) {
    m.group(Group::Board);
    m.block(&outline(), 0.0, BAND, SMOKE, edge(0.5));
    let low = [(X0, REAR), (X1, REAR), (X1, Y1 - 2.0), (X1 - 2.0, Y1), (X0 + 2.0, Y1), (X0, Y1 - 2.0)];
    let i = 0.8;
    let top = [(X0 + i, REAR), (X1 - i, REAR), (X1 - i, Y1 - 2.0 - i * 0.4), (X1 - 2.0 - i * 0.4, Y1 - i), (X0 + 2.0 + i * 0.4, Y1 - i), (X0 + i, Y1 - 2.0 - i * 0.4)];
    m.taper(&low, &top, BAND, DECK, SHELL, fade((X0, REAR), (X1, Y1), 0x1A1B1E, 0x27292D), edge(0.6));
    for f in [|x: f32| x, mirror as fn(f32) -> f32] {
        let low = [(f(X0 + 7.0), Y0), (f(X0 + CORNER), Y0), (f(X0 + CORNER), REAR), (f(X0), REAR), (f(X0), Y0 + 7.0)];
        let top = [(f(X0 + 7.3), Y0 + i), (f(X0 + CORNER), Y0 + i), (f(X0 + CORNER), REAR), (f(X0 + i), REAR), (f(X0 + i), Y0 + 7.3)];
        m.taper(&low, &top, BAND, DECK, SMOKE, SMOKE, edge(0.55));
        // Gân bên trong lớp nhựa mờ.
        let a = inset(&top, 1.6);
        m.closed(&a, DECK + 0.01, ink(RIB, 1.0, 0.4));
        m.line(&[(f(X0 + 4.0), Y0 + 14.0), (f(X0 + 9.0), Y0 + 9.0), (f(X0 + 12.5), Y0 + 9.0)], DECK + 0.01, ink(RIB, 1.0, 0.35));
    }
    // Hai đèn báo trên khối góc trái.
    for (k, y) in [(0, Y0 + 5.5), (1, Y0 + 8.6)] {
        let c = (X0 + 10.0, y);
        m.face(&ring(c, 0.95, 12), DECK + 0.02, 0x50545A, 1.0);
        m.face(&ring(c, 0.55, 10), DECK + 0.03, if k == 0 { RED } else { 0x18191B }, 1.0);
    }
    // Rãnh giữa hai khối góc, dưới thanh bản lề.
    let mid = rect(X0 + CORNER, Y0, X1 - CORNER, REAR);
    m.face(&mid, BAND + 0.01, 0x141518, 1.0);
    for k in 0..30 {
        let x = X0 + CORNER + 6.0 + k as f32 * 4.6;
        m.face(&rect(x, Y0 + 2.0, x + 2.2, REAR - 2.5), BAND + 0.02, HOLE, 1.0);
    }
    // Thanh bản lề: quay quanh chính nó nên đứng yên khi nắp mở.
    bar(m, HINGES[0] + 11.0, HINGES[1], 1.55, 0x141416);
}

/// Thanh tròn nằm dọc trục bản lề từ `x0` đến `x1`.
pub(crate) fn bar(m: &mut Model, x0: f32, x1: f32, r: f32, color: u32) {
    let n = 14;
    let at = |i: f32| { let a = i / n as f32 * std::f32::consts::TAU; (a.cos(), a.sin()) };
    let p = |x: f32, (c, s): (f32, f32)| [x, HINGE.0 + r * c, HINGE.1 + r * s];
    for i in 0..n {
        let (a, b, mid) = (at(i as f32), at(i as f32 + 1.0), at(i as f32 + 0.5));
        m.solid(&[p(x0, a), p(x1, a), p(x1, b), p(x0, b)], [0.0, mid.0, mid.1], color);
    }
    for x in [x0, x1] { m.line3(&(0..=n).map(|i| p(x, at(i as f32))).collect::<Vec<_>>(), edge(0.35)) }
    m.line3(&[[x0, HINGE.0, HINGE.1 + r], [x1, HINGE.0, HINGE.1 + r]], edge(0.25));
}

/// Khe thoát gió phía sau.
fn rear(m: &mut Model) {
    m.group(Group::Board);
    // Mặt sau của vỏ mặt phím, dưới thanh bản lề.
    let (a, b) = (X0 + CORNER + 3.0, X1 - CORNER - 3.0);
    on_face(m, REAR, -1.0, &[(a, BAND + 0.4), (b, BAND + 0.4), (b, DECK - 0.4), (a, DECK - 0.4)], HOLE, 1.0);
    let mut x = a + 1.0;
    while x < b - 0.5 {
        face_line(m, REAR, -1.0, &[(x, BAND + 0.45), (x, DECK - 0.45)], ink(0x3E4146, 1.0, 0.9));
        x += 1.5;
    }
    face_line(m, REAR, -1.0, &[(a, DECK - 0.4), (b, DECK - 0.4), (b, BAND + 0.4), (a, BAND + 0.4), (a, DECK - 0.4)], edge(0.35));
    // Mặt sau của viền nhựa: hai cửa gió và gân.
    for f in [|x: f32| x, mirror as fn(f32) -> f32] {
        let (a, b) = (f(X0 + 14.0), f(X0 + 64.0));
        let pts = [(a, 1.0), (b, 1.0), (b, 4.6), (a, 4.6)];
        on_face(m, Y0, -1.0, &pts, HOLE, 1.0);
        let (lo, hi) = (a.min(b), a.max(b));
        let mut x = lo + 0.8;
        while x < hi - 0.4 {
            face_line(m, Y0, -1.0, &[(x, 1.05), (x, 4.55)], ink(0x44474C, 1.0, 0.9));
            x += 1.3;
        }
        face_line(m, Y0, -1.0, &[(a, 1.0), (b, 1.0), (b, 4.6), (a, 4.6), (a, 1.0)], edge(0.4));
    }
    face_line(m, Y0, -1.0, &[(X0 + 66.5, 0.6), (X1 - 66.5, 0.6)], ink(RIB, 1.0, 0.4));
    face_line(m, Y0, -1.0, &[(X0 + 66.5, BAND - 0.6), (X1 - 66.5, BAND - 0.6)], ink(RIB, 1.0, 0.4));
}

/// Cổng hai bên. Bên trái từ bản lề ra trước: khóa Kensington, ba cửa gió, USB-A, jack 3,5 mm.
/// Bên phải từ trước vào bản lề: USB-A, USB-C, HDMI, jack nguồn tròn.
fn sides(m: &mut Model) {
    m.group(Group::Board);
    let usb_a = |m: &mut Model, x: f32, y: f32| {
        let (a, b) = (y - 3.3, y + 3.3);
        on_side(m, x, &[(a, 1.7), (b, 1.7), (b, 4.3), (a, 4.3)], HOLE, 1.0);
        on_side(m, x, &[(a + 0.6, 3.1), (b - 0.6, 3.1), (b - 0.6, 3.8), (a + 0.6, 3.8)], 0x4A4B50, 1.0);
        side_line(m, x, &[(a, 1.7), (b, 1.7), (b, 4.3), (a, 4.3), (a, 1.7)], edge(0.55));
    };
    let jack = |m: &mut Model, x: f32, y: f32, r: f32| {
        on_side(m, x, &ring((y, 3.0), r + 0.5, 16), 0x45484D, 1.0);
        on_side(m, x, &ring((y, 3.0), r, 14), HOLE, 1.0);
        side_line(m, x, &ring((y, 3.0), r + 0.5, 16).into_iter().chain([(y + r + 0.5, 3.0)]).collect::<Vec<_>>(), edge(0.45));
    };
    // Bên trái.
    let x = X0;
    let k = Y0 + 12.0;
    on_side(m, x, &[(k - 1.8, 2.3), (k + 1.8, 2.3), (k + 1.8, 4.0), (k - 1.8, 4.0)], HOLE, 1.0);
    side_line(m, x, &[(k - 1.8, 2.3), (k + 1.8, 2.3), (k + 1.8, 4.0), (k - 1.8, 4.0), (k - 1.8, 2.3)], edge(0.5));
    for g in 0..3 {
        let y = Y0 + 19.0 + g as f32 * 12.2;
        let (lo, hi, lean) = (1.0, 4.9, 1.8);
        let q = [(y, lo), (y + 10.0, lo), (y + 10.0 + lean, hi), (y + lean, hi)];
        on_side(m, x, &q, HOLE, 1.0);
        let mut t = 0.7;
        while t < 10.0 - 0.3 {
            side_line(m, x, &[(y + t, lo + 0.05), (y + t + lean, hi - 0.05)], ink(0x4C5056, 1.0, 0.95));
            t += 0.75;
        }
        side_line(m, x, &[q[0], q[1], q[2], q[3], q[0]], edge(0.5));
    }
    usb_a(m, x, Y0 + 62.0);
    jack(m, x, Y0 + 72.0, 1.0);
    // Bên phải.
    let x = X1;
    jack(m, x, Y0 + 14.0, 1.4);
    on_side(m, x, &ring((Y0 + 14.0, 3.0), 0.35, 8), 0x8A8C90, 1.0);
    let h = Y0 + 30.0;
    let hdmi = [(h - 4.1, 4.3), (h + 4.1, 4.3), (h + 4.1, 2.7), (h + 3.0, 1.6), (h - 3.0, 1.6), (h - 4.1, 2.7)];
    on_side(m, x, &hdmi, HOLE, 1.0);
    on_side(m, x, &[(h - 3.0, 3.2), (h + 3.0, 3.2), (h + 3.0, 3.7), (h - 3.0, 3.7)], 0x4A4B50, 1.0);
    side_line(m, x, &hdmi.iter().chain(&hdmi[..1]).copied().collect::<Vec<_>>(), edge(0.55));
    let c = Y0 + 42.5;
    let usb_c: Vec<P> = rounded(c - 2.3, 2.3, c + 2.3, 3.7);
    on_side(m, x, &usb_c, HOLE, 1.0);
    on_side(m, x, &[(c - 1.4, 2.85), (c + 1.4, 2.85), (c + 1.4, 3.15), (c - 1.4, 3.15)], 0x4A4B50, 1.0);
    side_line(m, x, &usb_c.iter().chain(&usb_c[..1]).copied().collect::<Vec<_>>(), edge(0.5));
    usb_a(m, x, Y0 + 53.5);
    // Gân và đường viền bên trong lớp nhựa mờ, chừa chỗ các cổng.
    let busy: [&[(f32, f32)]; 2] = [&[(9.0, 15.0), (18.0, 58.5), (57.5, 75.0)], &[(10.0, 17.5), (24.0, 58.5)]];
    for (x, busy) in [(X0, busy[0]), (X1, busy[1])] {
        let mut d = 9.0;
        while d < 125.0 {
            if !busy.iter().any(|(a, b)| d > *a - 0.5 && d < *b + 0.5) { side_line(m, x, &[(Y0 + d, 0.9), (Y0 + d, BAND - 0.9)], ink(RIB, 1.0, 0.32)) }
            d += 4.2;
        }
        side_line(m, x, &[(Y0 + 7.5, 0.55), (Y1 - 2.5, 0.55)], ink(RIB, 1.0, 0.4));
        side_line(m, x, &[(Y0 + 7.5, BAND - 0.5), (Y0 + 80.0, BAND - 0.5), (Y0 + 84.0, BAND - 1.6), (Y1 - 8.0, BAND - 1.6), (Y1 - 5.0, BAND - 0.5), (Y1 - 2.5, BAND - 0.5)], ink(RIB, 1.0, 0.4));
    }
    // Mặt trước: gân và một vạch sáng đỏ mảnh.
    let mut x = X0 + 6.0;
    while x < X1 - 5.0 {
        face_line(m, Y1, 1.0, &[(x, 1.0), (x, BAND - 1.0)], ink(RIB, 1.0, 0.28));
        x += 4.2;
    }
    face_line(m, Y1, 1.0, &[(X0 + 2.5, 0.55), (X1 - 2.5, 0.55)], ink(RIB, 1.0, 0.4));
    face_line(m, Y1, 1.0, &[(MIDDLE.0 - 46.0, BAND - 0.7), (MIDDLE.0 + 46.0, BAND - 0.7)], ink(RED, 1.1, 0.75));
}

/// Mặt phím: dải bản lề có khoang hình thang, khay bàn phím, bàn di chuột.
fn deck(m: &mut Model) {
    m.group(Group::Board);
    let z = DECK + 0.01;
    let (c, y) = (MIDDLE.0, REAR);
    let trap = [(c - 27.0, y), (c + 27.0, y), (c + 21.0, y + 6.0), (c - 21.0, y + 6.0)];
    m.face(&trap, z, 0x26272B, 1.0);
    m.closed(&trap, z + 0.01, edge(0.3));
    m.line(&[(X0 + 1.5, y + 6.0), (c - 21.0, y + 6.0)], z, ink(0x3A3C40, 1.0, 0.8));
    m.line(&[(c + 21.0, y + 6.0), (X1 - 1.5, y + 6.0)], z, ink(0x3A3C40, 1.0, 0.8));
    for s in [-1.0, 1.0] {
        for i in 0..9 {
            let x = c + s * (32.0 + i as f32 * 2.2);
            m.face(&[(x, y + 1.6), (x + 0.9 * s, y + 1.6), (x + 0.9 * s + 1.4 * s, y + 4.4), (x + 1.4 * s, y + 4.4)], z, HOLE, 1.0);
        }
    }
    // Khay bàn phím.
    let tray = chamfer(KX - 1.6, KY - 1.6, KX + 15.0 * U + 1.6, KY + FN_ROW + 5.0 * U + 1.6, 1.2);
    m.face(&tray, z, 0x0F0F11, 1.0);
    m.closed(&tray, z + 0.01, edge(0.28));
    // Bàn di chuột.
    let pad = chamfer(c - 31.0, 97.0, c + 31.0, 133.0, 1.6);
    m.face(&pad, z, 0x24252A, 1.0);
    m.closed(&pad, z + 0.01, edge(0.6));
    m.closed(&inset(&pad, 0.7), z + 0.01, ink(0x404247, 1.0, 0.7));
    m.line(&[(c - 31.0 + 1.5, 127.5), (c + 31.0 - 1.5, 127.5)], z + 0.01, ink(0x3A3C41, 1.0, 0.5));
    // Đường cắt chéo ở hai góc trước.
    for f in [|x: f32| x, mirror as fn(f32) -> f32] {
        m.line(&[(f(X0 + 1.2), Y1 - 24.0), (f(X0 + 10.0), Y1 - 15.0), (f(X0 + 10.0), Y1 - 1.2)], z, ink(0x3A3C41, 1.0, 0.7));
    }
}

/// Một phím: thân vát nhẹ, viền sáng đỏ mờ dưới chân, chữ nhỏ ở góc.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Plain, Game, Power }
fn key(m: &mut Model, x0: f32, y0: f32, x1: f32, y1: f32, label: &str, kind: Kind) {
    let (z0, z1) = (DECK + 0.08, DECK + 0.62);
    let b = 0.42;
    let glow = match kind { Kind::Plain => ink(RED, 1.1, 0.26), _ => ink(HOT, 1.4, 0.8) };
    m.closed(&rect(x0 - 0.3, y0 - 0.3, x1 + 0.3, y1 + 0.3), DECK + 0.03, glow);
    let (side, top_edge) = match kind { Kind::Plain => (SKIRT, edge(0.3)), Kind::Game => (0x7A1C26, ink(HOT, 1.0, 0.75)), Kind::Power => (0x7A1C26, ink(HOT, 1.2, 0.9)) };
    m.taper(&rect(x0, y0, x1, y1), &rect(x0 + b, y0 + b * 0.7, x1 - b, y1 - b * 1.3), z0, z1, side, KEY, top_edge);
    let (lx, ly) = (x0 + b + 0.7, y0 + b + 0.6);
    let color = if kind == Kind::Plain { LEGEND } else { HOT };
    match label {
        "" => {}
        "<" | ">" | "^" | "v" => {
            let (cx, cy, s) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.9);
            let pts = match label { "<" => [(cx + s, cy - s), (cx - s, cy), (cx + s, cy + s)], ">" => [(cx - s, cy - s), (cx + s, cy), (cx - s, cy + s)], "^" => [(cx - s, cy + s * 0.6), (cx, cy - s * 0.6), (cx + s, cy + s * 0.6)], _ => [(cx - s, cy - s * 0.6), (cx, cy + s * 0.6), (cx + s, cy - s * 0.6)] };
            m.line(&pts, z1 + 0.01, ink(color, 1.0, 0.9));
        }
        "PWR" => {
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let arc: Vec<P> = (0..=10).map(|i| { let a = (-60.0 - i as f32 * 30.0f32).to_radians(); (cx + 1.1 * a.cos(), cy - 1.1 * a.sin()) }).collect();
            m.line(&arc, z1 + 0.01, ink(HOT, 1.1, 1.0));
            m.line(&[(cx, cy - 1.5), (cx, cy - 0.2)], z1 + 0.01, ink(HOT, 1.1, 1.0));
        }
        s if s.chars().count() == 1 => m.text(s, (lx, ly), 1.7, 0.0, z1 + 0.01, ink(color, 1.0, 0.95)),
        s => m.text(s, (lx, ly), 1.05, 0.0, z1 + 0.01, ink(color, 0.9, 0.85)),
    }
}

/// Bàn phím không có cụm số: hàng F thấp, phím mũi tên dồn ở góc phải dưới cạnh PgUp/PgDn.
fn keyboard(m: &mut Model) {
    m.group(Group::Board);
    let g = 0.75;
    let row = |m: &mut Model, y0: f32, y1: f32, keys: &[(f32, &str)]| {
        let mut x = KX;
        for &(w, label) in keys {
            let kind = match label { "W" | "A" | "S" | "D" => Kind::Game, "PWR" => Kind::Power, _ => Kind::Plain };
            key(m, x + g, y0 + g, x + w * U - g, y1 - g, label, kind);
            x += w * U;
        }
    };
    let fns: Vec<(f32, String)> = ["ESC".to_string()].into_iter().chain((1..=12).map(|i| format!("F{i}"))).chain(["DEL".into(), "PWR".into()]).map(|s| (1.0, s)).collect();
    let fns: Vec<(f32, &str)> = fns.iter().map(|(w, s)| (*w, s.as_str())).collect();
    row(m, KY, KY + FN_ROW, &fns);
    let y = |r: usize| KY + FN_ROW + r as f32 * U;
    let one = |s: &'static str| s.split(' ').map(|k| (1.0, k)).collect::<Vec<_>>();
    let mut r1 = one("` 1 2 3 4 5 6 7 8 9 0 - =");
    r1.push((2.0, "BKSP"));
    row(m, y(0), y(1), &r1);
    let mut r2 = vec![(1.5, "TAB")];
    r2.extend(one("Q W E R T Y U I O P [ ]"));
    r2.push((1.5, "\\"));
    row(m, y(1), y(2), &r2);
    let mut r3 = vec![(1.75, "CAPS")];
    r3.extend(one("A S D F G H J K L ; '"));
    r3.push((2.25, "ENTER"));
    row(m, y(2), y(3), &r3);
    let mut r4 = vec![(2.25, "SHIFT")];
    r4.extend(one("Z X C V B N M , . /"));
    r4.push((2.75, "SHIFT"));
    row(m, y(3), y(4), &r4);
    row(m, y(4), y(5), &[(1.0, "CTRL"), (1.0, "FN"), (1.0, ""), (1.0, "ALT"), (5.0, ""), (1.0, "ALT"), (1.0, "CTRL")]);
    // Cụm góc phải dưới: PgUp/PgDn chồng nhau, mũi tên trái, lên/xuống chồng nhau, mũi tên phải.
    let (top, mid, bottom) = (y(4) + g, (y(4) + y(5)) / 2.0, y(5) - g);
    let x = KX + 11.0 * U;
    key(m, x + g, top, x + U - g, mid - 0.3, "PGUP", Kind::Plain);
    key(m, x + g, mid + 0.3, x + U - g, bottom, "PGDN", Kind::Plain);
    key(m, x + U + g, top, x + 2.0 * U - g, bottom, "<", Kind::Plain);
    key(m, x + 2.0 * U + g, top, x + 3.0 * U - g, mid - 0.3, "^", Kind::Plain);
    key(m, x + 2.0 * U + g, mid + 0.3, x + 3.0 * U - g, bottom, "v", Kind::Plain);
    key(m, x + 3.0 * U + g, top, x + 4.0 * U - g, bottom, ">", Kind::Plain);
}

/// Mặt đáy: chân cao su, cửa hút gió, ốc, đường gân của tấm nhựa mờ.
fn under(m: &mut Model) {
    m.group(Group::Back);
    let z = -0.03;
    for (y0, y1) in [(Y0 + 4.0, Y0 + 8.0), (Y1 - 8.0, Y1 - 4.0)] {
        for f in [|x: f32| x, mirror as fn(f32) -> f32] {
            let (a, b) = (f(X0 + 6.0), f(X0 + 40.0));
            m.block(&chamfer(a.min(b), y0, a.max(b), y1, 1.2), FOOT, 0.0, RUBBER, edge(0.35));
        }
    }
    // Cửa hút gió hình chữ V.
    let (l, r, top) = (X0 + 30.0, X0 + 90.0, 82.0);
    for k in 0..8 {
        let y = top + k as f32 * 4.3;
        let c = (l + r) / 2.0;
        m.face(&[(l, y), (c, y + 15.0), (c, y + 16.6), (l, y + 1.6)], z, HOLE, 1.0);
        m.face(&[(c, y + 15.0), (r, y), (r, y + 1.6), (c, y + 16.6)], z, HOLE, 1.0);
    }
    m.closed(&[(l - 2.0, top - 2.0), (r + 2.0, top - 2.0), (r + 2.0, top + 34.0), ((l + r) / 2.0, top + 51.0), (l - 2.0, top + 34.0)], z, edge(0.3));
    // Cửa hút gió lớn bên phải, khe xiên.
    let (a, b, y0, y1) = (X0 + 98.0, X1 - 6.0, 76.0, 131.0);
    for i in 0..22 {
        let x = a + 1.0 + i as f32 * 2.65;
        if x + 9.6 > b { break }
        m.face(&[(x, y1 - 1.0), (x + 1.2, y1 - 1.0), (x + 9.2, y0 + 1.0), (x + 8.0, y0 + 1.0)], z, HOLE, 1.0);
    }
    m.closed(&chamfer(a - 1.0, y0 - 1.0, b + 1.0, y1 + 1.0, 4.0), z, edge(0.3));
    // Khe nhỏ ở hai góc sau.
    for f in [|x: f32| x, mirror as fn(f32) -> f32] {
        for i in 0..7 {
            let y = Y0 + 14.0 + i as f32 * 3.4;
            let (a, b) = (f(X0 + 3.5), f(X0 + 14.0));
            m.face(&[(a, y), (b, y - 1.5), (b, y - 0.4), (a, y + 1.1)], z, HOLE, 1.0);
        }
    }
    // Đường gân bên trong tấm đáy.
    let rib = ink(0x4E5258, 1.0, 0.55);
    m.closed(&chamfer(X0 + 20.0, Y0 + 11.0, X1 - 20.0, Y0 + 52.0, 5.0), z, rib);
    m.line(&[(X0 + 2.5, 72.0), (X0 + 26.0, 72.0), (X0 + 30.0, 68.0), (X1 - 30.0, 68.0), (X1 - 26.0, 72.0), (X1 - 2.5, 72.0)], z, rib);
    m.line(&[(X0 + 94.0, 72.0), (X0 + 94.0, 134.0)], z, rib);
    m.line(&[(X0 + 22.0, 78.0), (X0 + 22.0, 120.0), (X0 + 14.0, 128.0), (X0 + 3.0, 128.0)], z, rib);
    m.line(&[(MIDDLE.0 - 30.0, Y0 + 30.0), (MIDDLE.0 + 30.0, Y0 + 30.0)], z, rib);
    for x in [-1.0, 1.0] {
        m.line(&[(MIDDLE.0 + x * 30.0, Y0 + 30.0), (MIDDLE.0 + x * 42.0, Y0 + 18.0), (MIDDLE.0 + x * 58.0, Y0 + 18.0)], z, rib);
    }
    // Ốc.
    let screws = [(X0 + 5.0, Y0 + 11.0), (X1 - 5.0, Y0 + 11.0), (X0 + 5.0, 70.0), (X1 - 5.0, 70.0), (X0 + 40.0, 74.0), (X1 - 40.0, 74.0),
        (X0 + 5.0, Y1 - 11.0), (X1 - 5.0, Y1 - 11.0), (MIDDLE.0, Y1 - 6.0), (MIDDLE.0 - 40.0, Y0 + 5.0), (MIDDLE.0 + 40.0, Y0 + 5.0)];
    for c in screws {
        m.face(&ring(c, 1.7, 14), z, 0x55585E, 1.0);
        m.face(&ring(c, 1.1, 12), z - 0.01, 0x1B1C1F, 1.0);
        m.line(&[(c.0 - 0.7, c.1), (c.0 + 0.7, c.1)], z - 0.02, ink(0x8A8C90, 1.0, 0.8));
        m.line(&[(c.0, c.1 - 0.7), (c.0, c.1 + 0.7)], z - 0.02, ink(0x8A8C90, 1.0, 0.8));
    }
}

/// Nắp: mặt lưng có mép vát, hai khối bản lề, gờ webcam nhô lên trên mép.
fn lid(m: &mut Model) {
    m.group(Group::Lid);
    let shape = [(X0 + 0.4, HINGE.0), (X1 - 0.4, HINGE.0), (X1 - 0.4, FRONT - 2.5), (X1 - 2.9, FRONT), (X0 + 2.9, FRONT), (X0 + 0.4, FRONT - 2.5)];
    m.block(&shape, SCREEN, COVER - 0.7, LID, edge(0.5));
    let top = inset(&shape, 0.9);
    m.taper(&shape, &top, COVER - 0.7, COVER, LID, fade((X0, HINGE.0), (X1 - 30.0, FRONT), 0x18191C, 0x292B2F), edge(0.55));
    // Mặt lưng: viền trong mảnh và vết cắt chéo ở góc.
    let z = COVER + 0.01;
    m.closed(&inset(&shape, 5.0), z, ink(0x3A3C41, 1.0, 0.6));
    m.line(&[(X1 - 22.0, FRONT - 0.9), (X1 - 0.9, FRONT - 22.0)], z, ink(0x3A3C41, 1.0, 0.8));
    // Hai miếng nhựa mờ ở góc sau của nắp, như hai khối góc của thân.
    for f in [|x: f32| x, mirror as fn(f32) -> f32] {
        let piece = [(f(X0 + 1.3), HINGE.0 + 0.9), (f(X0 + CORNER), HINGE.0 + 0.9), (f(X0 + CORNER), HINGE.0 + 5.0), (f(X0 + CORNER - 6.0), HINGE.0 + 11.0), (f(X0 + 1.3), HINGE.0 + 11.0)];
        m.face(&piece, z, SMOKE, 1.0);
        m.closed(&piece, z + 0.01, edge(0.45));
        m.closed(&inset(&piece, 1.2), z + 0.01, ink(RIB, 1.0, 0.45));
        m.line(&[(f(X0 + CORNER), HINGE.0 + 5.0), (f(X0 + CORNER + 30.0), HINGE.0 + 5.0)], z, ink(0x3A3C41, 1.0, 0.8));
    }
    for x in [X0 + 5.0, X0 + 8.6] {
        m.face(&ring((x, HINGE.0 + 3.6), 1.0, 12), z + 0.02, 0x45484D, 1.0);
        m.face(&ring((x, HINGE.0 + 3.6), 0.55, 10), z + 0.03, 0x76787D, 1.0);
    }
    m.line(&[(MIDDLE.0 - 18.0, HINGE.0 + 3.0), (MIDDLE.0 + 18.0, HINGE.0 + 3.0)], z, ink(RED, 1.0, 0.55));
    for x in HINGES {
        m.block(&rect(x, HINGE.0 - 2.2, x + 11.0, HINGE.0 + 6.0), HINGE.1 - 1.85, HINGE.1 + 0.85, 0x121214, edge(0.45));
    }
    // Gờ webcam.
    let c = MIDDLE.0;
    let bump = [(c - 38.0, FRONT - 1.0), (c + 38.0, FRONT - 1.0), (c + 35.0, FRONT + 2.6), (c - 35.0, FRONT + 2.6)];
    m.block(&bump, SCREEN, COVER - 0.4, SMOKE, edge(0.55));
    m.line(&[(c - 33.0, FRONT + 1.8), (c + 33.0, FRONT + 1.8)], COVER - 0.39, ink(RIB, 1.0, 0.45));
    let zs = SCREEN - 0.02;
    for (p, r, color) in [((c, FRONT + 0.9), 0.95, 0x34363A), ((c, FRONT + 0.9), 0.55, 0x020203), ((c - 6.0, FRONT + 0.9), 0.45, 0x1A1B1E), ((c + 5.0, FRONT + 0.9), 0.3, 0x5A1018)] {
        m.decal3(&ring(p, r, 14).iter().map(|q| [q.0, q.1, zs]).collect::<Vec<_>>(), color, 1.0);
    }
    for i in 0..8 {
        let x = c + 16.0 + i as f32 * 1.6;
        m.line3(&[[x, FRONT + 2.63, SCREEN + 0.6], [x, FRONT + 2.63, COVER - 1.0]], ink(HOLE, 1.2, 0.9));
    }
}

/// Màn hình trong nắp: viền đen, viền dưới dày, vài nét giao diện nhạt.
pub(crate) fn screen(m: &mut Model) {
    m.group(Group::Lid);
    let z = SCREEN - 0.02;
    let shape = [(X0 + 0.7, HINGE.0 + 0.3), (X1 - 0.7, HINGE.0 + 0.3), (X1 - 0.7, FRONT - 2.6), (X1 - 3.0, FRONT - 0.3), (X0 + 3.0, FRONT - 0.3), (X0 + 0.7, FRONT - 2.6)];
    let flat = |p: &[P], z: f32| p.iter().map(|q| [q.0, q.1, z]).collect::<Vec<_>>();
    m.decal3(&flat(&shape, z), BEZEL, 1.0);
    let glass = rect(SX[0], SY[0], SX[1], SY[1]);
    m.decal3(&flat(&glass, z), GLASS, 1.0);
    m.line3(&flat(&[glass[0], glass[1], glass[2], glass[3], glass[0]], z - 0.01), ink(0x3A3C41, 1.0, 0.6));
    // Đệm cao su mảnh quanh viền.
    m.line3(&flat(&[(X0 + 2.2, FRONT - 1.8), (X1 - 2.2, FRONT - 1.8)], z - 0.01), ink(0x232427, 1.4, 1.0));
    let ui = |u: f32, v: f32| [SX[0] + u, SY[1] - v, z - 0.02];
    let w = SX[1] - SX[0];
    m.line3(&[ui(6.0, 8.0), ui(w - 6.0, 8.0)], ink(DIM, 1.0, 1.0));
    m.text_under("FAN", (SX[0] + 6.0, SY[1] - 3.0), 2.6, z - 0.02, ink(0x5A5C62, 1.0, 1.0));
    for i in 0..3 { m.line3(&[ui(w - 22.0 + i as f32 * 5.5, 5.5), ui(w - 19.0 + i as f32 * 5.5, 5.5)], ink(0x4A4C52, 1.6, 1.0)) }
}

/// Số liệu thật trên màn hình: nhiệt độ CPU ở giữa, dưới là mức dùng CPU, VGA và RAM (%), NaN là không đọc được.
pub fn readout(cpu: &str, usage: [f32; 3]) -> Model {
    let mut m = Model::default();
    m.group(Group::LidCpu);
    let z = SCREEN - 0.06;
    let (big, label, unit) = (30.0, 6.0, 9.0);
    let wide = text_width(cpu, big);
    let all = wide + 2.5 + text_width("°C", unit);
    let x = MIDDLE.0 - all / 2.0;
    let top = SY[1] - ((SY[1] - SY[0]) - 34.0 - (label + 3.5 + big)) / 2.0 - 12.0;
    m.text_under("CPU", (MIDDLE.0 - text_width("CPU", label) / 2.0, top), label, z, ink(0xB8B8B8, 1.6, 1.0));
    let y = top - label - 3.5;
    m.text_under(cpu, (x, y), big, z, ink(0xFFFFFF, 3.2, 1.0));
    m.text_under("°C", (x + wide + 2.5, y), unit, z, ink(0xFFFFFF, 1.8, 1.0));
    m.group(Group::Lid);
    let (gap, side, low) = (8.0, 8.0, SY[0] + 9.0);
    let each = (SX[1] - SX[0] - 2.0 * side - 2.0 * gap) / 3.0;
    for (i, (name, v)) in ["CPU", "VGA", "RAM"].into_iter().zip(usage).enumerate() {
        let x = SX[0] + side + i as f32 * (each + gap);
        let text = if v.is_finite() { format!("{v:.0}%") } else { "--".into() };
        m.text_under(name, (x, low + 7.5), 4.2, z, ink(0x8A8C92, 1.2, 1.0));
        m.text_under(&text, (x + each - text_width(&text, 4.2), low + 7.5), 4.2, z, ink(0xE0E0E0, 1.2, 1.0));
        m.line3(&[[x, low, z], [x + each, low, z]], ink(DIM, 2.0, 1.0));
        if v > 0.5 { m.line3(&[[x, low, z - 0.01], [x + each * (v / 100.0).min(1.0), low, z - 0.01]], ink(RED, 2.0, 1.0)) }
    }
    m
}

/// Màn hình có quay về phía người xem đủ rõ để viết nhiệt độ lên không (nhìn xiên quá thì chữ dồn thành vệt).
pub fn facing(cam: &Camera, lid: f32) -> bool {
    let q = rect(SX[0], SY[0], SX[1], SY[1]).map(|p| cam.project(swing([p.0, p.1, SCREEN], lid)));
    let turn: f32 = (0..4).map(|i| { let (a, b) = (q[i], q[(i + 1) % 4]); a.0 * b.1 - b.0 * a.1 }).sum();
    -turn / 2.0 > 0.2 * (SX[1] - SX[0]) * (SY[1] - SY[0]) * cam.scale * cam.scale
}

/// Các điểm ngoài cùng ở góc nắp `lid`, để thu phóng khung nhìn.
pub fn hull(lid: f32) -> Vec<[f32; 3]> {
    let corners = |x: [f32; 2], y: [f32; 2], z: [f32; 2]| (0..8).map(move |i| [x[i & 1], y[i >> 1 & 1], z[i >> 2]]);
    let base = corners([X0, X1], [Y0, Y1], [FOOT, DECK + 0.7]);
    let cover = corners([X0, X1], [HINGE.0 - 2.2, FRONT + 2.6], [HINGE.1 - 1.85, HINGE.1 + 1.85]).map(|p| swing(p, lid));
    base.chain(cover).collect()
}

/// Độ cao mặt trên của thân máy tại (x, y), để thử nắp không cắm vào thân.
#[cfg(test)]
fn ground(x: f32, y: f32) -> f32 {
    let keys = (KX..=KX + 15.0 * U).contains(&x) && (KY..=KY + FN_ROW + 5.0 * U).contains(&y);
    if !(X0..=X1).contains(&x) || !(Y0..=Y1).contains(&y) { f32::MIN }
    else if keys { DECK + 0.63 }
    else if y >= REAR || x <= X0 + CORNER || x >= X1 - CORNER { DECK + 0.03 }
    else { BAND + 0.03 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lid_points(m: &Model, lid: f32) -> Vec<[f32; 3]> {
        m.points(lid).into_iter().filter(|(_, g)| matches!(g, Group::Lid | Group::LidCpu)).map(|(p, _)| p).collect()
    }

    #[test]
    fn closed_lid_rests_above_the_keys() {
        let m = build();
        let pts: Vec<([f32; 3], Group)> = m.points(0.0).into_iter().chain(readout("100", [100.0, 0.0, f32::NAN]).points(0.0)).collect();
        let over = |p: &[f32; 3]| (KX - 2.0..=KX + 15.0 * U + 2.0).contains(&p[0]) && (KY - 2.0..=KY + FN_ROW + 5.0 * U + 2.0).contains(&p[1]);
        let lid = |g: &Group| matches!(g, Group::Lid | Group::LidCpu);
        let low = pts.iter().filter(|(p, g)| lid(g) && over(p)).map(|(p, _)| p[2]).fold(f32::MAX, f32::min);
        let keys = pts.iter().filter(|(p, g)| !lid(g) && over(p)).map(|(p, _)| p[2]).fold(f32::MIN, f32::max);
        assert!(low > keys + 0.15, "nắp {low}, phím {keys}");
        assert!(keys > DECK + 0.4);
    }

    #[test]
    fn lid_never_cuts_into_the_body() {
        let m = build();
        let mut lid = 0.0;
        while lid <= OPEN + 0.01 {
            for p in lid_points(&m, lid) {
                assert!(p[2] > ground(p[0], p[1]) + 0.1, "nắp {lid}°: {p:?} chạm thân ({})", ground(p[0], p[1]));
            }
            lid += 2.0;
        }
        let open = lid_points(&m, OPEN);
        assert!(open.iter().all(|p| p[1] < REAR + 4.0 || p[2] > DECK + 10.0), "nắp mở vẫn nằm trên mặt phím");
    }

    #[test]
    fn hull_holds_every_point() {
        let m = build();
        let r = readout("100", [100.0, 0.0, f32::NAN]);
        for lid in [0.0, 25.0, 60.0, 90.0, OPEN] {
            let h = hull(lid);
            let pts: Vec<[f32; 3]> = m.points(lid).into_iter().chain(r.points(lid)).map(|(p, _)| p).collect();
            for i in 0..400 {
                let (a, b) = (i as f32 * 2.399, (i as f32 / 400.0 * 2.0 - 1.0).acos());
                let d = [b.sin() * a.cos(), b.sin() * a.sin(), b.cos()];
                let dot = |p: &[f32; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
                let far = h.iter().map(dot).fold(f32::MIN, f32::max);
                assert!(pts.iter().all(|p| dot(p) <= far + 0.01), "nắp {lid}°, hướng {d:?}");
            }
        }
        let (a, b) = (hull(30.0), hull(30.5));
        assert!(a.iter().zip(&b).all(|(p, q)| (0..3).all(|i| (p[i] - q[i]).abs() < 1.0)));
    }

    #[test]
    fn readout_fits_the_screen() {
        for s in ["5", "69", "100", "--"] {
            for (p, _) in readout(s, [100.0; 3]).points(0.0) {
                assert!(p[0] > SX[0] + 2.0 && p[0] < SX[1] - 2.0 && p[1] > SY[0] + 2.0 && p[1] < SY[1] - 2.0, "{s}: {p:?}");
            }
        }
    }

    #[test]
    fn only_the_lid_moves() {
        let m = build();
        let (a, b) = (m.points(0.0), m.points(OPEN));
        assert_eq!(a.len(), b.len());
        let mut moved = 0;
        for ((p, g), (q, _)) in a.iter().zip(&b) {
            if matches!(g, Group::Lid | Group::LidCpu) { moved += (p != q) as usize } else { assert_eq!(p, q, "{g:?}") }
        }
        assert!(moved > 100);
    }

    #[test]
    fn readout_only_when_the_screen_faces_us() {
        let cam = |(_, turn, pitch, lid): (&str, f32, f32, f32)| (Camera::new(0.0, pitch, (0.0, 0.0), 3.0).spun(turn), lid);
        let seen = |(c, lid): (Camera, f32)| facing(&c, lid);
        assert!(seen(cam(ANGLES[0])) && seen(cam(ANGLES[1])));
        assert!(!seen(cam(ANGLES[2])) && !seen(cam(ANGLES[3])));
        assert!(!seen(cam(("", 90.0, 85.0, OPEN))) && !seen(cam(("", -90.0, 85.0, OPEN))));
    }
}
