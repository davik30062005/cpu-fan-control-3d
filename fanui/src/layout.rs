//! Máy này có gì để hiện: chọn hình main, xếp RAM và SSD vào từng khe trên hình.
use crate::back;
use crate::board::mm;
use crate::devices::{Bus, Devices, Ram};
use crate::generic::Shape;
use crate::model::DEVS;
use crate::raster::P;

/// Main mà hình có sẵn được chụp từ đó.
pub const OWN: &str = "MPG B650I EDGE WIFI";
/// Controller của khe M2_1 trên main đó.
const FIRST: &str = "PCI(0102)";

/// Thứ nằm ở một dòng của cột trái.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item { Ram(usize), Disk(usize) }
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub item: Item,
    pub name: String,
    pub filled: bool,
    /// Số thứ tự của nó trong mô hình 3D; None là không vẽ được trên hình.
    pub dev: Option<u8>,
    /// Nằm ở mặt sau main.
    pub back: bool,
}
pub struct Machine {
    /// Đúng là main trong ảnh: tên cổng, vị trí khe đều đúng.
    pub own: bool,
    /// Dùng ảnh main có sẵn; không thì vẽ hình dự phòng theo `shape`.
    pub photo: bool,
    /// Máy xách tay: vẽ hình laptop, không vẽ được RAM và SSD.
    pub laptop: bool,
    /// Laptop là MSI Cyborg 14: có hình vẽ riêng theo máy thật.
    pub cyborg: bool,
    pub rows: Vec<Row>,
    pub shape: Shape,
}

impl Machine {
    pub fn new(board: &str, d: &Devices) -> Self {
        let own = board == OWN && !d.laptop;
        let nvme: Vec<usize> = (0..d.disks.len()).filter(|&i| d.disks[i].bus == Bus::Nvme).collect();
        let sockets = nvme.len().max(d.m2.len());
        // Ảnh có 2 khe RAM, 2 khe M.2 và 1 khe PCIe. Máy có nhiều hơn thì ảnh không cho thấy đủ.
        let photo = own || !d.laptop && d.slots.len() <= 2 && sockets <= 2 && d.pcie <= 1;
        let mut rows: Vec<Row> = d.slots.iter().enumerate().map(|(i, s)| Row { item: Item::Ram(i), name: format!("RAM {}", i + 1), filled: s.ram.is_some(), dev: (i < if photo { 2 } else { DEVS }).then_some(i as u8), back: false }).collect();
        let many = |n: usize, i: usize, name: &str| if n > 1 { format!("{name} {}", i + 1) } else { name.into() };
        // SSD ở khe mặt trước. Trên main trong ảnh thì biết chắc nhờ controller; máy khác thì lấy ổ đầu tiên.
        let front = if own { nvme.iter().position(|&i| d.disks[i].path.contains(FIRST)) } else if nvme.is_empty() { None } else { Some(0) };
        for (n, &i) in nvme.iter().enumerate() {
            let (dev, back) = if photo {
                if front == Some(n) { (Some(2), false) } else if n == usize::from(front == Some(0)) { (Some(back::SECOND), true) } else { (None, false) }
            } else { (Some(d.slots.len() + n).filter(|v| *v < DEVS).map(|v| v as u8), false) };
            rows.push(Row { item: Item::Disk(i), name: many(nvme.len(), n, "SSD"), filled: true, dev, back });
        }
        let rest: Vec<usize> = (0..d.disks.len()).filter(|i| !nvme.contains(i)).collect();
        for (n, &i) in rest.iter().enumerate() { rows.push(Row { item: Item::Disk(i), name: many(rest.len(), n, "Ổ SATA"), filled: true, dev: None, back: false }) }
        // Máy có quá nhiều khe: bỏ khe RAM trống trước, rồi bớt RAM để vẫn thấy ít nhất ba ổ đĩa.
        let mut extra = rows.len().saturating_sub(DEVS);
        rows.retain(|r| { let drop = extra > 0 && !r.filled; extra -= drop as usize; !drop });
        let ram = rows.iter().filter(|r| matches!(r.item, Item::Ram(_))).count();
        if rows.len() > DEVS { rows.drain(DEVS.saturating_sub((rows.len() - ram).min(3)).min(ram)..ram); }
        rows.truncate(DEVS);
        if d.laptop { for r in &mut rows { (r.dev, r.back) = (None, false) } }
        let m2 = (0..sockets).map(|i| i < nvme.len()).collect();
        Self { own, photo, laptop: d.laptop, cyborg: false, rows, shape: Shape { ram: d.slots.iter().map(|s| s.ram.is_some()).collect(), m2, sata: rest.len().max(4), pcie: d.pcie } }
    }
    /// Chỗ của khe M2_1 và M2_2 trong tên hiện ra; chỉ biết chắc trên main trong ảnh.
    pub fn socket(&self, r: &Row) -> Option<&'static str> { (self.own && r.dev.is_some()).then_some(if r.back { "M2_2" } else { "M2_1" }) }
}

/// Nhiệt độ của từng khe RAM. Cảm biến được đọc theo thứ tự khe, nên chỉ ghép khi số cảm biến bằng số thanh đang cắm.
pub fn ram_temps(filled: &[bool], sensors: &[f32]) -> Vec<f32> {
    let fits = filled.iter().filter(|f| **f).count() == sensors.len();
    let mut next = sensors.iter();
    filled.iter().map(|f| if *f && fits { next.next().copied().unwrap_or(f32::NAN) } else { f32::NAN }).collect()
}
/// Các dòng mô tả một thanh RAM; số nào BIOS không khai thì bỏ.
pub fn ram_lines(name: &str, r: &Ram) -> Vec<String> {
    let speed = if r.speed > 0 { format!(", {} MT/s", r.speed) } else { String::new() };
    let mut v = vec![format!("{name} ở khe {}", r.slot), format!("{} {} GB{speed}", r.kind, r.gb).trim().into(), format!("{} {}", r.maker, r.part).trim().into()];
    if r.millivolts > 0 { v.push(format!("{:.2} V", r.millivolts as f32 / 1000.0)) }
    v.retain(|s: &String| !s.is_empty());
    v
}

/// Chỗ của một thiết bị trên ảnh main: nơi gắn nhãn nhiệt độ, nơi đường chỉ dẫn trỏ tới, đáy và độ cao để dò con trỏ (mm).
pub struct Place { pub tag: [f32; 3], pub spot: [f32; 3], pub base: [P; 4], pub low: f32, pub high: f32 }
/// Thiết bị số `dev` trên ảnh main có sẵn. `full` là đang cắm.
pub fn on_photo(dev: u8, full: bool) -> Option<Place> {
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| crate::model::rect(x0, y0, x1, y1).map(mm);
    let at = |p: P, z: f32| { let q = mm(p); [q.0, q.1, z] };
    Some(match dev {
        0 | 1 => {
            let (x, y) = (dev as f32 * 46.0, [330.0, 400.0][dev as usize]);
            Place { tag: at((785.0 + x, y), if full { 34.0 } else { 10.0 }), spot: at((797.0 + x, 215.0), 34.0), base: quad(769.0 + x, 159.0, 801.0 + x, 664.0), low: 0.0, high: if full { 34.0 } else { 14.0 } }
        }
        2 => Place { tag: at((452.0, 676.0), 7.0), spot: at((690.0, 612.0), 7.0), base: quad(396.0, 586.0, 722.0, 700.0), low: 0.0, high: 12.0 },
        back::SECOND => { let (c, base) = back::socket(); Place { tag: [c.0, c.1, -7.0], spot: [c.0, c.1, -7.0], base, low: -7.0, high: -1.6 } }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Disk, Slot};
    fn disk(bus: Bus, path: &str) -> Disk { Disk { model: "X".into(), gb: 500, used: 10.0, bus, path: path.into() } }
    fn machine(board: &str, ram: &[bool], disks: Vec<Disk>, m2: usize, pcie: usize) -> Machine {
        let slot = |f: &bool| Slot { label: String::new(), ram: f.then(|| Ram { slot: "A".into(), gb: 8, kind: "DDR5", speed: 0, millivolts: 0, maker: String::new(), part: String::new() }) };
        Machine::new(board, &Devices { slots: ram.iter().map(slot).collect(), m2: vec!["M".into(); m2], pcie, laptop: false, disks })
    }
    const FRONT: &str = "PCIROOT(0)#PCI(0102)#PCI(0000)";
    #[test]
    fn own_board() {
        let m = machine(OWN, &[true, true], vec![disk(Bus::Nvme, FRONT)], 1, 3);
        assert!(m.own && m.photo);
        assert_eq!(m.rows.iter().map(|r| (r.name.as_str(), r.dev, r.back)).collect::<Vec<_>>(), [("RAM 1", Some(0), false), ("RAM 2", Some(1), false), ("SSD", Some(2), false)]);
        // SSD ở khe mặt sau, có hoặc không có SSD mặt trước.
        let m = machine(OWN, &[true, false], vec![disk(Bus::Nvme, "PCIROOT(0)#PCI(0201)")], 1, 3);
        assert!(m.rows[2].back && m.rows[2].dev == Some(3) && m.socket(&m.rows[2]) == Some("M2_2") && !m.rows[1].filled);
        let m = machine(OWN, &[true, true], vec![disk(Bus::Nvme, "PCIROOT(0)#PCI(0201)"), disk(Bus::Nvme, FRONT)], 1, 3);
        assert_eq!(m.rows[2..].iter().map(|r| r.dev).collect::<Vec<_>>(), [Some(3), Some(2)]);
    }
    #[test]
    fn photo_only_when_it_shows_everything() {
        let two = || vec![disk(Bus::Nvme, ""), disk(Bus::Nvme, "")];
        let m = machine("OTHER", &[true, true], two(), 2, 1);
        assert!(m.photo && !m.own && m.rows[2].dev == Some(2) && m.rows[3].back && m.socket(&m.rows[2]).is_none());
        assert!(!machine("OTHER", &[true, false, true, false], vec![], 0, 1).photo);
        assert!(!machine("OTHER", &[true, true], vec![], 3, 1).photo);
        assert!(!machine("OTHER", &[true, true], vec![], 0, 2).photo);
        assert!(machine("", &[], vec![], 0, 0).photo);
    }
    #[test]
    fn devices_never_collide_or_overflow() {
        for own in [true, false] { for ram in 0..=10 { for n in 0..=9 { for sata in 0..=3 {
            let disks = (0..n).map(|_| disk(Bus::Nvme, "")).chain((0..sata).map(|_| disk(Bus::Sata, ""))).collect();
            let m = machine(if own { OWN } else { "?" }, &vec![true; ram], disks, 0, 1);
            let mut devs: Vec<u8> = m.rows.iter().filter_map(|r| r.dev).collect();
            let count = devs.len();
            devs.sort();
            devs.dedup();
            assert!(m.rows.len() <= DEVS && devs.len() == count && devs.iter().all(|d| (*d as usize) < DEVS));
            if m.photo { assert!(devs.iter().all(|d| on_photo(*d, true).is_some())) }
        } } } }
    }
    #[test]
    fn laptops_only_list_their_parts() {
        let slot = || Slot { label: "A".into(), ram: None };
        let m = Machine::new(OWN, &Devices { slots: vec![slot(), slot()], m2: vec![], pcie: 1, laptop: true, disks: vec![disk(Bus::Nvme, "")] });
        assert!(m.laptop && !m.photo && !m.own && m.rows.len() == 3 && m.rows.iter().all(|r| r.dev.is_none()));
    }
    #[test]
    fn crowded_machines_still_show_drives() {
        let m = machine("?", &[true, false, true, false, true, false, true, false], vec![disk(Bus::Nvme, ""), disk(Bus::Sata, "")], 0, 1);
        assert_eq!(m.rows.iter().filter(|r| !r.filled).count(), 2);
        assert!(m.rows.iter().filter(|r| matches!(r.item, Item::Disk(_))).count() == 2);
        let m = machine("?", &[true; 12], vec![disk(Bus::Nvme, ""), disk(Bus::Nvme, ""), disk(Bus::Sata, ""), disk(Bus::Sata, "")], 0, 1);
        assert_eq!((m.rows.len(), m.rows.iter().filter(|r| matches!(r.item, Item::Disk(_))).count()), (8, 3));
    }
    #[test]
    fn ram_temperatures_go_to_filled_slots() {
        let t = ram_temps(&[false, true, false, true], &[40.0, 41.0]);
        assert!(t[0].is_nan() && t[1] == 40.0 && t[2].is_nan() && t[3] == 41.0);
        assert_eq!(ram_temps(&[true, true], &[40.0, 41.0]), [40.0, 41.0]);
        assert!(ram_temps(&[true, true], &[40.0]).iter().all(|t| t.is_nan()));
        assert!(ram_temps(&[false, true], &[40.0])[0].is_nan() && ram_temps(&[false, true], &[40.0])[1] == 40.0);
    }
}
