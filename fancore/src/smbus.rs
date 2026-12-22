//! Đọc cảm biến nhiệt trên RAM qua SMBus (PawnIO: PIIX4 của AMD hoặc I801 của Intel).
//! DDR5: hub SPD5118 ở 0x50-0x57, theo drivers/hwmon/spd5118.c của Linux.
//! DDR4: cảm biến JC-42.4 ở 0x18-0x1F, theo drivers/hwmon/jc42.c.
//! CHỈ ĐỌC: không ghi, không đổi trang của hub.
use crate::hw::{Module, Mutex, Result};

const BYTE_DATA: u64 = 2;
const WORD_DATA: u64 = 3;

const REG_TYPE: u8 = 0x00; // MR0:MR1
const REG_CAPABILITY: u8 = 0x05; // MR5, bit 1: có cảm biến nhiệt
const REG_SENSOR_CONFIG: u8 = 0x1A; // MR26, bit 0: cảm biến bị tắt
const REG_TEMP: u8 = 0x31; // MR49:MR50

const JC42_CAP: u8 = 0x00;
const JC42_CONFIG: u8 = 0x01;
const JC42_TEMP: u8 = 0x05;
const JC42_MANUFACTURER: u8 = 0x06;
const JC42_DEVICE: u8 = 0x07;

const HUB_BASE: u8 = 0x50;
const JC42_BASE: u8 = 0x18;

/// (hãng, mã chip, mặt nạ) theo bảng jc42_chips của Linux.
const JC42_CHIPS: [(u16, u16, u16); 26] = [
    (0x11D4, 0x0801, 0xFFFF), // ADT7408
    (0x001F, 0x8201, 0xFFFF), // AT30TS00
    (0x1114, 0x2200, 0xFF00), // Atmel TSE2004
    (0x1C68, 0x2200, 0xFF00), // Giantec TSE2004
    (0x132D, 0x3300, 0xFF00), // GT34TS02
    (0x00B3, 0x2200, 0xFF00), // IDT TSE2004
    (0x00B3, 0x2900, 0xFF00), // TS3000, TSE2002
    (0x00B3, 0x3000, 0xFF00), // TS3001
    (0x004D, 0x3E00, 0xFFFF), // MAX6604
    (0x0054, 0x0200, 0xFFFC), // MCP9804
    (0x0054, 0x0400, 0xFFFC), // MCP9808
    (0x0054, 0x2000, 0xFFFC), // MCP98242
    (0x0054, 0x2100, 0xFFFC), // MCP98243
    (0x0054, 0x2200, 0xFF00), // Microchip TSE2004
    (0x0054, 0x0000, 0xFFFE), // MCP9843, MCP9805
    (0x1131, 0xA200, 0xFFFC), // SE97
    (0x1B09, 0x0800, 0xFFE0), // CAT6095, CAT34TS02
    (0x1B09, 0x0A00, 0xFFF0), // CAT34TS02C
    (0x1B09, 0x2200, 0xFF00), // ON TSE2004
    (0x1131, 0xA100, 0xFFFC), // SE98
    (0x1C85, 0x2200, 0xFF00), // Seiko TSE2004
    (0x104A, 0x0101, 0xFFFF), // STTS424
    (0x104A, 0x0000, 0xFFFE), // STTS424E
    (0x104A, 0x0300, 0xFFFF), // STTS2002
    (0x104A, 0x2200, 0xFF00), // ST TSE2004
    (0x104A, 0x0200, 0xFFFF), // STTS3000
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Spd5118,
    Jc42,
}

pub struct Ram {
    module: Module,
    bus: Mutex,
    /// Chỉ chip PIIX4 có nhiều cổng cần chọn.
    piix4: bool,
    kind: Kind,
    slots: Vec<u8>,
}

impl Ram {
    /// Tìm các thanh RAM có cảm biến nhiệt (PIIX4: cổng SMBus 0).
    pub fn open() -> Result<Self> {
        let (module, piix4) = match Module::load(include_bytes!("../pawnio/SmbusPIIX4.bin")) {
            Ok(m) => (m, true),
            Err(amd) => match Module::load(include_bytes!("../pawnio/SmbusI801.bin")) {
                Ok(m) => (m, false),
                Err(intel) => return Err(format!("không mở được SMBus. AMD: {amd}. Intel: {intel}")),
            },
        };
        let bus = Mutex::new("Global\\Access_SMBUS.HTP.Method")?;
        let mut ram = Self { module, bus, piix4, kind: Kind::Spd5118, slots: Vec::new() };
        (ram.kind, ram.slots) = ram.locked(|| detect(|addr, reg, protocol| ram.read(addr, reg, protocol)))?;
        if ram.slots.is_empty() {
            return Err("không tìm thấy cảm biến nhiệt trên RAM".into());
        }
        Ok(ram)
    }

    /// Vị trí 0..8 (địa chỉ trừ địa chỉ đầu dải) của các thanh có cảm biến, tăng dần.
    pub fn addresses(&self) -> Vec<u8> {
        self.slots.clone()
    }

    /// (vị trí, nhiệt độ °C) theo thứ tự của `addresses`; `None` = đọc lỗi.
    pub fn temperatures(&self) -> Vec<(u8, Option<f32>)> {
        self.locked(|| {
            self.slots.iter().map(|&s| (s, temperature(self.kind, s, |a, r, p| self.read(a, r, p)))).collect()
        })
        .unwrap_or_else(|_| self.slots.iter().map(|&s| (s, None)).collect())
    }

    /// Giữ mutex SMBus; với PIIX4 thì chuyển sang cổng 0, làm xong trả lại cổng cũ.
    fn locked<T>(&self, work: impl FnOnce() -> T) -> Result<T> {
        let _g = self.bus.lock()?;
        if !self.piix4 {
            return Ok(work());
        }
        let old = self.module.get(c"ioctl_piix4_port_sel", 0)?;
        let out = work();
        // Module từ chối đổi cổng khi bus còn bận (vừa quá giờ): chờ rồi thử lại một lần.
        if old != 0 && self.module.get(c"ioctl_piix4_port_sel", old).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            self.module.get(c"ioctl_piix4_port_sel", old)?;
        }
        Ok(out)
    }

    /// Giao dịch đọc SMBus duy nhất của module này. Phải giữ mutex khi gọi.
    fn read(&self, addr: u8, reg: u8, protocol: u64) -> Result<u16> {
        if !allowed(addr) {
            return Err(format!("địa chỉ 0x{addr:02X} không phải RAM"));
        }
        let mut out = [0];
        // [địa chỉ, 1 = đọc, thanh ghi, kiểu giao dịch]
        self.module.call(c"ioctl_smbus_xfer", &[addr as u64, 1, reg as u64, protocol], &mut out)?;
        Ok(out[0] as u16)
    }
}

fn allowed(addr: u8) -> bool {
    matches!(addr, 0x18..=0x1F | 0x50..=0x57)
}

/// Có hub DDR5 thì chỉ dùng hub, không dò dải JC-42.
fn detect(read: impl Fn(u8, u8, u64) -> Result<u16>) -> (Kind, Vec<u8>) {
    let hubs: Vec<u8> = (0..8).filter(|s| read(HUB_BASE + s, REG_TYPE, WORD_DATA).is_ok_and(is_hub)).collect();
    if hubs.is_empty() {
        let found = (0..8).filter(|s| {
            // Thanh ghi 16 bit của JC-42 truyền byte cao trước.
            let word = |reg| read(JC42_BASE + s, reg, WORD_DATA).map(u16::swap_bytes);
            let identity = || -> Result<bool> {
                Ok(is_jc42(word(JC42_CAP)?, word(JC42_CONFIG)?, word(JC42_MANUFACTURER)?, word(JC42_DEVICE)?))
            };
            identity().unwrap_or(false)
        });
        return (Kind::Jc42, found.collect());
    }
    let with_sensor = hubs.into_iter().filter(|s| {
        let byte = |reg| read(HUB_BASE + s, reg, BYTE_DATA).map(|v| v as u8);
        let ok = || -> Result<bool> { Ok(has_sensor(byte(REG_CAPABILITY)?, byte(REG_SENSOR_CONFIG)?)) };
        ok().unwrap_or(false)
    });
    (Kind::Spd5118, with_sensor.collect())
}

fn temperature(kind: Kind, slot: u8, read: impl Fn(u8, u8, u64) -> Result<u16>) -> Option<f32> {
    match kind {
        Kind::Spd5118 => {
            let [low, high] = read(HUB_BASE + slot, REG_TEMP, WORD_DATA).ok()?.to_le_bytes();
            decode_temp(low, high)
        }
        Kind::Jc42 => decode_jc42(read(JC42_BASE + slot, JC42_TEMP, WORD_DATA).ok()?.swap_bytes()),
    }
}

/// Nhận cảm biến như jc42_detect của Linux, thêm điều kiện cảm biến không bị tắt (config bit 8).
fn is_jc42(capability: u16, config: u16, manufacturer: u16, device: u16) -> bool {
    capability & 0xFF00 == 0
        && config & 0xF820 == 0
        && config & 0x0100 == 0
        && (device & 0xFF00 != 0x2200 || capability & 0x0062 == 0x0062)
        && JC42_CHIPS.iter().any(|&(m, d, mask)| manufacturer == m && device & mask == d)
}

/// Số có dấu 13 bit ở bit 12..0, mỗi đơn vị 0,0625 °C; bit 15..13 là cờ báo động.
fn decode_jc42(raw: u16) -> Option<f32> {
    let t = (((raw << 3) as i16) >> 3) as f32 * 0.0625;
    (-40.0..=125.0).contains(&t).then_some(t)
}

/// MR0 = 0x51, MR1 = 0x18 (đọc word: byte thấp là MR0).
fn is_hub(type_word: u16) -> bool {
    type_word.to_le_bytes() == [0x51, 0x18]
}

fn has_sensor(capability: u8, config: u8) -> bool {
    capability & 0x02 != 0 && config & 0x01 == 0
}

/// MR49 (thấp), MR50 (cao): số có dấu 11 bit ở bit 12..2, mỗi đơn vị 0,25 °C.
fn decode_temp(low: u8, high: u8) -> Option<f32> {
    let steps = ((u16::from_le_bytes([low, high]) << 3) as i16) >> 5;
    let t = steps as f32 * 0.25;
    (-40.0..=125.0).contains(&t).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_decoding() {
        assert_eq!(decode_temp(0x74, 0x03), Some(55.25));
        assert_eq!(decode_temp(0x7C, 0x03), Some(55.75));
        assert_eq!(decode_temp(0x00, 0x00), Some(0.0));
        assert_eq!(decode_temp(0xFC, 0x1F), Some(-0.25));
        assert_eq!(decode_temp(0x77, 0xE3), Some(55.25), "bit ngoài 12..2 bị bỏ qua");
        assert_eq!(decode_temp(0xD0, 0x07), Some(125.0));
        assert_eq!(decode_temp(0xD4, 0x07), None);
        assert_eq!(decode_temp(0x80, 0x1D), Some(-40.0));
        assert_eq!(decode_temp(0x7C, 0x1D), None);
    }

    #[test]
    fn hub_recognition() {
        assert!(is_hub(0x1851));
        for other in [0x5118, 0x0000, 0xFFFF] {
            assert!(!is_hub(other), "{other:04X}");
        }
        assert!(has_sensor(0x03, 0x00));
        assert!(!has_sensor(0x01, 0x00), "không có cảm biến");
        assert!(!has_sensor(0x03, 0x01), "cảm biến bị tắt");
    }

    /// Bus giả: (địa chỉ, thanh ghi) -> word như bộ điều khiển trả về (byte đầu trên dây ở thấp).
    fn fake(regs: &[(u8, u8, u16)]) -> impl Fn(u8, u8, u64) -> Result<u16> + '_ {
        |addr, reg, _| {
            assert!(allowed(addr), "{addr:02X}");
            regs.iter().find(|r| r.0 == addr && r.1 == reg).map(|r| r.2).ok_or_else(|| "NACK".into())
        }
    }

    fn jc42_at(addr: u8) -> [(u8, u8, u16); 5] {
        [
            (addr, JC42_CAP, 0x00EF_u16.swap_bytes()),
            (addr, JC42_CONFIG, 0),
            (addr, JC42_MANUFACTURER, 0x00B3_u16.swap_bytes()),
            (addr, JC42_DEVICE, 0x2214_u16.swap_bytes()),
            (addr, JC42_TEMP, 0xC230_u16.swap_bytes()),
        ]
    }

    #[test]
    fn only_ram_addresses() {
        for addr in 0..=0x7F {
            assert_eq!(allowed(addr), (0x18..=0x1F).contains(&addr) || (0x50..=0x57).contains(&addr), "{addr:02X}");
        }
    }

    #[test]
    fn jc42_recognition() {
        assert!(is_jc42(0x00EF, 0x0000, 0x00B3, 0x2214));
        assert!(is_jc42(0x007F, 0x0000, 0x1B09, 0x0813));
        assert!(!is_jc42(0x01EF, 0x0000, 0x00B3, 0x2214), "capability lạ");
        assert!(!is_jc42(0x00EF, 0x0020, 0x00B3, 0x2214), "bit config dành riêng");
        assert!(!is_jc42(0x00EF, 0x0100, 0x00B3, 0x2214), "đang tắt");
        assert!(!is_jc42(0x000F, 0x0000, 0x00B3, 0x2214), "TSE2004 thiếu capability");
        assert!(!is_jc42(0x00EF, 0x0000, 0x1234, 0x2214), "hãng lạ");
        assert!(!is_jc42(0x00EF, 0x0000, 0x00B3, 0x4400), "chip lạ");
        assert!(!is_jc42(0, 0, 0, 0));
        assert!(!is_jc42(0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF));
    }

    #[test]
    fn jc42_decoding() {
        assert_eq!(decode_jc42(0x0230), Some(35.0));
        assert_eq!(decode_jc42(0xE231), Some(35.0625), "cờ báo động bị bỏ qua");
        assert_eq!(decode_jc42(0x1FFC), Some(-0.25));
        assert_eq!(decode_jc42(0x07D0), Some(125.0));
        assert_eq!(decode_jc42(0x07D1), None);
        assert_eq!(decode_jc42(0x1D80), Some(-40.0));
        assert_eq!(decode_jc42(0x1000), None);
    }

    #[test]
    fn ddr4_sensors() {
        let regs = [jc42_at(0x18), jc42_at(0x1A)].concat();
        assert_eq!(detect(fake(&regs)), (Kind::Jc42, vec![0, 2]));
        assert_eq!(temperature(Kind::Jc42, 2, fake(&regs)), Some(35.0));
        assert_eq!(temperature(Kind::Jc42, 1, fake(&regs)), None);
        assert_eq!(detect(fake(&[])), (Kind::Jc42, vec![]));
    }

    #[test]
    fn ddr5_hubs_stop_the_jc42_scan() {
        let regs = [
            (0x51, REG_TYPE, 0x1851),
            (0x51, REG_CAPABILITY, 0x03),
            (0x51, REG_SENSOR_CONFIG, 0x00),
            (0x51, REG_TEMP, 0x0374),
            (0x53, REG_TYPE, 0x1851),
            (0x53, REG_CAPABILITY, 0x03),
            (0x53, REG_SENSOR_CONFIG, 0x00),
        ];
        let read = fake(&regs);
        let strict = |a: u8, r, p| {
            assert!((0x50..=0x57).contains(&a));
            read(a, r, p)
        };
        assert_eq!(detect(strict), (Kind::Spd5118, vec![1, 3]));
        assert_eq!(temperature(Kind::Spd5118, 1, &read), Some(55.25));
        // Hub không có cảm biến vẫn là DDR5: không dò 0x18-0x1F.
        let bare = [(0x50, REG_TYPE, 0x1851)];
        assert_eq!(detect(fake(&bare)), (Kind::Spd5118, vec![]));
    }
}
