fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/icon.ico");
        res.set("ProductName", "MinClean");
        res.set(
            "FileDescription",
            "MinClean — 1-Second NTFS MFT Disk Intelligence & Developer Hygiene",
        );
        res.set("LegalCopyright", "MinClean Contributors");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon/version resource: {e}");
        }
    }
}
