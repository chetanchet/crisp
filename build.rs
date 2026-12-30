fn main() {
    println!("cargo:rustc-link-lib=z");
    #[cfg(target_os = "linux")]
    {
        println!("cargo:rustc-link-lib=X11");
        println!("cargo:rustc-link-lib=Xft");
        println!("cargo:rustc-link-lib=fontconfig");
    }
}
