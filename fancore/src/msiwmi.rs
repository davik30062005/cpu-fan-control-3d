//! WMI qua COM viết tay, tới giao diện MSI_ACPI của laptop MSI. Danh sách lệnh đóng kín trong `Call`;
//! lệnh ghi duy nhất là `Set`, và chỉ `msi` được gọi nó. Laptop Lenovo: `Ask` chỉ hỏi, lệnh ghi duy nhất là `Zone::set_mode`.
use crate::msi::Pack;
use std::{ffi::c_void, ptr::{null, null_mut}};

type P = *mut c_void;
#[repr(C)] struct Guid(u32, u16, u16, [u8; 8]);
#[repr(C)] struct Var { vt: u16, pad: [u16; 3], val: P, more: P }
const LOCATOR: Guid = Guid(0x4590F811, 0x1D3A, 0x11D0, [0x89, 0x1F, 0, 0xAA, 0, 0x4B, 0x2E, 0x24]);
const I_LOCATOR: Guid = Guid(0xDC12A687, 0x737F, 0x11CF, [0x88, 0x4D, 0, 0xAA, 0, 0x4B, 0x2E, 0x24]);
const I_OBJECT: Guid = Guid(0xDC12A681, 0x737F, 0x11CF, [0x88, 0x4D, 0, 0xAA, 0, 0x4B, 0x2E, 0x24]);
const BYTES: u16 = 0x2011; // VT_ARRAY | VT_UI1

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(r: P, how: u32) -> i32;
    fn CoInitializeSecurity(d: P, n: i32, s: P, r: P, authn: u32, imp: u32, l: P, caps: u32, r3: P) -> i32;
    fn CoCreateInstance(c: *const Guid, outer: P, ctx: u32, i: *const Guid, out: *mut P) -> i32;
    fn CoSetProxyBlanket(p: P, authn: u32, authz: u32, name: P, level: u32, imp: u32, id: P, caps: u32) -> i32;
}
#[link(name = "oleaut32")]
extern "system" {
    fn SysAllocString(s: *const u16) -> P;
    fn SysFreeString(s: P);
    fn VariantClear(v: *mut Var) -> i32;
    fn SafeArrayCreateVector(vt: u16, low: i32, n: u32) -> P;
    fn SafeArrayAccessData(a: P, d: *mut P) -> i32;
    fn SafeArrayUnaccessData(a: P) -> i32;
    fn SafeArrayGetUBound(a: P, dim: u32, n: *mut i32) -> i32;
}

struct Bstr(P);
impl Bstr { fn new(s: &str) -> Bstr { let w: Vec<u16> = s.encode_utf16().chain([0]).collect(); Bstr(unsafe { SysAllocString(w.as_ptr()) }) } }
impl Drop for Bstr { fn drop(&mut self) { unsafe { SysFreeString(self.0) } } }
impl Var { fn new() -> Var { Var { vt: 0, pad: [0; 3], val: null_mut(), more: null_mut() } } }
impl Drop for Var { fn drop(&mut self) { unsafe { VariantClear(self); } } }

/// Một con trỏ COM, tự Release.
struct Obj(P);
impl Drop for Obj { fn drop(&mut self) { unsafe { self.f::<unsafe extern "system" fn(P) -> u32>(2)(self.0); } } }
fn check(hr: i32) -> Result<(), u32> { if hr < 0 { Err(hr as u32) } else { Ok(()) } }
impl Obj {
    fn take(f: impl FnOnce(*mut P) -> i32) -> Result<Obj, u32> {
        let mut p = null_mut();
        check(f(&mut p))?;
        if p.is_null() { Err(0x80041002) } else { Ok(Obj(p)) }
    }
    /// SAFETY: `i` phải đúng vị trí trong bảng hàm và `F` đúng kiểu hàm.
    unsafe fn f<F: Copy>(&self, i: usize) -> F { std::mem::transmute_copy(&*(*(self.0 as *const *const P)).add(i)) }
    fn get(&self, name: &str) -> Result<Var, u32> {
        let (n, mut v) = (Bstr::new(name), Var::new());
        check(unsafe { self.f::<unsafe extern "system" fn(P, P, i32, *mut Var, P, P) -> i32>(4)(self.0, n.0, 0, &mut v, null_mut(), null_mut()) })?;
        Ok(v)
    }
    /// Đặt thuộc tính của đối tượng trong bộ nhớ (tham số sắp gửi), không gửi gì cho máy.
    fn put(&self, name: &str, v: &Var) -> Result<(), u32> {
        let n = Bstr::new(name);
        check(unsafe { self.f::<unsafe extern "system" fn(P, P, i32, *const Var, i32) -> i32>(5)(self.0, n.0, 0, v, 0) })
    }
    fn put_bytes(&self, name: &str, b: &[u8]) -> Result<(), u32> {
        let mut v = Var::new();
        unsafe {
            v.val = SafeArrayCreateVector(17, 0, b.len() as u32);
            if v.val.is_null() { return Err(0x8007000E) }
            v.vt = BYTES;
            let mut d = null_mut();
            check(SafeArrayAccessData(v.val, &mut d))?;
            std::ptr::copy_nonoverlapping(b.as_ptr(), d.cast(), b.len());
            SafeArrayUnaccessData(v.val);
        }
        self.put(name, &v)
    }
    fn put_obj(&self, name: &str, o: Obj) -> Result<(), u32> {
        let mut v = Var::new();
        v.vt = 13; v.val = o.0;
        std::mem::forget(o); // Var giữ và sẽ Release.
        self.put(name, &v)
    }
    /// Kiểu của một thuộc tính (CIMTYPE).
    fn kind(&self, name: &str) -> Result<i32, u32> {
        let (n, mut v, mut t) = (Bstr::new(name), Var::new(), 0i32);
        check(unsafe { self.f::<unsafe extern "system" fn(P, P, i32, *mut Var, *mut i32, P) -> i32>(4)(self.0, n.0, 0, &mut v, &mut t, null_mut()) })?;
        Ok(t)
    }
    /// Đặt một số nhỏ đúng kiểu mà lệnh khai: 17 là uint8, 3 và 19 là số 32 bit.
    fn put_small(&self, name: &str, x: u8) -> Result<(), u32> {
        let mut v = Var::new();
        v.vt = match self.kind(name)? { 17 => 17, 3 | 19 => 3, _ => return Err(0x80041005) };
        v.val = x as usize as P;
        self.put(name, &v)
    }
    fn number(&self, name: &str) -> Result<u32, u32> {
        let v = self.get(name)?;
        let x = v.val as usize;
        match v.vt { 3 | 19 => Ok(x as u32), 2 | 18 => Ok(x as u16 as u32), 17 => Ok(x as u8 as u32), 11 => Ok((x as u16 != 0) as u32), _ => Err(0x80041005) }
    }
    fn bytes(&self, name: &str) -> Result<Vec<u8>, u32> {
        let v = self.get(name)?;
        if v.vt != BYTES || v.val.is_null() { return Err(0x80041005) }
        let (mut top, mut d) = (-1, null_mut());
        unsafe {
            check(SafeArrayGetUBound(v.val, 1, &mut top))?;
            check(SafeArrayAccessData(v.val, &mut d))?;
            let out = std::slice::from_raw_parts(d as *const u8, (top + 1).max(0) as usize).to_vec();
            SafeArrayUnaccessData(v.val);
            Ok(out)
        }
    }
    fn obj(&self, name: &str) -> Result<Obj, u32> {
        let v = self.get(name)?;
        if v.vt != 13 || v.val.is_null() { return Err(0x80041005) }
        let raw = std::mem::ManuallyDrop::new(Obj(v.val));
        Obj::take(|p| unsafe { raw.f::<unsafe extern "system" fn(P, *const Guid, *mut P) -> i32>(0)(raw.0, &I_OBJECT, p) })
    }
    fn spawn(&self) -> Result<Obj, u32> {
        Obj::take(|p| unsafe { self.f::<unsafe extern "system" fn(P, i32, *mut P) -> i32>(15)(self.0, 0, p) })
    }
}

struct Space(Obj);
impl Space {
    fn open(name: &str) -> Result<Space, u32> {
        unsafe {
            check(CoInitializeEx(null_mut(), 0))?;
            // Có thể đã đặt rồi: bỏ qua lỗi, CoSetProxyBlanket bên dưới đặt lại.
            CoInitializeSecurity(null_mut(), -1, null_mut(), null_mut(), 0, 3, null_mut(), 0, null_mut());
            let l = Obj::take(|p| CoCreateInstance(&LOCATOR, null_mut(), 1, &I_LOCATOR, p))?;
            let n = Bstr::new(name);
            type Connect = unsafe extern "system" fn(P, P, P, P, P, i32, P, P, *mut P) -> i32;
            // 0x80: chờ kết nối tối đa 2 phút; luồng gọi còn có hạn riêng ngắn hơn.
            let s = Obj::take(|p| l.f::<Connect>(3)(l.0, n.0, null_mut(), null_mut(), null_mut(), 0x80, null_mut(), null_mut(), p))?;
            check(CoSetProxyBlanket(s.0, 10, 0, null_mut(), 3, 3, null_mut(), 0))?;
            Ok(Space(s))
        }
    }
    /// Đọc định nghĩa lớp.
    fn class(&self, name: &str) -> Result<Obj, u32> {
        let n = Bstr::new(name);
        Obj::take(|p| unsafe { self.0.f::<unsafe extern "system" fn(P, P, i32, P, *mut P, P) -> i32>(6)(self.0.0, n.0, 0, null_mut(), p, null_mut()) })
    }
    /// Đường dẫn tương đối (không có tên máy tính) của đối tượng đầu tiên.
    fn first(&self, class: &str) -> Result<String, u32> {
        let n = Bstr::new(class);
        let e = Obj::take(|p| unsafe { self.0.f::<unsafe extern "system" fn(P, P, i32, P, *mut P) -> i32>(18)(self.0.0, n.0, 0x30, null_mut(), p) })?;
        unsafe { check(CoSetProxyBlanket(e.0, 10, 0, null_mut(), 3, 3, null_mut(), 0))?; }
        let mut got = 0u32;
        let o = Obj::take(|p| unsafe { e.f::<unsafe extern "system" fn(P, i32, u32, *mut P, *mut u32) -> i32>(4)(e.0, 8000, 1, p, &mut got) })?;
        let v = o.get("__RELPATH")?;
        if v.vt != 8 || v.val.is_null() { return Err(0x80041002) }
        let (s, mut n) = (v.val as *const u16, 0);
        unsafe { while *s.add(n) != 0 { n += 1 } Ok(String::from_utf16_lossy(std::slice::from_raw_parts(s, n))) }
    }
    /// Tham số vào trống của một lệnh; None nếu lệnh không nhận tham số.
    fn input(&self, class: &Obj, method: &str) -> Result<Option<Obj>, u32> {
        let (n, mut i, mut o) = (Bstr::new(method), null_mut(), null_mut());
        check(unsafe { class.f::<unsafe extern "system" fn(P, P, i32, *mut P, *mut P) -> i32>(19)(class.0, n.0, 0, &mut i, &mut o) })?;
        let _out = (!o.is_null()).then(|| Obj(o));
        if i.is_null() { return Ok(None) }
        Obj(i).spawn().map(Some)
    }
    fn exec(&self, path: &str, method: &str, input: Option<&Obj>) -> Result<Obj, u32> { self.run(path, method, input)?.ok_or(0x80041002) }
    /// Gọi một lệnh. Lệnh không trả gì thì có thể không có đối tượng kết quả.
    fn run(&self, path: &str, method: &str, input: Option<&Obj>) -> Result<Option<Obj>, u32> {
        let (a, m) = (Bstr::new(path), Bstr::new(method));
        type Exec = unsafe extern "system" fn(P, P, P, i32, P, P, *mut P, *const c_void) -> i32;
        let mut p = null_mut();
        check(unsafe { self.0.f::<Exec>(24)(self.0.0, a.0, m.0, 0, null_mut(), input.map_or(null_mut(), |o| o.0), &mut p, null()) })?;
        Ok((!p.is_null()).then(|| Obj(p)))
    }
}

/// Mọi lệnh chương trình này có thể gọi. `Get`, `Set`: địa chỉ trong EC, và giá trị.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Call { Wmi, Ec, Fan, Get(u8), Set(u8, u8) }
impl Call {
    fn parts(self) -> (&'static str, [u8; 2]) {
        match self {
            Call::Wmi => ("Get_WMI", [0; 2]), Call::Ec => ("Get_EC", [0; 2]), Call::Fan => ("Get_Fan", [0; 2]),
            Call::Get(a) => ("Get_Data", [a, 0]), Call::Set(a, v) => ("Set_Data", [a, v]),
        }
    }
}

/// Phiên WMI tới MSI_ACPI. Chỉ mở trên laptop MSI.
pub(crate) struct Msi { space: Space, class: Obj, pack: Obj, path: String }
impl Msi {
    pub(crate) fn open() -> Result<Msi, u32> {
        let space = Space::open(r"root\WMI")?;
        let (class, pack) = (space.class("MSI_ACPI")?, space.class("Package_32")?);
        let path = space.first("MSI_ACPI")?;
        Ok(Msi { space, class, pack, path })
    }
    pub(crate) fn call(&self, what: Call) -> Result<Pack, u32> {
        let (method, first) = what.parts();
        let input = self.space.input(&self.class, method)?;
        if let Some(i) = &input {
            let p = self.pack.spawn()?;
            let mut b = [0u8; 32];
            b[..2].copy_from_slice(&first);
            p.put_bytes("Bytes", &b)?;
            i.put_obj("Data", p)?;
        } else if !matches!(what, Call::Wmi | Call::Ec) {
            return Err(0x80041005); // Lệnh cần tham số mà lớp lại không khai: không gọi mò.
        }
        self.space.exec(&self.path, method, input.as_ref())?.obj("Data")?.bytes("Bytes")?.try_into().map_err(|_| 0x80041005)
    }
}

/// Các lệnh hỏi laptop Lenovo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask { Supported, Mode, Speed(u8), Temp(u8) }
const ZONE: &str = "LENOVO_GAMEZONE_DATA";
const FAN: &str = "LENOVO_FAN_METHOD";
/// Phiên WMI tới giao diện của Lenovo. Máy có thể thiếu phần đọc tốc độ quạt.
pub(crate) struct Zone { space: Space, zone: (Obj, String), fan: Result<(Obj, String), u32> }
impl Zone {
    pub(crate) fn open() -> Result<Zone, u32> {
        let space = Space::open(r"root\WMI")?;
        let part = |name: &str| Ok((space.class(name)?, space.first(name)?));
        let (zone, fan) = (part(ZONE)?, part(FAN));
        Ok(Zone { space, zone, fan })
    }
    pub(crate) fn ask(&self, what: Ask) -> Result<u32, u32> {
        let (part, method, arg, out) = match what {
            Ask::Supported => (&self.zone, "IsSupportSmartFan", None, "Data"),
            Ask::Mode => (&self.zone, "GetSmartFanMode", None, "Data"),
            Ask::Speed(i) => (self.fan.as_ref().map_err(|e| *e)?, "Fan_GetCurrentFanSpeed", Some(("FanID", i)), "CurrentFanSpeed"),
            Ask::Temp(i) => (self.fan.as_ref().map_err(|e| *e)?, "Fan_GetCurrentSensorTemperature", Some(("SensorID", i)), "CurrentSensorTemperature"),
        };
        let input = self.space.input(&part.0, method)?;
        match (&input, arg) {
            (Some(i), Some((name, x))) => i.put_small(name, x)?,
            (None, None) => {}
            _ => return Err(0x80041005), // Lệnh khai khác tài liệu: không gọi mò.
        }
        self.space.exec(&part.1, method, input.as_ref())?.number(out)
    }
    pub(crate) fn set_mode(&self, v: u8) -> Result<(), u32> {
        let method = "SetSmartFanMode";
        let input = self.space.input(&self.zone.0, method)?.ok_or(0x80041005u32)?;
        input.put_small("Data", v)?;
        match self.space.run(&self.zone.1, method, Some(&input)) { Ok(_) => Ok(()), Err(e) => Err(e) }
    }
}

pub(crate) fn explain(e: u32) -> &'static str {
    match e {
        0x80041003 | 0x80070005 => "Windows từ chối quyền truy cập. Cần quyền admin.",
        0x80041010 | 0x80041002 => "Không thấy giao diện điều khiển của hãng. Trên máy MSI thường do chưa từng cài MSI Center.",
        0x8004100C => "Firmware của máy không hỗ trợ lệnh này.",
        0x80041069 | 0x40004 => "WMI trả lời quá lâu.",
        0x800706BA | 0x800706BE | 0x80041033 => "Dịch vụ WMI đang tắt hoặc vừa khởi động lại. Hãy chạy lại sau một phút.",
        0x80041005 => "Dữ liệu trả về không đúng dạng mong đợi.",
        _ => "Lỗi WMI chưa rõ.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Chạy thật đường COM bằng một lớp có sẵn của Windows chỉ đổi định dạng dữ liệu, không đụng MSI.
    #[test]
    fn com_numbers() {
        let s = Space::open(r"root\cimv2").unwrap();
        // Chỉ đặt và đọc lại tham số, không gọi lệnh.
        let i = s.input(&s.class("StdRegProv").unwrap(), "CheckAccess").unwrap().unwrap();
        i.put_small("uRequired", 3).unwrap();
        assert_eq!(i.number("uRequired"), Ok(3));
        assert!(i.put_small("sSubKeyName", 1).is_err());
        // GetOwner: lệnh hỏi, không có tham số.
        assert!(s.exec(&s.first("Win32_Process").unwrap(), "GetOwner", None).unwrap().number("ReturnValue").is_ok());
    }
    #[test]
    fn com_round_trip() {
        let sd: Vec<u8> = [&[1, 0, 0, 0x80, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..], &[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0]].concat();
        let s = Space::open(r"root\cimv2").unwrap();
        let name = "Win32_SecurityDescriptorHelper";
        let c = s.class(name).unwrap();
        let i = s.input(&c, "BinarySDToWin32SD").unwrap().unwrap();
        i.put_bytes("BinarySD", &sd).unwrap();
        let d = s.exec(name, "BinarySDToWin32SD", Some(&i)).unwrap().obj("Descriptor").unwrap();
        assert_eq!(d.obj("Owner").unwrap().bytes("SID").unwrap(), sd[20..]);
        let i = s.input(&c, "Win32SDToBinarySD").unwrap().unwrap();
        i.put_obj("Descriptor", d).unwrap();
        assert!(s.exec(name, "Win32SDToBinarySD", Some(&i)).unwrap().bytes("BinarySD").unwrap().ends_with(&sd[20..]));
        assert!(s.first("Win32_OperatingSystem").unwrap().starts_with("Win32_OperatingSystem"));
        assert_eq!(s.class("Khong_Co_Lop_Nay").err(), Some(0x80041002));
    }
}
