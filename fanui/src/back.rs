//! Mặt sau bo mạch: ảnh mặt sau dán lên bo mạch, các linh kiện lớn nhô ra thành khối.
//! Vị trí trong file này tính bằng điểm ảnh của ảnh gốc, nhìn từ phía sau.
use crate::model::*;
use crate::raster::{Texture, P};

/// Số thứ tự của SSD ở mặt sau trong các thiết bị của ảnh này: sau hai thanh RAM và SSD mặt trước.
pub const SECOND: u8 = 3;

/// Điểm ảnh của ảnh dán cho một điểm ảnh gốc, và góc trái trên của ảnh dán.
const FINE: f32 = 1.36;
const ORIGIN: P = (244.0, 126.0);

/// Nhìn từ sau thì x của mô hình chạy từ phải sang trái.
fn mm(p: P) -> P { ((903.0 - p.0) * 170.0 / 652.0, (p.1 - 132.5) * 160.0 / 622.5) }
fn uv(p: P) -> P { ((p.0 - ORIGIN.0) * FINE, (p.1 - ORIGIN.1) * FINE) }

/// Khối nhô ra sau từ `from` tới `to` mm; mặt ngoài là ảnh, mặt bên lấy màu ở mép ảnh.
fn slab(m: &mut Model, tex: &Texture, p: &[P], from: f32, to: f32) {
    let n = p.len() as f32;
    let mid = p.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let base: Vec<P> = p.iter().map(|q| mm(*q)).collect();
    let side = |q: P| {
        let i = base.iter().position(|b| *b == q).unwrap_or(0);
        let (dx, dy) = (mid.0 - p[i].0, mid.1 - p[i].1);
        let k = 2.0 / dx.hypot(dy).max(2.0);
        let at = uv((p[i].0 + dx * k, p[i].1 + dy * k));
        tex.at(at.0, at.1, false) & 0xFFFFFF
    };
    if to > from { m.walls(&base, BOTTOM - to, BOTTOM - from, side, 1.0) }
    m.skin(&base, &p.iter().map(|q| uv(*q)).collect::<Vec<_>>(), BOTTOM - to, BACK, 1.0);
}
/// Nét viền trên mặt ngoài của một khối.
fn rim(m: &mut Model, p: &[P], z: f32, e: Ink) { m.closed(&p.iter().map(|q| mm(*q)).collect::<Vec<_>>(), BOTTOM - z, e) }

pub fn build(m: &mut Model, tex: &Texture) {
    m.group(Group::Back);
    // Bo mạch, dán sát ngoài mặt đáy của nó.
    let (x0, y0, x1, y1, r) = (251.0, 133.0, 902.0, 754.5, 14.0);
    let corner = |cx: f32, cy: f32, a: f32| (0..=4).map(move |i| { let a = (a + i as f32 * 22.5).to_radians(); (cx + r * a.cos(), cy + r * a.sin()) });
    let board: Vec<P> = corner(x0 + r, y0 + r, 180.0).chain(corner(x1 - r, y0 + r, 270.0)).chain(corner(x1 - r, y1 - r, 0.0)).chain(corner(x0 + r, y1 - r, 90.0)).collect();
    m.skin(&board.iter().map(|q| mm(*q)).collect::<Vec<_>>(), &board.iter().map(|q| uv(*q)).collect::<Vec<_>>(), BOTTOM - 0.1, BACK, 1.0);
    rim(m, &board, 0.1, ink(0x9A9A9A, 1.0, 0.7));

    // Chip, tụ, MOSFET.
    for b in [[411.0, 138.0, 446.0, 160.0], [566.0, 139.0, 588.0, 158.0], [714.0, 157.0, 738.0, 183.0], [306.0, 459.0, 324.0, 478.0], [291.0, 609.0, 308.0, 620.0], [762.0, 560.0, 780.0, 570.0], [811.0, 593.0, 836.0, 617.0], [768.0, 719.0, 782.0, 741.0]] {
        slab(m, tex, &rect(b[0], b[1], b[2], b[3]), 0.0, 1.3);
    }
    for i in 0..9 {
        let y = 216.0 + i as f32 * 28.9;
        slab(m, tex, &rect(763.0, y, 777.0, y + 22.0), 0.0, 1.2);
        if i > 0 && i < 7 { slab(m, tex, &rect(740.0, y + 2.5, 757.5, y + 20.0), 0.0, 1.0) }
    }
    // Giắc M2_2 còn trống, và viền đánh dấu chỗ của SSD.
    slab(m, tex, &rect(697.5, 597.5, 715.5, 683.0), 0.0, 4.2);
    rim(m, &rect(697.5, 597.5, 715.5, 683.0), 4.2, ink(0xE6E6E6, 1.0, 0.4));
    for (a, b) in [((402.0, 597.0), (692.0, 597.0)), ((402.0, 685.0), (692.0, 685.0)), ((402.0, 597.0), (402.0, 627.0)), ((402.0, 655.0), (402.0, 685.0))] {
        m.line(&[mm(a), mm(b)], BOTTOM - 0.1, ink(RED, 1.4, 0.9));
    }
    // Ốc và trụ vít.
    for (x, y, r, z) in [(393.0, 641.0, 10.0, 2.2), (770.5, 616.5, 10.0, 2.2), (734.5, 640.0, 7.5, 1.6), (889.5, 143.0, 9.0, 1.6), (889.5, 722.5, 9.0, 1.6), (891.0, 616.5, 9.0, 1.6)] {
        slab(m, tex, &circle((x, y), r, 20), 0.0, z);
    }
    // Tấm lưng AM5 và bốn ốc của nó.
    let plate = [(456.0, 161.5), (681.0, 161.5), (699.5, 178.0), (699.5, 541.0), (693.5, 547.0), (471.0, 547.0), (452.0, 528.0), (452.0, 166.0)];
    slab(m, tex, &plate, 0.0, 3.0);
    rim(m, &plate, 3.0, ink(0xF0F0F0, 1.0, 0.7));
}

/// SSD thứ hai, cắm ở khe M2_2.
pub fn drive(m: &mut Model, name: &str) {
    m.group(Group::DevBack(SECOND));
    let edge = |k: f32| ink(HOT, 1.3, k);
    let block = |m: &mut Model, x0: f32, y0: f32, x1: f32, y1: f32, near: f32, far: f32, c: u32, e: Ink| m.block(&[mm((x0, y0)), mm((x1, y0)), mm((x1, y1)), mm((x0, y1))], BOTTOM - far, BOTTOM - near, c, e);
    block(m, 402.0, 598.0, 704.0, 684.0, 2.4, 3.3, 0x601520, edge(1.0));
    for (x0, x1) in [(428.0, 494.0), (504.0, 570.0), (584.0, 624.0), (636.0, 676.0)] { block(m, x0, 606.0, x1, 676.0, 3.3, 4.4, 0x8A1C2A, edge(0.8)) }
    let (a, b) = (mm((424.0, 624.0)), mm((578.0, 658.0)));
    let label = rect(b.0, a.1, a.0, b.1);
    m.face(&label, BOTTOM - 4.45, 0x14060A, 0.88);
    m.closed(&label, BOTTOM - 4.5, edge(0.7));
    let h = (36.0 / text_width(name, 1.0)).min(4.6);
    m.text_behind(name, (mm((501.0, 0.0)).0 + text_width(name, h) / 2.0, mm((0.0, 641.0)).1 - h / 2.0), h, BOTTOM - 4.5, ink(0xFFFFFF, 1.4, 1.0));
}
/// Tâm và bốn góc của khe M2_2 trên main (mm).
pub fn socket() -> (P, [P; 4]) { (mm((640.0, 641.0)), [mm((402.0, 598.0)), mm((704.0, 598.0)), mm((704.0, 684.0)), mm((402.0, 684.0))]) }
