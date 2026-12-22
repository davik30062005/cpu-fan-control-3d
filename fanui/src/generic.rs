//! Main vẽ tay cho máy không có ảnh riêng: cho thấy có bao nhiêu khe RAM, khe M.2 và khe nào đang cắm.
//! Đơn vị mm như `model`, bo mạch đặt giữa tâm xoay `MIDDLE`. Từ 3 khe RAM trở lên thì vẽ theo kiểu micro-ATX
//! (các chi tiết thu nhỏ để vẫn vừa khoảng 170 x 170).
use crate::model::*;
use crate::raster::P;

/// Phần cứng cần thể hiện. `true` là đang cắm.
/// `pcie` là số khe card mở rộng, 0 là không biết.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape { pub ram: Vec<bool>, pub m2: Vec<bool>, pub sata: usize, pub pcie: usize }

/// Vị trí để gắn nhãn và dò con trỏ trên main.
pub struct Spots {
    pub cpu: (P, f32),
    pub ram: Vec<Spot>,
    pub m2: Vec<Spot>,
    pub vrm: (P, f32),
    pub chipset: (P, f32),
    pub pcie: (P, f32),
    /// Theo thứ tự chân quạt CPU, bơm, quạt thùng.
    pub fans: Vec<(P, f32)>,
    /// x0, y0, x1, y1 của bo mạch.
    pub hull: [f32; 4],
}
/// Một khe: chỗ gắn nhãn `at` ở độ cao `z`, đáy `base` để dò con trỏ, cao tới `top`.
pub struct Spot { pub at: P, pub z: f32, pub base: [P; 4], pub top: f32 }

/// Nhiều nhất chừng này khe M.2 và cổng SATA được vẽ.
const M2: usize = 6;
const SATA: usize = 8;
const SIDE: f32 = 170.0;
/// Góc trái trên của bo mạch.
const ORG: P = (MIDDLE.0 - SIDE / 2.0, MIDDLE.1 - SIDE / 2.0);

const PCB: u32 = 0x161719;
const TRACE: u32 = 0x42444C;
const SILK: u32 = 0x9A9A9A;
const METAL: u32 = 0x85878D;
const BRIGHT: u32 = 0xB4B6BB;
const DARK: u32 = 0x3A3C41;
const SLOT: u32 = 0x0A0A0A;
const GOLD: u32 = 0x9C8A5C;

fn at(x: f32, y: f32) -> P { (ORG.0 + x, ORG.1 + y) }
/// Chữ nhật theo tọa độ tính từ góc bo mạch.
fn r(x0: f32, y0: f32, x1: f32, y1: f32) -> [P; 4] { rect(ORG.0 + x0, ORG.1 + y0, ORG.0 + x1, ORG.1 + y1) }
fn cut(x0: f32, y0: f32, x1: f32, y1: f32, c: f32) -> [P; 8] { chamfer(ORG.0 + x0, ORG.1 + y0, ORG.0 + x1, ORG.1 + y1, c) }
fn edge(k: f32) -> Ink { ink(SILK, 1.0, k) }

/// Số nhóm thiết bị của khe M.2 thứ `j`; None khi đã hết chỗ (khi đó SSD được vẽ cố định).
fn device(ram: usize, j: usize) -> Option<u8> { (ram + j < DEVS).then(|| (ram + j) as u8) }

/// Chỗ đặt các thứ, khác nhau giữa hai cỡ bo. Số đo tính từ góc trái trên của bo mạch.
struct Plan {
    big: bool,
    /// Tâm đế CPU và nửa bề rộng, nửa bề cao của khung đế.
    cpu: P,
    half: P,
    /// Mép trái của từng khe RAM, hai đầu khe, bề ngang khe và độ cao thanh RAM.
    slots: Vec<f32>,
    ram: (f32, f32),
    slot: f32,
    module: f32,
    /// Bề ngang của ốp cổng sau.
    io: f32,
    /// Khe M.2: x0, y0, x1, y1.
    m2: Vec<[f32; 4]>,
}

fn plan(ram: usize, m2: usize, pcie: usize) -> Plan {
    let big = ram > 2 || pcie > 1;
    let split = ram > 4;
    let slots = (0..ram).map(|i| {
        if !big { 121.0 + i as f32 * 12.0 }
        else if !split { 105.0 + i as f32 * 9.0 }
        else if i < ram / 2 { 19.0 + i as f32 * 9.0 }
        else { 116.0 + (i - ram / 2) as f32 * 9.0 }
    }).collect();
    let m2 = if big {
        let two = m2 > 3;
        (0..m2).map(|j| {
            let (col, row) = if two { (j % 2, j / 2) } else { (0, j) };
            let y = [83.0, 113.0, 131.0][row];
            let (x0, x1) = if !two { (19.0, 99.0) } else if col == 0 { (15.0, 56.0) } else { (59.0, 100.0) };
            [x0, y, x1, y + 14.0]
        }).collect()
    } else if m2 > 2 {
        (0..m2).map(|j| {
            let (x, y) = ([21.0, 69.0][j % 2], [102.0, 118.0, 134.0][j / 2]);
            [x, y, x + 46.0, y + 14.0]
        }).collect()
    } else {
        (0..m2).map(|j| { let y = if m2 == 1 { 112.0 } else { 102.0 + j as f32 * 25.0 }; [28.0, y, 112.0, y + 21.0] }).collect()
    };
    let (cpu, half) = match (big, split) {
        (false, _) => ((77.0, 65.0), (26.0, 29.0)),
        (true, false) => ((66.0, 50.0), (22.0, 24.0)),
        (true, true) => ((84.5, 50.0), (22.0, 24.0)),
    };
    let (ends, slot, module, io) = if !big { ((13.0, 147.0), 7.0, 34.0, 18.0) } else if !split { ((8.0, 106.0), 5.6, 28.0, 14.0) } else { ((8.0, 80.0), 5.6, 28.0, 14.0) };
    Plan { big, cpu, half, slots, ram: ends, slot, module, io, m2 }
}

pub fn build(shape: &Shape) -> (Model, Spots) {
    let ram = &shape.ram[..shape.ram.len().min(DEVS)];
    let drives = &shape.m2[..shape.m2.len().min(M2)];
    let p = plan(ram.len(), drives.len(), shape.pcie);
    let mut m = Model::default();
    let mut spots = Spots {
        cpu: (at(p.cpu.0, p.cpu.1), 5.0), ram: vec![], m2: vec![], vrm: ((0.0, 0.0), 0.0), chipset: ((0.0, 0.0), 0.0),
        pcie: ((0.0, 0.0), 0.0), fans: vec![], hull: [ORG.0, ORG.1, ORG.0 + SIDE, ORG.1 + SIDE],
    };
    board(&mut m);
    traces(&mut m, &p);
    socket(&mut m, &p);
    spots.vrm = power(&mut m, &p);
    rear(&mut m, &p);
    (spots.chipset, spots.pcie) = slots(&mut m, &p, shape.pcie);
    sata(&mut m, &p, shape.sata.min(SATA));
    spots.fans = headers(&mut m, &p);

    for (i, (&x, &full)) in p.slots.iter().zip(ram).enumerate() {
        let (y0, y1) = p.ram;
        m.group(Group::Board);
        ram_slot(&mut m, x, p.slot, y0, y1);
        if full {
            m.group(Group::Dev(i as u8));
            module(&mut m, x, p.slot, y0, y1, p.module);
        }
        let top = if full { p.module } else { 9.0 };
        // Nhãn của các khe liền nhau đặt so le cho khỏi đè lên nhau.
        let y = y0 + (y1 - y0) * (0.2 + 0.2 * (i % 4) as f32);
        spots.ram.push(Spot { at: at(x + p.slot / 2.0, y), z: top, base: r(x - 0.7, y0, x + p.slot + 0.7, y1), top });
    }
    for (j, (&a, &full)) in p.m2.iter().zip(drives).enumerate() {
        let [x0, y0, x1, y1] = a;
        m.group(Group::Board);
        m2_slot(&mut m, a);
        if full {
            // Hết nhóm thiết bị thì SSD nằm cố định trên main.
            m.group(device(ram.len(), j).map_or(Group::Board, Group::Dev));
            drive(&mut m, a, j);
        }
        let top = if full { 4.0 } else { 2.5 };
        spots.m2.push(Spot { at: at((x0 + x1) / 2.0, (y0 + y1) / 2.0), z: top, base: r(x0, y0, x1, y1), top });
    }
    back(&mut m, &p);
    (m, spots)
}

fn board(m: &mut Model) {
    m.group(Group::Board);
    let outline = cut(0.0, 0.0, SIDE, SIDE, 4.0);
    m.block(&outline, BOTTOM, 0.0, PCB, edge(0.7));
    m.floor(&outline, BOTTOM, 0x121212);
    m.closed(&cut(1.6, 1.6, SIDE - 1.6, SIDE - 1.6, 3.2), 0.0, edge(0.16));
    for c in screws() {
        m.face(&circle(c, 3.6, 16), 0.0, 0x8C8C8C, 0.85);
        m.face(&circle(c, 1.9, 12), 0.0, BG, 1.0);
    }
}
fn screws() -> [P; 4] { [at(6.0, 135.0), at(153.0, 5.0), at(6.0, 164.0), at(151.0, 163.0)] }

/// Đường mạch mảnh và lỗ xuyên.
fn traces(m: &mut Model, p: &Plan) {
    m.group(Group::Board);
    let line = ink(TRACE, 1.0, 0.75);
    let (cx, cy) = p.cpu;
    // Bó đường đi ra từ đế CPU: ngang, gãy 45 độ, rồi ngang tiếp.
    let mut across = |from: f32, to: f32, bend: f32| {
        for i in 0..11 {
            let y = cy - 15.0 + i as f32 * 2.6;
            let mid = from + (to - from) * 0.45 + i as f32 * if bend > 0.0 { -0.7 } else { 0.7 };
            let d = bend.abs().min((to - from).abs() * 0.4);
            m.line(&[at(from, y), at(mid, y), at(mid + d * (to - from).signum(), y + d * bend.signum()), at(to, y + d * bend.signum())], 0.0, line);
        }
    };
    if let Some(x) = p.slots.iter().copied().filter(|x| *x > cx).reduce(f32::min) { across(cx + p.half.0, x, 5.0) } else { across(cx + p.half.0, 146.0, 7.0) }
    if let Some(x) = p.slots.iter().copied().filter(|x| *x < cx).reduce(f32::max) { across(cx - p.half.0, x + p.slot, -4.0) }
    let low = if p.big { 108.0 } else { 154.0 };
    for i in 0..10 {
        let x = cx - 14.0 + i as f32 * 2.5;
        let y = cy + p.half.1;
        m.line(&[at(x, y), at(x, y + 10.0 + i as f32), at(x - 8.0, y + 18.0 + i as f32), at(x - 8.0, low)], 0.0, line);
    }
    for i in 0..8 {
        let d = i as f32 * 2.3;
        m.line(&[at(cx + 8.0 + d, cy + p.half.1), at(cx + 8.0 + d, 94.0 - d * 0.5), at(118.0, 130.0 - d * 1.4), at(126.0, 130.0 - d * 1.4)], 0.0, line);
        m.line(&[at(136.0, 128.0 + d), at(148.0, 128.0 + d), at(153.0, 123.0 + d), at(157.0, 123.0 + d)], 0.0, line);
    }
    // Lỗ xuyên và linh kiện dán nhỏ, rải cố định.
    for i in 0..150u32 {
        let h = i.wrapping_mul(2654435761);
        let (x, y) = (5.0 + (h >> 8 & 1023) as f32 / 1023.0 * 160.0, 5.0 + (h >> 20 & 1023) as f32 / 1023.0 * 160.0);
        if i % 3 == 0 {
            m.face(&r(x, y, x + 2.0, y + 1.1), 0.0, 0x5C5E64, 0.8);
        } else {
            m.face(&r(x, y, x + 0.8, y + 0.8), 0.0, 0x70727A, 0.7);
        }
    }
}

fn socket(m: &mut Model, p: &Plan) {
    m.group(Group::Board);
    let ((cx, cy), (w, h)) = (p.cpu, p.half);
    let frame = cut(cx - w, cy - h, cx + w, cy + h, 3.0);
    m.block(&frame, 0.0, 2.6, DARK, edge(0.9));
    m.block(&cut(cx - w + 2.5, cy - 19.0, cx + w - 2.5, cy + 19.0, 2.0), 2.6, 3.8, METAL, ink(0xE6E6E6, 1.0, 0.55));
    // Nắp CPU: chỗ app viết nhiệt độ.
    m.block(&cut(cx - 17.0, cy - 16.0, cx + 17.0, cy + 16.0, 2.5), 3.8, 4.7, 0x55575D, ink(0xE6E6E6, 1.0, 0.5));
    m.group(Group::Cpu);
    m.closed(&cut(cx - 16.0, cy - 15.0, cx + 16.0, cy + 15.0, 2.0), 4.7, ink(0xFFFFFF, 1.2, 0.75));
    m.group(Group::Board);
    for y in [cy - h + 3.5, cy + h - 3.5] {
        m.block(&cut(cx - w * 0.6, y - 2.5, cx + w * 0.6, y + 2.5, 1.5), 2.6, 4.4, BRIGHT, edge(0.7));
        for x in [cx - w + 4.0, cx + w - 4.0] {
            m.cylinder(at(x, y), 2.2, 2.6, 5.0, BRIGHT, edge(0.8));
            m.face(&circle(at(x, y), 0.9, 8), 5.0, DARK, 1.0);
        }
    }
}

/// Khối tản nhiệt: đế tối và các lá nhôm. `along_x` là các lá xếp dọc theo trục x.
fn heatsink(m: &mut Model, a: [f32; 4], height: f32, along_x: bool) {
    let [x0, y0, x1, y1] = a;
    let base = height * 0.6;
    m.block(&cut(x0, y0, x1, y1, 2.0), 0.0, base, DARK, edge(0.8));
    let length = if along_x { x1 - x0 } else { y1 - y0 };
    let n = (length / 6.0).max(1.0) as usize;
    let pitch = length / n as f32;
    for i in 0..n {
        let s = i as f32 * pitch + pitch * 0.2;
        let e = s + pitch * 0.6;
        let fin = if along_x { r(x0 + s, y0 + 1.0, x0 + e, y1 - 1.0) } else { r(x0 + 1.0, y0 + s, x1 - 1.0, y0 + e) };
        m.block(&fin, base, height, METAL, ink(0xE6E6E6, 1.0, 0.45));
    }
}

fn coil(m: &mut Model, x: f32, y: f32, s: f32) {
    m.block(&r(x, y, x + s, y + s), 0.0, 5.5, 0x2C2D31, edge(0.65));
    m.face(&r(x + 1.2, y + 1.2, x + s - 1.2, y + s - 1.2), 5.5, 0x45474D, 1.0);
}
fn capacitor(m: &mut Model, x: f32, y: f32, radius: f32) {
    m.cylinder(at(x, y), radius, 0.0, 7.0, 0x74767C, edge(0.5));
    m.face(&circle(at(x, y), radius * 0.68, 12), 7.0, BRIGHT, 1.0);
    m.line(&[at(x - radius * 0.5, y), at(x + radius * 0.5, y)], 7.0, ink(DARK, 1.0, 0.9));
}

/// Tản nhiệt, cuộn cảm và tụ quanh đế. Trả chỗ gắn nhãn VRM.
fn power(m: &mut Model, p: &Plan) -> (P, f32) {
    m.group(Group::Board);
    let ((cx, cy), (w, h)) = (p.cpu, p.half);
    let split = p.slots.len() > 4;
    let (step, size) = if p.big { (6.4, 5.0) } else { (8.2, 6.6) };
    // Dàn trên.
    let top = [cx - w - 1.0, 3.0, cx + w + if p.big { 4.0 } else { 6.0 }, if p.big { 15.0 } else { 20.0 }];
    let tall = if p.big { 17.0 } else { 23.0 };
    heatsink(m, top, tall, true);
    let y = top[3] + 2.0;
    for i in 0..((2.0 * w) / step) as usize { coil(m, cx - w + i as f32 * step, y, size) }
    // Dàn bên trái; bo có khe RAM bên trái thì không còn chỗ.
    if !split {
        let x1 = cx - w - size - 5.0;
        heatsink(m, [p.io + 2.0, if p.big { 6.0 } else { 9.0 }, x1, cy + h + 2.0], tall + 4.0, false);
        for i in 0..((2.0 * h) / step) as usize { coil(m, x1 + 2.0, cy - h + 3.0 + i as f32 * step, size) }
    }
    for i in 0..5 { capacitor(m, cx - w + 5.0 + i as f32 * 7.0, cy + h + 4.0, if p.big { 2.0 } else { 2.6 }) }
    (at((top[0] + top[2]) / 2.0, (top[1] + top[3]) / 2.0), tall)
}

/// Ốp và mặt cổng phía sau.
fn rear(m: &mut Model, p: &Plan) {
    m.group(Group::Board);
    let (w, tall) = (p.io, if p.big { 30.0 } else { 40.0 });
    let end = if p.big { 76.0 } else { 108.0 };
    m.block(&cut(0.0, 5.0, w, end, 3.0), 0.0, tall, DARK, ink(0xE6E6E6, 1.0, 0.6));
    m.block(&[at(3.0, 12.0), at(w - 2.5, 16.0), at(w - 2.5, end - 26.0), at(3.0, end - 12.0)], tall, tall + 1.5, 0x55575D, edge(0.8));
    for i in 0..4 {
        let y = end - 18.0 + i as f32 * 3.6;
        m.line(&[at(3.0, y + 4.0), at(w - 3.0, y)], tall, ink(SILK, 1.2, 0.5));
    }
    // Tấm chắn và các cổng, nhìn từ bên trái.
    m.block(&r(-2.5, 7.0, 0.0, end - 2.0), 1.0, tall - 4.0, BRIGHT, edge(0.6));
    let x = ORG.0 - 2.8;
    let length = end - 14.0;
    let port = |m: &mut Model, a: f32, b: f32, z0: f32, z1: f32, color: u32| {
        let (ya, yb) = (ORG.1 + 9.0 + a * length, ORG.1 + 9.0 + b * length);
        m.decal3(&[[x, ya, z0], [x, yb, z0], [x, yb, z1], [x, ya, z1]], color, 1.0);
    };
    let k = (tall - 6.0) / 34.0;
    for (a, b) in [(0.03, 0.18), (0.22, 0.37), (0.41, 0.56)] {
        for z in [4.0, 14.0] {
            port(m, a, b, z * k, (z + 6.5) * k, 0x141414);
            port(m, a + 0.02, b - 0.02, (z + 2.2) * k, (z + 4.0) * k, 0x8A8A8A);
        }
    }
    port(m, 0.6, 0.76, 4.0 * k, 18.0 * k, 0x1A1A1A);
    port(m, 0.62, 0.66, 15.0 * k, 17.0 * k, GOLD);
    for z in [5.0, 13.0, 21.0] {
        port(m, 0.83, 0.93, z * k, (z + 6.0) * k, 0x2A2A2A);
        port(m, 0.86, 0.9, (z + 2.0) * k, (z + 4.0) * k, 0x000000);
    }
}

/// Khe PCIe, tản chipset, chân nguồn và vài tụ. Trả chỗ gắn nhãn chipset và PCIe.
fn slots(m: &mut Model, p: &Plan, count: usize) -> ((P, f32), (P, f32)) {
    m.group(Group::Board);
    // Khe PCIe: x0, x1, y; khe đầu tiên là khe card đồ họa.
    let long: &[(f32, f32, f32)] = if p.big { &[(24.0, 90.0, 101.5), (24.0, 44.0, 149.0), (24.0, 90.0, 159.0)] } else { &[(26.0, 115.0, 156.0)] };
    for (i, &(x0, x1, y)) in long.iter().take(if count == 0 { long.len() } else { count }).enumerate() {
        let high = if i == 0 { 10.0 } else { 8.5 };
        m.block(&r(x0, y, x1, y + 6.5), 0.0, high, 0x202124, if i == 0 { ink(BRIGHT, 1.2, 0.95) } else { edge(0.8) });
        m.face(&r(x0 + 3.0, y + 2.4, x1 - 2.0, y + 4.1), high, SLOT, 1.0);
        m.face(&r(x0 + 13.0, y + 2.4, x0 + 15.0, y + 4.1), high, METAL, 1.0);
        m.block(&r(x1 + 1.0, y + 1.0, x1 + 5.0, y + 6.0), 0.0, high + 1.5, DARK, edge(0.7));
    }
    let pcie = (at((long[0].0 + long[0].1) / 2.0, long[0].2 + 3.0), 10.0);

    // Tản chipset với các rãnh chéo.
    let [x0, y0, x1, y1] = if p.big { [116.0, 116.0, 147.0, 147.0] } else { [121.0, 150.5, 146.0, 167.0] };
    m.block(&cut(x0, y0, x1, y1, 3.5), 0.0, 6.0, DARK, edge(0.9));
    m.block(&cut(x0 + 1.8, y0 + 1.8, x1 - 1.8, y1 - 1.8, 3.0), 6.0, 8.0, METAL, ink(0xE6E6E6, 1.0, 0.7));
    let (w, h) = (x1 - x0 - 8.0, y1 - y0 - 8.0);
    let mut d = 6.0;
    while d < w + h - 2.0 {
        let a = at(x0 + 4.0 + d.min(w), y0 + 4.0 + (d - w).max(0.0));
        let b = at(x0 + 4.0 + (d - h).max(0.0), y0 + 4.0 + d.min(h));
        m.line(&[a, b], 8.0, ink(DARK, 1.6, 0.9));
        d += 5.0;
    }
    let chipset = (at((x0 + x1) / 2.0, (y0 + y1) / 2.0), 8.0);

    // Nguồn 24 chân.
    let (y0, y1) = if p.big { (38.0, 82.0) } else { (40.0, 95.0) };
    m.block(&r(157.0, y0, 167.0, y1), 0.0, 13.0, 0x26272B, edge(0.9));
    m.face(&r(158.2, y0 + 1.2, 165.8, y1 - 1.2), 13.0, SLOT, 1.0);
    let pitch = (y1 - y0 - 3.0) / 12.0;
    for i in 0..12 {
        for x in [159.2, 162.6] {
            let y = y0 + 1.5 + i as f32 * pitch;
            m.face(&r(x, y + 0.6, x + 2.2, y + pitch - 0.6), 13.0, 0x8C8C8C, 0.95);
        }
    }
    m.block(&r(167.0, (y0 + y1) / 2.0 - 4.0, 168.5, (y0 + y1) / 2.0 + 4.0), 6.0, 11.0, 0x26272B, edge(0.7));
    // Nguồn CPU 8 chân ở góc trên.
    m.block(&r(20.0, 1.5, 38.0, if p.big { 5.5 } else { 7.5 }), 0.0, 11.0, 0x26272B, edge(0.9));
    for i in 0..4 { m.face(&r(21.5 + i as f32 * 4.2, 2.6, 24.0 + i as f32 * 4.2, 4.6), 11.0, 0x8C8C8C, 0.95) }
    // Tụ cạnh khe RAM bên phải và cạnh card âm thanh.
    for i in 0..5 { capacitor(m, 153.4, 14.0 + i as f32 * 5.6, 2.3) }
    for (x, y) in [(8.0, 146.0), (14.0, 146.0), (8.0, 153.0), (14.0, 153.0)] { capacitor(m, x, y, 2.4) }
    let top = if p.big { 80.0 } else { 112.0 };
    m.block(&r(4.0, top + 4.0, 12.0, top + 12.0), 0.0, 1.6, 0x222327, edge(0.6));
    m.line(&[at(17.0, top), at(17.0, 168.0)], 0.0, ink(SILK, 1.0, 0.25));
    (chipset, pcie)
}

/// Cổng SATA ở mép phải, xếp chồng từng đôi.
fn sata(m: &mut Model, p: &Plan, count: usize) {
    m.group(Group::Board);
    let (top, pitch) = if p.big { (100.0, 11.5) } else { (103.0, 12.5) };
    for i in 0..count.div_ceil(2) {
        let y = top + i as f32 * pitch;
        let ports = (count - 2 * i).min(2);
        let high = ports as f32 * 5.5;
        m.block(&r(155.0, y, 168.0, y + pitch - 2.0), 0.0, high, 0x34353A, edge(0.95));
        // Khe hình chữ L trên mặt ngoài và một vạch trên nóc cho mỗi cổng.
        let x = ORG.0 + 168.1;
        let (a, b) = (ORG.1 + y + 1.5, ORG.1 + y + pitch - 3.5);
        for k in 0..ports {
            let z = 1.4 + k as f32 * 5.5;
            m.decal3(&[[x, a, z], [x, b, z], [x, b, z + 2.4], [x, a, z + 2.4]], SLOT, 1.0);
            let across = y + 2.0 + k as f32 * 3.6;
            m.face(&r(157.0, across, 165.0, across + 1.6), high, SLOT, 1.0);
            m.face(&r(163.5, across, 165.0, across + 2.8), high, SLOT, 1.0);
        }
    }
}

/// Chân cắm quạt (nhóm riêng để đổi màu theo trạng thái) và các hàng chân nhỏ.
fn headers(m: &mut Model, p: &Plan) -> Vec<(P, f32)> {
    let ((cx, _), (w, _)) = (p.cpu, p.half);
    let split = p.slots.len() > 4;
    // CPU và bơm ở mép trên bên phải, quạt thùng ở mép dưới.
    let (a, b) = match (p.big, split) { (false, _) => (112.0, 127.0), (true, false) => (cx + w + 7.0, cx + w + 21.0), (true, true) => (116.0, 130.0) };
    let sys = if p.big { at(104.0, 164.0) } else { at(58.0, 165.5) };
    let spots: Vec<P> = vec![at(a + 5.5, 4.5), at(b + 5.5, 4.5), sys];
    for (g, c) in [Group::CpuFan, Group::PumpFan, Group::SysFan].into_iter().zip(&spots) {
        m.group(g);
        let (x0, y0) = (c.0 - 5.5, c.1 - 2.6);
        m.block(&rect(x0, y0, x0 + 11.0, y0 + 5.2), 0.0, 6.0, 0x303030, ink(0xFFFFFF, 1.6, 1.0));
        m.face(&rect(x0 + 1.5, y0 + 0.5, x0 + 9.5, y0 + 1.4), 6.0, 0xFFFFFF, 0.55);
        for i in 0..4 {
            let x = x0 + 1.4 + i as f32 * 2.35;
            m.face(&rect(x, c.1 - 0.2, x + 1.15, c.1 + 1.3), 6.0, 0xFFFFFF, 1.0);
        }
    }
    m.group(Group::Board);
    let row: &[(f32, usize)] = if p.big { &[(30.0, 5), (48.0, 4), (68.0, 4)] } else { &[(20.0, 4), (33.0, 4), (72.0, 5), (90.0, 4), (103.0, 3)] };
    let y = if p.big { 166.5 } else { 164.0 };
    for &(x, n) in row {
        m.block(&r(x, y, x + n as f32 * 2.6, y + if p.big { 2.6 } else { 4.6 }), 0.0, 2.0, 0x1A1A1A, edge(0.7));
        for i in 0..n {
            let c = at(x + 1.3 + i as f32 * 2.6, y + 1.3);
            m.line3(&[[c.0, c.1, 2.0], [c.0, c.1, 5.0]], ink(0xC8C8C8, 1.6, 1.0));
        }
    }
    spots.into_iter().map(|c| (c, 6.0)).collect()
}

/// Khe RAM trống: thân tối, rãnh giữa, hai lẫy.
fn ram_slot(m: &mut Model, x: f32, w: f32, y0: f32, y1: f32) {
    m.closed(&r(x - 1.0, y0 - 1.2, x + w + 1.0, y1 + 1.2), 0.0, edge(0.4));
    m.block(&r(x, y0, x + w, y1), 0.0, 5.0, SLOT, ink(0xB0B0B0, 1.0, 0.85));
    m.face(&r(x + w * 0.36, y0 + 5.0, x + w * 0.64, y1 - 5.0), 5.0, 0x26272B, 1.0);
    let key = y0 + (y1 - y0) * 0.53;
    m.face(&r(x + w * 0.2, key, x + w * 0.8, key + 1.6), 5.0, METAL, 1.0);
    for y in [y0, y1 - 4.0] { m.block(&r(x, y, x + w, y + 4.0), 5.0, 9.0, 0x34353A, edge(0.9)) }
}

/// Thanh RAM đỏ có chip hai bên, cắm vào khe.
fn module(m: &mut Model, x: f32, w: f32, y0: f32, y1: f32, top: f32) {
    let (a, b, ya, yb) = (x - 0.5, x + w + 0.5, y0 + 4.2, y1 - 4.2);
    let shoulder = top - 3.5;
    m.block(&cut(a, ya, b, yb, 1.0), 5.0, shoulder, 0x8E1220, ink(HOT, 1.0, 0.75));
    // Gờ tản nhiệt chia ba đoạn.
    let part = (yb - ya - 6.0) / 3.0;
    for i in 0..3 {
        let s = ya + 2.0 + i as f32 * (part + 1.0);
        m.block(&cut(a + 1.0, s, b - 1.0, s + part, 0.8), shoulder, top, 0xC4162A, ink(HOT, 1.0, 0.85));
    }
    let h = shoulder - 5.0;
    for (side, dx) in [(a, -0.15), (b, 0.15)] {
        let x = ORG.0 + side + dx;
        let pitch = (yb - ya - 6.0) / 8.0;
        for j in 0..8 {
            let y = ORG.1 + ya + 3.0 + j as f32 * pitch;
            let (z0, z1) = (5.0 + h * 0.25, 5.0 + h * 0.78);
            let q = [[x, y, z0], [x, y + pitch * 0.72, z0], [x, y + pitch * 0.72, z1], [x, y, z1]];
            m.decal3(&q, 0x2A0509, 0.9);
            m.line3(&[q[0], q[1], q[2], q[3], q[0]], ink(HOT, 1.0, 0.45));
        }
        let z = 5.0 + h * 0.1;
        m.line3(&[[x, ORG.1 + ya + 1.0, z], [x, ORG.1 + yb - 1.0, z]], ink(HOT, 1.0, 0.35));
    }
}

/// Khe M.2 trống: vùng tối viền xám, giắc bên trái, trụ vít bên phải.
fn m2_slot(m: &mut Model, a: [f32; 4]) {
    let [x0, y0, x1, y1] = a;
    let mid = (y0 + y1) / 2.0;
    m.face(&r(x0, y0, x1, y1), 0.0, SLOT, 1.0);
    m.closed(&r(x0, y0, x1, y1), 0.0, ink(0xB0B0B0, 1.0, 0.8));
    m.block(&r(x0 + 0.8, y0 + 1.0, x0 + 6.0, y1 - 1.0), 0.0, 2.5, 0x34353A, edge(0.95));
    m.face(&r(x0 + 3.8, y0 + 2.5, x0 + 6.0, y1 - 2.5), 2.5, SLOT, 1.0);
    m.cylinder(at(x1 - 3.2, mid), 2.0, 0.0, 1.6, BRIGHT, edge(0.9));
    m.face(&circle(at(x1 - 3.2, mid), 0.8, 8), 1.6, SLOT, 1.0);
}

/// SSD đỏ nằm trong khe.
fn drive(m: &mut Model, a: [f32; 4], j: usize) {
    let [x0, y0, x1, y1] = a;
    let (l, rt, t, b, mid) = (x0 + 4.0, x1 - 1.2, y0 + 1.0, y1 - 1.0, (y0 + y1) / 2.0);
    let notch = [at(l, t), at(rt, t), at(rt, mid - 2.0), at(rt - 2.2, mid - 1.0), at(rt - 2.2, mid + 1.0), at(rt, mid + 2.0), at(rt, b), at(l, b)];
    m.block(&notch, 2.0, 2.9, 0x6E0E1A, ink(HOT, 1.3, 1.0));
    let span = rt - l;
    for (from, to) in [(0.09, 0.3), (0.34, 0.56), (0.6, 0.86)] {
        m.block(&r(l + span * from, t + 1.4, l + span * to, b - 1.4), 2.9, 4.0, 0x9C1424, ink(HOT, 1.0, 0.8));
    }
    for i in 0..((b - t - 2.0) / 1.6) as usize {
        let y = t + 1.2 + i as f32 * 1.6;
        m.face(&r(l + 0.4, y, l + span * 0.05, y + 0.8), 2.9, 0xD8B8B8, 0.9);
    }
    // Nhãn dán.
    let label = format!("SSD {}", j + 1);
    let h = ((b - t) * 0.34).min(span * 0.5 / text_width(&label, 1.0));
    let (lx, w) = (l + span * 0.48, text_width(&label, h));
    m.face(&r(lx - w / 2.0 - 2.0, mid - h / 2.0 - 1.4, lx + w / 2.0 + 2.0, mid + h / 2.0 + 1.4), 4.1, 0x14060A, 0.92);
    m.text(&label, at(lx - w / 2.0, mid - h / 2.0), h, 0.0, 4.1, ink(0xFFFFFF, 1.3, 1.0));
}

/// Mặt sau: tấm lưng dưới đế CPU, điểm hàn, đường mạch.
fn back(m: &mut Model, p: &Plan) {
    m.group(Group::Back);
    let z = BOTTOM - 0.1;
    let ((cx, cy), (w, h)) = (p.cpu, p.half);
    m.closed(&cut(0.0, 0.0, SIDE, SIDE, 4.0), z, edge(0.7));
    for c in screws() {
        m.decal3(&circle(c, 3.6, 16).iter().map(|q| [q.0, q.1, z]).collect::<Vec<_>>(), 0x8C8C8C, 0.85);
        m.decal3(&circle(c, 1.9, 12).iter().map(|q| [q.0, q.1, z]).collect::<Vec<_>>(), BG, 1.0);
    }
    for i in 0..14 {
        let d = i as f32 * 3.0;
        m.line(&[at(cx + w, cy - 20.0 + d), at(125.0, cy - 20.0 + d), at(137.0, cy - 8.0 + d), at(150.0, cy - 8.0 + d)], z, ink(TRACE, 1.0, 0.7));
        m.line(&[at(cx - 20.0 + d, cy + h), at(cx - 20.0 + d, cy + h + 14.0 + d * 0.4), at(cx - 34.0 + d, cy + h + 28.0 + d * 0.4), at(cx - 34.0 + d, 150.0)], z, ink(TRACE, 1.0, 0.7));
    }
    // Chân hàn xuyên bo.
    let dot = |m: &mut Model, x: f32, y: f32| {
        let q = r(x, y, x + 1.1, y + 1.1).map(|q| [q.0, q.1, z - 0.05]);
        m.decal3(&q, BRIGHT, 0.85);
    };
    for &x in &p.slots {
        let mut y = p.ram.0 + 2.0;
        while y < p.ram.1 - 2.0 {
            dot(m, x + 0.8, y);
            dot(m, x + p.slot - 1.9, y + 1.4);
            y += 3.6;
        }
    }
    let lanes: &[(f32, f32, f32)] = if p.big { &[(24.0, 90.0, 102.5), (24.0, 44.0, 150.0), (24.0, 90.0, 160.0)] } else { &[(26.0, 115.0, 157.0)] };
    for &(x0, x1, y) in lanes {
        for i in 0..((x1 - x0) / 2.6) as usize {
            dot(m, x0 + i as f32 * 2.6, y);
            dot(m, x0 + 1.3 + i as f32 * 2.6, y + 3.4);
        }
    }
    let (y0, y1) = if p.big { (40.0, 80.0) } else { (42.0, 93.0) };
    for i in 0..12 {
        for x in [159.5, 163.5] { dot(m, x, y0 + i as f32 * (y1 - y0) / 12.0) }
    }
    for i in 0..60u32 {
        let v = i.wrapping_mul(2246822519);
        let (x, y) = (8.0 + (v >> 8 & 1023) as f32 / 1023.0 * 150.0, 8.0 + (v >> 20 & 1023) as f32 / 1023.0 * 150.0);
        m.decal3(&r(x, y, x + 2.4, y + 1.2).map(|q| [q.0, q.1, z - 0.05]), 0x5C5E64, 0.85);
    }
    // Tấm lưng và bốn ốc.
    let plate = cut(cx - w - 1.0, cy - h + 2.0, cx + w + 1.0, cy + h - 2.0, 4.0);
    m.walls(&plate, BOTTOM - 3.0, BOTTOM, |_| 0x74767C, 1.0);
    m.floor(&plate, BOTTOM - 3.0, 0x66686E);
    m.closed(&plate, BOTTOM - 3.0, ink(0xF0F0F0, 1.0, 0.7));
    let window = cut(cx - w * 0.4, cy - h * 0.4, cx + w * 0.4, cy + h * 0.4, 3.0);
    m.floor(&window, BOTTOM - 3.15, PCB);
    m.closed(&window, BOTTOM - 3.15, edge(0.8));
    for x in [cx - w + 4.0, cx + w - 4.0] {
        for y in [cy - h + 7.0, cy + h - 7.0] {
            m.cylinder(at(x, y), 3.0, BOTTOM - 4.4, BOTTOM - 3.0, BRIGHT, edge(0.8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{Frame, Space};

    fn bounds(q: &[P; 4]) -> [f32; 4] { q.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]) }
    fn overlap(a: [f32; 4], b: [f32; 4]) -> bool { a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] }
    fn all_shapes(full: bool) -> impl Iterator<Item = Shape> {
        (0..=8).flat_map(move |r| (0..=6).map(move |d| Shape { ram: vec![full; r], m2: vec![full; d], sata: (r + d) % 10, pcie: 0 }))
    }

    #[test]
    fn spots_stay_on_the_board_and_apart() {
        for full in [false, true] {
            for shape in all_shapes(full) {
                let (_, s) = build(&shape);
                let name = format!("{} RAM, {} M.2", shape.ram.len(), shape.m2.len());
                assert_eq!((s.ram.len(), s.m2.len(), s.fans.len()), (shape.ram.len(), shape.m2.len(), 3), "{name}");
                let h = s.hull;
                assert!((h[0] + h[2]) / 2.0 == MIDDLE.0 && (h[1] + h[3]) / 2.0 == MIDDLE.1);
                let on = |p: P| p.0 >= h[0] && p.0 <= h[2] && p.1 >= h[1] && p.1 <= h[3];
                let slots: Vec<&Spot> = s.ram.iter().chain(&s.m2).collect();
                assert!(slots.iter().all(|t| on(t.at) && t.base.iter().all(|p| on(*p)) && t.z > 0.0 && t.top > 0.0), "{name}");
                assert!([s.cpu, s.vrm, s.chipset, s.pcie].iter().chain(&s.fans).all(|(p, z)| on(*p) && *z > 0.0), "{name}");
                let c = s.cpu.0;
                let cpu = [c.0 - 16.0, c.1 - 15.0, c.0 + 16.0, c.1 + 15.0];
                for (i, a) in slots.iter().enumerate() {
                    assert!(!overlap(bounds(&a.base), cpu), "{name}: khe {i} đè lên CPU");
                    for (j, b) in slots.iter().enumerate().skip(i + 1) {
                        assert!(!overlap(bounds(&a.base), bounds(&b.base)), "{name}: khe {i} và {j} đè nhau");
                    }
                }
            }
        }
    }

    #[test]
    fn devices_never_exceed_the_limit() {
        for ram in 0..=8 {
            for j in 0..6 {
                match device(ram, j) {
                    Some(n) => assert!((n as usize) < DEVS && n as usize == ram + j),
                    None => assert!(ram + j >= DEVS),
                }
            }
        }
    }

    #[test]
    fn oversized_input_is_cut_down() {
        let (_, s) = build(&Shape { ram: vec![true; 64], m2: vec![true; 64], sata: usize::MAX, pcie: 0 });
        assert_eq!((s.ram.len(), s.m2.len()), (DEVS, M2));
    }

    fn picture(m: &Model, installed: f32) -> Vec<u32> {
        let mut px = vec![0; 300 * 300];
        let mut f = Frame::new(&mut px, 0, 0, 300, 300);
        let mut s = Space::new(&mut f, 0.0, 0.0, 300.0, 300.0).unwrap();
        let look = Look { unit: 1.0, heat: 0xFFFFFF, rotor: 0.0, blur: 0.0, installed: [installed; DEVS], headers: [0x9A9A9A; 3], plate: (0.0, 1.0), lid: 0.0 };
        m.draw(&mut s, &Camera::new(-20.0, 25.0, (150.0, 150.0), 1.4), &look, &[]);
        px
    }

    #[test]
    fn unplugged_devices_leave_only_empty_slots() {
        for (r, d) in [(2, 1), (2, 6), (4, 4), (6, 2)] {
            let full = build(&Shape { ram: vec![true; r], m2: vec![true; d], sata: 4, pcie: 0 }).0;
            let empty = build(&Shape { ram: vec![false; r], m2: vec![false; d], sata: 4, pcie: 0 }).0;
            assert!(picture(&full, 0.0) == picture(&empty, 0.0), "{r} RAM, {d} M.2");
            assert!(picture(&full, 1.0) != picture(&empty, 1.0), "{r} RAM, {d} M.2");
        }
    }
}
