fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    println!("cargo:rustc-link-lib=z");

    match target_os.as_str() {
        "linux" => {
            println!("cargo:rustc-link-lib=X11");
            println!("cargo:rustc-link-lib=Xft");
            println!("cargo:rustc-link-lib=fontconfig");
        }
        "macos" => {
            // XQuartz default prefix + Homebrew prefix (Apple Silicon vs Intel)
            println!("cargo:rustc-link-search=native=/opt/X11/lib");
            if target_arch == "aarch64" {
                println!("cargo:rustc-link-search=native=/opt/homebrew/lib");
            } else {
                println!("cargo:rustc-link-search=native=/usr/local/lib");
            }
            println!("cargo:rustc-link-lib=X11");
            println!("cargo:rustc-link-lib=Xft");
            println!("cargo:rustc-link-lib=fontconfig");
        }
        _ => {}
    }
}
