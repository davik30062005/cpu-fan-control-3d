//! Nạp module PawnIO, đọc và chỉnh quạt trên chip NCT6687D qua PawnIO.
//! Địa chỉ thanh ghi tham khảo từ LibreHardwareMonitor 0.9.6 (MPL-2.0).
pub use crate::cpu::Cpu;
use crate::superio::Io;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

type Handle = *mut c_void;
pub type Result<T> = std::result::Result<T, String>;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> Handle;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn ReleaseMutex(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// DLL được giữ cho đến khi chương trình kết thúc (trừ khi gọi `free`).
pub(crate) struct Dll(Handle);
impl Dll {
    /// `flags`: 0x800 = chỉ tìm trong System32, 0x900 = đường dẫn đầy đủ, DLL đi kèm chỉ tìm cạnh nó và trong System32.
    pub(crate) fn load(path: &str, flags: u32) -> Result<Self> {
        let h = unsafe { LoadLibraryExW(wide(path).as_ptr(), null_mut(), flags) };
        if h.is_null() { Err(format!("không nạp được {path}")) } else { Ok(Self(h)) }
    }
    pub(crate) fn handle(&self) -> Handle { self.0 }
    /// Nhả một DLL không dùng được. Không còn con trỏ hàm nào của nó được gọi nữa.
    pub(crate) fn free(module: Handle) {
        unsafe { FreeLibrary(module) };
    }
    pub(crate) fn get(&self, name: &CStr) -> Result<*mut c_void> {
        let p = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        if p.is_null() { Err(format!("thiếu hàm {name:?}")) } else { Ok(p) }
    }
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(owner: *mut c_void, folder: i32, token: *mut c_void, flags: u32, path: *mut u16) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}
fn folder(csidl: i32) -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 260];
    if unsafe { SHGetFolderPathW(null_mut(), csidl, null_mut(), 0, buf.as_mut_ptr()) } != 0 { return None }
    Some(String::from_utf16_lossy(buf.split(|&c| c == 0).next().unwrap_or_default()).into())
}
/// Thư mục Program Files theo Windows, không theo biến môi trường (người dùng thường sửa được biến đó).
pub fn program_files() -> std::path::PathBuf { folder(0x26).unwrap_or_else(|| r"C:\Program Files".into()) }
/// Thư mục AppData\Local của người đang đăng nhập.
pub fn local_app_data() -> Option<std::path::PathBuf> { folder(0x1C) }
/// File nhớ "người dùng đang bật chỉnh quạt", trong thư mục chỉ admin ghi được (ai cũng đọc được).
pub fn wanted_file() -> std::path::PathBuf { program_files().join("CPU Fan Control 3D").join("autostart.txt") }
/// Đường dẫn đầy đủ của một file trong System32.
pub fn system32(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(system_dir().unwrap_or_else(|| r"C:\Windows\System32".into())).join(name)
}
/// Thư mục System32.
pub(crate) fn system_dir() -> Option<String> {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
}
/// Thư viện của driver PawnIO, cần có để đọc và chỉnh chip quạt.
pub fn pawnio_dll() -> std::path::PathBuf { program_files().join("PawnIO").join("PawnIOLib.dll") }

/// Mutex dùng chung với các phần mềm giám sát khác để không đọc chồng lên nhau.
pub(crate) struct Mutex(Handle);
pub(crate) struct Guard<'a>(&'a Mutex);
impl Mutex {
    pub(crate) fn new(name: &str) -> Result<Self> {
        let n = wide(name);
        let mut h = unsafe { CreateMutexW(null_mut(), 0, n.as_ptr()) };
        if h.is_null() {
            h = unsafe { OpenMutexW(0x0010_0000, 0, n.as_ptr()) };
        }
        if h.is_null() { Err(format!("không mở được mutex {name}")) } else { Ok(Self(h)) }
    }
    pub(crate) fn lock(&self) -> Result<Guard<'_>> {
        match unsafe { WaitForSingleObject(self.0, 500) } {
            0 | 0x80 => Ok(Guard(self)),
            _ => Err("phần mềm khác đang giữ cảm biến".into()),
        }
    }
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0 .0) };
    }
}
impl Drop for Mutex {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

type OpenFn = unsafe extern "system" fn(*mut Handle) -> i32;
type LoadFn = unsafe extern "system" fn(Handle, *const u8, usize) -> i32;
type ExecFn = unsafe extern "system" fn(Handle, *const c_char, *const u64, usize, *mut u64, usize, *mut usize) -> i32;
type CloseFn = unsafe extern "system" fn(Handle) -> i32;

pub(crate) struct Module {
    handle: Handle,
    exec: ExecFn,
    close: CloseFn,
    _dll: Dll,
}
impl Module {
    pub(crate) fn load(blob: &[u8]) -> Result<Self> {
        let dll = Dll::load(&pawnio_dll().to_string_lossy(), 0x900)?;
        unsafe {
            let open: OpenFn = std::mem::transmute(dll.get(c"pawnio_open")?);
            let load: LoadFn = std::mem::transmute(dll.get(c"pawnio_load")?);
            let exec: ExecFn = std::mem::transmute(dll.get(c"pawnio_execute")?);
            let close: CloseFn = std::mem::transmute(dll.get(c"pawnio_close")?);
            let mut handle = null_mut();
            let hr = open(&mut handle);
            if hr < 0 {
                return Err(format!("không mở được PawnIO (0x{hr:08X}), cần quyền admin"));
            }
            let m = Self { handle, exec, close, _dll: dll };
            let hr = load(handle, blob.as_ptr(), blob.len());
            if hr < 0 { Err(format!("không nạp được module PawnIO (0x{hr:08X})")) } else { Ok(m) }
        }
    }
    pub(crate) fn call(&self, name: &CStr, input: &[u64], output: &mut [u64]) -> Result<()> {
        let mut n = 0;
        let hr = unsafe {
            (self.exec)(self.handle, name.as_ptr(), input.as_ptr(), input.len(), output.as_mut_ptr(), output.len(), &mut n)
        };
        if hr < 0 {
            return Err(format!("{name:?} lỗi 0x{hr:08X}"));
        }
        if n < output.len() { Err(format!("{name:?} trả về thiếu dữ liệu")) } else { Ok(()) }
    }
    pub(crate) fn get(&self, name: &CStr, arg: u64) -> Result<u64> {
        let mut out = [0];
        self.call(name, &[arg], &mut out)?;
        Ok(out[0])
    }
}
impl Drop for Module {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) };
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Fan {
    pub rpm: u16,
    /// Mức quạt đang chạy thật (%).
    pub duty: f32,
    /// Mức trong thanh ghi lệnh chỉnh tay (%), chỉ có hiệu lực khi `manual`.
    pub command: f32,
    pub manual: bool,
}

pub const CPU_FAN: u16 = 0;
pub const PUMP_FAN: u16 = 1;
pub const SYS_FAN: u16 = 2;
pub const CHIPSET_FAN: u16 = 3;

pub struct Board {
    pub(crate) module: Module,
    pub(crate) isa: Mutex,
    pub(crate) base: u16,
}
impl Io for Board {
    fn read(&self, addr: u16) -> Result<u8> {
        self.read(addr)
    }
    fn write(&self, addr: u16, v: u8) -> Result<()> {
        self.write(addr, v)
    }
    fn guard(&self) -> Result<Option<Guard<'_>>> {
        self.isa.lock().map(Some)
    }
}
impl Board {
    pub fn open() -> Result<Self> {
        let mut b = Self {
            module: Module::load(include_bytes!("../pawnio/LpcIO.bin"))?,
            isa: Mutex::new("Global\\Access_ISABUS.HTP.Method")?,
            base: 0,
        };
        let base = {
            let _g = b.isa.lock()?;
            [(0u64, 0x2Eu16), (1, 0x4E)].into_iter().find_map(|(slot, port)| b.detect(slot, port).transpose())
        };
        b.base = base.ok_or("không tìm thấy chip NCT6687D")??;
        Ok(b)
    }
    fn detect(&self, slot: u64, port: u16) -> Result<Option<u16>> {
        let m = &self.module;
        m.call(c"ioctl_select_slot", &[slot], &mut [])?;
        // Mở chế độ cấu hình để hỏi mã chip, luôn đóng lại sau khi xong.
        self.outb(port, 0x87)?;
        self.outb(port, 0x87)?;
        let found = (|| {
            if m.get(c"ioctl_superio_inw", 0x20)? as u16 != 0xD592 {
                return Ok(None);
            }
            m.call(c"ioctl_find_bars", &[], &mut [])?;
            m.call(c"ioctl_superio_outb", &[0x07, 0x0B], &mut [])?; // chọn khối giám sát
            let a = m.get(c"ioctl_superio_inw", 0x60)? as u16;
            std::thread::sleep(Duration::from_millis(1));
            let b = m.get(c"ioctl_superio_inw", 0x60)? as u16;
            if a != b || a < 0x100 || a & 0xF007 != 0 {
                return Err(format!("địa chỉ chip không hợp lệ: 0x{a:04X}/0x{b:04X}"));
            }
            Ok(Some(a))
        })();
        self.outb(port, 0xAA)?;
        found
    }
    pub(crate) fn inb(&self, port: u16) -> Result<u8> {
        Ok(self.module.get(c"ioctl_pio_inb", port as u64)? as u8)
    }
    pub(crate) fn outb(&self, port: u16, v: u8) -> Result<()> {
        self.module.call(c"ioctl_pio_outb", &[port as u64, v as u64], &mut [])
    }
    pub(crate) fn read(&self, addr: u16) -> Result<u8> {
        self.access(addr, None)
    }
    pub(crate) fn write(&self, addr: u16, v: u8) -> Result<()> {
        self.access(addr, Some(v)).map(|_| ())
    }
    /// Đọc, hoặc ghi nếu có `value`. Phải giữ mutex ISA khi gọi.
    fn access(&self, addr: u16, value: Option<u8>) -> Result<u8> {
        let (page, index, data) = (self.base + 4, self.base + 5, self.base + 6);
        let start = Instant::now();
        while self.inb(page)? != 0xFF {
            if start.elapsed() > Duration::from_millis(500) {
                // Ta đang giữ mutex mà chip vẫn bận: một chương trình đã chết giữa chừng.
                self.outb(page, 0xFF)?;
                if self.inb(page)? != 0xFF {
                    return Err("chip quạt đang bận".into());
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.outb(page, (addr >> 8) as u8)?;
        let v = self.outb(index, addr as u8).and_then(|_| match value {
            Some(v) => self.outb(data, v).map(|_| v),
            None => self.inb(data),
        });
        self.outb(page, 0xFF)?;
        v
    }
    /// Chuyển quạt sang chỉnh tay ở mức `percent`.
    pub fn set_manual(&self, i: u16, percent: f32) -> Result<()> {
        self.configure(i, duty_byte(i, percent)?, true)
    }
    /// Trả quạt cho BIOS. Để sẵn 100% trong thanh ghi lệnh: nếu chip vẫn kẹt ở chế độ
    /// chỉnh tay thì quạt chạy hết cỡ chứ không chạy chậm.
    /// (LibreHardwareMonitor 0.9.6 quên tắt bit chỉnh tay ở bước này.)
    pub fn release(&self, i: u16) -> Result<()> {
        self.configure(i, 255, false)
    }
    fn configure(&self, i: u16, command: u8, manual: bool) -> Result<()> {
        if i > 7 {
            return Err("chỉ số quạt phải từ 0 đến 7".into());
        }
        let _g = self.isa.lock()?;
        configure_registers(self, i, command, manual)
    }
    /// Điện áp (+12V, +5V, +3.3V, VCore).
    pub fn voltages(&self) -> Result<[f32; 4]> {
        let _g = self.isa.lock()?;
        let v = |a: u16| Ok::<f32, String>(0.001 * (16.0 * self.read(a)? as f32 + (self.read(a + 1)? >> 4) as f32));
        Ok([v(0x120)? * 12.0, v(0x122)? * 5.0, v(0x130)?, v(0x124)?])
    }
    /// Nhiệt độ (hệ thống, VRM, chipset, đế CPU, khe PCIe) do main đo.
    pub fn temperatures(&self) -> Result<[f32; 5]> {
        let _g = self.isa.lock()?;
        let t = |a: u16| Ok::<f32, String>(self.read(a)? as i8 as f32 + (self.read(a + 1)? >> 7) as f32 * 0.5);
        Ok([t(0x102)?, t(0x104)?, t(0x106)?, t(0x108)?, t(0x10A)?])
    }
    pub fn fan(&self, i: u16) -> Result<Fan> {
        if i > 7 {
            return Err("chỉ số quạt phải từ 0 đến 7".into());
        }
        let _g = self.isa.lock()?;
        Ok(Fan {
            rpm: u16::from_be_bytes([self.read(0x140 + 2 * i)?, self.read(0x141 + 2 * i)?]),
            duty: self.read(0x160 + i)? as f32 / 2.55,
            command: self.read(0xA28 + i)? as f32 / 2.55,
            manual: self.read(0xA00)? & (1 << i) != 0,
        })
    }
}

/// Đổi mức lệnh và bit chỉnh tay của quạt `i` (0-7) trên NCT668x. Phải giữ mutex ISA khi gọi.
pub(crate) fn configure_registers(io: &(impl Io + ?Sized), i: u16, command: u8, manual: bool) -> Result<()> {
    io.write(0xA01, 0x80)?; // bắt đầu thay đổi cấu hình
    std::thread::sleep(Duration::from_millis(50));
    let changed = io.write(0xA28 + i, command).and_then(|_| {
        let mode = io.read(0xA00)?;
        io.write(0xA00, if manual { mode | (1 << i) } else { mode & !(1 << i) })
    });
    let committed = io.write(0xA01, 0x40); // áp dụng, kể cả khi bước trên lỗi
    std::thread::sleep(Duration::from_millis(50));
    changed.and(committed)
}

/// Quạt Delta cần ít nhất 7V (khoảng 58% của 12V).
pub const CPU_FAN_MIN: f32 = 60.0;

fn duty_byte(i: u16, percent: f32) -> Result<u8> {
    let min = if i == CPU_FAN { CPU_FAN_MIN } else { 0.0 };
    if !(min..=100.0).contains(&percent) {
        return Err(format!("mức quạt {percent}% ngoài khoảng cho phép {min}-100%"));
    }
    Ok((percent * 2.55).round() as u8)
}

#[cfg(test)]
mod tests {
    #[test]
    fn refuses_unsafe_duty() {
        for bad in [0.0, 40.0, 59.9, 100.1, f32::NAN] {
            assert!(super::duty_byte(super::CPU_FAN, bad).is_err(), "{bad}");
        }
        assert_eq!(super::duty_byte(super::CPU_FAN, 60.0), Ok(153));
        assert_eq!(super::duty_byte(super::CPU_FAN, 100.0), Ok(255));
    }
}
