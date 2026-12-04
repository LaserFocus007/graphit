// Unter Windows App-Icon und Versionsangaben in graphit.exe einbetten (Explorer, Taskleiste,
// Task-Manager). Unter Linux tut dieses Skript nichts.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("packaging").join("windows").join("graphit.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let nums: Vec<u16> = version.split(['.', '-']).filter_map(|p| p.parse().ok()).chain([0, 0, 0, 0]).take(4).collect();
    let comma = nums.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let rc = format!(
        r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Graphit"
      VALUE "FileDescription", "Graphit"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "graphit"
      VALUE "LegalCopyright", "GPL-3.0"
      VALUE "OriginalFilename", "graphit.exe"
      VALUE "ProductName", "Graphit"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = ico.display().to_string().replace('\\', "/"),
    );
    let rc_path = out.join("graphit.rc");
    let obj = out.join("graphit-res.o");
    std::fs::write(&rc_path, rc).unwrap();
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let status = std::process::Command::new(&windres)
        .args(["--input-format=rc", "--output-format=coff", "-i"])
        .arg(&rc_path)
        .arg("-o")
        .arg(&obj)
        .status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", obj.display()),
        // ohne windres läuft Graphit trotzdem, nur mit Standard-Icon
        _ => println!("cargo:warning=windres nicht gefunden, graphit.exe bekommt kein Icon"),
    }
}
