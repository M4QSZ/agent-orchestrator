use std::path::{Path, PathBuf};
use std::process::Command;

fn find_windows_rc() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("RC") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(kits_bin)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versions.sort();
    versions.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/cockpit.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("cockpit.ico");
    if !ico_path.is_file() {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("cockpit.rc");
    let res_path = out_dir.join("cockpit.res");
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");

    let pkg_ver = env!("CARGO_PKG_VERSION");
    let mut parts = pkg_ver.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    let (v_maj, v_min, v_pat) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(2),
        parts.next().unwrap_or(0),
    );
    let ver_comma = format!("{v_maj},{v_min},{v_pat},0");
    let ver_dot = format!("{v_maj}.{v_min}.{v_pat}.0");

    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION {ver_comma}
PRODUCTVERSION {ver_comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Cockpit"
            VALUE "FileDescription", "Cockpit"
            VALUE "FileVersion", "{ver_dot}"
            VALUE "InternalName", "Cockpit"
            VALUE "OriginalFilename", "orchestrator-ui.exe"
            VALUE "ProductName", "Cockpit"
            VALUE "ProductVersion", "{ver_dot}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    if std::fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    let Some(rc_exe) = find_windows_rc() else {
        println!("cargo:warning=Windows SDK rc.exe not found; skipping taskbar icon embed");
        return;
    };

    let mut command = Command::new(&rc_exe);
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command.args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(s) if s.success() && res_path.is_file() => {
            println!(
                "cargo:rustc-link-arg-bin=orchestrator-ui={}",
                res_path.display()
            );
        }
        Ok(s) => {
            println!("cargo:warning=rc.exe exited with {s}; skipping taskbar icon embed");
        }
        Err(e) => {
            println!("cargo:warning=rc.exe failed ({e}); skipping taskbar icon embed");
        }
    }
}
