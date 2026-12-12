use std::env;

fn main() {
    cc::Build::new()
        .file("shim/tap_shim.m")
        .flag("-fobjc-arc")
        .compile("tap_shim");
    println!("cargo:rustc-link-lib=framework=CoreAudio");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=AppKit");
    println!("cargo:rustc-link-lib=framework=ServiceManagement");
    let plist = format!("{}/Info.plist", env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-link-arg=-Wl,-sectcreate,__TEXT,__info_plist,{plist}");
    println!("cargo:rerun-if-changed=shim/tap_shim.m");
    println!("cargo:rerun-if-changed=shim/tap_shim.h");
    println!("cargo:rerun-if-changed=Info.plist");
}
