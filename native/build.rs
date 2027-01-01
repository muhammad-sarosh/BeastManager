use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-env-changed=QT_ROOT");
    let windows = cfg!(windows);
    let root = env::var_os("QT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr"));
    let includes = root.join(if root.join("include/qt6").exists() {
        "include/qt6"
    } else {
        "include"
    });
    let mut cpp = cc::Build::new();
    cpp.cpp(true)
        .std("c++17")
        .include(&includes)
        .flag_if_supported("/utf-8")
        .flag_if_supported("/Zc:__cplusplus")
        .flag_if_supported("/permissive-")
        .flag_if_supported("-fPIC");
    for module in ["Core", "Gui", "Widgets", "Svg"] {
        cpp.include(includes.join(format!("Qt{module}")));
    }
    for file in [
        "ui.cpp",
        "config.hpp",
        "share.hpp",
        "updates.hpp",
        "style.qss",
        "art.hpp",
        "../version.py",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    let version = fs::read_to_string("../version.py").unwrap();
    let version = version
        .split("APP_VERSION = '")
        .nth(1)
        .unwrap()
        .split('\'')
        .next()
        .unwrap();
    println!("cargo:rustc-env=BEAST_VERSION={version}");
    cpp.file("ui.cpp").compile("qtbridge");
    let lib = root.join(if root.join("lib64").exists() {
        "lib64"
    } else {
        "lib"
    });
    println!("cargo:rustc-link-search=native={}", lib.display());
    for module in ["Widgets", "Svg", "Gui", "Core"] {
        println!("cargo:rustc-link-lib=Qt6{module}");
    }
    if !windows {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/lib");
    }
}
