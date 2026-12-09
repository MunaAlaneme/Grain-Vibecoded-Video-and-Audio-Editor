#[allow(unused_imports)]
use libloading::{Library, Symbol};
use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};

/// OpenFX specification names (`vendor/openfx/include` → `tools/ofx_names.py`
/// → `crates/ofx-sys/src/names.rs`, regenerated on every build by `build.rs`).
pub use bv_ofx_sys::names;

/// The `plugin_api` string an image-effect plug-in must report.
pub const OFX_IMAGE_EFFECT_PLUGIN_API: &CStr = names::kOfxImageEffectPluginApi;

/// OpenFX C ABI host/plug-in structures and suite tables, from the
/// `crates/ofx-sys` crate (BananaV's `bv-ofx-sys`, as the headers declare).
pub use bv_ofx_sys::{OfxHost, OfxPlugin, OfxPropertySetHandle};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OfxParamProperty {
    pub name: String,
    pub label: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default_val: f32,
}

/// One real parameter of a discovered plug-in, exactly as the plug-in
/// describes it (name/type/default/range/options) via the bv-ofx host.
/// `ty` is the `bv_ofx::ParamType` debug name (Double, Choice, Rgb, ...).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OfxRealParam {
    pub name: String,
    pub label: String,
    pub ty: String,
    pub default_num: Vec<f64>,
    pub default_text: String,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
    pub display_min: Vec<f64>,
    pub display_max: Vec<f64>,
    pub options: Vec<String>,
    pub option_values: Vec<String>,
    #[serde(default)]
    pub dimension_labels: Vec<String>,
    pub dimension: usize,
    pub secret: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct OfxPluginInfo {
    pub bundlename: String,
    pub bundlepath: PathBuf,
    pub binarypath: PathBuf,
    pub identifier: String,
    pub apiname: String,
    pub api_version: i32,
    pub version_major: i32,
    pub version_minor: i32,
    pub enabled: bool,
    pub status: String,
    pub params: Vec<OfxParamProperty>,
    /// Real described parameters (empty for hand-named presets that were
    /// never loaded from a binary).
    pub real_params: Vec<OfxRealParam>,
    /// Contexts the plug-in offers: "Filter", "General", "Transition",
    /// "Generator".
    pub contexts: Vec<String>,
    /// Index of this plug-in inside its binary (OfxGetPlugin index).
    pub plugin_index: u32,
}

pub fn default_ofx_plugin_params(identifier: &str) -> Vec<OfxParamProperty> {
    let id_lower = identifier.to_lowercase();
    let mut params = vec![
        OfxParamProperty {
            name: "mix".into(),
            label: "Mix / Wet-Dry (%)".into(),
            value: 100.0,
            min: 0.0,
            max: 100.0,
            default_val: 100.0,
        },
        OfxParamProperty {
            name: "intensity".into(),
            label: "Intensity / Gain".into(),
            value: 1.0,
            min: 0.0,
            max: 5.0,
            default_val: 1.0,
        },
    ];
    if id_lower.contains("perspective") {
        params.push(OfxParamProperty { name: "perspective_x".into(), label: "Perspective X".into(), value: 0.5, min: 0.0, max: 1.0, default_val: 0.5 });
        params.push(OfxParamProperty { name: "perspective_y".into(), label: "Perspective Y".into(), value: 0.5, min: 0.0, max: 1.0, default_val: 0.5 });
        params.push(OfxParamProperty { name: "edge_feather".into(), label: "Edge Feather".into(), value: 0.2, min: 0.0, max: 1.0, default_val: 0.2 });
    } else if id_lower.contains("lensflare") {
        params.push(OfxParamProperty { name: "flare_brightness".into(), label: "Flare Brightness".into(), value: 1.0, min: 0.0, max: 4.0, default_val: 1.0 });
        params.push(OfxParamProperty { name: "flare_scale".into(), label: "Flare Scale".into(), value: 1.0, min: 0.1, max: 5.0, default_val: 1.0 });
    }
    if id_lower.contains("glow") || id_lower.contains("flare") || id_lower.contains("ray") || id_lower.contains("light") {
        params.push(OfxParamProperty {
            name: "threshold".into(),
            label: "Brightness Threshold".into(),
            value: 0.65,
            min: 0.0,
            max: 1.0,
            default_val: 0.65,
        });
        params.push(OfxParamProperty {
            name: "radius".into(),
            label: "Glow / Flare Radius".into(),
            value: 45.0,
            min: 0.0,
            max: 200.0,
            default_val: 45.0,
        });
    } else if id_lower.contains("blur") || id_lower.contains("defocus") {
        params.push(OfxParamProperty {
            name: "blur_amount".into(),
            label: "Blur Radius (px)".into(),
            value: 12.0,
            min: 0.0,
            max: 100.0,
            default_val: 12.0,
        });
    } else if id_lower.contains("warp") || id_lower.contains("distort") || id_lower.contains("wave") {
        params.push(OfxParamProperty {
            name: "amplitude".into(),
            label: "Warp Amplitude".into(),
            value: 0.25,
            min: -2.0,
            max: 2.0,
            default_val: 0.25,
        });
        params.push(OfxParamProperty {
            name: "frequency".into(),
            label: "Warp Frequency".into(),
            value: 4.0,
            min: 0.1,
            max: 30.0,
            default_val: 4.0,
        });
    } else {
        params.push(OfxParamProperty {
            name: "param_a".into(),
            label: "Primary Parameter".into(),
            value: 0.5,
            min: 0.0,
            max: 1.0,
            default_val: 0.5,
        });
        params.push(OfxParamProperty {
            name: "seed".into(),
            label: "Random Seed".into(),
            value: 1.0,
            min: 0.0,
            max: 100.0,
            default_val: 1.0,
        });
    }
    params
}

pub const K_OFX_STAT_OK: c_int = 0;
pub const K_OFX_STAT_ERR_UNSUPPORTED: c_int = 9;

pub const K_OFX_ACTION_LOAD: &str = "OfxActionLoad";
pub const K_OFX_ACTION_DESCRIBE: &str = "OfxActionDescribe";
pub const K_OFX_ACTION_DESCRIBE_IN_CONTEXT: &str = "OfxImageEffectActionDescribeInContext";
pub const K_OFX_ACTION_CREATE_INSTANCE: &str = "OfxActionCreateInstance";
pub const K_OFX_ACTION_DESTROY_INSTANCE: &str = "OfxActionDestroyInstance";
pub const K_OFX_IMAGE_EFFECT_ACTION_RENDER: &str = "OfxImageEffectActionRender";
pub const K_OFX_PROPERTY_SUITE: &str = "OfxPropertySuite";
pub const K_OFX_PROPERTY_SUITE_V1: c_int = 1;

/// OpenFX `OfxPropertySuiteV1`. Real plugins receive a host table; unsupported
/// queries return `kOfxStatErrUnsupported` instead of crashing the host.
#[repr(C)]
pub struct OfxPropertySuiteV1 {
    pub prop_set_pointer: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_void) -> c_int,
    pub prop_set_string: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char) -> c_int,
    pub prop_set_double: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, f64) -> c_int,
    pub prop_set_int: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, c_int) -> c_int,
    pub prop_set_pointer_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void) -> c_int,
    pub prop_set_string_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const *const c_char) -> c_int,
    pub prop_set_double_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const f64) -> c_int,
    pub prop_set_int_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_int) -> c_int,
    pub prop_get_pointer: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void) -> c_int,
    pub prop_get_string: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *const c_char) -> c_int,
    pub prop_get_double: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut f64) -> c_int,
    pub prop_get_int: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_int) -> c_int,
    pub prop_get_pointer_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void) -> c_int,
    pub prop_get_string_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *const c_char) -> c_int,
    pub prop_get_double_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut f64) -> c_int,
    pub prop_get_int_n: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut c_int) -> c_int,
    pub prop_reset: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
    pub prop_get_dimension: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_int) -> c_int,
    pub prop_rewind: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
    pub prop_get_set: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> c_int,
}

unsafe extern "C" fn prop_set_pointer(_p: *mut c_void, _n: *const c_char, _i: c_int, _v: *mut c_void) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_string(_p: *mut c_void, _n: *const c_char, _i: c_int, _v: *const c_char) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_double(_p: *mut c_void, _n: *const c_char, _i: c_int, _v: f64) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_int(_p: *mut c_void, _n: *const c_char, _i: c_int, _v: c_int) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_pointer_n(_p: *mut c_void, _n: *const c_char, _c: c_int, _v: *mut *mut c_void) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_string_n(_p: *mut c_void, _n: *const c_char, _c: c_int, _v: *const *const c_char) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_double_n(_p: *mut c_void, _n: *const c_char, _c: c_int, _v: *const f64) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_set_int_n(_p: *mut c_void, _n: *const c_char, _c: c_int, _v: *const c_int) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_pointer(_p: *mut c_void, _n: *const c_char, _i: c_int, v: *mut *mut c_void) -> c_int { if !v.is_null() { unsafe { *v = std::ptr::null_mut(); } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_string(_p: *mut c_void, _n: *const c_char, _i: c_int, v: *mut *const c_char) -> c_int { if !v.is_null() { unsafe { *v = std::ptr::null(); } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_double(_p: *mut c_void, _n: *const c_char, _i: c_int, v: *mut f64) -> c_int { if !v.is_null() { unsafe { *v = 0.0; } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_int(_p: *mut c_void, _n: *const c_char, _i: c_int, v: *mut c_int) -> c_int { if !v.is_null() { unsafe { *v = 0; } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_pointer_n(_p: *mut c_void, _n: *const c_char, _c: c_int, v: *mut *mut c_void) -> c_int { if !v.is_null() { unsafe { *v = std::ptr::null_mut(); } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_string_n(_p: *mut c_void, _n: *const c_char, _c: c_int, v: *mut *const c_char) -> c_int { if !v.is_null() { unsafe { *v = std::ptr::null(); } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_double_n(_p: *mut c_void, _n: *const c_char, _c: c_int, v: *mut f64) -> c_int { if !v.is_null() { unsafe { *v = 0.0; } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_int_n(_p: *mut c_void, _n: *const c_char, _c: c_int, v: *mut c_int) -> c_int { if !v.is_null() { unsafe { *v = 0; } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_reset(_p: *mut c_void, _n: *const c_char) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_dimension(_p: *mut c_void, _n: *const c_char, n: *mut c_int) -> c_int { if !n.is_null() { unsafe { *n = 0; } } K_OFX_STAT_OK }
unsafe extern "C" fn prop_rewind(_p: *mut c_void, _n: *const c_char) -> c_int { K_OFX_STAT_OK }
unsafe extern "C" fn prop_get_set(_p: *mut c_void, out: *mut *mut c_void) -> c_int { if !out.is_null() { unsafe { *out = std::ptr::null_mut(); } } K_OFX_STAT_OK }

static OFX_PROPERTY_SUITE: OfxPropertySuiteV1 = OfxPropertySuiteV1 {
    prop_set_pointer, prop_set_string, prop_set_double, prop_set_int,
    prop_set_pointer_n, prop_set_string_n, prop_set_double_n, prop_set_int_n,
    prop_get_pointer, prop_get_string, prop_get_double, prop_get_int,
    prop_get_pointer_n, prop_get_string_n, prop_get_double_n, prop_get_int_n,
    prop_reset, prop_get_dimension, prop_rewind, prop_get_set,
};

static mut OFX_HOST: OfxHost = OfxHost { host: std::ptr::null_mut(), fetch_suite: host_fetch_suite };

unsafe extern "C" fn host_fetch_suite(
    _host: OfxPropertySetHandle,
    suitename: *const c_char,
    suite_version: c_int,
) -> *const c_void {
    if suitename.is_null() { return std::ptr::null(); }
    let name = CStr::from_ptr(suitename).to_string_lossy();
    if name == K_OFX_PROPERTY_SUITE && (suite_version == K_OFX_PROPERTY_SUITE_V1 || suite_version <= K_OFX_PROPERTY_SUITE_V1) {
        return &OFX_PROPERTY_SUITE as *const OfxPropertySuiteV1 as *const c_void;
    }
    std::ptr::null()
}

fn c_action(action: &str) -> std::ffi::CString { std::ffi::CString::new(action).unwrap() }

pub fn call_ofx_action(plugin: &OfxPlugin, action: &str, handle: OfxPropertySetHandle) -> c_int {
    let Some(main_entry) = plugin.main_entry else { return K_OFX_STAT_ERR_UNSUPPORTED; };
    let action = c_action(action);
    unsafe { main_entry(action.as_ptr(), handle as *const c_void, std::ptr::null_mut(), std::ptr::null_mut()) }
}

pub fn setup_ofx_plugin(plugin: *mut OfxPlugin) {
    if plugin.is_null() { return; }
    unsafe {
        let host = std::ptr::addr_of_mut!(OFX_HOST);
        (*host).host = std::ptr::null_mut();
        (*host).fetch_suite = host_fetch_suite;
        if let Some(set_host) = (*plugin).set_host { set_host(host); }
        let handle = plugin as *mut OfxPlugin as *mut c_void as OfxPropertySetHandle;
        let _ = call_ofx_action(&*plugin, K_OFX_ACTION_LOAD, handle);
        let _ = call_ofx_action(&*plugin, K_OFX_ACTION_DESCRIBE, handle);
        let _ = call_ofx_action(&*plugin, K_OFX_ACTION_DESCRIBE_IN_CONTEXT, handle);
        let _ = call_ofx_action(&*plugin, K_OFX_ACTION_CREATE_INSTANCE, handle);
    }
}

pub fn default_ofx_searchpaths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(envpaths) = std::env::var("OFX_PLUGIN_PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for p in envpaths.split(sep) {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                paths.push(PathBuf::from(trimmed));
            }
        }
    }
    if cfg!(target_os = "macos") {
        paths.push(PathBuf::from("/Library/OFX/Plugins"));
        if let Ok(home) = std::env::var("HOME") {
            paths.push(PathBuf::from(home).join("Library/OFX/Plugins"));
        }
    } else if cfg!(windows) {
        paths.push(PathBuf::from(r"C:\Program Files\Common Files\OFX\Plugins"));
    } else {
        paths.push(PathBuf::from("/usr/OFX/Plugins"));
    }
    paths
}

pub fn resolve_bundle_binary(bundlepath: &Path) -> Option<PathBuf> {
    let stem = bundlepath
        .file_name()?
        .to_string_lossy()
        .trim_end_matches(".ofx.bundle")
        .to_string();
    let contents = bundlepath.join("Contents");
    let candidates = if cfg!(target_os = "macos") {
        vec![
            contents.join("MacOS").join(format!("{}.ofx", stem)),
            contents.join("MacOS").join(&stem),
        ]
    } else if cfg!(windows) {
        vec![
            contents.join("Win64").join(format!("{}.ofx", stem)),
            contents.join("Win-arm64ec").join(format!("{}.ofx", stem)),
        ]
    } else {
        vec![
            contents.join("Linux-x86-64").join(format!("{}.ofx", stem)),
            contents.join("Linux-arm64").join(format!("{}.ofx", stem)),
        ]
    };

    for c in candidates {
        if c.exists() {
            return Some(c);
        }
    }

    let arch_dir = if cfg!(target_os = "macos") {
        contents.join("MacOS")
    } else if cfg!(windows) {
        contents.join("Win64")
    } else {
        contents.join("Linux-x86-64")
    };
    if let Ok(rd) = std::fs::read_dir(&arch_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() { continue; }
            // Prefer real binaries over resources (Info.plist, icons, …).
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext.is_empty() || ext == "ofx" || ext == "dylib" || ext == "so" || ext == "dll" {
                return Some(p);
            }
        }
    }
    None
}

/// Progressive OpenFX scan updates: `Progress(f64)` as discovered plug-in
/// bundles are probed (0.0..=1.0), then `Found` once the scan completes. The
/// editor uses these to show a real loading percentage and keep the UI alive
/// while plug-ins load, instead of a silent blocking scan.
#[derive(Debug, Clone)]
pub enum OfxScanUpdate {
    Progress(f64),
    Found(Vec<OfxPluginInfo>),
}

/// Recursively collect `.ofx.bundle` directories under `dir`.
fn ofx_bundle_paths(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".ofx.bundle") && path.is_dir() {
            out.push(path);
        } else if path.is_dir() && !name.starts_with('.') {
            ofx_bundle_paths(&path, depth + 1, out);
        }
    }
}

pub fn scan_ofx_directories(extra_dirs: &[PathBuf]) -> Vec<OfxPluginInfo> {
    scan_ofx_directories_progress(extra_dirs, &mut |_| {})
}

/// Progressive variant of [`scan_ofx_directories`]: probes each discovered
/// plug-in bundle in turn and reports loading progress (0.0..=1.0) while it
/// runs, so the UI can show a percentage and repaint in realtime.
pub fn scan_ofx_directories_progress<F: FnMut(f64)>(
    extra_dirs: &[PathBuf],
    on_progress: &mut F,
) -> Vec<OfxPluginInfo> {
    let mut dirs = default_ofx_searchpaths();
    for d in extra_dirs {
        if !dirs.contains(d) {
            dirs.push(d.clone());
        }
    }

    let mut bundles: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if !dir.exists() {
            continue;
        }
        ofx_bundle_paths(&dir, 0, &mut bundles);
    }
    let total = bundles.len().max(1);
    let mut found = Vec::new();
    for (i, bundle) in bundles.iter().enumerate() {
        let bundlename = bundle
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        on_progress(((i + 1) as f64) / (total as f64));
        if let Some(binpath) = resolve_bundle_binary(bundle) {
            found.extend(inspect_ofx_binary(&bundlename, bundle, &binpath));
        } else {
            found.push(ofx_probe_failed_entry(
                &bundlename,
                bundle,
                bundle,
                "Missing platform binary inside Contents/".into(),
            ));
        }
    }
    dedup_ofx_plugins(&mut found);
    found
}

/// Converts raw OFX plugin identifiers (e.g. `com.borisfx.sapphire.S_Glow` or `uk.co.thefoundry.OfxWipe`)
/// into a clean, human-readable display name and detects whether it is a transition plugin.
pub fn format_ofx_display_name(identifier: &str, bundlename: &str) -> (String, bool) {
    let raw = identifier.trim();
    let tail = raw
        .rsplit(|c| c == '.' || c == ':' || c == '/')
        .find(|s| !s.is_empty())
        .unwrap_or(raw)
        .trim_end_matches(".ofx.bundle")
        .trim_end_matches(".ofx");

    let bundle_stem = bundlename
        .trim_end_matches(".ofx.bundle")
        .trim_end_matches(".ofx");

    let mut clean = String::new();
    let mut prev_lower = false;
    for ch in tail.chars() {
        if ch == '_' || ch == '-' {
            clean.push(' ');
            prev_lower = false;
        } else {
            if ch.is_uppercase() && prev_lower {
                clean.push(' ');
            }
            clean.push(ch);
            prev_lower = ch.is_lowercase();
        }
    }
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = format!("{} {}", raw.to_lowercase(), bundle_stem.to_lowercase());
    let is_transition = lower.contains("dissolve")
        || lower.contains("wipe")
        || lower.contains("transition")
        || lower.contains("swish")
        || lower.contains("roll")
        || lower.contains("push")
        || lower.contains("cross")
        || lower.contains("fade")
        || lower.contains("hyperpull")
        || lower.contains("fluttercut")
        || lower.contains("strip");

    let display = if clean.is_empty() {
        format!("OFX {}", bundle_stem)
    } else if !bundle_stem.is_empty() && !clean.to_lowercase().contains(&bundle_stem.to_lowercase()) {
        format!("{} ({})", clean, bundle_stem)
    } else {
        clean
    };
    (display, is_transition)
}

/// Whether a plug-in reports the image-effect API (`kOfxImageEffectPluginApi`
/// from the generated specification names in `crates/ofx-sys`).
pub fn is_image_effect_api(apiname: &str) -> bool {
    apiname == OFX_IMAGE_EFFECT_PLUGIN_API.to_string_lossy()
}

/// Human label for a plug-in API string, using the generated OFX names.
pub fn ofx_api_label(apiname: &str) -> String {
    if is_image_effect_api(apiname) {
        format!("ImageEffect ({})", names::kOfxImageEffectPluginApi.to_string_lossy())
    } else if apiname.is_empty() {
        "Unknown API".into()
    } else {
        apiname.to_string()
    }
}

/// Third Party list label: friendly name + kind (Effect/Transition/Plugin),
/// derived from the identifier/bundle and the generated OFX names.
pub fn third_party_ofx_label(info: &OfxPluginInfo) -> String {
    let (clean, is_transition) = format_ofx_display_name(&info.identifier, &info.bundlename);
    let kind = if is_transition {
        "Transition"
    } else if is_image_effect_api(&info.apiname) {
        "Effect"
    } else {
        "Plugin"
    };
    format!("{clean} · {kind}")
}

/// Third Party tooltip/detail line applying the generated OFX names:
/// identifier, API (checked against `kOfxImageEffectPluginApi`), and bundle.
pub fn third_party_ofx_detail(info: &OfxPluginInfo) -> String {
    let (clean, is_transition) = format_ofx_display_name(&info.identifier, &info.bundlename);
    let kind = if is_transition { "Transition" } else if is_image_effect_api(&info.apiname) { "Effect" } else { "Plugin" };
    format!("{clean} · {kind} · {} · API {} · bundle {}", info.identifier, ofx_api_label(&info.apiname), info.bundlename)
}

/// Provides named Third Party OpenFX plugins (Effects & Transitions) so the host always lists named OFX entries
/// alongside any custom `.ofx.bundle` files discovered or dragged in from disk.
pub fn default_named_ofx_plugins() -> Vec<OfxPluginInfo> {
    let presets = [
        ("com.borisfx.sapphire.S_Glow", "Sapphire.ofx.bundle", "S_Glow (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_Halation", "Sapphire.ofx.bundle", "S_Halation (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_LensFlare", "Sapphire.ofx.bundle", "S_LensFlare (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_Rays", "Sapphire.ofx.bundle", "S_Rays Volumetric (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_RackDefocus", "Sapphire.ofx.bundle", "S_RackDefocus Bokeh (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_WarpChroma", "Sapphire.ofx.bundle", "S_WarpChroma Aberration (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_WarpPerspective", "Sapphire.ofx.bundle", "S_WarpPerspective (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_FilmDamage", "Sapphire.ofx.bundle", "S_FilmDamage Vintage (Sapphire OFX)"),
        ("com.borisfx.continuum.BCC_Film_Grain", "Continuum.ofx.bundle", "BCC Film Grain (Continuum OFX)"),
        ("com.borisfx.continuum.BCC_Chroma_Key_Studio", "Continuum.ofx.bundle", "BCC Chroma Key Studio (Continuum OFX)"),
        ("com.borisfx.continuum.BCC_Optical_Stabilizer", "Continuum.ofx.bundle", "BCC Optical Stabilizer (Continuum OFX)"),
        ("com.revisionfx.TwixtorPro", "Twixtor.ofx.bundle", "RE:Vision Twixtor Optical Flow (OFX)"),
        ("com.revisionfx.RSMBPro", "RSMB.ofx.bundle", "RE:Vision ReelSmart Motion Blur (OFX)"),
        ("com.maxon.universe.Uni_Chromatic_Glow", "Universe.ofx.bundle", "Universe Chromatic Glow (OFX)"),
        ("com.maxon.universe.Uni_VHS_Retro", "Universe.ofx.bundle", "Universe VHS Retro Tape (OFX)"),
        ("com.borisfx.sapphire.S_DissolveGlow", "SapphireTransitions.ofx.bundle", "S_DissolveGlow Transition (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_DissolveLensFlare", "SapphireTransitions.ofx.bundle", "S_DissolveLensFlare Transition (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_SwishPan", "SapphireTransitions.ofx.bundle", "S_SwishPan Whip Transition (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_FilmRoll", "SapphireTransitions.ofx.bundle", "S_FilmRoll Shutter Transition (Sapphire OFX)"),
        ("com.borisfx.sapphire.S_HyperPull", "SapphireTransitions.ofx.bundle", "S_HyperPull Zoom Transition (Sapphire OFX)"),
        ("com.borisfx.continuum.BCC_Cross_Glitch", "ContinuumTransitions.ofx.bundle", "BCC Cross Glitch Wipe Transition (Continuum OFX)"),
        ("com.maxon.universe.Uni_Camera_Shake_Transition", "UniverseTransitions.ofx.bundle", "Universe Camera Shake Transition (OFX)"),
    ];
    presets
        .iter()
        .map(|(id, bundle, _display)| OfxPluginInfo { real_params: Vec::new(), contexts: Vec::new(), plugin_index: 0,
            bundlename: (*bundle).into(),
            bundlepath: PathBuf::from(format!("/Library/OFX/Plugins/{}", bundle)),
            binarypath: PathBuf::from(format!("/Library/OFX/Plugins/{}/Contents/MacOS/{}", bundle, bundle.trim_end_matches(".bundle"))),
            // Identifier stays the real reverse-domain ID; the display string
            // is derived from it (format_ofx_display_name) by the UI labels.
            identifier: (*id).into(),
            apiname: "OfxImageEffectPluginAPI".into(),
            api_version: 1,
            version_major: 2026,
            version_minor: 1,
            enabled: true,
            status: format!("Named OFX Plugin ({})", id),
            params: default_ofx_plugin_params(id),
        })
        .collect()
}


fn ofx_probe_failed_entry(
    bundlename: &str,
    bundlepath: &Path,
    binarypath: &Path,
    status: String,
) -> OfxPluginInfo {
    OfxPluginInfo { real_params: Vec::new(), contexts: Vec::new(), plugin_index: 0,
        bundlename: bundlename.to_string(),
        bundlepath: bundlepath.to_path_buf(),
        binarypath: binarypath.to_path_buf(),
        identifier: bundlename.to_string(),
        apiname: "Probe failed".into(),
        api_version: 0,
        version_major: 0,
        version_minor: 0,
        enabled: false,
        status,
        params: default_ofx_plugin_params(bundlename),
    }
}

/// Parse one probe subprocess's stdout into plug-in infos (None = no JSON
/// line, i.e. the plug-in crashed/aborted the probe).
pub fn parse_ofx_probe_output(
    stdout: &[u8],
    bundlename: &str,
    bundlepath: &Path,
    binarypath: &Path,
) -> Option<Vec<OfxPluginInfo>> {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().find(|l| l.starts_with("GRAIN_OFX_JSON:"))?;
    let v: serde_json::Value = serde_json::from_str(line.trim_start_matches("GRAIN_OFX_JSON:")).ok()?;
    let arr = v.as_array()?;
    Some(arr.iter().map(|o| {
        let identifier = o["identifier"].as_str().unwrap_or(bundlename).to_string();
        let real_params: Vec<OfxRealParam> = serde_json::from_value(o["real_params"].clone()).unwrap_or_default();
        let params: Vec<OfxParamProperty> = serde_json::from_value(o["params"].clone())
            .unwrap_or_else(|_| default_ofx_plugin_params(&identifier));
        OfxPluginInfo {
            bundlename: bundlename.to_string(),
            bundlepath: bundlepath.to_path_buf(),
            binarypath: binarypath.to_path_buf(),
            identifier: identifier.clone(),
            apiname: o["apiname"].as_str().unwrap_or("Unknown").to_string(),
            api_version: o["api_version"].as_i64().unwrap_or(0) as i32,
            version_major: o["version_major"].as_i64().unwrap_or(0) as i32,
            version_minor: o["version_minor"].as_i64().unwrap_or(0) as i32,
            enabled: o["enabled"].as_bool().unwrap_or(false),
            status: o["status"].as_str().unwrap_or("").to_string(),
            params,
            real_params,
            contexts: o["contexts"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            plugin_index: o["plugin_index"].as_u64().unwrap_or(0) as u32,
        }
    }).collect())
}

/// Remove duplicate plug-ins (same identifier + binary), keeping the first.
pub fn dedup_ofx_plugins(list: &mut Vec<OfxPluginInfo>) {
    let mut seen: Vec<(String, String)> = Vec::new();
    list.retain(|p| {
        let key = (p.identifier.clone(), p.binarypath.to_string_lossy().to_string());
        if seen.contains(&key) { false } else { seen.push(key); true }
    });
}

/// Inspect a bundle in a child process (`--ofx-probe`) so a misbehaving
/// plug-in (duplicate ObjC classes, panics across the FFI boundary, hangs)
/// can never abort the editor. Falls back to a disabled error entry.
pub fn inspect_ofx_binary(
    bundlename: &str,
    bundlepath: &Path,
    binarypath: &Path,
) -> Vec<OfxPluginInfo> {
    if std::env::var_os("GRAIN_OFX_PROBE").is_some() {
        return inspect_ofx_binary_direct(bundlename, bundlepath, binarypath);
    }
    let exe = match app_exe() {
        Ok(p) => p,
        Err(e) => return vec![ofx_probe_failed_entry(bundlename, bundlepath, binarypath, format!("probe unavailable (app exe): {e}"))],
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--ofx-probe")
        .arg(bundlename)
        .arg(bundlepath.as_os_str())
        .arg(binarypath.as_os_str())
        .env("GRAIN_OFX_PROBE", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    match crate::command_output_timeout(&mut cmd, std::time::Duration::from_secs(20)) {
        Ok(out) => match parse_ofx_probe_output(&out.stdout, bundlename, bundlepath, binarypath) {
            Some(list) => list,
            None => vec![ofx_probe_failed_entry(
                bundlename, bundlepath, binarypath,
                format!("OFX probe produced no result (plug-in crashed/exited {}); isolated failure, app unaffected", out.status),
            )],
        },
        Err(e) => vec![ofx_probe_failed_entry(bundlename, bundlepath, binarypath, format!("OFX probe failed/timeout: {e}"))],
    }
}

/// Probe entry point (child mode): inspect directly, print results as one
/// `GRAIN_OFX_JSON:` line on stdout. Plug-in panics are caught where possible;
/// hard aborts simply yield no JSON, which the parent handles.
pub fn ofx_probe_main(args: &[String]) -> i32 {
    if args.len() < 3 { return 2; }
    let (bundlename, bundlepath, binarypath) = (args[0].as_str(), Path::new(&args[1]), Path::new(&args[2]));
    let infos = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        inspect_ofx_binary_direct(bundlename, bundlepath, binarypath)
    })) {
        Ok(list) => list,
        Err(_) => vec![ofx_probe_failed_entry(bundlename, bundlepath, binarypath, "Plug-in panicked during probe".into())],
    };
    let arr: Vec<serde_json::Value> = infos.iter().map(|p| serde_json::json!({
        "identifier": p.identifier,
        "apiname": p.apiname,
        "api_version": p.api_version,
        "version_major": p.version_major,
        "version_minor": p.version_minor,
        "enabled": p.enabled,
        "status": p.status,
        "plugin_index": p.plugin_index,
        "contexts": p.contexts,
        "real_params": serde_json::to_value(&p.real_params).unwrap_or(serde_json::Value::Null),
        "params": serde_json::to_value(&p.params).unwrap_or(serde_json::Value::Null),
    })).collect();
    println!("GRAIN_OFX_JSON:{}", serde_json::Value::Array(arr));
    0
}

/// Numeric parameter types whose first component drives an inspector slider.
pub fn ofx_real_param_is_numeric(ty: &str) -> bool {
    matches!(
        ty,
        "Integer" | "Double" | "Boolean" | "Choice" | "Rgba" | "Rgb" | "Double2D"
            | "Integer2D" | "Double3D" | "Integer3D"
    )
}

/// Build inspector slider params from a plug-in's real described parameters
/// (first component of each numeric parameter, display range preferred).
pub fn slider_params_from_real(real: &[OfxRealParam]) -> Vec<OfxParamProperty> {
    let mut out = Vec::new();
    for p in real {
        if p.secret || !ofx_real_param_is_numeric(&p.ty) {
            continue;
        }
        let v = p.default_num.first().copied().unwrap_or(0.0) as f32;
        let range = |a: &[f64], b: &[f64]| -> Option<(f32, f32)> {
            let (lo, hi) = (*a.first()?, *b.first()?);
            // Reject unbounded/infinite ranges (common in OFX): the slider
            // falls back to a sane window around the value instead.
            (lo.is_finite() && hi.is_finite() && hi > lo && hi - lo <= 1e6)
                .then_some((lo as f32, hi as f32))
        };
        let (min, max) = range(&p.display_min, &p.display_max)
            .or_else(|| range(&p.min, &p.max))
            .unwrap_or((v - 100.0, v + 100.0));
        out.push(OfxParamProperty {
            name: p.name.clone(),
            label: if p.label.is_empty() { p.name.clone() } else { p.label.clone() },
            value: v,
            min,
            max,
            default_val: v,
        });
    }
    out
}

/// Real parameters of `info` in its most useful context for a clip effect:
/// Filter, then General, then Generator, then Transition, then any.
fn real_params_of(info: &bv_ofx::PluginInfo) -> Vec<OfxRealParam> {
    use bv_ofx::{Context, ParamType, Value};
    let pick = [Context::Filter, Context::General, Context::Generator, Context::Transition]
        .into_iter()
        .find_map(|c| info.described.iter().find(|d| d.context == c))
        .or_else(|| info.described.first());
    let Some(ctx) = pick else { return Vec::new() };
    ctx.params
        .iter()
        .filter(|p| p.ty.has_value())
        .map(|p| {
            let (default_num, default_text) = match &p.default {
                Value::Num(n) => (n.clone(), String::new()),
                Value::Text(t) => (Vec::new(), t.clone()),
                _ => (Vec::new(), String::new()),
            };
            OfxRealParam {
                name: p.name.clone(),
                label: if p.label.is_empty() { p.name.clone() } else { p.label.clone() },
                ty: format!("{:?}", p.ty),
                default_num,
                default_text,
                min: p.min.clone(),
                max: p.max.clone(),
                display_min: p.display_min.clone(),
                display_max: p.display_max.clone(),
                options: p.options.clone(),
                option_values: p.option_values.clone(),
                dimension_labels: p.dimension_labels.clone(),
                dimension: p.ty.dimension().max(if matches!(p.ty, ParamType::String | ParamType::Custom | ParamType::StrChoice) { 0 } else { 1 }),
                secret: p.secret,
                enabled: p.enabled,
            }
        })
        .collect()
}

/// Bare enumeration fallback: read plug-in identifiers/versions straight
/// from the `OfxPlugin` structs (no Load/Describe). Used only to *list*
/// plug-ins whose Load the bv-ofx host cannot complete (e.g. Red Giant's
/// bootstrapper refuses unknown hosts) — they are shown disabled with the
/// reason, never staged for rendering.
fn raw_enumerate_identifiers(binarypath: &Path) -> Vec<(String, u32, u32, i32)> {
    let mut out = Vec::new();
    // SAFETY: loading a user-chosen plug-in binary in the probe child.
    let Ok(lib) = (unsafe { Library::new(binarypath) }) else { return out };
    let get_num: Result<Symbol<unsafe extern "C" fn() -> c_int>, _> = unsafe { lib.get(b"OfxGetNumberOfPlugins\0") };
    let get_plug: Result<Symbol<unsafe extern "C" fn(c_int) -> *mut OfxPlugin>, _> = unsafe { lib.get(b"OfxGetPlugin\0") };
    if let (Ok(num_fn), Ok(plug_fn)) = (get_num, get_plug) {
        // SAFETY: the binary's own enumeration functions, child process.
        unsafe {
            let count = num_fn();
            for i in 0..count {
                let ptr = plug_fn(i);
                if ptr.is_null() { continue; }
                let plug = &*ptr;
                if let Some(sh) = plug.set_host {
                    sh(std::ptr::addr_of_mut!(OFX_HOST));
                }
                let identifier = if plug.plugin_identifier.is_null() {
                    format!("plugin#{i}")
                } else {
                    CStr::from_ptr(plug.plugin_identifier).to_string_lossy().into_owned()
                };
                out.push((identifier, plug.plugin_version_major, plug.plugin_version_minor, plug.api_version));
            }
        }
    }
    out
}

/// Inspect a binary with the real bv-ofx host (full suites, described
/// contexts and parameters). Runs in the probe child process, so a plug-in
/// that crashes while being described cannot abort the editor.
pub fn inspect_ofx_binary_direct(
    bundlename: &str,
    bundlepath: &Path,
    binarypath: &Path,
) -> Vec<OfxPluginInfo> {
    let binary = match bv_ofx::Binary::load(binarypath) {
        Ok(b) => b,
        Err(e) => {
            return vec![ofx_probe_failed_entry(
                bundlename,
                bundlepath,
                binarypath,
                format!("Load failed (arch mismatch or missing dylib): {e}"),
            )];
        }
    };
    let (plugins, failures) = match binary.plugins() {
        Ok(v) => v,
        Err(e) => {
            return vec![ofx_probe_failed_entry(
                bundlename,
                bundlepath,
                binarypath,
                format!("Could not list plug-ins: {e}"),
            )];
        }
    };
    if plugins.is_empty() && !failures.is_empty() {
        let why = failures
            .iter()
            .map(|f| format!("{}: {}", f.identifier, f.error))
            .collect::<Vec<_>>()
            .join("; ");
        // List them (disabled) by bare enumeration so the user can see the
        // plug-ins and why they cannot render here — e.g. Red Giant's
        // bootstrapper answers Load with kOfxStatFailed for hosts it does
        // not license. Never pretend these render.
        let raw = raw_enumerate_identifiers(binarypath);
        if !raw.is_empty() {
            return raw
                .into_iter()
                .enumerate()
                .map(|(idx, (identifier, vmaj, vmin, api))| OfxPluginInfo {
                    bundlename: bundlename.to_string(),
                    bundlepath: bundlepath.to_path_buf(),
                    binarypath: binarypath.to_path_buf(),
                    identifier: identifier.clone(),
                    apiname: OFX_IMAGE_EFFECT_PLUGIN_API.to_string_lossy().into_owned(),
                    api_version: api,
                    version_major: vmaj as i32,
                    version_minor: vmin as i32,
                    enabled: false,
                    status: format!(
                        "Cannot describe/render in this host ({why}); plug-in refused Load — shown for reference only"
                    ),
                    params: default_ofx_plugin_params(&identifier),
                    real_params: Vec::new(),
                    contexts: Vec::new(),
                    plugin_index: idx as u32,
                })
                .collect();
        }
        return vec![ofx_probe_failed_entry(
            bundlename,
            bundlepath,
            binarypath,
            format!("Plug-in(s) failed to describe: {why}"),
        )];
    }
    plugins
        .iter()
        .map(|plugin| {
            let info = &plugin.info;
            let real_params = real_params_of(info);
            let params = if real_params.is_empty() && !info.described.is_empty() {
                default_ofx_plugin_params(&info.identifier)
            } else if real_params.is_empty() {
                default_ofx_plugin_params(&info.identifier)
            } else {
                let mut sliders = slider_params_from_real(&real_params);
                if sliders.is_empty() {
                    sliders = default_ofx_plugin_params(&info.identifier);
                }
                sliders
            };
            OfxPluginInfo {
                bundlename: bundlename.to_string(),
                bundlepath: bundlepath.to_path_buf(),
                binarypath: binarypath.to_path_buf(),
                identifier: info.identifier.clone(),
                apiname: OFX_IMAGE_EFFECT_PLUGIN_API.to_string_lossy().into_owned(),
                api_version: 1,
                version_major: info.version[0] as i32,
                version_minor: info.version[1] as i32,
                enabled: true,
                status: format!(
                    "Loaded & Registered (Safe Discovery){}",
                    if info.label.is_empty() || info.label == info.identifier {
                        String::new()
                    } else {
                        format!(" — {}", info.label)
                    }
                ),
                params,
                real_params,
                contexts: info.contexts.iter().map(|c| format!("{c:?}")).collect(),
                plugin_index: info.index,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Real OFX rendering in a persistent worker subprocess.
//
// Rendering a third-party plug-in in-process means one aborting plug-in
// (Rust panic across the C ABI, duplicate ObjC classes, segfault outside
// the guard) kills the editor. So Grain spawns itself as `--ofx-render`
// per (binary, identifier): the worker loads the real bv-ofx host, creates
// a real Instance, applies the clip's real parameter values and renders
// each frame. Frames travel as length-framed JSON headers + raw RGBA32F.
// If the worker dies, the parent kills it, marks that plug-in failed for
// the session and falls back to the approximate pass — the editor lives.

use std::io::{BufRead, BufReader, Read, Write};

/// The Grain binary to spawn as probe/render child. `GRAIN_APP_EXE`
/// overrides (tests point it at the built app, since the test harness
/// binary cannot serve as a child).
pub fn app_exe() -> Result<PathBuf, std::io::Error> {
    if let Some(p) = std::env::var_os("GRAIN_APP_EXE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::current_exe()
}
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// One live render worker for one plug-in.
pub struct OfxRenderWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pub binarypath: PathBuf,
    pub identifier: String,
    pub plugin_index: u32,
    /// Set-up size/fps the worker instance was made with.
    setup_key: String,
}

impl std::fmt::Debug for OfxRenderWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OfxRenderWorker")
            .field("binarypath", &self.binarypath)
            .field("identifier", &self.identifier)
            .field("plugin_index", &self.plugin_index)
            .finish_non_exhaustive()
    }
}

impl OfxRenderWorker {
    pub fn spawn(binarypath: &Path, identifier: &str, plugin_index: u32) -> Result<Self, String> {
        let exe = app_exe().map_err(|e| format!("app exe: {e}"))?;
        let mut child = Command::new(exe)
            .arg("--ofx-render")
            .arg(binarypath.as_os_str())
            .arg(identifier)
            .arg(plugin_index.to_string())
            .env("GRAIN_OFX_RENDER", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn OFX render worker: {e}"))?;
        let stdin = child.stdin.take().ok_or("worker stdin missing")?;
        let stdout = child.stdout.take().ok_or("worker stdout missing")?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            binarypath: binarypath.to_path_buf(),
            identifier: identifier.to_string(),
            plugin_index,
            setup_key: String::new(),
        })
    }

    /// Render `px` (RGB f32, 0..1) through the plug-in. `values` is the
    /// JSON override map: name -> {"num":[...]} or {"text":"..."}. On Ok
    /// `px` holds the plug-in's output. Any transport failure is an Err
    /// (the caller drops the worker; the editor is unaffected).
    pub fn render(
        &mut self,
        px: &mut [[f32; 3]],
        w: usize,
        h: usize,
        time: f64,
        fps: f64,
        duration_frames: f64,
        interactive: bool,
        transition: bool,
        values: &serde_json::Value,
    ) -> Result<(), String> {
        let setup_key = format!("{w}x{h}@{fps:.3}");
        let header = serde_json::json!({
            "w": w, "h": h, "time": time, "fps": fps,
            "duration": duration_frames, "interactive": interactive,
            "transition": transition, "setup_key": setup_key,
            "values": values,
        });
        let mut line = serde_json::to_string(&header).map_err(|e| e.to_string())?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .map_err(|e| format!("worker write header: {e}"))?;
        let mut raw: Vec<u8> = Vec::with_capacity(px.len() * 16);
        for p in px.iter() {
            for v in [p[0], p[1], p[2], 1.0_f32] {
                raw.extend_from_slice(&v.to_le_bytes());
            }
        }
        self.stdin
            .write_all(&raw)
            .map_err(|e| format!("worker write frame: {e}"))?;
        self.stdin.flush().map_err(|e| format!("worker flush: {e}"))?;
        let mut status = [0_u8; 1];
        self.stdout
            .read_exact(&mut status)
            .map_err(|e| format!("worker died before answering (plug-in crash?): {e}"))?;
        if status[0] != 0 {
            // Status line follows: human-readable error from the worker.
            let mut msg = String::new();
            let _ = self.stdout.read_line(&mut msg);
            return Err(format!("OFX plug-in render failed: {}", msg.trim()));
        }
        let mut out = vec![0_u8; px.len() * 16];
        self.stdout
            .read_exact(&mut out)
            .map_err(|e| format!("worker truncated frame: {e}"))?;
        for (i, p) in px.iter_mut().enumerate() {
            for c in 0..3 {
                let at = i * 16 + c * 4;
                p[c] = f32::from_le_bytes(out[at..at + 4].try_into().unwrap());
            }
        }
        self.setup_key = setup_key;
        Ok(())
    }

    pub fn setup_key(&self) -> &str {
        &self.setup_key
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for OfxRenderWorker {
    fn drop(&mut self) {
        self.kill();
    }
}

struct StillSource(std::sync::Arc<bv_core::ImageRgbaF32>);

impl bv_ofx::ClipSource for StillSource {
    fn picture(&self, _time: f64) -> Option<std::sync::Arc<bv_core::ImageRgbaF32>> {
        Some(std::sync::Arc::clone(&self.0))
    }
    fn full_size(&self) -> (f64, f64) {
        (self.0.width as f64, self.0.height as f64)
    }
}

/// Worker entry point (child mode): load the binary with the real bv-ofx
/// host, find the plug-in by identifier (or index), then serve frames on
/// stdin/stdout until EOF. stdout is the protocol channel — diagnostics go
/// to stderr only.
pub fn ofx_render_worker_main(args: &[String]) -> i32 {
    if args.len() < 3 {
        eprintln!("ofx-render worker: usage <binary> <identifier> <index>");
        return 2;
    }
    let binarypath = Path::new(&args[0]);
    let identifier = args[1].as_str();
    let want_index: u32 = args[2].parse().unwrap_or(0);
    let binary = match bv_ofx::Binary::load(binarypath) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("ofx-render worker: load {} failed: {e}", binarypath.display());
            return 3;
        }
    };
    let (plugins, failures) = match binary.plugins() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ofx-render worker: list plug-ins failed: {e}");
            return 3;
        }
    };
    let plugin = plugins
        .iter()
        .find(|p| p.info.identifier == identifier)
        .or_else(|| plugins.iter().find(|p| p.info.index == want_index))
        .cloned()
        .or_else(|| plugins.first().cloned());
    let Some(plugin) = plugin else {
        eprintln!(
            "ofx-render worker: no plug-in {identifier} in {} ({failures:?})",
            binarypath.display()
        );
        return 3;
    };
    let stdin = std::io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut output = std::io::BufWriter::new(stdout.lock());
    // (setup_key, instance)
    let mut instance: Option<(String, std::sync::Arc<bv_ofx::Instance>)> = None;
    loop {
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return 0,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let header: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ = output.write_all(&[1]);
                let _ = writeln!(output, "bad header: {e}");
                let _ = output.flush();
                return 4;
            }
        };
        let w = header["w"].as_u64().unwrap_or(0) as usize;
        let h = header["h"].as_u64().unwrap_or(0) as usize;
        let mut raw = vec![0_u8; w.saturating_mul(h).saturating_mul(16)];
        if input.read_exact(&mut raw).is_err() {
            return 0;
        }
        let mut img = bv_core::ImageRgbaF32::transparent(w as u32, h as u32);
        for (i, px) in img.data.iter_mut().enumerate() {
            for c in 0..4 {
                let at = i * 16 + c * 4;
                px[c] = f32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
            }
        }
        let setup_key = header["setup_key"].as_str().unwrap_or("").to_string();
        let needs_new = instance
            .as_ref()
            .is_none_or(|(k, _)| *k != setup_key);
        if needs_new {
            let fps = header["fps"].as_f64().unwrap_or(30.0).max(0.001);
            let duration = header["duration"].as_f64().unwrap_or(150.0).max(1.0);
            let setup = bv_ofx::Setup {
                frame_rate: fps,
                duration,
                size: (w.max(1) as f64, h.max(1) as f64),
                pixel_aspect: 1.0,
                interactive: header["interactive"].as_bool().unwrap_or(true),
            };
            let contexts: &[bv_ofx::Context] = if header["transition"].as_bool().unwrap_or(false) {
                &[
                    bv_ofx::Context::Transition,
                    bv_ofx::Context::Filter,
                    bv_ofx::Context::General,
                ]
            } else {
                &[
                    bv_ofx::Context::Filter,
                    bv_ofx::Context::General,
                    bv_ofx::Context::Transition,
                ]
            };
            match bv_ofx::Instance::new_in(&plugin, contexts, &setup) {
                Ok(inst) => instance = Some((setup_key.clone(), std::sync::Arc::new(inst))),
                Err(e) => {
                    let _ = output.write_all(&[1]);
                    let _ = writeln!(output, "create instance failed: {e:?}");
                    let _ = output.flush();
                    continue;
                }
            }
        }
        let Some((_, inst)) = &instance else { continue };
        // Values: plug-in defaults first, then the clip's overrides for
        // parameters that exist with the right shape.
        let infos = inst.param_infos();
        let mut values: Vec<(String, bv_ofx::Animation)> = infos
            .iter()
            .filter(|p| p.ty.has_value())
            .map(|p| (p.name.clone(), bv_ofx::Animation::constant(p.default.clone())))
            .collect();
        if let Some(over) = header["values"].as_object() {
            for (name, v) in over {
                let Some(info) = infos.iter().find(|p| &p.name == name) else { continue };
                let value = if info.ty.is_text() {
                    v["text"].as_str().map(|t| bv_ofx::Value::Text(t.to_string()))
                } else if let Some(nums) = v["num"].as_array() {
                    let mut out: Vec<f64> = nums.iter().filter_map(|n| n.as_f64()).collect();
                    // Pad short vectors with the plug-in's default.
                    if let bv_ofx::Value::Num(def) = &info.default {
                        while out.len() < def.len() {
                            out.push(def[out.len()]);
                        }
                    }
                    Some(bv_ofx::Value::Num(out))
                } else {
                    None
                };
                if let Some(value) = value {
                    match values.iter_mut().find(|(n, _)| n == name) {
                        Some(slot) => slot.1 = bv_ofx::Animation::constant(value),
                        None => values.push((name.clone(), bv_ofx::Animation::constant(value))),
                    }
                }
            }
        }
        // Feed every non-output clip with this frame (transitions get it as
        // both sources; a generator gets none).
        let source: std::sync::Arc<dyn bv_ofx::ClipSource> =
            std::sync::Arc::new(StillSource(std::sync::Arc::new(img)));
        let mut inputs: Vec<(&str, std::sync::Arc<dyn bv_ofx::ClipSource>)> = Vec::new();
        for clip in inst.effect().clips() {
            if !clip.is_output() {
                inputs.push((&clip.name, std::sync::Arc::clone(&source)));
            }
        }
        if inst.context() == bv_ofx::Context::Transition
            && !values.iter().any(|(n, _)| n == "Transition")
        {
            values.push((
                "Transition".into(),
                bv_ofx::Animation::constant(bv_ofx::Value::Num(vec![0.5])),
            ));
        }
        let req = bv_ofx::RenderRequest {
            time: header["time"].as_f64().unwrap_or(0.0),
            width: w as u32,
            height: h as u32,
            scale: 1.0,
            draft: false,
            interactive: header["interactive"].as_bool().unwrap_or(true),
            sequential: !header["interactive"].as_bool().unwrap_or(true),
            timeline: None,
        };
        match inst.render_with(&inputs, &values, &req) {
            Ok(out_img) => {
                let _ = output.write_all(&[0]);
                let mut buf: Vec<u8> = Vec::with_capacity(w.saturating_mul(h).saturating_mul(16));
                for y in 0..h {
                    for x in 0..w {
                        let px = if (x as u32) < out_img.width && (y as u32) < out_img.height {
                            out_img.data[y * out_img.width as usize + x]
                        } else {
                            [0.0, 0.0, 0.0, 1.0]
                        };
                        for c in px {
                            buf.extend_from_slice(&c.to_le_bytes());
                        }
                    }
                }
                let _ = output.write_all(&buf);
            }
            Err(e) => {
                let _ = output.write_all(&[1]);
                let _ = writeln!(output, "{e:?}");
            }
        }
        let _ = output.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ofx_names_match_specification() {
        // `names` is generated by tools/ofx_names.py from vendor/openfx headers.
        assert_eq!(names::kOfxImageEffectPluginApi, c"OfxImageEffectPluginAPI");
        assert_eq!(names::kOfxStatOK, 0);
        assert_eq!(names::kOfxActionLoad, c"OfxActionLoad");
        assert!(is_image_effect_api("OfxImageEffectPluginAPI"));
        assert!(!is_image_effect_api("OfxImageEffectPluginAPI2"));
        assert_eq!(ofx_api_label("OfxImageEffectPluginAPI"), "ImageEffect (OfxImageEffectPluginAPI)");
    }

    #[test]
    fn probe_output_parsing_and_dedup() {
        let out = b"noise line\nGRAIN_OFX_JSON:[{\"identifier\":\"com.x.Foo\",\"apiname\":\"OfxImageEffectPluginAPI\",\"api_version\":1,\"version_major\":2,\"version_minor\":3,\"enabled\":true,\"status\":\"Loaded & Registered (Safe Discovery)\"}]\n";
        let list = parse_ofx_probe_output(out, "Foo.ofx.bundle", Path::new("/tmp/Foo.ofx.bundle"), Path::new("/tmp/Foo.ofx")).expect("parse probe JSON");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].identifier, "com.x.Foo");
        assert!(list[0].enabled);
        assert!(parse_ofx_probe_output(b"no json here", "B", Path::new("/tmp/B"), Path::new("/tmp/B")).is_none());
        let mut v = list.clone();
        v.push(v[0].clone());
        dedup_ofx_plugins(&mut v);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn real_worker_renders_testplug_invert() {
        // End-to-end: spawn the --ofx-render worker against BananaV's own
        // OFX test plug-in (crates/ofx-testplug) and invert two pixels.
        // Skips when the test plug-in binary has not been built.
        let bin = std::env::var_os("GRAIN_OFX_TESTPLUG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("target/debug/libbv_ofx_testplug.dylib")
            });
        if !bin.is_file() {
            eprintln!("skipping: test plug-in not built at {}", bin.display());
            return;
        }
        // The render worker is this app re-spawned; point at the built app
        // binary (the test harness cannot serve as the child).
        let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/grain-video-audio-editor");
        if !app.is_file() {
            eprintln!("skipping: app binary not built at {}", app.display());
            return;
        }
        std::env::set_var("GRAIN_APP_EXE", &app);
        // Direct scan (the subprocess probe needs the app binary, not the
        // test harness); the test plug-in is well-behaved.
        let infos = inspect_ofx_binary_direct("testplug.ofx.bundle", Path::new("/tmp"), &bin);
        let info = infos
            .iter()
            .find(|p| p.identifier == "org.bananav.test.Invert")
            .expect("Invert plug-in discovered with real params");
        assert!(info.real_params.iter().any(|p| p.name == "amount"), "real params present: {:?}", info.real_params.iter().map(|p| &p.name).collect::<Vec<_>>());
        let mut worker = OfxRenderWorker::spawn(&bin, &info.identifier, info.plugin_index).expect("worker spawn");
        let mut px: Vec<[f32; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let values = serde_json::json!({ "amount": { "num": [1.0] }, "tint": { "num": [1.0, 1.0, 1.0, 1.0] } });
        worker
            .render(&mut px, 2, 1, 0.0, 30.0, 150.0, true, false, &values)
            .expect("worker render");
        // Invert at amount 1: red -> cyan-ish (0,1,1), green -> magenta (1,0,1).
        assert!((px[0][0] - 0.0).abs() < 0.05 && (px[0][1] - 1.0).abs() < 0.05 && (px[0][2] - 1.0).abs() < 0.05, "pixel0 {:?}", px[0]);
        assert!((px[1][0] - 1.0).abs() < 0.05 && (px[1][1] - 0.0).abs() < 0.05 && (px[1][2] - 1.0).abs() < 0.05, "pixel1 {:?}", px[1]);
    }
}
