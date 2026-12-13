use std::process::Command;

fn main() {
    for lib in ["gtk-3", "gdk-3", "gdk_pixbuf-2.0", "gio-2.0", "gobject-2.0", "glib-2.0"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");

    let build_id = Command::new("date")
        .args(["+%Y%m%d-%H%M%S"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".to_string());

    println!("cargo:rustc-env=LODESTONE_BUILD_ID={build_id}");
}
