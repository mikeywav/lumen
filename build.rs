// Embeds the icon into the exe (shows up in Explorer and the taskbar).
fn main() {
    println!("cargo:rerun-if-changed=assets/lumen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/lumen.ico");
        res.set("ProductName", "lumen");
        res.set("FileDescription", "lumen RGB");
        res.set("CompanyName", "mikey.wav");
        if let Err(e) = res.compile() {
            // not fatal, lumen works fine without an icon
            println!("cargo:warning=couldn't embed the icon: {e}");
        }
    }
}
