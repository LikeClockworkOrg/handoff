//! Builds the bridge to Apple's on-device language model (swift/AppleModel.swift) when the
//! target is Apple silicon and the SDK has the FoundationModels framework, and turns on the
//! `apple_model` cfg. Elsewhere (Intel Macs, older SDKs, Windows, Linux) nothing is built and the
//! model is simply unavailable.

use std::path::{Path, PathBuf};
use std::process::Command;

fn xcrun(args: &[&str]) -> Option<String> {
    let out = Command::new("xcrun").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn main() {
    println!("cargo::rerun-if-changed=swift/AppleModel.swift");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(apple_model)");
    if std::env::var("TARGET").as_deref() != Ok("aarch64-apple-darwin") {
        return;
    }
    let Some(sdk) = xcrun(&["--sdk", "macosx", "--show-sdk-path"]) else { return };
    if !Path::new(&sdk).join("System/Library/Frameworks/FoundationModels.framework").exists() {
        println!("cargo::warning=This SDK has no FoundationModels: Apple's on-device model is left out of this build.");
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let lib = out.join("libhandoff_apple_model.a");
    let ok = Command::new("xcrun")
        .args(["swiftc", "-parse-as-library", "-emit-library", "-static", "-module-name", "HandoffAppleModel", "-O"])
        .args(["-target", "arm64-apple-macosx12.0", "-sdk", &sdk])
        .arg("swift/AppleModel.swift")
        .arg("-o")
        .arg(&lib)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        println!("cargo::warning=Could not build the bridge to Apple's on-device model; it is left out of this build.");
        return;
    }
    println!("cargo::rustc-link-search=native={}", out.display());
    println!("cargo::rustc-link-lib=static=handoff_apple_model");
    // The Swift runtime: in the OS (/usr/lib/swift), with the toolchain's compatibility libraries.
    println!("cargo::rustc-link-search=native={sdk}/usr/lib/swift");
    if let Some(swift) = xcrun(&["--find", "swift"]) {
        let toolchain = Path::new(&swift).parent().and_then(Path::parent).map(|p| p.join("lib/swift/macosx"));
        if let Some(t) = toolchain {
            println!("cargo::rustc-link-search=native={}", t.display());
        }
    }
    println!("cargo::rustc-cfg=apple_model");
}
