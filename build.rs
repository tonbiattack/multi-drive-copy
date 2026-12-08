// Embeds the DriveFlow icon and version metadata into the Windows executables.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("FileDescription", "DriveFlow");
        resource.set("ProductName", "DriveFlow");
        resource.set("LegalCopyright", "MIT License, tonbiattack");
        resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
        resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        if let Err(error) = resource.compile() {
            // Not fatal: the app still runs without resource metadata.
            println!("cargo:warning=winres failed: {error}");
        }
    }
}
