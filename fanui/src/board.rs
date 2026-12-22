//! Main MPG B650I EDGE WIFI: ảnh main dán lên các khối 3D.
//! Vị trí trong file này tính bằng điểm ảnh của ảnh gốc; `mm` đổi ra tọa độ của mô hình.
use crate::{back, io, model::*, raster::*};

/// Các ảnh: main, tấm EDGE, quạt chipset, hai thanh RAM; ảnh số `BACK` là mặt sau, `io::SHIELD` là mặt cổng.
pub const IMAGES: usize = 6;
const MAIN: usize = 0;
const PLATE: usize = 1;
const FAN: usize = 2;
const RAM: usize = 3;
/// Điểm ảnh của ảnh dán cho một điểm ảnh gốc.
const FINE: f32 = 1.36;
pub fn textures() -> [Texture; IMAGES] {
    [Texture::new(include_bytes!("../assets/main.raw"), 979), Texture::new(include_bytes!("../assets/plate.raw"), 466),
        Texture::new(include_bytes!("../assets/fan.raw"), 126), Texture::new(include_bytes!("../assets/ram.raw"), 128), Texture::new(include_bytes!("../assets/back.raw"), 906), Texture::new(include_bytes!("../assets/io.raw"), io::WIDE)]
}
/// Góc trái trên của từng ảnh dán, tính theo điểm ảnh gốc.
const ORIGIN: [P; 4] = [(210.0, 95.0), (210.0 + 238.0 / FINE, 95.0 + 655.0 / FINE), (210.0 + 517.0 / FINE, 95.0 + 697.0 / FINE), (762.0, 168.0)];

pub fn mm(p: P) -> P { ((p.0 - 255.0) / 3.9, (p.1 - 132.0) / 3.9) }
fn uv(p: P, tex: usize) -> P { ((p.0 - ORIGIN[tex].0) * FINE, (p.1 - ORIGIN[tex].1) * FINE) }
fn all(p: &[P]) -> Vec<P> { p.iter().map(|p| mm(*p)).collect() }

/// Độ cao của tấm EDGE khi nằm trên main, và lúc nhấc lên để lộ SSD.
const PLATE_Z: f32 = 12.0;
pub const PLATE_LIFT: f32 = 34.0;
/// Hai khe RAM cách nhau.
const PITCH: f32 = 46.0;

const EDGE: [P; 8] = [(389.0, 639.5), (448.0, 582.0), (690.0, 582.0), (722.0, 616.0), (722.0, 702.0), (545.0, 702.0), (528.0, 684.5), (434.0, 684.5)];
const MODULE: [P; 14] = [(769.0, 199.0), (776.0, 188.0), (783.0, 188.0), (784.0, 176.0), (792.0, 176.0), (793.0, 188.0), (801.0, 190.0),
    (801.0, 638.0), (793.0, 640.0), (792.0, 652.0), (782.0, 652.0), (781.0, 640.0), (776.0, 638.0), (769.0, 627.0)];

struct Maker<'a> { m: &'a mut Model, tex: &'a [Texture; IMAGES] }
impl Maker<'_> {
    /// Khối có mặt trên là ảnh, mặt bên lấy màu ở mép ảnh.
    fn slab(&mut self, p: &[P], z0: f32, z1: f32, tex: usize) {
        let n = p.len() as f32;
        let mid = p.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let base = all(p);
        let side = |q: P| {
            let i = base.iter().position(|b| *b == q).unwrap_or(0);
            let (dx, dy) = (mid.0 - p[i].0, mid.1 - p[i].1);
            let k = 3.0 / dx.hypot(dy).max(3.0);
            let at = uv((p[i].0 + dx * k, p[i].1 + dy * k), tex);
            self.tex[tex].at(at.0, at.1, false) & 0xFFFFFF
        };
        self.m.walls(&base, z0, z1, side, 1.0);
        self.m.skin(&base, &p.iter().map(|q| uv(*q, tex)).collect::<Vec<_>>(), z1, tex, 1.0);
    }
    fn boxes(&mut self, list: &[[f32; 4]], z: f32) { for b in list { self.slab(&rect(b[0], b[1], b[2], b[3]), 0.0, z, MAIN) } }
    fn posts(&mut self, list: &[P], r: f32, z0: f32, z1: f32) { for c in list { self.slab(&circle(*c, r, 18), z0, z1, MAIN) } }
    /// Viền sáng ở mép trên của các tấm nhôm.
    fn rim(&mut self, p: &[P], z: f32, k: f32) { self.m.closed(&all(p), z, ink(0xE6E6E6, 1.0, k)) }
}

/// Tấm giữ tản nhiệt: hai đầu tròn, giữa thẳng, một tai nhô ra ở giữa. `s` là phía của tai.
fn bracket(y: f32, s: f32) -> Vec<P> {
    let arc = |cx: f32, from: f32| (0..=8).map(move |i| { let a = (from + i as f32 * 22.5).to_radians(); (cx + 17.0 * a.cos(), y + 17.0 * a.sin()) });
    let (near, far) = (y - 6.0 * s, y - 20.0 * s);
    let tab = [(664.0, near), (606.0, near), (602.0, far), (581.0, far), (577.0, near), (520.0, near)];
    let mut v: Vec<P> = arc(677.0, -90.0).collect();
    if s > 0.0 { v.extend(arc(505.5, 90.0)); v.extend(tab.iter().rev()) } else { v.extend(tab); v.extend(arc(505.5, 90.0)) }
    v
}

fn front(b: &mut Maker) {
    // Bo mạch.
    let r = 14.0;
    let corner = |cx: f32, cy: f32, a: f32| (0..=4).map(move |i| { let a = (a + i as f32 * 22.5).to_radians(); (cx + r * a.cos(), cy + r * a.sin()) });
    let (x0, y0, x1, y1) = (256.0, 132.5, 918.0, 755.5);
    let board: Vec<P> = corner(x0 + r, y0 + r, 180.0).chain(corner(x1 - r, y0 + r, 270.0)).chain(corner(x1 - r, y1 - r, 0.0)).chain(corner(x0 + r, y1 - r, 90.0)).collect();
    b.slab(&board, BOTTOM, 0.0, MAIN);
    b.m.floor(&all(&board), BOTTOM, 0x121212);
    b.m.closed(&all(&board), 0.0, ink(0x9A9A9A, 1.0, 0.7));

    // Tản nhôm bên trái: ốp cổng ngoài cao nhất, hai bậc thấp dần về phía CPU.
    let cover = [(246.5, 173.0), (353.5, 173.0), (353.5, 667.0), (317.0, 702.0), (246.5, 702.0)];
    let step = [(353.5, 173.0), (360.0, 181.0), (393.0, 186.5), (393.0, 611.0), (358.0, 647.0), (353.5, 647.0)];
    let low = [(393.0, 187.5), (422.0, 187.5), (422.0, 583.0), (394.0, 610.0)];
    b.slab(&low, 0.0, 29.0, MAIN);
    b.slab(&step, 0.0, 36.0, MAIN);
    b.slab(&cover, 0.0, 42.0, MAIN);
    b.rim(&low, 29.0, 0.4);
    b.rim(&step, 36.0, 0.4);
    b.rim(&cover, 42.0, 0.6);
    // Tấm chắn cổng.
    let shield = [(234.5, 115.0), (237.0, 105.0), (247.0, 115.0), (247.0, 712.0), (238.0, 718.0), (234.5, 709.0)];
    b.slab(&shield, -2.0, 44.0, MAIN);
    b.m.floor(&all(&shield), -2.0, 0x8A8A8A);
    b.rim(&shield, 44.0, 0.5);

    b.boxes(&[[269.0, 134.0, 333.0, 169.0]], 13.0);
    // Cuộn cảm, MOSFET, tụ.
    for i in 0..6 {
        let x = 470.0 + i as f32 * 26.6;
        b.boxes(&[[x, 198.0, x + 23.0, 232.0]], 6.5);
        b.boxes(&[[x + 3.5, 173.0, x + 22.5, 194.0]], 1.6);
    }
    b.posts(&[(486.0, 243.3), (512.5, 243.3), (539.0, 243.3), (638.7, 243.3)], 10.5, 0.0, 8.0);
    for i in 0..7 { b.posts(&[(438.0, 308.0 + i as f32 * 26.15)], 10.5, 0.0, 8.0) }
    b.posts(&[(323.0, 716.8), (348.0, 716.8), (323.0, 741.6), (348.0, 741.6)], 9.2, 0.0, 6.0);
    b.posts(&[(862.0, 359.0), (862.0, 383.3)], 10.3, 0.0, 8.0);
    b.boxes(&[[660.5, 182.5, 689.5, 211.5], [364.5, 665.5, 395.0, 697.0], [443.5, 191.5, 460.0, 208.0]], 1.4);
    b.boxes(&[[850.5, 221.0, 871.5, 242.0], [850.5, 249.0, 872.0, 267.0], [850.5, 270.0, 872.0, 288.0], [852.5, 307.0, 871.0, 325.0], [852.0, 328.0, 870.5, 347.0], [738.5, 640.5, 755.5, 661.0], [735.0, 672.0, 757.0, 696.0]], 3.0);

    // Đế CPU và hai tấm giữ tản.
    b.slab(&chamfer(501.0, 299.0, 681.0, 531.0, 6.0), 0.0, 5.0, MAIN);
    b.rim(&chamfer(501.0, 299.0, 681.0, 531.0, 6.0), 5.0, 0.35);
    let screws = [(520.5, 319.5), (661.0, 319.5), (520.5, 507.0), (661.0, 507.0)];
    b.posts(&screws, 9.0, 5.0, 7.0);
    for (y, s) in [(272.5, 1.0), (555.5, -1.0)] {
        let p = bracket(y, s);
        b.slab(&p, 0.0, 7.0, MAIN);
        b.rim(&p, 7.0, 0.3);
        b.posts(&[(505.5, y), (677.0, y)], 9.0, 7.0, 9.5);
    }

    // Khe RAM.
    for i in 0..2 {
        let x = i as f32 * PITCH;
        b.slab(&rect(774.0 + x, 159.0, 800.0 + x, 664.0), 0.0, 8.0, MAIN);
        for (y0, y1) in [(159.0, 175.0), (653.0, 664.0)] { b.slab(&rect(774.0 + x, y0, 799.5 + x, y1), 8.0, 14.0, MAIN) }
    }
    // Nguồn 24 chân, SATA, USB trong.
    b.boxes(&[[880.0, 287.0, 914.0, 453.0]], 13.0);
    b.boxes(&[[860.0, 494.0, 885.0, 546.5], [889.5, 494.0, 912.5, 546.5], [860.0, 549.5, 885.0, 602.0], [889.5, 549.5, 912.5, 602.0], [892.0, 457.5, 908.0, 490.5]], 8.5);
    b.boxes(&[[883.5, 615.0, 912.0, 697.0]], 8.0);
    // Khe PCIe và chốt giữ card.
    b.slab(&rect(414.0, 708.0, 771.0, 742.5), 0.0, 11.0, MAIN);
    b.rim(&rect(414.0, 708.0, 771.0, 742.5), 11.0, 0.35);
    b.slab(&[(806.0, 699.0), (839.0, 699.0), (839.0, 753.0), (806.0, 753.0), (806.0, 731.0), (822.0, 731.0), (822.0, 720.0), (806.0, 720.0)], 0.0, 12.0, MAIN);
}

/// Chân cắm quạt vẽ bằng khối, để đổi được màu theo trạng thái.
fn header(m: &mut Model, g: Group, x: f32, y: f32) {
    m.group(g);
    let (a, b) = (mm((x - 9.0, y - 20.0)), mm((x + 9.0, y + 20.0)));
    let body = rect(a.0, a.1, b.0, b.1);
    m.block(&body, 0.0, 6.0, 0x303030, ink(0xFFFFFF, 1.6, 1.0));
    m.face(&rect(b.0 - 1.5, a.1 + 1.6, b.0 - 0.4, b.1 - 1.6), 6.0, 0xFFFFFF, 0.55);
    for i in 0..4 {
        let (cx, cy) = ((a.0 + b.0) / 2.0 - 0.7, a.1 + 1.6 + i as f32 * 2.35);
        m.face(&rect(cx - 0.55, cy - 0.55, cx + 0.55, cy + 0.55), 6.0, 0xFFFFFF, 1.0);
    }
}

/// Tên và vị trí các cổng, theo sách hướng dẫn của MSI. Độ cao tính bằng mm; số âm là ở mặt sau.
pub const SOCKETS: [(&str, P, f32); 19] = [
    ("CPU_PWR1", (301.0, 152.0), 13.0), ("DIMMA1", (787.0, 250.0), 34.0), ("DIMMB1", (833.0, 290.0), 34.0),
    ("CPU_FAN1", (872.5, 192.0), 6.0), ("PUMP_FAN1", (902.0, 222.0), 6.0), ("ATX_PWR1", (897.0, 370.0), 13.0),
    ("SATA4 | SATA3", (886.0, 520.0), 8.5), ("SATA2 | SATA1", (886.0, 576.0), 8.5),
    ("JUSB1", (900.0, 474.0), 8.5), ("JUSB2", (898.0, 656.0), 8.0), ("JARGB_V2", (850.0, 687.0), 5.0), ("SYS_FAN1", (770.0, 685.0), 6.0),
    ("PCI_E1", (600.0, 725.0), 11.0), ("M2_1", (708.0, 642.0), 5.0), ("JUSB3", (499.0, 694.0), 5.0), ("JFP1", (436.0, 694.0), 5.0), ("JAUD1", (374.0, 700.0), 5.0),
    ("JFP2 | JCI1 | JOCFS1", (330.0, 668.0), 42.0), ("M2_2", (459.0, 642.0), -5.0),
];
/// Các hàng chân nhỏ: góc trái trên, số cột, số hàng.
fn pins(m: &mut Model) {
    m.group(Group::Board);
    for (x, y, n, k) in [(356.0, 693.0, 4, 2), (418.0, 688.0, 4, 2), (481.0, 688.0, 4, 2), (845.0, 672.0, 1, 4), (389.0, 671.0, 3, 1), (366.0, 664.0, 1, 2), (378.0, 657.0, 2, 1)] {
        let (a, b) = (mm((x, y)), mm((x + n as f32 * 9.6, y + k as f32 * 7.6)));
        m.block(&rect(a.0, a.1, b.0, b.1), 0.0, 2.0, 0x1A1A1A, ink(0x8C8C8C, 1.0, 0.7));
        for i in 0..n {
            for j in 0..k {
                let c = mm((x + 4.8 + i as f32 * 9.6, y + 3.8 + j as f32 * 7.6));
                m.line3(&[[c.0, c.1, 2.0], [c.0, c.1, 5.0]], ink(0xC8C8C8, 1.8, 1.0));
            }
        }
    }
}

/// SSD M.2 và những thứ nằm dưới tấm EDGE.
fn under(m: &mut Model, ssd: &str) {
    m.group(Group::Board);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| { let (a, b) = (mm((x0, y0)), mm((x1, y1))); rect(a.0, a.1, b.0, b.1) };
    let line = |k: f32| ink(0x8C8C8C, 1.0, k);
    // Chipset, chân cắm M.2, trụ vít.
    m.block(&r(590.0, 606.0, 676.0, 690.0), 0.0, 1.6, 0x1E1E1E, line(0.7));
    m.block(&r(612.0, 628.0, 654.0, 668.0), 1.6, 2.4, 0x3C3C3C, line(0.8));
    m.block(&r(700.0, 598.0, 716.0, 686.0), 0.0, 5.0, 0x262626, line(0.9));
    m.cylinder(mm((403.0, 640.0)), 1.6, 0.0, 3.0, 0x8C8C8C, line(0.9));
    for i in 0..9 {
        let y = 604.0 + i as f32 * 8.6;
        m.line(&[mm((440.0 + (i % 3) as f32 * 14.0, y)), mm((560.0, y)), mm((586.0, y + 4.0))], 0.0, line(0.22));
    }

    m.group(Group::Dev(2));
    let edge = |k: f32| ink(HOT, 1.3, k);
    let body = [(402.0, 598.0), (402.0, 632.0), (408.0, 636.0), (408.0, 646.0), (402.0, 650.0), (402.0, 684.0), (704.0, 684.0), (704.0, 598.0)];
    m.block(&all(&body), 5.0, 5.9, 0x3A0A10, edge(1.0));
    for (x0, x1) in [(428.0, 494.0), (504.0, 570.0), (584.0, 624.0), (636.0, 676.0)] { m.block(&r(x0, 606.0, x1, 676.0), 5.9, 7.2, 0x57101A, edge(0.8)) }
    for i in 0..16 { let y = 602.0 + i as f32 * 5.0; m.face(&r(690.0, y, 703.0, y + 2.6), 5.9, 0xD8B8B8, 0.9) }
    // Nhãn dán.
    m.face(&r(424.0, 624.0, 578.0, 658.0), 7.25, 0x14060A, 0.88);
    m.closed(&r(424.0, 624.0, 578.0, 658.0), 7.3, edge(0.7));
    let h = (36.0 / text_width(ssd, 1.0)).min(4.6);
    let y = mm((0.0, 641.0)).1 - h / 2.0;
    m.text(ssd, (mm((501.0, 0.0)).0 - text_width(ssd, h) / 2.0, y), h, 0.0, 7.3, ink(0xFFFFFF, 1.4, 1.0));
}

/// `ssd` là chữ in trên SSD ở mặt trước và SSD ở mặt sau.
pub fn build(ssd: [&str; 2], tex: &[Texture; IMAGES]) -> Model {
    let mut m = Model::default();
    let mut b = Maker { m: &mut m, tex };
    front(&mut b);
    b.m.group(Group::Plate);
    b.slab(&EDGE, PLATE_Z - 5.0, PLATE_Z, PLATE);
    b.rim(&EDGE, PLATE_Z, 0.75);
    b.m.group(Group::Rotor);
    let blades: Vec<P> = circle((636.3, 653.8), 45.4, 28);
    b.m.skin(&all(&blades), &blades.iter().map(|p| uv(*p, FAN)).collect::<Vec<_>>(), PLATE_Z - 0.8, FAN, 1.0);
    for (i, g) in [Group::Dev(0), Group::Dev(1)].into_iter().enumerate() {
        b.m.group(g);
        let p = MODULE.map(|p| (p.0 + i as f32 * PITCH, p.1));
        b.slab(&p, 8.0, 34.0, RAM);
        b.m.closed(&all(&p), 34.0, ink(HOT, 1.0, 0.8));
        // Chip và viền trên hai mặt bên.
        for (x, dx) in [(769.0, -0.15), (801.0, 0.15)] {
            let x = mm((x + i as f32 * PITCH, 0.0)).0 + dx;
            for j in 0..8 {
                let y = mm((0.0, 214.0 + j as f32 * 48.0 + if j > 3 { 20.0 } else { 0.0 })).1;
                let q = [[x, y, 15.0], [x, y + 9.5, 15.0], [x, y + 9.5, 28.0], [x, y, 28.0]];
                b.m.decal3(&q, 0x2A0509, 0.9);
                b.m.line3(&[q[0], q[1], q[2], q[3], q[0]], ink(HOT, 1.0, 0.45));
            }
        }
        b.m.closed(&all(&p), 11.5, ink(HOT, 1.0, 0.35));
    }
    header(&mut m, Group::CpuFan, 872.5, 205.0);
    header(&mut m, Group::PumpFan, 902.0, 205.0);
    header(&mut m, Group::SysFan, 770.0, 685.0);
    pins(&mut m);
    io::build(&mut m);
    under(&mut m, ssd[0]);
    back::build(&mut m, &tex[BACK]);
    back::drive(&mut m, ssd[1]);
    m
}
