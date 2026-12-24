//! Số liệu hệ thống không cần quyền admin.
use fancore::gpu::Gpu;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;

const NAN: f32 = f32::NAN;
/// Cho phép số đo vượt 100% (CPU chạy trên xung gốc).
const NOCAP100: u32 = 0x8000;

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Tên máy, không đổi trong lúc chạy. `vendor` là "AMD", "INTEL" hoặc rỗng.
#[derive(Clone, Debug, Default)]
pub struct Info { pub board: String, /** Tên máy do hãng đặt, dùng cho laptop. */ pub product: String, pub cpu: String, pub bios: String, pub vendor: &'static str }

/// Số đo tức thời. Số nào không đo được là NaN.
#[derive(Clone, Debug)]
pub struct Live {
    /// `cores`: MHz của từng nhân vật lý.
    pub cpu_mhz: f32, pub cores: Vec<f32>, pub cpu_load: f32, pub ram: f32, pub disk: f32,
    pub gpu_mhz: f32, pub vram_mhz: f32, pub gpu_load: f32, pub gpu_temp: f32, pub gpu_fan: f32,
}

/// Một nhân vật lý: bộ đếm của từng luồng và xung gốc (MHz).
struct Core { threads: Vec<isize>, base: f32 }

pub struct System { query: isize, load: isize, perf: isize, cores: Vec<Core>, base: f32, drive: Vec<u16>, gpu: RefCell<Card> }

/// Card đang đọc. Mở app lúc driver chưa sẵn sàng thì đọc lỗi: lâu lâu mở lại.
struct Card { gpu: Option<Gpu>, failures: u32, retries: u32, opened: Instant }
/// Đọc lỗi liền bấy nhiêu lần, và cách lần mở trước ít nhất `REOPEN_AFTER`, thì mở lại.
const FAILURES: u32 = 3;
const REOPEN_AFTER: Duration = Duration::from_secs(30);
/// Card đọc được nhiệt mà không báo mức quạt (có card vốn không có quạt) chỉ được mở lại bấy nhiêu lần.
const FAN_RETRIES: u32 = 10;

impl Card {
    fn open() -> Self { Self { gpu: Gpu::open().ok(), failures: 0, retries: 0, opened: Instant::now() } }
    fn follow(&mut self, temp: Option<f32>, fan: Option<f32>) {
        let failed = temp.is_none() || fan.is_none() && self.retries < FAN_RETRIES;
        self.failures = if failed { self.failures.saturating_add(1) } else { 0 };
        if self.failures < FAILURES || self.opened.elapsed() < REOPEN_AFTER { return }
        if let Ok(gpu) = Gpu::open() { self.gpu = Some(gpu) }
        (self.failures, self.retries, self.opened) = (0, self.retries.saturating_add(1), Instant::now());
    }
}

fn text(path: &str, name: &str) -> String {
    let mut b = [0u16; 256];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide(path).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n) };
    if r != 0 { return String::new() }
    String::from_utf16_lossy(&b[..(n as usize / 2).min(b.len())]).trim_end_matches('\0').trim().to_string()
}
const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
const CPU: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";

/// Luồng logic: (nhóm, số trong nhóm).
type Thread = (u16, u8);

/// Đọc các bản ghi RelationProcessorCore của GetLogicalProcessorInformationEx (bản 64 bit):
/// mỗi bản ghi là một nhân vật lý. Bản ghi hỏng thì dừng ở đó.
fn parse_cores(buf: &[u8]) -> Vec<Vec<Thread>> {
    let le = |b: &[u8], at: usize, n: usize| b.get(at..at + n).map(|v| v.iter().rev().fold(0u64, |v, &x| v << 8 | x as u64));
    let (mut out, mut pos) = (vec![], 0);
    while let (Some(kind), Some(size)) = (le(&buf[pos..], 0, 4), le(&buf[pos..], 4, 4)) {
        let Some(r) = buf.get(pos..pos.saturating_add(size as usize)).filter(|r| r.len() >= 48) else { break };
        pos += r.len();
        if kind != RelationProcessorCore as u64 { continue }
        // GroupCount ở byte 30, mảng GROUP_AFFINITY (mặt nạ 8 byte, số nhóm 2 byte, dài 16) từ byte 32.
        let groups = le(r, 30, 2).unwrap_or(0) as usize;
        let threads: Vec<Thread> = (0..groups.min((r.len() - 32) / 16)).flat_map(|g| {
            let at = 32 + 16 * g;
            let (mask, group) = (le(r, at, 8).unwrap_or(0), le(r, at + 8, 2).unwrap_or(0) as u16);
            (0..64u8).filter(move |i| mask >> i & 1 == 1).map(move |i| (group, i))
        }).collect();
        if !threads.is_empty() { out.push(threads) }
    }
    out.sort();
    out
}

fn physical_cores() -> Vec<Vec<Thread>> {
    let mut len = 0;
    // SAFETY: con trỏ rỗng và độ dài 0 chỉ để hỏi độ dài.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut len) };
    // u64 để bộ đệm thẳng hàng.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: buf dài ít nhất `len` byte.
    if len == 0 || unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr().cast(), &mut len) } == 0 { return vec![] }
    let bytes: Vec<u8> = buf.iter().flat_map(|w| w.to_ne_bytes()).take(len as usize).collect();
    parse_cores(&bytes)
}

/// Số thứ tự toàn máy của một luồng (khóa CentralProcessor trong registry).
fn flat_index(cores: &[Vec<Thread>], t: Thread) -> usize {
    cores.iter().flatten().filter(|&&o| o < t).count()
}

fn mhz(index: usize) -> Option<f32> {
    let (mut v, mut n) = (0u32, 4u32);
    let path = wide(&format!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\{index}"));
    // SAFETY: v đủ 4 byte như n khai.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path.as_ptr(), wide("~MHz").as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as _, &mut n) };
    (r == 0 && v > 0).then_some(v as f32)
}

fn vendor(id: &str) -> &'static str {
    match id { "AuthenticAMD" => "AMD", "GenuineIntel" => "INTEL", _ => "" }
}

/// Tên CPU ngắn, chữ hoa, bỏ tên hãng, "(R)", đời "12th Gen", xung và phần đuôi quảng cáo.
fn cpu_name(raw: &str) -> String {
    let s = raw.to_uppercase().replace("(R)", " ").replace("(TM)", " ").replace(['®', '™'], " ");
    let s = s.split('@').next().unwrap_or("");
    let mut out: Vec<&str> = vec![];
    for w in s.split_whitespace() {
        match w {
            "WITH" | "W/" => break,
            w if w.ends_with("-CORE") => break,
            "AMD" | "INTEL" | "CPU" | "PROCESSOR" | "GENUINE" => {}
            "GEN" if out.last().is_some_and(|p| p.starts_with(|c: char| c.is_ascii_digit())) => { out.pop(); }
            w => out.push(w),
        }
    }
    out.join(" ")
}

/// Tên main chữ hoa, bỏ mã "(MS-...)" và các chữ giữ chỗ của hãng.
fn board_name(raw: &str) -> String {
    const JUNK: [&str; 8] = ["TO BE FILLED BY O.E.M.", "DEFAULT STRING", "SYSTEM PRODUCT NAME", "BASE BOARD PRODUCT NAME",
        "NOT APPLICABLE", "UNKNOWN", "NONE", "N/A"];
    let s = raw.split(" (MS-").next().unwrap_or("").trim().to_uppercase();
    if JUNK.contains(&s.as_str()) { String::new() } else { s }
}

pub fn info() -> Info {
    Info {
        board: board_name(&text(BIOS, "BaseBoardProduct")),
        product: board_name(&text(BIOS, "SystemProductName")),
        cpu: cpu_name(&text(CPU, "ProcessorNameString")),
        bios: text(BIOS, "BIOSVersion").to_uppercase(),
        vendor: vendor(&text(CPU, "VendorIdentifier")),
    }
}

/// "C:\" của Windows đang chạy.
fn system_drive() -> Vec<u16> {
    let mut b = [0u16; 260];
    // SAFETY: b dài đúng số ký tự đã khai.
    let n = unsafe { GetSystemWindowsDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    if n >= 3 && n < b.len() && b[1] == ':' as u16 { vec![b[0], b[1], b[2], 0] } else { wide("C:\\") }
}

impl System {
    pub fn new() -> Self {
        unsafe {
            let mut query = 0;
            PdhOpenQueryW(null(), 0, &mut query);
            let add = |path: String| { let mut c = 0; if PdhAddEnglishCounterW(query, wide(&path).as_ptr(), 0, &mut c) == 0 { c } else { 0 } };
            let load = add(r"\Processor Information(_Total)\% Processor Time".into());
            let perf = add(r"\Processor Information(_Total)\% Processor Performance".into());
            let base = mhz(0).unwrap_or(NAN);
            let map = physical_cores();
            // Nhân P và nhân E có xung gốc khác nhau nên mỗi nhân giữ xung gốc riêng.
            let cores = map.iter().map(|c| Core {
                threads: c.iter().map(|(g, i)| add(format!(r"\Processor Information({g},{i})\% Processor Performance"))).collect(),
                base: c.first().and_then(|&t| mhz(flat_index(&map, t))).unwrap_or(base),
            }).collect();
            PdhCollectQueryData(query);
            Self { query, load, perf, cores, base, drive: system_drive(), gpu: RefCell::new(Card::open()) }
        }
    }
    pub fn read(&self) -> Live {
        let value = |c: isize| unsafe {
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if c != 0 && PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE | NOCAP100, null_mut(), &mut v) == 0 { v.Anonymous.doubleValue as f32 } else { NAN }
        };
        unsafe { PdhCollectQueryData(self.query) };
        let (mut free, mut total) = (0u64, 0u64);
        unsafe { GetDiskFreeSpaceExW(self.drive.as_ptr(), null_mut(), &mut total, &mut free) };
        let ram = unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 { m.dwMemoryLoad as f32 } else { NAN }
        };
        let mut card = self.gpu.borrow_mut();
        let g = card.gpu.as_ref();
        let a = g.and_then(|g| g.activity().ok());
        let of = |f: fn(&fancore::gpu::Activity) -> f32| a.as_ref().map_or(NAN, f);
        let temp = g.and_then(|g| g.temperature().ok());
        let fan = g.and_then(|g| g.fan_percent().ok());
        card.follow(temp, fan);
        Live {
            cpu_mhz: value(self.perf) * self.base / 100.0,
            // Luồng bận nhất quyết định xung của nhân.
            cores: self.cores.iter().map(|c| c.threads.iter().map(|&t| value(t)).fold(NAN, f32::max) * c.base / 100.0).collect(),
            // Không dùng f32::min: NaN.min(100) ra 100, tức bộ đếm hỏng lại hiện CPU 100%.
            cpu_load: { let v = value(self.load); if v > 100.0 { 100.0 } else { v } }, ram,
            disk: if total > 0 { 100.0 * (1.0 - free as f32 / total as f32) } else { NAN },
            gpu_mhz: of(|a| a.core), vram_mhz: of(|a| a.memory), gpu_load: of(|a| a.load),
            gpu_temp: temp.unwrap_or(NAN), gpu_fan: fan.unwrap_or(NAN),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u32, masks: &[(u64, u16)]) -> Vec<u8> {
        let mut r = vec![0u8; 32 + 16 * masks.len().max(1)];
        let size = r.len() as u32;
        r[..4].copy_from_slice(&kind.to_le_bytes());
        r[4..8].copy_from_slice(&size.to_le_bytes());
        r[30..32].copy_from_slice(&(masks.len() as u16).to_le_bytes());
        for (i, (mask, group)) in masks.iter().enumerate() {
            r[32 + 16 * i..40 + 16 * i].copy_from_slice(&mask.to_le_bytes());
            r[40 + 16 * i..42 + 16 * i].copy_from_slice(&group.to_le_bytes());
        }
        r
    }

    #[test]
    fn cores_hybrid_and_groups() {
        let core = |mask, group| record(RelationProcessorCore as u32, &[(mask, group)]);
        // Lai: một nhân P hai luồng, hai nhân E một luồng; nhóm thứ hai; bản ghi loại khác bị bỏ.
        let buf = [core(0b11, 0), core(0b100, 0), record(7, &[(1, 0)]), core(0b1000, 0), core(0b11, 1)].concat();
        let got = parse_cores(&buf);
        assert_eq!(got, [vec![(0, 0), (0, 1)], vec![(0, 2)], vec![(0, 3)], vec![(1, 0), (1, 1)]]);
        assert_eq!((flat_index(&got, (0, 3)), flat_index(&got, (1, 0))), (3, 4));
    }

    #[test]
    fn cores_garbage() {
        let good = [record(0, &[(3, 0)]), record(0, &[(12, 0)])].concat();
        for n in 0..=good.len() { assert!(parse_cores(&good[..n]).len() <= 2) }
        for i in 0..good.len() {
            for v in [0, 1, 0x30, 0xFF] {
                let mut b = good.clone();
                b[i] = v;
                parse_cores(&b);
            }
        }
        assert!(parse_cores(&[0u8; 64]).is_empty());
    }

    #[test]
    fn cpu_names() {
        for (raw, want) in [
            ("AMD Ryzen 7 7800X3D 8-Core Processor           ", "RYZEN 7 7800X3D"),
            ("AMD Ryzen 5 5600G with Radeon Graphics", "RYZEN 5 5600G"),
            ("AMD Ryzen Threadripper 3970X 32-Core Processor", "RYZEN THREADRIPPER 3970X"),
            ("12th Gen Intel(R) Core(TM) i7-12700K", "CORE I7-12700K"),
            ("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz", "CORE I5-8250U"),
            ("Intel(R) Core(TM) Ultra 7 265K", "CORE ULTRA 7 265K"),
            ("Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz", "XEON E5-2680 V4"),
            ("", ""),
        ] {
            assert_eq!(cpu_name(raw), want, "{raw}");
        }
        assert_eq!((vendor("AuthenticAMD"), vendor("GenuineIntel"), vendor("Khác")), ("AMD", "INTEL", ""));
    }

    #[test]
    fn board_names() {
        assert_eq!(board_name("MPG B650I EDGE WIFI (MS-7D73)"), "MPG B650I EDGE WIFI");
        assert_eq!(board_name("ROG STRIX Z790-E"), "ROG STRIX Z790-E");
        assert_eq!(board_name("To be filled by O.E.M."), "");
        assert_eq!(board_name("Default string"), "");
    }

    /// Chạy tay: in số liệu thật. `cargo test --release print_system -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_system() {
        println!("{:?}", info());
        println!("cores {:?}", physical_cores());
        let s = System::new();
        println!("base {:?}, ổ {}", s.cores.iter().map(|c| c.base).collect::<Vec<_>>(), String::from_utf16_lossy(&s.drive));
        std::thread::sleep(std::time::Duration::from_millis(1000));
        let l = s.read();
        println!("cpu {} MHz, ổ {}%, nhân {:?}", l.cpu_mhz, l.disk, l.cores);
    }
}
