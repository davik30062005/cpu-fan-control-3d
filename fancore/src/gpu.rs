//! Đọc nhiệt độ, quạt và xung của card đồ họa: NVML (NVIDIA), ADL (AMD), còn lại qua D3DKMT của Windows.
//! Đọc số đo không cần quyền admin. Ghi vào card chỉ có một việc: đặt mức quạt rồi trả quạt về driver
//! (không ép xung). Hiện làm được với card AMD có Overdrive dưới 8 (RX 400/500, Vega) qua Overdrive5.
//! Khi nào được ghi và ghi bao nhiêu là việc của `gpufan.rs`.
//! Cấu trúc và chỉ số cảm biến theo LibreHardwareMonitor 0.9.6 (MPL-2.0), ADL SDK và d3dkmthk.h.
use crate::hw::{Dll, Result};
use std::cmp::Reverse;
use std::ffi::{c_void, CStr};
use std::fmt::Write;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::rc::Rc;

/// Xung nhân và bộ nhớ (MHz), mức sử dụng (%). Giá trị không đo được là NaN.
pub struct Activity { pub core: f32, pub memory: f32, pub load: f32 }

/// Số đo của một card qua một nguồn. Nguồn không có thì trả lỗi.
trait Reader {
    fn temperature(&self) -> Result<f32> { Err("card không báo nhiệt độ".into()) }
    fn fan_percent(&self) -> Result<f32> { Err("card không báo mức quạt".into()) }
    fn fan_rpm(&self) -> Result<f32> { Err("card không báo tốc độ quạt".into()) }
    fn activity(&self) -> Result<Activity> { Err("card không báo xung".into()) }
    /// `None`: nguồn này không chỉnh được quạt của card.
    fn control(&self) -> Option<&dyn FanControl> { None }
    /// Thêm cho bảng chẩn đoán.
    fn detail(&self) -> Option<String> { None }
}

/// Chỉnh quạt một card (mọi quạt trên card). Mỗi hãng một bản.
pub trait FanControl {
    /// Mức thấp nhất và cao nhất (%) driver cho phép.
    fn range(&self) -> (f32, f32);
    fn set(&self, percent: f32) -> Result<()>;
    /// Mức quạt đang chạy (%) và driver có đang bị đặt tay không.
    fn state(&self) -> Result<(f32, bool)>;
    /// Trả quạt cho driver tự chỉnh.
    fn release(&self) -> Result<()>;
}

/// Thông tin để chọn card. Vị trí PCI (bus, thiết bị) cho biết hai nguồn có cùng một card không.
#[derive(Clone, Debug, Default)]
struct Info {
    name: String,
    pci: Option<(u32, u32)>,
    /// `None`: nguồn này không biết card rời hay tích hợp.
    discrete: Option<bool>,
    fan: bool,
    vram: u64,
    /// Mã card của Windows (thấp, cao). Chỉ nguồn D3DKMT biết.
    luid: Option<(u32, u32)>,
    /// Thứ tự ưu tiên nguồn: 0 NVML, 1 ADL, 2 D3DKMT.
    source: u8,
}

struct Card { info: Info, reader: Rc<dyn Reader> }

/// Chọn card: rời trước, rồi có quạt, rồi nhiều bộ nhớ hơn; cùng một card thì lấy nguồn ưu tiên hơn.
/// `cards` phải xếp theo thứ tự nguồn.
fn choose(cards: &[Info]) -> Option<usize> {
    (0..cards.len()).max_by_key(|&i| {
        let c = &cards[i];
        let same = || cards.iter().enumerate().filter(move |&(j, o)| j == i || (c.pci.is_some() && o.pci == c.pci)).map(|(_, o)| o);
        let discrete = same().find_map(|o| o.discrete).unwrap_or(false);
        let fan = same().any(|o| o.fan);
        let vram = same().map(|o| o.vram).max().unwrap_or(0);
        (discrete, fan, vram, Reverse(c.source), Reverse(i))
    })
}

/// Tên ngắn: bỏ tên hãng và các ký hiệu thương mại.
fn short_name(raw: &str) -> String {
    let s = raw.replace("(TM)", "").replace("(R)", "").replace("(tm)", "");
    let mut words: Vec<&str> = s.split_whitespace().collect();
    if words.first().is_some_and(|w| ["NVIDIA", "AMD", "ATI", "Intel"].contains(w)) && words.len() > 1 {
        words.remove(0);
    }
    if words.last() == Some(&"Series") {
        words.pop();
    }
    let out: String = words.join(" ").chars().filter(|c| !c.is_control()).take(48).collect();
    if out.is_empty() { "VGA".into() } else { out }
}

/// Số đo nằm trong khoảng hợp lý thì nhận.
fn within(v: f32, low: f32, high: f32) -> Option<f32> {
    (low..=high).contains(&v).then_some(v)
}
fn check(v: f32, low: f32, high: f32, what: &str) -> Result<f32> {
    within(v, low, high).ok_or_else(|| format!("{what} VGA không hợp lệ: {v}"))
}
fn temp(v: f32) -> Result<f32> { check(v, 1.0, 150.0, "nhiệt độ") }
fn percent(v: f32) -> Result<f32> { check(v, 0.0, 100.0, "mức quạt") }
fn rpm(v: f32) -> Result<f32> { check(v, 0.0, 20_000.0, "tốc độ quạt") }
/// Xung (MHz) và mức sử dụng; số vô lý thành NaN, không còn gì thì báo lỗi.
fn activity_of(core: f32, memory: f32, load: f32) -> Result<Activity> {
    let mhz = |v| within(v, 1.0, 50_000.0).unwrap_or(f32::NAN);
    let a = Activity { core: mhz(core), memory: mhz(memory), load: within(load, 0.0, 100.0).unwrap_or(f32::NAN) };
    if a.core.is_nan() && a.memory.is_nan() && a.load.is_nan() { Err("card không báo xung".into()) } else { Ok(a) }
}

/// Chuỗi C kết thúc bằng 0 trong một vùng đệm.
fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or_default()).into_owned()
}

/// Lấy hàm theo tên và ép sang kiểu con trỏ hàm `T`.
///
/// # Safety
/// `T` phải đúng chữ ký của hàm trong DLL.
unsafe fn func<T: Copy>(dll: &Dll, name: &CStr) -> Result<T> {
    let p = dll.get(name)?;
    debug_assert_eq!(size_of::<T>(), size_of::<*mut c_void>());
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
}

// ───────────────────────── NVIDIA (NVML) ─────────────────────────

type Device = *mut c_void;
type NvU32 = unsafe extern "C" fn(Device, *mut u32) -> i32;
type NvIndexed = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;

struct Nvml {
    shutdown: unsafe extern "C" fn() -> i32,
    temp: NvIndexed,
    fan: Option<NvU32>,
    fan_at: Option<NvIndexed>,
    clock: Option<NvIndexed>,
    usage: Option<unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32>,
    count: NvU32Count,
    handle: unsafe extern "C" fn(u32, *mut Device) -> i32,
    name: Option<unsafe extern "C" fn(Device, *mut u8, u32) -> i32>,
    pci: Option<unsafe extern "C" fn(Device, *mut [u32; 32]) -> i32>,
    _dll: Dll,
}
type NvU32Count = unsafe extern "C" fn(*mut u32) -> i32;

impl Nvml {
    /// Chỉ nạp nvml.dll từ System32 hoặc thư mục NVSMI trong Program Files.
    fn dll() -> Result<Dll> {
        Dll::load("nvml.dll", 0x800).or_else(|_| {
            let path = crate::hw::program_files().join("NVIDIA Corporation").join("NVSMI").join("nvml.dll");
            Dll::load(&path.to_string_lossy(), 0x900)
        })
    }
    fn open() -> Result<Self> {
        let dll = Self::dll()?;
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = func(&dll, c"nvmlInit_v2")?;
            let n = Self {
                shutdown: func(&dll, c"nvmlShutdown")?,
                temp: func(&dll, c"nvmlDeviceGetTemperature")?,
                fan: func(&dll, c"nvmlDeviceGetFanSpeed").ok(),
                fan_at: func(&dll, c"nvmlDeviceGetFanSpeed_v2").ok(),
                clock: func(&dll, c"nvmlDeviceGetClockInfo").ok(),
                usage: func(&dll, c"nvmlDeviceGetUtilizationRates").ok(),
                count: func(&dll, c"nvmlDeviceGetCount_v2")?,
                handle: func(&dll, c"nvmlDeviceGetHandleByIndex_v2")?,
                name: func(&dll, c"nvmlDeviceGetName").ok(),
                pci: func(&dll, c"nvmlDeviceGetPciInfo_v3").or_else(|_| func(&dll, c"nvmlDeviceGetPciInfo_v2")).ok(),
                _dll: dll,
            };
            let r = init();
            if r != 0 {
                // Chưa khởi tạo được thì không được gọi nvmlShutdown.
                std::mem::forget(n);
                return Err(format!("driver NVIDIA lỗi {r}"));
            }
            Ok(n)
        }
    }
    fn cards(self: Rc<Self>) -> Vec<Card> {
        let mut n = 0;
        if unsafe { (self.count)(&mut n) } != 0 {
            return vec![];
        }
        (0..n.min(16)).filter_map(|i| {
            let mut dev: Device = null_mut();
            if unsafe { (self.handle)(i, &mut dev) } != 0 || dev.is_null() {
                return None;
            }
            let mut name = [0u8; 96];
            let name = match self.name {
                Some(f) if unsafe { f(dev, name.as_mut_ptr(), name.len() as u32) } == 0 => text(&name),
                _ => String::new(),
            };
            // nvmlPciInfo_t: busIdLegacy[16], domain, bus, device, ... (v2 và v3 giống nhau ở đoạn đầu).
            let mut p = [0u32; 32];
            let pci = self.pci.and_then(|f| (unsafe { f(dev, &mut p) } == 0).then_some((p[5], p[6])));
            let reader = NvCard { lib: self.clone(), dev };
            let info = Info { name, pci, discrete: Some(true), fan: reader.fan_percent().is_ok(), vram: 0, luid: None, source: 0 };
            Some(Card { info, reader: Rc::new(reader) })
        }).collect()
    }
}
impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe { (self.shutdown)() };
    }
}

struct NvCard { lib: Rc<Nvml>, dev: Device }
impl NvCard {
    fn value(&self, r: i32, v: u32, what: &str) -> Result<f32> {
        if r == 0 { Ok(v as f32) } else { Err(format!("đọc {what} VGA lỗi {r}")) }
    }
}
impl Reader for NvCard {
    fn temperature(&self) -> Result<f32> {
        let mut v = 0;
        let r = unsafe { (self.lib.temp)(self.dev, 0, &mut v) };
        temp(self.value(r, v, "nhiệt độ")?)
    }
    fn fan_percent(&self) -> Result<f32> {
        let mut v = 0;
        let r = match (self.lib.fan_at, self.lib.fan) {
            (Some(f), _) => unsafe { f(self.dev, 0, &mut v) },
            (None, Some(f)) => unsafe { f(self.dev, &mut v) },
            _ => return Err("driver NVIDIA không có hàm đọc quạt".into()),
        };
        // NVML được phép báo quá 100% so với mức tối đa mặc định.
        let v = check(self.value(r, v, "quạt")?, 0.0, 200.0, "mức quạt")?;
        Ok(v.min(100.0))
    }
    fn activity(&self) -> Result<Activity> {
        let clock = |kind| {
            let mut v = 0;
            match self.lib.clock {
                Some(f) if unsafe { f(self.dev, kind, &mut v) } == 0 => v as f32,
                _ => f32::NAN,
            }
        };
        let mut u = [0u32; 2];
        let load = match self.lib.usage {
            Some(f) if unsafe { f(self.dev, &mut u) } == 0 => u[0] as f32,
            _ => f32::NAN,
        };
        activity_of(clock(0), clock(2), load)
    }
}

// ───────────────────────── AMD (ADL) ─────────────────────────

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
}
unsafe extern "system" fn alloc(n: i32) -> *mut c_void {
    unsafe { malloc(n.max(0) as usize) }
}

/// ADLFanSpeedInfo.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FanInfo { size: i32, flags: i32, min_percent: i32, max_percent: i32, min_rpm: i32, max_rpm: i32 }
/// ADL_DL_FANCTRL_SUPPORTS_PERCENT_READ | _WRITE.
const FAN_READ_WRITE: i32 = 1 | 2;
/// ADL_DL_FANCTRL_FLAG_USER_DEFINED_SPEED.
const FAN_USER: i32 = 1;

/// Khoảng % chỉnh được, nếu card đủ điều kiện dùng Overdrive5: biết chắc Overdrive dưới 8,
/// đọc và đặt được theo %, khoảng driver báo hợp lý.
fn od5_range(version: Option<i32>, i: &FanInfo) -> Option<(f32, f32)> {
    let sane = 0 <= i.min_percent && i.min_percent < i.max_percent && i.max_percent <= 100;
    (version.is_some_and(|v| v < 8) && i.flags & FAN_READ_WRITE == FAN_READ_WRITE && sane)
        .then_some((i.min_percent as f32, i.max_percent as f32))
}

#[repr(C)]
struct FanValue {
    size: i32,
    kind: i32,
    speed: i32,
    flags: i32,
}
#[repr(C)]
struct Temperature {
    size: i32,
    milli: i32,
}

#[repr(C)]
#[derive(Default)]
struct RawActivity { size: i32, core: i32, memory: i32, vddc: i32, load: i32, rest: [i32; 5] }

/// ADLPMLogDataOutput: mỗi cảm biến là cặp (có hỗ trợ, giá trị), xếp theo số hiệu cảm biến.
#[repr(C)]
struct PmLog { size: i32, sensors: [[i32; 2]; 256] }
const PM_GFX_CLOCK: usize = 1;
const PM_MEM_CLOCK: usize = 2;
const PM_EDGE_TEMP: usize = 8;
const PM_FAN_RPM: usize = 14;
const PM_FAN_PERCENT: usize = 15;
const PM_GFX_LOAD: usize = 19;

impl PmLog {
    fn get(&self, sensor: usize) -> Option<f32> {
        self.sensors.get(sensor).filter(|s| s[0] != 0).map(|s| s[1] as f32)
    }
}

/// ADLAdapterInfo dài 1572 byte: chỉ số ở byte 4, bus 264, thiết bị 268, tên 280, mã PNP 1312.
const ADAPTER_INFO: usize = 1572;
struct Adapter { index: i32, pci: (u32, u32), name: String }

/// Đọc danh sách card AMD từ mảng ADLAdapterInfo. Bản ghi thiếu hoặc không phải AMD bị bỏ.
fn adapters(buf: &[u8]) -> Vec<Adapter> {
    buf.chunks_exact(ADAPTER_INFO).filter_map(|r| {
        let int = |at: usize| r.get(at..at + 4).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes);
        let udid = text(&r[8..264]) + &text(&r[1312..1568]);
        if !udid.to_ascii_uppercase().contains("VEN_1002") {
            return None;
        }
        let (bus, dev) = (u32::try_from(int(264)?).ok()?, u32::try_from(int(268)?).ok()?);
        Some(Adapter { index: int(4).filter(|i| *i >= 0)?, pci: (bus, dev), name: text(&r[280..536]) })
    }).collect()
}

/// Cờ ADL_ASIC_*: 1 = rời, 2 = tích hợp, 32 = APU.
fn asic_discrete(types: i32, valid: i32) -> Option<bool> {
    let t = types & valid;
    if t & (2 | 32) != 0 { Some(false) } else if t & 1 != 0 { Some(true) } else { None }
}

type Ctx = *mut c_void;
type CreateFn = unsafe extern "C" fn(unsafe extern "system" fn(i32) -> *mut c_void, i32, *mut Ctx) -> i32;

struct Adl {
    ctx: Ctx,
    destroy: unsafe extern "C" fn(Ctx) -> i32,
    count: unsafe extern "C" fn(Ctx, *mut i32) -> i32,
    info: unsafe extern "C" fn(Ctx, *mut u8, i32) -> i32,
    family: Option<unsafe extern "C" fn(Ctx, i32, *mut i32, *mut i32) -> i32>,
    caps: Option<unsafe extern "C" fn(Ctx, i32, *mut i32, *mut i32, *mut i32) -> i32>,
    fan: Option<unsafe extern "C" fn(Ctx, i32, i32, *mut FanValue) -> i32>,
    fan_info: Option<unsafe extern "C" fn(Ctx, i32, i32, *mut FanInfo) -> i32>,
    fan_set: Option<unsafe extern "C" fn(Ctx, i32, i32, *mut FanValue) -> i32>,
    fan_default: Option<unsafe extern "C" fn(Ctx, i32, i32) -> i32>,
    temp: Option<unsafe extern "C" fn(Ctx, i32, i32, *mut Temperature) -> i32>,
    activity: Option<unsafe extern "C" fn(Ctx, i32, *mut RawActivity) -> i32>,
    pmlog: Option<unsafe extern "C" fn(Ctx, i32, *mut PmLog) -> i32>,
    _dll: Dll,
}
impl Adl {
    /// atiadlxx.dll trong System32 có thể còn sót từ driver khác (mọi phép đọc đều lỗi),
    /// nên thử bản đi kèm driver đang chạy (`driver_dirs`) trước.
    fn open(driver_dirs: &[PathBuf]) -> Result<Self> {
        let mut last = Err("không nạp được atiadlxx.dll".into());
        let paths = driver_dirs.iter().map(|d| d.join("atiadlxx.dll"));
        for path in paths.chain([crate::hw::system32("atiadlxx.dll")]) {
            let Ok(dll) = Dll::load(&path.to_string_lossy(), 0x900) else { continue };
            let module = dll.handle();
            match Self::start(dll) {
                Ok(adl) => return Ok(adl),
                // Nhả ra, để lần thử sau không nhận nhầm bản này.
                Err(e) => { Dll::free(module); last = Err(e) }
            }
        }
        last
    }
    fn start(dll: Dll) -> Result<Self> {
        unsafe {
            let create: CreateFn = func(&dll, c"ADL2_Main_Control_Create")?;
            let mut a = Self {
                ctx: null_mut(),
                destroy: func(&dll, c"ADL2_Main_Control_Destroy")?,
                count: func(&dll, c"ADL2_Adapter_NumberOfAdapters_Get")?,
                info: func(&dll, c"ADL2_Adapter_AdapterInfo_Get")?,
                family: func(&dll, c"ADL2_Adapter_ASICFamilyType_Get").ok(),
                caps: func(&dll, c"ADL2_Overdrive_Caps").ok(),
                fan: func(&dll, c"ADL2_Overdrive5_FanSpeed_Get").ok(),
                fan_info: func(&dll, c"ADL2_Overdrive5_FanSpeedInfo_Get").ok(),
                fan_set: func(&dll, c"ADL2_Overdrive5_FanSpeed_Set").ok(),
                fan_default: func(&dll, c"ADL2_Overdrive5_FanSpeedToDefault_Set").ok(),
                temp: func(&dll, c"ADL2_Overdrive5_Temperature_Get").ok(),
                activity: func(&dll, c"ADL2_Overdrive5_CurrentActivity_Get").ok(),
                pmlog: func(&dll, c"ADL2_New_QueryPMLogData_Get").ok(),
                _dll: dll,
            };
            let r = create(alloc, 1, &mut a.ctx);
            if r < 0 {
                return Err(format!("driver AMD lỗi {r}"));
            }
            Ok(a)
        }
    }
    /// Mỗi card vật lý một mục; một card có nhiều "adapter" (mỗi cổng xuất hình một cái).
    fn cards(self: Rc<Self>) -> Vec<Card> {
        let mut n = 0;
        if unsafe { (self.count)(self.ctx, &mut n) } < 0 || !(1..=256).contains(&n) {
            return vec![];
        }
        let mut buf = vec![0u8; n as usize * ADAPTER_INFO];
        if unsafe { (self.info)(self.ctx, buf.as_mut_ptr(), buf.len() as i32) } < 0 {
            return vec![];
        }
        let mut out: Vec<Card> = vec![];
        for a in adapters(&buf) {
            if out.iter().any(|c| c.info.pci == Some(a.pci)) {
                continue;
            }
            // Từ Overdrive 8 (RX 5000 trở lên) số đo đúng nằm trong PMLog.
            let (mut supported, mut enabled, mut version) = (0, 0, 0);
            let od = self.caps.and_then(|f| (unsafe { f(self.ctx, a.index, &mut supported, &mut enabled, &mut version) } >= 0).then_some(version));
            let mut info = FanInfo { size: size_of::<FanInfo>() as i32, ..Default::default() };
            let info_ok = self.fan_info.is_some_and(|f| unsafe { f(self.ctx, a.index, 0, &mut info) } >= 0);
            let usable = info_ok && self.fan.is_some() && self.fan_set.is_some() && self.fan_default.is_some();
            let range = usable.then(|| od5_range(od.filter(|v| *v >= 5), &info)).flatten();
            let note = format!("Overdrive {}; FanSpeedInfo {}", od.map_or("?".into(), |v| v.to_string()),
                if info_ok { format!("cờ {}, {}..{}%, {}..{} RPM", info.flags, info.min_percent, info.max_percent, info.min_rpm, info.max_rpm) } else { "không đọc được".into() });
            let card = AdlCard { lib: self.clone(), adapter: a.index, newer: od.is_some_and(|v| v >= 8), range, note };
            let fan = card.fan_percent().is_ok() || card.fan_rpm().is_ok();
            // Không đọc được gì (ví dụ adapter không hoạt động) thì để D3DKMT lo.
            if !fan && card.temperature().is_err() && card.activity().is_err() {
                continue;
            }
            let (mut types, mut valid) = (0, 0);
            let discrete = self.family.and_then(|f| (unsafe { f(self.ctx, a.index, &mut types, &mut valid) } >= 0).then(|| asic_discrete(types, valid))?);
            let info = Info { name: a.name, pci: Some(a.pci), discrete, fan, vram: 0, luid: None, source: 1 };
            out.push(Card { info, reader: Rc::new(card) });
        }
        out
    }
}
impl Drop for Adl {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe { (self.destroy)(self.ctx) };
        }
    }
}

struct AdlCard { lib: Rc<Adl>, adapter: i32, newer: bool, range: Option<(f32, f32)>, note: String }
impl AdlCard {
    fn pmlog(&self) -> Option<Box<PmLog>> {
        let f = self.lib.pmlog?;
        let mut log = Box::new(PmLog { size: size_of::<PmLog>() as i32, sensors: [[0; 2]; 256] });
        (unsafe { f(self.lib.ctx, self.adapter, &mut *log) } >= 0).then_some(log)
    }
    /// Đọc theo Overdrive5 và PMLog; card đời mới thử PMLog trước, card cũ thử Overdrive5 trước.
    fn either<T>(&self, od5: impl Fn() -> Result<T>, pm: impl Fn(&PmLog) -> Result<T>) -> Result<T> {
        let pm = || self.pmlog().ok_or_else(|| "driver AMD không có PMLog".to_string()).and_then(|l| pm(&l));
        if self.newer { pm().or_else(|_| od5()) } else { od5().or_else(|e| pm().map_err(|_| e)) }
    }
    /// `kind`: 1 = phần trăm, 2 = vòng/phút.
    fn od5_value(&self, kind: i32) -> Result<FanValue> {
        let f = self.lib.fan.ok_or("driver AMD không có Overdrive5")?;
        let mut v = FanValue { size: 16, kind, speed: 0, flags: 0 };
        let r = unsafe { f(self.lib.ctx, self.adapter, 0, &mut v) };
        if r < 0 { Err(format!("đọc quạt VGA lỗi {r}")) } else { Ok(v) }
    }
    fn od5_fan(&self, kind: i32) -> Result<f32> {
        Ok(self.od5_value(kind)?.speed as f32)
    }
}
/// Thermal controller 0, như LibreHardwareMonitor.
impl FanControl for AdlCard {
    fn range(&self) -> (f32, f32) {
        self.range.unwrap_or((100.0, 100.0))
    }
    fn set(&self, p: f32) -> Result<()> {
        let f = self.lib.fan_set.filter(|_| self.range.is_some()).ok_or("card này không chỉnh được quạt")?;
        let p = percent(p)?;
        let mut v = FanValue { size: 16, kind: 1, speed: p.round() as i32, flags: FAN_USER };
        let r = unsafe { f(self.lib.ctx, self.adapter, 0, &mut v) };
        if r < 0 { Err(format!("đặt quạt VGA lỗi {r}")) } else { Ok(()) }
    }
    fn state(&self) -> Result<(f32, bool)> {
        let v = self.od5_value(1)?;
        Ok((percent(v.speed as f32)?, v.flags & FAN_USER != 0))
    }
    fn release(&self) -> Result<()> {
        let f = self.lib.fan_default.filter(|_| self.range.is_some()).ok_or("card này không chỉnh được quạt")?;
        let r = unsafe { f(self.lib.ctx, self.adapter, 0) };
        if r < 0 { Err(format!("trả quạt VGA lỗi {r}")) } else { Ok(()) }
    }
}
fn pm_value(log: &PmLog, sensor: usize) -> Result<f32> {
    log.get(sensor).ok_or_else(|| "card không có cảm biến này".into())
}
impl Reader for AdlCard {
    fn control(&self) -> Option<&dyn FanControl> {
        self.range.map(|_| self as &dyn FanControl)
    }
    fn detail(&self) -> Option<String> {
        Some(self.note.clone())
    }
    fn temperature(&self) -> Result<f32> {
        self.either(|| {
            let f = self.lib.temp.ok_or("driver AMD không có Overdrive5")?;
            let mut t = Temperature { size: 8, milli: 0 };
            let r = unsafe { f(self.lib.ctx, self.adapter, 0, &mut t) };
            if r < 0 { Err(format!("đọc nhiệt độ VGA lỗi {r}")) } else { temp(t.milli as f32 / 1000.0) }
        }, |l| temp(pm_value(l, PM_EDGE_TEMP)?))
    }
    fn fan_percent(&self) -> Result<f32> {
        self.either(|| percent(self.od5_fan(1)?), |l| percent(pm_value(l, PM_FAN_PERCENT)?))
    }
    fn fan_rpm(&self) -> Result<f32> {
        self.either(|| rpm(self.od5_fan(2)?), |l| rpm(pm_value(l, PM_FAN_RPM)?))
    }
    fn activity(&self) -> Result<Activity> {
        self.either(|| {
            let f = self.lib.activity.ok_or("driver AMD không có Overdrive5")?;
            let mut a = RawActivity { size: size_of::<RawActivity>() as i32, ..Default::default() };
            let r = unsafe { f(self.lib.ctx, self.adapter, &mut a) };
            if r < 0 { return Err(format!("đọc xung VGA lỗi {r}")) }
            activity_of(a.core as f32 / 100.0, a.memory as f32 / 100.0, a.load as f32)
        }, |l| {
            let v = |s| l.get(s).unwrap_or(f32::NAN);
            activity_of(v(PM_GFX_CLOCK), v(PM_MEM_CLOCK), v(PM_GFX_LOAD))
        })
    }
}

// ───────────────────────── Mọi card (D3DKMT) ─────────────────────────

type Kmt<T> = unsafe extern "system" fn(*mut T) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KmtAdapterInfo { handle: u32, luid: [u32; 2], sources: u32, precise: i32 }
#[repr(C)]
struct EnumAdapters { count: u32, list: *mut KmtAdapterInfo }
#[repr(C)]
struct Query { handle: u32, kind: i32, data: *mut c_void, size: u32 }

const QAI_UMD_NAME: i32 = 1;
const QAI_SEGMENT_SIZE: i32 = 3;
const QAI_ADDRESS: i32 = 6;
const QAI_REGISTRY: i32 = 8;
const QAI_TYPE: i32 = 15;
const QAI_DEVICE_IDS: i32 = 31;
const QAI_NODE_PERF: i32 = 61;
const QAI_PERF: i32 = 62;
const QAI_PERF_CAPS: i32 = 63;

/// D3DKMT_UMDFILENAMEINFO.
#[repr(C)]
struct UmdName {
    /// KMTUMDVERSION: 2 = DirectX 11.
    version: i32,
    path: [u16; 260],
}

/// Thư mục chứa file driver `file`, chỉ nhận khi nằm trong DriverStore dưới `system` (fand chạy quyền admin,
/// không nạp DLL từ nơi khác). Card phần mềm trả về tên không kèm đường dẫn nên bị bỏ.
fn driver_dir(file: &str, system: &str) -> Option<PathBuf> {
    let store = format!(r"{system}\DriverStore\").to_ascii_lowercase();
    if !file.to_ascii_lowercase().starts_with(&store) { return None }
    file.rsplit_once('\\').map(|(dir, _)| PathBuf::from(dir))
}

/// D3DKMT_ADAPTER_PERFDATA.
#[repr(C)]
#[derive(Default)]
struct PerfData {
    adapter: u32,
    /// Hz.
    memory_hz: u64,
    max_memory: [u64; 2],
    bandwidth: [u64; 2],
    fan_rpm: u32,
    power: u32,
    /// Phần mười độ C.
    deci: u32,
    override_state: u8,
}
/// D3DKMT_ADAPTER_PERFDATACAPS.
#[repr(C)]
#[derive(Default)]
struct PerfCaps { adapter: u32, bandwidth: [u64; 2], max_rpm: u32, temp_max: u32, temp_warning: u32 }
/// D3DKMT_NODE_PERFDATA.
#[repr(C)]
#[derive(Default)]
struct NodePerf { node: u32, adapter: u32, hz: u64, max_hz: [u64; 2], voltage: [u32; 3], latency: u64 }

/// Windows báo 0 khi driver không có cảm biến.
fn kmt_temp(deci: u32) -> Result<f32> {
    if deci == 0 { Err("card không báo nhiệt độ".into()) } else { temp(deci as f32 / 10.0) }
}
/// Quạt đứng yên (0 vòng) chỉ có nghĩa khi driver báo card có quạt (`max_rpm` khác 0).
fn kmt_rpm(now: u32, max_rpm: u32) -> Result<f32> {
    if now == 0 && max_rpm == 0 { Err("card không báo tốc độ quạt".into()) } else { rpm(now as f32) }
}

/// Đoán card rời khi không nguồn nào khác cho biết.
/// `flags` là D3DKMT_ADAPTERTYPE: bit 4 = rời, bit 5 = tích hợp (chỉ đặt trên máy có hai GPU kiểu laptop).
fn kmt_discrete(flags: u32, vendor: u32, vram: u64) -> bool {
    if flags & 0x20 != 0 { return false }
    // Card tích hợp chỉ được dành riêng ít bộ nhớ.
    flags & 0x10 != 0 || vendor == 0x10DE || vram >= 3 << 29
}
/// Bỏ card ảo: không vẽ được, phần mềm, màn hình gián tiếp, máy ảo.
fn kmt_real(flags: u32) -> bool {
    flags & 1 != 0 && flags & (0x04 | 0x40 | 0x80) == 0
}

struct KmtLib {
    enumerate: Kmt<EnumAdapters>,
    query: Kmt<Query>,
    close: Kmt<u32>,
    _dll: Dll,
}
impl KmtLib {
    fn open() -> Result<Rc<Self>> {
        let dll = Dll::load("gdi32.dll", 0x800)?;
        unsafe {
            Ok(Rc::new(Self {
                enumerate: func(&dll, c"D3DKMTEnumAdapters2")?,
                query: func(&dll, c"D3DKMTQueryAdapterInfo")?,
                close: func(&dll, c"D3DKMTCloseAdapter")?,
                _dll: dll,
            }))
        }
    }
    /// Mọi adapter Windows thấy. Mỗi handle được đóng khi `KmtCard` bị bỏ, kể cả card bị loại.
    fn handles(self: &Rc<Self>) -> Vec<KmtCard> {
        let mut list = [KmtAdapterInfo::default(); 16];
        let mut e = EnumAdapters { count: list.len() as u32, list: list.as_mut_ptr() };
        if unsafe { (self.enumerate)(&mut e) } < 0 {
            return vec![];
        }
        list.iter().take(e.count as usize).map(|a| KmtCard { lib: self.clone(), handle: a.handle, luid: a.luid, max_rpm: 0 }).collect()
    }
    /// Thư mục của các driver đang chạy, card nhiều bộ nhớ riêng (card rời) trước.
    fn driver_dirs(self: &Rc<Self>) -> Vec<PathBuf> {
        let Some(system) = crate::hw::system_dir() else { return vec![] };
        let mut found: Vec<(u64, PathBuf)> = self.handles().iter().filter_map(|card| {
            let mut umd = UmdName { version: 2, path: [0; 260] };
            if !card.query(QAI_UMD_NAME, &mut umd) { return None }
            let end = umd.path.iter().position(|&c| c == 0).unwrap_or(umd.path.len());
            let dir = driver_dir(&String::from_utf16_lossy(&umd.path[..end]), &system)?;
            let mut mem = [0u64; 3];
            let vram = if card.query(QAI_SEGMENT_SIZE, &mut mem) { mem[0] } else { 0 };
            Some((vram, dir))
        }).collect();
        found.sort_by_key(|f| Reverse(f.0));
        found.into_iter().map(|f| f.1).collect()
    }
    fn cards(self: Rc<Self>) -> Vec<Card> {
        self.handles().into_iter().filter_map(|mut card| {
            let mut flags = 0u32;
            if !card.query(QAI_TYPE, &mut flags) || !kmt_real(flags) {
                return None;
            }
            let mut caps = PerfCaps::default();
            if card.query(QAI_PERF_CAPS, &mut caps) {
                card.max_rpm = caps.max_rpm;
            }
            let mut name = [0u16; 4 * 260];
            let name = if card.query(QAI_REGISTRY, &mut name) {
                String::from_utf16_lossy(name[..260].split(|&c| c == 0).next().unwrap_or_default())
            } else {
                String::new()
            };
            let mut at = [0u32; 3];
            let pci = card.query(QAI_ADDRESS, &mut at).then_some((at[0], at[1]));
            // PhysicalAdapterIndex, rồi VendorID, DeviceID, ...
            let mut ids = [0u32; 7];
            let vendor = if card.query(QAI_DEVICE_IDS, &mut ids) { ids[1] } else { 0 };
            let mut mem = [0u64; 3];
            let vram = if card.query(QAI_SEGMENT_SIZE, &mut mem) { mem[0] } else { 0 };
            let fan = card.fan_rpm().is_ok();
            let info = Info { name, pci, discrete: Some(kmt_discrete(flags, vendor, vram)), fan, vram, luid: Some((card.luid[0], card.luid[1])), source: 2 };
            Some(Card { info, reader: Rc::new(card) })
        }).collect()
    }
}

struct KmtCard { lib: Rc<KmtLib>, handle: u32, luid: [u32; 2], max_rpm: u32 }
impl KmtCard {
    fn query<T>(&self, kind: i32, data: &mut T) -> bool {
        let mut q = Query { handle: self.handle, kind, data: (data as *mut T).cast(), size: size_of::<T>() as u32 };
        unsafe { (self.lib.query)(&mut q) >= 0 }
    }
    fn perf(&self) -> Result<PerfData> {
        let mut p = PerfData::default();
        if self.query(QAI_PERF, &mut p) { Ok(p) } else { Err("Windows không đọc được cảm biến VGA".into()) }
    }
}
impl Reader for KmtCard {
    fn temperature(&self) -> Result<f32> {
        kmt_temp(self.perf()?.deci)
    }
    fn fan_rpm(&self) -> Result<f32> {
        kmt_rpm(self.perf()?.fan_rpm, self.max_rpm)
    }
    fn activity(&self) -> Result<Activity> {
        // Nút 0 là bộ xử lý đồ họa (3D). Không có mức sử dụng.
        let mut node = NodePerf::default();
        let core = if self.query(QAI_NODE_PERF, &mut node) { node.hz as f32 / 1e6 } else { f32::NAN };
        let memory = self.perf().map_or(f32::NAN, |p| p.memory_hz as f32 / 1e6);
        activity_of(core, memory, f32::NAN)
    }
}
impl Drop for KmtCard {
    fn drop(&mut self) {
        unsafe { (self.lib.close)(&mut self.handle) };
    }
}

// ───────────────────────── Card được chọn ─────────────────────────

/// Mọi card mọi nguồn thấy được, xếp theo thứ tự nguồn, và lỗi của nguồn không mở được.
fn scan() -> (Vec<Card>, Vec<String>) {
    let (mut cards, mut errors) = (vec![], vec![]);
    // D3DKMT mở trước để biết thư mục driver cho ADL; card của nó vẫn xếp sau cùng.
    let kmt = KmtLib::open();
    let dirs = kmt.as_ref().map(|k| k.driver_dirs()).unwrap_or_default();
    match Nvml::open() { Ok(n) => cards.extend(Rc::new(n).cards()), Err(e) => errors.push(format!("NVML: {e}")) }
    match Adl::open(&dirs) { Ok(a) => cards.extend(Rc::new(a).cards()), Err(e) => errors.push(format!("ADL: {e}")) }
    match kmt { Ok(k) => cards.extend(k.cards()), Err(e) => errors.push(format!("D3DKMT: {e}")) }
    (cards, errors)
}

pub struct Gpu {
    name: String,
    /// Vị trí PCI của card được chọn.
    id: Option<(u32, u32)>,
    luid: Option<(u32, u32)>,
    main: Rc<dyn Reader>,
    /// Cùng card đó qua D3DKMT, để bù những số đo nguồn chính không có.
    windows: Option<Rc<dyn Reader>>,
}
impl Gpu {
    /// Mở card mạnh nhất: card rời trước (ưu tiên có quạt), card tích hợp chỉ khi không còn gì khác.
    pub fn open() -> Result<Self> {
        let (cards, errors) = scan();
        Self::pick(&cards).ok_or_else(|| format!("không tìm thấy card đồ họa ({})", errors.join("; ")))
    }
    fn pick(cards: &[Card]) -> Option<Self> {
        let infos: Vec<Info> = cards.iter().map(|c| c.info.clone()).collect();
        let best = cards.get(choose(&infos)?)?;
        let windows = cards.iter()
            .find(|c| c.info.source == 2 && best.info.source != 2 && c.info.pci.is_some() && c.info.pci == best.info.pci);
        // Tên của nguồn chính, thiếu thì lấy tên nguồn khác của cùng card.
        let name = if best.info.name.is_empty() { windows.map_or("", |c| &c.info.name) } else { &best.info.name };
        Some(Self { name: short_name(name), id: best.info.pci, luid: best.info.luid.or(windows.and_then(|c| c.info.luid)), main: best.reader.clone(), windows: windows.map(|c| c.reader.clone()) })
    }
    fn read<T>(&self, f: impl Fn(&dyn Reader) -> Result<T>) -> Result<T> {
        f(&*self.main).or_else(|e| self.windows.as_deref().and_then(|w| f(w).ok()).ok_or(e))
    }
    /// Tên ngắn của card.
    pub fn name(&self) -> String {
        self.name.clone()
    }
    /// Vị trí PCI: để biết mở lại có đúng là card cũ không.
    pub fn id(&self) -> Option<(u32, u32)> {
        self.id
    }
    /// Mã card của Windows (thấp, cao), để tìm card trong bộ đếm hiệu năng.
    pub fn luid(&self) -> Option<(u32, u32)> {
        self.luid
    }
    /// Chỉnh quạt chính card đang được đọc nhiệt độ (không bao giờ là card khác).
    pub fn control(&self) -> Option<&dyn FanControl> {
        self.main.control()
    }
    /// Khoảng % driver cho phép. `None`: card này không chỉnh được.
    pub fn fan_range(&self) -> Option<(f32, f32)> {
        self.control().map(|c| c.range())
    }
    /// Đặt mức quạt, làm tròn và giữ trong khoảng cho phép (không bao giờ dưới `GPU_FLOOR`).
    pub fn set_fan(&self, percent: f32) -> Result<()> {
        let c = self.control().ok_or("card này không chỉnh được quạt")?;
        let (floor, top) = crate::gpufan::limits(c.range()).ok_or("khoảng quạt của card không dùng được")?;
        if !percent.is_finite() { return Err("mức quạt không hợp lệ".into()) }
        c.set(percent.round().clamp(floor, top))
    }
    /// Trả quạt cho driver tự chỉnh.
    pub fn release_fan(&self) -> Result<()> {
        self.control().ok_or("card này không chỉnh được quạt")?.release()
    }
    /// °C.
    pub fn temperature(&self) -> Result<f32> {
        self.read(|r| r.temperature())
    }
    pub fn fan_percent(&self) -> Result<f32> {
        self.read(|r| r.fan_percent())
    }
    /// Vòng/phút.
    pub fn fan_rpm(&self) -> Result<f32> {
        let v = self.read(|r| r.fan_rpm())?;
        // Card không có dây đo tốc độ báo 0 vòng dù quạt đang được cấp điện.
        if v == 0.0 && self.fan_percent().is_ok_and(|p| p > 0.0) {
            return Err("card không báo tốc độ quạt".into());
        }
        Ok(v)
    }
    pub fn activity(&self) -> Result<Activity> {
        self.read(|r| r.activity())
    }
}

/// Bảng số đo của mọi nguồn và card được chọn, để chẩn đoán.
pub fn report() -> String {
    let (cards, errors) = scan();
    let show = |v: Result<f32>| v.map_or_else(|e| format!("không ({e})"), |v| format!("{v:.1}"));
    let readings = |out: &mut String, t, p, r, a: Result<Activity>| {
        let a = a.map_or_else(|e| format!("không ({e})"), |a| format!("nhân {:.0} MHz, bộ nhớ {:.0} MHz, tải {:.0}%", a.core, a.memory, a.load));
        let _ = writeln!(out, "  nhiệt độ: {}\n  quạt %: {}\n  quạt RPM: {}\n  {a}", show(t), show(p), show(r));
    };
    let mut out = String::new();
    for e in &errors {
        let _ = writeln!(out, "{e}");
    }
    for c in &cards {
        let i = &c.info;
        let source = ["NVML", "ADL", "D3DKMT"].get(i.source as usize).copied().unwrap_or("?");
        let _ = writeln!(out, "[{source}] {} | PCI {:?} | rời {:?} | quạt {} | VRAM {} MB", i.name, i.pci, i.discrete, i.fan, i.vram >> 20);
        let r = &c.reader;
        readings(&mut out, r.temperature(), r.fan_percent(), r.fan_rpm(), r.activity());
    }
    match Gpu::pick(&cards) {
        Some(g) => {
            let _ = writeln!(out, "Chọn: {}", g.name());
            readings(&mut out, g.temperature(), g.fan_percent(), g.fan_rpm(), g.activity());
            // Chỉ đọc: khoảng chỉnh được và quạt đang ở tay ai.
            if let Some(d) = g.main.detail() {
                let _ = writeln!(out, "  {d}");
            }
            let _ = match g.control() {
                Some(c) => {
                    let (min, max) = c.range();
                    let now = c.state().map_or_else(|e| format!("không đọc được ({e})"), |(p, user)| format!("{p:.0}%, cờ {}", user as u8));
                    writeln!(out, "  chỉnh quạt: được, driver cho {min:.0}..{max:.0}%; hiện {now}")
                }
                None => writeln!(out, "  chỉnh quạt: không được"),
            };
        }
        None => out.push_str("Không chọn được card nào\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(source: u8, bus: u32, discrete: Option<bool>, fan: bool, gb: u64) -> Info {
        Info { pci: Some((bus, 0)), discrete, fan, vram: gb << 30, source, ..Default::default() }
    }

    #[test]
    fn picks_the_strongest_discrete_card() {
        assert_eq!(choose(&[]), None);
        // RX 580 + iGPU: ADL trước D3DKMT cho cùng card rời.
        let pc = [card(1, 1, Some(true), true, 0), card(1, 9, Some(false), false, 0), card(2, 9, Some(false), false, 1), card(2, 1, Some(true), true, 8)];
        assert_eq!(choose(&pc), Some(0));
        // Card rời không quạt vẫn hơn card tích hợp.
        assert_eq!(choose(&[card(1, 9, Some(false), false, 0), card(2, 1, Some(true), false, 8)]), Some(1));
        // Hai card rời: có quạt trước, rồi nhiều bộ nhớ hơn, bất kể nguồn.
        assert_eq!(choose(&[card(0, 1, Some(true), false, 24), card(2, 2, Some(true), true, 4)]), Some(1));
        let two = [card(0, 1, Some(true), true, 0), card(1, 2, Some(true), true, 0), card(2, 1, Some(true), true, 8), card(2, 2, Some(true), true, 16)];
        assert_eq!(choose(&two), Some(1));
        // Nguồn ưu tiên quyết định rời hay tích hợp (APU được dành nhiều bộ nhớ).
        let apu = [card(1, 9, Some(false), false, 0), card(2, 9, Some(true), false, 16), card(2, 1, Some(true), false, 4)];
        assert_eq!(choose(&apu), Some(2));
        // Không rõ vị trí PCI thì không gộp; chỉ có một card tích hợp thì vẫn lấy.
        let unknown = Info { pci: None, ..card(2, 0, Some(false), false, 0) };
        assert_eq!(choose(&[unknown.clone()]), Some(0));
        assert_eq!(choose(&[unknown.clone(), Info { fan: true, ..unknown }]), Some(1));
    }

    #[test]
    fn short_names() {
        assert_eq!(short_name("NVIDIA GeForce RTX 4070 SUPER"), "GeForce RTX 4070 SUPER");
        assert_eq!(short_name("Radeon RX 580 Series"), "Radeon RX 580");
        assert_eq!(short_name("AMD Radeon(TM) Graphics"), "Radeon Graphics");
        assert_eq!(short_name("Intel(R) Arc(TM) A770 Graphics"), "Arc A770 Graphics");
        assert_eq!(short_name(" \0 "), "VGA");
        assert!(short_name(&"x".repeat(500)).len() <= 48);
    }

    #[test]
    fn implausible_values_are_refused() {
        for bad in [f32::NAN, 0.0, -5.0, 200.0] {
            assert!(temp(bad).is_err(), "{bad}");
        }
        assert!(percent(101.0).is_err() && rpm(-1.0).is_err() && rpm(1e9).is_err());
        assert_eq!((temp(45.0), percent(0.0), rpm(0.0)), (Ok(45.0), Ok(0.0), Ok(0.0)));
        let a = activity_of(0.0, 2000.0, f32::NAN).ok().unwrap();
        assert!(a.core.is_nan() && a.memory == 2000.0 && a.load.is_nan());
        assert!(activity_of(f32::NAN, 0.0, 500.0).is_err());
    }

    #[test]
    fn windows_readings_need_a_real_sensor() {
        assert!(kmt_temp(0).is_err() && kmt_temp(u32::MAX).is_err());
        assert_eq!(kmt_temp(455), Ok(45.5));
        assert!(kmt_rpm(0, 0).is_err() && kmt_rpm(u32::MAX, 0).is_err());
        assert_eq!((kmt_rpm(0, 3000), kmt_rpm(900, 0)), (Ok(0.0), Ok(900.0)));
    }

    #[test]
    fn integrated_and_virtual_adapters() {
        assert!(kmt_discrete(0x03, 0x1002, 8 << 30) && kmt_discrete(0x13, 0x8086, 0));
        assert!(kmt_discrete(0x01, 0x10DE, 1 << 30));
        assert!(!kmt_discrete(0x03, 0x1002, 512 << 20) && !kmt_discrete(0x23, 0x8086, 8 << 30));
        assert!(kmt_real(0x03) && kmt_real(0x01));
        for virtual_one in [0x00, 0x02, 0x05, 0x41, 0x81] {
            assert!(!kmt_real(virtual_one), "{virtual_one:#x}");
        }
        assert_eq!(asic_discrete(1, 0xFF), Some(true));
        assert_eq!((asic_discrete(32, 0xFF), asic_discrete(2, 0xFF)), (Some(false), Some(false)));
        assert_eq!((asic_discrete(1, 0), asic_discrete(0, 0xFF)), (None, None));
    }

    #[test]
    fn adapter_list_is_parsed_and_junk_skipped() {
        let record = |index: i32, bus: i32, udid: &str, name: &str| {
            let mut r = vec![0u8; ADAPTER_INFO];
            r[4..8].copy_from_slice(&index.to_le_bytes());
            r[264..268].copy_from_slice(&bus.to_le_bytes());
            r[8..8 + udid.len()].copy_from_slice(udid.as_bytes());
            r[280..280 + name.len()].copy_from_slice(name.as_bytes());
            r
        };
        let mut buf = record(3, 1, "PCI_VEN_1002&DEV_67DF", "Radeon RX 580 Series");
        buf.extend(record(4, 2, "PCI_VEN_10DE&DEV_2484", "khac"));
        buf.extend(record(-1, 1, "PCI_VEN_1002&DEV_67DF", "hong"));
        buf.extend(record(5, -1, "PCI_VEN_1002&DEV_67DF", "hong"));
        // Chuỗi không có byte 0 và bản ghi cụt không được làm hỏng gì.
        buf.extend([0xFF; ADAPTER_INFO]);
        buf.extend([1; 100]);
        let a = adapters(&buf);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].index, a[0].pci, a[0].name.as_str()), (3, (1, 0), "Radeon RX 580 Series"));
    }

    #[test]
    fn pmlog_uses_only_supported_sensors() {
        let mut l = PmLog { size: 0, sensors: [[0; 2]; 256] };
        l.sensors[PM_EDGE_TEMP] = [1, 52];
        l.sensors[PM_FAN_RPM] = [0, 999];
        assert_eq!(l.get(PM_EDGE_TEMP), Some(52.0));
        assert_eq!((l.get(PM_FAN_RPM), l.get(PM_FAN_PERCENT), l.get(9999)), (None, None, None));
    }

    struct Spin(f32, f32);
    impl Reader for Spin {
        fn fan_percent(&self) -> Result<f32> { Ok(self.0) }
        fn fan_rpm(&self) -> Result<f32> { Ok(self.1) }
    }

    #[test]
    fn zero_rpm_with_a_driven_fan_is_not_a_reading() {
        let rpm_of = |p, r| Gpu { name: String::new(), id: None, luid: None, main: Rc::new(Spin(p, r)), windows: None }.fan_rpm();
        assert!(rpm_of(37.0, 0.0).is_err());
        assert_eq!((rpm_of(0.0, 0.0), rpm_of(37.0, 1200.0)), (Ok(0.0), Ok(1200.0)));
    }

    struct Fixed(Option<f32>, Option<f32>);
    impl Reader for Fixed {
        fn temperature(&self) -> Result<f32> { self.0.ok_or("không có".into()) }
        fn fan_rpm(&self) -> Result<f32> { self.1.ok_or("không có".into()) }
    }

    #[test]
    fn windows_fills_only_what_the_vendor_lacks() {
        let fake = |source, bus, name: &str, t, r| Card { info: Info { name: name.into(), ..card(source, bus, Some(true), true, 8) }, reader: Rc::new(Fixed(t, r)) };
        let cards = [fake(0, 1, "", Some(60.0), None), fake(2, 2, "khác", Some(10.0), Some(1.0)), fake(2, 1, "NVIDIA RTX", Some(61.0), Some(1500.0))];
        let g = Gpu::pick(&cards).unwrap();
        assert_eq!((g.name().as_str(), g.temperature(), g.fan_rpm()), ("RTX", Ok(60.0), Ok(1500.0)));
        assert!(g.fan_percent().is_err() && g.activity().is_err());
    }

    #[test]
    fn only_driver_store_folders_are_used() {
        let system = r"C:\Windows\system32";
        let file = r"C:\Windows\System32\DriverStore\FileRepository\u1.inf_amd64_0\B1\aticfx64.dll";
        assert_eq!(driver_dir(file, system), Some(PathBuf::from(r"C:\Windows\System32\DriverStore\FileRepository\u1.inf_amd64_0\B1")));
        for other in ["d3d10warp.dll", "", r"C:\Users\x\aticfx64.dll", r"C:\Windows\System32\aticfx64.dll"] {
            assert_eq!(driver_dir(other, system), None, "{other}");
        }
    }

    #[test]
    fn struct_sizes_match_the_drivers() {
        assert_eq!(size_of::<UmdName>(), 524);
        assert_eq!((size_of::<PerfData>(), size_of::<PerfCaps>(), size_of::<NodePerf>()), (64, 40, 56));
        assert_eq!((size_of::<KmtAdapterInfo>(), size_of::<Query>(), size_of::<PmLog>()), (20, 24, 2052));
        assert_eq!((size_of::<RawActivity>(), size_of::<FanValue>(), size_of::<FanInfo>()), (40, 16, 24));
    }

    #[test]
    fn fan_control_is_offered_only_when_overdrive5_can_do_it() {
        let info = |flags, min_percent, max_percent| FanInfo { flags, min_percent, max_percent, ..Default::default() };
        assert_eq!(od5_range(Some(7), &info(15, 0, 100)), Some((0.0, 100.0)));
        assert_eq!(od5_range(Some(5), &info(3, 20, 100)), Some((20.0, 100.0)));
        for (version, i) in [(None, info(15, 0, 100)), (Some(8), info(15, 0, 100)), (Some(7), info(1, 0, 100)),
            (Some(7), info(2, 0, 100)), (Some(7), info(15, 0, 0)), (Some(7), info(15, -1, 100)), (Some(7), info(15, 0, 255))] {
            assert_eq!(od5_range(version, &i), None);
        }
    }
}
