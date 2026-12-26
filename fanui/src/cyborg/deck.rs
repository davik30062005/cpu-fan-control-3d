use super::*;

/// Độ cao dải giữa phía sau.
const STRIP: f32 = 7.6;
/// Hoành độ tính từ mép trái thân máy.
fn off(a: f32) -> f32 { X0 + a }

/// Hình chiếu thân máy: góc sau vát 4, góc trước vát 2.
fn outline() -> [P; 8] {
    [(X0 + 4.0, Y0), (X1 - 4.0, Y0), (X1, Y0 + 4.0), (X1, Y1 - 2.0), (X1 - 2.0, Y1), (X0 + 2.0, Y1), (X0, Y1 - 2.0), (X0, Y0 + 4.0)]
}

pub(super) fn draw(m: &mut Model) {
    m.group(Group::Board);
    body(m);
    surface(m);
    keyboard(m);
    touchpad(m);
    stickers(m);
}

/// Viền nhựa khói, mặt phím đen, hai góc sau và dải giữa.
fn body(m: &mut Model) {
    m.block(&outline(), 0.0, BAND, HAZE, edge(0.5));
    let i = 0.6;
    let low = [(X0, REAR), (X1, REAR), (X1, Y1 - 2.0), (X1 - 2.0, Y1), (X0 + 2.0, Y1), (X0, Y1 - 2.0)];
    let top = [(X0 + i, REAR), (X1 - i, REAR), (X1 - i, Y1 - 2.0 - i * 0.4), (X1 - 2.0 - i * 0.4, Y1 - i), (X0 + 2.0 + i * 0.4, Y1 - i), (X0 + i, Y1 - 2.0 - i * 0.4)];
    m.taper(&low, &top, BAND, DECK, SHELL, fade((X0, REAR), (X1, Y1), 0x1A1B1E, 0x25272B), edge(0.6));
    let z = BAND + 0.02;
    for (a, b) in [(off(0.0), off(3.5)), (X1 - 3.5, X1)] {
        m.block(&rect(a, 17.5, b, REAR), BAND, DECK, SHELL, edge(0.5));
    }
    // Hốc dưới khối bản lề.
    for (a, b) in [(off(3.5), off(17.5)), (X1 - 17.5, X1 - 3.5)] {
        let well = rect(a + 0.3, 17.8, b - 0.3, REAR - 0.3);
        m.face(&well, z, 0x17191D, 1.0);
        m.closed(&well, z + 0.01, ink(VEIN, 1.0, 0.45));
        m.line(&[(a + 2.0, 21.0), (a + 5.0, 19.5), (b - 2.0, 19.5)], z + 0.01, ink(VEIN, 1.0, 0.3));
    }
    // Khe giữa dải sau và mép mặt phím.
    let gap = rect(off(18.0), 23.0, off(152.0), REAR - 0.1);
    m.face(&gap, z, 0x151A1C, 1.0);
    m.line(&[(off(20.0), 24.4), (off(150.0), 24.4)], z + 0.01, ink(VEIN, 1.0, 0.3));
    m.block(&rect(off(18.0), Y0, off(152.0), 23.0), BAND, STRIP, 0x141518, edge(0.45));
    m.line(&[(off(52.0), Y0), (off(52.0), 16.0), (off(58.0), 22.0), (off(58.0), 23.0)], STRIP + 0.01, ink(LINE, 1.0, 0.4));
}

/// Gân nổi sau bàn phím và nếp gấp trước bàn phím.
fn surface(m: &mut Model) {
    let z = DECK + 0.01;
    let panel = [(off(52.0), REAR), (X1 - 18.0, REAR), (X1 - 18.0, 31.0), (off(58.0), 31.0)];
    m.face(&panel, z, 0x222429, 1.0);
    m.line(&[panel[0], panel[3], panel[2], (X1 - 14.0, 28.0)], z + 0.01, ink(LINE, 1.0, 0.45));
    m.line(&[(X0 + 0.8, 94.2), (X1 - 0.8, 94.2)], z, ink(LINE, 1.0, 0.3));
}

#[derive(Clone, Copy, PartialEq)]
enum Cap { Plain, Clear }

/// Một phím: bốn mặt bên vát, mặt trên, viền trên và quầng đỏ mờ dưới chân.
fn cap(m: &mut Model, x0: f32, y0: f32, x1: f32, y1: f32, kind: Cap) {
    let (z0, z1, b) = (DECK + 0.08, DECK + 0.62, 0.4);
    m.face(&rect(x0 - 0.45, y0 - 0.45, x1 + 0.45, y1 + 0.45), DECK + 0.02, RED, 0.1);
    let (low, top) = (rect(x0, y0, x1, y1), rect(x0 + b, y0 + b * 0.7, x1 - b, y1 - b * 1.3));
    let (side, fill, line) = match kind { Cap::Plain => (SKIRT, KEY, edge(0.3)), Cap::Clear => (0x53626F, CLEAR, ink(0xB9C8D6, 1.0, 0.8)) };
    let out = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
    for i in 0..4 {
        let (p, q, c, d) = (low[i], low[(i + 1) % 4], top[(i + 1) % 4], top[i]);
        m.solid(&[[p.0, p.1, z0], [q.0, q.1, z0], [c.0, c.1, z1], [d.0, d.1, z1]], out[i], side);
    }
    m.solid(&top.map(|p| [p.0, p.1, z1]), [0.0, 0.0, 1.0], fill);
    m.closed(&top, z1, line);
}

/// Chữ trên mặt phím.
const TOP: f32 = DECK + 0.63;
fn legend() -> Ink { ink(LEGEND, 1.0, 0.9) }
/// Chữ canh giữa tại `c`.
fn word(m: &mut Model, s: &str, c: P, h: f32) {
    // Những dấu mà bộ chữ nét không có.
    let marks: &[[P; 2]] = match s {
        "=" => &[[(-0.8, -0.45), (0.8, -0.45)], [(-0.8, 0.45), (0.8, 0.45)]],
        "`" => &[[(-0.4, -1.0), (0.4, -0.2)]],
        "'" => &[[(0.2, -1.0), (-0.2, -0.1)]],
        ";" => &[[(0.0, -0.7), (0.0, -0.3)], [(0.1, 0.5), (-0.4, 1.2)]],
        "\\" => &[[(-0.7, -1.1), (0.7, 1.1)]],
        _ => &[],
    };
    for l in marks { stroke(m, c, l) }
    if !marks.is_empty() { return }
    m.text(s, (c.0 - text_width(s, h) / 2.0, c.1 - h / 2.0), h, 0.0, TOP, legend());
}
fn stroke(m: &mut Model, c: P, pts: &[P]) {
    m.line(&pts.iter().map(|p| (c.0 + p.0, c.1 + p.1)).collect::<Vec<_>>(), TOP, legend());
}
/// Mũi tên nhỏ: <, >, ^, v.
fn arrow(m: &mut Model, s: &str, c: P) {
    let k = 0.7;
    let pts = match s { "<" => [(k, -k), (-k, 0.0), (k, k)], ">" => [(-k, -k), (k, 0.0), (-k, k)], "^" => [(-k, 0.4), (0.0, -0.4), (k, 0.4)], _ => [(-k, -0.4), (0.0, 0.4), (k, -0.4)] };
    stroke(m, c, &pts);
}

/// Bàn phím không cụm số: hàng F mười sáu phím, hàng dưới cùng đúng như máy thật.
fn keyboard(m: &mut Model) {
    let g = 0.7;
    let width = 15.0 * U;
    // Hàng F.
    let fw = width / 16.0;
    let fns = ["ESC", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "PRTSC", "DEL", "PWR"];
    for (i, s) in fns.into_iter().enumerate() {
        let x = KX + i as f32 * fw;
        let kind = if s == "PWR" { Cap::Clear } else { Cap::Plain };
        cap(m, x + 0.6, KY + 0.6, x + fw - 0.6, KY + FN_ROW - 0.6, kind);
        let c = (x + fw / 2.0, KY + FN_ROW / 2.0 - 0.2);
        if s == "PWR" {
            let arc: Vec<P> = (0..=8).map(|i| { let a = (-50.0 - i as f32 * 35.0f32).to_radians(); (1.1 * a.cos(), -1.1 * a.sin()) }).collect();
            stroke(m, c, &arc);
            stroke(m, c, &[(0.0, -1.5), (0.0, -0.2)]);
        } else {
            word(m, s, c, 1.2);
        }
    }
    let row = |r: usize| KY + FN_ROW + r as f32 * U;
    let line = |m: &mut Model, r: usize, keys: &[(f32, &str)]| {
        let (y0, y1) = (row(r), row(r) + U);
        let mut x = KX;
        for &(w, s) in keys {
            let kind = if r > 0 && matches!(s, "W" | "A" | "S" | "D") { Cap::Clear } else { Cap::Plain };
            cap(m, x + g, y0 + g, x + w * U - g, y1 - g, kind);
            let c = (x + w * U / 2.0, (y0 + y1) / 2.0 - 0.3);
            word(m, s, c, if s.chars().count() == 1 { 2.4 } else { 1.4 });
            x += w * U;
        }
    };
    let one = |s: &'static str| s.split(' ').map(|k| (1.0, k)).collect::<Vec<_>>();
    let wide = |a: (f32, &'static str), s: &'static str, z: (f32, &'static str)| {
        let mut v = vec![a];
        v.extend(one(s));
        v.push(z);
        v
    };
    let mut digits = one("` 1 2 3 4 5 6 7 8 9 0 - =");
    digits.push((2.0, ""));
    line(m, 0, &digits);
    // Mũi tên của phím xóa lùi.
    let c = (KX + 14.0 * U, row(0) + 6.4);
    stroke(m, c, &[(5.0, 0.0), (-5.0, 0.0)]);
    stroke(m, c, &[(-3.8, -0.9), (-5.0, 0.0), (-3.8, 0.9)]);
    word(m, "BACKSPACE", (c.0, row(0) + 3.3), 1.3);
    line(m, 1, &wide((1.5, "TAB"), "Q W E R T Y U I O P [ ]", (1.5, "\\")));
    line(m, 2, &wide((1.75, "CAPS"), "A S D F G H J K L ; '", (2.25, "ENTER")));
    line(m, 3, &wide((2.25, "SHIFT"), "Z X C V B N M , . /", (2.75, "SHIFT")));

    // Hàng dưới cùng.
    let (y0, y1) = (row(4) + g, row(5) - g);
    let cy = (y0 + y1) / 2.0 - 0.3;
    let at = |u: f32| KX + u * U;
    let key = |m: &mut Model, u: f32, w: f32| cap(m, at(u) + g, y0, at(u + w) - g, y1, Cap::Plain);
    // CTRL và FN chung một mũ, ngăn bằng vạch sáng.
    key(m, 0.0, 2.0);
    stroke(m, (at(1.25), cy), &[(0.0, -3.4), (0.0, 3.6)]);
    word(m, "CTRL", (at(0.62), cy), 1.4);
    word(m, "FN", (at(1.65), cy), 1.4);
    for (u, w) in [(2.0, 1.0), (3.0, 1.0), (4.0, 5.0), (9.0, 1.0), (10.0, 1.0), (11.0, 1.0)] { key(m, u, w) }
    // Phím Windows.
    let win = (at(2.5), cy);
    stroke(m, win, &[(-1.2, -1.2), (1.2, -1.2), (1.2, 1.2), (-1.2, 1.2), (-1.2, -1.2)]);
    stroke(m, win, &[(0.0, -1.2), (0.0, 1.2)]);
    stroke(m, win, &[(-1.2, 0.0), (1.2, 0.0)]);
    word(m, "ALT", (at(3.5), cy), 1.4);
    for a in [5.0, 7.3] { stroke(m, (at(a), cy + 0.4), &[(0.0, 0.0), (7.0, 0.0)]) }
    word(m, "ALTGR", (at(9.5), cy), 1.3);
    word(m, "\\", (at(10.5), cy), 2.2);
    let co = (at(11.5), cy);
    stroke(m, co, &[(-0.5, -1.3), (1.4, -1.3), (0.5, 1.3), (-1.4, 1.3), (-0.5, -1.3)]);
    stroke(m, co, &[(-1.0, -0.2), (1.0, 0.2)]);
    // Ba cột phím nửa cao.
    let mid = (row(4) + row(5)) / 2.0;
    for (i, (up, down)) in [("PGUP", "<"), ("^", "v"), ("PGDN", ">")].into_iter().enumerate() {
        let u = 12.0 + i as f32;
        cap(m, at(u) + g, y0, at(u) + U - g, mid - 0.25, Cap::Plain);
        cap(m, at(u) + g, mid + 0.25, at(u) + U - g, y1, Cap::Plain);
        let x = at(u + 0.5);
        if up == "^" { arrow(m, up, (x, (y0 + mid) / 2.0 - 0.2)) } else { word(m, up, (x, (y0 + mid) / 2.0 - 0.3), 1.2) }
        arrow(m, down, (x, (mid + y1) / 2.0 - 0.2));
    }
}

/// Bàn di chuột: mảng phẳng, viền sáng mảnh, mép sau bắt sáng.
fn touchpad(m: &mut Model) {
    let z = DECK + 0.01;
    let pad = chamfer(off(52.0), 96.5, off(118.0), 135.5, 0.8);
    m.face(&pad, z, fade((off(52.0), 96.5), (off(118.0), 135.5), 0x222428, 0x292B30), 1.0);
    m.closed(&pad, z + 0.01, edge(0.5));
    m.line(&[pad[0], pad[1]], z + 0.02, edge(0.95));
}

/// Tem dán, vẽ mờ và giản lược.
fn stickers(m: &mut Model) {
    let (z, z1, z2) = (DECK + 0.01, DECK + 0.02, DECK + 0.03);
    let dim = |a: f32| ink(0x9A9DA3, 0.8, a);
    // AMD Ryzen 7.
    let (a, b) = (off(10.0), off(19.0));
    m.face(&rect(a, 126.0, b, 135.0), z, 0x0C0C0D, 1.0);
    m.closed(&rect(a + 0.3, 126.3, b - 0.3, 134.7), z1, ink(0xB8561F, 1.3, 0.85));
    m.text("AMD", (a + 1.4, 127.6), 1.8, 0.0, z2, dim(0.85));
    m.text("RYZEN", (a + 1.4, 130.4), 1.2, 0.0, z2, dim(0.7));
    m.text("7", (b - 2.6, 132.0), 2.0, 0.0, z2, ink(0xC8702F, 1.0, 0.9));
    // GeForce RTX.
    let (a, b) = (off(20.5), off(29.5));
    m.face(&rect(a, 125.5, b, 134.5), z, 0x0C0C0D, 1.0);
    m.face(&rect(a, 125.5, b, 128.8), z1, 0x4E7A12, 1.0);
    m.face(&rect(a, 133.8, b, 134.5), z1, 0x4E7A12, 1.0);
    m.text("NVIDIA", (a + 1.8, 126.6), 1.0, 0.0, z2, dim(0.9));
    m.text("GEFORCE", (a + 0.9, 129.8), 1.05, 0.0, z2, dim(0.8));
    m.text("RTX", (a + 0.9, 131.6), 1.3, 0.0, z2, dim(0.85));
    // Tem lớn Cyborg 14.
    let (a, b) = (off(121.0), off(161.0));
    let big = rect(a, 108.0, b, 130.0);
    m.face(&big, z, fade((a, 108.0), (b, 130.0), 0x2A1B33, 0x1E1628), 1.0);
    m.closed(&big, z1, ink(0x6A4A78, 1.0, 0.6));
    for (x, s) in [(a, 1.0f32), (b, -1.0)] {
        for (k, c) in [(0.3, 0x8E1420u32), (2.6, 0x5E101C)] {
            let p = |dx: f32, y: f32| (x + s * (k + dx), y);
            m.face(&[p(0.0, 113.0), p(1.6, 113.0), p(4.6, 120.0), p(1.6, 127.0), p(0.0, 127.0), p(3.0, 120.0)], z1, c, 1.0);
        }
    }
    let shield = [(a + 5.0, 109.5), (a + 8.0, 110.8), (a + 7.4, 113.8), (a + 5.0, 115.2), (a + 2.6, 113.8), (a + 2.0, 110.8), (a + 5.0, 109.5)];
    m.line(&shield, z2, ink(0xB03A44, 1.0, 0.8));
    m.text("CYBORG 14", (a + 10.5, 110.8), 2.6, 0.0, z2, dim(0.8));
    for r in 0..3 {
        for c in 0..3 {
            let (x, y) = (a + 10.0 + c as f32 * 7.4, 117.0 + r as f32 * 4.0);
            m.face(&rect(x, y, x + 5.6, y + 2.6), z1, if r == 2 && c == 2 { 0x6A6A72 } else { 0x463853 }, 1.0);
        }
    }
}
