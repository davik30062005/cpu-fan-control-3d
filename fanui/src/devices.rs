//! Mọi khe RAM và mọi ổ gắn trong máy. Chỉ đọc, không cần quyền admin.
use std::fs::{File, OpenOptions};
use std::mem::{offset_of, size_of};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::ptr::{null, null_mut};
use std::sync::{mpsc::sync_channel, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::{DeviceAndDriverInstallation::*, Properties::*};
use windows_sys::Win32::{Storage::FileSystem::*, System::{Ioctl::*, Power::GetDevicePowerState, SystemInformation::GetSystemFirmwareTable, IO::DeviceIoControl}};

#[derive(Clone, Debug, PartialEq)]
pub struct Ram {
    /// Nhãn khe do BIOS đặt, vd "DIMMA1".
    pub slot: String,
    /// Dung lượng, 1 GB = 2^30 byte; 0 = không rõ.
    pub gb: u32,
    /// "DDR5", "DDR4"...; rỗng = không rõ.
    pub kind: &'static str,
    /// MT/s đang chạy; 0 = không rõ.
    pub speed: u32,
    /// Điện áp đang đặt; 0 = không rõ.
    pub millivolts: u32,
    pub maker: String,
    pub part: String,
}

/// Một khe RAM trong bảng SMBIOS; `ram` là None nếu khe trống.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// Tên khe, tối đa 16 ký tự, không trùng nhau.
    pub label: String,
    pub ram: Option<Ram>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bus { Nvme, Sata, Other }

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub model: String,
    /// Dung lượng ghi trên hộp, 1 GB = 10^9 byte; 0 = không rõ.
    pub gb: u32,
    /// Phần trăm đã dùng 0..100; âm = không đọc được (không có phân vùng mang chữ cái, hoặc ổ đang ngủ).
    pub used: f32,
    pub bus: Bus,
    /// Đường vị trí PCI của bộ điều khiển ("PCIROOT(0)#PCI(0201)#..."); rỗng = không rõ.
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct Devices {
    /// Mọi khe RAM, theo thứ tự trong bảng SMBIOS.
    pub slots: Vec<Slot>,
    /// Tên các khe M.2 mà BIOS khai.
    pub m2: Vec<String>,
    /// Số khe card PCIe mà BIOS khai, 0 là không biết. Có BIOS khai thừa.
    pub pcie: usize,
    /// Máy xách tay, theo kiểu vỏ máy mà BIOS khai.
    pub laptop: bool,
    /// NVMe trước, rồi SATA, rồi loại khác.
    pub disks: Vec<Disk>,
}

pub fn read() -> Devices {
    let table = smbios().unwrap_or_default();
    let (slots, m2, pcie) = parse_smbios(&table);
    let found = scan();
    set_targets(found.iter().map(Found::target).collect());
    let disks = found.into_iter().map(|d| {
        // Ổ đĩa quay đang ngủ thì không hỏi chỗ trống, kẻo đánh thức nó.
        let used = if d.hdd && asleep(&d.file) { -1.0 } else { d.number.map_or(-1.0, used_percent) };
        Disk { model: d.model, gb: disk_bytes(&d.file).map_or(0, marketing_gb), used, bus: d.bus, path: d.location }
    }).collect();
    Devices { slots, m2, pcie, laptop: is_laptop(&table), disks }
}

/// Số little-endian dài `n` byte tại `at`; None nếu vượt ra ngoài mảng.
fn le(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at.checked_add(n)?)?.iter().rev().fold(0, |v, &x| v << 8 | x as u64))
}

/// Cắt khoảng trắng; các chữ giữ chỗ của BIOS coi như rỗng.
fn clean(s: &[u8]) -> String {
    const JUNK: [&str; 8] = ["unknown", "undefined", "not specified", "none", "n/a", "default string", "to be filled by o.e.m.", "no dimm"];
    let s = String::from_utf8_lossy(s);
    let s = s.trim_matches(|c: char| c.is_whitespace() || c.is_control());
    if JUNK.iter().any(|j| s.eq_ignore_ascii_case(j)) { String::new() } else { s.to_string() }
}

// ---------- RAM: bảng SMBIOS ----------

/// Chuỗi thứ `index` (đếm từ 1) trong vùng chuỗi của một cấu trúc.
fn string(strings: &[u8], index: Option<u64>) -> String {
    let nth = index.and_then(|i| (i as usize).checked_sub(1));
    clean(nth.and_then(|i| strings.split(|&c| c == 0).nth(i)).unwrap_or_default())
}

/// Tốc độ 16 bit; 0xFFFF nghĩa là xem trường 32 bit (SMBIOS 3.3+).
fn mts(s: &[u8], short: usize, long: usize) -> u32 {
    match le(s, short, 2) {
        Some(0xFFFF) => le(s, long, 4).map_or(0, |v| v as u32 & 0x7FFF_FFFF),
        v => v.unwrap_or(0) as u32,
    }
}

/// Một cấu trúc loại 17; None nếu khe trống. RAM hàn chết ("row of chips", LPDDR) có dung lượng nên cũng là khe đầy. Trường nằm ngoài cấu trúc (BIOS cũ) coi như không rõ.
fn module(s: &[u8], strings: &[u8]) -> Option<Ram> {
    const KINDS: [(u64, &str); 11] = [(0x12, "DDR"), (0x13, "DDR2"), (0x18, "DDR3"), (0x1A, "DDR4"), (0x1B, "LPDDR"),
        (0x1C, "LPDDR2"), (0x1D, "LPDDR3"), (0x1E, "LPDDR4"), (0x20, "HBM"), (0x22, "DDR5"), (0x23, "LPDDR5")];
    let kb = match le(s, 0x0C, 2)? {
        0 => return None,
        0xFFFF => 0,
        0x7FFF => le(s, 0x1C, 4).map_or(0, |v| (v & 0x7FFF_FFFF) * 1024),
        v if v & 0x8000 != 0 => v & 0x7FFF,
        v => v * 1024,
    };
    let code = le(s, 0x12, 1);
    Some(Ram {
        slot: string(strings, le(s, 0x10, 1)),
        gb: ((kb + (1 << 19)) >> 20) as u32,
        kind: KINDS.iter().find(|k| Some(k.0) == code).map_or("", |k| k.1),
        speed: match mts(s, 0x20, 0x58) { 0 => mts(s, 0x15, 0x54), v => v },
        millivolts: le(s, 0x26, 2).unwrap_or(0) as u32,
        maker: string(strings, le(s, 0x17, 1)),
        part: string(strings, le(s, 0x1A, 1)),
    })
}

/// Một cấu trúc SMBIOS: phần cố định `s` (đã gồm 4 byte đầu) và vùng chuỗi.
struct Entry<'a> { kind: u8, handle: u64, s: &'a [u8], strings: &'a [u8] }

/// Tách bảng cấu trúc (không gồm 8 byte đầu của Windows). Gặp chỗ hỏng hay cụt thì dừng ở đó.
fn entries(table: &[u8]) -> Vec<Entry<'_>> {
    let (mut out, mut pos) = (vec![], 0);
    while let Some(&[kind, len]) = table.get(pos..pos + 2) {
        let len = len as usize;
        let Some(s) = table.get(pos..pos + len).filter(|_| len >= 4) else { break };
        let rest = &table[pos + len..];
        // Vùng chuỗi kết thúc bằng hai byte 0.
        let Some(end) = rest.windows(2).position(|w| w == [0, 0]) else { break };
        if kind == 127 { break }
        out.push(Entry { kind, handle: le(s, 2, 2).unwrap_or(0), s, strings: &rest[..end] });
        pos += len + end + 2;
    }
    out
}

const LABEL: usize = 16;

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect::<String>().trim_end().to_string()
}

fn unique(labels: &[String]) -> bool {
    labels.iter().enumerate().all(|(i, l)| !l.is_empty() && !labels[..i].contains(l))
}

/// Ghép tên kênh/bank vào tên khe, giữ nguyên tên khe và phần đuôi của tên kênh (nơi ghi chữ kênh).
fn with_bank(locator: &str, bank: &str) -> String {
    let words: Vec<&str> = bank.split_whitespace().collect();
    let mut short = vec![];
    let mut i = 0;
    while i < words.len() {
        let w = words[i].to_ascii_uppercase();
        // "P0", "NODE 0": số ổ cắm CPU, máy một CPU thì không phân biệt được gì.
        if w == "P0" { i += 1; continue }
        if w == "NODE" && words.get(i + 1) == Some(&"0") { i += 2; continue }
        short.push(match w.as_str() { "CHANNEL" => "CH", "CONTROLLER" => "MC", _ => words[i] });
        i += 1;
    }
    let bank = short.join(" ");
    let locator = cut(locator, LABEL);
    let room = LABEL.saturating_sub(locator.chars().count() + 1);
    let tail: String = bank.chars().skip(bank.chars().count().saturating_sub(room)).collect();
    format!("{} {locator}", tail.trim()).trim().to_string()
}

/// Tên khe từ (device locator, bank locator): không trùng nhau, tối đa 16 ký tự.
fn labels(names: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = names.iter().map(|n| cut(&n.0, LABEL)).collect();
    if !unique(&out) { out = names.iter().map(|n| with_bank(&n.0, &n.1)).collect() }
    if !unique(&out) {
        out = out.iter().enumerate().map(|(i, l)| {
            let n = (i + 1).to_string();
            if l.is_empty() { format!("KHE {n}") } else { format!("{} #{n}", cut(l, LABEL - n.len() - 2)) }
        }).collect();
    }
    out
}

/// Cổng M.2: mã loại khe 0x14..0x17 (SMBIOS 7.10.1) hoặc tên có "M.2"/"M2".
fn is_m2(code: Option<u64>, name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    matches!(code, Some(0x14..=0x17)) || name.contains("M.2") || name.contains("M2")
}

/// Khe card PCI Express (SMBIOS 7.10.1), trừ khe nhỏ dành cho card Wi-Fi.
fn is_pcie(code: Option<u64>, name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    matches!(code, Some(0xA5..=0xC4)) && !["WLAN", "WIFI", "WI-FI"].iter().any(|w| name.contains(w))
}

/// Đọc bảng SMBIOS: (mọi khe RAM của bộ nhớ hệ thống, tên các khe M.2, số khe card PCIe).
fn parse_smbios(table: &[u8]) -> (Vec<Slot>, Vec<String>, usize) {
    let all = entries(table);
    // Loại 16 có "use" 4..7 là bộ nhớ hình, flash, NVRAM, cache: khe của nó không phải khe RAM.
    let other: Vec<u64> = all.iter().filter(|e| e.kind == 16 && matches!(le(e.s, 0x05, 1), Some(4..=7))).map(|e| e.handle).collect();
    let (mut names, mut rams, mut m2, mut pcie) = (vec![], vec![], vec![], 0);
    for e in &all {
        match e.kind {
            17 if names.len() < 128 && !le(e.s, 0x04, 2).is_some_and(|h| other.contains(&h)) => {
                names.push((string(e.strings, le(e.s, 0x10, 1)), string(e.strings, le(e.s, 0x11, 1))));
                rams.push(module(e.s, e.strings));
            }
            9 if m2.len() < 16 => {
                let name = string(e.strings, le(e.s, 0x04, 1));
                if is_m2(le(e.s, 0x05, 1), &name) {
                    m2.push(if name.is_empty() { format!("M.2 #{}", m2.len() + 1) } else { cut(&name, 32) });
                } else { pcie += is_pcie(le(e.s, 0x05, 1), &name) as usize }
            }
            _ => {}
        }
    }
    let slots = labels(&names).into_iter().zip(rams)
        .map(|(label, ram)| Slot { ram: ram.map(|r| Ram { slot: label.clone(), ..r }), label }).collect();
    (slots, m2, pcie)
}

/// Vỏ máy (SMBIOS 7.4.1) là loại xách tay: Portable, Laptop, Notebook, Hand Held, Sub Notebook, Tablet, Convertible, Detachable.
fn is_laptop(table: &[u8]) -> bool {
    entries(table).iter().find(|e| e.kind == 3).and_then(|e| le(e.s, 0x05, 1)).is_some_and(|k| matches!(k & 0x7F, 8..=11 | 14 | 30..=32))
}

/// Bảng SMBIOS thô do firmware đưa cho Windows.
fn smbios() -> Option<Vec<u8>> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    // SAFETY: cỡ 0 và con trỏ rỗng chỉ để hỏi độ dài.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, null_mut(), 0) };
    let mut buf = vec![0u8; size as usize];
    // SAFETY: buf dài đúng `size` byte.
    let got = unsafe { GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size) };
    if got == 0 || got > size { return None }
    buf.truncate(got as usize);
    // 8 byte đầu là phần mở đầu RawSMBIOSData, 4 byte cuối của nó là độ dài bảng.
    let len = le(&buf, 4, 4)? as usize;
    buf.get(8..).map(|t| t[..len.min(t.len())].to_vec())
}

// ---------- SSD ----------

/// Mở ổ hoặc phân vùng với quyền truy cập 0: chỉ hỏi được thông tin, không đọc hay ghi dữ liệu.
fn open(path: &str) -> Option<File> {
    OpenOptions::new().access_mode(0).open(path).ok()
}

/// Gửi một lệnh hỏi, trả về đúng số byte nhận được.
fn ioctl(f: &File, code: u32, input: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut got) = (vec![0u8; 16384], 0);
    // SAFETY: handle còn mở, hai bộ đệm đúng độ dài đã khai, gọi đồng bộ.
    let ok = unsafe {
        DeviceIoControl(f.as_raw_handle(), code, input.as_ptr().cast(), input.len() as u32,
            out.as_mut_ptr().cast(), out.len() as u32, &mut got, null_mut())
    };
    out.truncate(got as usize);
    (ok != 0).then_some(out)
}

fn query(f: &File, property: i32) -> Option<Vec<u8>> {
    ioctl(f, IOCTL_STORAGE_QUERY_PROPERTY, &[property, PropertyStandardQuery, 0].map(i32::to_ne_bytes).concat())
}

/// Loại bus, có phải ổ tháo được, và tên sản phẩm.
fn identify(d: &[u8]) -> Option<(i32, bool, String)> {
    let bus = le(d, offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType), 4)? as i32;
    let removable = le(d, offset_of!(STORAGE_DEVICE_DESCRIPTOR, RemovableMedia), 1)? != 0;
    let at = le(d, offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset), 4)? as usize;
    let name = Some(at).filter(|&a| a > 0).and_then(|a| d.get(a..)).unwrap_or_default();
    Some((bus, removable, clean(name.split(|&c| c == 0).next().unwrap_or_default())))
}

/// Ổ gắn trong máy thuộc loại nào; None = không đưa vào danh sách (USB, thẻ nhớ, ổ ảo, ổ tháo được, loại lạ).
/// RAID, SAS, SCSI, ATA chỉ tính khi bộ điều khiển nằm trên PCI, vì trình giả lập ổ cũng hay tự xưng như vậy.
fn classify(bus: i32, removable: bool, on_pci: bool) -> Option<Bus> {
    if removable { return None }
    match bus {
        b if b == BusTypeNvme => Some(Bus::Nvme),
        b if b == BusTypeSata => Some(Bus::Sata),
        b if on_pci && [BusTypeRAID, BusTypeSas, BusTypeScsi, BusTypeAta].contains(&b) => Some(Bus::Other),
        _ => None,
    }
}

/// Đường vị trí PCI đầu tiên trong danh sách chuỗi UTF-16 (REG_MULTI_SZ).
fn pci_path(list: &[u16]) -> String {
    list.split(|&c| c == 0).map(String::from_utf16_lossy).find(|s| s.starts_with("PCIROOT(")).unwrap_or_default()
}

/// Đường vị trí PCI của thiết bị cha (bộ điều khiển) của nút `devinst`.
fn parent_location(devinst: u32) -> String {
    let (mut parent, mut kind, mut buf) = (0, 0, [0u16; 1024]);
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: mọi con trỏ trỏ vào biến cục bộ, `size` là đúng số byte của buf.
    let ok = unsafe {
        CM_Get_Parent(&mut parent, devinst, 0) == CR_SUCCESS
            && CM_Get_DevNode_PropertyW(parent, &DEVPKEY_Device_LocationPaths, &mut kind, buf.as_mut_ptr().cast(), &mut size, 0) == CR_SUCCESS
    };
    if !ok || kind != DEVPROP_TYPE_STRING_LIST { return String::new() }
    pci_path(&buf[..(size as usize / 2).min(buf.len())])
}

/// Mọi ổ đĩa đang có mặt: (đường mở thiết bị, nút thiết bị).
fn interfaces() -> Vec<(String, u32)> {
    let mut out = vec![];
    // SAFETY: GUID là hằng, không lọc theo enumerator hay cửa sổ.
    let set = unsafe { SetupDiGetClassDevsW(&GUID_DEVINTERFACE_DISK, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
    if set == -1 { return out }
    for i in 0..64 {
        // SAFETY: cấu trúc toàn số, cbSize điền ngay sau đó.
        let (mut face, mut info): (SP_DEVICE_INTERFACE_DATA, SP_DEVINFO_DATA) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        face.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        // SAFETY: set còn mở, face đã khai cbSize.
        if unsafe { SetupDiEnumDeviceInterfaces(set, null(), &GUID_DEVINTERFACE_DISK, i, &mut face) } == 0 { break }
        // Bộ đệm u32 để thẳng hàng; 4 byte đầu là cbSize, sau đó là đường dẫn UTF-16.
        let mut buf = [0u32; 512];
        buf[0] = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        // SAFETY: cỡ khai đúng bằng cỡ buf.
        let ok = unsafe { SetupDiGetDeviceInterfaceDetailW(set, &face, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, null_mut(), &mut info) };
        if ok == 0 { continue }
        let text: Vec<u16> = buf[1..].iter().flat_map(|w| [*w as u16, (*w >> 16) as u16]).take_while(|&c| c != 0).collect();
        out.push((String::from_utf16_lossy(&text), info.DevInst));
    }
    // SAFETY: set lấy từ SetupDiGetClassDevsW ở trên.
    unsafe { SetupDiDestroyDeviceInfoList(set) };
    out
}

struct Found { file: File, interface: String, number: Option<u32>, bus: Bus, hdd: bool, model: String, location: String }

impl Found {
    fn target(&self) -> Target {
        Target { interface: self.interface.clone(), bus: self.bus, hdd: self.hdd }
    }
}

/// Các ổ gắn trong máy, đã xếp thứ tự. Chỉ hỏi thông tin Windows giữ sẵn, không đọc dữ liệu trên ổ.
fn scan() -> Vec<Found> {
    let mut out: Vec<Found> = interfaces().into_iter().filter_map(|(interface, devinst)| {
        let file = open(&interface)?;
        let (bus, removable, model) = identify(&query(&file, StorageDeviceProperty)?)?;
        let location = parent_location(devinst);
        let bus = classify(bus, removable, !location.is_empty())?;
        // Không hỏi được có phải đĩa quay hay không thì ổ không phải NVMe coi như đĩa quay.
        let penalty = query(&file, StorageDeviceSeekPenaltyProperty).and_then(|d| le(&d, offset_of!(DEVICE_SEEK_PENALTY_DESCRIPTOR, IncursSeekPenalty), 1));
        let hdd = bus != Bus::Nvme && penalty != Some(0);
        let number = ioctl(&file, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[])
            .and_then(|d| le(&d, offset_of!(STORAGE_DEVICE_NUMBER, DeviceNumber), 4)).map(|n| n as u32);
        Some(Found { file, interface, number, bus, hdd, model, location })
    }).collect();
    out.sort_by_key(|d| (d.bus as u8, d.number.unwrap_or(u32::MAX)));
    out
}

/// Ổ đang ở chế độ nghỉ (đĩa đã dừng). Không hỏi được thì coi như đang thức.
fn asleep(f: &File) -> bool {
    let mut on = 0;
    // SAFETY: handle còn mở, on là biến hợp lệ.
    let ok = unsafe { GetDevicePowerState(f.as_raw_handle(), &mut on) };
    ok != 0 && on == 0
}

/// Số byte của ổ. Hình học ổ hỏi được với quyền 0; nếu bị từ chối thì lấy chỗ kết thúc của phân vùng cuối
/// (không bao giờ lớn hơn ổ thật). READ_CAPACITY và GET_LENGTH_INFO đòi quyền đọc nên không dùng.
fn disk_bytes(f: &File) -> Option<u64> {
    let geometry = || le(&ioctl(f, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[])?, offset_of!(DISK_GEOMETRY_EX, DiskSize), 8);
    let partitions = || {
        let l = ioctl(f, IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[])?;
        let count = le(&l, offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionCount), 4)?.min(128) as usize;
        (0..count).filter_map(|i| {
            let p = offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionEntry) + i * size_of::<PARTITION_INFORMATION_EX>();
            let start = le(&l, p + offset_of!(PARTITION_INFORMATION_EX, StartingOffset), 8)?;
            Some(start.saturating_add(le(&l, p + offset_of!(PARTITION_INFORMATION_EX, PartitionLength), 8)?))
        }).max()
    };
    geometry().filter(|&n| n > 0).or_else(partitions)
}

/// Dung lượng kiểu ghi trên hộp: lệch dưới 0.5% so với một cỡ quen thuộc thì lấy cỡ đó.
fn marketing_gb(bytes: u64) -> u32 {
    const SIZES: [u32; 23] = [32, 64, 120, 128, 240, 250, 256, 480, 500, 512, 960, 1000, 1024, 1920, 2000, 2048,
        3840, 4000, 4096, 7680, 8000, 8192, 16000];
    let gb = bytes as f64 / 1e9;
    SIZES.into_iter().find(|&s| (gb / s as f64 - 1.0).abs() < 0.005).unwrap_or(gb.round() as u32)
}

/// Phần trăm đã dùng, gộp mọi phân vùng có chữ cái nằm trên ổ số `disk`; -1 nếu không có.
fn used_percent(disk: u32) -> f32 {
    let (mut total, mut free) = (0u64, 0u64);
    // SAFETY: không có tham số.
    let letters = unsafe { GetLogicalDrives() };
    for i in (0..26u8).filter(|i| letters >> i & 1 == 1) {
        let c = (b'A' + i) as char;
        let root = [c as u16, b':' as u16, b'\\' as u16, 0];
        // Chỉ hỏi ổ cố định (loại 3), để không đụng ổ mạng hay khe đọc thẻ trống.
        // SAFETY: root là chuỗi UTF-16 kết thúc bằng 0.
        if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 { continue }
        let Some(e) = open(&format!(r"\\.\{c}:")).and_then(|f| ioctl(&f, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[])) else { continue };
        let on_disk = (0..le(&e, 0, 4).unwrap_or(0).min(64) as usize).any(|k| {
            let at = offset_of!(VOLUME_DISK_EXTENTS, Extents) + k * size_of::<DISK_EXTENT>();
            le(&e, at + offset_of!(DISK_EXTENT, DiskNumber), 4) == Some(disk as u64)
        });
        let (mut t, mut f) = (0, 0);
        // SAFETY: root như trên, t và f là biến u64 hợp lệ.
        if on_disk && unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut t, &mut f) } != 0 {
            total += t;
            free += f;
        }
    }
    if total == 0 { -1.0 } else { (total.saturating_sub(free) as f64 / total as f64 * 100.0) as f32 }
}

// ---------- Nhiệt độ và tuổi thọ ổ ----------

/// Nhiệt độ và tuổi thọ còn lại của một ổ; NaN = không rõ.
#[derive(Clone, Copy, Debug)]
pub struct SsdHealth {
    /// Độ C.
    pub temp: f32,
    /// Phần trăm tuổi thọ còn lại 0..100.
    pub life: f32,
}

impl Default for SsdHealth {
    fn default() -> Self { UNKNOWN }
}

const UNKNOWN: SsdHealth = SsdHealth { temp: f32::NAN, life: f32::NAN };
/// Thời gian chờ trước khi mở lại ổ không trả lời, và giữa hai lần hỏi đĩa quay.
const SLOW: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq)]
struct Target { interface: String, bus: Bus, hdd: bool }

/// Danh sách ổ cần hỏi và số lần nó đã đổi (0 = chưa dò lần nào).
static TARGETS: Mutex<(u32, Vec<Target>)> = Mutex::new((0, Vec::new()));
/// Số đo gần nhất, kèm số hiệu danh sách mà nó thuộc về.
static LAST: Mutex<(u32, Vec<SsdHealth>)> = Mutex::new((0, Vec::new()));

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_targets(list: Vec<Target>) {
    let mut t = lock(&TARGETS);
    if t.0 == 0 || t.1 != list { *t = (t.0.wrapping_add(1).max(1), list) }
}

struct Drive { target: Target, file: Option<File>, opened: Option<Instant>, asked: Option<Instant>, last: SsdHealth }

impl Drive {
    fn poll(&mut self) -> SsdHealth {
        if self.file.is_none() {
            if self.opened.is_some_and(|at| at.elapsed() < SLOW) { return UNKNOWN }
            self.opened = Some(Instant::now());
            self.file = open(&self.target.interface);
        }
        let Some(f) = &self.file else { return UNKNOWN };
        if self.target.hdd {
            if asleep(f) { return UNKNOWN }
            // Hỏi thưa để đĩa quay còn được nghỉ.
            if self.asked.is_some_and(|at| at.elapsed() < SLOW) { return self.last }
            self.asked = Some(Instant::now());
        }
        let h = health_of(f, self.target.bus);
        // Ổ không trả lời (đã rút, hoặc không có cảm biến): đóng lại, 30 s sau thử lại.
        if h.is_none() { (self.file, self.opened) = (None, Some(Instant::now())) }
        self.last = h.unwrap_or(UNKNOWN);
        self.last
    }
}

/// Nhiệt độ và tuổi thọ từng ổ, cùng thứ tự với `disks` của lần `read()` gần nhất. Gọi mỗi giây; không cần quyền admin.
/// Lệnh hỏi ổ mất vài ms, có lúc hàng trăm ms, nên chạy ở luồng nền: hàm trả ngay số đo của lần hỏi trước
/// (NaN khi chưa có) và nhờ luồng nền hỏi tiếp.
pub fn health() -> Vec<SsdHealth> {
    static WAKE: OnceLock<std::sync::mpsc::SyncSender<()>> = OnceLock::new();
    let wake = WAKE.get_or_init(|| {
        let (tx, rx) = sync_channel(1);
        // Không tạo được luồng thì rx bị bỏ, số đo giữ nguyên là không rõ.
        let _ = std::thread::Builder::new().spawn(move || {
            let (mut seen, mut drives) = (0, Vec::<Drive>::new());
            for () in rx {
                if lock(&TARGETS).0 == 0 { set_targets(scan().iter().map(Found::target).collect()) }
                let (now, list) = lock(&TARGETS).clone();
                if now != seen {
                    seen = now;
                    drives = list.into_iter().map(|target| Drive { target, file: None, opened: None, asked: None, last: UNKNOWN }).collect();
                }
                let out = drives.iter_mut().map(Drive::poll).collect();
                *lock(&LAST) = (seen, out);
            }
        });
        tx
    });
    // Đầy nghĩa là đã có một yêu cầu đang chờ.
    let _ = wake.try_send(());
    let (now, n) = { let t = lock(&TARGETS); (t.0, t.1.len()) };
    let last = lock(&LAST);
    if last.0 == now { last.1.clone() } else { vec![UNKNOWN; n] }
}

/// NVMe: đọc nhật ký (log page 2) trước; nếu không có nhiệt độ thì hỏi cảm biến của ổ. None = ổ không trả lời gì.
fn health_of(f: &File, bus: Bus) -> Option<SsdHealth> {
    let log = if bus == Bus::Sata { None } else { nvme_log(f) };
    let mut h = log.as_deref().map_or(UNKNOWN, nvme_health);
    let mut answered = log.is_some();
    if h.temp.is_nan() {
        if let Some(d) = query(f, StorageDeviceTemperatureProperty) {
            h.temp = temp_property(&d);
            answered = true;
        }
    }
    answered.then_some(h)
}

/// Log page 2 (SMART / health) của NVMe: 512 byte, hỏi bằng STORAGE_PROPERTY_QUERY + STORAGE_PROTOCOL_SPECIFIC_DATA.
fn nvme_log(f: &File) -> Option<Vec<u8>> {
    const LOG_LEN: u32 = 512;
    let spec = size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() as u32;
    // Dữ liệu yêu cầu nằm ngay sau phần đầu STORAGE_PROPERTY_QUERY (offset 8).
    let words = [StorageDeviceProtocolSpecificProperty as u32, PropertyStandardQuery as u32,
        ProtocolTypeNvme as u32, NVMeDataTypeLogPage as u32, 2, 0, spec, LOG_LEN, 0, 0, 0, 0];
    let q: Vec<u8> = words.iter().flat_map(|w| w.to_ne_bytes()).collect();
    let d = ioctl(f, IOCTL_STORAGE_QUERY_PROPERTY, &q)?;
    // Dữ liệu trả về tính từ đầu STORAGE_PROTOCOL_SPECIFIC_DATA trong bộ mô tả.
    let base = offset_of!(STORAGE_PROTOCOL_DATA_DESCRIPTOR, ProtocolSpecificData);
    let off = le(&d, base + offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolDataOffset), 4)? as usize;
    let n = le(&d, base + offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolDataLength), 4)? as usize;
    // Như mẫu của Microsoft: dữ liệu phải nằm sau phần đầu và đủ cả trang, kẻo đọc nhầm phần đầu thành số đo.
    if off < spec as usize || n < LOG_LEN as usize { return None }
    let at = base.checked_add(off)?;
    Some(d.get(at..at.checked_add(n)?)?.to_vec())
}

/// Nhật ký NVMe: nhiệt độ tổng hợp là Kelvin ở byte 1-2, phần trăm đã dùng ở byte 5. Thiếu byte thì coi như không rõ.
fn nvme_health(log: &[u8]) -> SsdHealth {
    let kelvin = le(log, 1, 2).unwrap_or(0);
    SsdHealth {
        temp: if kelvin == 0 { f32::NAN } else { kelvin as f32 - 273.0 },
        life: le(log, 5, 1).map_or(f32::NAN, |used| 100.0 - used.min(100) as f32),
    }
}

/// Cảm biến đầu tiên có số đo trong STORAGE_TEMPERATURE_DATA_DESCRIPTOR; NaN nếu không có.
fn temp_property(d: &[u8]) -> f32 {
    let n = le(d, offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, InfoCount), 2).unwrap_or(0) as usize;
    let (base, step) = (offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo), size_of::<STORAGE_TEMPERATURE_INFO>());
    (0..n.min(8)).find_map(|i| {
        let raw = le(d, base + i * step + offset_of!(STORAGE_TEMPERATURE_INFO, Temperature), 2)? as u16;
        // 0 và số ngoài tầm là firmware điền bừa.
        let t = raw as i16;
        (raw as u32 != STORAGE_TEMPERATURE_VALUE_NOT_REPORTED && (1..=125).contains(&t)).then_some(t as f32)
    }).unwrap_or(f32::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Một cấu trúc SMBIOS: `fields` là (vị trí, giá trị, số byte), chỉ ghi phần nằm trong `len`.
    fn entry(kind: u8, len: usize, fields: &[(usize, u64, usize)], strings: &[&str]) -> Vec<u8> {
        let mut s = vec![0u8; len];
        (s[0], s[1]) = (kind, len as u8);
        for &(at, v, n) in fields {
            if at + n <= len { s[at..at + n].copy_from_slice(&v.to_le_bytes()[..n]) }
        }
        for t in strings {
            s.extend(t.as_bytes());
            s.push(0);
        }
        s.extend(std::iter::repeat_n(0, if strings.is_empty() { 2 } else { 1 }));
        s
    }

    /// Thanh DDR5 như trong máy; `extra` ghi đè các trường.
    fn dimm(slot: &str, size: u64, len: usize, extra: &[(usize, u64, usize)]) -> Vec<u8> {
        let mut f = vec![(0x0C, size, 2), (0x10, 1, 1), (0x11, 2, 1), (0x12, 0x22, 1), (0x15, 6000, 2), (0x17, 3, 1),
            (0x1A, 4, 1), (0x20, 6000, 2), (0x26, 1100, 2)];
        f.extend(extra);
        entry(17, len, &f, &[slot, "P0 BANK", "Unknown", "  TAC5U5200J40082C   "])
    }

    fn table(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut t = entry(0, 0x18, &[], &["BIOS", "1.0"]);
        t.extend(parts.concat());
        t.extend(entry(127, 4, &[], &[]));
        t
    }

    #[test]
    fn chassis() {
        let case = |k: u64| is_laptop(&table(&[entry(3, 0x16, &[(5, k, 1)], &[])]));
        assert!(case(10) && case(0x89) && case(31));
        assert!(!case(3) && !case(0x83) && !case(13) && !case(35));
        assert!(!is_laptop(&table(&[])) && !is_laptop(&[]) && !is_laptop(&table(&[entry(3, 5, &[], &[])])));
    }

    fn pair() -> Vec<u8> {
        table(&[dimm("DIMMA1", 8192, 0x5C, &[]), dimm("DIMMB1", 8192, 0x5C, &[])])
    }

    fn view(t: &[u8]) -> Vec<(String, bool)> {
        parse_smbios(t).0.into_iter().map(|s| (s.label, s.ram.is_some())).collect()
    }

    fn want(v: &[(&str, bool)]) -> Vec<(String, bool)> {
        v.iter().map(|v| (v.0.to_string(), v.1)).collect()
    }

    /// Khe với device locator và bank locator riêng.
    fn banked(locator: &str, bank: &str, size: u64) -> Vec<u8> {
        entry(17, 0x5C, &[(0x0C, size, 2), (0x10, 1, 1), (0x11, 2, 1)], &[locator, bank])
    }

    #[test]
    fn normal_pair() {
        let (slots, m2, _) = parse_smbios(&pair());
        let ram = Ram { slot: "DIMMA1".into(), gb: 8, kind: "DDR5", speed: 6000, millivolts: 1100, maker: String::new(), part: "TAC5U5200J40082C".into() };
        assert_eq!(slots[0], Slot { label: "DIMMA1".into(), ram: Some(ram.clone()) });
        assert_eq!(slots[1], Slot { label: "DIMMB1".into(), ram: Some(Ram { slot: "DIMMB1".into(), ..ram }) });
        assert_eq!((slots.len(), m2.len()), (2, 0));
    }

    #[test]
    fn all_slots_in_table_order() {
        let full = |s: &str| dimm(s, 8192, 0x5C, &[]);
        let empty = |s: &str| dimm(s, 0, 0x5C, &[]);
        assert_eq!(view(&table(&[empty("DIMMA1"), full("DIMMA2"), empty("DIMMB1"), full("DIMMB2")])),
            want(&[("DIMMA1", false), ("DIMMA2", true), ("DIMMB1", false), ("DIMMB2", true)]));
        let many: Vec<_> = (0..12).map(|i| full(&format!("DIMM_{i}"))).collect();
        assert_eq!(view(&table(&many)).len(), 12);
        assert!(view(&table(&[])).is_empty());
        // RAM hàn chết: form factor "row of chips" (0x0B), LPDDR5, vẫn là khe đầy.
        let soldered = dimm("Onboard", 8192, 0x5C, &[(0x0E, 0x0B, 1), (0x12, 0x23, 1)]);
        let (slots, _, _) = parse_smbios(&table(&[soldered]));
        assert_eq!(slots[0].ram.as_ref().map(|r| (r.gb, r.kind)), Some((8, "LPDDR5")));
    }

    #[test]
    fn labels_stay_unique_and_short() {
        let t = table(&[banked("DIMM 0", "P0 CHANNEL A", 0), banked("DIMM 1", "P0 CHANNEL A", 8192),
            banked("DIMM 0", "P0 CHANNEL B", 0), banked("DIMM 1", "P0 CHANNEL B", 8192)]);
        assert_eq!(view(&t), want(&[("CH A DIMM 0", false), ("CH A DIMM 1", true), ("CH B DIMM 0", false), ("CH B DIMM 1", true)]));
        let (slots, _, _) = parse_smbios(&t);
        assert_eq!(slots[1].ram.as_ref().unwrap().slot, "CH A DIMM 1");
        let l = |v: &[(&str, &str)]| labels(&v.iter().map(|v| (v.0.to_string(), v.1.to_string())).collect::<Vec<_>>());
        assert_eq!(l(&[("Controller0-ChannelA-DIMM0", "BANK 0")]), ["Controller0-Chan"]);
        assert_eq!(l(&[("DIMM 0", "BANK 0"), ("DIMM 0", "BANK 1")]), ["BANK 0 DIMM 0", "BANK 1 DIMM 0"]);
        for names in [vec![("DIMM 0", ""), ("DIMM 0", "")], vec![("", ""), ("", "")],
            vec![("Controller0-ChannelA-DIMM0", "BANK 0"), ("Controller0-ChannelA-DIMM1", "BANK 1")],
            vec![("Bộ nhớ số một rất dài", "Kênh A"), ("Bộ nhớ số một rất dài", "Kênh B")]] {
            let got = l(&names);
            assert!(unique(&got) && got.iter().all(|s| s.chars().count() <= LABEL), "{got:?}");
        }
    }

    #[test]
    fn non_system_arrays_are_skipped() {
        let array = |handle: u64, used: u64| entry(16, 0x17, &[(2, handle, 2), (5, used, 1)], &[]);
        let at = |slot: &str, handle: u64| dimm(slot, 8192, 0x5C, &[(0x04, handle, 2)]);
        let t = table(&[array(0x40, 3), array(0x41, 5), array(0x42, 2), at("A", 0x40), at("FLASH", 0x41), at("B", 0x42), at("C", 0x99)]);
        assert_eq!(view(&t), want(&[("A", true), ("B", true), ("C", true)]));
    }

    #[test]
    fn m2_sockets() {
        let slot = |name: &str, kind: u64| entry(9, 0x11, &[(4, 1, 1), (5, kind, 1)], &[name]);
        let t = table(&[slot("PCI_E1", 0xB6), slot("M2_1", 0xB6), slot("J3 M.2 SSD", 1), slot("Socket", 0x17), slot("Unknown", 0x16), slot("PCI_E2", 0x0B)]);
        assert_eq!(parse_smbios(&t).1, ["M2_1", "J3 M.2 SSD", "Socket", "M.2 #4"]);
    }

    #[test]
    fn sizes_and_speeds() {
        let one = |size, len, extra: &[(usize, u64, usize)]| parse_smbios(&table(&[dimm("DIMMA1", size, len, extra)])).0[0].ram.clone().unwrap();
        assert_eq!(one(0x7FFF, 0x5C, &[(0x1C, 32768, 4)]).gb, 32);
        assert_eq!(one(0x7FFF, 0x1C, &[]).gb, 0);
        assert_eq!(one(0xFFFF, 0x5C, &[]).gb, 0);
        assert_eq!(one(0x8000 | 0x4000, 0x5C, &[]).gb, 0); // 16384 KB
        assert_eq!(one(16384, 0x5C, &[]).gb, 16);
        assert_eq!(one(8192, 0x5C, &[(0x20, 0, 2), (0x15, 5200, 2)]).speed, 5200);
        assert_eq!(one(8192, 0x5C, &[(0x20, 0xFFFF, 2), (0x58, 70000, 4)]).speed, 70000);
        assert_eq!(one(8192, 0x5C, &[(0x20, 0, 2), (0x15, 0xFFFF, 2), (0x54, 66000, 4)]).speed, 66000);
        // BIOS đời cũ: cấu trúc ngắn hơn các trường cần đọc.
        let old = one(8192, 0x15, &[]);
        assert_eq!((old.gb, old.kind, old.speed, old.millivolts, old.part.as_str()), (8, "DDR5", 0, 0, ""));
    }

    #[test]
    fn truncated_at_every_length() {
        let t = pair();
        let full = parse_smbios(&t);
        for n in 0..=t.len() {
            let (got, _, _) = parse_smbios(&t[..n]);
            assert!(got.len() <= full.0.len() && got.iter().zip(&full.0).all(|(g, w)| g.ram == w.ram), "cắt ở {n}");
        }
    }

    #[test]
    fn garbage() {
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x };
        for round in 0..20_000 {
            let mut t: Vec<u8> = (0..round % 300).map(|_| next() as u8).collect();
            parse_smbios(&t);
            // Rác nhiều số 0 và đầu cấu trúc loại 9, 16, 17 để đi sâu hơn.
            t.iter_mut().for_each(|b| if *b < 100 { *b = 0 });
            if t.len() > 2 { (t[0], t[1]) = ([9, 16, 17][round % 3], (next() % 100) as u8) }
            parse_smbios(&t);
        }
        // Sửa từng byte của một bảng đúng.
        let good = pair();
        for i in 0..good.len() {
            for v in [0, 1, 4, 17, 127, 0x7F, 0xFF] {
                let mut t = good.clone();
                t[i] = v;
                parse_smbios(&t);
            }
        }
    }

    #[test]
    fn nvme_log_parse() {
        // 318 K = 45 C ở byte 1-2, 6% đã dùng ở byte 5.
        let mut log = vec![0u8; 512];
        (log[1], log[2], log[5]) = (0x3E, 0x01, 6);
        let h = nvme_health(&log);
        assert_eq!((h.temp, h.life), (45.0, 94.0));
        // Cắt: đủ byte nhiệt độ nhưng thiếu phần trăm; cắt sâu hơn thì cả hai không rõ.
        let h = nvme_health(&log[..3]);
        assert_eq!((h.temp, h.life.is_nan()), (45.0, true));
        let h = nvme_health(&log[..2]);
        assert!(h.temp.is_nan() && h.life.is_nan());
        // Toàn số 0: nhiệt độ không rõ, 0% đã dùng là còn 100%; đã dùng quá 100 thì còn 0%.
        let h = nvme_health(&[0u8; 512]);
        assert_eq!((h.temp.is_nan(), h.life), (true, 100.0));
        log[5] = 255;
        assert_eq!(nvme_health(&log).life, 0.0);
    }

    #[test]
    fn temp_property_parse() {
        // Một cảm biến ở offset 24, nhiệt độ ở offset 26 của cảm biến.
        let mut d = vec![0u8; 40];
        d[12] = 1;
        d[26..28].copy_from_slice(&45i16.to_le_bytes());
        assert_eq!(temp_property(&d), 45.0);
        // Giá trị "không báo cáo" bị bỏ qua.
        d[26..28].copy_from_slice(&(STORAGE_TEMPERATURE_VALUE_NOT_REPORTED as u16).to_le_bytes());
        assert!(temp_property(&d).is_nan());
        // Cắt trước khi tới số cảm biến hoặc giữa cảm biến; toàn số 0 thì không có cảm biến.
        assert!(temp_property(&d[..10]).is_nan());
        assert!(temp_property(&d[..27]).is_nan());
        assert!(temp_property(&[0u8; 40]).is_nan());
    }

    #[test]
    fn marketing_sizes() {
        for (bytes, gb) in [(512_110_190_592, 512), (500_107_862_016, 500), (1_000_204_886_016, 1000), (1_024_209_543_168, 1024),
            (4_000_787_030_016, 4000), (4_096_805_658_624, 4096), (256_060_514_304, 256), (80_026_361_856, 80)] {
            assert_eq!(marketing_gb(bytes), gb);
        }
    }

    #[test]
    fn disk_classes() {
        assert_eq!(classify(BusTypeNvme, false, false), Some(Bus::Nvme));
        assert_eq!(classify(BusTypeSata, false, true), Some(Bus::Sata));
        for b in [BusTypeRAID, BusTypeSas, BusTypeScsi, BusTypeAta] {
            assert_eq!((classify(b, false, true), classify(b, false, false)), (Some(Bus::Other), None));
        }
        for b in [BusTypeUsb, BusTypeSd, BusTypeMmc, BusTypeVirtual, BusTypeFileBackedVirtual, BusTypeiScsi, BusTypeSpaces, BusTypeUnknown, 999] {
            assert_eq!(classify(b, false, true), None);
        }
        assert_eq!(classify(BusTypeSata, true, true), None);
    }

    #[test]
    fn descriptors_and_paths() {
        let mut d = vec![0u8; 64];
        d[offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset)] = 48;
        d[offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType)] = BusTypeSata as u8;
        d[48..55].copy_from_slice(b"Disk X ");
        assert_eq!(identify(&d), Some((BusTypeSata, false, "Disk X".into())));
        d[offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset)] = 200;
        assert_eq!(identify(&d).map(|v| v.2), Some(String::new()));
        assert_eq!(identify(&d[..12]), None);
        let w = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(pci_path(&w("ACPI(_SB_)#ACPI(PCI0)\0PCIROOT(0)#PCI(0201)\0\0")), "PCIROOT(0)#PCI(0201)");
        assert_eq!(pci_path(&w("ACPI(_SB_)\0\0")), "");
        assert_eq!(pci_path(&[]), "");
    }

    /// Chạy tay: in thiết bị thật của máy. `cargo test --release print_devices -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_devices() {
        let raw = smbios().unwrap_or_default();
        for e in entries(&raw).iter().filter(|e| [9, 16, 17].contains(&e.kind)) {
            let text: Vec<_> = e.strings.split(|&c| c == 0).map(String::from_utf8_lossy).collect();
            println!("type {} handle {:#06x} [{:02x?}] {text:?}", e.kind, e.handle, &e.s[4..e.s.len().min(16)]);
        }
        println!("{:#?}", read());
        for i in 0..3 {
            let t = Instant::now();
            let h = health();
            println!("health #{i}: {h:?} ({:?})", t.elapsed());
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}
