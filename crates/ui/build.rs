use std::path::{Path, PathBuf};
use std::process::Command;

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_msvc_rc(target_arch: &str) -> Option<(PathBuf, bool)> {
    if let Ok(path) = std::env::var("RC") {
        let p = PathBuf::from(path);
        if p.is_file() {
            let is_llvm = p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("llvm-rc"));
            return Some((p, is_llvm));
        }
    }

    if let Some(p) = find_in_path(&["rc.exe", "rc"]) {
        return Some((p, false));
    }

    let preferred_arches: &[&str] = match target_arch {
        "aarch64" => &["arm64", "x64", "x86"],
        "x86" => &["x86", "x64", "arm64"],
        _ => &["x64", "arm64", "x86"],
    };

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        versions.sort();
        for ver_dir in versions.into_iter().rev() {
            for arch in preferred_arches {
                let candidate = ver_dir.join(arch).join("rc.exe");
                if candidate.is_file() {
                    return Some((candidate, false));
                }
            }
        }
    }

    find_in_path(&["llvm-rc.exe", "llvm-rc"]).map(|p| (p, true))
}

enum GnuRcTool {
    Windres(PathBuf),
    LlvmRc(PathBuf),
}

fn find_gnu_rc(target_arch: &str) -> Option<GnuRcTool> {
    if let Ok(path) = std::env::var("WINDRES") {
        let p = PathBuf::from(&path);
        if p.is_file() {
            return Some(GnuRcTool::Windres(p));
        }
        if let Some(found) = find_in_path(&[&path]) {
            return Some(GnuRcTool::Windres(found));
        }
    }

    let mingw_prefix = match target_arch {
        "aarch64" => "aarch64",
        "x86" => "i686",
        _ => "x86_64",
    };
    let prefixed = format!("{mingw_prefix}-w64-mingw32-windres");
    let prefixed_exe = format!("{prefixed}.exe");
    if let Some(p) = find_in_path(&[&prefixed_exe, &prefixed, "windres.exe", "windres"]) {
        return Some(GnuRcTool::Windres(p));
    }

    find_in_path(&["llvm-rc.exe", "llvm-rc"]).map(GnuRcTool::LlvmRc)
}

fn configure_hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/cockpit.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WINDRES");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    const GPU_BLUR: &str = "src/windows_shell/gpu_blur.cpp";
    println!("cargo:rerun-if-changed={GPU_BLUR}");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file(GPU_BLUR)
        .compile("gpu_blur");

    for lib in ["d3d11", "dxgi", "d2d1", "dwmapi", "user32", "gdi32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    // Match macOS/Linux's 8 MB main-thread stack so large GPUI element trees & debug builds
    // never overflow Windows's 1 MB default stack.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:8388608");
    } else {
        println!("cargo:rustc-link-arg=-Wl,--stack,8388608");
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_src = manifest_dir.join("assets").join("cockpit.ico");
    if !ico_src.is_file() {
        return;
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico_dst = out_dir.join("cockpit.ico");
    if let Err(e) = std::fs::copy(&ico_src, &ico_dst) {
        println!("cargo:warning=failed to copy cockpit.ico into OUT_DIR ({e}); skipping icon embed");
        return;
    }

    let rc_path = out_dir.join("cockpit.rc");
    let pkg_ver = env!("CARGO_PKG_VERSION");
    let mut parts = pkg_ver.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    let (v_maj, v_min, v_pat) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(2),
        parts.next().unwrap_or(0),
    );
    let ver_comma = format!("{v_maj},{v_min},{v_pat},0");
    let ver_dot = format!("{v_maj}.{v_min}.{v_pat}.0");

    // Reference relative "cockpit.ico" in OUT_DIR so non-ASCII or space paths never break RC/windres.
    let rc_content = format!(
        r#"1 ICON "cockpit.ico"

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

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".into());

    if target_env == "gnu" {
        let Some(tool) = find_gnu_rc(&target_arch) else {
            println!(
                "cargo:warning=windres / llvm-rc not found for windows-gnu; skipping taskbar icon embed"
            );
            return;
        };

        let (res_path, status) = match tool {
            GnuRcTool::Windres(windres) => {
                let obj_path = out_dir.join("cockpit.res.o");
                let mut cmd = Command::new(&windres);
                configure_hidden(&mut cmd);
                cmd.current_dir(&out_dir)
                    .args(["--input-format=rc", "--output-format=coff", "-i", "cockpit.rc", "-o"])
                    .arg(&obj_path);
                let st = cmd.status();
                (obj_path, st)
            }
            GnuRcTool::LlvmRc(llvm_rc) => {
                let res_path = out_dir.join("cockpit.res");
                let mut cmd = Command::new(&llvm_rc);
                configure_hidden(&mut cmd);
                cmd.current_dir(&out_dir)
                    .arg("/fo")
                    .arg(&res_path)
                    .arg("cockpit.rc");
                let st = cmd.status();
                (res_path, st)
            }
        };

        match status {
            Ok(s) if s.success() && res_path.is_file() => {
                println!(
                    "cargo:rustc-link-arg-bin=orchestrator-ui={}",
                    res_path.display()
                );
            }
            Ok(s) => {
                println!("cargo:warning=GNU resource compiler exited with {s}; skipping icon embed");
            }
            Err(e) => {
                println!("cargo:warning=GNU resource compiler failed ({e}); skipping icon embed");
            }
        }
        return;
    }

    let Some((rc_exe, is_llvm_rc)) = find_msvc_rc(&target_arch) else {
        println!("cargo:warning=Windows SDK rc.exe / llvm-rc not found; skipping taskbar icon embed");
        return;
    };

    let res_path = out_dir.join("cockpit.res");
    let mut command = Command::new(&rc_exe);
    configure_hidden(&mut command);
    command.current_dir(&out_dir);
    if !is_llvm_rc {
        command.arg("/nologo");
    }
    let status = command
        .arg("/fo")
        .arg(&res_path)
        .arg("cockpit.rc")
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
