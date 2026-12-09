// Build script.
//
// When the `goose` Cargo feature is enabled, this compiles a *real* Goose
// program (`goose/grain_dsp.goose`) into a shared library using the `goose`
// compiler and links it into Grain. The Goose language is
// https://github.com/aardappel/goose ; it emits C and uses a C ABI.
//
// Goose compiler discovery order:
//   1. `GOOSE_BIN` environment variable (path to the `goose` executable)
//   2. `GOOSE_HOME/bin/goose` or `GOOSE_HOME/goose`
//   3. `~/.goose/bin/goose` or `~/.goose/goose`
//   4. `goose` on `PATH`
//
// If the feature is off, this script does nothing and Grain uses its
// pure-Rust fallbacks in `src/goose.rs`. No fake Goose is ever linked.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    // Compile C++ scripts (e.g. cursor policy) into a static lib linked to Rust.
    println!("cargo:rerun-if-changed=cpp/grain_cursor.cpp");
    println!("cargo:rerun-if-changed=cpp/grain_cursor.h");
    cc::Build::new()
        .cpp(true)
        .file("cpp/grain_cursor.cpp")
        .include("cpp")
        .compile("grain_cursor");

    println!("cargo:rerun-if-changed=goose/grain_dsp.goose");
    println!("cargo:rerun-if-env-changed=GOOSE_BIN");
    println!("cargo:rerun-if-env-changed=GOOSE_HOME");

    // Always apply the vendored OpenFX headers: regenerate the specification
    // names (`crates/ofx-sys/src/names.rs`) from `vendor/openfx/include` with
    // `tools/ofx_names.py` whenever the headers or the generator change.
    println!("cargo:rerun-if-changed=vendor/openfx/include");
    println!("cargo:rerun-if-changed=tools/ofx_names.py");
    println!("cargo:rerun-if-changed=crates/ofx-sys/src/names.rs");
    generate_ofx_names(&PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")));

    if env::var_os("CARGO_FEATURE_GOOSE").is_none() {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let src = manifest.join("goose").join("grain_dsp.goose");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let (lib_file, link_name) = match target_os.as_str() {
        "macos" | "ios" => ("libgrain_dsp.dylib", "grain_dsp"),
        "windows" => ("grain_dsp.dll", "grain_dsp"),
        _ => ("libgrain_dsp.so", "grain_dsp"),
    };
    let out_lib = out_dir.join(lib_file);

    let goose = find_goose(&manifest).unwrap_or_else(|| {
        panic!(
            "Cargo feature `goose` is enabled but no `goose` compiler was found.\n\
             Install Goose (https://github.com/aardappel/goose), build it, and set\n\
             GOOSE_BIN=/path/to/goose, or put `goose` on PATH.\n\
             See `goose/grain_dsp.goose`. Refusing to fake Goose."
        )
    });

    let status = Command::new(&goose)
        .arg("build")
        .arg("--shared")
        .arg("-o")
        .arg(&out_lib)
        .arg(&src)
        .status()
        .unwrap_or_else(|e| panic!("failed to run goose compiler {}: {e}", goose.display()));

    if !status.success() {
        panic!(
            "goose failed to build {} into {}",
            src.display(),
            out_lib.display()
        );
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=dylib={link_name}");

    // Make the produced shared library findable at runtime for tests/bins.
    let rpath = out_dir.display().to_string();
    match target_os.as_str() {
        "macos" | "ios" => println!("cargo:rustc-link-arg=-Wl,-rpath,{rpath}"),
        "windows" => {}
        _ => println!("cargo:rustc-link-arg=-Wl,-rpath,{rpath}"),
    }
}

/// Run `tools/ofx_names.py` so `crates/ofx-sys/src/names.rs` always matches
/// the headers vendored in `vendor/openfx/include`. If no Python interpreter
/// is available but a previously generated names file exists, keep it (with a
/// warning); if neither exists, fail the build rather than faking the names.
fn generate_ofx_names(manifest: &Path) {
    let script = manifest.join("tools").join("ofx_names.py");
    let names_rs = manifest.join("crates").join("ofx-sys").join("src").join("names.rs");
    if !script.is_file() {
        if names_rs.is_file() {
            println!("cargo:warning=tools/ofx_names.py not found; keeping existing crates/ofx-sys/src/names.rs");
            return;
        }
        panic!("tools/ofx_names.py and crates/ofx-sys/src/names.rs are both missing");
    }
    // Already up to date with the vendored headers + generator: skip the
    // Python run (keeps rebuilds fast and avoids touching the file).
    if names_rs.is_file() {
        if let Ok(names_time) = names_rs.metadata().and_then(|m| m.modified()) {
            let mut newest: Option<std::time::SystemTime> = script.metadata().and_then(|m| m.modified()).ok();
            if let Ok(entries) = std::fs::read_dir(manifest.join("vendor").join("openfx").join("include")) {
                for entry in entries.flatten() {
                    if let Ok(t) = entry.metadata().and_then(|m| m.modified()) {
                        newest = Some(newest.map_or(t, |n: std::time::SystemTime| n.max(t)));
                    }
                }
            }
            if newest.map_or(true, |n| names_time >= n) {
                return;
            }
        }
    }
    for py in ["python3", "python"] {
        match Command::new(py).arg(&script).current_dir(manifest).status() {
            Ok(status) if status.success() => return,
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    if names_rs.is_file() {
        println!("cargo:warning=OFX name generation failed (no working python3/python); keeping existing crates/ofx-sys/src/names.rs");
    } else {
        panic!("failed to generate OFX names: run `python3 tools/ofx_names.py` (requires vendor/openfx/include)");
    }
}

fn find_goose(manifest: &Path) -> Option<PathBuf> {
    if let Some(p) = env::var_os("GOOSE_BIN") {
        let p = PathBuf::from(p);
        if is_executable(&p) {
            return Some(p);
        }
    }

    // A locally cloned Goose source tree in the project root is the most
    // common developer setup. Check it before PATH so `cargo build --features
    // goose` just works without extra environment variables.
    let exe_names: &[&str] = if cfg!(windows) {
        &["goose.exe", "goose"]
    } else {
        &["goose"]
    };

    // GOOSE_HOME / ~/.goose layouts, plus a local goose-src checkout.
    let mut roots: Vec<PathBuf> = Vec::new();
    roots.push(manifest.to_path_buf());
    roots.push(manifest.join("goose-src"));
    if let Some(h) = env::var_os("GOOSE_HOME") {
        roots.push(PathBuf::from(h));
    }
    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        roots.push(PathBuf::from(home).join(".goose"));
    }
    for root in roots {
        for name in exe_names {
            for cand in [
                root.join("bin").join(name),
                root.join("build").join(name),
                root.join(name),
            ] {
                if is_executable(&cand) {
                    return Some(cand);
                }
            }
        }
    }

    // PATH search.
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            for name in exe_names {
                let cand = dir.join(name);
                if is_executable(&cand) {
                    return Some(cand);
                }
            }
        }
    }

    None
}

fn is_executable(p: &Path) -> bool {
    if !p.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match p.metadata() {
            Ok(m) => m.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        true
    }
}
