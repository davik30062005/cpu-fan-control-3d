//! Cửa sổ, chuột và biểu tượng khay của app chỉnh quạt. Không ghi gì xuống phần cứng:
//! chỉ đọc nhật ký của fand, gửi tên chế độ quạt qua file `<log>.mode`, đường quạt tùy chỉnh qua `<log>.curve`
//! và cổng quạt CPU mà người dùng chọn qua `<log>.fan`.
//! Cách dùng: fanui [--tray] hoặc fanui <fand.exe> <file log>. `--tray`: chỉ hiện biểu tượng khay (dùng lúc mở máy).
//! Không ghi đường dẫn thì dùng fand.exe nằm cạnh fanui.exe
//! và thư mục %LOCALAPPDATA%\CpuFanControl3D.
#![windows_subsystem = "windows"]
use fanui::fans::{FanSet, CPU, KINDS, LAPTOP, THINKPAD, THINKPAD_VGA, VGA};
use fanui::layout::Machine;
use fanui::model::{BG, DEVS};
use fanui::raster::P;
use fanui::scene::{self, *};
use fanui::spin::{Spin, MIN_GAP, TICK_MS};
use fanui::system::{wide, System};
use fanui::{devices, ports, status, system};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TRAY: u32 = WM_APP + 1;
// Tránh số 1 và 2: Windows gửi hai số đó khi bấm Enter và Esc.
const SHOW: usize = 3;
const QUIT: usize = 4;
/// Tắt việc tự bật chỉnh quạt lúc mở máy khi fand đang dừng.
const FORGET: usize = 5;
/// Cùng việc đó trong menu của thanh tiêu đề (số phải chia hết cho 16 và nhỏ hơn 0xF000).
const FORGET_SYS: usize = 0x100;
const FORGET_TEXT: &str = "Không tự bật chỉnh quạt khi mở máy";
/// Các dòng của bảng chọn cổng quạt CPU.
const FAN0: usize = 1000;
const BUTTON0: usize = 100;
const T_STATUS: usize = 1;
const T_SPIN: usize = 2;
const T_MOVE: usize = 3;
/// Thời gian trượt khi cắm hoặc rút (giây).
const SLIDE: f32 = 0.38;

/// Đang kéo điểm `i` của đường quạt `tab` (CPU hay VGA): đường quạt lúc bắt đầu, chỗ bấm chuột, và đã kéo đi chưa.
struct Grab { tab: usize, i: usize, curve: fancore::Curve, start: P, moved: bool }
struct Drag { last: (i32, i32), start: (i32, i32), moved: bool }
struct App {
    exe: String, log: String,
    s: State, art: Art, fonts: Fonts, system: System,
    /// Góc trái trên và tỉ lệ của giao diện trong cửa sổ.
    origin: (i32, i32), k: f32,
    buttons: [HWND; COUNT], drag: Option<Drag>,
    grab: Option<Grab>,
    /// Thiết bị nào đang được cắm, và nó đã trượt tới đâu (số âm là còn chờ).
    want: [bool; DEVS], slide: [f32; DEVS],
    /// Góc nhìn đang xoay tới (xoay ngang, ngả, xoay tại chỗ).
    goal: Option<(f32, f32, f32)>, tick: Instant,
    /// Góc nắp laptop đang mở tới.
    lid: f32,
    /// Góc và vệt mờ của cánh quạt chipset, và lúc cập nhật gần nhất.
    spin: Spin, spun: Instant,
    icon: HICON, taskbar: u32,
    /// Số giây còn chờ fand bật hoặc dừng.
    busy: u32, tick_count: u32,
    /// Vừa bấm bật, chưa thấy fand chạy.
    starting: bool,
}
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}
impl App {
    /// Đổi khung logic sang điểm ảnh thật của cửa sổ, nới thêm `grow`.
    fn area(&self, r: R, grow: f32) -> RECT {
        let [l, t, r, b] = [r[0] - grow, r[1] - grow, r[2] + grow, r[3] + grow].map(|v| (v * self.k).round() as i32);
        RECT { left: l + self.origin.0, top: t + self.origin.1, right: r + self.origin.0, bottom: b + self.origin.1 }
    }
    fn local(&self, p: (i32, i32)) -> P { ((p.0 - self.origin.0) as f32, (p.1 - self.origin.1) as f32) }
    /// Điểm ảnh logic, không phụ thuộc cỡ cửa sổ.
    fn logic(&self, p: (i32, i32)) -> P { let q = self.local(p); (q.0 / self.k, q.1 / self.k) }
    /// Dòng RAM, SSD có nút đang được trỏ vào.
    fn hovered(&self) -> Option<Hot> { (0..DEVS).find(|&i| self.s.looks[DEVICE + i].hover).map(Hot::Dev) }
    fn within(&self, p: (i32, i32), r: R) -> bool {
        let (x, y) = self.local(p);
        x >= r[0] * self.k && x < r[2] * self.k && y >= r[1] * self.k && y < r[3] * self.k
    }
}
unsafe fn redraw(h: HWND, r: R, grow: f32) {
    if let Some(r) = with(|a| a.area(r, grow)) { InvalidateRect(h, &r, 0); }
}

unsafe fn redraw_control(h: HWND, i: usize) {
    if let Some(r) = with(|a| a.s.control(i)) { redraw(h, r, 1.0) }
    // Điểm được chọn còn làm sáng ô số của nó.
    if i >= POINT { redraw(h, RIGHT_AREA, 0.0) }
}

unsafe fn tray(h: HWND, action: NOTIFY_ICON_MESSAGE) {
    let Some((icon, tip)) = with(|a| (a.icon, match &a.s.status {
        Some(s) => {
            let n = |v: f32| if v.is_finite() { format!("{v:.0}") } else { "--".into() };
            format!("CPU {}°C, quạt {}%\nVGA {}°C, quạt {}%", n(s.cpu), n(s.fan), n(a.s.live.gpu_temp), n(a.s.live.gpu_fan))
        }
        None => "Chỉnh quạt: đang dừng, BIOS điều khiển".into(),
    })) else { return };
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = h;
    d.uID = 1;
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = TRAY;
    d.hIcon = icon;
    for (o, c) in d.szTip.iter_mut().zip(tip.encode_utf16().take(127)) { *o = c }
    Shell_NotifyIconW(action, &d);
}
/// Biểu tượng của app, nằm sẵn trong file exe; `small` là cỡ nhỏ cho khay hệ thống và góc cửa sổ.
unsafe fn app_icon(small: bool) -> HICON {
    let (w, h) = if small { (SM_CXSMICON, SM_CYSMICON) } else { (SM_CXICON, SM_CYICON) };
    LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, GetSystemMetrics(w), GetSystemMetrics(h), LR_DEFAULTCOLOR) as _
}

/// Đọc số liệu mới, mỗi giây một lần.
unsafe fn refresh(h: HWND) {
    let visible = IsWindowVisible(h) != 0 && IsIconic(h) == 0;
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    let under = WindowFromPoint(p);
    let Some((power, ready, tags, closed, failed)) = with(|a| {
        let s = status::read(&a.log);
        a.busy = if s.is_some() != a.s.status.is_some() { 0 } else { a.busy.saturating_sub(1) };
        a.starting &= s.is_none();
        let failed = a.starting && a.busy == 0;
        a.starting &= !failed;
        for (i, fan) in a.s.fans.iter_mut().enumerate() { fan.follow(i, &a.log, s.as_ref(), a.grab.as_ref().is_some_and(|g| g.tab == i)) }
        a.tick_count = a.tick_count.wrapping_add(1);
        let shown = |s: &State| s.temperatures().iter().map(|t| t.value.round() as i32).collect::<Vec<_>>();
        let (old, was) = (shown(&a.s), a.s.status.is_some());
        a.s.status = s;
        a.s.busy = a.busy > 0;
        // Chế độ không còn là Tùy chỉnh, hoặc card không chỉnh được nữa, thì đóng bảng sửa.
        let closed = a.s.editing && !(a.s.custom() && a.s.enabled(MODE));
        if closed { a.s.editing = false; a.s.knob = None }
        // Khi ẩn chỉ cần số của VGA cho biểu tượng khay, đọc thưa hơn.
        if visible || a.tick_count % 5 == 0 { a.s.live = a.system.read() }
        if visible { a.s.health = devices::health() }
        // Cổng ở mặt sau chỉ cần đọc khi đang nhìn vào chúng.
        let io = ports::latest(visible && a.s.rear());
        let moved = *io != *a.s.io;
        a.s.io = io;
        for (l, b) in a.s.looks.iter_mut().zip(&a.buttons) { l.hover &= *b == under }
        // Con trỏ ra thẳng ngoài cửa sổ từ một nút thì cửa sổ không được báo.
        let left = matches!(a.s.hot, Some(Hot::Dev(i)) if !a.s.looks[DEVICE + i].hover) && under != h;
        if left { a.s.hot = None }
        (a.buttons[POWER], a.busy == 0, moved || left || old != shown(&a.s) || was != a.s.status.is_some() || a.s.hot.is_some() || a.s.machine.laptop, closed, failed.then(|| status::failure(&a.log)))
    }) else { return };
    tray(h, NIM_MODIFY);
    if closed && drop_knob(h) { ReleaseCapture(); }
    place_controls(h);
    EnableWindow(power, ready as i32);
    if !visible { return }
    for r in [TITLE_AREA, LEFT_AREA, PORT_AREA, RIGHT_AREA] { redraw(h, r, 0.0) }
    if tags { redraw(h, VIEW, 0.0) }
    if let Some(why) = failed { alert(h, &format!("App chỉnh quạt chưa chạy được, BIOS vẫn đang chỉnh quạt.\n\n{}", why.unwrap_or("Hãy bấm bật lại và đồng ý khi Windows hỏi quyền admin.".into()))) }
}
unsafe fn animations() -> bool {
    let mut on: i32 = 1;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as _, 0);
    on != 0
}
/// Cánh quạt chỉ quay khi cửa sổ đang được dùng, để không tốn máy lúc chơi game.
unsafe fn spin(h: HWND, active: bool) {
    if active && animations() {
        with(|a| a.spun = Instant::now());
        SetTimer(h, T_SPIN, TICK_MS, None);
        return;
    }
    KillTimer(h, T_SPIN);
    let r = with(|a| {
        a.spin.blur = 0.0;
        (std::mem::replace(&mut a.s.blur, 0.0) > 0.0 && a.s.shows_rotor(a.k)).then(|| a.s.rotor_bounds(a.k).map(|v| v / a.k))
    }).flatten();
    if let Some(r) = r { redraw(h, r, 0.0) }
}
/// Bắt đầu trượt RAM, SSD hoặc xoay main về thẳng.
unsafe fn start_move(h: HWND) {
    with(|a| a.tick = Instant::now());
    SetTimer(h, T_MOVE, 15, None);
}
unsafe fn step_move(h: HWND) {
    let quick = !animations();
    let done = with(|a| {
        let dt = if quick { 99.0 } else { a.tick.elapsed().as_secs_f32().min(0.1) };
        a.tick = Instant::now();
        let mut done = true;
        for i in 0..DEVS {
            let (goal, v) = (a.want[i] as i32 as f32, a.slide[i]);
            let v = if v < goal { (v + dt / SLIDE).min(goal) } else { (v - dt / SLIDE).max(goal) };
            a.slide[i] = v;
            let t = v.clamp(0.0, 1.0);
            a.s.plugged[i] = t * t * (3.0 - 2.0 * t);
            done &= v == goal;
        }
        if let Some((yaw, pitch, spin)) = a.goal {
            let k = 1.0 - (-dt * 9.0).exp();
            // Xoay theo chiều ngắn hơn.
            let turn = (yaw - a.s.yaw + 540.0).rem_euclid(360.0) - 180.0;
            a.s.yaw += turn * k;
            let twist = (spin - a.s.spin + 540.0).rem_euclid(360.0) - 180.0;
            a.s.spin += twist * k;
            a.s.pitch += (pitch - a.s.pitch) * k;
            a.s.zoom += (1.0 - a.s.zoom) * k;
            if turn.abs() + twist.abs() + (pitch - a.s.pitch).abs() + 40.0 * (a.s.zoom - 1.0).abs() < 0.3 {
                (a.s.yaw, a.s.pitch, a.s.spin, a.s.zoom, a.goal) = (yaw, pitch, spin, 1.0, None);
            }
        }
        // Nắp laptop mở chậm hơn một chút.
        a.s.lid += (a.lid - a.s.lid) * (1.0 - (-dt * 5.0).exp());
        if (a.lid - a.s.lid).abs() < 0.3 { a.s.lid = a.lid }
        done && a.goal.is_none() && a.s.lid == a.lid
    });
    if done != Some(false) {
        KillTimer(h, T_MOVE);
        // Vừa quay tới mặt cổng sau thì gọi luồng đọc cổng dậy ngay.
        with(|a| ports::latest(a.s.rear()));
    }
    redraw(h, VIEW, 0.0);
    redraw(h, LEFT_AREA, 0.0);
}
/// Xoay main tới một góc nhìn có sẵn.
unsafe fn look_from(h: HWND, i: usize) {
    with(|a| {
        let (_, yaw, pitch, spin, lid) = a.s.angle(i);
        (a.goal, a.lid) = (Some((yaw, pitch, spin)), lid);
        a.s.hot = None;
        a.s.disc = i == REAR || a.s.machine.laptop;
    });
    start_move(h);
}
/// Mở hoặc đóng nắp laptop, giữ nguyên góc đang nhìn.
unsafe fn move_lid(h: HWND, i: usize) {
    with(|a| a.lid = LIDS[i].1);
    start_move(h);
}
/// Cắm hoặc rút thiết bị trên hình.
unsafe fn toggle_device(h: HWND, i: usize) {
    with(|a| { a.want[i] = !a.want[i]; a.slide[i] = a.slide[i].clamp(0.0, 1.0) });
    start_move(h);
}

/// Tính lại tỉ lệ, phông chữ và chỗ của các nút theo cỡ cửa sổ.
unsafe fn layout(h: HWND) {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    if r.right <= 0 || r.bottom <= 0 { return }
    with(|a| {
        let (w, d) = (r.right as f32, r.bottom as f32);
        let k = (w / SIZE.0).min(d / SIZE.1);
        if k != a.k { a.k = k; a.fonts = Fonts::new(k) }
        a.origin = (((w - SIZE.0 * k) / 2.0) as i32, ((d - SIZE.1 * k) / 2.0) as i32);
    });
    place_controls(h);
    InvalidateRect(h, null(), 0);
}
/// Đặt các nút vào chỗ, ẩn những nút không dùng lúc này.
unsafe fn place_controls(h: HWND) {
    let Some(all) = with(|a| std::array::from_fn::<_, COUNT, _>(|i| (a.buttons[i], a.area(a.s.control(i), 0.0), a.s.has_control(i), a.s.enabled(i)))) else { return };
    let focus = GetFocus();
    let Some((tab, mode)) = with(|a| (a.s.tab, a.s.fan().mode)) else { return };
    for (i, (b, r, on, enabled)) in all.into_iter().enumerate() {
        // Nút sắp ẩn hoặc tắt mà đang giữ bàn phím thì chuyển cho nút còn dùng được.
        if (!on || !enabled) && b == focus { SetFocus(if all[EDIT].2 { all[EDIT].0 } else if all[MODE + mode].3 { all[MODE + mode].0 } else { all[TAB + tab].0 }); }
        // Chỉ các nút chế độ mới bị tắt; nút bật/dừng do chỗ khác lo.
        if (MODE..EDIT).contains(&i) && (IsWindowEnabled(b) != 0) != enabled { EnableWindow(b, enabled as i32); }
        let mut now: RECT = std::mem::zeroed();
        GetWindowRect(b, &mut now);
        MapWindowPoints(null_mut(), h, &mut now as *mut RECT as _, 2);
        if (now.left, now.top, now.right, now.bottom) != (r.left, r.top, r.right, r.bottom) { MoveWindow(b, r.left, r.top, r.right - r.left, r.bottom - r.top, 0); }
        if on != (GetWindowLongW(b, GWL_STYLE) as u32 & WS_VISIBLE != 0) {
            ShowWindow(b, if on { SW_SHOWNA } else { SW_HIDE });
            if !on { with(|a| a.s.looks[i] = Look::default()); }
        }
    }
}
unsafe fn alert(h: HWND, s: &str) { MessageBoxW(h, wide(s).as_ptr(), wide("Chỉnh quạt").as_ptr(), MB_ICONERROR); }
/// Bật hoặc dừng app chạy ngầm (cần quyền admin).
unsafe fn toggle_power(h: HWND) {
    let on = with(|a| a.s.status.is_some()).unwrap_or(false);
    // Laptop đã biết có đường đọc và chỉnh quạt riêng, không cần PawnIO.
    if !on && !fancore::hw::pawnio_dll().exists() && !fancore::lenovo::needs_no_pawnio() {
        return alert(h, "Máy này chưa cài PawnIO, driver để đọc cảm biến và chỉnh quạt.\n\nHãy tải bản cài ở pawnio.eu, cài xong rồi bấm bật lại.");
    }
    let Some((button, exe, args)) = with(|a| {
        a.busy = 12;
        a.starting = !on;
        a.s.busy = true;
        (a.buttons[POWER], a.exe.clone(), if a.s.status.is_some() { "stop".to_string() } else { format!("run \"{}\"", a.log) })
    }) else { return };
    EnableWindow(button, 0);
    redraw_control(h, POWER);
    let r = ShellExecuteW(h, wide("runas").as_ptr(), wide(&exe).as_ptr(), wide(&args).as_ptr(), null(), SW_HIDE);
    if r as isize <= 32 {
        with(|a| { a.busy = 1; a.starting = false });
        alert(h, "Không chạy được fand.exe bằng quyền admin.");
    }
}
/// fand đang dừng nhưng lần mở máy sau vẫn sẽ tự bật (nó thoát vì lỗi, bị tắt ngang, hoặc bộ cài đặt dừng).
fn can_forget() -> bool {
    with(|a| a.s.status.is_none()).unwrap_or(false) && fancore::hw::wanted_file().exists()
}
/// `fand stop` xóa trạng thái bật (cần quyền admin).
unsafe fn forget(h: HWND) {
    let Some(exe) = with(|a| a.exe.clone()) else { return };
    let r = ShellExecuteW(h, wide("runas").as_ptr(), wide(&exe).as_ptr(), wide("stop").as_ptr(), null(), SW_HIDE);
    if r as isize <= 32 { alert(h, "Không chạy được fand.exe bằng quyền admin.") }
}
/// Hỏi người dùng quạt CPU cắm ở cổng nào. fand sẽ thử cổng đó trước khi chỉnh thật.
unsafe fn pick_fan(h: HWND) {
    let Some((r, chip, now, fans)) = with(|a| { let s = a.s.status.as_ref()?; Some((a.area(a.s.control(PICK), 0.0), s.chip.clone(), s.channel, s.fans.clone())) }).flatten() else { return };
    let menu = CreatePopupMenu();
    for (i, f) in fans.iter().enumerate().filter(|(_, f)| f.writable) {
        let speed = if f.rpm > 0.0 { format!("{:.0} vòng/phút", f.rpm) } else { "không báo tốc độ".into() };
        AppendMenuW(menu, MF_STRING | if now == Some(i) { MF_CHECKED } else { 0 }, FAN0 + i, wide(&format!("{}: {speed}", f.name)).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING | if now.is_none() { MF_CHECKED } else { 0 }, FAN0 + fans.len(), wide("Không chỉnh, để BIOS lo").as_ptr());
    let mut p = POINT { x: r.left, y: r.bottom };
    ClientToScreen(h, &mut p);
    let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, null()) as usize;
    DestroyMenu(menu);
    let Some(i) = picked.checked_sub(FAN0) else { return };
    let text = match fans.get(i) {
        None => "bios".into(),
        Some(f) => {
            let check = if f.rpm > 0.0 { "Nếu quạt không nghe lời, app trả quạt về BIOS." } else { "Cổng này không báo tốc độ nên app KHÔNG kiểm được quạt có nghe lời không. Chỉ chọn khi bạn chắc chắn." };
            let ask = format!("{} là quạt gắn trên tản nhiệt CPU?\n\nApp sẽ thử khoảng 20 giây: quạt chạy nhanh hết cỡ rồi chậm lại. {check}\n\nĐừng chọn cổng của bơm tản nhiệt nước. Không chắc thì bấm No, BIOS vẫn chỉnh quạt.", f.name);
            if MessageBoxW(h, wide(&ask).as_ptr(), wide("Chọn quạt CPU").as_ptr(), MB_YESNO | MB_ICONQUESTION) != IDYES { return }
            format!("{chip}:{i}")
        }
    };
    if with(|a| std::fs::write(format!("{}.fan", a.log), &text).is_ok()) == Some(false) { alert(h, "Không lưu được cổng quạt.") }
}
/// Đổi thẻ CPU / VGA. Đang kéo dở thì lưu vào đúng quạt đó rồi mới đổi, và đóng bảng sửa.
unsafe fn switch_tab(h: HWND, tab: usize) {
    if drop_knob(h) { ReleaseCapture(); }
    let names = with(|a| {
        if a.s.tab == tab { return None }
        (a.s.tab, a.s.editing, a.s.knob) = (tab, false, None);
        let tab = a.s.which();
        Some(std::array::from_fn::<_, 6, _>(|i| (a.buttons[MODE + i], mode_label(tab, i))))
    }).flatten();
    for (b, s) in names.into_iter().flatten() { SetWindowTextW(b, wide(&s).as_ptr()); }
    place_controls(h);
    redraw(h, RIGHT_AREA, 0.0);
}
/// Tên nút chế độ cho trình đọc màn hình.
fn mode_label(tab: usize, i: usize) -> String {
    let name = if tab == LAPTOP && i == 2 && fancore::lenovo::lenovo_laptop() { "Hiệu năng" } else { KINDS[tab].modes[i].1 };
    format!("Chế độ quạt {}: {name}", KINDS[tab].name)
}
unsafe fn choose_mode(h: HWND, i: usize) {
    // Lần đầu đổi chế độ của laptop thì hỏi chủ máy.
    let ask = with(|a| (matches!(a.s.which(), LAPTOP | THINKPAD | THINKPAD_VGA) && i > 0 && a.s.enabled(MODE + i)).then(|| (format!("{}.lok", a.log), a.s.lenovo, a.s.thinkpad))).flatten();
    if let Some((ok, lenovo, thinkpad)) = ask.filter(|p| !std::path::Path::new(&p.0).exists()) {
        let (maker, tool) = if lenovo { ("Lenovo", "Lenovo Vantage") } else { ("MSI", "MSI Center") };
        let text = &if thinkpad {
            "Chỉnh quạt ThinkPad là tính năng thử nghiệm, mới được thử trên một máy.\n\nApp đặt mức quạt (1 đến 7) thẳng vào chip điều khiển của máy và trả về tự động khi dừng. Hãy tắt phần mềm quạt khác như TPFanControl trước. Nếu máy có gì lạ, bấm Dừng chỉnh quạt rồi khởi động lại máy.\n\nBạn đồng ý thử trên máy này?".to_string()
        } else { format!("Chỉnh quạt laptop {maker} là tính năng thử nghiệm, chưa được thử trên nhiều máy.\n\nApp chỉ đổi giữa các chế độ có sẵn của {maker} và trả lại như cũ khi dừng. Hãy đóng {tool} trước. Nếu máy có gì lạ, bấm Dừng chỉnh quạt rồi khởi động lại máy.\n\nBạn đồng ý thử trên máy này?") };
        if MessageBoxW(h, wide(text).as_ptr(), wide("Chỉnh quạt laptop").as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES { return }
        let _ = std::fs::write(&ok, "1");
    }
    let r = with(|a| {
        let tab = a.s.which();
        if !a.s.enabled(MODE + i) { return true }
        let ok = a.s.fans[tab].choose(tab, &a.log, i);
        // Vừa chọn Tùy chỉnh thì mở luôn bảng sửa đường quạt.
        if ok { a.s.editing = a.s.custom(); a.s.knob = None }
        ok
    });
    place_controls(h);
    redraw(h, RIGHT_AREA, 0.0);
    if r == Some(false) { alert(h, "Không lưu được chế độ quạt.") }
}
/// Mở hoặc đóng bảng sửa đường quạt.
unsafe fn toggle_editor(h: HWND) {
    with(|a| { a.s.editing = !a.s.editing && a.s.custom(); a.s.knob = None });
    place_controls(h);
    redraw(h, RIGHT_AREA, 0.0);
}
/// Lưu đường quạt của CPU hoặc VGA.
unsafe fn save_curve(h: HWND, tab: usize) {
    let r = with(|a| a.s.fans[tab].save(tab, &a.log));
    place_controls(h);
    redraw(h, RIGHT_AREA, 0.0);
    if r == Some(false) { alert(h, "Không lưu được đường quạt.") }
}
/// Phím mũi tên trên một điểm của đường quạt: đổi 1 °C hoặc 1%.
unsafe fn nudge(h: HWND, i: usize, key: usize) {
    let (t, d) = match key as u16 { VK_LEFT => (-1.0, 0.0), VK_RIGHT => (1.0, 0.0), VK_UP => (0.0, 1.0), VK_DOWN => (0.0, -1.0), _ => return };
    let tab = with(|a| { let tab = a.s.which(); let p = a.s.fans[tab].curve[i]; a.s.fans[tab].move_point(tab, i, (p.0 + t, p.1 + d)); tab });
    if let Some(tab) = tab { save_curve(h, tab) }
}
/// Các điểm là nút thật để dùng được bằng bàn phím, nhưng chuột thì đi xuyên qua tới cửa sổ chính.
unsafe extern "system" fn knob_proc(b: HWND, m: u32, w: WPARAM, l: LPARAM, i: usize, _: usize) -> LRESULT {
    match m {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_GETDLGCODE => DefSubclassProc(b, m, w, l) | DLGC_WANTARROWS as LRESULT,
        WM_KEYDOWN if [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN].contains(&(w as u16)) => { nudge(GetParent(b), i, w); 0 }
        _ => DefSubclassProc(b, m, w, l),
    }
}
/// Kết thúc việc kéo một điểm và lưu lại.
unsafe fn drop_knob(h: HWND) -> bool {
    let moved = with(|a| a.grab.take().map(|g| (g.tab, g.moved))).flatten();
    if let Some((tab, true)) = moved { save_curve(h, tab) }
    moved.is_some()
}
unsafe fn show(h: HWND) { ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW }); SetForegroundWindow(h); }

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    with(|a| scene::paint(dc, ps.rcPaint, a.origin, a.k, &a.s, &a.fonts, &a.art));
    EndPaint(h, &ps);
}
/// Nút không tự vẽ: chỉ báo trạng thái để cửa sổ chính vẽ lại chỗ đó.
unsafe fn button_changed(h: HWND, d: &DRAWITEMSTRUCT) {
    let i = (d.CtlID as usize).wrapping_sub(BUTTON0);
    let has = |f| d.itemState & f != 0;
    let changed = with(|a| {
        let Some(l) = a.s.looks.get_mut(i) else { return false };
        let new = Look { focus: has(ODS_FOCUS) && !has(ODS_NOFOCUSRECT), down: has(ODS_SELECTED), off: has(ODS_DISABLED), ..*l };
        std::mem::replace(l, new) != new
    });
    if changed == Some(true) { redraw_control(h, i) }
}
unsafe fn hover(h: HWND, over: HWND) {
    let changed = with(|a| {
        let mut v = vec![];
        for i in 0..COUNT {
            let on = a.buttons[i] == over;
            if std::mem::replace(&mut a.s.looks[i].hover, on) != on { v.push(i) }
        }
        v
    });
    let changed = changed.unwrap_or_default();
    if changed.iter().any(|i| (DEVICE..POWER).contains(i)) { point_at(h, |a| a.hovered()) }
    for i in changed { redraw_control(h, i) }
}
/// Ghi lại thứ đang nằm dưới con trỏ để hiện bảng thông số của nó.
unsafe fn point_at(h: HWND, find: impl FnOnce(&App) -> Option<Hot>) {
    let changed = with(|a| { let hot = find(a); std::mem::replace(&mut a.s.hot, hot) != hot });
    if changed == Some(true) { redraw(h, PORT_AREA, 0.0); redraw(h, VIEW, 0.0) }
}
fn point(l: LPARAM) -> (i32, i32) { (l as i16 as i32, (l >> 16) as i16 as i32) }
unsafe fn cursor(h: HWND) -> (i32, i32) {
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    ScreenToClient(h, &mut p);
    (p.x, p.y)
}
/// Con trỏ có trên khung main không, và trên thiết bị nào.
fn target(p: (i32, i32)) -> Option<Option<usize>> {
    with(|a| a.within(p, VIEW).then(|| a.s.device_at(a.local(p), a.k))).flatten()
}
/// Điểm của đường quạt nằm dưới con trỏ.
fn knob(p: (i32, i32)) -> Option<usize> { with(|a| a.s.knob_at(a.logic(p))).flatten() }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return 1,
        WM_SIZE => layout(h),
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
            let (w, d) = (m.rcWork.right - m.rcWork.left, m.rcWork.bottom - m.rcWork.top);
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (860 * dpi / 96).min(w), y: (540 * dpi / 96).min(d) };
        }
        WM_TIMER if w == T_SPIN => {
            let r = with(|a| {
                let dt = a.spun.elapsed().as_secs_f32();
                if dt < MIN_GAP { return None }
                a.spun = Instant::now();
                let before = a.spin;
                a.spin.step(a.s.status.as_ref().map_or(0.0, |s| s.chipset_rpm), dt);
                if a.spin == before { return None }
                (a.s.rotor, a.s.blur) = (a.spin.angle, a.spin.blur);
                if !a.s.shows_rotor(a.k) { return None }
                Some(a.s.rotor_bounds(a.k).map(|v| v / a.k))
            }).flatten();
            if let Some(r) = r { redraw(h, r, 0.0) }
        }
        WM_TIMER if w == T_MOVE => step_move(h),
        WM_TIMER => refresh(h),
        WM_ACTIVATE => spin(h, w & 0xFFFF != 0 && w >> 16 == 0),
        WM_CTLCOLORBTN => return GetStockObject(NULL_BRUSH) as LRESULT,
        WM_DRAWITEM => { button_changed(h, &*(l as *const DRAWITEMSTRUCT)); return 1 }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if knob(point(l)).is_some() => {
            let i = knob(point(l)).unwrap_or(0);
            let b = with(|a| { a.grab = Some(Grab { tab: a.s.which(), i, curve: a.s.fan().curve, start: a.logic(point(l)), moved: false }); a.s.knob = Some(i); a.buttons[POINT + i] });
            if let Some(b) = b { SetFocus(b); }
            SetCapture(h);
            redraw(h, RIGHT_AREA, 0.0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if target(point(l)).is_some() => {
            if m == WM_LBUTTONDBLCLK && target(point(l)) == Some(None) {
                look_from(h, if with(|a| a.s.disc && a.s.machine.photo) == Some(true) { REAR } else { 0 });
            } else {
                with(|a| { a.goal = None; a.drag = Some(Drag { last: point(l), start: point(l), moved: false }) });
                SetCapture(h);
            }
        }
        WM_MOUSEMOVE => {
            let p = point(l);
            let moved = with(|a| {
                let now = a.logic(p);
                let g = a.grab.as_mut()?;
                g.moved |= (now.0 - g.start.0).hypot(now.1 - g.start.1) > 3.0;
                if !g.moved { return Some(false) }
                // Luôn tính từ đường quạt lúc bắt đầu, để kéo quá tay rồi kéo về thì các điểm khác cũng về chỗ cũ.
                let fan = &mut a.s.fans[g.tab];
                let ((t0, d0), (t1, d1)) = (from_plot(g.start, fan.floor), from_plot(now, fan.floor));
                let (t, d) = g.curve[g.i];
                let before = std::mem::replace(&mut fan.curve, g.curve);
                fan.move_point(g.tab, g.i, (t + t1 - t0, d + d1 - d0));
                Some(fan.curve != before)
            }).flatten();
            if let Some(moved) = moved {
                if moved { redraw(h, RIGHT_AREA, 0.0) }
                return 0;
            }
            let near = knob(p);
            if with(|a| std::mem::replace(&mut a.s.knob, near) != near) == Some(true) { redraw(h, RIGHT_AREA, 0.0) }
            let turned = with(|a| {
                let k = a.k;
                let d = a.drag.as_mut()?;
                d.moved |= (p.0 - d.start.0).abs().max((p.1 - d.start.1).abs()) as f32 > 4.0 * k;
                if !d.moved { return Some(false) }
                let (dx, dy) = ((p.0 - d.last.0) as f32 / k, (p.1 - d.last.1) as f32 / k);
                d.last = p;
                // Khi main đang nằm xoay mặt cổng ra trước thì kéo ngang là xoay nó như đĩa.
                if a.s.disc { a.s.spin = (a.s.spin - dx * 0.4 + 540.0).rem_euclid(360.0) - 180.0 } else { a.s.yaw = (a.s.yaw + dx * 0.4) % 360.0 }
                a.s.pitch = (a.s.pitch - dy * 0.4).clamp(-85.0, 85.0);
                Some(true)
            }).flatten();
            match turned {
                Some(true) => { redraw(h, VIEW, 0.0); redraw(h, LEFT_AREA, 0.0) }
                Some(false) => {}
                None => {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                    point_at(h, |a| (0..a.s.ports().len()).find(|&i| a.within(p, PORTS[i])).map(Hot::Port).or_else(|| if a.within(p, VIEW) { a.s.device_at(a.local(p), a.k).map(Hot::Dev) } else { None }));
                }
            }
        }
        WM_MOUSELEAVE => {
            if with(|a| a.grab.is_none() && a.s.knob.take().is_some()) == Some(true) { redraw(h, RIGHT_AREA, 0.0) }
            point_at(h, |a| a.hovered());
        }
        WM_LBUTTONUP if with(|a| a.grab.is_some()) == Some(true) => { drop_knob(h); ReleaseCapture(); }
        WM_LBUTTONUP => {
            let click = with(|a| a.drag.take().is_some_and(|d| !d.moved)).unwrap_or(false);
            ReleaseCapture();
            if let (true, Some(Some(i))) = (click, target(point(l))) { toggle_device(h, i) }
        }
        WM_CAPTURECHANGED => { with(|a| a.drag = None); drop_knob(h); }
        WM_MOUSEWHEEL if target(cursor(h)).is_some() => {
            with(|a| { a.goal = None; a.s.zoom = (a.s.zoom * 1.12f32.powf((w >> 16) as i16 as f32 / 120.0)).clamp(0.6, 3.0) });
            redraw(h, VIEW, 0.0);
        }
        WM_SETCURSOR if l & 0xFFFF == HTCLIENT as isize => {
            hover(h, w as HWND);
            let over = if w == h as usize { target(cursor(h)) } else { None };
            let hand = w != h as usize || matches!(over, Some(Some(_))) || knob(cursor(h)).is_some();
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else if over.is_some() { IDC_SIZEALL } else { IDC_ARROW }));
            return 1;
        }
        WM_COMMAND => match w & 0xFFFF {
            i if (BUTTON0..BUTTON0 + COUNT).contains(&i) => match i - BUTTON0 {
                i if i < SHOWN => look_from(h, i),
                i if i < DEVICE && with(|a| a.s.machine.laptop) == Some(true) => move_lid(h, i - SHOWN),
                i if i < DEVICE => { with(|a| a.s.shown = i - SHOWN); redraw(h, LEFT_AREA, 0.0); redraw(h, VIEW, 0.0) }
                i if i < POWER => toggle_device(h, i - DEVICE),
                POWER => toggle_power(h),
                EDIT => toggle_editor(h),
                RESET => { if let Some(tab) = with(|a| { let tab = a.s.which(); a.s.fans[tab].reset(tab); tab }) { save_curve(h, tab) } }
                PICK => pick_fan(h),
                i if i < EDIT => choose_mode(h, i - MODE),
                i if i >= TAB => switch_tab(h, i - TAB),
                _ => {}
            },
            SHOW => show(h),
            FORGET => forget(h),
            QUIT => { DestroyWindow(h); }
            _ => {}
        },
        TRAY => match l as u32 {
            WM_LBUTTONUP => show(h),
            WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, SHOW, wide("Mở cửa sổ").as_ptr());
                if can_forget() { AppendMenuW(menu, MF_STRING, FORGET, wide(FORGET_TEXT).as_ptr()); }
                AppendMenuW(menu, MF_STRING, QUIT, wide("Đóng giao diện (quạt vẫn được chỉnh)").as_ptr());
                let mut p: POINT = std::mem::zeroed();
                GetCursorPos(&mut p);
                SetForegroundWindow(h);
                TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
                DestroyMenu(menu);
            }
            _ => {}
        },
        WM_INITMENUPOPUP => {
            EnableMenuItem(GetSystemMenu(h, 0), FORGET_SYS as u32, MF_BYCOMMAND | if can_forget() { MF_ENABLED } else { MF_GRAYED });
            return DefWindowProcW(h, m, w, l);
        }
        WM_SYSCOMMAND if w & 0xFFF0 == FORGET_SYS => forget(h),
        WM_CLOSE => { spin(h, false); ShowWindow(h, SW_HIDE); }
        WM_DESTROY => { tray(h, NIM_DELETE); PostQuitMessage(0) }
        // Explorer khởi động lại thì phải thêm lại biểu tượng khay.
        _ if m != 0 && with(|a| a.taskbar) == Some(m) => tray(h, NIM_ADD),
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

/// Đường dẫn của fand.exe và của file nhật ký.
fn paths() -> Option<(String, String)> {
    let a: Vec<String> = std::env::args().collect();
    if let [_, exe, log] = &a[..] { return Some((exe.clone(), log.clone())) }
    let exe = std::env::current_exe().ok()?.with_file_name("fand.exe");
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("CpuFanControl3D");
    std::fs::create_dir_all(&dir).ok()?;
    exe.exists().then(|| (exe.to_string_lossy().into_owned(), dir.join("quat.log").to_string_lossy().into_owned()))
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let title = wide("Chỉnh quạt");
        let class = wide("FanUiWindow");
        let hidden = std::env::args().any(|a| a == "--tray");
        let other = FindWindowW(class.as_ptr(), null());
        if !other.is_null() {
            if !hidden { show(other) }
            return;
        }
        let Some((exe, log)) = paths() else { return alert(null_mut(), "Không thấy fand.exe. Hãy để fand.exe và fanui.exe trong cùng một thư mục.") };
        let inst = GetModuleHandleW(null());
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.style = CS_DBLCLKS;
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        wc.hIcon = app_icon(false);
        let icon = app_icon(true);
        wc.hIconSm = icon;
        RegisterClassExW(&wc);
        let h = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 400, 300, null_mut(), null_mut(), inst, null());

        let status = status::read(&log);
        let system = System::new();
        let (devices, info) = (devices::read(), system::info());
        let mut machine = Machine::new(&info.board, &devices);
        machine.cyborg = machine.laptop && fanui::cyborg::is(&info.product);
        let want = std::array::from_fn(|i| machine.rows.get(i).is_some_and(|r| r.filled));
        let fans = [CPU, VGA, LAPTOP, THINKPAD, THINKPAD_VGA].map(|i| FanSet::load(i, &log, status.as_ref()));
        let mut names: Vec<String> = if machine.laptop { fanui::laptop::ANGLES.iter().map(|a| a.0).chain(LIDS.map(|l| l.0)).map(String::from).collect() }
            else { ANGLES.iter().map(|a| a.0).chain(["Hiện nhiệt độ trên main", "Hiện tên các cổng trên main"]).map(String::from).collect() };
        names.extend((0..DEVS).map(|i| machine.rows.get(i).map_or(String::new(), |r| format!("{}: cắm hoặc rút trên hình", r.name))));
        names.push("Bật hoặc dừng chỉnh quạt".into());
        let thinkpad = fancore::thinkpad::thinkpad();
        let first = if !machine.laptop { CPU } else if thinkpad { THINKPAD } else { LAPTOP };
        names.extend((0..6).map(|i| mode_label(first, i)));
        names.extend(["Mở hoặc đóng bảng sửa đường quạt", "Đưa đường quạt về mặc định", "Chọn quạt CPU"].map(String::from));
        names.extend((1..=5).map(|i| format!("Điểm {i} của đường quạt")));
        names.extend([first, VGA].map(|i| format!("Quạt {}", KINDS[i].name)));
        let buttons = std::array::from_fn(|i| CreateWindowExW(0, wide("BUTTON").as_ptr(), wide(&names[i]).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32, 0, 0, 10, 10, h, (BUTTON0 + i) as _, inst, null()));
        for (i, b) in buttons[POINT..TAB].iter().enumerate() { SetWindowSubclass(*b, Some(knob_proc), i, 0); }
        // Phím Tab đi từ nút bật/dừng sang hai thẻ rồi mới tới các nút chế độ.
        for (after, b) in [(POWER, TAB), (TAB, TAB + 1)] { SetWindowPos(buttons[b], buttons[after], 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        let (art, spots) = Art::new(&devices, &machine);
        let mut s = State {
            status, live: system.read(), health: devices::health(), info, devices, machine, lenovo: fancore::lenovo::lenovo_laptop(), thinkpad, spots, io: ports::latest(false), fans, tab: CPU, busy: false,
            yaw: 0.0, pitch: 0.0, spin: 0.0, disc: false, zoom: 1.0, lid: 0.0, rotor: 0.0, blur: 0.0, plugged: [0.0; DEVS], looks: [Look::default(); COUNT], shown: 0, hot: None,
            editing: false, knob: None,
        };
        let start = s.angle(1);
        s.disc = s.machine.laptop;
        let app = App {
            exe, log, s, art, fonts: Fonts::new(1.0), system, origin: (0, 0), k: 1.0, buttons, drag: None, grab: None,
            // Lúc mở, từng thiết bị lần lượt được cắm vào.
            want, slide: std::array::from_fn(|i| -0.6 - 0.4 * i as f32), goal: Some((start.1, start.2, start.3)), lid: start.4, tick: Instant::now(),
            spin: Spin::default(), spun: Instant::now(),
            icon, taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), busy: 0, tick_count: 0, starting: false,
        };
        APP.with(|x| *x.borrow_mut() = Some(app));

        // Cỡ gốc theo tỉ lệ màn hình, nhưng không quá 92% vùng làm việc; đặt ở giữa.
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut RECT as _, 0);
        let (aw, ah) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
        let k = (GetDpiForWindow(h) as f32 / 96.0).min(0.92 * aw / SIZE.0).min(0.92 * ah / SIZE.1);
        let mut r = RECT { left: 0, top: 0, right: (SIZE.0 * k) as i32, bottom: (SIZE.1 * k) as i32 };
        AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, GetDpiForWindow(h));
        let (w, ht) = (r.right - r.left, r.bottom - r.top);
        SetWindowPos(h, null_mut(), area.left + (aw as i32 - w) / 2, area.top + ((ah as i32 - ht) / 2).max(0), w, ht, SWP_NOZORDER);
        let bg: COLORREF = (BG & 0xFF) << 16 | BG & 0xFF00 | BG >> 16;
        for (id, v) in [(20, 1u32), (35, bg)] { DwmSetWindowAttribute(h, id, &v as *const u32 as _, 4); }

        AppendMenuW(GetSystemMenu(h, 0), MF_STRING, FORGET_SYS, wide(FORGET_TEXT).as_ptr());
        tray(h, NIM_ADD);
        SetTimer(h, T_STATUS, 1000, None);
        if !hidden { show(h) }
        start_move(h);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(h, &m) == 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        }
    }
}
