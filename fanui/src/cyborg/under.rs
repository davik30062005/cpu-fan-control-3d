//! Mặt đáy theo ảnh máy thật: trên ảnh, phía trên là mép trước; `off` tính từ cạnh trái của người dùng.
use super::*;

/// Lớp dán và lớp nét sát dưới đáy.
const Z: f32 = -0.03;
const ZL: f32 = -0.06;
/// Cao su chân máy, đồng sau lưới, nền nhãn.
const FOOTPAD: u32 = 0x34475C;
const COPPER: u32 = 0x7A4A2E;
const PAPER: u32 = 0x50545A;

fn at(off: f32, y: f32) -> P { (X0 + off, y) }
fn poly(p: &[P]) -> Vec<P> { p.iter().map(|q| at(q.0, q.1)).collect() }
fn dot(c: P, r: f32, n: usize) -> Vec<P> { circle(c, r, n) }

/// Đoạn x mà đường ngang `y` nằm trong đa giác lồi.
fn span(p: &[P], y: f32) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        if (a.1 - y) * (b.1 - y) <= 0.0 && (b.1 - a.1).abs() > 1e-4 {
            let x = a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1);
            (lo, hi) = (lo.min(x), hi.max(x));
        }
    }
    (hi > lo).then_some((lo, hi))
}

/// Dải ngang từ y0 đến y1, cắt theo đa giác và thụt vào `pad` ở hai đầu.
fn strip(m: &mut Model, p: &[P], y0: f32, y1: f32, pad: f32, color: u32) {
    if let (Some(a), Some(b)) = (span(p, y0), span(p, y1)) {
        m.face(&[(a.0 + pad, y0), (a.1 - pad, y0), (b.1 - pad, y1), (b.0 + pad, y1)], Z, color, 1.0);
    }
}

/// Khe xiên: đầu dưới (y0) lệch `lean` so với đầu trên (y1).
fn slits(m: &mut Model, off: f32, n: usize, step: f32, width: f32, y0: f32, y1: f32, lean: f32) {
    for i in 0..n {
        let x = X0 + off + i as f32 * step;
        m.face(&[(x + lean, y0), (x + lean + width, y0), (x + width, y1), (x, y1)], Z, HOLE, 1.0);
    }
}

pub(super) fn draw(m: &mut Model) {
    m.group(Group::Back);
    feet(m);
    ribs(m);
    honeycomb(m);
    labels(m);
    fan_grille(m);
    copper(m);
    vents(m);
    screws(m);
}

fn feet(m: &mut Model) {
    let feet: [&[P]; 4] = [
        &[(6.5, 135.5), (38.0, 135.5), (38.0, 140.0), (6.5, 140.0)],
        &[(132.0, 135.5), (163.5, 135.5), (163.5, 140.0), (132.0, 140.0)],
        &[(1.5, 46.0), (7.6, 46.0), (19.0, 21.0), (1.5, 21.0)],
        &[(128.0, 23.0), (166.0, 23.0), (166.0, 17.0), (131.5, 17.0)],
    ];
    for f in feet {
        let top = poly(f);
        let base = inset(&top, 0.7);
        m.taper(&base, &top, FOOT, 0.0, FOOTPAD, FOOTPAD, edge(0.4));
    }
}

/// Đường bậc, gân chìm và gờ giữa của tấm đáy.
fn ribs(m: &mut Model) {
    let step = [(0.0, 96.5), (85.0, 96.5), (88.0, 98.5), (170.0, 98.5)];
    m.line(&poly(&step), ZL, edge(0.55));
    m.line(&poly(&step.map(|p| (p.0, p.1 - 1.3))), ZL, ink(VEIN, 1.0, 0.5));
    let rib = ink(VEIN, 1.0, 0.32);
    let paths: [&[P]; 7] = [
        // Gờ quanh quạt trái và hai góc.
        &[(5.0, 92.0), (5.0, 80.0), (52.0, 80.5), (68.5, 43.0), (68.5, 33.0), (80.0, 24.0), (90.0, 24.0)],
        &[(5.0, 78.0), (5.0, 50.0), (21.0, 17.0), (86.0, 17.0), (92.0, 20.0), (119.0, 20.0)],
        // Các nét chữ V chìm giữa máy.
        &[(62.0, 74.0), (70.0, 88.0), (77.0, 88.0), (69.0, 74.0), (62.0, 74.0)],
        &[(76.0, 74.0), (84.0, 88.0), (91.0, 88.0), (83.0, 74.0), (76.0, 74.0)],
        &[(148.0, 92.0), (165.0, 92.0)],
        &[(108.0, 96.0), (108.0, 82.0), (158.0, 82.0), (167.0, 66.0)],
        &[(152.0, 64.0), (164.0, 40.0), (164.0, 30.0)],
    ];
    for p in paths { m.line(&poly(p), ZL, rib) }
    // Hai ô vuông xiên và thanh gài.
    for x in [62.0, 77.0] {
        m.closed(&poly(&[(x + 1.5, 64.0), (x + 10.5, 64.0), (x + 9.0, 69.0), (x, 69.0)]), ZL, ink(VEIN, 1.0, 0.55));
    }
    for (x, y, w, h) in [(40.0, 93.2, 6.0, 1.6), (134.0, 93.2, 6.0, 1.6), (13.5, 99.5, 2.6, 8.5), (153.5, 104.0, 2.6, 6.5)] {
        let r = rect(X0 + x, y, X0 + x + w, y + h);
        m.face(&r, Z, HOLE, 0.85);
        m.closed(&r, ZL, edge(0.25));
    }
    // Khuyết ở mép trước.
    let lip = poly(&[(75.0, 137.3), (99.0, 137.3), (96.0, 139.6), (72.0, 139.6)]);
    m.face(&lip, Z, HOLE, 1.0);
    m.closed(&lip, ZL, edge(0.3));
}

/// Nhãn: (off0, y0, off1, y1).
const LABELS: [[f32; 4]; 4] = [[57.0, 123.5, 109.0, 132.5], [64.0, 116.0, 107.0, 121.5], [34.0, 107.0, 62.0, 117.5], [38.0, 97.5, 62.0, 106.0]];

/// Viền lục giác in chìm; bỏ cạnh nằm dưới nhãn.
fn honeycomb(m: &mut Model) {
    let (r, w) = (3.0, 3.0 * 3f32.sqrt() + 0.5);
    for row in 0..6 {
        let y = 103.0 + row as f32 * 4.95;
        for col in 0..22 {
            let x = 36.5 + col as f32 * w + (row % 2) as f32 * w / 2.0;
            // Rìa hai bên lởm chởm như trên máy.
            if x > 142.0 || (x > 128.0 && (row + col) % 4 == 0) { continue }
            let c = at(x, y);
            let h: Vec<P> = (0..6).map(|i| { let a = (i as f32 * 60.0 + 30.0).to_radians(); (c.0 + r * a.cos(), c.1 + r * a.sin()) }).collect();
            for i in 0..6 {
                let (a, b) = (h[i], h[(i + 1) % 6]);
                let (mx, my) = ((a.0 + b.0) / 2.0 - X0, (a.1 + b.1) / 2.0);
                if LABELS.iter().any(|l| mx > l[0] - 1.5 && mx < l[2] + 1.5 && my > l[1] - 1.0 && my < l[3] + 1.0) { continue }
                m.line(&[a, b], ZL, ink(0x8C9AA8, 1.0, 0.3));
            }
        }
    }
}

/// Chữ giả trên nhãn: mấy gạch ngắn, không chép nội dung thật.
fn scribble(m: &mut Model, off0: f32, off1: f32, ys: &[f32], color: u32) {
    for (i, &y) in ys.iter().enumerate() {
        m.line(&[at(off0 + (i % 3) as f32 * 2.5, y), at(off1, y)], ZL, ink(color, 1.0, 0.6));
    }
}

fn labels(m: &mut Model) {
    for (i, l) in LABELS.iter().enumerate() {
        let r = rect(X0 + l[0], l[1], X0 + l[2], l[3]);
        m.face(&r, Z, [0xB8BABD, 0x0A0A0B, PAPER, 0x0A0A0B][i], 1.0);
        m.closed(&r, ZL, edge(0.4));
    }
    // Nhãn cảnh báo: chữ quay đầu về phía sau máy như nhãn thật.
    let black = ink(0x101010, 1.6, 1.0);
    m.text_behind("WARNING", at(100.0, 126.4), 3.0, ZL, black);
    m.closed(&poly(&[(104.5, 125.8), (102.0, 130.2), (107.0, 130.2)]), ZL, black);
    m.line(&[at(104.5, 127.2), at(104.5, 129.0)], ZL, black);
    m.line(&[at(81.0, 124.3), at(81.0, 131.7)], ZL, black);
    scribble(m, 59.0, 79.0, &[125.6, 128.0, 130.4], 0x101010);
    // Nhãn mã máy: chỉ mã vạch giả.
    for k in 0..16 {
        let x = 90.0 + k as f32 * 0.8;
        m.line(&[at(x, 117.0), at(x, 119.4)], ZL, ink(0xC9CDD3, if k % 3 == 0 { 1.8 } else { 1.0 }, 0.8));
    }
    m.face(&rect(X0 + 65.5, 117.0, X0 + 69.0, 120.5), Z, PAPER, 1.0);
    scribble(m, 71.0, 105.0, &[120.3], LEGEND);
    scribble(m, 36.0, 60.0, &[108.8, 110.9, 113.0, 115.1], LEGEND);
    scribble(m, 40.0, 60.0, &[99.3, 101.4, 103.5], 0x80848A);
}

/// Cửa gió trái: khe ngang có gân chéo cắt qua, thấy quạt tròn phía sau.
fn fan_grille(m: &mut Model) {
    let p = poly(&[(11.6, 77.5), (49.0, 77.8), (65.5, 41.0), (59.6, 36.7), (23.0, 36.7), (7.4, 68.6)]);
    let c = at(36.6, 54.0);
    // Gân: đoạn thẳng từ (off, y) đến (off, y).
    let bars: [[f32; 4]; 4] = [[17.0, 78.0, 17.0, 58.0], [33.0, 78.0, 50.0, 64.0], [50.0, 64.0, 50.0, 36.0], [17.0, 58.0, 27.0, 36.0]];
    let kind = |x: f32, y: f32| -> u8 {
        for b in bars {
            let t = (y - b[1]) / (b[3] - b[1]);
            if (0.0..=1.0).contains(&t) && (x - X0 - (b[0] + (b[2] - b[0]) * t)).abs() < 1.2 { return 0 }
        }
        let (dx, dy) = (x - c.0, y - c.1);
        let d = dx.hypot(dy);
        if d > 13.6 { 1 } else if d > 11.8 { 2 } else if d < 4.6 { 3 }
        else if (dy.atan2(dx) * 13.0 / std::f32::consts::TAU + d * 0.16).rem_euclid(1.0) < 0.45 { 4 } else { 1 }
    };
    let color = [HOLE, HOLE, 0x5C6672, 0x454E59, 0x343C46];
    let mut y = 38.3;
    while y < 76.5 {
        if let Some((a, b)) = span(&p, y + 0.6) {
            let (a, b) = (a + 1.3, b - 1.3);
            let n = ((b - a) / 0.4).max(1.0) as usize;
            let dx = (b - a) / n as f32;
            let (mut from, mut now) = (0, kind(a + dx * 0.5, y + 0.6));
            for i in 1..=n {
                let next = if i < n { kind(a + dx * (i as f32 + 0.5), y + 0.6) } else { 255 };
                if next == now { continue }
                if now != 0 {
                    let (l, r) = (a + dx * from as f32, a + dx * i as f32);
                    m.face(&rect(l, y, r, y + 1.25), Z, color[now as usize], 1.0);
                }
                (from, now) = (i, next);
            }
        }
        y += 2.3;
    }
    m.closed(&p, ZL, edge(0.3));

    m.closed(&dot(c, 2.0, 12), ZL, ink(VEIN, 1.0, 0.5));
    m.closed(&dot(c, 12.8, 32), ZL, ink(VEIN, 1.0, 0.28));
}

/// Hai cửa gió lộ lá đồng, khe ngang, và thanh chéo ở giữa.
fn copper(m: &mut Model) {
    let a = poly(&[(95.6, 66.8), (109.5, 47.7), (104.0, 32.0), (85.3, 32.0), (80.6, 40.8)]);
    let b = poly(&[(99.2, 71.2), (126.3, 71.2), (142.0, 40.8), (137.8, 32.6), (121.0, 32.6)]);
    for (p, y0, y1) in [(&a, 32.0, 66.8), (&b, 32.6, 71.2)] {
        m.face(p, Z, HOLE, 1.0);
        let mut y = y0 + 0.9;
        while y + 1.3 < y1 - 0.5 {
            strip(m, p, y, y + 1.3, 0.8, if y < (y0 + y1) / 2.0 { COPPER } else { 0x6A3F27 });
            y += 2.15;
        }
        m.closed(p, ZL, edge(0.4));
    }
    // Ống đồng thấp thoáng và gân đỡ.
    m.line(&poly(&[(106.0, 34.0), (92.0, 34.0), (92.0, 46.0), (99.0, 55.0)]), ZL, ink(0xA8683C, 1.6, 0.4));
    m.line(&poly(&[(131.0, 34.0), (131.0, 52.0), (120.0, 70.0)]), ZL, ink(HOLE, 2.0, 1.0));
    let rail = poly(&[(92.8, 73.5), (95.6, 73.5), (131.4, 16.3), (128.6, 16.3)]);
    m.face(&rail, Z, 0x222932, 1.0);
    m.closed(&rail, ZL, edge(0.4));
}

fn vents(m: &mut Model) {
    // Khe loa: mũi nhọn hướng vào trong.
    for i in 0..8 {
        let y = 119.7 + i as f32 * 1.65;
        let end = 17.0 - (i as f32 - 3.5).abs() * 1.5;
        for f in [|x: f32| x, |x: f32| 170.0 - x] {
            m.face(&rect(X0 + f(7.4).min(f(end)), y, X0 + f(7.4).max(f(end)), y + 0.95), Z, HOLE, 1.0);
        }
    }
    // Khe xiên phía trên lá đồng phải.
    slits(m, 107.0, 17, 1.75, 0.8, 72.5, 79.0, 3.0);
    slits(m, 137.5, 4, 2.9, 0.8, 69.0, 79.0, 5.5);
    // Hàng khe sát mép sau.
    slits(m, 23.0, 25, 1.75, 0.85, 26.0, 27.6, 0.5);
    slits(m, 33.0, 19, 1.75, 0.85, 28.6, 30.4, 0.5);
    slits(m, 124.5, 18, 1.75, 0.85, 26.0, 28.6, -1.0);
    slits(m, 145.0, 7, 1.75, 0.85, 29.8, 33.0, -1.2);
    // Khe giữa hai cửa gió, đồng lấp ló bên trong.
    for i in 0..9 {
        let x = X0 + 65.0 + i as f32 * 1.8;
        let top = 36.0 + i as f32 * 1.1;
        m.face(&[(x, 31.5), (x + 0.9, 31.5), (x + 3.9, top), (x + 3.0, top)], Z, if i > 4 { COPPER } else { HOLE }, 1.0);
    }
    slits(m, 84.0, 9, 1.75, 0.85, 26.0, 29.6, 1.0);
}

fn screws(m: &mut Model) {
    for p in [(4.0, 136.5), (166.0, 136.5), (5.5, 87.3), (55.6, 90.0), (126.7, 90.0), (164.6, 87.3), (4.0, 24.3), (166.0, 26.0)] {
        let c = at(p.0, p.1);
        m.face(&dot(c, 2.1, 14), Z, HOLE, 1.0);
        m.closed(&dot(c, 2.1, 14), ZL, edge(0.4));
        m.face(&dot(c, 1.0, 10), Z, 0x4A4E55, 1.0);
        m.line(&[(c.0 - 0.6, c.1), (c.0 + 0.6, c.1)], ZL, ink(HOLE, 1.0, 1.0));
        m.line(&[(c.0, c.1 - 0.6), (c.0, c.1 + 0.6)], ZL, ink(HOLE, 1.0, 1.0));
    }
}
