use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Chip giả: một bảng thanh ghi.
#[derive(Default)]
struct Sim {
    regs: RefCell<BTreeMap<u16, u8>>,
    writes: Cell<usize>,
    /// Lần ghi thứ mấy (đếm từ 1) thì báo lỗi.
    fail_at: Cell<usize>,
    /// Thanh ghi bỏ qua lệnh ghi.
    stuck: Cell<Option<u16>>,
    locked: Cell<bool>,
    unlocks: Cell<usize>,
}
impl Sim {
    fn get(&self, reg: u16) -> u8 {
        *self.regs.borrow().get(&reg).unwrap_or(&0)
    }
    fn set(&self, reg: u16, v: u8) {
        self.regs.borrow_mut().insert(reg, v);
    }
    fn dump(&self) -> BTreeMap<u16, u8> {
        self.regs.borrow().clone()
    }
}
impl Io for Rc<Sim> {
    fn read(&self, reg: u16) -> Result<u8> {
        Ok(if self.locked.get() { 0xFF } else { self.get(reg) })
    }
    fn write(&self, reg: u16, v: u8) -> Result<()> {
        self.writes.set(self.writes.get() + 1);
        if self.writes.get() == self.fail_at.get() {
            return Err("lỗi giả".into());
        }
        if self.stuck.get() != Some(reg) && !self.locked.get() {
            self.set(reg, v);
        }
        Ok(())
    }
    fn unlock(&self) -> Result<()> {
        self.unlocks.set(self.unlocks.get() + 1);
        self.locked.set(false);
        Ok(())
    }
}

fn msi() -> Mainboard {
    Mainboard { maker: "Micro-Star International Co., Ltd.".into(), product: "MPG B650I EDGE WIFI (MS-7D73)".into() }
}
fn other(product: &str) -> Mainboard {
    Mainboard { maker: "ASRock".into(), product: product.into() }
}

fn model_of(id: u16, mb: &Mainboard) -> Model {
    nuvoton_model(id, mb).or_else(|| ite_model(id)).expect("mã chip")
}

/// Thanh ghi của một chip vừa khởi động, mọi quạt đang tự động.
fn fresh(id: u16) -> Rc<Sim> {
    let sim = Rc::new(Sim::default());
    let model = model_of(id, &msi());
    match model.family {
        Family::Ec => {
            sim.set(0xA00, 0);
            for i in 0..8 {
                sim.set(0xA28 + i, 40 + i as u8);
                sim.set(0x160 + i, 128);
            }
        }
        Family::Nuvoton => {
            for (reg, v) in [(0x804F, 0x5C), (0x004F, 0xA3), (0x80FE, 0x5C), (0x00FE, 0xA3)] {
                sim.set(reg, v);
            }
            for c in nuvoton_channels(model) {
                if let Some(Ctl::Nuvoton { mode, command }) = c.ctl {
                    sim.set(mode, 0x43); // SmartFan IV, dung sai 3
                    sim.set(command, 0x55);
                }
            }
        }
        Family::Ite => {
            sim.set(0x58, 0x90);
            sim.set(0x00, 0x10);
            sim.set(0x06, 0x00);
            sim.set(0x0C, 0xFF);
            sim.set(0x13, 0x05);
            let alt = matches!(model.name, "IT8665E" | "IT8625E");
            let tail = if alt { [0x1E, 0x1F, 0x92] } else { [0x7F, 0xA7, 0xAF] };
            for (i, control) in [0x15u16, 0x16, 0x17].into_iter().chain(tail).enumerate() {
                sim.set(control, 0x81 + i as u8);
                sim.set([0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB][i], 90 + i as u8);
            }
        }
    }
    sim
}

fn open(sim: &Rc<Sim>, id: u16, port: u16, mb: &Mainboard, saved: Option<&Path>, boot: i64) -> Result<Board> {
    let found = Found { model: model_of(id, mb), id, port, base: 0xA20, version: 9 };
    let mut b = Board::new(Box::new(sim.clone()), &found, mb)?;
    b.remember(saved, boot)?;
    Ok(b)
}
fn board(sim: &Rc<Sim>, id: u16) -> Board {
    open(sim, id, 0x2E, &msi(), None, 0).unwrap()
}

/// NCT6779D, NCT6798D, NCT610XD, NCT6776F, NCT6701D, IT8689E, IT8628E, IT8772E (7 bit), IT8665E.
const RESTORABLE: [u16; 9] = [0xC562, 0xD42B, 0xC452, 0xC333, 0xD806, 0x8689, 0x8628, 0x8772, 0x8665];

#[test]
fn set_then_release_restores_every_byte() {
    for id in RESTORABLE {
        let sim = fresh(id);
        let before = sim.dump();
        let b = board(&sim, id);
        for i in 0..b.channels() {
            if !b.writable(i) {
                continue;
            }
            b.set_manual(i, 80.0).unwrap();
            let f = b.fan(i).unwrap();
            assert!(f.manual, "{id:04X} {i}");
            if model_of(id, &msi()).family == Family::Ite {
                assert!((f.duty - 80.0).abs() < 1.0, "{id:04X} {i}: {}", f.duty);
            }
            b.release(i).unwrap();
            assert!(!b.fan(i).unwrap().manual);
        }
        assert_eq!(sim.dump(), before, "{id:04X}");
    }
}

#[test]
fn nct6687d_keeps_the_proven_sequence() {
    let sim = fresh(0xD592);
    let b = board(&sim, 0xD592);
    assert_eq!((b.chip(), b.channels(), b.known_cpu_channel()), ("NCT6687D", 8, Some(0)));
    assert_eq!([b.name(0), b.name(2), b.name(3)], ["CPU_FAN", "SYS_FAN", "Quạt chipset"]);
    // Main MSI khác cùng chip chưa thử thật: người dùng phải tự chọn cổng và chạy thử trước.
    for product in ["MAG B650 TOMAHAWK WIFI", "MAG X870 TOMAHAWK WIFI"] {
        let mb = Mainboard { maker: msi().maker, product: product.into() };
        let b = open(&fresh(0xD592), 0xD592, 0x2E, &mb, None, 0).unwrap();
        assert!(b.known_cpu_channel().is_none() && b.writable(0), "{product}");
    }
    b.set_manual(0, 70.0).unwrap();
    assert_eq!((sim.get(0xA00), sim.get(0xA28), sim.get(0xA01)), (1, 179, 0x40));
    b.release(0).unwrap();
    assert_eq!((sim.get(0xA00), sim.get(0xA28), sim.get(0xA01)), (0, 255, 0x40));
}

#[test]
fn process_that_never_wrote_can_release() {
    for id in RESTORABLE.into_iter().chain([0xD592]) {
        let sim = fresh(id);
        let watchdog = board(&sim, id);
        let worker = board(&sim, id);
        worker.set_manual(0, 90.0).unwrap();
        watchdog.release(0).unwrap();
        assert!(!watchdog.fan(0).unwrap().manual, "{id:04X}");
    }
}

#[test]
fn msi_800_series_uses_dr_layout() {
    let mb = Mainboard { maker: msi().maker, product: "MAG X870 TOMAHAWK WIFI".into() };
    let sim = fresh(0xD592);
    let b = open(&sim, 0xD592, 0x2E, &mb, None, 0).unwrap();
    assert_eq!((b.chip(), b.channels()), ("NCT6687DR", 11));
    assert_eq!((0..11).filter(|&i| b.writable(i)).collect::<Vec<_>>(), [0, 1]);
    assert!(b.set_manual(2, 100.0).is_err() && b.release(2).is_err() && b.set_manual(4, 100.0).is_err());
    sim.set(0x15E, 0x04);
    sim.set(0x15F, 0xB0);
    assert_eq!((b.name(4), b.fan(4).unwrap().rpm), ("SYS_FAN1".to_string(), Some(1200.0)));
    let before = sim.dump();
    b.set_manual(1, 75.0).unwrap();
    b.release(1).unwrap();
    let mut after = sim.dump();
    assert_eq!(after.remove(&0xA01), Some(0x40));
    assert_eq!(after, before);
    // Không phải MSI thì vẫn là NCT6687D, nhưng không biết dây cảm biến và cổng CPU.
    let b = open(&fresh(0xD592), 0xD592, 0x2E, &other("B850 Pro"), None, 0).unwrap();
    assert_eq!((b.chip(), b.known_cpu_channel(), b.writable(0)), ("NCT6687D", None, true));
    assert!(b.voltages().unwrap().iter().all(|v| v.is_nan()) && b.temperatures().unwrap().system.is_nan());
    // Không đọc được tên main thì chỉ đọc.
    let b = open(&fresh(0xD592), 0xD592, 0x2E, &Mainboard::default(), None, 0).unwrap();
    assert!((0..8).all(|i| !b.writable(i)));
}

#[test]
fn unverified_chips_and_second_ite_are_read_only() {
    for (id, port) in [(0xC732, 0x2E), (0xD440, 0x4E), (0xD441, 0x2E), (0x8733, 0x4E), (0x8689, 0x4E)] {
        let sim = fresh(id);
        let b = open(&sim, id, port, &msi(), None, 0).unwrap();
        assert!(b.channels() > 0 && b.known_cpu_channel().is_none());
        for i in 0..b.channels() {
            assert!(!b.writable(i) && b.set_manual(i, 100.0).is_err() && b.release(i).is_err());
            b.fan(i).unwrap();
        }
        assert_eq!(sim.writes.get(), 0, "{id:04X}");
    }
}

#[test]
fn floor_and_range_are_enforced() {
    let sim = fresh(0xD42B);
    let b = board(&sim, 0xD42B);
    let refused = |v: f32| {
        let writes = sim.writes.get();
        b.set_manual(0, v).is_err() && sim.writes.get() == writes
    };
    for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0, 59.9, 100.1] {
        assert!(refused(bad), "{bad}");
    }
    b.set_floor(0.0);
    assert!(refused(29.9) && !refused(30.0));
    b.set_floor(45.0);
    assert!(refused(44.0) && !refused(45.0));
    for wide in [90.0, f32::NAN] {
        b.set_floor(wide);
        assert!(refused(59.0) && !refused(60.0), "{wide}");
    }
    assert!(b.set_manual(99, 80.0).is_err() && b.fan(99).is_err() && b.release(99).is_err());
    assert!(b.name(99).is_empty() && !b.writable(99));
}

#[test]
fn failed_write_hands_the_fan_back() {
    for id in [0xC562u16, 0x8628, 0x8689, 0x8772] {
        for n in 1..=3 {
            let sim = fresh(id);
            let b = board(&sim, id);
            let before = sim.dump();
            sim.fail_at.set(sim.writes.get() + n);
            let r = b.set_manual(1, 80.0);
            if r.is_ok() {
                assert!(sim.writes.get() < sim.fail_at.get(), "{id:04X} {n}: nuốt lỗi");
                continue;
            }
            assert_eq!(sim.dump(), before, "{id:04X} {n}");
        }
    }
}

#[test]
fn ignored_write_is_reported() {
    for (id, reg) in [(0xC562u16, 0x109u16), (0xC562, 0x102), (0x8628, 0x63), (0x8772, 0x15)] {
        let sim = fresh(id);
        let b = board(&sim, id);
        let before = sim.dump();
        sim.stuck.set(Some(reg));
        assert!(b.set_manual(0, 80.0).is_err(), "{id:04X} {reg:X}");
        assert_eq!(sim.dump(), before);
    }
    for (id, reg) in [(0xC562u16, 0x102u16), (0x8628, 0x15), (0xD592, 0xA00)] {
        let sim = fresh(id);
        let b = board(&sim, id);
        b.set_manual(0, 80.0).unwrap();
        sim.stuck.set(Some(reg));
        assert!(b.release(0).is_err(), "{id:04X}");
    }
}

#[test]
fn lock_after_sleep_is_removed_again() {
    let sim = fresh(0xD42B);
    let b = board(&sim, 0xD42B);
    sim.locked.set(true);
    b.set_manual(0, 80.0).unwrap();
    assert_eq!((sim.unlocks.get(), sim.get(0x109)), (1, 204));
    sim.locked.set(true);
    b.release(0).unwrap();
    assert_eq!((sim.unlocks.get(), sim.get(0x102)), (2, 0x43));
    // Mở khóa xong mà vẫn sai mã thì không ghi gì.
    sim.set(0x804F, 0);
    let writes = sim.writes.get();
    assert!(b.set_manual(0, 80.0).is_err() && b.fan(0).is_err() && sim.writes.get() == writes);
}

fn temp_file(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("fancore-superio-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn restart_after_crash_uses_the_snapshot() {
    for id in RESTORABLE {
        let path = temp_file(&format!("{id:04X}"));
        let sim = fresh(id);
        let before = sim.dump();
        let first = open(&sim, id, 0x2E, &msi(), Some(&path), 1000).unwrap();
        for i in (0..first.channels()).filter(|&i| first.writable(i)) {
            first.set_manual(i, 80.0).unwrap();
        }
        drop(first); // bị tắt ngang, không trả quyền
        let second = open(&sim, id, 0x2E, &msi(), Some(&path), 1050).unwrap();
        for i in (0..second.channels()).filter(|&i| second.writable(i)) {
            assert!(second.fan(i).unwrap().manual && second.original_is_auto(i), "{id:04X} {i}");
            second.release(i).unwrap();
        }
        assert_eq!(sim.dump(), before, "{id:04X}");
        let _ = std::fs::remove_file(&path);
    }
}

/// Một cổng BIOS giữ ở mức cố định không được làm mất bản chụp của các cổng tự động.
#[test]
fn snapshot_works_next_to_a_fixed_port() {
    let (id, path) = (0xC562, temp_file("fixed"));
    let sim = fresh(id);
    sim.set(0x102, 0x03);
    sim.set(0x109, 200);
    let before = sim.dump();
    let first = open(&sim, id, 0x2E, &msi(), Some(&path), 1000).unwrap();
    let auto = (1..first.channels()).find(|&i| first.writable(i) && first.original_is_auto(i)).unwrap();
    first.set_manual(auto, 80.0).unwrap();
    drop(first); // bị tắt ngang
    let second = open(&sim, id, 0x2E, &msi(), Some(&path), 1000).unwrap();
    assert!(second.original_is_auto(auto) && !second.original_is_auto(0));
    second.release(auto).unwrap();
    assert_eq!(sim.dump(), before);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn stale_or_broken_snapshot_is_ignored() {
    let id = 0xC562;
    let path = temp_file("stale");
    let good = fresh(id);
    open(&good, id, 0x2E, &msi(), Some(&path), 1000).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let manual_row = text.replacen("0 67 85 0", "0 0 0 0", 1);
    assert_ne!(manual_row, text);
    for (content, boot) in [(text.clone(), 1061), (text.replace("C562", "D42B"), 1000), (manual_row, 1000), ("rác\0\u{1}".repeat(500), 1000), (String::new(), 1000)] {
        std::fs::write(&path, &content).unwrap();
        let sim = fresh(id);
        sim.set(0x102, 0x03);
        sim.set(0x109, 200);
        let b = open(&sim, id, 0x2E, &msi(), Some(&path), boot).unwrap();
        assert!(!b.original_is_auto(0));
        b.release(0).unwrap();
        assert_eq!((sim.get(0x102), sim.get(0x109)), (0x03, 200), "{content:.40}");
        // Cổng đang chỉnh tay không được ghi thành trạng thái gốc; các cổng tự động khác thì có.
        let kept = parse_snapshot(&std::fs::read_to_string(&path).unwrap(), id, boot).unwrap();
        assert!(kept.len() > 1 && kept.iter().all(|r| r.0 != 0), "{content:.40}");
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn snapshot_parsing() {
    let rows = vec![(0, [1, 2, 3]), (5, [255, 0, 0])];
    let text = snapshot_text(0x8689, -5, &rows);
    assert_eq!(parse_snapshot(&text, 0x8689, 55), Some(rows));
    assert_eq!(parse_snapshot(&text, 0x8689, 56), None);
    assert_eq!(parse_snapshot(&text, 0x8688, -5), None);
    for n in 0..text.len() {
        assert_eq!(parse_snapshot(&text[..n], 0x8689, -5), None, "cắt ở {n}");
    }
    for bad in ["end\n", "superio 8689\nend\n", "superio 8689 x\nend\n", "superio 8689 -5\n0 1 2\nend\n", "superio 8689 -5\n0 1 2 300\nend\n", "superio 8689 -5\n0 1 2 3 4\nend\n", "superio 8689 99999999999999999999\nend\n"] {
        assert_eq!(parse_snapshot(bad, 0x8689, -5), None, "{bad:?}");
    }
}

#[test]
fn disputed_ite_chips_get_the_duty_in_both_registers() {
    for id in [0x8771u16, 0x8772, 0x8790] {
        let sim = fresh(id);
        let b = board(&sim, id);
        let before = sim.dump();
        b.set_manual(0, 60.0).unwrap();
        // LHM: 7 bit ở 0x15; Linux: 8 bit ở 0x63. Cả hai đều phải từ mức đặt trở lên.
        assert_eq!((sim.get(0x15), sim.get(0x63)), (77, 153), "{id:04X}");
        b.release(0).unwrap();
        assert_eq!(sim.dump(), before, "{id:04X}");
    }
}

#[test]
fn chips_without_io_lock_are_never_unlocked() {
    for id in [0xC562u16, 0xC333, 0xC452] {
        let sim = fresh(id);
        let b = board(&sim, id);
        sim.locked.set(true);
        assert!(b.set_manual(0, 80.0).is_err() && b.fan(0).is_err());
        assert_eq!((sim.unlocks.get(), sim.writes.get()), (0, 0), "{id:04X}");
    }
}

#[test]
fn chip_identification() {
    let mb = msi();
    for (id, name) in [(0xB470, "NCT6771F"), (0xC330, "NCT6776F"), (0xC56F, "NCT6779D"), (0xD423, "NCT6796D"), (0xD42A, "NCT6796DR"), (0xD451, "NCT6797D"), (0xD802, "NCT6799D"), (0xD592, "NCT6687D")] {
        assert_eq!(nuvoton_model(id, &mb).map(|m| m.name), Some(name));
    }
    for id in [0x0000, 0xFFFF, 0x0541, 0x1005, 0x5217, 0x8805, 0xC800, 0xD593, 0xD400] {
        assert_eq!(nuvoton_model(id, &mb), None, "{id:04X}");
    }
    for id in [0xD42A, 0xD802] {
        assert_eq!(nuvoton_model(id, &other("X870E Nova WiFi")), None);
    }
    for id in [0x8631, 0x8638, 0x8705, 0x8883, 0xFFFF] {
        assert_eq!(ite_model(id), None, "{id:04X}");
    }
}

#[test]
fn value_decoding() {
    assert_eq!(count13_rpm(0x2B, 0x07), Some(1.35e6 / 1383.0));
    assert_eq!(count13_rpm(0xFF, 0x1F), Some(0.0));
    assert_eq!(count13_rpm(0, 0), None);
    assert_eq!(ite16_rpm(675), Some(1000.0));
    assert_eq!(ite16_rpm(0xFFFF), Some(0.0));
    assert_eq!(ite16_rpm(0x3F), None);
    assert_eq!(ite8_rpm(135, 8), Some(1250.0));
    assert_eq!(ite8_rpm(0, 2), None);
    assert_eq!(board_temp(45, 0x80), 45.5);
    assert!(board_temp(0x80, 0).is_nan() && board_temp(127, 0).is_nan());
}

/// Cổng cấu hình giả: mỗi khe có tối đa một chip, ghi lại mọi lần ghi cổng.
struct Ports {
    chips: [Option<(bool, u16)>; 2],
    slot: Cell<usize>,
    /// 0 = đóng, 1 = Nuvoton, 2 = ITE.
    mode: Cell<u8>,
    log: RefCell<Vec<(u16, u8)>>,
    base: u16,
}
impl Ports {
    fn new(chips: [Option<(bool, u16)>; 2]) -> Self {
        Self { chips, slot: Cell::new(0), mode: Cell::new(0), log: Default::default(), base: 0x0A20 }
    }
}
impl Lpc for Ports {
    fn slot(&self, slot: u64) -> Result<()> {
        self.slot.set(slot as usize);
        Ok(())
    }
    fn out(&self, port: u16, v: u8) -> Result<()> {
        let mut log = self.log.borrow_mut();
        log.push((port, v));
        let tail: Vec<u8> = log.iter().rev().take(4).map(|x| x.1).collect();
        if tail.starts_with(&[0x87, 0x87]) {
            self.mode.set(1);
        } else if tail.len() == 4 && tail[1..] == [0x55, 0x01, 0x87] {
            self.mode.set(2);
        } else if v == 0xAA || (v == 0x02 && port & 1 == 1) {
            self.mode.set(0);
        }
        Ok(())
    }
    fn inb(&self, reg: u8) -> Result<u8> {
        Ok(if reg == 0x28 { 0x10 } else { 0x0C })
    }
    fn inw(&self, reg: u8) -> Result<u16> {
        Ok(match self.chips[self.slot.get()] {
            Some((ite, id)) if self.mode.get() == if ite { 2 } else { 1 } => {
                if reg == 0x20 { id } else { self.base }
            }
            _ => 0xFFFF,
        })
    }
    fn outb(&self, _: u8, _: u8) -> Result<()> {
        assert_ne!(self.mode.get(), 0, "ghi cấu hình khi chưa vào chế độ cấu hình");
        Ok(())
    }
    fn find_bars(&self) -> Result<()> {
        Ok(())
    }
}

#[test]
fn probing_always_leaves_config_mode() {
    let mb = msi();
    let found = |chips| {
        let p = Ports::new(chips);
        let r = probe(&p, &mb);
        // Chip ITE ở 0x4E được giữ nguyên chế độ cấu hình như LpcIO.cs.
        if p.slot.get() == 0 || p.mode.get() != 2 {
            assert_eq!(p.mode.get(), 0, "{:?}", p.log.borrow());
        }
        assert!(p.log.borrow().iter().all(|&(port, _)| matches!(port, 0x2E | 0x2F | 0x4E | 0x4F)));
        r
    };
    let chip = |r: Result<Found>| r.map(|f| (f.model.name, f.port));
    assert_eq!(chip(found([None, Some((false, 0xD592))])), Ok(("NCT6687D", 0x4E)));
    assert_eq!(chip(found([Some((true, 0x8689)), Some((true, 0x8733))])), Ok(("IT8689E", 0x2E)));
    assert_eq!(chip(found([None, Some((true, 0x8733))])), Ok(("IT8792E", 0x4E)));
    assert_eq!(chip(found([Some((false, 0x0541)), Some((false, 0xC562))])), Ok(("NCT6779D", 0x4E)));
    assert_eq!(found([Some((false, 0x0541)), None]), Err("chip 0x0541 chưa được hỗ trợ".into()));
    assert_eq!(found([Some((true, 0x8705)), None]), Err("chip 0x8705 chưa được hỗ trợ".into()));
    assert!(found([None, None]).unwrap_err().contains("máy xách tay"));
    let mut bad = Ports::new([Some((false, 0xD592)), None]);
    bad.base = 0x0A21;
    assert!(probe(&bad, &mb).unwrap_err().contains("địa chỉ"));
    assert!(bad.log.borrow().contains(&(0x2E, 0xAA)));
}
