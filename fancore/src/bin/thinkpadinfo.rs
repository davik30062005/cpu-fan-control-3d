//! Bấm đúp để xem vì sao app không chỉnh được quạt ThinkPad. Chỉ đọc, không đổi gì trên máy.
//! Tự xin quyền admin, ghi ket-qua.txt vào thư mục tạm của người dùng rồi mở bằng Notepad.
#![windows_subsystem = "windows"]
use fancore::hw::{local_app_data, system32};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[link(name = "shell32")]
extern "system" { fn ShellExecuteW(h: *mut u8, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize; }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let [log, out] = &a[..] { return report(Path::new(log), Path::new(out)) }
    let out: PathBuf = std::env::temp_dir().join("ket-qua.txt");
    let _ = std::fs::remove_file(&out);
    let (Ok(exe), Some(data)) = (std::env::current_exe(), local_app_data()) else { return };
    let args = format!("\"{}\" \"{}\"", data.join("CpuFanControl3D").join("quat.log").display(), out.display());
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide(&args).as_ptr(), std::ptr::null(), 0) };
    if r <= 32 { let _ = std::fs::write(&out, "\u{FEFF}Chưa kiểm tra được: Windows không cho quyền admin. Hãy chạy lại và bấm Yes."); }
    for _ in 0..240 {
        if out.exists() { break }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = Command::new(system32("notepad.exe")).arg(&out).spawn();
}

fn report(log: &Path, out: &Path) {
    let mut t = vec!["=== Máy và chip quạt ===".to_string()];
    t.extend(fancore::thinkpad::diagnose());
    t.push("=== Chương trình đang chạy ===".into());
    let ask = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Process fand,fanui,TPFan*,*Vantage* -ErrorAction SilentlyContinue | ForEach-Object { $_.Name + ' | ' + $_.Path }";
    let shell = system32(r"WindowsPowerShell\v1.0\powershell.exe");
    let running = Command::new(shell).args(["-NoProfile", "-Command", ask]).creation_flags(0x0800_0000).output();
    t.push(running.map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
    t.push("=== Nhật ký ===".into());
    let read = |p: String| std::fs::read(p).map_or_else(|e| format!("({e})"), |b| String::from_utf8_lossy(&b).into_owned());
    t.push(format!("Chế độ đã chọn: CPU {} | VGA {}", read(format!("{}.lmode", log.display())).trim(), read(format!("{}.l2mode", log.display())).trim()));
    let text = read(log.display().to_string());
    let lines: Vec<&str> = text.lines().collect();
    let told: Vec<&str> = lines.iter().copied().filter(|l| ["worker:", "canh:", "lỗi:", "KẾT THÚC"].iter().any(|k| l.contains(k))).collect();
    for l in told.iter().skip(told.len().saturating_sub(40)).chain(&["--- cuối nhật ký ---"]).chain(lines.iter().skip(lines.len().saturating_sub(4))) { t.push(l.to_string()) }
    // Ghi xong mới đổi tên, để bên kia không mở file dở.
    let part = out.with_extension("part");
    if std::fs::write(&part, format!("\u{FEFF}{}\r\n", t.join("\r\n"))).is_ok() { let _ = std::fs::rename(part, out); }
}
