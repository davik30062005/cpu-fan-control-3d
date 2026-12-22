//! Gắn biểu tượng và thông tin phiên bản vào fanui.exe. Hai file trong assets được dịch sẵn từ app.rc nên máy
//! biên dịch không cần có trình dịch tài nguyên. FANUI_ICON: dùng file biểu tượng khác cho bản riêng.
fn main() {
    println!("cargo:rerun-if-env-changed=FANUI_ICON");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() { return }
    let own = format!("{}/assets/app.{}", std::env::var("CARGO_MANIFEST_DIR").unwrap(), if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") { "o" } else { "res" });
    let file = std::env::var("FANUI_ICON").unwrap_or(own);
    println!("cargo:rerun-if-changed={file}");
    println!("cargo:rustc-link-arg-bin=fanui={file}");
}
