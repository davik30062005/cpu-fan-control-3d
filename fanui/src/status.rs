//! Đọc nhật ký của app chạy ngầm (fand).
use std::io::{Read, Seek, SeekFrom};
use std::time::{SystemTime, UNIX_EPOCH};

/// Một cổng quạt mà chip trên main đọc được.
#[derive(Clone, Debug, PartialEq)]
pub struct Fan { pub name: String, pub rpm: f32, pub duty: f32, pub writable: bool }
/// App đang làm gì với quạt CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duty {
    /// Đang chỉnh.
    On,
    /// Chưa biết quạt CPU cắm ở cổng nào.
    Pick,
    /// Đang thử xem quạt ở cổng đã chọn có nghe lời không.
    Test,
    /// Thử rồi, quạt không đổi tốc độ.
    Bad,
    /// Chip trên main này chỉ đọc được.
    ReadOnly,
}

/// Quạt VGA đang do ai chỉnh, theo fand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gpu {
    /// Nhật ký không có cột này (fand cũ): coi như chưa chỉnh được.
    #[default]
    Unknown,
    /// Driver của card tự chỉnh.
    Card,
    /// App đang chỉnh.
    On,
    /// Card này không cho chỉnh.
    None,
    /// Card không nghe lời nên app đã trả quạt lại cho card.
    Bad,
}

/// Quạt laptop MSI đang do ai chỉnh, theo fand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Laptop {
    /// Không phải laptop MSI, hoặc app chưa hỗ trợ máy này.
    #[default]
    None,
    /// Máy tự chỉnh, app không đụng vào.
    Own,
    /// App đang giữ một chế độ của máy.
    On,
    /// Chọn êm nhưng CPU nóng nên tạm về tự động.
    Hot,
    /// Máy không làm theo.
    Bad,
}

/// Số liệu mới nhất. Số nào không đo được là NaN.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub cpu: f32, pub fan: f32, pub mode: String,
    pub system: f32, pub vrm: f32, pub chipset: f32,
    pub chipset_rpm: f32, pub pump_rpm: f32, pub sysfan_rpm: f32,
    pub v12: f32, pub v5: f32, pub v33: f32, pub vcore: f32,
    pub profile: String,
    /// Đế CPU, khe PCIe, khối nhân CPU.
    pub socket: f32, pub pcie: f32, pub ccd: f32,
    /// Nhiệt độ của từng thanh RAM có cảm biến, theo thứ tự khe.
    pub ram: Vec<f32>,
    pub fans: Vec<Fan>,
    /// Cổng quạt CPU đang được chỉnh, và mức thấp nhất app cho nó chạy (%).
    pub channel: Option<usize>, pub floor: f32,
    pub chip: String, pub duty: Duty,
    /// Quạt VGA: chế độ fand đang dùng, mức thấp nhất (0 là không chỉnh được), ai đang chỉnh.
    pub gpu_mode: String, pub gpu_floor: f32, pub gpu: Gpu,
    /// Laptop MSI: chế độ fand đang dùng, ai đang chỉnh.
    pub lap_mode: String, pub lap: Laptop,
    /// ThinkPad: chế độ của quạt VGA.
    pub lap2_mode: String,
}

/// Một dòng số liệu: thời điểm và các cột.
fn row(l: &str) -> Option<(u64, Vec<&str>)> {
    let f: Vec<&str> = l.split(',').collect();
    if f.len() < 8 || f[1].parse::<u64>().is_err() { return None }
    Some((f[0].parse().ok()?, f))
}
fn number(s: Option<&&str>) -> f32 { s.and_then(|s| s.parse().ok()).unwrap_or(f32::NAN) }
/// "tên|vòng/phút|mức|chỉnh được"
fn fan(s: &str) -> Option<Fan> {
    let f: Vec<&str> = s.split('|').collect();
    (f.len() == 4).then(|| Fan { name: f[0].into(), rpm: number(f.get(1)), duty: number(f.get(2)), writable: f[3] == "1" })
}
/// None nếu fand không còn ghi nữa (đã dừng).
fn parse(text: &str, now: u64) -> Option<Status> {
    if text.trim_end().lines().last()?.contains("KẾT THÚC") { return None }
    let (time, f) = text.lines().rev().find_map(row)?;
    let n = |i: usize| number(f.get(i));
    let list = |i: usize| f.get(i).unwrap_or(&"").split(';').filter(|s| !s.is_empty());
    (now.saturating_sub(time) <= 6).then(|| Status {
        cpu: n(2), fan: n(4), mode: f[5].into(), system: n(8), vrm: n(9), chipset: n(10), chipset_rpm: n(11),
        v12: n(12), v5: n(13), v33: n(14), vcore: n(15), pump_rpm: n(16), sysfan_rpm: n(17), profile: f.get(18).unwrap_or(&"").to_string(),
        socket: n(19), pcie: n(20), ccd: n(21), ram: list(22).take(8).map(|s| number(Some(&s))).collect(), fans: list(23).take(16).filter_map(fan).collect(),
        channel: f.get(24).and_then(|s| s.parse().ok()), floor: Some(n(25)).filter(|v| (30.0..=60.0).contains(v)).unwrap_or(fancore::MIN_DUTY),
        chip: f.get(26).unwrap_or(&"").to_string(),
        duty: match f.get(27) { Some(&"pick") => Duty::Pick, Some(&"test") => Duty::Test, Some(&"bad") => Duty::Bad, Some(&"none") => Duty::ReadOnly, _ => Duty::On },
        gpu_mode: f.get(28).unwrap_or(&"").to_string(), gpu_floor: Some(n(30)).filter(|v| (0.0..=100.0).contains(v)).unwrap_or(0.0),
        gpu: match f.get(31) { Some(&"card") => Gpu::Card, Some(&"on") => Gpu::On, Some(&"none") => Gpu::None, Some(&"bad") => Gpu::Bad, _ => Gpu::Unknown },
        lap_mode: f.get(32).unwrap_or(&"").to_string(),
        lap2_mode: f.get(34).unwrap_or(&"").to_string(),
        lap: match f.get(33) { Some(&"may") => Laptop::Own, Some(&"on") => Laptop::On, Some(&"hot") => Laptop::Hot, Some(&"bad") => Laptop::Bad, _ => Laptop::None },
    })
}
fn tail(path: &str) -> String {
    let read = || -> Option<String> {
        let mut f = std::fs::File::open(path).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(4_000))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    };
    read().unwrap_or_default()
}
pub fn read(path: &str) -> Option<Status> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    parse(&tail(path), now)
}
/// Lý do fand không chạy được, nếu nó vừa dừng vì lỗi: dòng lỗi cuối cùng, bỏ thời điểm.
pub fn failure(path: &str) -> Option<String> { why(&tail(path)) }
fn why(text: &str) -> Option<String> {
    let mut lines = text.trim_end().lines().rev();
    let end = lines.next()?;
    if !end.contains("KẾT THÚC") || end.ends_with(" 0") { return None }
    // Trong lần chạy cuối: dòng "lỗi: ..." là nguyên nhân thật; không có thì lấy dòng chữ cuối cùng.
    let run: Vec<&str> = lines.take_while(|l| !l.contains("KẾT THÚC")).filter(|l| row(l).is_none()).collect();
    let l = run.iter().find(|l| l.contains(",lỗi: ")).or(run.first())?;
    Some(l.split_once(',')?.1.trim_start_matches("canh: ").trim_start_matches("worker: ").trim_start_matches("lỗi: ").chars().take(300).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str = "1,giây,CPU °C,đặt %,đọc lại %,trạng thái,VGA °C,quạt VGA %\n100,0,71.2,65,68,Normal,58,37\n102,2,69.5,65,65,Normal,58,37,61.0,55.5,64.0,8500,12.10,5.02,3.30,1.100,0,0,em,50,47,66,46.5;NaN;47.0,CPU_FAN|0|65|1;Cổng 2|1200|40|0,0,30,NCT6798D,on\n";
    #[test]
    fn reads_latest() {
        let s = parse(LOG, 104).unwrap();
        assert_eq!((s.cpu, s.fan, s.mode.as_str(), s.chipset, s.chipset_rpm, s.vcore, s.profile.as_str()), (69.5, 65.0, "Normal", 64.0, 8500.0, 1.1, "em"));
        assert!(s.ram.len() == 3 && s.ram[1].is_nan() && s.ram[2] == 47.0);
        assert_eq!(s.fans[1], Fan { name: "Cổng 2".into(), rpm: 1200.0, duty: 40.0, writable: false });
        assert_eq!((s.channel, s.floor, s.chip.as_str(), s.duty), (Some(0), 30.0, "NCT6798D", Duty::On));
    }
    #[test]
    fn reads_old_rows() {
        let old: String = LOG.lines().take(2).collect::<Vec<_>>().join("\n");
        let s = parse(&old, 101).unwrap();
        assert!(s.cpu == 71.2 && s.vrm.is_nan() && s.profile.is_empty() && s.ram.is_empty() && s.fans.is_empty() && s.channel.is_none() && s.floor == 60.0);
    }
    #[test]
    fn reads_gpu_columns_and_logs_without_them() {
        let s = parse(LOG, 104).unwrap();
        assert_eq!((s.gpu, s.gpu_mode.as_str(), s.gpu_floor, s.duty), (Gpu::Unknown, "", 0.0, Duty::On));
        for (state, want, pct, floor) in [("card", Gpu::Card, "NaN", 40.0), ("on", Gpu::On, "62", 43.0), ("none", Gpu::None, "NaN", 0.0), ("bad", Gpu::Bad, "70", 40.0), ("lạ", Gpu::Unknown, "NaN", 0.0)] {
            let text = format!("{},chuan,{pct},{floor},{state}\n", LOG.trim_end());
            let s = parse(&text, 104).unwrap();
            assert_eq!((s.gpu, s.gpu_mode.as_str(), s.gpu_floor, s.duty, s.profile.as_str()), (want, "chuan", floor, Duty::On, "em"), "{state}");
        }
    }
    #[test]
    fn reads_laptop_columns() {
        assert_eq!(parse(LOG, 104).unwrap().lap, Laptop::None);
        for (state, want) in [("may", Laptop::Own), ("on", Laptop::On), ("hot", Laptop::Hot), ("bad", Laptop::Bad), ("none", Laptop::None), ("", Laptop::None)] {
            let s = parse(&format!("{},card,NaN,0,none,em,{state}\n", LOG.trim_end()), 104).unwrap();
            assert_eq!((s.lap, s.lap_mode.as_str(), s.gpu), (want, "em", Gpu::None), "{state}");
        }
    }
    #[test]
    fn stopped_when_old_or_ended() {
        assert_eq!(parse(LOG, 120), None);
        assert_eq!(parse(&format!("{LOG}103,KẾT THÚC 0\n"), 104), None);
        assert_eq!(parse("", 1), None);
    }
    #[test]
    fn tells_why_it_failed() {
        assert_eq!(why("5,canh: thiếu PawnIO\n5,KẾT THÚC 2\n").as_deref(), Some("thiếu PawnIO"));
        assert_eq!(why("1,lỗi: cũ\n1,KẾT THÚC 1\n5,worker: gì đó\n5,lỗi: CPU này chưa được hỗ trợ\n5,canh: worker hỏng (Ok(2)), giành lại quạt\n5,canh: đã trả quạt về BIOS (45%)\n5,KẾT THÚC 1\n").as_deref(), Some("CPU này chưa được hỗ trợ"));
        assert_eq!(why("1,lỗi: cũ\n1,KẾT THÚC 1\n5,canh: app đang chạy rồi, thoát\n5,KẾT THÚC 3\n").as_deref(), Some("app đang chạy rồi, thoát"));
        assert_eq!(why("5,canh: worker thoát bình thường\n5,KẾT THÚC 0\n"), None);
        assert_eq!(why(LOG), None);
        assert_eq!(why(""), None);
    }
}
