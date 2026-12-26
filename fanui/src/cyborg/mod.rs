//! MSI Cyborg 14 vẽ theo ảnh chụp máy thật. Cùng kích thước, trục bản lề và vùng màn hình với `laptop`,
//! nên số liệu trên màn hình và khung nhìn dùng chung được.
mod deck;
mod lid;
mod logo;
mod sides;
mod under;

use crate::laptop::*;
use crate::model::*;
use crate::raster::P;

/// Nhựa mờ ngả xanh của máy thật, gân bên trong, chữ trên phím.
const HAZE: u32 = 0x2B343E;
const VEIN: u32 = 0x66788A;
const LEGEND: u32 = 0xC9CDD3;
/// Phím WASD và nút nguồn bằng nhựa trong.
const CLEAR: u32 = 0x4A5866;
/// Bàn phím: bước phím, góc trái trên, hàng F.
const U: f32 = 10.0;
const KX: f32 = 7.0;
const KY: f32 = 36.5;
const FN_ROW: f32 = 6.2;

/// Tên máy do hãng đặt là Cyborg 14.
pub fn is(product: &str) -> bool { product.to_ascii_uppercase().contains("CYBORG 14") }

pub fn build() -> Model {
    let mut m = Model::default();
    deck::draw(&mut m);
    sides::draw(&mut m);
    under::draw(&mut m);
    lid::draw(&mut m);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Độ cao mặt trên của thân máy tại (x, y).
    fn ground(x: f32, y: f32) -> f32 {
        if !(X0..=X1).contains(&x) || !(Y0..=Y1).contains(&y) { f32::MIN }
        else if (KX..=KX + 15.0 * U).contains(&x) && (KY..=KY + FN_ROW + 5.0 * U).contains(&y) { DECK + 0.63 }
        else { DECK + 0.03 }
    }
    fn lid_group(g: &Group) -> bool { matches!(g, Group::Lid | Group::LidCpu) }

    #[test]
    fn lid_never_cuts_into_the_body() {
        let m = build();
        assert!(m.points(0.0).iter().filter(|(_, g)| !lid_group(g)).all(|(p, _)| p[2] <= DECK + 0.64));
        for i in 0..=56 {
            for (p, _) in m.points(i as f32 * 2.0).iter().filter(|(_, g)| lid_group(g)) {
                assert!(p[2] > ground(p[0], p[1]) + 0.1, "nắp {}°: {p:?} chạm thân", i * 2);
            }
        }
    }

    #[test]
    fn hull_holds_every_point() {
        let m = build();
        for lid in [0.0, 25.0, 60.0, 90.0, OPEN] {
            let (h, pts) = (hull(lid), m.points(lid));
            for i in 0..400 {
                let (a, b) = (i as f32 * 2.399, (i as f32 / 400.0 * 2.0 - 1.0).acos());
                let d = [b.sin() * a.cos(), b.sin() * a.sin(), b.cos()];
                let dot = |p: &[f32; 3]| p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
                let far = h.iter().map(dot).fold(f32::MIN, f32::max);
                for (p, _) in &pts { assert!(dot(p) <= far + 0.01, "nắp {lid}°: {p:?} ra ngoài khung") }
            }
        }
    }

    #[test]
    fn only_the_cyborg_gets_this_drawing() {
        assert!(is("Cyborg 14 A13VF") && is("CYBORG 14 A13V"));
        assert!(!is("Cyborg 15 A12V") && !is("Creator M14 A13V") && !is(""));
    }

    #[test]
    fn stays_light_enough_to_draw() {
        let (lines, faces) = build().size();
        assert!(lines < 6500 && faces < 2600, "{lines} đoạn, {faces} mặt");
    }
}
