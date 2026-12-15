// Embeds the app icon in t90abc.exe, so Explorer, the taskbar and shortcuts show it.
fn main() {
    println!("cargo:rerun-if-changed=assets/t90abc.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/t90abc.ico");
            res.compile().expect("failed to embed the Windows icon");
        }
    }
}
