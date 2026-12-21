//! Embeds the icon in the Windows executable.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    if let Err(error) = winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        // Windows shows these as the name of the app.
        .set("ProductName", "Flick")
        .set("FileDescription", "Flick")
        .compile()
    {
        println!("cargo::error=cannot embed the icon: {error}");
    }
}
