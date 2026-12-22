//! Mặt cổng phía sau của main: ảnh thật dán lên tấm chắn, cổng nào đang cắm thì viền đỏ và có nhãn.
//! Vị trí tính bằng điểm ảnh của ảnh mặt cổng.
use crate::model::*;
use crate::ports::{JackKind, Ports};
use crate::raster::P;

/// Xoay main bao nhiêu độ quanh trục đứng của nó để mặt cổng quay về phía người xem.
pub const SPIN: f32 = -90.0;
/// Số thứ tự của ảnh mặt cổng trong các ảnh dán, và cỡ của ảnh.
pub const SHIELD: usize = 5;
pub const WIDE: usize = 880;
const HIGH: f32 = 272.0;
/// Mặt cổng nằm ngay ngoài tấm chắn (mm).
const X: f32 = -5.66;
/// Điểm trên main ứng với một điểm của ảnh.
pub fn at(u: f32, v: f32) -> [f32; 3] { [X, -7.4 + u * 0.18, 46.3 - v * 0.18] }
fn corners(r: [f32; 4]) -> [[f32; 3]; 4] { [at(r[0], r[1]), at(r[2], r[1]), at(r[2], r[3]), at(r[0], r[3])] }

#[derive(Clone, Copy)]
enum What { Hdmi, Lan, Wifi, Jack(JackKind) }
pub struct Socket { pub name: &'static str, pub r: [f32; 4], round: bool, what: What }
const fn socket(name: &'static str, r: [f32; 4], round: bool, what: What) -> Socket { Socket { name, r, round, what } }
/// Các cổng mà Windows báo được là có cắm hay không. USB thì không: Windows không cho biết thiết bị ở lỗ nào.
pub const SOCKETS: [Socket; 6] = [
    socket("HDMI", [130.0, 200.0, 221.0, 241.0], false, What::Hdmi),
    socket("LAN 2.5G", [517.0, 66.0, 598.0, 140.0], false, What::Lan),
    socket("Wi-Fi 6E", [670.0, 58.0, 733.0, 226.0], false, What::Wifi),
    socket("Line-in", [778.0, 53.0, 826.0, 101.0], true, What::Jack(JackKind::LineIn)),
    socket("Loa", [778.0, 115.0, 826.0, 163.0], true, What::Jack(JackKind::LineOut)),
    socket("Mic", [778.0, 178.0, 826.0, 226.0], true, What::Jack(JackKind::Mic)),
];
#[derive(Clone, Debug, PartialEq)]
pub enum Plug { On(String), Off(&'static str), Unknown }

/// Tốc độ mạng viết gọn: "2.5 Gbps", "100 Mbps".
pub fn speed(mbps: u32) -> String {
    if mbps >= 1000 { format!("{} Gbps", (mbps as f32 / 100.0).round() / 10.0) } else { format!("{mbps} Mbps") }
}
/// Cổng số `i` đang cắm gì.
pub fn plug(i: usize, p: &Ports) -> Plug {
    let net = |list: &[crate::ports::Net], off| match list.iter().find(|n| n.up).or(list.first()) {
        Some(n) if n.up => Plug::On(if n.mbps > 0 { speed(n.mbps) } else { "Đang nối".into() }),
        Some(_) => Plug::Off(off),
        None => Plug::Unknown,
    };
    match SOCKETS[i].what {
        What::Lan => net(&p.lan, "Trống"),
        What::Wifi => net(&p.wifi, "Chưa nối mạng"),
        What::Hdmi => p.displays.iter().find(|d| d.integrated && d.kind == "HDMI").map_or(Plug::Off("Trống"), |d| Plug::On(d.name.clone())),
        What::Jack(k) => match p.jacks.iter().filter(|j| j.kind == k).map(|j| j.plugged).reduce(|a, b| a || b) {
            Some(true) => Plug::On("Đang cắm".into()),
            Some(false) => Plug::Off("Trống"),
            None => Plug::Unknown,
        },
    }
}
/// Viền của một cổng trên màn hình.
pub fn outline(i: usize, cam: &Camera) -> Vec<P> {
    let s = &SOCKETS[i];
    let flat = |p: [f32; 3]| { let v = cam.project(p); (v.0, v.1) };
    if s.round {
        let c = ((s.r[0] + s.r[2]) / 2.0, (s.r[1] + s.r[3]) / 2.0);
        return circle(c, (s.r[2] - s.r[0]) / 2.0, 32).iter().map(|p| flat(at(p.0, p.1))).collect();
    }
    corners(s.r).map(flat).to_vec()
}
/// Khung bao của cả mặt cổng trên màn hình: trái, trên, phải, dưới.
pub fn bounds(cam: &Camera) -> [f32; 4] {
    corners([0.0, 0.0, WIDE as f32, HIGH]).iter().map(|p| cam.project(*p)).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
/// Dán ảnh mặt cổng lên tấm chắn.
pub fn build(m: &mut Model) {
    m.group(Group::Board);
    let r = [0.0, 0.0, WIDE as f32, HIGH];
    m.skin3(&corners(r), &rect(r[0], r[1], r[2], r[3]), SHIELD);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::*;
    fn net(up: bool, mbps: u32) -> Net { Net { name: String::new(), up, mbps, path: String::new() } }
    #[test]
    fn plugs() {
        let jack = |kind, plugged| Jack { name: String::new(), kind, plugged, device: String::new() };
        let hdmi = |integrated| Display { name: "Màn hình".into(), kind: "HDMI", gpu: String::new(), integrated };
        let p = Ports { lan: vec![net(false, 0)], wifi: vec![net(false, 0), net(true, 1201)], displays: vec![hdmi(false)], jacks: vec![jack(JackKind::LineOut, true), jack(JackKind::Mic, false)] };
        let got: Vec<Plug> = (0..6).map(|i| plug(i, &p)).collect();
        assert_eq!(got, [Plug::Off("Trống"), Plug::Off("Trống"), Plug::On("1.2 Gbps".into()), Plug::Unknown, Plug::On("Đang cắm".into()), Plug::Off("Trống")]);
        assert_eq!(plug(0, &Ports { displays: vec![hdmi(true)], ..Default::default() }), Plug::On("Màn hình".into()));
        assert_eq!((speed(2500), speed(1000), speed(100)), ("2.5 Gbps".to_string(), "1 Gbps".to_string(), "100 Mbps".to_string()));
    }
    #[test]
    fn seen_the_right_way_round() {
        let cam = Camera::new(0.0, 76.0, (0.0, 0.0), 3.0).spun(SPIN);
        let (a, b, c) = (cam.project(at(0.0, 0.0)), cam.project(at(WIDE as f32, 0.0)), cam.project(at(0.0, HIGH)));
        assert!(a.0 < b.0 && a.1 < c.1 && !cam.behind(), "{a:?} {b:?} {c:?}");
    }
}
