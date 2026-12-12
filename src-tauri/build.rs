fn main() {
    println!("cargo:rerun-if-changed=proryv-clean.exe.manifest");
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("proryv-clean.exe.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build");
}
