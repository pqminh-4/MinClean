use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn compress_font(src: &str, dst_name: &str, out_dir: &Path) {
    println!("cargo:rerun-if-changed={src}");
    let raw = fs::read(src).unwrap_or_else(|e| panic!("Failed reading font {src}: {e}"));
    let mut compressed = Vec::with_capacity(raw.len() / 2);
    let opts = lzma_rust2::Lzma2Options {
        lzma_options: lzma_rust2::LzmaOptions::with_preset(5),
        ..Default::default()
    };
    let mut writer = lzma_rust2::Lzma2Writer::new(&mut compressed, opts);
    writer
        .write_all(&raw)
        .unwrap_or_else(|e| panic!("Failed compressing font {src}: {e}"));
    writer
        .finish()
        .unwrap_or_else(|e| panic!("Failed finishing font {src}: {e}"));
    let dst = out_dir.join(dst_name);
    fs::write(&dst, &compressed)
        .unwrap_or_else(|e| panic!("Failed writing {}: {e}", dst.display()));
}

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));

    // Compress bundled Studio Aurora fonts directly from vendor/mindesign (single source of truth)
    compress_font(
        "../../vendor/mindesign/assets/fonts/Inter-Regular.ttf",
        "inter_regular.lzma2",
        &out_dir,
    );
    compress_font(
        "../../vendor/mindesign/assets/fonts/Inter-SemiBold.ttf",
        "inter_semibold.lzma2",
        &out_dir,
    );
    compress_font(
        "../../vendor/mindesign/assets/fonts/JetBrainsMono-Regular.ttf",
        "mono_regular.lzma2",
        &out_dir,
    );

    println!("cargo:rerun-if-changed=../minclean-native/assets/icons/icon.ico");
    println!("cargo:rerun-if-changed=../minclean-native/assets/icons/icon.png");

    #[cfg(windows)]
    {
        let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.6.0".to_string());
        let ver_quad = format!("{pkg_ver}.0");
        let manifest = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{ver_quad}" processorArchitecture="amd64" name="MinClean.Setup" type="win32"/>
  <description>MinClean Studio Aurora Native Setup</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
      <supportedOS Id="{{1f676c76-80e1-4239-95bb-83d0f6d0da78}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#
        );
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../minclean-native/assets/icons/icon.ico");
        res.set("ProductName", "MinClean Setup");
        res.set(
            "FileDescription",
            "MinClean Studio Aurora Native Installer & Uninstaller",
        );
        res.set("LegalCopyright", "MinClean Contributors");
        // Explicit asInvoker + PerMonitorV2 + Win10/11 compatibility manifest:
        // prevents Windows Installer Detection from forcing UAC on Per-User installs!
        res.set_manifest(&manifest);
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to embed Windows setup resources: {e}");
        }
    }
}
