fn main() {
    // A test copy's own server (cloud::site). Released builds always use urbudget.app.
    println!("cargo:rerun-if-env-changed=URBUDGET_SITE");
    if std::env::var_os("URBUDGET_SITE").is_some() && std::env::var("PROFILE").as_deref() == Ok("release") {
        panic!("URBUDGET_SITE is only for test copies");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // TaskDialogIndirect needs Common Controls v6 even in the mock runtime.
        // Tauri's manifest covers binaries and Cargo's link-arg-tests covers integration
        // tests. Neither reaches the library unit-test executable. Let MSVC embed one
        // manifest for every executable, keeping Tauri's icon and version resources.
        let windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
            .expect("build Tauri resources");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    } else {
        tauri_build::build();
    }
}
