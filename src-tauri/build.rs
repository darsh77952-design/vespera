fn main() {
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        let attrs = tauri_build::Attributes::new().windows_attributes(
            tauri_build::WindowsAttributes::new()
                .app_manifest(include_str!("vespera.manifest"))
                .static_vc_runtime(true),
        );
        tauri_build::try_build(attrs).expect("failed to run tauri release build script");
    } else {
        // Keep local dev/debug builds un-elevated so npm run tauri dev stays in Dry-Run mode.
        tauri_build::build();
    }
}
