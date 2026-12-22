//! Cổng nào ở mặt sau đang có thứ cắm vào: mạng, màn hình, giắc âm thanh.
//! Chỉ đọc, không cần quyền admin. Thứ gì không nhận ra chắc chắn thì không liệt kê.
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Devices::Properties::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Registry::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Net { pub name: String, pub up: bool, pub mbps: u32, pub path: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Display { pub name: String, pub kind: &'static str, pub gpu: String, pub integrated: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JackKind { LineOut, LineIn, Mic, Headphones, Other }
#[derive(Clone, Debug, PartialEq)]
pub struct Jack { pub name: String, pub kind: JackKind, pub plugged: bool, pub device: String }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ports { pub lan: Vec<Net>, pub wifi: Vec<Net>, pub displays: Vec<Display>, pub jacks: Vec<Jack> }

/// Đọc mọi cổng ngay bây giờ (vài chục ms).
pub fn read() -> Ports {
    let maker = maker(&registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BaseBoardManufacturer"));
    let (lan, wifi) = network();
    Ports { lan, wifi, displays: displays(), jacks: jacks(maker) }
}

struct Shared { asked: Option<Instant>, data: Arc<Ports> }
/// Còn đọc tiếp trong chừng này kể từ lần cuối được hỏi.
const KEEP: Duration = Duration::from_secs(3);

/// Bản đọc gần nhất, không chờ (rỗng nếu chưa đọc xong lần nào). Luồng nền đọc lại mỗi giây
/// khi còn được gọi với `want` trong 3 giây gần đây, ngoài ra ngủ hẳn.
pub fn latest(want: bool) -> Arc<Ports> {
    static SHARED: OnceLock<(Mutex<Shared>, Condvar)> = OnceLock::new();
    static WORKER: OnceLock<()> = OnceLock::new();
    let shared = SHARED.get_or_init(|| (Mutex::new(Shared { asked: None, data: Arc::default() }), Condvar::new()));
    if want {
        WORKER.get_or_init(|| {
            // Không tạo được luồng thì dữ liệu cứ rỗng.
            let _ = std::thread::Builder::new().name("ports".into()).spawn(move || worker(shared));
        });
    }
    let mut s = shared.0.lock().unwrap_or_else(|e| e.into_inner());
    if want {
        s.asked = Some(Instant::now());
        shared.1.notify_one();
    }
    s.data.clone()
}

fn worker(shared: &(Mutex<Shared>, Condvar)) {
    let _com = Com::new();
    let idle = |s: &mut Shared| s.asked.is_none_or(|t| t.elapsed() > KEEP);
    loop {
        drop(shared.1.wait_while(shared.0.lock().unwrap_or_else(|e| e.into_inner()), idle));
        let data = Arc::new(read());
        shared.0.lock().unwrap_or_else(|e| e.into_inner()).data = data;
        std::thread::sleep(Duration::from_secs(1));
    }
}

// ---------- Chung ----------

/// Chữ tới chỗ số 0 đầu tiên.
fn wide_text(w: &[u16]) -> String { String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]) }

fn registry(path: &str, name: &str) -> String {
    let mut b = [0u16; 256];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, crate::system::wide(path).as_ptr(), crate::system::wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n) };
    if r == 0 { wide_text(&b) } else { String::new() }
}

/// Tên do thiết bị tự khai: bỏ ký tự điều khiển, số sê-ri của chính nó (đoạn cuối mã thiết bị)
/// và những từ trông như số sê-ri hay địa chỉ MAC; cắt còn 64 ký tự.
fn tidy(name: &str, id: &str) -> String {
    let serial = id.rsplit('\\').next().filter(|s| s.len() >= 6 && !s.contains('&')).map(str::to_ascii_uppercase);
    let private = |w: &str| {
        let core: String = w.chars().filter(|c| !"()[]{}#:-_.,".contains(*c)).collect();
        core.len() >= 8 && core.chars().all(|c| c.is_ascii_hexdigit()) && core.chars().filter(char::is_ascii_digit).count() >= 4
            || serial.as_ref().is_some_and(|s| w.to_ascii_uppercase().contains(s))
    };
    let name: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    name.split_whitespace().filter(|w| !private(w)).collect::<Vec<_>>().join(" ").chars().take(64).collect()
}

/// Số 4 chữ số hệ 16 đứng sau `tag` trong mã thiết bị.
fn hex(id: &str, tag: &str) -> Option<u16> {
    let at = id.find(tag)? + tag.len();
    u16::from_str_radix(id.get(at..at + 4)?, 16).ok()
}

// ---------- Cây thiết bị ----------

fn locate(id: &str) -> Option<u32> {
    let mut node = 0;
    (unsafe { CM_Locate_DevNodeW(&mut node, crate::system::wide(id).as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS).then_some(node)
}

fn property(node: u32, key: &DEVPROPKEY) -> Vec<u8> {
    let (mut kind, mut size) = (0, 0u32);
    unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, null_mut(), &mut size, 0) };
    if size == 0 || size > 1 << 16 { return vec![] }
    let mut b = vec![0u8; size as usize];
    if unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, b.as_mut_ptr(), &mut size, 0) } != CR_SUCCESS { return vec![] }
    b.truncate(size as usize);
    b
}

/// Chuỗi (chuỗi đầu tiên nếu là danh sách).
fn property_text(node: u32, key: &DEVPROPKEY) -> String {
    wide_text(&property(node, key).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
}

fn description(node: u32) -> String {
    let friendly = property_text(node, &DEVPKEY_Device_FriendlyName);
    if friendly.is_empty() { property_text(node, &DEVPKEY_Device_DeviceDesc) } else { friendly }
}

// ---------- Mạng ----------

/// (có dây, không dây): chỉ card mạng thật gắn qua PCI, nên không có card ảo, VPN, Bluetooth hay USB.
fn network() -> (Vec<Net>, Vec<Net>) {
    let (mut lan, mut wifi) = (vec![], vec![]);
    let mut table: *mut MIB_IF_TABLE2 = null_mut();
    if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() { return (lan, wifi) }
    let rows = unsafe { std::slice::from_raw_parts((&raw const (*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize) };
    for r in rows {
        let flags = r.InterfaceAndOperStatusFlags._bitfield;
        // Bit 0: phần cứng thật; bit 1: lớp lọc chồng lên card.
        if flags & 3 != 1 { continue }
        let Some(wireless) = wireless(r.Type, r.PhysicalMediumType) else { continue };
        let g = r.InterfaceGuid;
        let [a, b, c, d, e, f, h, i] = g.data4;
        let id = registry(&format!(r"SYSTEM\CurrentControlSet\Control\Network\{{4D36E972-E325-11CE-BFC1-08002BE10318}}\{{{:08X}-{:04X}-{:04X}-{a:02X}{b:02X}-{c:02X}{d:02X}{e:02X}{f:02X}{h:02X}{i:02X}}}\Connection", g.data1, g.data2, g.data3), "PnPInstanceId");
        if !id.to_ascii_uppercase().starts_with(r"PCI\") { continue }
        let path = locate(&id).map_or_else(String::new, |n| property_text(n, &DEVPKEY_Device_LocationPaths));
        // Đang hoạt động (1) và dây/sóng đã nối (1).
        let up = r.OperStatus == 1 && r.MediaConnectState == 1;
        let net = Net { name: tidy(&wide_text(&r.Description), &id), up, mbps: mbps(up, r.TransmitLinkSpeed), path };
        if wireless { wifi.push(net) } else { lan.push(net) }
    }
    unsafe { FreeMibTable(table as _) };
    lan.sort_by(|a, b| a.path.cmp(&b.path));
    wifi.sort_by(|a, b| a.path.cmp(&b.path));
    (lan, wifi)
}

/// Some(true) = Wi-Fi, Some(false) = Ethernet, None = loại khác.
fn wireless(kind: u32, medium: i32) -> Option<bool> {
    match (kind, medium) {
        (71, _) | (_, 9) => Some(true),
        (6, 0 | 14) => Some(false),
        _ => None,
    }
}

fn mbps(up: bool, bits: u64) -> u32 {
    if !up || bits == u64::MAX { 0 } else { u32::try_from(bits / 1_000_000).unwrap_or(0) }
}

// ---------- Màn hình ----------

fn displays() -> Vec<Display> {
    let paths = unsafe {
        let mut tries = 0;
        loop {
            let (mut np, mut nm) = (0, 0);
            if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut np, &mut nm) != 0 { return vec![] }
            let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![std::mem::zeroed(); np as usize];
            let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![std::mem::zeroed(); nm as usize];
            let r = QueryDisplayConfig(QDC_ALL_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), null_mut());
            if r == 0 { paths.truncate(np as usize); break paths }
            // 122: cấu hình vừa đổi giữa hai lần gọi.
            tries += 1;
            if r != 122 || tries > 3 { return vec![] }
        }
    };
    let mut seen = vec![];
    let mut found = vec![];
    for t in paths.iter().map(|p| &p.targetInfo).filter(|t| t.targetAvailable != 0) {
        let key = (t.adapterId.HighPart, t.adapterId.LowPart, t.id);
        if seen.contains(&key) { continue }
        seen.push(key);
        let header = |kind, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, adapterId: t.adapterId, id: t.id };
        let mut target: DISPLAYCONFIG_TARGET_DEVICE_NAME = unsafe { std::mem::zeroed() };
        target.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size_of_val(&target));
        if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 { continue }
        let Some(kind) = connector(target.outputTechnology) else { continue };
        let mut adapter: DISPLAYCONFIG_ADAPTER_NAME = unsafe { std::mem::zeroed() };
        adapter.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME, size_of_val(&adapter));
        if unsafe { DisplayConfigGetDeviceInfo(&mut adapter.header) } != 0 { continue }
        let Some(id) = interface_instance(&wide_text(&adapter.adapterDevicePath)) else { continue };
        // Màn hình ảo và màn hình qua USB/mạng không nằm ở cổng của card.
        if !id.starts_with(r"PCI\") { continue }
        let node = locate(&id);
        let path = node.map_or_else(String::new, |n| property_text(n, &DEVPKEY_Device_LocationPaths));
        found.push(Display {
            name: tidy(&wide_text(&target.monitorFriendlyDeviceName), ""),
            kind,
            gpu: node.map_or_else(String::new, |n| tidy(&description(n), &id)),
            integrated: integrated(&id, &path),
        });
    }
    found
}

/// Loại cổng; Some("") = cổng ngoài loại khác; None = màn liền máy hoặc không phải cổng cắm.
fn connector(technology: i32) -> Option<&'static str> {
    match technology {
        0 => Some("VGA"),
        4 => Some("DVI"),
        5 => Some("HDMI"),
        10 => Some("DisplayPort"),
        // LVDS, DP/UDI gắn trong, Miracast, ảo, màn liền máy.
        6 | 11 | 13 | 15 | 16 | 17 | i32::MIN => None,
        _ => Some(""),
    }
}

/// "\\?\PCI#VEN..#3&..#{guid}" -> "PCI\VEN..\3&..", viết hoa.
fn interface_instance(path: &str) -> Option<String> {
    let start = path.find(r"\\?\")? + 4;
    let mut parts = path[start..].split('#');
    let (bus, device, instance) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!(r"{bus}\{device}\{instance}").to_ascii_uppercase())
}

/// Đồ họa trong CPU, nhận theo chỗ nó nằm trên PCI: AMD APU đứng sau cầu nội 00:08.1,
/// Intel nằm ở 00:02.0. Card rời nằm sau cầu khác. Kiểu bố trí khác coi như không phải.
fn integrated(id: &str, path: &str) -> bool {
    let p: Vec<&str> = path.split('#').collect();
    if !p[0].starts_with("PCIROOT(") { return false }
    match hex(id, "VEN_") {
        Some(0x1002) => p.len() == 3 && p[1] == "PCI(0801)",
        Some(0x8086) => p.len() == 2 && p[1] == "PCI(0200)",
        _ => false,
    }
}

// ---------- Hãng bo mạch ----------

/// Mã hãng của bo mạch trên PCI và USB; 0 = hãng lạ.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Maker { pci: u16, usb: u16 }

fn maker(name: &str) -> Maker {
    let name = name.to_ascii_lowercase();
    let (pci, usb) = if name.starts_with("micro-star") { (0x1462, 0x0DB0) }
        else if name.starts_with("asustek") { (0x1043, 0x0B05) }
        else if name.starts_with("gigabyte") { (0x1458, 0x0414) }
        else if name.starts_with("asrock") { (0x1849, 0x26CE) }
        else { (0, 0) };
    Maker { pci, usb }
}

/// Mã thiết bị (viết hoa) và tên của nó có phải chip âm thanh trên bo không.
/// HD Audio: không phải tiếng qua màn hình, và là Realtek hoặc mang mã hãng bo.
/// USB: phải vừa mang mã hãng bo vừa tự xưng Realtek, để loại tai nghe của cùng hãng.
fn onboard_audio(id: &str, names: &[String], maker: Maker) -> bool {
    if id.starts_with(r"HDAUDIO\") || id.starts_with(r"INTELAUDIO\") {
        let subsystem = hex(id, "SUBSYS_");
        return match hex(id, "VEN_") {
            Some(0x1002 | 0x10DE | 0x8086) | None => false,
            Some(v) => v == 0x10EC || maker.pci != 0 && subsystem == Some(maker.pci),
        };
    }
    id.starts_with(r"USB\") && maker.usb != 0 && hex(id, "VID_") == Some(maker.usb)
        && names.iter().any(|n| n.to_ascii_lowercase().contains("realtek"))
}

// ---------- Giắc âm thanh: COM viết tay ----------

/// CoInitializeEx kèm CoUninitialize tương ứng.
struct Com(bool);
impl Com {
    fn new() -> Self { Com(unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } >= 0) }
}
impl Drop for Com {
    fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } }
}

/// Con trỏ COM, tự Release.
struct Obj(*mut c_void);
impl Obj {
    /// Hàm thứ `i` trong bảng ảo. `F` phải đúng chữ ký của hàm đó.
    unsafe fn method<F: Copy>(&self, i: usize) -> F {
        let table = *(self.0 as *const *const *const c_void);
        std::mem::transmute_copy(&*table.add(i))
    }
    /// Gọi hàm trả về một giao diện qua tham số cuối.
    fn take(call: impl FnOnce(*mut *mut c_void) -> i32) -> Option<Obj> {
        let mut p = null_mut();
        (call(&mut p) >= 0 && !p.is_null()).then_some(Obj(p))
    }
}
impl Drop for Obj {
    fn drop(&mut self) {
        unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
    }
}

type Get<T> = unsafe extern "system" fn(*mut c_void, *mut T) -> i32;
type At = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
type Activate = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32;

/// PROPERTYKEY.
#[repr(C)]
struct Key { set: GUID, id: u32 }
/// PROPVARIANT; chỉ đọc chuỗi và số 32 bit.
#[repr(C)]
struct PropVariant { kind: u16, reserved: [u16; 3], value: usize, more: usize }
#[link(name = "ole32")]
extern "system" { fn PropVariantClear(value: *mut PropVariant) -> i32; }

fn guid(v: u128) -> GUID { GUID::from_u128(v) }

/// Chuỗi COM cấp phát; giải phóng sau khi chép.
unsafe fn com_text(p: *mut u16) -> String {
    if p.is_null() { return String::new() }
    let mut n = 0;
    while n < 1024 && *p.add(n) != 0 { n += 1 }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    CoTaskMemFree(p as _);
    s
}

/// (chữ, số) của một thuộc tính đầu cắm.
fn endpoint_property(store: &Obj, set: u128, id: u32) -> (String, Option<u32>) {
    let key = Key { set: guid(set), id };
    let mut v = PropVariant { kind: 0, reserved: [0; 3], value: 0, more: 0 };
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *const Key, *mut PropVariant) -> i32 = store.method(5);
        if get(store.0, &key, &mut v) < 0 { return (String::new(), None) }
        let mut out = (String::new(), None);
        match v.kind {
            // VT_LPWSTR, VT_UI4.
            31 if v.value != 0 => {
                let p = v.value as *const u16;
                let mut n = 0;
                while n < 512 && *p.add(n) != 0 { n += 1 }
                out.0 = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            }
            19 => out.1 = Some(v.value as u32),
            _ => {}
        }
        PropVariantClear(&mut v);
        out
    }
}

fn jack_kind(form: u32, capture: bool) -> Option<JackKind> {
    Some(match form {
        1 => JackKind::LineOut,
        2 if capture => JackKind::LineIn,
        2 => JackKind::LineOut,
        3 => JackKind::Headphones,
        4 => JackKind::Mic,
        5 if capture => JackKind::Mic,
        5 => JackKind::Headphones,
        // Tiếng qua HDMI/DisplayPort không phải giắc của bo.
        9 => return None,
        _ => JackKind::Other,
    })
}

/// Giắc của chip âm thanh trên bo, cả chiều phát lẫn thu.
fn jacks(maker: Maker) -> Vec<Jack> {
    // Hỏi mô tả giắc mất vài ms tới vài chục ms mỗi đầu cắm, mà nó không đổi theo mã đầu cắm.
    static KNOWN: OnceLock<Mutex<HashMap<String, Option<Jack>>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    let _com = Com::new();
    let mut out = vec![];
    let Some(all) = Obj::take(|p| unsafe {
        CoCreateInstance(&guid(0xBCDE0395_E52F_467C_8E3D_C4579291692E), null_mut(), CLSCTX_ALL, &guid(0xA95664D2_9614_4F35_A746_DE8DB63617E6), p)
    }) else { return out };
    for flow in [0i32, 1] {
        // ACTIVE | UNPLUGGED.
        let Some(list) = Obj::take(|p| unsafe {
            all.method::<unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> i32>(3)(all.0, flow, 1 | 8, p)
        }) else { continue };
        let mut count = 0u32;
        if unsafe { list.method::<Get<u32>>(3)(list.0, &mut count) } < 0 { continue }
        for i in 0..count.min(64) {
            let Some(device) = Obj::take(|p| unsafe { list.method::<At>(4)(list.0, i, p) }) else { continue };
            let mut raw: *mut u16 = null_mut();
            if unsafe { device.method::<Get<*mut u16>>(5)(device.0, &mut raw) } < 0 { continue }
            let id = unsafe { com_text(raw) };
            let mut state = 0u32;
            if unsafe { device.method::<Get<u32>>(6)(device.0, &mut state) } < 0 { continue }
            let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
            if known.len() > 128 { known.clear() }
            let found = match known.get(&id) {
                Some(f) => f.clone(),
                None => match jack(&device, flow == 1, maker) {
                    Probe::Jack(f) => { known.insert(id, Some(f.clone())); Some(f) }
                    Probe::Foreign => { known.insert(id, None); None }
                    Probe::Unknown => None,
                },
            };
            // Windows đặt trạng thái UNPLUGGED theo mạch dò của giắc.
            out.extend(found.map(|j| Jack { plugged: state == 1, ..j }));
        }
    }
    out
}

enum Probe {
    /// Giắc trên bo (chưa điền `plugged`).
    Jack(Jack),
    /// Đầu cắm của thiết bị khác.
    Foreign,
    /// Chưa hỏi được, hoặc driver không mô tả giắc.
    Unknown,
}

fn jack(device: &Obj, capture: bool, maker: Maker) -> Probe {
    let activate = |o: &Obj, i: usize, iid: u128| Obj::take(|p| unsafe { o.method::<Activate>(i)(o.0, &guid(iid), CLSCTX_ALL, null(), p) });
    let source = || {
        let topology = activate(device, 3, 0x2A07407E_6497_4A18_9787_32F79BD0D98F)?;
        let connector = Obj::take(|p| unsafe { topology.method::<At>(4)(topology.0, 0, p) })?;
        let mut raw: *mut u16 = null_mut();
        if unsafe { connector.method::<Get<*mut u16>>(10)(connector.0, &mut raw) } < 0 { return None }
        // Bộ lọc nối sau đầu cắm, vd "{2}.\\?\usb#vid_..#..#{guid}\global".
        let id = interface_instance(&unsafe { com_text(raw) })?;
        let node = locate(&id)?;
        let names = [property_text(node, &DEVPKEY_Device_BusReportedDeviceDesc), description(node)];
        Some((connector, onboard_audio(&id, &names, maker)))
    };
    match source() {
        None => Probe::Unknown,
        Some((_, false)) => Probe::Foreign,
        Some((connector, true)) => describe(device, &connector, capture).map_or(Probe::Unknown, Probe::Jack),
    }
}

fn describe(device: &Obj, connector: &Obj, capture: bool) -> Option<Jack> {
    let store = Obj::take(|p| unsafe { device.method::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32>(4)(device.0, 0, p) })?;
    let kind = jack_kind(endpoint_property(&store, 0x1DA5D803_D492_4EDD_8C23_E0C0FFEE7F0E, 0).1?, capture)?;
    let name = endpoint_property(&store, 0xA45C254E_DF1C_4EFD_8020_67D146A850E0, 2).0;
    let adapter = endpoint_property(&store, 0x026E516E_B814_414B_83CD_856D6FEF4822, 2).0;

    let other = Obj::take(|p| unsafe { connector.method::<Get<*mut c_void>>(8)(connector.0, p) })?;
    // QueryInterface sang IPart.
    let part = Obj::take(|p| unsafe {
        other.method::<unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32>(0)(other.0, &guid(0xAE2DE0E4_5BCA_4F2D_AA46_5D13F8FDB3A9), p)
    })?;
    let description = activate_part(&part, 0x4509F757_2D46_4637_8E62_CE7DB944F57B)?;
    let mut n = 0u32;
    if unsafe { description.method::<Get<u32>>(3)(description.0, &mut n) } < 0 || n == 0 { return None }
    (n > 0).then(|| Jack { name: tidy(&name, ""), kind, plugged: false, device: tidy(&adapter, "") })
}

/// IPart::Activate (không có tham số pActivationParams).
fn activate_part(part: &Obj, iid: u128) -> Option<Obj> {
    Obj::take(|p| unsafe {
        part.method::<unsafe extern "system" fn(*mut c_void, u32, *const GUID, *mut *mut c_void) -> i32>(13)(part.0, CLSCTX_ALL, &guid(iid), p)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MSI: Maker = Maker { pci: 0x1462, usb: 0x0DB0 };
    #[test]
    fn onboard_codec_only() {
        let realtek = ["Realtek USB2.0 Audio".to_string()];
        let other = ["USB Audio Device".to_string()];
        assert!(onboard_audio(r"USB\VID_0DB0&PID_36E7&MI_00\X", &realtek, MSI));
        assert!(!onboard_audio(r"USB\VID_0DB0&PID_36E7&MI_00\X", &other, MSI));
        assert!(!onboard_audio(r"USB\VID_0BDA&PID_4BD1&MI_00\X", &realtek, MSI));
        assert!(!onboard_audio(r"USB\VID_0D8C&PID_0014&MI_00\X", &other, MSI));
        assert!(onboard_audio(r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0897&SUBSYS_14627C56\X", &other, MSI));
        assert!(onboard_audio(r"HDAUDIO\FUNC_01&VEN_1106&DEV_0001&SUBSYS_14620000\X", &other, MSI));
        assert!(!onboard_audio(r"HDAUDIO\FUNC_01&VEN_1002&DEV_AA01&SUBSYS_00AA0100\X", &other, MSI));
        assert!(!onboard_audio(r"HDAUDIO\FUNC_01&VEN_1106&DEV_0001&SUBSYS_00000000\X", &other, maker("Lạ")));
        assert_eq!(maker("Micro-Star International Co., Ltd."), MSI);
    }

    #[test]
    fn integrated_by_topology() {
        let amd = r"PCI\VEN_1002&DEV_164E&SUBSYS_7D731462\X";
        assert!(integrated(amd, "PCIROOT(0)#PCI(0801)#PCI(0000)"));
        assert!(!integrated(amd, "PCIROOT(0)#PCI(0101)#PCI(0000)"));
        assert!(!integrated(amd, ""));
        assert!(integrated(r"PCI\VEN_8086&DEV_A780\X", "PCIROOT(0)#PCI(0200)"));
        assert!(!integrated(r"PCI\VEN_10DE&DEV_2684\X", "PCIROOT(0)#PCI(0801)#PCI(0000)"));
    }

    #[test]
    fn names_hide_serials() {
        assert_eq!(tidy("Disk 0123456789AB\u{1}", ""), "Disk");
        assert_eq!(tidy("Phone R58M12ABCDE", r"USB\VID_1&PID_2\R58M12ABCDE"), "Phone");
        assert_eq!(tidy("Wireless 2.4G Dongle", r"USB\VID_1&PID_2\6&ABC&0&1"), "Wireless 2.4G Dongle");
        assert_eq!(tidy(&"a".repeat(200), "").len(), 64);
    }

    #[test]
    fn adapters_and_connectors() {
        assert_eq!(wireless(71, 9), Some(true));
        assert_eq!(wireless(6, 14), Some(false));
        assert_eq!(wireless(6, 10), None);
        assert_eq!(wireless(24, 0), None);
        assert_eq!(mbps(true, 1_201_000_000), 1201);
        assert_eq!((mbps(false, 1_000_000_000), mbps(true, u64::MAX)), (0, 0));
        assert_eq!((connector(5), connector(10), connector(i32::MIN), connector(11), connector(3)), (Some("HDMI"), Some("DisplayPort"), None, None, Some("")));
        assert_eq!(interface_instance(r"{2}.\\?\usb#vid_0db0&pid_36e7&mi_00#7&1&0&0000#{6994ad04}\global").as_deref(), Some(r"USB\VID_0DB0&PID_36E7&MI_00\7&1&0&0000"));
        assert_eq!(interface_instance("abc"), None);
        assert_eq!((jack_kind(2, true), jack_kind(5, false), jack_kind(9, false)), (Some(JackKind::LineIn), Some(JackKind::Headphones), None));
    }
}
