//! Embeds the Red Fire-Breathing Dragon icon (`assets/icons/engine_dragon.ico`) directly into
//! `engine-runtime.exe` using the Windows SDK Resource Compiler (`rc.exe`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits) {
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        versions.sort();
        for dir in versions.into_iter().rev() {
            let candidate = dir.join("x64").join("rc.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

fn main() {
    #[cfg(target_os = "windows")]
    println!("cargo:rustc-link-arg-bins=/STACK:16777216");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("../../assets/icons/engine_dragon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    if !ico_path.exists() {
        return;
    }
    let Some(rc_exe) = find_rc_exe() else {
        return;
    };
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_file = out_dir.join("engine_icon.rc");
    let res_file = out_dir.join("engine_icon.res");
    let ico_escaped = ico_path
        .canonicalize()
        .unwrap_or(ico_path)
        .to_string_lossy()
        .replace(r"\\?\", "")
        .replace('\\', "/");
    if std::fs::write(&rc_file, format!("1 ICON \"{}\"\n", ico_escaped)).is_ok() {
        if let Ok(status) = Command::new(rc_exe)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_file)
            .arg(&rc_file)
            .status()
        {
            if status.success() && res_file.exists() {
                println!("cargo:rustc-link-arg-bins={}", res_file.display());
            }
        }
    }
}
