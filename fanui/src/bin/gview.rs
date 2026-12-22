//! Vẽ riêng mô hình main vẽ tay ra file PNG, không đụng phần cứng.
//!   gview <file.png> [ram=1010] [m2=10] [sata=4] [fans=101] [yaw=độ] [pitch=độ] [zoom=1] [size=936]
//! `ram`, `m2`: mỗi chữ số là một khe, 1 là đang cắm. `size` là bề ngang ảnh (điểm ảnh).
use fanui::{generic, model::*, raster::*};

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
    let Some(path) = a.first() else { return eprintln!("gview <file.png> [ram=1010] [m2=10] [sata=4] [fans=101] [yaw=] [pitch=] [zoom=] [size=]") };
    let get = |k: &str| a.iter().find_map(|s| s.strip_prefix(k).and_then(|s| s.strip_prefix('=')));
    let num = |k: &str, d: f32| get(k).and_then(|s| s.parse().ok()).unwrap_or(d);
    let bits = |k: &str, d: &str| get(k).unwrap_or(d).chars().map(|c| c == '1').collect::<Vec<_>>();
    let shape = generic::Shape { ram: bits("ram", "11"), m2: bits("m2", "1"), sata: num("sata", 4.0) as usize, pcie: num("pcie", 0.0) as usize };
    let (model, spots) = generic::build(&shape);

    let w = (num("size", 936.0) as usize).clamp(100, 4000);
    let h = w * 524 / 624;
    let k = w as f32 / 624.0;
    let (yaw, pitch) = (num("yaw", 0.0), num("pitch", 0.0));
    // Thu phóng như `State::camera`: khối bao của bo mạch phải nằm gọn trong khung.
    let [x0, y0, x1, y1] = spots.hull;
    let flat = Camera::new(yaw, pitch, (0.0, 0.0), 1.0);
    let b = (0..8).map(|i| flat.project([if i & 1 == 0 { x0 - 3.0 } else { x1 + 1.0 }, if i & 2 == 0 { y0 } else { y1 }, if i & 4 == 0 { -6.0 } else { 42.0 }]))
        .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let [l, t, r, d] = [10.0 * k, 6.0 * k, w as f32 - 10.0 * k, h as f32 - 8.0 * k];
    let scale = ((r - l) / (b[2] - b[0])).min((d - t) / (b[3] - b[1])) * num("zoom", 1.0);
    let cam = Camera::new(yaw, pitch, ((l + r - (b[0] + b[2]) * scale) / 2.0, (t + d - (b[1] + b[3]) * scale) / 2.0), scale);

    let fans = bits("fans", "100");
    let header = |i: usize| if fans.get(i) == Some(&true) { HOT } else { 0x9A9A9A };
    let mut installed = [0.0; DEVS];
    for (slot, full) in installed.iter_mut().zip(shape.ram.iter().take(DEVS).chain(&shape.m2)) { *slot = *full as u8 as f32 }
    let look = Look { unit: k, heat: 0xFFFFFF, rotor: 0.0, blur: 0.0, installed, headers: [header(0), header(1), header(2)], plate: (0.0, 1.0), lid: 0.0 };

    let mut px = vec![BG; w * h];
    let start = std::time::Instant::now();
    {
        let mut f = Frame::new(&mut px, 0, 0, w as i32, h as i32);
        let Some(mut s) = Space::new(&mut f, 0.0, 0.0, w as f32, h as f32) else { return };
        model.draw(&mut s, &cam, &look, &[]);
        if !cam.behind() {
            // Chữ nhiệt độ CPU như app viết trong đế CPU.
            let (c, z) = spots.cpu;
            let mut m = Model::default();
            m.group(Group::Cpu);
            let (big, small) = (12.0, 4.2);
            let wide = text_width("62", big);
            let x = c.0 - (wide + 2.0 + text_width("°C", small)) / 2.0;
            m.face(&rect(c.0 - 16.0, c.1 - 15.0, c.0 + 16.0, c.1 + 15.0), z, 0x0A0A0A, 0.7);
            m.text("CPU", (c.0 - text_width("CPU", 3.2) / 2.0, c.1 - 11.0), 3.2, 0.0, z + 0.1, ink(0xB8B8B8, 1.2, 1.0));
            m.text("62", (x, c.1 - 4.5), big, 0.0, z + 0.1, ink(0xFFFFFF, 2.6, 1.0));
            m.text("°C", (x + wide + 2.0, c.1 - 4.5), small, 0.0, z + 0.1, ink(0xFFFFFF, 1.4, 1.0));
            m.draw(&mut s, &cam, &look, &[]);
        }
    }
    let (lines, faces) = model.size();
    println!("{w}x{h}: {:.1} ms; {lines} đoạn, {faces} mặt", start.elapsed().as_secs_f32() * 1e3);
    if let Err(e) = png(path, &px, w, h) { eprintln!("Không ghi được {path}: {e}") }
}
