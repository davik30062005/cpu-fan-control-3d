use super::*;

/// Cổng và khe gió trên ba vách (trái, phải, sau) và vạch trên vách trước. Thân rắn do phần khác vẽ.
pub(super) fn draw(m: &mut Model) {
    m.group(Group::Board);
    left(m);
    right(m);
    rear(m);
    front(m);
}

/// Khe gió nghiêng: hình bình hành từ `u` đến `v` (đoạn ngang, đoạn đứng), đầu trên lệch `lean`, và các nan.
fn louvre((u0, u1): P, (v0, v1): P, lean: f32) -> (Vec<P>, Vec<[P; 2]>) {
    let quad = vec![(u0, v0), (u1, v0), (u1 + lean, v1), (u0 + lean, v1)];
    let fins = (0..)
        .map(|i| u0 + 0.7 + i as f32 * 0.75)
        .take_while(|t| *t < u1 - 0.3)
        .map(|t| [(t, v0 + 0.05), (t + lean, v1 - 0.05)])
        .collect();
    (quad, fins)
}

/// Đường khép kín qua các đỉnh của một đa giác.
fn loop_of(v: &[P]) -> Vec<P> { v.iter().chain(&v[..1]).copied().collect() }

/// Khe gió trên vách trái/phải; `d` là khoảng cách tính từ mép sau (Y0), `z` là độ cao.
fn side_vent(m: &mut Model, x: f32, d: P, z: P, lean: f32) {
    let (quad, fins) = louvre((Y0 + d.0, Y0 + d.1), z, lean);
    on_side(m, x, &quad, HOLE, 1.0);
    for f in &fins { side_line(m, x, f, ink(0x4C5056, 1.0, 0.95)) }
    side_line(m, x, &loop_of(&quad), edge(0.5));
}

/// Khe gió trên vách sau; `u` là hoành độ x, `z` là độ cao.
fn rear_vent(m: &mut Model, u: P, z: P, lean: f32) {
    let (quad, fins) = louvre(u, z, lean);
    on_face(m, Y0, -1.0, &quad, HOLE, 1.0);
    for f in &fins { face_line(m, Y0, -1.0, f, ink(0x44474C, 1.0, 0.9)) }
    face_line(m, Y0, -1.0, &loop_of(&quad), edge(0.4));
}

/// Cổng USB-A: vỏ đen, lưỡi kim loại mờ. `y` là tâm cổng.
fn usb_a(m: &mut Model, x: f32, y: f32) {
    let (a, b) = (y - 3.3, y + 3.3);
    on_side(m, x, &[(a, 1.7), (b, 1.7), (b, 4.3), (a, 4.3)], HOLE, 1.0);
    on_side(m, x, &[(a + 0.6, 3.1), (b - 0.6, 3.1), (b - 0.6, 3.8), (a + 0.6, 3.8)], 0x4A4B50, 1.0);
    side_line(m, x, &loop_of(&[(a, 1.7), (b, 1.7), (b, 4.3), (a, 4.3)]), edge(0.55));
}

/// Jack tròn; `y` là tâm, `r` là bán kính lỗ.
fn jack(m: &mut Model, x: f32, y: f32, r: f32) {
    on_side(m, x, &ring((y, 3.0), r + 0.5, 16), 0x45484D, 1.0);
    on_side(m, x, &ring((y, 3.0), r, 14), HOLE, 1.0);
    side_line(m, x, &ring((y, 3.0), r + 0.5, 16).into_iter().chain([(y + r + 0.5, 3.0)]).collect::<Vec<_>>(), edge(0.45));
}

/// Gân mảnh trong lớp nhựa mờ, bỏ qua các đoạn có cổng (`busy`, theo d từ Y0), kèm hai vạch đỉnh và đáy.
fn ribs(m: &mut Model, x: f32, busy: &[P]) {
    let mut d = 9.0;
    while d < 125.0 {
        if !busy.iter().any(|(a, b)| d > *a - 0.5 && d < *b + 0.5) { side_line(m, x, &[(Y0 + d, 0.9), (Y0 + d, BAND - 0.9)], ink(RIB, 1.0, 0.32)) }
        d += 4.2;
    }
    side_line(m, x, &[(Y0 + 7.5, 0.55), (Y1 - 2.5, 0.55)], ink(RIB, 1.0, 0.4));
    side_line(m, x, &[(Y0 + 7.5, BAND - 0.5), (Y0 + 80.0, BAND - 0.5), (Y0 + 84.0, BAND - 1.6), (Y1 - 8.0, BAND - 1.6), (Y1 - 5.0, BAND - 0.5), (Y1 - 2.5, BAND - 0.5)], ink(RIB, 1.0, 0.4));
}

/// Bên trái từ mép sau: khóa Kensington, bốn khe gió, USB-A, jack 3,5 mm.
fn left(m: &mut Model) {
    let x = X0;
    let k = rounded(Y0 + 14.5, 2.3, Y0 + 18.0, 4.0);
    on_side(m, x, &k, HOLE, 1.0);
    side_line(m, x, &loop_of(&k), edge(0.5));
    side_vent(m, x, (25.5, 28.0), (1.0, 4.9), 0.8);
    side_vent(m, x, (29.0, 39.0), (1.0, 4.9), 1.8);
    side_vent(m, x, (40.0, 51.0), (1.0, 4.9), 1.8);
    side_vent(m, x, (52.0, 62.0), (1.0, 4.9), 1.8);
    usb_a(m, x, Y0 + 68.3);
    jack(m, x, Y0 + 80.0, 1.0);
    ribs(m, x, &[(14.0, 18.5), (25.0, 62.5), (64.5, 72.0), (79.0, 81.0)]);
}

/// Bên phải từ mép sau: jack nguồn tròn, HDMI, USB-C, USB-A.
fn right(m: &mut Model) {
    let x = X1;
    jack(m, x, Y0 + 19.5, 1.4);
    on_side(m, x, &ring((Y0 + 19.5, 3.0), 0.35, 8), 0x8A8C90, 1.0);
    let h = Y0 + 30.0;
    let hdmi = [(h - 4.1, 4.3), (h + 4.1, 4.3), (h + 4.1, 2.7), (h + 3.0, 1.6), (h - 3.0, 1.6), (h - 4.1, 2.7)];
    on_side(m, x, &hdmi, HOLE, 1.0);
    on_side(m, x, &[(h - 3.0, 3.2), (h + 3.0, 3.2), (h + 3.0, 3.7), (h - 3.0, 3.7)], 0x4A4B50, 1.0);
    side_line(m, x, &loop_of(&hdmi), edge(0.55));
    let c = Y0 + 42.3;
    let usb_c = rounded(c - 2.3, 2.3, c + 2.3, 3.7);
    on_side(m, x, &usb_c, HOLE, 1.0);
    on_side(m, x, &[(c - 1.4, 2.85), (c + 1.4, 2.85), (c + 1.4, 3.15), (c - 1.4, 3.15)], 0x4A4B50, 1.0);
    side_line(m, x, &loop_of(&usb_c), edge(0.5));
    usb_a(m, x, Y0 + 53.3);
    ribs(m, x, &[(18.0, 21.0), (25.5, 34.5), (39.5, 45.0), (49.5, 57.0)]);
}

/// Vách sau (y = Y0), bên trái người dùng: bốn khe gió, thanh lõm có gân chéo, cổng RJ45.
fn rear(m: &mut Model) {
    for k in 0..4 {
        let a = X0 + 18.8 + k as f32 * 8.7;
        rear_vent(m, (a, a + 7.7), (1.0, 6.5), 1.2);
    }
    let bar = rect(X0 + 54.0, 1.0, X0 + 125.0, 6.0);
    on_face(m, Y0, -1.0, &bar, 0x1A1F25, 1.0);
    let mut u = X0 + 55.5;
    while u < X0 + 123.5 {
        face_line(m, Y0, -1.0, &[(u, 1.2), (u + 1.5, 5.8)], ink(0x3E4650, 1.0, 0.8));
        u += 2.4;
    }
    face_line(m, Y0, -1.0, &loop_of(&bar), edge(0.4));
    let j = rect(X0 + 139.0, 1.2, X0 + 146.0, 6.0);
    on_face(m, Y0, -1.0, &j, HOLE, 1.0);
    face_line(m, Y0, -1.0, &loop_of(&j), edge(0.45));
    face_line(m, Y0, -1.0, &loop_of(&rect(X0 + 140.2, 2.0, X0 + 144.8, 5.0)), ink(RIB, 1.0, 0.5));
}

/// Vách trước (y = Y1): gân mờ thưa và một vạch đỏ rất mảnh.
fn front(m: &mut Model) {
    let mut x = X0 + 6.0;
    while x < X1 - 5.0 {
        face_line(m, Y1, 1.0, &[(x, 1.0), (x, BAND - 1.0)], ink(RIB, 1.0, 0.28));
        x += 4.2;
    }
    face_line(m, Y1, 1.0, &[(X0 + 2.5, 0.55), (X1 - 2.5, 0.55)], ink(RIB, 1.0, 0.4));
    face_line(m, Y1, 1.0, &[(MIDDLE.0 - 46.0, BAND - 0.7), (MIDDLE.0 + 46.0, BAND - 0.7)], ink(RED, 0.9, 0.5));
}
