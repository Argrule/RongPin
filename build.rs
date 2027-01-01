fn main() {
    println!("cargo:rerun-if-changed=assets/rongpin.ico");
    tauri_winres::WindowsResource::new()
        .set_icon("assets/rongpin.ico")
        .set("ProductName", "RongPin")
        .set("FileDescription", "RongPin 屏幕截图与文字识别")
        .compile()
        .expect("Windows resources");
}
