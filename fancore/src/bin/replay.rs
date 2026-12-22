//! Phát lại nhiệt độ CPU đã ghi trong fan-test.csv, so mức quạt của app với mức BIOS đã dùng.
use fancore::{Config, Controller, Mode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("cách dùng: replay <file.csv>")?;
    let text = std::fs::read_to_string(path)?;
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let head: Vec<&str> = lines.next().ok_or("file rỗng")?.split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n).ok_or(format!("thiếu cột {n}"));
    let (ti, bi) = (col("Temperature:Core (Tctl/Tdie)")?, col("Control:CPU Fan")?);

    let mut c = Controller::new(Config::cpu_7800x3d())?;
    let (mut app, mut bios, mut temps) = (vec![], vec![], vec![]);
    let (mut changes, mut overheat) = (0, 0);
    for line in lines {
        let f: Vec<&str> = line.split(',').collect();
        let t: f32 = f.get(ti).ok_or("dòng thiếu cột")?.parse()?;
        bios.push(f.get(bi).ok_or("dòng thiếu cột")?.parse::<f32>()?);
        temps.push(t);
        let d = c.step(1.0, Some(t));
        changes += app.last().is_some_and(|p| *p != d) as u32;
        overheat += (c.mode() == Mode::Overheat) as u32;
        app.push(d);
    }
    let stat = |n: &str, v: &[f32]| {
        println!("{n:<10} TB {:5.1} | thấp nhất {:5.1} | cao nhất {:5.1} | từ 95% trở lên: {:3.0}% thời gian",
            v.iter().sum::<f32>() / v.len() as f32,
            v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max),
            100.0 * v.iter().filter(|x| **x >= 95.0).count() as f32 / v.len() as f32);
    };
    println!("{} mẫu, nhiệt độ TB {:.1}°C, cao nhất {:.1}°C", temps.len(),
        temps.iter().sum::<f32>() / temps.len() as f32, temps.iter().cloned().fold(f32::MIN, f32::max));
    stat("BIOS", &bios);
    stat("App", &app);
    println!("App đổi mức {changes} lần, quá nhiệt {overheat} giây");
    Ok(())
}
