//! Logoyu çizen aynı kod, program simgesini derleme sırasında üretir ve exe'ye gömer.

#[path = "src/logo.rs"]
mod logo;

use std::{env, fs, path::PathBuf, process::Command};

// Türkçe harf \x ile yazılır; böylece dosyanın harf kodlaması sorun çıkarmaz.
const RC: &str = r#"1 ICON "logo.ico"
1 VERSIONINFO
FILEVERSION @VIRGUL@,0
PRODUCTVERSION @VIRGUL@,0
FILEOS 0x40004
FILETYPE 0x1
{
  BLOCK "StringFileInfo"
  {
    BLOCK "041f04b0"
    {
      VALUE "CompanyName", "Corseus"
      VALUE "FileDescription", "Cuby Zip"
      VALUE "ProductName", "Cuby Zip"
      VALUE "OriginalFilename", "CubyZip.exe"
      VALUE "FileVersion", "@SURUM@"
      VALUE "ProductVersion", "@SURUM@"
    }
  }
  BLOCK "VarFileInfo"
  {
    VALUE "Translation", 0x041f, 0x04b0
  }
}
"#;

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let cikti = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(cikti.join("logo.ico"), logo::ico()).expect("simge yazılamadı");
    let surum = env::var("CARGO_PKG_VERSION").unwrap();
    fs::write(cikti.join("kaynak.rc"), RC.replace("@VIRGUL@", &surum.replace('.', ",")).replace("@SURUM@", &surum)).expect("kaynak yazılamadı");
    // windres (simgeyi exe'ye gömen araç) PATH'te aranır; başka yerdeyse MINGW_BIN ile gösterilir.
    let windres = env::var("MINGW_BIN").map_or_else(|_| "windres".into(), |b| format!("{b}/windres.exe"));
    let s = Command::new(windres)
        .current_dir(&cikti)
        .args(["kaynak.rc", "-O", "coff", "-o", "kaynak.o"])
        .status()
        .expect("windres çalışmadı");
    assert!(s.success(), "simge gömülemedi");
    println!("cargo:rustc-link-arg-bins={}", cikti.join("kaynak.o").display());
}
