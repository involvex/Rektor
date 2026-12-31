//! Embed the Windows executable icon so Explorer, shortcuts, and the uninstaller
//! show Rektor before the process starts. Other hosts skip the resource compiler.

fn main() {
    println!("cargo:rerun-if-changed=assets/rektor.ico");
    println!("cargo:rerun-if-changed=assets/rektor.png");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/rektor.ico", "1");
        if let Err(err) = res.compile() {
            panic!("embed rektor.ico: {err}");
        }
    }
}
