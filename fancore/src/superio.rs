//! Đọc và chỉnh quạt trên các chip Super I/O thường gặp (Nuvoton NCT668x, NCT67xx, ITE IT87xx) qua PawnIO.
//! Thanh ghi và trình tự dò chip theo LibreHardwareMonitor 0.9.6 (MPL-2.0). Chip nào không nhận ra chắc chắn thì từ chối.
//! Chỉ NCT6687D trên main MSI B650I là đã thử trên máy thật.
use crate::hw::{self, configure_registers, Guard, Module, Mutex, Result};
use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(key: isize, subkey: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut u16, size: *mut u32) -> i32;
}

/// Truy cập thanh ghi của khối giám sát. Phần quyết định chỉ dùng trait này nên thử được bằng chip giả.
pub(crate) trait Io {
    fn read(&self, reg: u16) -> Result<u8>;
    fn write(&self, reg: u16, v: u8) -> Result<()>;
    /// Giữ mutex ISA cho đến khi bỏ giá trị trả về.
    fn guard(&self) -> Result<Option<Guard<'_>>> {
        Ok(None)
    }
    /// Mở khóa vùng I/O của Nuvoton.
    fn unlock(&self) -> Result<()> {
        Ok(())
    }
}

/// Cổng cấu hình Super I/O ở khe đang chọn.
trait Lpc {
    fn slot(&self, slot: u64) -> Result<()>;
    fn out(&self, port: u16, v: u8) -> Result<()>;
    fn inb(&self, reg: u8) -> Result<u8>;
    fn inw(&self, reg: u8) -> Result<u16>;
    fn outb(&self, reg: u8, v: u8) -> Result<()>;
    fn find_bars(&self) -> Result<()>;
}
impl Lpc for hw::Board {
    fn slot(&self, slot: u64) -> Result<()> {
        self.module.call(c"ioctl_select_slot", &[slot], &mut [])
    }
    fn out(&self, port: u16, v: u8) -> Result<()> {
        hw::Board::outb(self, port, v)
    }
    fn inb(&self, reg: u8) -> Result<u8> {
        Ok(self.module.get(c"ioctl_superio_inb", reg as u64)? as u8)
    }
    fn inw(&self, reg: u8) -> Result<u16> {
        Ok(self.module.get(c"ioctl_superio_inw", reg as u64)? as u16)
    }
    fn outb(&self, reg: u8, v: u8) -> Result<()> {
        self.module.call(c"ioctl_superio_outb", &[reg as u64, v as u64], &mut [])
    }
    fn find_bars(&self) -> Result<()> {
        self.module.call(c"ioctl_find_bars", &[], &mut [])
    }
}

/// Nuvoton NCT67xx: chọn bank qua thanh ghi 0x4E, chỉ số/dữ liệu ở base+5/base+6.
struct Banked {
    raw: hw::Board,
    port: u16,
    id: u16,
}
impl Banked {
    fn select(&self, reg: u16) -> Result<()> {
        let (index, data) = (self.raw.base + 5, self.raw.base + 6);
        self.raw.outb(index, 0x4E)?;
        self.raw.outb(data, (reg >> 8) as u8)?;
        self.raw.outb(index, reg as u8)
    }
}
impl Io for Banked {
    fn read(&self, reg: u16) -> Result<u8> {
        self.select(reg)?;
        self.raw.inb(self.raw.base + 6)
    }
    fn write(&self, reg: u16, v: u8) -> Result<()> {
        self.select(reg)?;
        self.raw.outb(self.raw.base + 6, v)
    }
    fn guard(&self) -> Result<Option<Guard<'_>>> {
        self.raw.isa.lock().map(Some)
    }
    fn unlock(&self) -> Result<()> {
        enter_nuvoton(&self.raw, self.port)?;
        let done = self.raw.inw(0x20).and_then(|id| {
            if id != self.id {
                return Err(format!("chip quạt trả lời lạ: 0x{id:04X}"));
            }
            clear_io_lock(&self.raw)
        });
        self.raw.out(self.port, 0xAA)?;
        done
    }
}

/// ITE IT87xx: chỉ số/dữ liệu ở base+5/base+6.
struct Ite {
    raw: hw::Board,
    /// IT8688E không trả lại đúng chỉ số khi đọc thanh ghi chỉ số.
    echo: bool,
}
impl Io for Ite {
    fn read(&self, reg: u16) -> Result<u8> {
        let (index, data) = (self.raw.base + 5, self.raw.base + 6);
        self.raw.outb(index, reg as u8)?;
        let v = self.raw.inb(data)?;
        if self.echo && self.raw.inb(index)? != reg as u8 {
            return Err("chip quạt đang bị chương trình khác truy cập".into());
        }
        Ok(v)
    }
    fn write(&self, reg: u16, v: u8) -> Result<()> {
        let (index, data) = (self.raw.base + 5, self.raw.base + 6);
        self.raw.outb(index, reg as u8)?;
        self.raw.outb(data, v)?;
        self.raw.inb(index).map(|_| ())
    }
    fn guard(&self) -> Result<Option<Guard<'_>>> {
        self.raw.isa.lock().map(Some)
    }
}

/// Tên hãng và tên main lấy từ registry.
#[derive(Default)]
struct Mainboard {
    maker: String,
    product: String,
}
impl Mainboard {
    fn read() -> Self {
        Self { maker: bios_value("BaseBoardManufacturer"), product: bios_value("BaseBoardProduct") }
    }
    /// Đọc được cả hai tên, tức là đủ để phân biệt NCT6687D với NCT6687DR.
    fn known(&self) -> bool {
        !self.maker.is_empty() && !self.product.is_empty()
    }
    fn msi(&self) -> bool {
        let m = self.maker.to_ascii_uppercase();
        m.starts_with("MICRO-STAR") || m == "MSI"
    }
    fn product_has(&self, part: &str) -> bool {
        self.product.to_ascii_uppercase().contains(part)
    }
}

fn bios_value(name: &str) -> String {
    const HKLM: isize = 0x8000_0002u32 as i32 as isize;
    const REG_SZ_ONLY: u32 = 2;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"HARDWARE\DESCRIPTION\System\BIOS"), wide(name));
    let mut data = [0u16; 256];
    let mut size = std::mem::size_of_val(&data) as u32;
    let r = unsafe { RegGetValueW(HKLM, key.as_ptr(), name.as_ptr(), REG_SZ_ONLY, std::ptr::null_mut(), data.as_mut_ptr(), &mut size) };
    if r != 0 {
        return String::new();
    }
    let n = data.iter().position(|c| *c == 0).unwrap_or(data.len());
    String::from_utf16_lossy(&data[..n]).trim().to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    /// NCT668x: truy cập kiểu EC (trang/chỉ số/dữ liệu).
    Ec,
    Nuvoton,
    Ite,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Model {
    name: &'static str,
    family: Family,
}

fn nuvoton_model(id: u16, mb: &Mainboard) -> Option<Model> {
    let [id_high, rev] = id.to_be_bytes();
    // Trên main này hai mã dưới đây là chip khác (NCT5585D, NCT6796DS), chưa hỗ trợ.
    let nova = mb.product_has("X870E NOVA");
    let name = match (id_high, rev) {
        (0xB4, 0x70..=0x7F) => "NCT6771F",
        (0xC3, 0x30..=0x3F) => "NCT6776F",
        (0xC4, 0x50..=0x5F) => "NCT610XD",
        (0xC5, 0x60..=0x6F) => "NCT6779D",
        (0xC7, 0x32) => "NCT6683D",
        (0xC8, 0x03) => "NCT6791D",
        (0xC9, 0x11) => "NCT6792D",
        (0xC9, 0x13) => "NCT6792DA",
        (0xD1, 0x21) => "NCT6793D",
        (0xD3, 0x52) => "NCT6795D",
        (0xD4, 0x23) => "NCT6796D",
        (0xD4, 0x2A) if !nova => "NCT6796DR",
        (0xD4, 0x2B) => "NCT6798D",
        (0xD4, 0x40 | 0x41) => "NCT6686D",
        (0xD4, 0x51) => "NCT6797D",
        (0xD5, 0x92) if mb.msi() && ["B840", "B850", "X870", "Z890"].iter().any(|s| mb.product_has(s)) => "NCT6687DR",
        (0xD5, 0x92) => "NCT6687D",
        (0xD8, 0x02) if !nova => "NCT6799D",
        (0xD8, 0x06) => "NCT6701D",
        _ => return None,
    };
    let ec = matches!(name, "NCT6683D" | "NCT6686D" | "NCT6687D" | "NCT6687DR");
    Some(Model { name, family: if ec { Family::Ec } else { Family::Nuvoton } })
}

fn ite_model(id: u16) -> Option<Model> {
    let name = match id {
        0x8613 => "IT8613E",
        0x8620 => "IT8620E",
        0x8625 => "IT8625E",
        0x8628 => "IT8628E",
        0x8655 => "IT8655E",
        0x8665 => "IT8665E",
        0x8686 => "IT8686E",
        0x8688 => "IT8688E",
        0x8689 => "IT8689E",
        0x8696 => "IT8696E",
        0x8712 => "IT8712F",
        0x8716 => "IT8716F",
        0x8718 => "IT8718F",
        0x8720 => "IT8720F",
        0x8721 => "IT8721F",
        0x8726 => "IT8726F",
        0x8728 => "IT8728F",
        0x8771 => "IT8771E",
        0x8772 => "IT8772E",
        0x8790 => "IT8790E",
        0x8733 => "IT8792E",
        0x8695 => "IT87952E",
        _ => return None,
    };
    Some(Model { name, family: Family::Ite })
}

/// Chip tìm được khi dò.
#[derive(Debug, PartialEq)]
struct Found {
    model: Model,
    id: u16,
    port: u16,
    base: u16,
    version: u8,
}

fn enter_nuvoton(lpc: &impl Lpc, port: u16) -> Result<()> {
    lpc.out(port, 0x87)?;
    lpc.out(port, 0x87)
}

/// Bỏ khóa vùng I/O (cr 0x28 bit 4). Phải đang ở chế độ cấu hình.
fn clear_io_lock(lpc: &impl Lpc) -> Result<()> {
    let options = lpc.inb(0x28)?;
    if options & 0x10 != 0 {
        lpc.outb(0x28, options & !0x10)?;
    }
    Ok(())
}

fn has_io_lock(name: &str) -> bool {
    matches!(name, "NCT6791D" | "NCT6792D" | "NCT6792DA" | "NCT6793D" | "NCT6795D" | "NCT6796D" | "NCT6796DR" | "NCT6797D" | "NCT6798D" | "NCT6799D" | "NCT6701D")
}

/// Địa chỉ khối giám sát của thiết bị logic `ldn`, đọc hai lần phải giống nhau.
fn base_address(lpc: &impl Lpc, ldn: u8) -> Result<u16> {
    lpc.find_bars()?;
    lpc.outb(0x07, ldn)?;
    let a = lpc.inw(0x60)?;
    std::thread::sleep(Duration::from_millis(1));
    let b = lpc.inw(0x60)?;
    if a != b || a < 0x100 || a & 0xF007 != 0 {
        return Err(format!("địa chỉ chip không hợp lệ: 0x{a:04X}/0x{b:04X}"));
    }
    Ok(a)
}

/// Dò khe 0x2E rồi 0x4E theo trình tự của LpcIO.cs, dừng ở chip đầu tiên được hỗ trợ.
/// Phải giữ mutex ISA khi gọi.
fn probe(lpc: &impl Lpc, mb: &Mainboard) -> Result<Found> {
    let (mut unknown, mut failed) = (None, None);
    for (slot, port) in [(0u64, 0x2Eu16), (1, 0x4E)] {
        lpc.slot(slot)?;

        enter_nuvoton(lpc, port)?;
        let found = (|| {
            let id = lpc.inw(0x20)?;
            let Some(model) = nuvoton_model(id, mb) else {
                return Ok((None, (!matches!(id >> 8, 0 | 0xFF)).then_some(id)));
            };
            let base = base_address(lpc, 0x0B)?;
            if has_io_lock(model.name) {
                clear_io_lock(lpc)?;
            }
            Ok::<_, String>((Some(Found { model, id, port, base, version: 0 }), None))
        })();
        lpc.out(port, 0xAA)?;
        match found {
            Ok((Some(f), _)) => return Ok(f),
            Ok((None, other)) => unknown = unknown.or(other),
            Err(e) => failed = Some(e),
        }

        // Chip ITE thứ hai (0x4E) có thể đang ở sẵn chế độ cấu hình: đọc trước, không vào lại.
        let found = (|| {
            let mut id = if port == 0x4E { lpc.inw(0x20)? } else { 0xFFFF };
            if id == 0xFFFF {
                for v in [0x87, 0x01, 0x55, if port == 0x4E { 0xAA } else { 0x55 }] {
                    lpc.out(port, v)?;
                }
                id = lpc.inw(0x20)?;
            }
            let Some(model) = ite_model(id) else {
                return Ok((None, (!matches!(id, 0 | 0xFFFF)).then_some(id)));
            };
            let base = base_address(lpc, 0x04)?;
            let version = lpc.inb(0x22)? & 0x0F;
            Ok::<_, String>((Some(Found { model, id, port, base, version }), None))
        })();
        // Không thoát chế độ cấu hình của chip thứ hai (theo LpcIO.cs).
        if port != 0x4E {
            lpc.out(port, 0x02)?;
            lpc.out(port + 1, 0x02)?;
        }
        match found {
            Ok((Some(f), _)) => return Ok(f),
            Ok((None, other)) => unknown = unknown.or(other),
            Err(e) => failed = Some(e),
        }
    }
    Err(match (unknown, failed) {
        (Some(id), _) => format!("chip 0x{id:04X} chưa được hỗ trợ"),
        (None, Some(e)) => e,
        _ => "không tìm thấy chip điều khiển quạt trên main (máy xách tay thường không có chip này)".into(),
    })
}

/// Nơi đọc tốc độ quạt.
#[derive(Clone, Copy)]
enum Tach {
    /// RPM 16 bit (byte cao ở `reg`), từ `min` trở xuống là quạt đứng.
    Rpm { reg: u16, min: u16 },
    /// Bộ đếm 13 bit của NCT67xx.
    Count13(u16),
    /// Bộ đếm 16 bit của ITE.
    Ite16 { low: u16, high: u16 },
    /// Bộ đếm 8 bit của ITE đời cũ; hai quạt đầu có bộ chia ở thanh ghi 0x0B.
    Ite8 { reg: u16, fan: u8 },
    Off,
}

/// Thanh ghi điều khiển của một cổng quạt.
#[derive(Clone, Copy)]
enum Ctl {
    Ec(u16),
    Nuvoton { mode: u16, command: u16 },
    /// `ext`: thanh ghi mức 8 bit (chip mới). `main`: bit của quạt trong thanh ghi 0x13.
    Ite { control: u16, ext: Option<u16>, main: Option<u8> },
}

/// Ba byte gốc: [chế độ, mức lệnh, thanh ghi chính]. NCT668x: chế độ là bit chỉnh tay.
type Saved = [u8; 3];

fn is_manual(ctl: Ctl, s: Saved) -> bool {
    match ctl {
        Ctl::Ec(_) => s[0] != 0,
        Ctl::Nuvoton { .. } => s[0] >> 4 & 7 == 0,
        Ctl::Ite { .. } => s[0] & 0x80 == 0,
    }
}

struct Channel {
    name: String,
    tach: Tach,
    /// Thanh ghi mức đang chạy (Nuvoton).
    duty: Option<u16>,
    ctl: Option<Ctl>,
    writable: bool,
}

fn numbered(i: usize) -> String {
    format!("Quạt {}", i + 1)
}

fn ec_channels(model: Model, mb: &Mainboard) -> Vec<Channel> {
    let channel = |name: String, rpm: u16, duty: u16, ctl: Option<u16>, writable: bool| Channel {
        name,
        tach: Tach::Rpm { reg: rpm, min: 0 },
        duty: Some(duty),
        ctl: ctl.map(Ctl::Ec),
        writable,
    };
    if model.name == "NCT6687DR" {
        let head = ["CPU_FAN", "PUMP_FAN", "Quạt chipset", "EZ_CONN"];
        let head = head.iter().zip(0u16..).map(|(n, i)| channel(n.to_string(), 0x140 + 2 * i, 0x160 + i, Some(i), i < 2));
        // SYS_FAN1-7: chỉ đọc.
        let system = [(0x15E, 0xE05), (0x15C, 0xE04), (0x15A, 0xE03), (0x158, 0xE02), (0x156, 0xE01), (0x154, 0xE00), (0x152, 0xC93)];
        let system = system.into_iter().zip(1..).map(|((rpm, duty), n)| channel(format!("SYS_FAN{n}"), rpm, duty, None, false));
        return head.chain(system).collect();
    }
    // NCT6683D/6686D: trình điều khiển Linux không cho ghi trên phần lớn main dùng chip này, nên chỉ đọc.
    let writable = model.name == "NCT6687D" && mb.known();
    let b650i = mb.msi() && mb.product_has("B650I EDGE");
    (0..8u16)
        .map(|i| {
            let name = match i {
                0 if mb.msi() => "CPU_FAN".into(),
                1 if mb.msi() => "PUMP_FAN".into(),
                2 if b650i => "SYS_FAN".into(),
                3 if b650i => "Quạt chipset".into(),
                _ => numbered(i as usize),
            };
            channel(name, 0x140 + 2 * i, 0x160 + i, Some(i), writable)
        })
        .collect()
}

fn nuvoton_channels(model: Model) -> Vec<Channel> {
    let (fans, controls) = match model.name {
        "NCT6771F" => (4, 3),
        "NCT6776F" => (5, 3),
        "NCT610XD" => (3, 3),
        "NCT6779D" => (5, 5),
        "NCT6796DR" | "NCT6797D" | "NCT6798D" | "NCT6799D" | "NCT6701D" => (7, 7),
        _ => (6, 6),
    };
    let late = matches!(model.name, "NCT6797D" | "NCT6798D" | "NCT6799D");
    (0..fans)
        .map(|i| {
            let n = i as u16;
            let tach = match model.name {
                "NCT6771F" => Tach::Rpm { reg: 0x656 + 2 * n, min: (1_350_000u32 / 0xFFFF) as u16 },
                "NCT6776F" => Tach::Rpm { reg: 0x656 + 2 * n, min: (1_350_000u32 / 0x1FFF) as u16 },
                "NCT610XD" => Tach::Rpm { reg: 0x030 + 2 * n, min: (1_350_000u32 / 0x1FFF) as u16 },
                _ => Tach::Count13([0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC][i]),
            };
            let (duty, command, mode) = if model.name == "NCT610XD" {
                ([0x04A, 0x04B, 0x04C][i], [0x119, 0x129, 0x139][i], [0x113, 0x123, 0x133][i])
            } else {
                let last = if late { [0xA09, 0xB09] } else { [0x017, 0x029] };
                (
                    [0x001, 0x003, 0x011, 0x013, 0x015, last[0], last[1]][i],
                    [0x109, 0x209, 0x309, 0x809, 0x909, 0xA09, 0xB09][i],
                    [0x102, 0x202, 0x302, 0x802, 0x902, 0xA02, 0xB02][i],
                )
            };
            let ctl = (i < controls).then_some(Ctl::Nuvoton { mode, command });
            Channel { name: numbered(i), tach, duty: ctl.map(|_| duty), ctl, writable: ctl.is_some() }
        })
        .collect()
}

/// LHM coi ba chip này dùng mức 7 bit trong thanh ghi điều khiển, còn it87 của Linux lấy mức từ
/// thanh ghi 8 bit. Ghi cả hai để đằng nào quạt cũng không chạy dưới mức đặt.
fn disputed_duty(name: &str) -> bool {
    matches!(name, "IT8771E" | "IT8772E" | "IT8790E")
}

fn ite_channels(io: &dyn Io, model: Model, version: u8, first: bool) -> Result<Vec<Channel>> {
    let (fans, controls) = match model.name {
        "IT8613E" => (5, 4),
        "IT8625E" | "IT8628E" | "IT8665E" | "IT8689E" | "IT8696E" => (6, 6),
        "IT8686E" | "IT8688E" => (6, 5),
        "IT87952E" | "IT8655E" | "IT8792E" => (3, 3),
        "IT8620E" => (5, 5),
        _ => (5, 3),
    };
    let ext = matches!(
        model.name,
        "IT8721F" | "IT8728F" | "IT8665E" | "IT8686E" | "IT8688E" | "IT8689E" | "IT87952E" | "IT8628E" | "IT8625E" | "IT8620E" | "IT8613E" | "IT8792E" | "IT8655E" | "IT8696E"
    ) || disputed_duty(model.name);
    let alt = matches!(model.name, "IT8665E" | "IT8625E");
    let wide = model.name != "IT8712F" || version >= 8;
    let modes = if wide { io.read(0x0C)? } else { 0 };
    let sixth_off = if !wide {
        false
    } else if model.name == "IT8665E" {
        io.read(0x0B)? & 0x08 == 0
    } else {
        modes & 0x04 == 0
    };
    (0..fans)
        .map(|i| {
            let off = wide && match i {
                3 => modes & 0x10 == 0,
                4 => modes & 0x20 == 0,
                5 => sixth_off,
                _ => false,
            };
            let low: u16 = [0x0D, 0x0E, 0x0F, 0x80, 0x82, if alt { 0x93 } else { 0x4C }][i];
            let high: u16 = [0x18, 0x19, 0x1A, 0x81, 0x83, if alt { 0x94 } else { 0x4D }][i];
            let tach = match (off, wide) {
                (true, _) => Tach::Off,
                (false, true) => Tach::Ite16 { low, high },
                (false, false) => Tach::Ite8 { reg: low, fan: i as u8 },
            };
            let ctl = (i < controls).then(|| Ctl::Ite {
                control: [0x15, 0x16, 0x17, if alt { 0x1E } else { 0x7F }, if alt { 0x1F } else { 0xA7 }, if alt { 0x92 } else { 0xAF }][i],
                ext: ext.then(|| [0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB][i]),
                main: (i < 3).then_some(1 << i),
            });
            Ok(Channel { name: numbered(i), tach, duty: None, ctl, writable: first && ctl.is_some() })
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Fan {
    /// `None` = chip không đo được cổng này.
    pub rpm: Option<f32>,
    /// Mức quạt đang chạy (%), NaN nếu chip không cho biết.
    pub duty: f32,
    pub manual: bool,
}

/// Nhiệt độ do main đo (°C), NaN = không biết.
#[derive(Clone, Copy, Debug)]
pub struct Temps {
    pub system: f32,
    pub vrm: f32,
    pub chipset: f32,
    pub socket: f32,
    pub pcie: f32,
}

const DEFAULT_FLOOR: f32 = 60.0;

pub struct Board {
    io: Box<dyn Io>,
    model: Model,
    id: u16,
    channels: Vec<Channel>,
    /// Byte gốc của từng cổng chỉnh được.
    original: Vec<Option<Saved>>,
    /// Main MSI dùng NCT6687D: biết cách đấu dây của cảm biến và cổng quạt CPU.
    wired: bool,
    /// Main đã thử thật: biết chắc cổng nào là quạt CPU.
    proven: bool,
    floor: Cell<f32>,
}

impl Board {
    /// Tìm chip và nhớ trạng thái ban đầu của quạt. `saved`: file giữ bản chụp trạng thái tự động,
    /// dùng để trả đúng quạt về BIOS khi lần chạy trước bị tắt ngang.
    pub fn open(saved: Option<&Path>) -> Result<Self> {
        let mut raw = hw::Board {
            module: Module::load(include_bytes!("../pawnio/LpcIO.bin"))?,
            isa: Mutex::new("Global\\Access_ISABUS.HTP.Method")?,
            base: 0,
        };
        let mb = Mainboard::read();
        let found = {
            let _g = raw.isa.lock()?;
            probe(&raw, &mb)?
        };
        raw.base = found.base;
        let io: Box<dyn Io> = match found.model.family {
            Family::Ec => Box::new(raw),
            Family::Nuvoton => Box::new(Banked { raw, port: found.port, id: found.id }),
            Family::Ite => Box::new(Ite { raw, echo: found.model.name != "IT8688E" }),
        };
        let mut board = Self::new(io, &found, &mb)?;
        board.remember(saved, boot_time())?;
        Ok(board)
    }

    fn new(io: Box<dyn Io>, found: &Found, mb: &Mainboard) -> Result<Self> {
        let model = found.model;
        let channels = {
            let _g = io.guard()?;
            match model.family {
                Family::Ec => ec_channels(model, mb),
                Family::Nuvoton => nuvoton_channels(model),
                Family::Ite => {
                    let vendor = io.read(0x58)?;
                    let config = io.read(0x00)?;
                    let bit_missing = config & 0x10 == 0 && !matches!(model.name, "IT8655E" | "IT8665E");
                    if !matches!(vendor, 0x90 | 0x7F) || bit_missing {
                        return Err(format!("chip 0x{:04X} không trả lời đúng (0x{vendor:02X}/0x{config:02X})", found.id));
                    }
                    ite_channels(io.as_ref(), model, found.version, found.port == 0x2E)?
                }
            }
        };
        let original = vec![None; channels.len()];
        let wired = matches!(model.name, "NCT6687D" | "NCT6687DR") && mb.msi();
        let proven = model.name == "NCT6687D" && mb.msi() && mb.product_has("B650I EDGE");
        Ok(Self { io, model, id: found.id, channels, original, wired, proven, floor: Cell::new(DEFAULT_FLOOR) })
    }

    /// Đọc byte gốc. Cổng đang tự động thì chụp ra file; cổng đang chỉnh tay mà file có bản chụp
    /// của đúng chip này trong lần khởi động này thì lấy theo file. File chỉ chứa trạng thái tự động.
    fn remember(&mut self, saved: Option<&Path>, boot: i64) -> Result<()> {
        let mut now: Vec<(usize, Ctl, Saved)> = Vec::new();
        {
            let _g = self.io.guard()?;
            self.wake()?;
            for (i, c) in self.channels.iter().enumerate() {
                if let (Some(ctl), true) = (c.ctl, c.writable) {
                    now.push((i, ctl, self.capture(ctl)?));
                }
            }
        }
        for &(i, _, s) in &now {
            self.original[i] = Some(s);
        }
        let Some(path) = saved.filter(|_| !now.is_empty()) else { return Ok(()) };
        let old = read_text(path).and_then(|t| parse_snapshot(&t, self.id, boot)).unwrap_or_default();
        let mut rows: Vec<(usize, Saved)> = Vec::new();
        for &(i, ctl, s) in &now {
            if !is_manual(ctl, s) {
                rows.push((i, s));
            } else if let Some(row) = old.iter().find(|r| r.0 == i && !is_manual(ctl, r.1)) {
                self.original[i] = Some(row.1);
                rows.push(*row);
            }
        }
        // Không ghi được file thì chỉ mất khả năng phục hồi sau khi bị tắt ngang.
        let tmp = path.with_extension("tmp");
        if rows != old && std::fs::write(&tmp, snapshot_text(self.id, boot, &rows)).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
        Ok(())
    }

    pub fn chip(&self) -> &'static str {
        self.model.name
    }
    pub fn channels(&self) -> usize {
        self.channels.len()
    }
    pub fn name(&self, i: usize) -> String {
        self.channels.get(i).map_or_else(String::new, |c| c.name.clone())
    }
    pub fn writable(&self, i: usize) -> bool {
        self.channels.get(i).is_some_and(|c| c.writable)
    }
    /// Cổng chắc chắn là quạt CPU; `None` thì người dùng phải tự chọn.
    pub fn known_cpu_channel(&self) -> Option<usize> {
        self.proven.then_some(0)
    }
    /// Lúc đầu BIOS tự chỉnh cổng này (tính cả bản chụp khi lần chạy trước bị tắt ngang).
    pub fn original_is_auto(&self, i: usize) -> bool {
        match (self.control(i), self.original.get(i)) { (Ok(ctl), Some(Some(s))) => !is_manual(ctl, *s), _ => false }
    }
    /// Mức thấp nhất `set_manual` chấp nhận (%), trong khoảng 30-60.
    pub fn set_floor(&self, percent: f32) {
        self.floor.set(if percent.is_finite() { percent.clamp(30.0, DEFAULT_FLOOR) } else { DEFAULT_FLOOR });
    }

    fn channel(&self, i: usize) -> Result<&Channel> {
        self.channels.get(i).ok_or_else(|| format!("không có cổng quạt số {i}"))
    }
    fn control(&self, i: usize) -> Result<Ctl> {
        let c = self.channel(i)?;
        c.ctl.filter(|_| c.writable).ok_or_else(|| format!("cổng quạt {} chỉ đọc", c.name))
    }

    /// Việc cần làm trước mỗi lần truy cập (chip có thể đã đổi trạng thái sau khi máy ngủ). Phải giữ mutex.
    fn wake(&self) -> Result<()> {
        match self.model.family {
            Family::Ec => Ok(()),
            // NCT6701D không có mã nhà sản xuất để kiểm tra: mở khóa luôn.
            Family::Nuvoton if self.model.name == "NCT6701D" => self.io.unlock(),
            Family::Nuvoton => {
                let (high, low) = if self.model.name == "NCT610XD" { (0x80FE, 0x00FE) } else { (0x804F, 0x004F) };
                let ok = || Ok::<_, String>(u16::from_be_bytes([self.io.read(high)?, self.io.read(low)?]) == 0x5CA3);
                if ok()? {
                    return Ok(());
                }
                // Chip không có khóa thì không đụng tới thanh ghi cấu hình.
                if has_io_lock(self.model.name) {
                    self.io.unlock()?;
                }
                if ok()? { Ok(()) } else { Err(format!("chip {} không trả lời đúng mã nhà sản xuất", self.model.name)) }
            }
            // Hai chip này phải ở bank 0.
            Family::Ite if matches!(self.model.name, "IT8655E" | "IT8665E") => {
                let bank = self.io.read(0x06)?;
                self.io.write(0x06, bank & 0x9F)
            }
            Family::Ite => Ok(()),
        }
    }

    fn capture(&self, ctl: Ctl) -> Result<Saved> {
        let r = |reg| self.io.read(reg);
        Ok(match ctl {
            Ctl::Ec(n) => [r(0xA00)? >> n & 1, r(0xA28 + n)?, 0],
            Ctl::Nuvoton { mode, command } => [r(mode)?, r(command)?, 0],
            Ctl::Ite { control, ext, main } => [r(control)?, ext.map_or(Ok(0), r)?, main.map_or(Ok(0), |_| r(0x13))?],
        })
    }

    pub fn fan(&self, i: usize) -> Result<Fan> {
        let c = self.channel(i)?;
        let _g = self.io.guard()?;
        self.wake()?;
        let r = |reg| self.io.read(reg);
        let rpm = match c.tach {
            Tach::Rpm { reg, min } => {
                let v = u16::from_be_bytes([r(reg)?, r(reg + 1)?]);
                Some(if min == 0 || v > min { v as f32 } else { 0.0 })
            }
            Tach::Count13(reg) => count13_rpm(r(reg)?, r(reg + 1)?),
            Tach::Ite16 { low, high } => ite16_rpm(u16::from_le_bytes([r(low)?, r(high)?])),
            Tach::Ite8 { reg, fan } => {
                let v = r(reg)?;
                let divisor = if fan < 2 { 1u32 << (r(0x0B)? >> (3 * fan) & 7) } else { 2 };
                ite8_rpm(v, divisor)
            }
            Tach::Off => None,
        };
        let mut duty = match c.duty {
            Some(reg) => r(reg)? as f32 / 2.55,
            None => f32::NAN,
        };
        let manual = match c.ctl {
            None => false,
            Some(Ctl::Ec(n)) => r(0xA00)? >> n & 1 != 0,
            Some(ctl @ Ctl::Nuvoton { mode, .. }) => is_manual(ctl, [r(mode)?, 0, 0]),
            Some(ctl @ Ctl::Ite { control, ext, .. }) => {
                let v = r(control)?;
                let manual = is_manual(ctl, [v, 0, 0]);
                // Đang tự động thì chip không cho biết mức đang chạy.
                if manual {
                    duty = match ext {
                        Some(reg) => r(reg)? as f32 / 2.55,
                        None => (v & 0x7F) as f32 * 100.0 / 127.0,
                    };
                }
                manual
            }
        };
        Ok(Fan { rpm, duty, manual })
    }

    /// Chuyển quạt sang chỉnh tay ở mức `percent`.
    pub fn set_manual(&self, i: usize, percent: f32) -> Result<()> {
        let floor = self.floor.get();
        if !(floor..=100.0).contains(&percent) {
            return Err(format!("mức quạt {percent}% ngoài khoảng cho phép {floor}-100%"));
        }
        let ctl = self.control(i)?;
        // Chưa biết trạng thái gốc thì không được đổi.
        let original = self.original[i].ok_or("chưa đọc được trạng thái ban đầu của quạt")?;
        let command = (percent * 2.55).round() as u8;
        let _g = self.io.guard()?;
        self.wake()?;
        let done = match ctl {
            // Giữ nguyên trình tự của hw.rs; người gọi tự kiểm tra lại bằng `fan`.
            Ctl::Ec(n) => return configure_registers(self.io.as_ref(), n, command, true),
            Ctl::Nuvoton { mode, command: reg } => self
                .io
                .write(mode, 0)
                .and_then(|_| self.io.write(reg, command))
                .and_then(|_| self.expect(mode, 0))
                .and_then(|_| self.expect(reg, command)),
            Ctl::Ite { control, ext, main } => (|| {
                if let Some(bit) = main {
                    let v = self.io.read(0x13)?;
                    if v & bit == 0 {
                        self.io.write(0x13, v | bit)?;
                    }
                }
                let (first, second) = match ext {
                    Some(reg) => {
                        let soft = if self.model.name == "IT8689E" {
                            0x7F
                        } else if disputed_duty(self.model.name) {
                            (percent * 1.27).ceil() as u8
                        } else {
                            original[0] & 0x7F
                        };
                        ((control, soft), Some((reg, command)))
                    }
                    // Mức 7 bit, làm tròn lên để không xuống dưới mức sàn.
                    None => ((control, (percent * 1.27).ceil() as u8), None),
                };
                for (reg, v) in [Some(first), second].into_iter().flatten() {
                    self.io.write(reg, v)?;
                }
                for (reg, v) in [Some(first), second].into_iter().flatten() {
                    self.expect(reg, v)?;
                }
                Ok(())
            })(),
        };
        done.map_err(|e| match self.restore(ctl, original) {
            Ok(()) => e,
            Err(again) => format!("{e}; trả quạt về BIOS cũng lỗi: {again}"),
        })
    }

    fn expect(&self, reg: u16, v: u8) -> Result<()> {
        let got = self.io.read(reg)?;
        if got == v { Ok(()) } else { Err(format!("thanh ghi 0x{reg:03X} đọc lại 0x{got:02X}, cần 0x{v:02X}")) }
    }

    /// Ghi lại byte gốc rồi đọc kiểm tra. Phải giữ mutex.
    fn restore(&self, ctl: Ctl, s: Saved) -> Result<()> {
        let manual = is_manual(ctl, s);
        match ctl {
            Ctl::Ec(n) => {
                // NCT6687DR: trả đúng byte gốc. NCT6687D: luôn về tự động và để sẵn 100% trong thanh ghi
                // lệnh như hw.rs (chip còn kẹt chỉnh tay thì quạt chạy hết cỡ).
                let (command, manual) = if self.model.name == "NCT6687DR" { (s[1], manual) } else { (255, false) };
                configure_registers(self.io.as_ref(), n, command, manual)?;
                if (self.io.read(0xA00)? >> n & 1 != 0) != manual {
                    return Err("bit chỉnh tay chưa trở lại như cũ".into());
                }
                if manual { self.expect(0xA28 + n, command) } else { Ok(()) }
            }
            Ctl::Nuvoton { mode, command } => {
                let wrote = self.io.write(mode, s[0]);
                let wrote = wrote.and(self.io.write(command, s[1]));
                wrote?;
                self.expect(mode, s[0])?;
                // Đang tự động thì chip tự đổi thanh ghi mức, không so được.
                if manual { self.expect(command, s[1]) } else { Ok(()) }
            }
            Ctl::Ite { control, ext, main } => {
                let mut wrote = self.io.write(control, s[0]);
                if let Some(bit) = main {
                    wrote = wrote.and(self.io.read(0x13).and_then(|v| {
                        let back = v & !bit | s[2] & bit;
                        if back == v { Ok(()) } else { self.io.write(0x13, back) }
                    }));
                }
                if let Some(reg) = ext {
                    wrote = wrote.and(self.io.write(reg, s[1]));
                }
                wrote?;
                self.expect(control, s[0])?;
                if let Some(bit) = main {
                    if self.io.read(0x13)? & bit != s[2] & bit {
                        return Err("thanh ghi điều khiển chính chưa trở lại như cũ".into());
                    }
                }
                match ext {
                    Some(reg) if manual => self.expect(reg, s[1]),
                    _ => Ok(()),
                }
            }
        }
    }

    /// Trả quạt về trạng thái ban đầu (BIOS điều khiển) và kiểm tra.
    pub fn release(&self, i: usize) -> Result<()> {
        let ctl = self.control(i)?;
        let original = self.original[i].ok_or("chưa đọc được trạng thái ban đầu của quạt")?;
        let _g = self.io.guard()?;
        self.wake()?;
        self.restore(ctl, original)
    }

    /// Nhiệt độ do main đo; NaN ở main chưa biết cách đấu dây.
    pub fn temperatures(&self) -> Result<Temps> {
        let mut t = [f32::NAN; 5];
        if self.wired {
            let _g = self.io.guard()?;
            for (v, reg) in t.iter_mut().zip([0x102u16, 0x104, 0x106, 0x108, 0x10A]) {
                *v = board_temp(self.io.read(reg)?, self.io.read(reg + 1)?);
            }
        }
        let [system, vrm, chipset, socket, pcie] = t;
        Ok(Temps { system, vrm, chipset, socket, pcie })
    }

    /// Điện áp (+12V, +5V, +3.3V, VCore); NaN ở main chưa biết cách đấu dây.
    pub fn voltages(&self) -> Result<[f32; 4]> {
        if !self.wired {
            return Ok([f32::NAN; 4]);
        }
        let _g = self.io.guard()?;
        let v = |a: u16| Ok::<f32, String>(0.001 * (16.0 * self.io.read(a)? as f32 + (self.io.read(a + 1)? >> 4) as f32));
        Ok([v(0x120)? * 12.0, v(0x122)? * 5.0, v(0x130)?, v(0x124)?])
    }
}

fn board_temp(whole: u8, half: u8) -> f32 {
    let t = whole as i8 as f32 + (half >> 7) as f32 * 0.5;
    if (-40.0..=125.0).contains(&t) { t } else { f32::NAN }
}

fn count13_rpm(high: u8, low: u8) -> Option<f32> {
    let count = (high as u32) << 5 | (low & 0x1F) as u32;
    match count {
        0x1FFF.. => Some(0.0),
        0x15.. => Some(1.35e6 / count as f32),
        _ => None,
    }
}

fn ite16_rpm(count: u16) -> Option<f32> {
    match count {
        0xFFFF => Some(0.0),
        0x40.. => Some(1.35e6 / (count as f32 * 2.0)),
        _ => None,
    }
}

fn ite8_rpm(count: u8, divisor: u32) -> Option<f32> {
    match count {
        0 => None,
        0xFF => Some(0.0),
        _ => Some(1.35e6 / (count as u32 * divisor) as f32),
    }
}

/// Thời điểm khởi động máy (giây Unix), để biết bản chụp có còn thuộc lần chạy này.
fn boot_time() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    now as i64 - (unsafe { GetTickCount64() } / 1000) as i64
}

fn read_text(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut s = String::new();
    std::fs::File::open(path).ok()?.take(1000).read_to_string(&mut s).ok()?;
    Some(s)
}

fn snapshot_text(chip: u16, boot: i64, rows: &[(usize, Saved)]) -> String {
    let rows: String = rows.iter().map(|(i, [a, b, c])| format!("{i} {a} {b} {c}\n")).collect();
    format!("superio {chip:04X} {boot}\n{rows}end\n")
}

/// Các dòng của bản chụp nếu đúng định dạng, đúng chip và cùng lần khởi động (lệch tối đa 60 giây).
fn parse_snapshot(text: &str, chip: u16, boot: i64) -> Option<Vec<(usize, Saved)>> {
    let mut lines = text.strip_suffix("end\n")?.lines();
    let mut head = lines.next()?.split(' ');
    if head.next()? != "superio" || u16::from_str_radix(head.next()?, 16).ok()? != chip {
        return None;
    }
    if head.next()?.parse::<i64>().ok()?.abs_diff(boot) > 60 || head.next().is_some() {
        return None;
    }
    lines
        .map(|line| {
            let mut f = line.split(' ');
            let i = f.next()?.parse().ok()?;
            let mut s = [0; 3];
            for v in &mut s {
                *v = f.next()?.parse().ok()?;
            }
            f.next().is_none().then_some((i, s))
        })
        .collect()
}

#[cfg(test)]
mod tests;
