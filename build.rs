use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/hqxDPI.rc");
    println!("cargo:rerun-if-changed=assets/hqxDPI.ico");
    println!("cargo:rerun-if-changed=assets/hqxDPI.manifest");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Embed the UAC `requireAdministrator` manifest + icon + VersionInfo ONLY in release builds
    // so `cargo test` runs cleanly in non-elevated developer shells and CI runners.
    if env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets_dir = manifest_dir.join("assets");
    let rc_file = assets_dir.join("hqxDPI.rc");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let res_out = out_dir.join("hqxDPI.res");
        let status = Command::new("rc.exe")
            .args([
                "/nologo",
                "/fo",
                res_out.to_str().unwrap(),
                "/I",
                assets_dir.to_str().unwrap(),
                rc_file.to_str().unwrap(),
            ])
            .status();

        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg-bin=hqxDPI={}", res_out.display());
                return;
            }
        }
        // Fallback: try llvm-rc if rc.exe isn't on PATH
        let status2 = Command::new("llvm-rc")
            .args([
                "/fo",
                res_out.to_str().unwrap(),
                "/I",
                assets_dir.to_str().unwrap(),
                rc_file.to_str().unwrap(),
            ])
            .status();
        if let Ok(s) = status2 {
            if s.success() {
                println!("cargo:rustc-link-arg-bin=hqxDPI={}", res_out.display());
            }
        }
    } else {
        // GNU / gnullvm toolchain: compile .rc -> COFF object via windres.exe
        let obj_out = out_dir.join("hqxDPI_res.o");
        let status = Command::new("windres.exe")
            .args([
                "-I",
                assets_dir.to_str().unwrap(),
                "-i",
                rc_file.to_str().unwrap(),
                "-o",
                obj_out.to_str().unwrap(),
                "-O",
                "coff",
            ])
            .status()
            .expect("windres.exe bulunamadı (llvm-mingw bin klasörü PATH içinde olmalıdır)");

        assert!(status.success(), "windres.exe assets/hqxDPI.rc derlemesi başarısız oldu");
        println!("cargo:rustc-link-arg-bin=hqxDPI={}", obj_out.display());
    }
}
