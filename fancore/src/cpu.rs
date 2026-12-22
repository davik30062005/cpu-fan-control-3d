//! Đọc nhiệt độ CPU AMD (family 17h/19h/1Ah) và Intel qua PawnIO. Chỉ đọc.
//! Địa chỉ thanh ghi theo Amd17Cpu.cs và IntelCpu.cs của LibreHardwareMonitor 0.9.6 (MPL-2.0).
use crate::hw::{Module, Mutex, Result};
use core::arch::x86_64::__cpuid;
use std::ffi::c_void;

const SMN_TCTL: u32 = 0x0005_9800;
const MSR_THERM_STATUS: u32 = 0x19C;
const MSR_TEMPERATURE_TARGET: u32 = 0x1A2;
const MSR_PACKAGE_THERM_STATUS: u32 = 0x1B1;

pub struct Cpu {
    module: Module,
    kind: Kind,
}

enum Kind {
    Amd { pci: Mutex, offset: f32, ccd_base: Option<u32> },
    Intel { tjmax: f32, package: bool },
}

#[derive(Debug, PartialEq)]
enum Chip {
    Amd { family: u32, model: u32 },
    /// `package`: có cảm biến nhiệt chung cả chip; không thì đọc từng nhân.
    Intel { package: bool },
}

impl Cpu {
    pub fn open() -> Result<Self> {
        let l0 = __cpuid(0);
        let vendor = bytes(&[l0.ebx, l0.edx, l0.ecx]);
        let thermal = if l0.eax >= 6 { __cpuid(6).eax } else { 0 };
        match identify(&vendor, __cpuid(1).eax, thermal)? {
            Chip::Amd { family, model } => Ok(Self {
                module: Module::load(include_bytes!("../pawnio/AMDFamily17.bin"))?,
                kind: Kind::Amd {
                    pci: Mutex::new("Global\\Access_PCI")?,
                    offset: tctl_offset(family, &brand()),
                    ccd_base: ccd_base(family, model),
                },
            }),
            Chip::Intel { package } => {
                let module = Module::load(include_bytes!("../pawnio/IntelMSR.bin"))?;
                let tjmax = tjmax(module.get(c"ioctl_read_msr", MSR_TEMPERATURE_TARGET as u64)?);
                Ok(Self { module, kind: Kind::Intel { tjmax, package } })
            }
        }
    }

    /// Nhiệt độ (°C): Tctl/Tdie trên AMD, cả chip (hoặc nhân nóng nhất) trên Intel.
    /// Lỗi nghĩa là mất cảm biến.
    pub fn temperature(&self) -> Result<f32> {
        match &self.kind {
            Kind::Amd { pci, offset, .. } => {
                let _g = pci.lock()?;
                checked(decode_tctl(self.smn(SMN_TCTL)?) + offset)
            }
            Kind::Intel { tjmax, package: true } => {
                let raw = self.msr(MSR_PACKAGE_THERM_STATUS)?;
                checked(decode_intel(raw, *tjmax).ok_or("CPU báo số đo nhiệt độ không hợp lệ")?)
            }
            Kind::Intel { tjmax, package: false } => {
                let mut hottest: Option<f32> = None;
                on_each_processor(|| {
                    if let Some(t) = self.msr(MSR_THERM_STATUS).ok().and_then(|raw| decode_intel(raw, *tjmax)) {
                        hottest = Some(hottest.map_or(t, |h| h.max(t)));
                    }
                });
                checked(hottest.ok_or("không đọc được nhiệt độ nhân CPU nào")?)
            }
        }
    }

    /// Nhiệt độ (°C) khối nhân (CCD) nóng nhất của AMD. `None` = chip không báo hoặc là Intel.
    pub fn ccd(&self) -> Option<f32> {
        let Kind::Amd { pci, ccd_base: Some(base), .. } = &self.kind else { return None };
        let _g = pci.lock().ok()?;
        hottest_ccd(*base, |addr| self.smn(addr).ok())
    }

    fn smn(&self, addr: u32) -> Result<u32> {
        Ok(self.module.get(c"ioctl_read_smn", addr as u64)? as u32)
    }

    fn msr(&self, msr: u32) -> Result<u64> {
        self.module.get(c"ioctl_read_msr", msr as u64)
    }
}

fn bytes(regs: &[u32]) -> Vec<u8> {
    regs.iter().flat_map(|r| r.to_le_bytes()).collect()
}

/// Tên CPU ở CPUID 0x80000002..4; rỗng nếu chip không có.
fn brand() -> String {
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return String::new();
    }
    let regs: Vec<u32> = (0x8000_0002..=0x8000_0004u32)
        .flat_map(|leaf| {
            let r = __cpuid(leaf);
            [r.eax, r.ebx, r.ecx, r.edx]
        })
        .collect();
    String::from_utf8_lossy(&bytes(&regs)).trim_matches(['\0', ' ']).to_string()
}

/// `signature` = CPUID.01H:EAX, `thermal` = CPUID.06H:EAX.
fn identify(vendor: &[u8], signature: u32, thermal: u32) -> Result<Chip> {
    let base = (signature >> 8) & 0xF;
    let family = if base == 0xF { base + ((signature >> 20) & 0xFF) } else { base };
    let mut model = (signature >> 4) & 0xF;
    if base == 0x6 || base == 0xF {
        model |= (signature >> 12) & 0xF0;
    }
    let unsupported = || format!("CPU này chưa được hỗ trợ đo nhiệt độ (family {family:02X}h, model {model:02X}h)");
    match vendor {
        b"AuthenticAMD" if matches!(family, 0x17 | 0x19 | 0x1A) => Ok(Chip::Amd { family, model }),
        b"GenuineIntel" if family == 6 && intel_model_known(model) => {
            let (core, package) = (thermal & 1 != 0, thermal & (1 << 6) != 0);
            if core || package { Ok(Chip::Intel { package }) } else { Err("CPU Intel này không có cảm biến nhiệt".into()) }
        }
        _ => Err(unsupported()),
    }
}

/// Các model family 6 mà IntelCpu.cs đọc TjMax từ MSR 0x1A2.
fn intel_model_known(model: u32) -> bool {
    matches!(
        model,
        0x1A | 0x1E | 0x1F | 0x25 | 0x2A | 0x2C | 0x2D | 0x2E | 0x2F | 0x36 | 0x37 | 0x3A | 0x3C | 0x3D | 0x3E | 0x3F
            | 0x45 | 0x46 | 0x47 | 0x4A | 0x4C | 0x4D | 0x4E | 0x4F | 0x55 | 0x56 | 0x5A | 0x5C | 0x5D | 0x5E | 0x5F
            | 0x66 | 0x6A | 0x6C | 0x7A | 0x7D | 0x7E | 0x86 | 0x8C | 0x8D | 0x8E | 0x8F | 0x96 | 0x97 | 0x9A | 0x9C
            | 0x9E | 0xA5 | 0xA6 | 0xA7 | 0xAA | 0xAC | 0xB7 | 0xBA | 0xBD | 0xBE | 0xBF | 0xC5 | 0xC6
    )
}

/// Tctl của vài chip Zen/Zen+ được cộng thêm so với nhiệt độ thật.
fn tctl_offset(family: u32, name: &str) -> f32 {
    let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
    if family != 0x17 {
        0.0
    } else if has(&["1600X", "1700X", "1800X"]) {
        -20.0
    } else if has(&["Threadripper 19", "Threadripper 29"]) {
        -27.0
    } else if has(&["2700X"]) {
        -10.0
    } else {
        0.0
    }
}

/// Địa chỉ SMN của CCD đầu tiên; `None` = model không được biết là có.
fn ccd_base(family: u32, model: u32) -> Option<u32> {
    match (family, model) {
        (0x19, 0x61) | (0x1A, 0x44) => Some(0x0005_9B08), // Raphael, Granite Ridge
        (0x17, 0x31 | 0x71) | (0x19, 0x21) => Some(0x0005_9954), // Zen 2, Zen 3
        _ => None,
    }
}

fn hottest_ccd(base: u32, read: impl Fn(u32) -> Option<u32>) -> Option<f32> {
    (0..8).filter_map(|i| decode_ccd(read(base + 4 * i)?)).reduce(f32::max)
}

/// 12 bit thấp, mỗi đơn vị 0,125 °C, lệch 305 °C.
fn decode_ccd(raw: u32) -> Option<f32> {
    let t = (raw & 0xFFF) as f32 * 0.125 - 305.0;
    (0.0..125.0).contains(&t).then_some(t)
}

fn decode_tctl(raw: u32) -> f32 {
    let t = (raw >> 21) as f32 * 0.125;
    if raw & (1 << 19) != 0 { t - 49.0 } else { t }
}

/// TjMax ở bit 23..16; giá trị lạ thì dùng 100 °C.
fn tjmax(raw: u64) -> f32 {
    let t = (raw >> 16) & 0xFF;
    if (60..=125).contains(&t) { t as f32 } else { 100.0 }
}

/// Bit 31: số đo hợp lệ; bit 22..16: còn cách TjMax bao nhiêu độ.
fn decode_intel(raw: u64, tjmax: f32) -> Option<f32> {
    (raw & (1 << 31) != 0).then(|| tjmax - ((raw >> 16) & 0x7F) as f32)
}

fn checked(t: f32) -> Result<f32> {
    if (5.0..=125.0).contains(&t) { Ok(t) } else { Err(format!("nhiệt độ CPU vô lý: {t} °C")) }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GroupAffinity {
    mask: usize,
    group: u16,
    reserved: [u16; 3],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> *mut c_void;
    fn GetActiveProcessorGroupCount() -> u16;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn SetThreadGroupAffinity(thread: *mut c_void, new: *const GroupAffinity, old: *mut GroupAffinity) -> i32;
}

/// Chạy `work` lần lượt trên từng bộ xử lý logic, xong trả lại affinity cũ.
fn on_each_processor(mut work: impl FnMut()) {
    let thread = unsafe { GetCurrentThread() };
    let mut original = None;
    for group in 0..unsafe { GetActiveProcessorGroupCount() } {
        for i in 0..unsafe { GetActiveProcessorCount(group) }.min(usize::BITS) {
            let new = GroupAffinity { mask: 1 << i, group, ..Default::default() };
            let mut old = GroupAffinity::default();
            if unsafe { SetThreadGroupAffinity(thread, &new, &mut old) } != 0 {
                original.get_or_insert(old);
                work();
            }
        }
    }
    if let Some(old) = original {
        unsafe { SetThreadGroupAffinity(thread, &old, std::ptr::null_mut()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMD: &[u8] = b"AuthenticAMD";
    const INTEL: &[u8] = b"GenuineIntel";

    #[test]
    fn identification() {
        // 7800X3D: family 19h, model 61h.
        assert_eq!(identify(AMD, 0x00A6_0F12, 0), Ok(Chip::Amd { family: 0x19, model: 0x61 }));
        assert_eq!(identify(AMD, 0x00B4_0F40, 0), Ok(Chip::Amd { family: 0x1A, model: 0x44 }));
        assert_eq!(identify(AMD, 0x0080_0F11, 0), Ok(Chip::Amd { family: 0x17, model: 0x01 }));
        assert!(identify(AMD, 0x0060_0F12, 0).is_err(), "family 15h");
        assert_eq!(identify(INTEL, 0x000B_0671, 0x41), Ok(Chip::Intel { package: true }));
        assert_eq!(identify(INTEL, 0x0001_06A5, 0x01), Ok(Chip::Intel { package: false }));
        assert!(identify(INTEL, 0x000B_0671, 0).is_err(), "không có cảm biến");
        assert!(identify(INTEL, 0x0000_06FB, 0x41).is_err(), "Core 2 không có TjMax trong MSR");
        assert!(identify(INTEL, 0x000F_0662, 0x41).is_err(), "model lạ");
        assert!(identify(INTEL, 0x0000_0F43, 0x41).is_err(), "NetBurst");
        assert!(identify(b"HygonGenuine", 0x0090_0F01, 0x41).is_err());
    }

    #[test]
    fn offsets_and_ccd_bases() {
        assert_eq!(tctl_offset(0x17, "AMD Ryzen 7 1700X Eight-Core Processor"), -20.0);
        assert_eq!(tctl_offset(0x17, "AMD Ryzen 7 2700X Eight-Core Processor"), -10.0);
        assert_eq!(tctl_offset(0x17, "AMD Ryzen Threadripper 2950X 16-Core Processor"), -27.0);
        assert_eq!(tctl_offset(0x17, "AMD Ryzen 7 2700 Eight-Core Processor"), 0.0);
        assert_eq!(tctl_offset(0x19, "AMD Ryzen 7 7800X3D 8-Core Processor"), 0.0);
        assert_eq!(ccd_base(0x19, 0x61), Some(0x59B08));
        assert_eq!(ccd_base(0x1A, 0x44), Some(0x59B08));
        assert_eq!(ccd_base(0x17, 0x71), Some(0x59954));
        assert_eq!(ccd_base(0x19, 0x21), Some(0x59954));
        assert_eq!(ccd_base(0x19, 0x44), None);
        assert_eq!(ccd_base(0x17, 0x08), None);
    }

    #[test]
    fn hottest_valid_ccd() {
        let read = |a: u32| match a {
            0x59B08 => Some(2920),
            0x59B0C => Some(3000),
            0x59B10 => Some(0xFFF),
            0x59B14 => None,
            _ => Some(0),
        };
        assert_eq!(hottest_ccd(0x59B08, read), Some(70.0));
        assert_eq!(hottest_ccd(0x59B08, |_| Some(0)), None);
        assert_eq!(hottest_ccd(0x59B08, |a| (a == 0x59B24).then_some(2920)), Some(60.0), "CCD thứ 8");
        assert_eq!(hottest_ccd(0x59B08, |a| (a == 0x59B28).then_some(2920)), None);
    }

    #[test]
    fn amd_decoding() {
        assert_eq!(decode_ccd(3000), Some(70.0));
        assert_eq!(decode_ccd(0), None);
        assert_eq!(decode_tctl(560 << 21), 70.0);
        assert_eq!(decode_tctl((952 << 21) | (1 << 19)), 70.0);
    }

    #[test]
    fn intel_decoding() {
        assert_eq!(tjmax(105 << 16), 105.0);
        for odd in [0, 59, 126, 255] {
            assert_eq!(tjmax(odd << 16), 100.0, "{odd}");
        }
        assert_eq!(decode_intel((1 << 31) | (30 << 16), 100.0), Some(70.0));
        assert_eq!(decode_intel(30 << 16, 100.0), None);
    }

    #[test]
    fn implausible_temperature_is_an_error() {
        for bad in [0.0, 4.9, -27.0, 125.1, f32::NAN] {
            assert!(checked(bad).is_err(), "{bad}");
        }
        assert_eq!(checked(5.0), Ok(5.0));
        assert_eq!(checked(125.0), Ok(125.0));
    }

    #[test]
    fn visits_processors_and_restores_affinity() {
        let thread = unsafe { GetCurrentThread() };
        let current = || {
            let any = GroupAffinity { mask: 1, ..Default::default() };
            let mut old = GroupAffinity::default();
            assert_ne!(unsafe { SetThreadGroupAffinity(thread, &any, &mut old) }, 0);
            assert_ne!(unsafe { SetThreadGroupAffinity(thread, &old, std::ptr::null_mut()) }, 0);
            (old.group, old.mask)
        };
        let before = current();
        let mut n = 0;
        on_each_processor(|| n += 1);
        assert!(n > 0);
        assert_eq!(current(), before);
    }
}
