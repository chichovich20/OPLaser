// Adds the program icon and version details to the Windows .exe.
// assets/recursos.o is made with: windres recursos.rc -O coff -o recursos.o
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/recursos.o");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let x64 = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64");
    if windows && x64 {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={}", std::path::Path::new(&dir).join("assets").join("recursos.o").display());
    }
}
