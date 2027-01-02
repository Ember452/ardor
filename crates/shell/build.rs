//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // Only the libraries that come with Windows are loaded from the system folder; nothing that
    // happens to lie beside the program in a download folder is picked up instead.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/ardor.ico")
        .set_manifest_file("res/ardor.manifest")
        .set("ProductName", "Ardor")
        .set("FileDescription", "Ardor")
        .set("CompanyName", "Ardor contributors")
        .set("OriginalFilename", "ardor.exe")
        .set("InternalName", "ardor")
        .set("LegalCopyright", "Ardor contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
