//! Công cụ xem thử: vẽ giao diện với số liệu mẫu ra file PNG, không mở cửa sổ, không đụng phần cứng.
//!   preview <file.png> [khóa=giá trị]...
//! Khóa: unit (1.5 như màn hình thật), view (0..3), yaw pitch spin (độ), zoom, rotor, rpm (vệt mờ của quạt chipset), plug=1,0,1 (từng dòng RAM, SSD đang cắm), cpu (nhiệt độ), mode (0..5), edit=1 (bảng đường quạt), knob (0..4), shown (0..1),
//! stopped=1, hot (d0: dòng RAM hoặc SSD, p0: cổng quạt), io=1 (mọi cổng sau đều cắm), focus, hover (số thứ tự nút), cut=x,y,w,h (chỉ lấy phần đó), bench=1 (đo thời gian vẽ).
//! Quạt VGA: tab=vga (xem thẻ VGA), gmode (card em chuan mat toida tuychinh), gstate (card on none bad unknown), gfloor, gwait (giây còn chờ fand), gtemp, gfan.
//! Trên thẻ VGA, edit=1 và knob là của đường quạt VGA.
//! Giả làm máy khác: board (tên main), ram=8,0,8,0 (GB từng khe), nvme sata pcie (số ổ, số khe), cores, state (on pick test bad none), floor, fans (số cổng).
use fanui::devices::{Bus, Devices, Disk, Ram, Slot, SsdHealth};
use fanui::fans::{FanSet, CPU, KINDS, LAPTOP, THINKPAD, THINKPAD_VGA, VGA};
use fanui::layout::Machine;
use fanui::model::DEVS;
use fanui::ports::{self, Display, Jack, JackKind, Net, Ports};
use fanui::status::{Duty, Fan, Gpu, Laptop, Status};
use fanui::{devices, scene, system};

fn png(path: &str, px: &[u32], w: usize, h: usize) -> std::io::Result<()> {
    let crc = |b: &[u8]| !b.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ c >> 1 } else { c >> 1 }));
    let mut raw = vec![];
    for r in px.chunks_exact(w) { raw.push(0); for p in r { raw.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]) } }
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw { a = (a + *v as u32) % 65521; b = (b + a) % 65521 }
    let mut z = vec![0x78, 1];
    let n = raw.chunks(65535).count();
    for (i, c) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == n) as u8);
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend(c);
    }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend((d.len() as u32).to_be_bytes());
        let body = [t, d].concat();
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    chunk(b"IHDR", &[&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, out)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().find_map(|s| s.strip_prefix(k).and_then(|s| s.strip_prefix('=')));
    let num = |k: &str, d: f32| get(k).map_or(d, |s| s.parse().expect("số không hợp lệ"));
    ui(&a[0], &get, &num, num("unit", 1.5))
}

fn ui<'a>(path: &str, get: &impl Fn(&str) -> Option<&'a str>, num: &impl Fn(&str, f32) -> f32, k: f32) {
    use windows_sys::Win32::Graphics::Gdi::*;
    let cpu = num("cpu", 69.0);
    let own = get("board").is_none();
    let duty = match get("state").unwrap_or("on") { "pick" => Duty::Pick, "test" => Duty::Test, "bad" => Duty::Bad, "none" => Duty::ReadOnly, _ => Duty::On };
    let nan = f32::NAN;
    let gmode = get("gmode").unwrap_or("card");
    let gstate = match get("gstate").unwrap_or(if gmode == "card" { "card" } else { "on" }) { "card" => Gpu::Card, "on" => Gpu::On, "none" => Gpu::None, "bad" => Gpu::Bad, _ => Gpu::Unknown };
    let mut status = Status { cpu, fan: 64.0, mode: if cpu >= 88.0 { "Overheat" } else { "Normal" }.into(), system: 48.0, vrm: 55.0, chipset: 61.0, chipset_rpm: num("rpm", 8430.0), pump_rpm: 0.0, sysfan_rpm: 0.0,
        v12: 12.1, v5: 5.02, v33: 3.31, vcore: 1.142, profile: "chuan".into(), socket: 52.0, pcie: 47.0, ccd: 66.0, ram: vec![55.0, 56.0], fans: vec![], channel: Some(0), floor: num("floor", 60.0), chip: "NCT6687D".into(), duty,
        gpu_mode: gmode.into(), gpu_floor: num("gfloor", 40.0), gpu: gstate,
        lap_mode: get("lmode").unwrap_or("may").into(), lap2_mode: get("l2mode").unwrap_or("may").into(), lap: match get("lstate").unwrap_or("none") { "may" => Laptop::Own, "on" => Laptop::On, "hot" => Laptop::Hot, "bad" => Laptop::Bad, _ => Laptop::None } };
    let (mut devices, mut info, mut health) = (devices::read(), system::info(), devices::health());
    if !own {
        let ram: Vec<u32> = get("ram").unwrap_or("8,8").split(',').filter(|s| !s.is_empty()).map(|v| v.parse().expect("ram=8,0,...")).collect();
        let label = |i: usize| format!("DIMM_{}{}", if i < ram.len().div_ceil(2) { 'A' } else { 'B' }, i % ram.len().div_ceil(2) + 1);
        let disk = |bus, i: usize| Disk { model: format!("{} {}", if bus == Bus::Nvme { "Samsung SSD 990 PRO" } else { "WDC WD10EZEX" }, i + 1), gb: 1000, used: 42.0, bus, path: String::new() };
        let (nvme, sata) = (num("nvme", 1.0) as usize, num("sata", 0.0) as usize);
        devices = Devices {
            slots: ram.iter().enumerate().map(|(i, &gb)| Slot { label: label(i), ram: (gb > 0).then(|| Ram { slot: label(i), gb, kind: "DDR4", speed: 3200, millivolts: 1350, maker: "Kingston".into(), part: "KF432C16".into() }) }).collect(),
            m2: vec![], pcie: num("pcie", 1.0) as usize, laptop: get("laptop").is_some(), disks: (0..nvme).map(|i| disk(Bus::Nvme, i)).chain((0..sata).map(|i| disk(Bus::Sata, i))).collect(),
        };
        health = (0..nvme + sata).map(|i| SsdHealth { temp: 41.0 + i as f32, life: if i < nvme { 97.0 } else { nan } }).collect();
        (info.board, info.vendor, info.cpu, info.bios) = (get("board").unwrap_or("").into(), "Intel".into(), "Core i5-12400F".into(), "F20".into());
        info.product = get("board").unwrap_or("").into();
        let n = num("fans", 6.0) as usize;
        status.fans = (0..n).map(|i| Fan { name: ["CPU_FAN", "CPU_OPT", "SYS_FAN1", "SYS_FAN2", "SYS_FAN3", "PUMP"].get(i).map_or(format!("Quạt {}", i + 1), |s| s.to_string()), rpm: [1240.0, 0.0, 880.0, 0.0, 910.0, 0.0][i % 6], duty: 40.0, writable: true }).collect();
        if get("laptop").is_some() { status.fans.truncate(1); for f in &mut status.fans { (f.name, f.rpm, f.duty, f.writable) = ("Quạt laptop".into(), 2162.0, nan, false) } }
        (status.channel, status.chip) = (matches!(duty, Duty::On | Duty::Test | Duty::Bad).then_some(0), "NCT6798D".into());
        (status.chipset_rpm, status.pump_rpm, status.sysfan_rpm, status.pcie, status.ccd, status.vrm) = (nan, nan, nan, nan, nan, nan);
        if get("notemp").is_some() { status.ram.clear() }
    }
    let mut machine = Machine::new(&info.board, &devices);
    machine.cyborg = machine.laptop && fanui::cyborg::is(&info.product);
    let io = if get("io").is_some() {
        let net = |mbps| vec![Net { name: "LAN".into(), up: true, mbps, path: String::new() }];
        let jack = |kind| Jack { name: String::new(), kind, plugged: true, device: String::new() };
        Ports { lan: net(1000), wifi: net(1201), displays: vec![Display { name: "MSI G274".into(), kind: "HDMI", gpu: "AMD".into(), integrated: true }], jacks: [JackKind::LineIn, JackKind::LineOut, JackKind::Mic].map(jack).into() }
    } else { ports::read() };
    let mut looks = [scene::Look::default(); scene::COUNT];
    if let Some(l) = looks.get_mut(num("focus", 99.0) as usize) { l.focus = true }
    if let Some(l) = looks.get_mut(num("hover", 99.0) as usize) { l.hover = true }
    let sys = system::System::new();
    let view = num("view", 0.0) as usize;
    let view = if machine.laptop { let v = fanui::laptop::ANGLES[view]; (v.0, 0.0, v.2, v.1, v.3) } else { let v = scene::ANGLES[view]; (v.0, v.1, v.2, v.3, 0.0) };
    let plug: Vec<f32> = get("plug").map_or(vec![], |s| s.split(',').map(|v| v.parse().expect("plug=1,0")).collect());
    let plugged = std::array::from_fn::<_, DEVS, _>(|i| plug.get(i).copied().unwrap_or(machine.rows.get(i).is_some_and(|r| r.filled) as i32 as f32));
    let (art, spots) = scene::Art::new(&devices, &machine);
    let mut fans = [FanSet::new(CPU, num("mode", 2.0) as usize), FanSet::new(VGA, KINDS[VGA].mode_index(gmode)), FanSet::new(LAPTOP, KINDS[LAPTOP].mode_index(get("lmode").unwrap_or("may"))), FanSet::new(THINKPAD, KINDS[THINKPAD].mode_index(get("lmode").unwrap_or("may"))), FanSet::new(THINKPAD_VGA, KINDS[THINKPAD_VGA].mode_index(get("l2mode").unwrap_or("may")))];
    fans[CPU].floor = num("floor", 60.0);
    fans[CPU].reset(CPU);
    fans[VGA].floor = num("gfloor", 40.0);
    fans[VGA].reset(VGA);
    fans[VGA].wait = num("gwait", 0.0) as u32;
    let state = scene::State {
        status: get("stopped").is_none().then_some(status),
        live: sys.read(), health, info, devices, machine, lenovo: get("lenovo").is_some(), thinkpad: get("thinkpad").is_some(), spots, io: io.into(), fans, tab: if get("tab") == Some("vga") { VGA } else { CPU }, busy: false,
        yaw: num("yaw", view.1), pitch: num("pitch", view.2), spin: num("spin", view.3), disc: false, zoom: num("zoom", 1.0), lid: num("lid", view.4), rotor: num("rotor", 0.0), blur: fanui::spin::rate(num("rpm", 0.0)) * fanui::spin::SHUTTER,
        plugged, looks, shown: num("shown", 0.0) as usize, hot: get("hot").map(|s| { let i = s[1..].parse().expect("hot"); if s.starts_with('d') { scene::Hot::Dev(i) } else { scene::Hot::Port(i) } }),
        editing: get("edit").is_some(), knob: get("knob").map(|s| s.parse().expect("knob")),
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    let mut state = scene::State { live: sys.read(), ..state };
    if let Some(v) = get("gtemp") { state.live.gpu_temp = v.parse().expect("gtemp") }
    if let Some(v) = get("gfan") { state.live.gpu_fan = v.parse().expect("gfan") }
    if own { state.health = devices::health() }
    if let Some(n) = get("cores") { let v = state.live.cores.first().copied().unwrap_or(4000.0); state.live.cores = vec![v; n.parse().expect("cores")] }
    let size = scene::SIZE;
    let c: Vec<i32> = get("cut").map_or(vec![0, 0, (size.0 * k) as i32, (size.1 * k) as i32], |s| s.split(',').map(|v| (v.parse::<f32>().expect("cut=x,y,w,h") * k) as i32).collect());
    let (w, h) = (c[2], c[3]);
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        SelectObject(dc, bmp);
        let fonts = scene::Fonts::new(k);
        let r = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
        let start = std::time::Instant::now();
        let n = 5;
        for _ in 0..n { scene::paint(dc, r, (-c[0], -c[1]), k, &state, &fonts, &art) }
        let _ = GdiFlush();
        if get("bench").is_some() {
            // Thời gian vẽ lại từng phần của cửa sổ, lần nhanh nhất trong 15 lần.
            for (name, a) in [("toàn bộ", [0.0, 0.0, size.0, size.1]), ("khung main", scene::VIEW), ("cánh quạt", state.rotor_bounds(k).map(|v| v / k)), ("cổng quạt", scene::PORT_AREA),
                ("cột trái", scene::LEFT_AREA), ("cột phải", scene::RIGHT_AREA), ("tiêu đề", scene::TITLE_AREA)] {
                let a = a.map(|v| (v * k) as i32);
                let r = windows_sys::Win32::Foundation::RECT { left: a[0], top: a[1], right: a[2], bottom: a[3] };
                let best = (0..15).map(|_| { let t = std::time::Instant::now(); scene::paint(dc, r, (0, 0), k, &state, &fonts, &art); let _ = GdiFlush(); t.elapsed().as_secs_f32() * 1e3 }).fold(f32::MAX, f32::min);
                println!("{name}: {best:.1} ms");
            }
        }
        if get("bench").is_some() {
            let time = |name: &str, f: &mut dyn FnMut()| { let t = std::time::Instant::now(); for _ in 0..20 { f() } println!("{name}: {:.2} ms", t.elapsed().as_secs_f32() * 50.0) };
            time("đọc số liệu Windows", &mut || { sys.read(); });
            time("đọc SSD", &mut || { devices::health(); });
        }
        let (lines, faces) = art.model.size();
        println!("{w}x{h}: {:.1} ms mỗi lần vẽ; main có {lines} đoạn, {faces} mặt", start.elapsed().as_secs_f32() * 1e3 / n as f32);
        let px = std::slice::from_raw_parts(bits as *const u32, w as usize * h as usize);
        png(path, px, w as usize, h as usize).expect("ghi file png");
    }
}
