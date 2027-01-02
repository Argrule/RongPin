fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let folder = match (os.as_str(), arch.as_str()) {
        ("windows", "x86_64") => "win-x64",
        ("windows", _) => "win-arm64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", _) => "macos-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => "linux-x64",
    };
    let runtime = std::path::Path::new("runtime").join(folder);
    println!("cargo:rerun-if-changed={}", runtime.display());
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let dest = out.ancestors().nth(3).unwrap().join(&runtime);
    if let Ok(files) = std::fs::read_dir(&runtime) {
        std::fs::create_dir_all(&dest).unwrap();
        for f in files.flatten() {
            if f.path().is_file() {
                std::fs::copy(f.path(), dest.join(f.file_name())).unwrap();
            }
        }
    } else {
        println!(
            "cargo:warning=Run python3 scripts/runtime.py {folder} to prepare ONNX Runtime in {}",
            runtime.display()
        );
    }
    #[cfg(target_os = "macos")]
    if os == "macos" {
        println!("cargo:rerun-if-changed=src/mac_native.m");
        println!("cargo:rerun-if-changed=src/mac_ime.m");
        cc::Build::new()
            .file("src/mac_native.m")
            .file("src/mac_ime.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("rongpin_mac");
        for framework in [
            "AppKit",
            "CoreGraphics",
            "CoreText",
            "ImageIO",
            "ScreenCaptureKit",
            "UniformTypeIdentifiers",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    #[cfg(windows)]
    if os == "windows" {
        println!("cargo:rerun-if-changed=assets/rongpin.ico");
        tauri_winres::WindowsResource::new()
            .set_icon("assets/rongpin.ico")
            .set("ProductName", "RongPin")
            .set("FileDescription", "RongPin 屏幕截图与文字识别")
            .compile()
            .expect("Windows resources");
    }
}
