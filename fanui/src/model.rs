//! Mô hình main gồm khối, mảng màu và đường nét, tính bằng mm.
//! Gốc ở góc trái trên của bo mạch 170 x 170: x sang phải, y xuống dưới, z đi ra khỏi bo mạch về phía người xem.
use crate::{raster::*, strokefont};

pub const BG: u32 = 0x101010;
pub const RED: u32 = 0xE3182D;
pub const HOT: u32 = 0xFF3545;
pub const WHITE: u32 = 0xF4F4F4;

/// Kim loại: ngả xanh ở phía trái trên, ngả tím ở phía phải dưới. Dùng với `fade`.
/// Nhựa đen của các chân cắm.
pub const PLASTIC: u32 = 0x161616;

/// Màu tối dần về nền: k = 1 là màu gốc, k = 0 là màu nền.
pub fn shade(c: u32, k: f32) -> u32 { mix(BG, c, k) }

/// Màu đều (viết thẳng 0xRRGGBB) hoặc chuyển dần giữa hai điểm (`fade`).
#[derive(Clone, Copy)]
pub struct Paint { a: P, b: P, c: [u32; 2] }
impl From<u32> for Paint {
    fn from(c: u32) -> Self { Self { a: (0.0, 0.0), b: (1.0, 0.0), c: [c, c] } }
}
/// Màu chuyển dần từ `c0` tại điểm `a` sang `c1` tại điểm `b`.
pub fn fade(a: P, b: P, c0: u32, c1: u32) -> Paint { Paint { a, b, c: [c0, c1] } }
impl Paint {
    fn t(&self, p: P) -> f32 {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        ((p.0 - self.a.0) * dx + (p.1 - self.a.1) * dy) / (dx * dx + dy * dy).max(1e-6)
    }
    fn at(&self, p: P) -> u32 { mix(self.c[0], self.c[1], self.t(p)) }
}

/// Nét vẽ: bề rộng theo điểm ảnh logic (1.0 là nét mảnh), độ đậm 0..1.
#[derive(Clone, Copy)]
pub struct Ink { pub paint: Paint, pub width: f32, pub alpha: f32 }
pub fn ink(paint: impl Into<Paint>, width: f32, alpha: f32) -> Ink { Ink { paint: paint.into(), width, alpha } }

/// Nhóm quyết định màu và chuyển động lúc chạy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Group {
    /// Phần còn lại của main: giữ nguyên màu đã vẽ, mờ đi khi có thiết bị được làm nổi bật.
    #[default]
    Board,
    /// Vẽ bằng trắng/xám; lúc chạy nhuộm theo nhiệt độ CPU.
    Cpu,
    /// Tấm EDGE che SSD: nhấc lên khi SSD đang cắm.
    Plate,
    /// Cánh quạt chipset gắn trên tấm EDGE: quay quanh `ROTOR`.
    Rotor,
    /// Thanh RAM hoặc SSD số mấy: chỉ hiện khi đang cắm.
    Dev(u8),
    /// Như trên nhưng nằm ở mặt sau main.
    DevBack(u8),
    /// Chân cắm quạt: vẽ bằng trắng/xám; lúc chạy nhuộm theo trạng thái có quạt hay không.
    CpuFan,
    PumpFan,
    SysFan,
    /// Mặt sau bo mạch: chỉ vẽ khi nhìn từ phía sau.
    Back,
    /// Nắp máy xách tay, vẽ lúc đóng: quay quanh `HINGE` theo `Look::lid`.
    Lid,
    /// Như `Lid` nhưng nhuộm theo nhiệt độ CPU như `Cpu`.
    LidCpu,
}
/// Nhiều nhất chừng này thanh RAM và SSD được vẽ.
pub const DEVS: usize = 8;
/// Độ cao của mặt sau bo mạch.
pub const BOTTOM: f32 = -1.6;
/// Số thứ tự của ảnh mặt sau trong các ảnh dán.
pub const BACK: usize = 4;
pub const ROTOR: P = (97.77, 133.79);
pub const ROTOR_RADIUS: f32 = 11.7;
/// Trục bản lề của nắp máy xách tay, song song với trục x: y và z (mm).
pub const HINGE: P = (23.5, 10.5);

/// Điểm `p` của nắp (vẽ lúc đóng) khi nắp mở `lid` độ.
pub fn swing(p: [f32; 3], lid: f32) -> [f32; 3] { let (s, c) = lid.to_radians().sin_cos(); hinge(p, s, c) }
fn hinge(p: [f32; 3], s: f32, c: f32) -> [f32; 3] {
    let (y, z) = (p[1] - HINGE.0, p[2] - HINGE.1);
    [p[0], HINGE.0 + y * c - z * s, HINGE.1 + y * s + z * c]
}

pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> [P; 4] { [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] }
/// Chữ nhật vát bốn góc.
pub fn chamfer(x0: f32, y0: f32, x1: f32, y1: f32, c: f32) -> [P; 8] {
    [(x0 + c, y0), (x1 - c, y0), (x1, y0 + c), (x1, y1 - c), (x1 - c, y1), (x0 + c, y1), (x0, y1 - c), (x0, y0 + c)]
}
/// Hình tròn gồm `n` đỉnh.
pub fn circle(c: P, r: f32, n: usize) -> Vec<P> {
    (0..n).map(|i| { let a = i as f32 / n as f32 * std::f32::consts::TAU; (c.0 + r * a.cos(), c.1 + r * a.sin()) }).collect()
}
fn sides(r: f32) -> usize { ((r * 3.0 + 8.0) as usize).min(40) }
fn area(p: &[P]) -> f32 {
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.0 * b.1 - b.0 * a.1 }).sum()
}

struct Face { pts: Vec<[f32; 3]>, t: Vec<f32>, c: [u32; 2], alpha: f32, group: Group }
struct Line { a: [f32; 3], b: [f32; 3], c: [u32; 2], width: f32, alpha: f32, group: Group }

#[derive(Default)]
pub struct Model { skins: Vec<Skin>, solids: Vec<Face>, decals: Vec<Face>, lines: Vec<Line>, group: Group }

impl Model {
    /// Những thứ thêm vào sau lệnh này thuộc nhóm `g`.
    pub fn group(&mut self, g: Group) { self.group = g }

    /// Khối đứng, đáy `base`, từ độ cao `z0` lên `z1`. Che các vật phía sau. `edge` là nét viền.
    pub fn block(&mut self, base: &[P], z0: f32, z1: f32, fill: impl Into<Paint>, edge: Ink) {
        self.prism(base, z0, z1, fill.into(), edge, true)
    }
    /// Khối có mặt bên nghiêng: đáy `base` ở `z0`, mặt trên `top` (cùng số đỉnh, cùng thứ tự) ở `z1`.
    /// `side` là màu mặt bên, `fill` là màu mặt trên.
    #[allow(clippy::too_many_arguments)]
    pub fn taper(&mut self, base: &[P], top: &[P], z0: f32, z1: f32, side: u32, fill: impl Into<Paint>, edge: Ink) {
        let (mut base, mut top) = (base.to_vec(), top.to_vec());
        if area(&base) < 0.0 { base.reverse(); top.reverse() }
        let (group, n, faint) = (self.group, base.len(), Ink { alpha: edge.alpha * 0.4, ..edge });
        for i in 0..n {
            let j = (i + 1) % n;
            let (p, q, a, b) = (base[i], base[j], top[i], top[j]);
            let d = (q.0 - p.0).hypot(q.1 - p.1);
            if d < 1e-3 { continue }
            // Mặt càng ngả lên trên càng sáng.
            let run = ((a.0 + b.0 - p.0 - q.0) / 2.0).hypot((a.1 + b.1 - p.1 - q.1) / 2.0);
            let up = run / run.hypot(z1 - z0).max(1e-6);
            let light = 0.5 - 0.17 * (q.1 - p.1) / d + 0.17 * (q.0 - p.0) / d + 0.3 * up;
            self.solids.push(Face {
                pts: vec![[p.0, p.1, z0], [q.0, q.1, z0], [b.0, b.1, z1], [a.0, a.1, z1]], t: vec![0.0; 4],
                c: [shade(side, light); 2], alpha: 1.0, group,
            });
            self.line3(&[[p.0, p.1, z0], [a.0, a.1, z1]], faint);
        }
        self.solids.push(Self::flat(&top, z1, fill.into(), 1.0, group));
        let back: Vec<P> = base.iter().rev().copied().collect();
        self.solids.push(Self::flat(&back, z0, shade(side, 0.6).into(), 1.0, group));
        self.closed(&top, z1, edge);
        self.closed(&base, z0, faint);
    }
    /// Mặt phẳng bất kỳ che các vật phía sau, chỉ thấy từ phía `out`; sáng tối theo hướng đó.
    pub fn solid(&mut self, pts: &[[f32; 3]], out: [f32; 3], fill: u32) {
        let n = (0..pts.len()).fold([0.0; 3], |n, i| {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            [n[0] + a[1] * b[2] - a[2] * b[1], n[1] + a[2] * b[0] - a[0] * b[2], n[2] + a[0] * b[1] - a[1] * b[0]]
        });
        let mut pts = pts.to_vec();
        if n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.0 { pts.reverse() }
        let l = out.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let [x, y, z] = out.map(|v| v / l);
        let side = 0.5 - 0.17 * x - 0.17 * y;
        let light = if z >= 0.0 { side + (1.0 - side) * z } else { side + (0.6 - side) * -z };
        let t = vec![0.0; pts.len()];
        self.solids.push(Face { pts, t, c: [shade(fill, light); 2], alpha: 1.0, group: self.group });
    }
    /// Khối trụ tròn.
    pub fn cylinder(&mut self, c: P, r: f32, z0: f32, z1: f32, fill: impl Into<Paint>, edge: Ink) {
        self.prism(&circle(c, r, sides(r)), z0, z1, fill.into(), edge, false)
    }
    #[allow(clippy::too_many_arguments)]
    fn prism(&mut self, base: &[P], z0: f32, z1: f32, fill: Paint, edge: Ink, corners: bool) {
        let mut base = base.to_vec();
        if area(&base) < 0.0 { base.reverse() }
        let group = self.group;
        for i in 0..base.len() {
            let (p, q) = (base[i], base[(i + 1) % base.len()]);
            let n = (q.0 - p.0).hypot(q.1 - p.1);
            if n < 1e-3 { continue }
            // Đèn ở góc trái trên: mặt bên quay về phía đó thì sáng hơn.
            let light = 0.5 - 0.17 * (q.1 - p.1) / n + 0.17 * (q.0 - p.0) / n;
            self.solids.push(Face {
                pts: vec![[p.0, p.1, z0], [q.0, q.1, z0], [q.0, q.1, z1], [p.0, p.1, z1]], t: vec![0.0, 1.0, 1.0, 0.0],
                c: [shade(fill.at(p), light), shade(fill.at(q), light)], alpha: 1.0, group,
            });
            if corners { self.line3(&[[p.0, p.1, z0], [p.0, p.1, z1]], Ink { alpha: edge.alpha * 0.4, ..edge }) }
        }
        // Mặt chính giữ nguyên màu, mặt đối diện tối hơn.
        let dark = Paint { c: fill.c.map(|c| shade(c, 0.6)), ..fill };
        let faint = Ink { alpha: edge.alpha * 0.4, ..edge };
        self.solids.push(Self::flat(&base, z1, fill, 1.0, group));
        let back: Vec<P> = base.iter().rev().copied().collect();
        self.solids.push(Self::flat(&back, z0, dark, 1.0, group));
        self.closed(&base, z1, edge);
        self.closed(&base, z0, faint);
    }
    fn flat(pts: &[P], z: f32, fill: Paint, alpha: f32, group: Group) -> Face {
        Face { pts: pts.iter().map(|p| [p.0, p.1, z]).collect(), t: pts.iter().map(|p| fill.t(*p)).collect(), c: fill.c, alpha, group }
    }
    /// Mảng màu dán lên mặt phẳng ở độ cao `z`. Cái thêm sau đè lên cái trước.
    pub fn face(&mut self, pts: &[P], z: f32, fill: impl Into<Paint>, alpha: f32) {
        self.decals.push(Self::flat(pts, z, fill.into(), alpha, self.group));
    }
    /// Dán ảnh số `tex` lên một mặt phẳng ở độ cao `z`.
    pub fn skin(&mut self, pts: &[P], uv: &[P], z: f32, tex: usize, alpha: f32) {
        // Mặt trước đi theo chiều kim đồng hồ, mặt sau thì ngược lại.
        let flip = (area(pts) < 0.0) != (self.group == Group::Back);
        let (mut pts, mut uv): (Vec<[f32; 3]>, Vec<P>) = (pts.iter().map(|p| [p.0, p.1, z]).collect(), uv.to_vec());
        if flip { pts.reverse(); uv.reverse() }
        self.skins.push(Skin { pts, uv, tex, group: self.group, alpha });
    }
    /// Dán ảnh lên một mặt phẳng bất kỳ, chỉ thấy từ phía mà các đỉnh đi theo chiều kim đồng hồ.
    pub fn skin3(&mut self, pts: &[[f32; 3]], uv: &[P], tex: usize) {
        self.skins.push(Skin { pts: pts.to_vec(), uv: uv.to_vec(), tex, group: self.group, alpha: 1.0 });
    }
    /// Mặt bên của khối, `color` cho màu tại từng đỉnh. Không có mặt trên.
    pub fn walls(&mut self, base: &[P], z0: f32, z1: f32, color: impl Fn(P) -> u32, alpha: f32) {
        let out = if area(base) < 0.0 { -1.0 } else { 1.0 };
        for i in 0..base.len() {
            let (mut p, mut q) = (base[i], base[(i + 1) % base.len()]);
            if out < 0.0 { std::mem::swap(&mut p, &mut q) }
            let n = (q.0 - p.0).hypot(q.1 - p.1);
            if n < 1e-3 { continue }
            let light = 0.62 - 0.2 * (q.1 - p.1) / n + 0.16 * (q.0 - p.0) / n;
            self.solids.push(Face {
                pts: vec![[p.0, p.1, z0], [q.0, q.1, z0], [q.0, q.1, z1], [p.0, p.1, z1]], t: vec![0.0, 1.0, 1.0, 0.0],
                c: [shade(color(p), light), shade(color(q), light)], alpha, group: self.group,
            });
        }
    }
    /// Mặt đáy của khối, chỉ thấy khi nhìn từ phía sau.
    pub fn floor(&mut self, base: &[P], z: f32, color: u32) {
        let mut p = base.to_vec();
        if area(&p) > 0.0 { p.reverse() }
        self.solids.push(Self::flat(&p, z, color.into(), 1.0, self.group));
    }
    /// Mảng màu trên mặt phẳng bất kỳ.
    pub fn decal3(&mut self, pts: &[[f32; 3]], color: u32, alpha: f32) {
        self.decals.push(Face { pts: pts.to_vec(), t: vec![0.0; pts.len()], c: [color; 2], alpha, group: self.group });
    }

    /// Đường gấp khúc ở độ cao `z`.
    pub fn line(&mut self, pts: &[P], z: f32, ink: Ink) {
        for s in pts.windows(2) { self.segment([s[0].0, s[0].1, z], [s[1].0, s[1].1, z], ink) }
    }
    /// Đường khép kín ở độ cao `z`.
    pub fn closed(&mut self, pts: &[P], z: f32, ink: Ink) {
        self.line(pts, z, ink);
        if let (Some(a), Some(b)) = (pts.last(), pts.first()) { self.line(&[*a, *b], z, ink) }
    }
    /// Đường gấp khúc với độ cao riêng từng điểm.
    pub fn line3(&mut self, pts: &[[f32; 3]], ink: Ink) {
        for s in pts.windows(2) { self.segment(s[0], s[1], ink) }
    }
    fn segment(&mut self, a: [f32; 3], b: [f32; 3], ink: Ink) {
        let c = [ink.paint.at((a[0], a[1])), ink.paint.at((b[0], b[1]))];
        self.lines.push(Line { a, b, c, width: ink.width, alpha: ink.alpha, group: self.group });
    }
    /// Chữ in hoa (A-Z, 0-9, dấu thường dùng), không có dấu tiếng Việt. `at` là góc trái trên,
    /// `height` là chiều cao chữ (mm), `angle` là góc quay theo chiều kim đồng hồ (độ).
    pub fn text(&mut self, s: &str, at: P, height: f32, angle: f32, z: f32, ink: Ink) { self.letters(s, at, height, angle, z, ink, 1.0) }
    /// Chữ đọc được khi nhìn từ phía sau main. `at` là góc trên nằm bên trái của người nhìn.
    pub fn text_behind(&mut self, s: &str, at: P, height: f32, z: f32, ink: Ink) { self.letters(s, at, height, 0.0, z, ink, -1.0) }
    /// Chữ trên mặt quay về phía z âm, đầu chữ hướng về phía y lớn (như màn hình trong nắp máy xách tay).
    /// `at` là góc trái trên của chữ khi nhìn từ phía đó.
    pub fn text_under(&mut self, s: &str, at: P, height: f32, z: f32, ink: Ink) { self.letters(s, at, height, 180.0, z, ink, -1.0) }
    #[allow(clippy::too_many_arguments)]
    fn letters(&mut self, s: &str, at: P, height: f32, angle: f32, z: f32, ink: Ink, flip: f32) {
        let (sin, cos) = angle.to_radians().sin_cos();
        for (i, c) in s.chars().enumerate() {
            let x0 = i as f32 * strokefont::ADVANCE;
            for stroke in strokefont::strokes(c) {
                let pts: Vec<P> = stroke.iter().map(|(x, y)| ((x0 + x) * height * flip, y * height)).map(|(x, y)| (at.0 + x * cos - y * sin, at.1 + x * sin + y * cos)).collect();
                self.line(&pts, z, ink);
            }
        }
    }
    /// Số đoạn thẳng và mặt, để theo dõi độ nặng.
    pub fn size(&self) -> (usize, usize) { (self.lines.len(), self.skins.len() + self.solids.len() + self.decals.len()) }
    /// Mọi đỉnh của mô hình kèm nhóm, khi nắp mở `lid` độ.
    pub fn points(&self, lid: f32) -> Vec<([f32; 3], Group)> {
        let faces = self.skins.iter().flat_map(|f| f.pts.iter().map(move |p| (*p, f.group)));
        let faces = faces.chain(self.solids.iter().chain(&self.decals).flat_map(|f| f.pts.iter().map(move |p| (*p, f.group))));
        let all = faces.chain(self.lines.iter().flat_map(|l| [(l.a, l.group), (l.b, l.group)]));
        all.map(|(p, g)| (if matches!(g, Group::Lid | Group::LidCpu) { swing(p, lid) } else { p }, g)).collect()
    }
}
/// Bề ngang của dòng chữ (mm).
pub fn text_width(s: &str, height: f32) -> f32 { (s.chars().count() as f32 * strokefont::ADVANCE - 1.6 / 6.0).max(0.0) * height }

/// Khoảng cách từ mắt đến main (mm).
const EYE: f32 = 1500.0;
/// Điểm trên main nằm giữa khung hình và là tâm xoay.
pub const MIDDLE: P = (82.0, 77.0);

pub struct Camera { s: f32, c: f32, sp: f32, cp: f32, turn: (f32, f32), center: P, pub scale: f32 }
impl Camera {
    /// Main đứng quay mặt về phía người xem. `yaw` xoay quanh trục dọc, `pitch` ngả lên xuống (độ);
    /// cả hai bằng 0 là nhìn thẳng vào mặt main. `scale` là số điểm ảnh trên 1 mm.
    pub fn new(yaw: f32, pitch: f32, center: P, scale: f32) -> Self {
        let ((s, c), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
        Self { s, c, sp, cp, turn: (0.0, 1.0), center, scale }
    }
    /// Xoay main tại chỗ quanh trục vuông góc với nó, trước khi xoay ngang và ngả.
    pub fn spun(self, spin: f32) -> Self { Self { turn: spin.to_radians().sin_cos(), ..self } }
    /// Đang nhìn thấy mặt sau của main.
    pub fn behind(&self) -> bool { self.c * self.cp < 0.12 }
    pub fn project(&self, p: [f32; 3]) -> V {
        let (x, y) = (p[0] - MIDDLE.0, p[1] - MIDDLE.1);
        let (x, y) = (x * self.turn.1 - y * self.turn.0, x * self.turn.0 + y * self.turn.1);
        let (x, z) = (x * self.c + p[2] * self.s, p[2] * self.c - x * self.s);
        let (y, z) = (y * self.cp - z * self.sp, y * self.sp + z * self.cp);
        let w = 1.0 / (1.0 - z / EYE);
        (self.center.0 + x * self.scale * w, self.center.1 + y * self.scale * w, w)
    }
}

/// Trạng thái hiển thị của mô hình.
#[derive(Clone, Copy)]
pub struct Look {
    /// Số điểm ảnh thật cho một điểm ảnh logic.
    pub unit: f32,
    /// Màu của CPU theo nhiệt độ.
    pub heat: u32,
    /// Góc cánh quạt chipset (độ).
    pub rotor: f32,
    /// Vệt mờ chuyển động của cánh quạt: cung quét được (độ) ngược chiều quay từ `rotor`, 0 là nét sắc.
    pub blur: f32,
    /// Từng thanh RAM, SSD: 0 là đã rút, 1 là đang cắm.
    pub installed: [f32; DEVS],
    /// Màu của CPU_FAN1, PUMP_FAN1, SYS_FAN1.
    pub headers: [u32; 3],
    /// Tấm EDGE đang nhấc cao bao nhiêu mm, và độ đục của nó.
    pub plate: (f32, f32),
    /// Nắp máy xách tay mở bao nhiêu độ: 0 là đóng.
    pub lid: f32,
}
/// Mặt phẳng dán ảnh. `uv` là vị trí trong ảnh theo điểm ảnh.
struct Skin { pts: Vec<[f32; 3]>, uv: Vec<P>, tex: usize, group: Group, alpha: f32 }
/// Dương là mặt đang quay về phía người xem.
fn turn(p: &[V]) -> f32 { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.0 * b.1 - b.0 * a.1 }).sum() }
struct Tone { tint: Option<u32>, dim: f32, alpha: f32, raise: f32 }

impl Look {
    fn tone(&self, g: Group) -> Tone {
        let plain = Tone { tint: None, dim: 1.0, alpha: 1.0, raise: 0.0 };
        // Thiết bị trượt từ trên xuống khi cắm vào.
        let device = |k: f32| Tone { tint: None, dim: 1.0, alpha: k, raise: (1.0 - k) * 34.0 };
        match g {
            Group::Board | Group::Back | Group::Lid => plain,
            Group::Plate | Group::Rotor => Tone { alpha: self.plate.1, raise: self.plate.0, ..plain },
            Group::Cpu | Group::LidCpu => Tone { tint: Some(self.heat), dim: 1.0, ..plain },
            Group::Dev(i) => device(self.installed.get(i as usize).copied().unwrap_or(0.0)),
            Group::DevBack(i) => { let t = device(self.installed.get(i as usize).copied().unwrap_or(0.0)); Tone { raise: -t.raise, ..t } }
            Group::CpuFan => Tone { tint: Some(self.headers[0]), dim: 1.0, ..plain },
            Group::PumpFan => Tone { tint: Some(self.headers[1]), dim: 1.0, ..plain },
            Group::SysFan => Tone { tint: Some(self.headers[2]), dim: 1.0, ..plain },
        }
    }
}

impl Model {
    pub fn draw(&self, s: &mut Space, cam: &Camera, look: &Look, tex: &[Texture]) {
        let (sin, cos) = look.rotor.to_radians().sin_cos();
        let (ls, lc) = look.lid.to_radians().sin_cos();
        let place = |p: [f32; 3], g: Group, raise: f32| {
            let mut p = [p[0], p[1], p[2] + raise];
            if g == Group::Rotor {
                let (x, y) = (p[0] - ROTOR.0, p[1] - ROTOR.1);
                (p[0], p[1]) = (ROTOR.0 + x * cos - y * sin, ROTOR.1 + x * sin + y * cos);
            }
            if matches!(g, Group::Lid | Group::LidCpu) { p = hinge(p, ls, lc) }
            cam.project(p)
        };
        // Vệt mờ dưới nửa điểm ảnh ở mép cánh thì bỏ; không thì các mẫu cách nhau chừng 3 điểm ảnh ở mép để vệt liền mạch.
        let arc = ROTOR_RADIUS * cam.scale * look.blur.max(0.0).to_radians();
        let copies = if arc < 0.5 { 1 } else { (arc / 3.0).ceil() as usize + 1 }.min(24);
        let color = |c: u32, t: &Tone| shade(t.tint.map_or(c, |k| multiply(c, k)), t.dim);
        let near = |mm: f32| 1.0 + mm / EYE;
        let mut pts: Vec<V> = Vec::with_capacity(48);
        // Tấm EDGE có thể trong suốt nên phải vẽ sau cùng.
        for last in [false, true] {
        let hidden = |g: Group| matches!(g, Group::Plate | Group::Rotor) != last || g == Group::Back && !cam.behind();
        for f in &self.skins {
            let t = look.tone(f.group);
            if t.alpha <= 0.0 || hidden(f.group) { continue }
            pts.clear();
            pts.extend(f.pts.iter().map(|p| place(*p, f.group, t.raise)));
            if turn(&pts) <= 0.0 { continue }
            if f.group == Group::Rotor && copies > 1 {
                let c = (f.uv.iter().map(|p| p.0).sum::<f32>() / f.uv.len() as f32, f.uv.iter().map(|p| p.1).sum::<f32>() / f.uv.len() as f32);
                let radius = (f.uv[0].0 - c.0).hypot(f.uv[0].1 - c.1);
                s.skin_blur(&pts, &f.uv, &tex[f.tex], f.alpha * t.alpha, &Blur { centre: c, radius, turn: look.blur.to_radians(), copies });
                continue;
            }
            s.skin(&pts, &f.uv, &tex[f.tex], f.alpha * t.alpha);
        }
        for (list, solid) in [(&self.solids, true), (&self.decals, false)] {
            for f in list {
                let t = look.tone(f.group);
                if t.alpha <= 0.0 || hidden(f.group) { continue }
                pts.clear();
                pts.extend(f.pts.iter().map(|p| place(*p, f.group, t.raise)));
                // Mặt quay lưng về phía người xem thì bỏ qua.
                if solid && turn(&pts) <= 0.0 { continue }
                s.face(&pts, &f.t, [color(f.c[0], &t), color(f.c[1], &t)], f.alpha * t.alpha, if solid { 1.0 } else { near(0.35) }, solid);
            }
        }
        for l in &self.lines {
            let t = look.tone(l.group);
            if t.alpha <= 0.0 || hidden(l.group) { continue }
            s.edge(place(l.a, l.group, t.raise), place(l.b, l.group, t.raise), [color(l.c[0], &t), color(l.c[1], &t)], l.width * look.unit, l.alpha * t.alpha, near(0.7));
        }
        }
    }
}
