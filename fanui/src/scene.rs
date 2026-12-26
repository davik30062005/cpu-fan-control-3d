//! Bố cục giao diện: đặt từng mảnh vào chỗ, vẽ main 3D, viết chữ.
//! Mọi vị trí tính bằng điểm ảnh logic trong khung `SIZE`.
use crate::board::{self, mm, PLATE_LIFT, SOCKETS};
use crate::devices::{Devices, SsdHealth};
use crate::fans::{laptop_ready, vga_ready, FanSet, CPU, KINDS, LAPTOP, THINKPAD, THINKPAD_VGA};
use crate::generic::{self, Spots};
use crate::icons::{self, Icon};
use crate::io::{self, Plug};
use crate::laptop;
use crate::layout::{on_photo, ram_lines, ram_temps, Item, Machine, Place, Row};
use crate::model::{Look as Look3, *};
use crate::raster::*;
use crate::ports::Ports;
use crate::status::{Duty, Gpu, Laptop as Lap, Status};
use crate::system::{wide, Info, Live};
use fancore::Point;
use std::ptr::null_mut;
use std::sync::Arc;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

/// Tên quạt CPU ghi dưới cổng. Đặt biến môi trường CPU_FAN_NAME lúc build để ghi đúng loại quạt của máy mình.
const CPU_FAN_NAME: &str = match option_env!("CPU_FAN_NAME") { Some(n) => n, None => "Quạt tản nhiệt CPU" };
pub const SIZE: P = (1520.0, 880.0);
/// Trái, trên, phải, dưới.
pub type R = [f32; 4];
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Look { pub on: bool, pub hover: bool, pub down: bool, pub focus: bool, pub off: bool }

/// Khung nhìn main; cũng là phần phải vẽ lại khi main xoay.
pub const VIEW: R = [212.0, 88.0, 836.0, 612.0];
/// Các vùng có số liệu thay đổi mỗi giây.
pub const TITLE_AREA: R = [212.0, 14.0, 836.0, 88.0];
pub const LEFT_AREA: R = [0.0, 0.0, 200.0, 880.0];
pub const PORT_AREA: R = [212.0, 660.0, 836.0, 880.0];
pub const RIGHT_AREA: R = [848.0, 14.0, 1512.0, 880.0];
/// Các ô trong danh sách cổng quạt.
pub const PORTS: [R; 4] = [[232.0, 766.0, 378.0, 858.0], [378.0, 766.0, 524.0, 858.0], [524.0, 766.0, 670.0, 858.0], [670.0, 766.0, 816.0, 858.0]];

/// Nút bấm theo thứ tự phím Tab: góc nhìn, thứ hiện trên main, thiết bị, bật/dừng, chế độ quạt,
/// mở hoặc đóng bảng đường quạt, về mặc định, chọn cổng quạt CPU, năm điểm của đường quạt, hai thẻ CPU và VGA.
/// Thẻ được thêm ở cuối để số của các nút cũ không đổi; thứ tự phím Tab của chúng do cửa sổ xếp lại.
pub const ANGLE: usize = 0;
pub const SHOWN: usize = 4;
pub const DEVICE: usize = 6;
pub const POWER: usize = DEVICE + DEVS;
pub const MODE: usize = POWER + 1;
pub const EDIT: usize = MODE + 6;
pub const RESET: usize = EDIT + 1;
pub const PICK: usize = RESET + 1;
pub const POINT: usize = PICK + 1;
pub const TAB: usize = POINT + 5;
pub const COUNT: usize = TAB + 2;
/// Hai thẻ ở dòng đầu của bảng chế độ quạt.
const TABS: [R; 2] = [[904.0, 652.0, 1014.0, 682.0], [1018.0, 652.0, 1128.0, 682.0]];
/// Dòng đầu tiên của danh sách RAM, SSD và chiều cao một dòng.
const LIST: (f32, f32) = (368.0, 54.0);
const fn item(y: f32, h: f32) -> R { [0.0, y, 200.0, y + h] }
const fn device(i: usize) -> R { item(LIST.0 + i as f32 * LIST.1, LIST.1) }
const fn tile(i: f32) -> R { [856.0 + i * 640.0 / 6.0, 690.0, 856.0 + (i + 1.0) * 640.0 / 6.0, 790.0] }
const CONTROLS: [R; POINT] = [
    item(44.0, 38.0), item(82.0, 38.0), item(120.0, 38.0), item(158.0, 38.0), item(232.0, 38.0), item(270.0, 38.0),
    device(0), device(1), device(2), device(3), device(4), device(5), device(6), device(7),
    [428.0, 684.0, 620.0, 716.0],
    tile(0.0), tile(1.0), tile(2.0), tile(3.0), tile(4.0), tile(5.0),
    [1356.0, 652.0, 1496.0, 682.0], [1356.0, 99.0, 1496.0, 129.0],
    [676.0, 722.0, 824.0, 750.0],
];
/// Biểu đồ đường quạt: khung vẽ, khoảng nhiệt độ (°C) và mức quạt (%) mà nó hiện.
const PLOT: R = [900.0, 180.0, 1488.0, 548.0];
const PLOT_T: (f32, f32) = (38.0, 94.0);
/// Mức quạt mà biểu đồ hiện, khi mức thấp nhất của quạt là `floor`.
fn plot_d(floor: f32) -> (f32, f32) { (floor - 10.0, 102.0) }
/// Bấm cách một điểm không quá chừng này thì tính là bấm vào điểm đó.
const REACH: f32 = 20.0;
/// Chỗ của một điểm (nhiệt độ, mức quạt) trên biểu đồ, và ngược lại.
fn on_plot((t, d): Point, floor: f32) -> P {
    let (d0, d1) = plot_d(floor);
    (PLOT[0] + (t - PLOT_T.0) / (PLOT_T.1 - PLOT_T.0) * (PLOT[2] - PLOT[0]), PLOT[3] - (d - d0) / (d1 - d0) * (PLOT[3] - PLOT[1]))
}
pub fn from_plot((x, y): P, floor: f32) -> Point {
    let (d0, d1) = plot_d(floor);
    (PLOT_T.0 + (x - PLOT[0]) / (PLOT[2] - PLOT[0]) * (PLOT_T.1 - PLOT_T.0), d0 + (PLOT[3] - y) / (PLOT[3] - PLOT[1]) * (d1 - d0))
}
/// Góc nhìn sẵn: tên, xoay ngang, ngả, xoay tại chỗ.
pub const ANGLES: [(&str, f32, f32, f32); 4] = [("Nhìn thẳng", 0.0, 0.0, 0.0), ("Nhìn nghiêng", -26.0, 30.0, 0.0), ("Mặt sau", 180.0, 0.0, 0.0), ("Cổng sau", 0.0, 80.0, io::SPIN)];
pub const REAR: usize = 3;
/// Mở và đóng nắp laptop, ở chỗ hai nút chọn nhãn của main.
pub const LIDS: [(&str, f32); 2] = [("Mở nắp", laptop::OPEN), ("Đóng nắp", 0.0)];
const SIDE_HEADS: [(f32, &str); 3] = [(14.0, "Góc nhìn"), (202.0, ""), (338.0, "RAM và ổ đĩa đang cắm")];
/// Tên chế độ trong file `.mode`, tên hiện ra, biểu tượng.
pub const MODES: [(&str, &str, Icon); 6] = [("tudong", "Tự động", Icon::Auto), ("em", "Êm", Icon::Quiet), ("chuan", "Chuẩn", Icon::Standard), ("mat", "Mát", Icon::Cool), ("toida", "Tối đa", Icon::Full), ("tuychinh", "Tùy chỉnh", Icon::Custom)];
/// Các chế độ của quạt VGA, tên trong file `.gmode`.
pub const GPU_VIEW_MODES: [(&str, &str, Icon); 6] = [("card", "Theo card", Icon::Auto), ("em", "Êm", Icon::Quiet), ("chuan", "Chuẩn", Icon::Standard), ("mat", "Mát", Icon::Cool), ("toida", "Tối đa", Icon::Full), ("tuychinh", "Tùy chỉnh", Icon::Custom)];
/// Các chế độ của laptop MSI, tên trong file `.lmode`. Ô không có tên thì không hiện.
pub const LAPTOP_VIEW_MODES: [(&str, &str, Icon); 6] = [("may", "Theo máy", Icon::Auto), ("em", "Êm", Icon::Quiet), ("toida", "Tối đa", Icon::Full), ("", "", Icon::Auto), ("", "", Icon::Auto), ("", "", Icon::Auto)];
/// Các chế độ của ThinkPad: app tự đặt mức quạt theo nhiệt độ.
pub const THINKPAD_VIEW_MODES: [(&str, &str, Icon); 6] = [("may", "Theo máy", Icon::Auto), ("em", "Êm", Icon::Quiet), ("chuan", "Chuẩn", Icon::Standard), ("mat", "Mát", Icon::Cool), ("toida", "Tối đa", Icon::Full), ("tuychinh", "Tùy chỉnh", Icon::Custom)];
pub const THINKPAD_VGA_MODES: [(&str, &str, Icon); 6] = { let mut m = THINKPAD_VIEW_MODES; m[0].1 = "Như CPU"; m };
/// Thứ đang được trỏ vào: một dòng của danh sách RAM, SSD, hoặc một cổng quạt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hot { Dev(usize), Port(usize) }
/// Bảng thông số của thứ đang được trỏ vào.
const CARD: R = [612.0, 94.0, 830.0, 188.0];

const TEXT: u32 = 0xF0F0F0;
const MUTED: u32 = 0x9C9C9C;
const FAINT: u32 = 0x4A4A4A;
const SIDE: u32 = 0x191919;

/// Từ mức này nhiệt độ được tô đỏ.
fn limit(name: &str) -> f32 {
    if ["CPU", "Nhân CPU", "VGA"].contains(&name) { 85.0 } else if name.starts_with("SSD") || name.starts_with("RAM") { 70.0 } else if name.starts_with("Ổ") { 60.0 } else { 80.0 }
}

pub struct State {
    pub status: Option<Status>,
    pub live: Live,
    /// Nhiệt độ và tuổi thọ của từng ổ, cùng thứ tự với `devices.disks`.
    pub health: Vec<SsdHealth>,
    pub info: Info,
    pub devices: Devices,
    pub machine: Machine,
    /// Laptop Lenovo app biết chỉnh: chế độ thứ ba là hiệu năng, không phải quạt tối đa.
    pub lenovo: bool,
    /// ThinkPad app biết chỉnh: có đủ sáu chế độ và đường quạt.
    pub thinkpad: bool,
    /// Vị trí các thứ trên hình dự phòng; None là đang dùng ảnh main có sẵn.
    pub spots: Option<Spots>,
    pub io: Arc<Ports>,
    /// Chế độ, đường quạt, mức thấp nhất của quạt CPU và quạt VGA; thẻ đang xem là quạt nào.
    pub fans: [FanSet; 5],
    pub tab: usize,
    /// Đang chờ fand bật hoặc dừng.
    pub busy: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Xoay tại chỗ, khác 0 khi đang xem mặt cổng sau.
    pub spin: f32,
    /// Đang xem theo kiểu mặt cổng sau: kéo ngang thì main xoay như đĩa.
    pub disc: bool,
    pub zoom: f32,
    /// Nắp laptop đang mở bao nhiêu độ.
    pub lid: f32,
    pub rotor: f32,
    /// Vệt mờ chuyển động của cánh quạt (độ), xem `Look::blur`.
    pub blur: f32,
    /// Từng dòng RAM, SSD: 0 là đã rút, 1 là đang cắm, ở giữa là đang trượt.
    pub plugged: [f32; DEVS],
    pub looks: [Look; COUNT],
    /// Main đang hiện nhiệt độ (0) hay tên cổng (1).
    pub shown: usize,
    pub hot: Option<Hot>,
    /// Bảng sửa đường quạt của thẻ đang xem có đang mở không, điểm đang được trỏ hoặc kéo.
    pub editing: bool,
    pub knob: Option<usize>,
}

/// Một số đo nhiệt: tên, giá trị, chỗ gắn nhãn trên hình (mm), dòng RAM hoặc SSD tương ứng, có ở mặt sau main không.
pub struct Temp { pub name: String, pub value: f32, at: Option<[f32; 3]>, row: Option<usize>, back: bool }
/// Một ô trong danh sách cổng quạt.
pub struct Port { name: String, what: String, value: String, live: bool }

/// Các phông chữ: tiêu đề, đầu mục lớn, đầu mục nhỏ, chữ thường, chữ nhỏ, nhãn trên main.
pub struct Fonts([HFONT; 6]);
const TITLE: usize = 0;
const HEAD: usize = 1;
const NAME: usize = 2;
const BODY: usize = 3;
const SMALL: usize = 4;
const TAG: usize = 5;
impl Fonts {
    pub fn new(k: f32) -> Self {
        let font = |px: f32, name: &str| unsafe { CreateFontW(-(px * k).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(name).as_ptr()) };
        Self([font(31.0, "Segoe UI Semibold"), font(22.0, "Segoe UI"), font(19.0, "Bahnschrift SemiBold"), font(14.5, "Segoe UI"), font(12.5, "Segoe UI"), font(12.0, "Segoe UI Semibold")])
    }
}
impl Drop for Fonts {
    fn drop(&mut self) { for f in self.0 { unsafe { DeleteObject(f) }; } }
}
/// Hình main và các ảnh dán lên nó.
pub struct Art { pub model: Model, pub tex: Vec<Texture> }
impl Art {
    pub fn new(d: &Devices, m: &Machine) -> (Self, Option<Spots>) {
        if m.laptop { return (Self { model: if m.cyborg { crate::cyborg::build() } else { laptop::build() }, tex: vec![] }, None) }
        if !m.photo {
            let (model, spots) = generic::build(&m.shape);
            return (Self { model, tex: vec![] }, Some(spots));
        }
        let tex = board::textures();
        let name = |dev: u8| m.rows.iter().find(|r| r.dev == Some(dev)).and_then(|r| match r.item { Item::Disk(i) => d.disks.get(i), _ => None }).map_or("M.2 SSD".into(), |s| s.model.to_uppercase());
        let model = board::build([&name(2), &name(crate::back::SECOND)], &tex);
        (Self { model, tex: tex.into() }, None)
    }
}

struct Words<'a> { dc: HDC, k: f32, fonts: &'a Fonts }
impl Words<'_> {
    /// Viết một dòng, canh giữa theo chiều cao của `r`.
    fn put(&self, r: R, font: usize, color: u32, align: DRAW_TEXT_FORMAT, s: &str) {
        let [left, top, right, bottom] = r.map(|v| (v * self.k).round() as i32);
        let mut r = RECT { left, top, right, bottom };
        unsafe {
            if RectVisible(self.dc, &r) == 0 { return }
            SelectObject(self.dc, self.fonts.0[font]);
            SetTextColor(self.dc, (color & 0xFF) << 16 | color & 0xFF00 | color >> 16);
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
    }
    /// Nhãn bên trái, giá trị bên phải.
    fn pair(&self, r: R, label: &str, value: &str, color: u32) {
        self.put(r, BODY, 0xC4C4C4, DT_LEFT, label);
        self.put(r, BODY, color, DT_RIGHT, value);
    }
}

fn value(v: f32, digits: usize, unit: &str) -> String {
    if v.is_finite() { format!("{v:.digits$} {unit}") } else { "--".into() }
}
fn inside(p: P, poly: &[P]) -> bool {
    (0..poly.len()).filter(|&i| {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        (a.1 <= p.1) != (b.1 <= p.1) && p.0 < a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1)
    }).count() % 2 == 1
}
fn fill(f: &mut Frame, k: f32, r: R, color: u32, alpha: f32) {
    let r = r.map(|v| (v * k).round());
    f.poly(&rect(r[0], r[1], r[2], r[3]), color, alpha);
}
/// Viền mảnh nằm trong khung.
fn frame(f: &mut Frame, k: f32, r: R, color: u32, alpha: f32) {
    let ([l, t, r, b], w) = (r.map(|v| (v * k).round()), k.round().max(1.0));
    for e in [[l, t, r, t + w], [l, b - w, r, b], [l, t + w, l + w, b - w], [r - w, t + w, r, b - w]] { f.poly(&rect(e[0], e[1], e[2], e[3]), color, alpha) }
}
/// Năm vạch chéo, góc trái dưới ở (x, y).
fn slashes(f: &mut Frame, k: f32, x: f32, y: f32, h: f32, n: usize, color: u32) {
    for i in 0..n {
        let x = x + i as f32 * h * 0.72;
        f.poly(&[(x, y - h), (x + h * 0.5, y - h), (x + h * 1.25, y), (x + h * 0.75, y)].map(|p| (p.0 * k, p.1 * k)), color, 1.0);
    }
}
/// Vòng sáng quanh nút đang được chọn bằng bàn phím.
fn focus(f: &mut Frame, k: f32, r: R) { frame(f, k, [r[0] + 3.0, r[1] + 3.0, r[2] - 3.0, r[3] - 3.0], TEXT, 0.9) }

/// Một dòng số đo: nhãn, giá trị, màu, phần đầy của thanh mức (nếu có thanh).
type Reading = (String, String, u32, Option<f32>);
/// Một mục số đo: trái, phải, trên, tên, các dòng.
type Section = (f32, f32, f32, &'static str, Vec<Reading>);

impl State {
    /// Góc nhìn có sẵn số `i`: tên, xoay ngang, ngả, xoay tại chỗ, góc mở nắp laptop.
    pub fn angle(&self, i: usize) -> (&'static str, f32, f32, f32, f32) {
        if self.machine.laptop { let (name, spin, pitch, lid) = laptop::ANGLES[i]; return (name, 0.0, pitch, spin, lid) }
        let (name, yaw, pitch, spin) = ANGLES[i];
        (name, yaw, pitch, spin, 0.0)
    }
    /// Quạt của thẻ đang xem.
    pub fn fan(&self) -> &FanSet { &self.fans[self.which()] }
    pub fn custom(&self) -> bool { self.fan().custom(self.which()) }
    /// Loại quạt của một thẻ: trên laptop thì thẻ đầu là quạt của máy.
    pub fn kind(&self, tab: usize) -> usize { if tab != CPU && self.machine.laptop && self.thinkpad { THINKPAD_VGA } else if tab == CPU && self.machine.laptop { if self.thinkpad { THINKPAD } else { LAPTOP } } else { tab } }
    fn on_thinkpad(&self) -> bool { matches!(self.which(), THINKPAD | THINKPAD_VGA) }
    pub fn which(&self) -> usize { self.kind(self.tab) }
    /// Tên chế độ hiện ra.
    pub fn mode_name(&self, which: usize, i: usize) -> &'static str { if which == LAPTOP && self.lenovo && i == 2 { "Hiệu năng" } else { KINDS[which].modes[i].1 } }
    fn lap(&self) -> Lap { self.status.as_ref().map_or(Lap::None, |s| s.lap) }
    /// Sáu nút chế độ có bấm được không: quạt VGA chỉ chỉnh được khi fand đang chạy và card cho phép.
    fn ready(&self) -> bool { match self.which() { CPU => true, LAPTOP | THINKPAD | THINKPAD_VGA => laptop_ready(self.status.as_ref()), _ => vga_ready(self.status.as_ref()) } }
    pub fn enabled(&self, i: usize) -> bool { !(MODE..EDIT).contains(&i) || self.ready() }
    /// Ô chế độ được tô: không chỉnh được thì card đang tự lo, dù file có ghi gì.
    fn chosen(&self) -> usize { if self.ready() { self.fan().mode } else { 0 } }
    /// App có đang chỉnh quạt VGA không.
    fn drives_vga(&self) -> bool { self.status.as_ref().is_some_and(|s| s.gpu == Gpu::On) }
    fn drives_cpu(&self) -> bool { self.status.as_ref().is_some_and(|s| matches!(s.duty, Duty::On | Duty::Test) || matches!(s.lap, Lap::On | Lap::Hot)) }
    /// Chỗ của một nút; các điểm của đường quạt đổi chỗ khi được kéo.
    pub fn control(&self, i: usize) -> R {
        if i < POINT { return CONTROLS[i] }
        if i >= TAB { return TABS[i - TAB] }
        let (x, y) = on_plot(self.fan().curve[i - POINT], self.fan().floor);
        [x - 13.0, y - 13.0, x + 13.0, y + 13.0]
    }
    /// Nút có đang hiện không.
    pub fn has_control(&self, i: usize) -> bool {
        match i {
            DEVICE..POWER => self.row(i - DEVICE).is_some_and(|r| r.filled && r.dev.is_some()),
            REAR => self.machine.photo || self.machine.laptop,
            i if (MODE..EDIT).contains(&i) => !KINDS[self.which()].modes[i - MODE].0.is_empty(),
            EDIT => self.custom() && self.ready(),
            PICK => self.status.as_ref().is_some_and(|s| !self.machine.own && s.duty != Duty::ReadOnly && s.fans.iter().any(|f| f.writable)),
            TAB.. => true,
            RESET.. => self.editing,
            _ => true,
        }
    }
    fn row(&self, i: usize) -> Option<&Row> { self.machine.rows.get(i) }
    /// Điểm của đường quạt gần con trỏ nhất. `p` tính bằng điểm ảnh logic.
    pub fn knob_at(&self, p: P) -> Option<usize> {
        if !self.editing { return None }
        let far = |i: &usize| { let q = on_plot(self.fan().curve[*i], self.fan().floor); (q.0 - p.0).hypot(q.1 - p.1) };
        (0..self.fan().curve.len()).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) <= REACH)
    }
    /// Mọi nhiệt độ đo được. Main trong ảnh thì hiện đủ dòng; máy khác thì bỏ dòng nào không có số.
    pub fn temperatures(&self) -> Vec<Temp> {
        let g = |f: fn(&Status) -> f32| self.status.as_ref().map_or(f32::NAN, f);
        let lift = self.plate().0;
        let at = |p: P, z: f32| { let q = mm(p); [q.0, q.1, z] };
        let (socket, vrm, chipset, system, pcie) = match &self.spots {
            None => (at((591.0, 515.0), 6.0), at((392.0, 400.0), 36.0), at((664.0, 600.0), 12.0 + lift), at((728.0, 560.0), 0.0), at((590.0, 726.0), 11.0)),
            Some(s) => { let v = |(p, z): (P, f32)| [p.0, p.1, z]; (v(((s.cpu.0.0, s.cpu.0.1 + 26.0), s.cpu.1)), v(s.vrm), v(s.chipset), v(((s.chipset.0.0, s.chipset.0.1 - 26.0), 0.0)), v(s.pcie)) }
        };
        let temp = |name: &str, value: f32, at: Option<[f32; 3]>| Temp { name: name.into(), value, at, row: None, back: false };
        let mut v = vec![temp("CPU", g(|s| s.cpu), None), temp("VGA", self.live.gpu_temp, None), temp("Nhân CPU", g(|s| s.ccd), None), temp("Đế CPU", g(|s| s.socket), Some(socket)),
            temp("VRM", g(|s| s.vrm), Some(vrm)), temp("Chipset", g(|s| s.chipset), Some(chipset)), temp("Main", g(|s| s.system), Some(system)), temp("Khe PCIe", g(|s| s.pcie), Some(pcie))];
        let filled: Vec<bool> = self.devices.slots.iter().map(|s| s.ram.is_some()).collect();
        let ram = ram_temps(&filled, self.status.as_ref().map_or(&[], |s| &s.ram));
        for disks in [true, false] {
            for (i, r) in self.machine.rows.iter().enumerate() {
                let value = match r.item { Item::Disk(d) if disks => self.health.get(d).map_or(f32::NAN, |h| h.temp), Item::Ram(s) if !disks => ram.get(s).copied().unwrap_or(f32::NAN), _ => continue };
                if r.filled { v.push(Temp { name: r.name.clone(), value, at: self.place(i).map(|p| p.tag), row: Some(i), back: r.back }) }
            }
        }
        // Hình laptop không cho biết linh kiện nào nằm ở đâu.
        if self.machine.laptop { for t in &mut v { t.at = None } }
        if !self.machine.own { let mut i = 0; v.retain(|t| { i += 1; i <= 2 || t.value.is_finite() }) }
        v
    }
    /// Chỗ của dòng RAM hoặc SSD này trên hình.
    fn place(&self, i: usize) -> Option<Place> {
        let r = self.row(i)?;
        let dev = r.dev?;
        let Some(s) = &self.spots else { return on_photo(dev, self.plugged[i] > 0.5) };
        let spot = match r.item { Item::Ram(n) => s.ram.get(n)?, Item::Disk(_) => s.m2.get((dev as usize).checked_sub(s.ram.len())?)? };
        let at = [spot.at.0, spot.at.1, spot.z];
        Some(Place { tag: at, spot: at, base: spot.base, low: 0.0, high: if self.plugged[i] > 0.5 { spot.top } else { 9.0 } })
    }
    fn groups(&self) -> Vec<Section> {
        let (l, s, own) = (&self.live, self.status.as_ref(), self.machine.own);
        let g = |f: fn(&Status) -> f32| s.map_or(f32::NAN, f);
        let row = |name: &str, v: String| (name.to_string(), v, TEXT, None);
        let bar = |name: &str, v: f32, unit: &str, top: f32| (name.to_string(), value(v, 0, unit), TEXT, Some(v / top));
        let mut clocks = vec![bar("CPU", l.cpu_mhz, "MHz", 5050.0), bar("VGA", l.gpu_mhz, "MHz", if own { 1300.0 } else { 3000.0 }), row("Bộ nhớ VGA", value(l.vram_mhz, 0, "MHz"))];
        // Nhiều nhân thì gộp lại, hiện nhân nhanh nhất của mỗi nhóm.
        let each = l.cores.len().div_ceil(8).max(1);
        clocks.extend(l.cores.chunks(each).enumerate().map(|(i, c)| {
            let (a, b) = (i * each + 1, i * each + c.len());
            row(&if a == b { format!("Nhân {a}") } else { format!("Nhân {a}-{b}") }, value(c.iter().copied().fold(f32::NAN, f32::max), 0, "MHz"))
        }));
        let mut temps = self.temperatures();
        // Bảng chỉ đủ 11 dòng: nhiều RAM và ổ đĩa quá thì nhường chỗ cho chúng.
        for name in ["Khe PCIe", "Đế CPU", "Nhân CPU", "Main", "VRM", "Chipset"] { if temps.len() > 11 { temps.retain(|t| t.name != name) } }
        temps.truncate(11);
        let heat = temps.iter().enumerate().map(|(i, t)| {
            (t.name.clone(), value(t.value, 0, "°C"), if t.value >= limit(&t.name) { HOT } else { TEXT }, (i < 2).then_some(t.value / 95.0))
        }).collect();
        let mut usage = vec![row("CPU", value(l.cpu_load, 0, "%")), row("VGA", value(l.gpu_load, 0, "%")), row("RAM", value(l.ram, 0, "%")), row("Ổ Windows", value(l.disk, 0, "%"))];
        if let Some(i) = self.health.iter().position(|h| h.life.is_finite()) { usage.push(row("Tuổi thọ SSD", value(self.health[i].life, 0, "%"))) }
        let mut fans = vec![row("CPU", value(g(|s| s.fan), 0, "%")), row("VGA", value(l.gpu_fan, 0, "%"))];
        if own { fans.extend([row("Chipset", value(g(|s| s.chipset_rpm), 0, "RPM")), row("PUMP_FAN1", value(g(|s| s.pump_rpm), 0, "RPM")), row("SYS_FAN1", value(g(|s| s.sysfan_rpm), 0, "RPM"))]) }
        else { fans.extend(self.fans().iter().take(3).map(|(_, f)| row(&f.name, value(f.rpm, 0, "RPM")))) }
        let mut all = vec![
            (856.0, 1158.0, 140.0, "Xung nhịp", clocks),
            (1194.0, 1496.0, 140.0, "Nhiệt độ", heat),
            (856.0, 1046.0, 470.0, "Sử dụng", usage),
            (1078.0, 1272.0, 470.0, "Quạt", fans),
            (1304.0, 1496.0, 470.0, "Điện áp", vec![row("Nhân CPU", value(g(|s| s.vcore), 3, "V")), row("+12V", value(g(|s| s.v12), 2, "V")), row("+5V", value(g(|s| s.v5), 2, "V")), row("+3.3V", value(g(|s| s.v33), 2, "V"))]),
        ];
        // Máy khác: số nào không đo được thì không hiện.
        if !own {
            for a in &mut all { a.4.retain(|r| r.1 != "--") }
            all.retain(|a| !a.4.is_empty());
        }
        all
    }
    /// Các cổng quạt đọc được trên máy này: cổng đang chỉnh trước, rồi cổng có quạt quay, rồi các cổng khác.
    fn fans(&self) -> Vec<(usize, &crate::status::Fan)> {
        let Some(s) = &self.status else { return vec![] };
        let mut v: Vec<_> = s.fans.iter().enumerate().collect();
        v.sort_by_key(|(i, f)| (s.channel != Some(*i), f.rpm.is_nan() || f.rpm <= 0.0));
        v
    }
    pub fn ports(&self) -> Vec<Port> {
        let s = self.status.as_ref();
        let port = |name: &str, what: &str, value: String, live: bool| Port { name: name.into(), what: what.into(), value, live };
        if !self.machine.own {
            return self.fans().iter().take(PORTS.len()).map(|(i, f)| {
                let cpu = s.is_some_and(|s| s.channel == Some(*i));
                let what = if cpu { "Quạt CPU, app chỉnh" } else if f.rpm > 0.0 { "Có quạt" } else { "Trống hoặc không báo" };
                port(&f.name, what, if cpu && !(f.rpm > 0.0) { value(f.duty, 0, "%") } else { value(f.rpm, 0, "RPM") }, cpu || f.rpm > 0.0)
            }).collect();
        }
        let other = |name: &str, f: fn(&Status) -> f32| match s.map(f) {
            Some(r) if r > 0.0 => port(name, "Có quạt", value(r, 0, "RPM"), true),
            Some(_) => port(name, "Trống", "0 RPM".into(), false),
            None => port(name, "Chưa đọc được", "--".into(), false),
        };
        vec![port("CPU_FAN1", CPU_FAN_NAME, value(s.map_or(f32::NAN, |s| s.fan), 0, "%"), true), port("Quạt chipset", "Gắn sẵn trên main", value(s.map_or(f32::NAN, |s| s.chipset_rpm), 0, "RPM"), true),
            other("PUMP_FAN1", |s| s.pump_rpm), other("SYS_FAN1", |s| s.sysfan_rpm)]
    }
    /// Thông số ngắn của RAM, SSD: một dòng dưới tên.
    fn brief(&self, r: &Row) -> String {
        match r.item {
            Item::Ram(i) => self.devices.slots.get(i).map_or(String::new(), |s| s.ram.as_ref().map_or(format!("Trống, {}", s.label), |m| format!("{} GB, {}", m.gb, s.label))),
            Item::Disk(i) => self.devices.disks.get(i).map_or(String::new(), |d| {
                let t = self.health.get(i).map_or(f32::NAN, |h| h.temp);
                let size = if d.gb >= 1000 { format!("{} TB", (d.gb as f32 / 100.0).round() / 10.0) } else { format!("{} GB", d.gb) };
                if t.is_finite() { format!("{size}, {t:.0} °C") } else { size }
            }),
        }
    }
    /// Các dòng trong bảng thông số của thứ đang được trỏ vào.
    fn card(&self, hot: Hot) -> Vec<String> {
        let row = match hot {
            Hot::Dev(i) => match self.row(i) { Some(r) => r, None => return vec![] },
            Hot::Port(i) => return self.ports().into_iter().nth(i).map_or(vec![], |p| vec![p.name, p.what, p.value]),
        };
        match row.item {
            Item::Ram(i) => self.devices.slots.get(i).map_or(vec![], |s| s.ram.as_ref().map_or_else(|| vec![format!("Khe {}", s.label), "Chưa cắm RAM".into()], |r| ram_lines(&row.name, r))),
            Item::Disk(i) => self.devices.disks.get(i).map_or(vec![], |d| {
                let mut v = vec![self.machine.socket(row).map_or(row.name.clone(), |s| format!("{} ở khe {s}", row.name)), d.model.clone(), format!("{} GB", d.gb)];
                if d.used >= 0.0 { v[2] += &format!(", đã dùng {:.0}%", d.used) }
                if let Some(h) = self.health.get(i).filter(|h| h.temp.is_finite()) { v.push(format!("{:.0} °C{}", h.temp, if h.life.is_finite() { format!(", tuổi thọ còn {:.0}%", h.life) } else { String::new() })) }
                v
            }),
        }
    }
    /// Điểm trên main ứng với thứ đang được trỏ vào.
    fn spot(&self, hot: Hot) -> Option<[f32; 3]> {
        let at = |p: P, z: f32| { let q = mm(p); [q.0, q.1, z] };
        match hot {
            Hot::Dev(i) => self.place(i).map(|p| p.spot),
            Hot::Port(i) if self.machine.own => [at((872.0, 200.0), 6.0), at((636.0, 640.0), 12.0 + self.plate().0), at((902.0, 200.0), 6.0), at((770.0, 685.0), 6.0)].get(i).copied(),
            // Máy khác: không biết chân cắm nằm ở đâu trên main.
            Hot::Port(_) => None,
        }
    }
    /// Tấm EDGE: đang nhấc cao bao nhiêu (mm) và đục bao nhiêu. Nhìn thẳng thì trong hơn, vì nó che đúng trên SSD.
    fn plate(&self) -> (f32, f32) {
        if !self.machine.photo { return (0.0, 1.0) }
        let open = self.machine.rows.iter().zip(self.plugged).find(|(r, _)| r.dev == Some(2)).map_or(0.0, |(_, p)| p);
        let facing = self.yaw.to_radians().cos() * self.pitch.to_radians().cos();
        let clear = 0.42 + 0.5 * ((1.0 - facing) * 5.0).clamp(0.0, 1.0);
        (PLATE_LIFT * open, 1.0 - open * (1.0 - clear))
    }

    /// Camera tự thu phóng để main nằm gọn trong khung ở mọi góc xoay.
    pub fn camera(&self, k: f32) -> Camera {
        const HULL: [[f32; 3]; 10] = [[0.0, 160.0, -1.6], [-9.0, -7.0, -2.0], [170.0, 0.0, -1.6], [170.0, 160.0, -1.6], [-9.0, 150.0, -2.0], [-5.5, -7.0, 44.0], [-5.5, 150.0, 44.0], [152.0, 11.0, 34.0], [152.0, 134.0, 34.0], [120.0, 146.0, 46.0]];
        let flat = Camera::new(self.yaw, self.pitch, (0.0, 0.0), 1.0).spun(self.spin);
        let hull: Vec<[f32; 3]> = match &self.spots {
            _ if self.machine.laptop => laptop::hull(self.lid),
            None => HULL.to_vec(),
            Some(s) => { let [x0, y0, x1, y1] = s.hull; [-6.0, 42.0].into_iter().flat_map(|z| rect(x0 - 3.0, y0, x1 + 1.0, y1).map(|p| [p.0, p.1, z])).collect() }
        };
        let b = hull.iter().map(|p| flat.project(*p)).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        let [l, t, r, d] = [VIEW[0] + 10.0, VIEW[1] + 6.0, VIEW[2] - 10.0, VIEW[3] - 8.0].map(|v| v * k);
        let scale = ((r - l) / (b[2] - b[0])).min((d - t) / (b[3] - b[1])) * self.zoom;
        Camera::new(self.yaw, self.pitch, ((l + r - (b[0] + b[2]) * scale) / 2.0, (t + d - (b[1] + b[3]) * scale) / 2.0), scale).spun(self.spin)
    }
    /// Có thấy cánh quạt chipset không: hình dự phòng không có, và mặt sau thì không thấy.
    pub fn shows_rotor(&self, k: f32) -> bool { self.machine.photo && !self.camera(k).behind() }
    /// Đang nhìn vào mặt cổng sau đủ thẳng để chỉ từng cổng.
    pub fn rear(&self) -> bool { self.machine.photo && (self.spin - io::SPIN).abs() < 25.0 && self.pitch > 55.0 && self.yaw.abs() < 25.0 }
    /// RAM hoặc SSD nằm dưới con trỏ. `p` là điểm ảnh thật tính từ góc giao diện.
    pub fn device_at(&self, p: P, k: f32) -> Option<usize> {
        if self.rear() { return None }
        let cam = self.camera(k);
        let (lift, _) = self.plate();
        let mut boxes: Vec<(usize, [P; 4], f32, f32)> = vec![];
        for i in 0..self.machine.rows.len() {
            let (Some(r), Some(q)) = (self.row(i), self.place(i)) else { continue };
            if r.back != cam.behind() { continue }
            // SSD mặt trước của ảnh có sẵn còn bấm được qua tấm EDGE đang nhấc lên trên nó.
            if self.machine.photo && r.dev == Some(2) { boxes.push((i, q.base, 7.0 + lift, 12.0 + lift)) }
            boxes.push((i, q.base, q.low, q.high));
        }
        // Độ gần của mặt bên dưới con trỏ, tính từ ba đỉnh của mặt đó.
        let depth = |q: [V; 4]| {
            if !inside(p, &q.map(|v| (v.0, v.1))) { return None }
            let [o, a, b, _] = q;
            let (ax, ay, bx, by, px, py) = (a.0 - o.0, a.1 - o.1, b.0 - o.0, b.1 - o.1, p.0 - o.0, p.1 - o.1);
            let d = ax * by - ay * bx;
            Some(o.2 + ((px * by - py * bx) * (a.2 - o.2) + (ax * py - ay * px) * (b.2 - o.2)) / if d.abs() < 1e-6 { return None } else { d })
        };
        let near = |(_, base, z0, z1): &(usize, [P; 4], f32, f32)| {
            let at = |q: P, z: f32| cam.project([q.0, q.1, z]);
            let sides = (0..4).filter_map(|i| { let (a, b) = (base[i], base[(i + 1) % 4]); depth([at(a, *z0), at(b, *z0), at(b, *z1), at(a, *z1)]) });
            sides.chain(depth(base.map(|q| at(q, *z1)))).chain(depth(base.map(|q| at(q, *z0)))).reduce(f32::max)
        };
        boxes.iter().filter_map(|b| Some((b.0, near(b)?))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }
    /// Khung bao của cánh quạt chipset, để chỉ vẽ lại chỗ đó.
    pub fn rotor_bounds(&self, k: f32) -> R {
        let (cam, z) = (self.camera(k), 11.0 + self.plate().0);
        let b = circle(ROTOR, ROTOR_RADIUS, 16).iter().map(|p| cam.project([p.0, p.1, z])).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        [b[0] - 3.0, b[1] - 3.0, b[2] + 3.0, b[3] + 3.0]
    }
    /// Các nhãn đang hiện, trừ những cái bị bảng thông số che.
    fn tags(&self, k: f32) -> Vec<(String, bool, R)> {
        let mut v: Vec<(String, bool, R)> = vec![];
        for mut t in self.all_tags(k) {
            // Nhãn nào đè lên nhãn trước thì dời xuống dưới nhãn đó.
            for _ in 0..4 {
                let r = t.2;
                let Some(low) = v.iter().map(|o| o.2).find(|o| r[0] < o[2] && r[2] > o[0] && r[1] < o[3] && r[3] > o[1]).map(|o| o[3]) else { break };
                t.2 = [r[0], low + 2.0, r[2], low + 2.0 + r[3] - r[1]];
            }
            v.push(t);
        }
        // Phóng to thì nhiều nhãn ra khỏi khung nhìn: bỏ chúng đi.
        v.retain(|(.., r)| r[0] >= VIEW[0] && r[1] >= VIEW[1] && r[2] <= VIEW[2] && r[3] <= VIEW[3]);
        if self.hot.is_some() { v.retain(|(.., r)| r[2] < CARD[0] - 4.0 || r[0] > CARD[2] || r[3] < CARD[1] || r[1] > CARD[3] + 4.0) }
        v
    }
    /// Nhãn gắn trên main: chữ, có nóng không, khung.
    fn all_tags(&self, k: f32) -> Vec<(String, bool, R)> {
        let cam = self.camera(k);
        let place = |p: P, z: f32, wide: f32| {
            let v = cam.project([p.0, p.1, z]);
            let (x, y) = ((v.0 / k).round(), (v.1 / k).round());
            [x - wide / 2.0, y - 9.5, x + wide / 2.0, y + 9.5]
        };
        if self.rear() { return vec![] }
        let wide = |s: &str, each: f32, pad: f32| pad + each * s.chars().count() as f32;
        if self.shown == 0 {
            return self.temperatures().iter().filter(|t| t.back == cam.behind() && t.value.is_finite()).filter_map(|t| {
                let [x, y, z] = t.at?;
                if t.row.is_some_and(|i| self.plugged[i] < 0.5) { return None }
                let s = format!("{} {:.0}°", t.name, t.value);
                let w = wide(&s, 6.4, 14.0);
                Some((s, t.value >= limit(&t.name), place((x, y), z, w)))
            }).collect();
        }
        if self.machine.own { return SOCKETS.iter().filter(|s| (s.2 < 0.0) == cam.behind()).map(|(name, p, z)| (name.to_string(), false, place(mm(*p), *z, wide(name, 7.4, 12.0)))).collect() }
        // Máy khác: chỉ ghi tên những khe mà BIOS khai.
        self.machine.rows.iter().enumerate().filter(|(_, r)| r.back == cam.behind()).filter_map(|(i, r)| {
            let [x, y, z] = self.place(i)?.tag;
            let s = match r.item { Item::Ram(n) => self.devices.slots.get(n)?.label.clone(), _ => r.name.clone() };
            let w = wide(&s, 7.4, 12.0);
            Some((s, false, place((x, y), z, w)))
        }).collect()
    }
    /// Khung chữ chỉ vào các cổng ở mặt sau: khung, tiêu đề, các dòng (chữ, có đang cắm không), cổng mà nó chỉ vào.
    fn callouts(&self, k: f32) -> Vec<(R, &'static str, Vec<(String, bool)>, usize)> {
        if !self.rear() { return vec![] }
        let [_, top, _, bottom] = io::bounds(&self.camera(k)).map(|v| v / k);
        let say = |i: usize| match io::plug(i, &self.io) { Plug::On(s) => (s, true), Plug::Off(s) => (s.to_string(), false), Plug::Unknown => ("Không đọc được".into(), false) };
        let center = |i: usize| { let o = io::outline(i, &self.camera(k)); o.iter().map(|p| p.0).sum::<f32>() / o.len() as f32 / k };
        let up = (top - 112.0).max(VIEW[1] + 6.0);
        let down = (bottom + 26.0).min(VIEW[3] - 90.0);
        let fit = |x: f32, w: f32, y: f32, h: f32| { let x = (x - w / 2.0).clamp(VIEW[0] + 8.0, VIEW[2] - 8.0 - w); [x, y, x + w, y + h] };
        let own = self.machine.own;
        let mut hdmi = vec![say(0)];
        // Màn hình cắm vào card rời thì nói rõ, để khỏi tưởng app đọc sai.
        if !hdmi[0].1 && self.io.displays.iter().any(|d| !d.integrated) { hdmi.push(("Màn hình cắm ở card VGA".into(), false)) }
        let audio = (3..6).map(|i| { let (s, on) = say(i); (format!("{}: {}", io::SOCKETS[i].name, s.to_lowercase()), on) }).collect();
        vec![
            (fit(center(1) - 50.0, 124.0, up, 48.0), if own { io::SOCKETS[1].name } else { "LAN" }, vec![say(1)], 1),
            (fit(center(2) + 40.0, 124.0, up, 48.0), if own { io::SOCKETS[2].name } else { "Wi-Fi" }, vec![say(2)], 2),
            (fit(center(0), 178.0, down, 28.0 + 20.0 * hdmi.len() as f32), io::SOCKETS[0].name, hdmi, 0),
            (fit(center(4), 150.0, down, 88.0), "Âm thanh", audio, 5),
        ]
    }

    fn shapes(&self, f: &mut Frame, k: f32, art: &Art) {
        let sees = |f: &Frame, r: R| f.sees(r[0] * k, r[1] * k, r[2] * k, r[3] * k);
        // Nền phủ cả phần thừa của cửa sổ; cột trái kéo hết chiều cao.
        let edge = (200.0 * k).round() as i32;
        f.each(|x, _| if x < edge { SIDE } else { BG });
        if sees(f, VIEW) {
            self.board(f, k, art);
            for (_, hot, r) in self.tags(k) {
                fill(f, k, r, 0x0A0A0A, 0.82);
                frame(f, k, r, if hot { HOT } else { 0x7A7A7A }, 0.8);
            }
            let calls = self.callouts(k);
            if !calls.is_empty() {
                f.clip(VIEW[0] * k, VIEW[1] * k, VIEW[2] * k, VIEW[3] * k);
                let cam = self.camera(k);
                for i in 0..io::SOCKETS.len() {
                    let on = matches!(io::plug(i, &self.io), Plug::On(_));
                    let mut o = io::outline(i, &cam);
                    if on { f.poly(&o, HOT, 0.16) }
                    o.push(o[0]);
                    f.line(&o, if on { 2.4 } else { 1.2 } * k, if on { HOT } else { 0x3A3A3A }, if on { 1.0 } else { 0.7 });
                }
                for (r, _, lines, i) in &calls {
                    let on = lines.iter().any(|l| l.1);
                    let o = io::outline(*i, &cam);
                    let x = o.iter().map(|p| p.0).sum::<f32>() / o.len() as f32;
                    let above = r[1] * k < o[0].1;
                    let edge = o.iter().map(|p| p.1).fold(if above { f32::MAX } else { f32::MIN }, if above { f32::min } else { f32::max });
                    let y = if above { r[3] } else { r[1] } * k;
                    let from = x.clamp((r[0] + 12.0) * k, (r[2] - 12.0) * k);
                    f.line(&[(from, y), (from, y + (edge - y).signum() * 8.0 * k), (x, edge)], 1.3 * k, if on { RED } else { 0x8A8A8A }, 1.0);
                    fill(f, k, *r, 0x0C0C0C, 0.94);
                    frame(f, k, *r, FAINT, 1.0);
                    fill(f, k, [r[0], r[1], r[0] + 3.0, r[3]], if on { RED } else { 0x6A6A6A }, 1.0);
                }
                f.unclip();
            }
            if let Some(i) = self.hot {
                if let Some(p) = self.spot(i).filter(|_| !self.rear()) {
                    let (x, y, _) = self.camera(k).project(p);
                    f.clip(VIEW[0] * k, VIEW[1] * k, VIEW[2] * k, VIEW[3] * k);
                    f.line(&[(x, y), ((CARD[0] - 14.0) * k, (CARD[1] + 14.0) * k), (CARD[0] * k, (CARD[1] + 14.0) * k)], 1.3 * k, RED, 1.0);
                    f.poly(&circle((x, y), 3.5 * k, 16), RED, 1.0);
                    f.unclip();
                }
                fill(f, k, CARD, 0x0C0C0C, 0.94);
                frame(f, k, CARD, FAINT, 1.0);
                fill(f, k, [CARD[0], CARD[1], CARD[0] + 3.0, CARD[3]], RED, 1.0);
            }
        }
        if sees(f, LEFT_AREA) {
            for i in 0..POWER {
                let (r, look) = (CONTROLS[i], self.looks[i]);
                if i >= DEVICE && self.row(i - DEVICE).is_none() || i == REAR && !self.has_control(i) { continue }
                let on = self.selected(i);
                if on && i < DEVICE {
                    let (x0, x1) = (r[0] * k, r[2] * k);
                    f.poly_with(&rect(x0, (r[1] * k).round(), x1, (r[3] * k).round()), |x, _| mix(0x6E1019, SIDE, (x - x0) / (x1 - x0)), 1.0);
                    fill(f, k, [r[0], r[1], r[0] + 3.0, r[3]], RED, 1.0);
                } else if look.hover || look.down { fill(f, k, r, 0xFFFFFF, if look.down { 0.09 } else { 0.05 }) }
                let y = (r[1] + r[3]) / 2.0;
                let row = i.checked_sub(DEVICE).and_then(|i| self.row(i));
                let icon = match row { Some(Row { item: Item::Ram(_), .. }) => Icon::Ram, Some(_) => Icon::Ssd, _ if self.machine.laptop => [Icon::Front, Icon::Tilt, Icon::Back, Icon::LidShut, Icon::LidOpen, Icon::LidShut][i], _ => [Icon::Front, Icon::Tilt, Icon::Back, Icon::Port, Icon::Heat, Icon::Tag][i] };
                let color = if row.is_some_and(|r| !r.filled) { 0x5A5A5A } else if on || look.hover { TEXT } else { 0xBDBDBD };
                icons::draw(f, icon, 28.0 * k, y * k, 21.0 * k, 1.25 * k, color, 1.0);
                if i >= DEVICE && self.has_control(i) {
                    // Công tắc.
                    let t = self.plugged[i - DEVICE];
                    let (x0, x1, h) = (154.0, 184.0, 7.5);
                    let pill: Vec<P> = (0..=12).map(|j| (x1 - h, 270.0 + j as f32 * 15.0)).chain((0..=12).map(|j| (x0 + h, 90.0 + j as f32 * 15.0)))
                        .map(|(cx, a): (f32, f32)| ((cx + h * a.to_radians().cos()) * k, (y + h * a.to_radians().sin()) * k)).collect();
                    f.poly(&pill, mix(0x3C3C3C, RED, t), 1.0);
                    f.poly(&circle(((x0 + h + (x1 - x0 - 2.0 * h) * t) * k, y * k), 5.2 * k, 20), 0xFFFFFF, 1.0);
                }
                if look.focus { focus(f, k, r) }
            }
            if self.drives_cpu() || self.drives_vga() { f.poly(&circle((24.0 * k, 848.0 * k), 4.5 * k, 18), RED, 1.0) } else { f.poly(&circle((24.0 * k, 848.0 * k), 4.5 * k, 18), FAINT, 1.0) }
        }
        if sees(f, PORT_AREA) {
            let (r, look) = (CONTROLS[POWER], self.looks[POWER]);
            f.poly_with(&rect(r[0] * k, r[1] * k, r[2] * k, r[3] * k), |_, y| mix(if look.hover { 0x4A4A4A } else { 0x343434 }, if look.down { 0x101010 } else { 0x181818 }, (y / k - r[1]) / 32.0), if look.off { 0.5 } else { 1.0 });
            // Bốn góc sáng như một khung ngắm.
            for (x, sx) in [(r[0], 1.0), (r[2], -1.0)] {
                for (y, sy) in [(r[1], 1.0), (r[3], -1.0)] {
                    f.line(&[((x + 9.0 * sx) * k, y * k), (x * k, y * k), (x * k, (y + 9.0 * sy) * k)], 1.6 * k, if look.hover { RED } else { 0xC8C8C8 }, 1.0);
                }
            }
            if look.focus { focus(f, k, r) }
            slashes(f, k, 224.0, 744.0, 9.0, 5, RED);
            // Khung hở ở giữa hai cạnh bên.
            let [x0, y0, x1, y1] = [224.0, 760.0, 824.0, 864.0];
            for (y, s) in [(y0, 1.0), (y1, -1.0)] {
                f.line(&[(x0, y + 16.0 * s), (x0, y + 4.0 * s), (x0 + 4.0, y), (x1 - 4.0, y), (x1, y + 4.0 * s), (x1, y + 16.0 * s)].map(|p| (p.0 * k, p.1 * k)), 1.2 * k, 0x8A8A8A, 1.0);
            }
            if self.has_control(PICK) {
                let (r, look) = (CONTROLS[PICK], self.looks[PICK]);
                fill(f, k, r, 0xFFFFFF, if look.down { 0.12 } else if look.hover { 0.08 } else { 0.04 });
                frame(f, k, r, if look.hover || self.status.as_ref().is_some_and(|s| matches!(s.duty, Duty::Pick | Duty::Bad)) { RED } else { 0x6A6A6A }, 1.0);
                if look.focus { focus(f, k, r) }
            }
            for (i, Port { live, .. }) in self.ports().iter().enumerate() {
                let r = PORTS[i];
                if self.hot == Some(Hot::Port(i)) { fill(f, k, r, 0xFFFFFF, 0.05) }
                icons::draw(f, Icon::Fan, (r[0] + r[2]) / 2.0 * k, (r[1] + 22.0) * k, 30.0 * k, 1.3 * k, if *live { TEXT } else { 0x606060 }, 1.0);
            }
        }
        if sees(f, RIGHT_AREA) {
            slashes(f, k, 856.0, 118.0, 9.0, 5, RED);
            if self.editing { self.plot(f, k) }
            for (x0, x1, y, _, rows) in self.readings() {
                slashes(f, k, x1 - 32.0, y + 24.0, 11.0, 3, FAINT);
                let mut y = y + 38.0;
                for (.., part) in rows {
                    if let Some(p) = part {
                        let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 };
                        fill(f, k, [x0, y + 25.0, x1, y + 26.0], 0x5A5A5A, 1.0);
                        let (a, b, t) = (x0 * k, (x0 + (x1 - x0) * p) * k, (y + 23.5) * k);
                        if p > 0.0 { f.poly_with(&[(a, t), (b, t), (b + 2.5 * k, t + 3.0 * k), (a, t + 3.0 * k)], |x, _| mix(0x4A0A12, 0xF01E32, (x - a) / (b - a).max(1.0)), 1.0) }
                        y += 8.0;
                    }
                    y += 23.0;
                }
            }
            slashes(f, k, 856.0, 672.0, 9.0, 5, RED);
            fill(f, k, [856.0, 789.0, 1496.0, 790.0], FAINT, 1.0);
            for i in [EDIT, RESET].into_iter().filter(|i| self.has_control(*i)) {
                let (r, look) = (CONTROLS[i], self.looks[i]);
                fill(f, k, r, 0xFFFFFF, if look.down { 0.12 } else if look.hover { 0.08 } else { 0.04 });
                frame(f, k, r, if look.hover { RED } else { 0x6A6A6A }, 1.0);
                if look.focus { focus(f, k, r) }
            }
            for i in 0..2 {
                let (r, look, on) = (TABS[i], self.looks[TAB + i], i == self.tab);
                if on {
                    f.poly_with(&rect(r[0] * k, r[1] * k, r[2] * k, r[3] * k), |_, y| mix(BG, 0x5A0E17, ((y / k - r[1]) / 30.0).powi(2)), 1.0);
                } else if look.hover || look.down { fill(f, k, r, 0xFFFFFF, if look.down { 0.08 } else { 0.04 }) }
                fill(f, k, [r[0], r[3] - 2.0, r[2], r[3]], if on { RED } else { FAINT }, 1.0);
                if look.focus { focus(f, k, r) }
            }
            let ready = self.ready();
            for (i, m) in KINDS[self.which()].modes.iter().enumerate().filter(|m| !m.1.0.is_empty()) {
                let (r, look, on) = (CONTROLS[MODE + i], self.looks[MODE + i], i == self.chosen());
                if on {
                    f.poly_with(&rect(r[0] * k, r[1] * k, r[2] * k, r[3] * k), |_, y| mix(BG, if ready { 0x5A0E17 } else { 0x2C2C2C }, ((y / k - r[1]) / 100.0).powi(2)), 1.0);
                    fill(f, k, [r[0], r[3] - 3.0, r[2], r[3]], if ready { RED } else { 0x6A6A6A }, 1.0);
                } else if ready && (look.hover || look.down) { fill(f, k, r, 0xFFFFFF, if look.down { 0.08 } else { 0.04 }) }
                let color = if !ready { if on { 0x8A8A8A } else { FAINT } } else if on { HOT } else { 0xD8D8D8 };
                icons::draw(f, m.2, (r[0] + r[2]) / 2.0 * k, (r[1] + 38.0) * k, 42.0 * k, 1.7 * k, color, 1.0);
                if look.focus && ready { focus(f, k, r) }
            }
        }
    }
    /// Các mục số đo ở cột phải; bảng đường quạt đang mở thì nhường chỗ cho nó.
    fn readings(&self) -> Vec<Section> { if self.editing { vec![] } else { self.groups() } }
    /// Biểu đồ đường quạt với các điểm kéo được.
    fn plot(&self, f: &mut Frame, k: f32) {
        let (fan, last) = (self.fan(), KINDS[self.which()].last);
        let floor = fan.floor;
        let on_plot = |p: Point| on_plot(p, floor);
        let (d0, d1) = plot_d(floor);
        let real = |p: Point| { let q = on_plot(p); (q.0 * k, q.1 * k) };
        let area = |a: Point, b: Point| { let (p, q) = (on_plot(a), on_plot(b)); [p.0, q.1, q.0, p.1] };
        fill(f, k, PLOT, 0x0B0B0B, 1.0);
        // Hai vùng an toàn không sửa được: dưới mức thấp nhất và từ điểm cuối (88 °C với CPU, 85 °C với VGA) trở lên.
        fill(f, k, area((PLOT_T.0, d0), (PLOT_T.1, floor)), 0xFFFFFF, 0.05);
        fill(f, k, area((last.0, floor), (PLOT_T.1, d1)), RED, 0.14);
        for t in (40..=90).step_by(10) { let (a, b) = (on_plot((t as f32, d0)), PLOT[1]); fill(f, k, [a.0, b, a.0 + 1.0, a.1], 0x2C2C2C, 1.0) }
        for d in (floor as i32..=100).step_by(10) { let y = on_plot((0.0, d as f32)).1; fill(f, k, [PLOT[0], y, PLOT[2], y + 1.0], 0x2C2C2C, 1.0) }
        let c: Vec<Point> = fan.curve.iter().copied().chain([last]).collect();
        let mut line = vec![real((PLOT_T.0, c[0].1))];
        line.extend(c.iter().map(|p| real(*p)));
        line.push(real((PLOT_T.1, 100.0)));
        let base = real((0.0, floor)).1;
        for w in line.windows(2) { f.poly(&[w[0], w[1], (w[1].0, base), (w[0].0, base)], RED, 0.13) }
        f.line(&line, 2.2 * k, RED, 1.0);
        // CPU hoặc VGA đang ở đâu trên biểu đồ.
        if let Some((t, d)) = self.now() {
            let p = (t.clamp(PLOT_T.0, PLOT_T.1), d.clamp(d0, d1));
            let (x, y) = on_plot(p);
            fill(f, k, [x, PLOT[1], x + 1.0, PLOT[3]], 0xFFFFFF, 0.4);
            f.poly(&circle((x * k, y * k), 4.0 * k, 20), 0xFFFFFF, 1.0);
        }
        let end = real(last);
        f.poly(&circle(end, 5.0 * k, 24), 0x8A8A8A, 1.0);
        for (i, p) in fan.curve.iter().enumerate() {
            let (q, live) = (real(*p), self.knob == Some(i) || self.looks[POINT + i].focus);
            f.poly(&circle(q, if live { 11.0 } else { 9.0 } * k, 28), if live { 0xFFFFFF } else { 0x0B0B0B }, 1.0);
            f.poly(&circle(q, if live { 8.5 } else { 7.0 } * k, 28), if live { HOT } else { RED }, 1.0);
            if live { fill(f, k, self.cell(i), 0xFFFFFF, 0.07) }
        }
        frame(f, k, PLOT, FAINT, 1.0);
    }
    /// Nhiệt độ và mức quạt hiện giờ của quạt đang xem, nếu đọc được cả hai.
    fn now(&self) -> Option<(f32, f32)> {
        if self.on_thinkpad() { return None }
        let (t, d) = if self.tab == CPU { let s = self.status.as_ref()?; (s.cpu, s.fan) } else { (self.live.gpu_temp, self.live.gpu_fan) };
        (t.is_finite() && d.is_finite()).then_some((t, d))
    }
    /// Ô ghi số của một điểm, dưới biểu đồ.
    fn cell(&self, i: usize) -> R { let w = (PLOT[2] - PLOT[0]) / 6.0; [PLOT[0] + i as f32 * w, 580.0, PLOT[0] + (i + 1) as f32 * w, 630.0] }
    fn plot_words(&self, w: &Words) {
        let (fan, kind) = (self.fan(), &KINDS[self.which()]);
        let (floor, last) = (fan.floor, kind.last);
        let on_plot = |p: Point| on_plot(p, floor);
        let percent = |v: f32| value(v, 0, "%").replace(" %", "%");
        w.put([858.0, 134.0, 1496.0, 156.0], BODY, 0xC4C4C4, DT_LEFT, &match &self.status {
            Some(s) => { let (t, d) = if self.tab == CPU { (s.cpu, s.fan) } else { (self.live.gpu_temp, self.live.gpu_fan) }; let speed = if self.on_thinkpad() { let name = if self.tab == CPU { "Quạt laptop" } else { "Quạt VGA laptop" }; s.fans.iter().find(|f| f.name == name).map_or("--".into(), |f| format!("{:.0} vòng/phút", f.rpm)) } else { percent(d) }; format!("{} đang {}, quạt đang chạy {speed}.", kind.name, value(t, 0, "°C")) }
            None => "App đang dừng. Bật chỉnh quạt để dùng đường này.".into(),
        });
        for t in (40..=90).step_by(10) { let x = on_plot((t as f32, 0.0)).0; w.put([x - 30.0, PLOT[3] + 3.0, x + 30.0, PLOT[3] + 23.0], SMALL, MUTED, DT_CENTER, &format!("{t} °C")) }
        for d in (floor as i32..=100).step_by(10) { let y = on_plot((0.0, d as f32)).1; w.put([852.0, y - 10.0, PLOT[0] - 6.0, y + 10.0], SMALL, MUTED, DT_RIGHT, &format!("{d}%")) }
        let y = on_plot((0.0, floor - 5.0)).1;
        w.put([PLOT[0] + 10.0, y - 10.0, PLOT[2] - 80.0, y + 10.0], SMALL, 0x8A8A8A, DT_LEFT, &format!("Quạt luôn chạy ít nhất {floor:.0}%"));
        for (i, p) in fan.curve.iter().chain([&last]).enumerate() {
            let [x0, y0, x1, _] = self.cell(i);
            let color = if i < fan.curve.len() { TEXT } else { MUTED };
            w.put([x0, y0 + 4.0, x1, y0 + 24.0], SMALL, MUTED, DT_CENTER, &if i < fan.curve.len() { format!("{:.0} °C", p.0) } else { format!("từ {:.0} °C", last.0) });
            w.put([x0, y0 + 23.0, x1, y0 + 45.0], BODY, color, DT_CENTER, &format!("{:.0}%", p.1));
        }
    }
    /// Mục ở cột trái có đang được chọn không.
    fn selected(&self, i: usize) -> bool {
        match i {
            0..SHOWN => { let (_, yaw, pitch, spin, lid) = self.angle(i); let turn = (self.yaw - yaw + 540.0).rem_euclid(360.0) - 180.0; turn.abs() + (self.pitch - pitch).abs() + (self.spin - spin).abs() + (self.lid - lid).abs() < 1.0 }
            SHOWN..DEVICE if self.machine.laptop => (self.lid - LIDS[i - SHOWN].1).abs() < 1.0,
            SHOWN..DEVICE => i - SHOWN == self.shown,
            DEVICE..POWER => self.plugged[i - DEVICE] > 0.5,
            _ => false,
        }
    }
    fn board(&self, f: &mut Frame, k: f32, art: &Art) {
        let [l, t, r, b] = VIEW.map(|v| v * k);
        let Some(mut s) = Space::new(f, l, t, r, b) else { return };
        let cam = self.camera(k);
        let ports = self.ports();
        // Chân cắm có quạt thì đỏ, trống thì xám, đang trỏ vào thì trắng. Máy khác thì không biết chân nào có quạt.
        let header = |i: usize| if !self.machine.own { 0x9A9A9A } else if self.hot == Some(Hot::Port(i)) { 0xFFFFFF } else if ports[i].live { HOT } else { 0x9A9A9A };
        let mut installed = [0.0; DEVS];
        for (r, p) in self.machine.rows.iter().zip(self.plugged) { if let Some(d) = r.dev { installed[d as usize] = p } }
        let cpu = self.status.as_ref().map_or(f32::NAN, |s| s.cpu);
        let look = Look3 { unit: k, heat: if cpu >= limit("CPU") { HOT } else { 0xFFFFFF }, rotor: self.rotor, blur: self.blur, installed, headers: [header(0), header(2), header(3)], plate: self.plate(), lid: self.lid };
        art.model.draw(&mut s, &cam, &look, &art.tex);
        let digits = if cpu.is_finite() { format!("{cpu:.0}") } else { "--".into() };
        if self.machine.laptop {
            // Nhiệt độ CPU nằm trên màn hình laptop, chỉ thấy khi màn hình quay về phía người xem.
            if laptop::facing(&cam, self.lid) { laptop::readout(&digits, [self.live.cpu_load, self.live.gpu_load, self.live.ram]).draw(&mut s, &cam, &look, &art.tex) }
            return;
        }
        if cam.behind() { return }
        // Nhiệt độ CPU viết ngay trong đế CPU, xoay cùng main.
        let mut m = Model::default();
        m.group(Group::Cpu);
        let (big, small, c) = (12.0, 4.2, self.spots.as_ref().map_or(mm((592.0, 413.0)), |s| s.cpu.0));
        let w = text_width(&digits, big);
        let x = c.0 - (w + 2.0 + text_width("°C", small)) / 2.0;
        let (a, b) = ((c.0 - 15.9, c.1 - 14.9), (c.0 + 15.9, c.1 + 14.9));
        m.face(&rect(a.0, a.1, b.0, b.1), 5.0, 0x0A0A0A, 0.7);
        m.text("CPU", (c.0 - text_width("CPU", 3.2) / 2.0, c.1 - 11.0), 3.2, 0.0, 5.1, ink(0xB8B8B8, 1.2, 1.0));
        m.text(&digits, (x, c.1 - 4.5), big, 0.0, 5.1, ink(0xFFFFFF, 2.6, 1.0));
        m.text("°C", (x + w + 2.0, c.1 - 4.5), small, 0.0, 5.1, ink(0xFFFFFF, 1.4, 1.0));
        m.draw(&mut s, &cam, &look, &art.tex);
    }

    /// Dòng giải thích dưới các nút chế độ, và màu của nó.
    fn explain(&self) -> (u32, String) {
        let fan = self.fan();
        let name = KINDS[self.which()].modes[fan.mode].0;
        // Câu "70 °C quạt chạy bao nhiêu" lấy từ đúng đường quạt fand sẽ dùng.
        let curve = |who: &str, lead: &str| fan.config(self.which()).map_or(String::new(), |c| format!("{lead}{who} 70 °C quạt chạy {:.0}%, 80 °C chạy {:.0}%. Từ {:.0} °C trở lên chạy 100%.", c.duty_at(70.0), c.duty_at(80.0), c.critical_temp));
        if self.on_thinkpad() {
            let vga = self.which() == THINKPAD_VGA;
            return match (self.status.is_some(), self.lap()) {
                (false, _) => (MUTED, "Hãy bấm Bật chỉnh quạt trước, rồi mới chọn được chế độ.".into()),
                (_, Lap::None) => (HOT, "Chưa nói chuyện được với chip quạt của ThinkPad, máy vẫn tự chỉnh. App tự thử lại mỗi 30 giây.".into()),
                (_, Lap::Bad) if fan.wait == 0 => (HOT, "Máy không làm theo, có thể phần mềm quạt khác đang chỉnh. Đóng nó rồi chọn lại.".into()),
                _ => (MUTED, match name {
                    "may" if vga => "Quạt VGA chạy giống quạt CPU: cùng mức, hoặc cùng để máy tự chỉnh.".into(),
                    "may" => "Máy tự chỉnh quạt này.".into(),
                    "toida" => "Quạt này luôn chạy mức 7, mức cao nhất. Rất ồn.".into(),
                    _ => curve("Máy", ""),
                }),
            };
        }
        if self.which() == LAPTOP {
            return match (self.status.is_some(), self.lap()) {
                (false, _) => (MUTED, "Hãy bấm Bật chỉnh quạt trước, rồi mới chọn được chế độ.".into()),
                (_, Lap::None) => (MUTED, "App chưa hỗ trợ quạt của laptop này. Hãy dùng phần mềm của hãng, như MSI Center hoặc Lenovo Vantage.".into()),
                (_, Lap::Bad) if fan.wait == 0 && self.lenovo => (HOT, "Máy không làm theo, hoặc Fn+Q, Lenovo Vantage đang đổi chế độ. Chọn lại để thử lại.".into()),
                (_, Lap::Bad) if fan.wait == 0 => (HOT, "Máy không làm theo, có thể MSI Center đang chỉnh. Đóng MSI Center rồi chọn lại.".into()),
                (_, Lap::Hot) if name == "em" => (HOT, "CPU đang nóng nên tạm bỏ chế độ êm. Máy nguội thì tự êm lại.".into()),
                _ if self.lenovo => (MUTED, match name {
                    "em" => "Chế độ tiết kiệm của Lenovo: quạt nhỏ hơn, máy chậm hơn. CPU từ 90 °C thì tự bỏ, nếu đọc được nhiệt độ.".into(),
                    "toida" => "Chế độ hiệu năng của Lenovo: máy và quạt đều chạy mạnh hơn. Khi dùng pin thì giữ mức cân bằng.".into(),
                    _ => "Máy tự chỉnh quạt, app không đụng vào. Fn+Q vẫn dùng như thường.".into(),
                }),
                _ => (MUTED, match name {
                    "em" => "Chế độ êm của MSI: quạt nhỏ hơn, máy ấm hơn và có thể chậm hơn. CPU từ 90 °C thì tự bỏ.".into(),
                    "toida" => "Cooler Boost: quạt chạy hết cỡ, rất ồn.".into(),
                    _ => "Máy tự chỉnh quạt, app không đụng vào.".into(),
                }),
            };
        }
        if self.tab == CPU {
            return (MUTED, match name {
                "tudong" => "Máy mát thì chạy êm; CPU hoặc VGA nóng lâu thì tự mạnh dần. CPU từ 88 °C trở lên chạy 100%.".into(),
                "toida" => "Quạt luôn chạy 100%, có thể rất ồn.".into(),
                _ => curve("CPU", ""),
            });
        }
        let gpu = self.status.as_ref().map(|s| s.gpu);
        match gpu {
            None => return (MUTED, "Hãy bấm Bật chỉnh quạt trước, rồi mới chỉnh được quạt VGA.".into()),
            Some(Gpu::None | Gpu::Unknown) => return (MUTED, "Card này không cho app đổi quạt, driver của card vẫn tự chỉnh.".into()),
            // Vừa chọn lại thì đang thử, chưa nhắc lỗi cũ.
            Some(Gpu::Bad) if fan.wait == 0 => return (HOT, "Card không làm theo, app đã trả quạt cho card. Chọn một chế độ để thử lại.".into()),
            _ => {}
        }
        (MUTED, match name {
            "card" => "Driver của card tự chỉnh quạt, app không đụng vào.".into(),
            "toida" => "Quạt VGA luôn chạy 100%, kể cả khi card mát. Có thể rất ồn.".into(),
            "em" => curve("VGA", "Êm, card ấm hơn: "),
            "chuan" => curve("VGA", "Cân bằng: "),
            "mat" => curve("VGA", "Mát hơn, ồn hơn: "),
            _ => curve("VGA", "Theo đường bạn vẽ: "),
        })
    }

    fn words(&self, w: &Words) {
        for (y, s) in SIDE_HEADS { w.put([14.0, y, 196.0, y + 26.0], SMALL, MUTED, DT_LEFT, if !s.is_empty() { s } else if self.machine.laptop { "Nắp máy" } else { "Hiện trên main" }) }
        for i in 0..DEVICE {
            if i == REAR && !self.has_control(i) { continue }
            let [_, y0, x1, y1] = CONTROLS[i];
            let s = if i < SHOWN { self.angle(i).0 } else if self.machine.laptop { LIDS[i - SHOWN].0 } else { ["Nhiệt độ", if self.machine.own { "Tên các cổng" } else { "Tên các khe" }][i - SHOWN] };
            w.put([52.0, y0, x1, y1], BODY, if self.selected(i) { TEXT } else { 0xC4C4C4 }, DT_LEFT, s);
        }
        for (i, r) in self.machine.rows.iter().enumerate() {
            let [_, y0, _, y1] = CONTROLS[DEVICE + i];
            let m = (y0 + y1) / 2.0;
            w.put([52.0, m - 20.0, 150.0, m + 1.0], BODY, if r.filled { TEXT } else { MUTED }, DT_LEFT, &r.name);
            w.put([52.0, m - 1.0, if self.has_control(DEVICE + i) { 153.0 } else { 196.0 }, m + 18.0], SMALL, MUTED, DT_LEFT, &self.brief(r));
        }
        w.put([38.0, 836.0, 196.0, 860.0], SMALL, MUTED, DT_LEFT, if self.drives_cpu() { "App đang chỉnh quạt" } else if self.drives_vga() { "App đang chỉnh quạt VGA" } else { "BIOS đang chỉnh quạt" });

        w.put([224.0, 18.0, 836.0, 60.0], TITLE, TEXT, DT_LEFT, "Tổng quan");
        let vga = self.drives_vga();
        let (color, line) = match self.status.as_ref().map(|s| if s.duty == Duty::On { s.mode.as_str() } else { "" }) {
            Some("") if self.lap() != Lap::None => match self.lap() {
                Lap::Bad => (HOT, "Laptop không làm theo lệnh, app để máy tự chỉnh quạt."),
                Lap::Hot => (HOT, "CPU đang nóng, app tạm để máy tự chỉnh quạt."),
                Lap::On => (MUTED, "App đang giữ chế độ quạt bạn chọn. Tính năng thử nghiệm."),
                _ => (MUTED, "Máy tự chỉnh quạt. Chọn một chế độ bên phải để đổi."),
            },
            Some("") => match self.status.as_ref().map(|s| s.duty) {
                Some(Duty::Pick) => (HOT, "Chưa biết quạt CPU cắm ở cổng nào. Bấm Chọn quạt CPU để app chỉnh được."),
                Some(Duty::Test) => (MUTED, "Đang thử quạt: quạt chạy nhanh rồi chậm lại, mất khoảng 20 giây."),
                Some(Duty::Bad) => (HOT, "Quạt ở cổng đã chọn không đổi tốc độ. BIOS đang giữ quạt CPU, hãy chọn cổng khác."),
                _ if vga => (MUTED, "BIOS chỉnh quạt CPU, app chỉ xem được. Quạt VGA thì app đang chỉnh."),
                _ if vga_ready(self.status.as_ref()) => (MUTED, "BIOS chỉnh quạt CPU, app chỉ xem được. Quạt VGA thì driver của card tự chỉnh."),
                _ => (MUTED, "Máy này app chỉ xem được nhiệt độ, BIOS chỉnh quạt."),
            },
            None => (MUTED, "App đã dừng. BIOS đang chỉnh quạt CPU."),
            Some("Normal") if vga && self.status.as_ref().is_some_and(|s| s.gpu_mode == "toida") => (MUTED, "App đang chỉnh quạt CPU theo nhiệt độ, quạt VGA chạy 100%."),
            Some("Normal") if vga => (MUTED, "App đang chỉnh quạt CPU và quạt VGA theo nhiệt độ."),
            Some("Normal") => (MUTED, "App đang chỉnh quạt CPU theo nhiệt độ."),
            Some("Overheat") => (HOT, "CPU quá nóng, quạt CPU đang chạy 100%."),
            Some(_) => (HOT, "Mất cảm biến nhiệt CPU, quạt đang chạy 100% cho an toàn."),
        };
        w.put([225.0, 58.0, 836.0, 82.0], BODY, color, DT_LEFT, line);

        for (s, _, r) in self.tags(w.k) { w.put(r, TAG, TEXT, DT_CENTER, &s) }
        for (r, name, lines, _) in self.callouts(w.k) {
            w.put([r[0] + 12.0, r[1] + 3.0, r[2] - 6.0, r[1] + 23.0], BODY, TEXT, DT_LEFT, name);
            for (j, (s, on)) in lines.iter().enumerate() {
                let y = r[1] + 23.0 + j as f32 * 20.0;
                w.put([r[0] + 12.0, y, r[2] - 6.0, y + 20.0], SMALL, if *on { HOT } else { 0xB0B0B0 }, DT_LEFT, s);
            }
        }
        if self.rear() { w.put([VIEW[0], VIEW[3] - 22.0, VIEW[2], VIEW[3] - 2.0], SMALL, 0x7A7A7A, DT_CENTER, if self.machine.own { "Viền đỏ là đang cắm. Cổng USB không báo được vì Windows không cho biết thiết bị nằm ở lỗ nào." } else { "Hình minh họa, vị trí cổng trên máy bạn có thể khác. Cổng USB không báo được." }) }
        if let Some(i) = self.hot {
            for (j, s) in self.card(i).iter().enumerate() {
                let y = CARD[1] + 7.0 + j as f32 * 20.0;
                w.put([CARD[0] + 14.0, y, CARD[2] - 6.0, y + 20.0], if j == 0 { BODY } else { SMALL }, if j == 0 { TEXT } else { 0xC4C4C4 }, DT_LEFT, s);
            }
        }

        let name = match (self.machine.laptop, &self.info) { (true, i) if !i.product.is_empty() => &i.product, (true, _) => "Laptop", (_, i) if !i.board.is_empty() => &i.board, _ => "Mainboard" };
        w.put([212.0, 612.0, 836.0, 640.0], NAME, TEXT, DT_CENTER, name);
        let sticks: Vec<_> = self.devices.slots.iter().filter_map(|s| s.ram.as_ref()).collect();
        let ram = sticks.iter().map(|r| r.gb).sum::<u32>();
        w.put([212.0, 638.0, 836.0, 658.0], SMALL, MUTED, DT_CENTER, &format!("{} {}{}", self.info.vendor, self.info.cpu, if self.machine.own || self.machine.cyborg { "" } else if self.machine.laptop { " | hình laptop minh họa" } else { " | hình main minh họa" }));
        let mut parts = vec![];
        if let Some(r) = sticks.first() { parts.push(format!("{} thanh RAM {} ({ram} GB{})", sticks.len(), r.kind, if r.speed > 0 { format!(", {} MT/s", r.speed) } else { String::new() })) }
        if !self.info.bios.is_empty() { parts.push(format!("BIOS {}", self.info.bios)) }
        w.put([212.0, 656.0, 836.0, 676.0], SMALL, MUTED, DT_CENTER, &parts.join(" | "));
        let on = self.status.is_some();
        w.put(CONTROLS[POWER], BODY, if self.busy { MUTED } else { TEXT }, DT_CENTER, match (self.busy, on) { (true, true) => "Đang dừng...", (true, false) => "Đang bật...", (_, true) => "Dừng chỉnh quạt", _ => "Bật chỉnh quạt" });
        let count = if self.machine.own { 4 } else { self.status.as_ref().map_or(0, |s| s.fans.len()) };
        w.put([272.0, 728.0, 600.0, 752.0], BODY, TEXT, DT_LEFT, &if count > 0 { format!("Cổng quạt ({count})") } else { "Cổng quạt".into() });
        if self.has_control(PICK) { w.put(CONTROLS[PICK], BODY, TEXT, DT_CENTER, "Chọn quạt CPU") }
        if count == 0 { w.put([232.0, 790.0, 816.0, 830.0], BODY, MUTED, DT_CENTER, if on { if self.machine.laptop { if vga_ready(self.status.as_ref()) { "Laptop này không cho app đọc hay chỉnh quạt CPU." } else { "Laptop này không cho app đọc hay chỉnh quạt." } } else { "Không đọc được chip quạt trên main này." } } else { "Bật chỉnh quạt để đọc các cổng quạt." }) }
        for (i, Port { name, what, value, live }) in self.ports().iter().enumerate() {
            let [x0, y0, x1, _] = PORTS[i];
            for (dy, font, color, s) in [(38.0, BODY, if *live { TEXT } else { MUTED }, name.as_str()), (56.0, SMALL, MUTED, what.as_str()), (73.0, SMALL, if *live { TEXT } else { MUTED }, value.as_str())] {
                w.put([x0 + 4.0, y0 + dy, x1 - 4.0, y0 + dy + 20.0], font, color, DT_CENTER, s);
            }
        }

        w.put([904.0, 102.0, 1300.0, 126.0], BODY, TEXT, DT_LEFT, &if self.editing { format!("Đường quạt {} tùy chỉnh", KINDS[self.which()].name) } else { "Theo dõi hệ thống".into() });
        if self.editing { self.plot_words(w) }
        for (x0, x1, y, name, rows) in self.readings() {
            w.put([x0, y, x1, y + 32.0], HEAD, TEXT, DT_LEFT, name);
            let mut y = y + 38.0;
            for (label, value, color, part) in rows {
                w.pair([x0 + 2.0, y, x1 - 2.0, y + 22.0], &label, &value, color);
                y += if part.is_some() { 31.0 } else { 23.0 };
            }
        }
        for i in 0..TABS.len() {
            w.put(TABS[i], BODY, if i == self.tab { TEXT } else { MUTED }, DT_CENTER, &format!("Quạt {}", KINDS[self.kind(i)].name));
        }
        for (i, s) in [(EDIT, if self.editing { "Xong" } else { "Sửa đường quạt" }), (RESET, "Về mặc định")] {
            if self.has_control(i) { w.put(CONTROLS[i], BODY, TEXT, DT_CENTER, s) }
        }
        for (i, _) in KINDS[self.which()].modes.iter().enumerate().filter(|m| !m.1.0.is_empty()) {
            let [x0, y0, x1, _] = CONTROLS[MODE + i];
            let color = match (self.ready(), i == self.chosen()) { (true, true) => TEXT, (true, false) => 0xC4C4C4, (false, true) => MUTED, (false, false) => 0x5A5A5A };
            w.put([x0, y0 + 64.0, x1, y0 + 88.0], BODY, color, DT_CENTER, self.mode_name(self.which(), i));
        }
        let (color, line) = self.explain();
        w.put([856.0, 800.0, 1496.0, 824.0], SMALL, color, DT_LEFT, &line);
        w.put([856.0, 822.0, 1496.0, 846.0], SMALL, 0x7A7A7A, DT_LEFT, if self.editing { "Kéo điểm đỏ sang ngang để đổi nhiệt độ, lên xuống để đổi mức quạt. Thả ra là lưu." } else { "Trên hình: kéo để xoay, lăn chuột để phóng to, bấm đúp để nhìn thẳng lại." });
    }
}

/// Vẽ phần `r` của cửa sổ lên `dc`. `origin` là góc trái trên của giao diện trong cửa sổ,
/// `k` là số điểm ảnh thật cho một điểm ảnh logic.
///
/// # Safety
/// `dc` phải là ngữ cảnh vẽ hợp lệ.
pub unsafe fn paint(dc: HDC, r: RECT, origin: (i32, i32), k: f32, s: &State, fonts: &Fonts, art: &Art) {
    if r.right <= r.left || r.bottom <= r.top { return }
    let (x0, y0) = (r.left - origin.0, r.top - origin.1);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mem = CreateCompatibleDC(dc);
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bmp.is_null() {
        let old = SelectObject(mem, bmp);
        s.shapes(&mut Frame::new(std::slice::from_raw_parts_mut(bits as *mut u32, w as usize * h as usize), x0, y0, w, h), k, art);
        SetViewportOrgEx(mem, -x0, -y0, null_mut());
        SetBkMode(mem, TRANSPARENT as i32);
        s.words(&Words { dc: mem, k, fonts });
        SelectObject(mem, GetStockObject(SYSTEM_FONT));
        SetViewportOrgEx(mem, 0, 0, null_mut());
        BitBlt(dc, r.left, r.top, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
    }
    DeleteDC(mem);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fans::VGA;
    use fancore::Config;
    #[test]
    fn plot_place_and_value_agree() {
        for p in [(40.0, 60.0), (86.0, 100.0), (63.0, 77.0)] {
            for floor in [30.0, 60.0] {
            let q = from_plot(on_plot(p, floor), floor);
            assert!((q.0 - p.0).abs() < 0.01 && (q.1 - p.1).abs() < 0.01, "{p:?} {q:?}");
            }
        }
    }
    #[test]
    fn every_mode_is_known_to_fand() {
        for m in MODES { assert_eq!(Config::profile(m.0).0, m.0) }
        assert_eq!((MODES[KINDS[CPU].mode_index("")].0, MODES[KINDS[CPU].mode_index("tudong\n")].0), ("chuan", "tudong"));
    }

    fn state(gpu: Option<Gpu>) -> State {
        let devices = Devices { slots: vec![], m2: vec![], pcie: 0, laptop: false, disks: vec![] };
        let n = f32::NAN;
        let status = gpu.map(|gpu| Status {
            cpu: 60.0, fan: 62.0, mode: "Normal".into(), system: n, vrm: n, chipset: n, chipset_rpm: n, pump_rpm: n, sysfan_rpm: n, v12: n, v5: n, v33: n, vcore: n,
            profile: "chuan".into(), socket: n, pcie: n, ccd: n, ram: vec![], fans: vec![], channel: None, floor: 60.0, chip: String::new(), duty: Duty::On, lap_mode: String::new(), lap: Lap::None, lap2_mode: String::new(),
            gpu_mode: "tuychinh".into(), gpu_floor: 40.0, gpu,
        });
        State {
            status, live: Live { cpu_mhz: n, cores: vec![], cpu_load: n, ram: n, disk: n, gpu_mhz: n, vram_mhz: n, gpu_load: n, gpu_temp: 62.0, gpu_fan: 45.0 },
            health: vec![], info: Info::default(), machine: Machine::new("", &devices), lenovo: false, thinkpad: false, devices, spots: None, io: Default::default(),
            fans: [FanSet::new(CPU, 2), FanSet::new(VGA, 5), FanSet::new(LAPTOP, 0), FanSet::new(THINKPAD, 0), FanSet::new(THINKPAD_VGA, 0)], tab: VGA, busy: false, yaw: 0.0, pitch: 0.0, spin: 0.0, disc: false, zoom: 1.0, lid: 0.0, rotor: 0.0, blur: 0.0,
            plugged: [0.0; DEVS], looks: [Look::default(); COUNT], shown: 0, hot: None, editing: false, knob: None,
        }
    }
    #[test]
    fn vga_buttons_are_off_unless_the_card_can_be_set() {
        for (gpu, on) in [(None, false), (Some(Gpu::Unknown), false), (Some(Gpu::None), false), (Some(Gpu::Card), true), (Some(Gpu::On), true), (Some(Gpu::Bad), true)] {
            let mut s = state(gpu);
            for i in MODE..EDIT { assert_eq!(s.enabled(i), on, "{gpu:?}") }
            assert_eq!((s.has_control(EDIT), s.chosen()), (on, if on { 5 } else { 0 }), "{gpu:?}");
            assert!((TAB..COUNT).all(|i| s.enabled(i) && s.has_control(i)));
            s.tab = CPU;
            assert!((MODE..EDIT).all(|i| s.enabled(i)) && s.chosen() == 2, "thẻ CPU không bị ảnh hưởng");
        }
        assert!(state(Some(Gpu::Bad)).explain().1.contains("không làm theo"));
        assert!(state(None).explain().1.contains("Bật chỉnh quạt"));
        assert!(state(Some(Gpu::None)).explain().1.contains("không cho app đổi quạt"));
    }
    #[test]
    fn laptop_shows_only_its_own_modes() {
        for (lap, on) in [(Lap::None, false), (Lap::Own, true), (Lap::On, true), (Lap::Hot, true), (Lap::Bad, true)] {
            let mut s = state(Some(Gpu::None));
            (s.machine.laptop, s.tab) = (true, CPU);
            if let Some(t) = &mut s.status { t.lap = lap }
            assert_eq!((MODE..EDIT).map(|i| s.has_control(i)).collect::<Vec<_>>(), [true, true, true, false, false, false]);
            assert!((MODE..EDIT).all(|i| s.enabled(i) == on) && !s.has_control(EDIT) && s.chosen() == 0, "{lap:?}");
            assert_eq!(s.mode_name(LAPTOP, 2), "Tối đa");
            s.lenovo = true;
            assert_eq!((s.mode_name(LAPTOP, 1), s.mode_name(LAPTOP, 2), s.mode_name(CPU, 2)), ("Êm", "Hiệu năng", "Chuẩn"));
            s.tab = VGA;
            assert!((MODE..EDIT).all(|i| s.has_control(i)));
        }
    }
    #[test]
    fn thinkpad_has_all_modes_and_a_curve() {
        for (lap, on) in [(Lap::None, false), (Lap::Own, true), (Lap::On, true), (Lap::Bad, true)] {
            let mut s = state(Some(Gpu::None));
            (s.machine.laptop, s.thinkpad, s.tab) = (true, true, CPU);
            if let Some(t) = &mut s.status { t.lap = lap }
            s.fans[THINKPAD].mode = 5;
            assert!((MODE..EDIT).all(|i| s.has_control(i) && s.enabled(i) == on) && s.has_control(EDIT) == on, "{lap:?}");
            assert_eq!((s.mode_name(THINKPAD, 2), s.fan().floor), ("Chuẩn", 30.0));
            s.tab = VGA;
            assert!((MODE..EDIT).all(|i| s.has_control(i) && s.enabled(i) == on) && s.which() == THINKPAD_VGA && s.mode_name(s.which(), 0) == "Như CPU");
            s.tab = CPU;
            if lap == Lap::On { assert!(s.explain().1.contains("88 °C"), "{}", s.explain().1) }
        }
    }
    #[test]
    fn each_tab_shows_its_own_curve() {
        let mut s = state(Some(Gpu::On));
        s.editing = true;
        let vga = s.control(POINT);
        assert_eq!(s.knob_at(((vga[0] + vga[2]) / 2.0, (vga[1] + vga[3]) / 2.0)), Some(0));
        assert!(s.explain().1.contains("85 °C"));
        s.tab = CPU;
        assert_ne!(s.control(POINT), vga);
        assert_eq!(s.fan().curve, fancore::CUSTOM_DEFAULT);
        assert!(s.explain().1.contains("88 °C"));
    }
}
