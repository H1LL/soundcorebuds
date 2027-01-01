fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "soundcore Buds");
        res.set(
            "FileDescription",
            "soundcore P41i Dock Widget for RustyFiles",
        );
        res.set("CompanyName", "H1LL");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "soundcorebuds.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource failed: {e}");
        }
    }
}
