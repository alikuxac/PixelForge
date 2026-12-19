fn main() {
    println!("cargo:rerun-if-env-changed=PIXELFORGE_CHANNEL");
    let channel = std::env::var("PIXELFORGE_CHANNEL").unwrap_or_else(|_| "development".to_owned());
    assert!(
        matches!(channel.as_str(), "development" | "stable"),
        "PIXELFORGE_CHANNEL must be development or stable"
    );
    println!("cargo:rustc-env=PIXELFORGE_CHANNEL={channel}");
    println!("cargo:rerun-if-env-changed=PIXELFORGE_BUILD_COMMIT");
    let commit = std::env::var("PIXELFORGE_BUILD_COMMIT").unwrap_or_default();
    assert!(
        commit.is_empty() || (commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())),
        "PIXELFORGE_BUILD_COMMIT must be a full Git commit SHA"
    );
    println!(
        "cargo:rustc-env=PIXELFORGE_BUILD_COMMIT={}",
        commit.to_ascii_lowercase()
    );
    #[cfg(windows)]
    if std::env::var("TARGET").unwrap().ends_with("windows-msvc") {
        windows_resources();
    }
}

#[cfg(windows)]
fn windows_resources() {
    use std::{env, fs, path::PathBuf, process::Command};
    println!("cargo:rerun-if-changed=../../assets/pixelforge.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let product_name = if env::var("PIXELFORGE_CHANNEL").as_deref() == Ok("stable") {
        "PixelForge"
    } else {
        "PixelForge Development"
    };
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let resource = out.join("pixelforge.res");
    let script = out.join("pixelforge.rc");
    fs::write(
        &script,
        format!(
            r#"
1 ICON "../../assets/pixelforge.ico"
1 VERSIONINFO
 FILEVERSION {numbers}
 PRODUCTVERSION {numbers}
 FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "{product_name}"
   VALUE "FileVersion", "{version}"
   VALUE "ProductName", "{product_name}"
   VALUE "ProductVersion", "{version}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    let rc = find_msvc_tools::find_windows_sdk(&env::var("CARGO_CFG_TARGET_ARCH").unwrap())
        .and_then(|sdk| {
            sdk.path()
                .map(|dir| dir.join("rc.exe"))
                .find(|p| p.exists())
        })
        .unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg(script)
        .status()
        .expect("Windows SDK resource compiler (rc.exe) is required");
    assert!(status.success(), "Could not compile PixelForge resources");
    println!("cargo:rustc-link-arg-bin=pixelforge={}", resource.display());
}
