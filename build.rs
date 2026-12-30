//! Compiles the Swift half of the app and builds in the service credentials.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the credentials come from when they are not in the environment. Not in git.
const SECRETS: &str = "secrets.env";
const CREDENTIALS: [&str; 4] = [
    "DISCOGS_CONSUMER_KEY",
    "DISCOGS_CONSUMER_SECRET",
    "LASTFM_API_KEY",
    "LASTFM_API_SECRET",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    credentials();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        swift("native/AppleServices.swift");
    }
}

/// Passes each credential on to the compiler, as `VINYL_<name>`. One that is missing is
/// left empty, so the app builds and says so when it runs.
fn credentials() {
    println!("cargo:rerun-if-changed={SECRETS}");
    let file = std::fs::read_to_string(SECRETS).unwrap_or_default();
    for name in CREDENTIALS {
        println!("cargo:rerun-if-env-changed={name}");
        let value = env::var(name).ok().or_else(|| {
            file.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == name).then(|| value.trim().trim_matches('"').to_owned())
            })
        });
        let value = value.unwrap_or_default();
        if value.is_empty() {
            println!("cargo:warning={name} is not set: see secrets.env.example");
        }
        println!("cargo:rustc-env=VINYL_{name}={value}");
    }
}

fn swift(source: &str) {
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let library = out.join("libapple_services.a");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };
    let oldest = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "15.0".into());
    let release = env::var("PROFILE").as_deref() == Ok("release");
    let sdk = output(Command::new("xcrun").args(["--sdk", "macosx", "--show-sdk-path"]));

    let status = Command::new("xcrun")
        .args([
            "--sdk",
            "macosx",
            "swiftc",
            "-emit-library",
            "-static",
            "-parse-as-library",
        ])
        .args([
            "-module-name",
            "AppleServices",
            "-swift-version",
            "5",
            "-warnings-as-errors",
        ])
        .arg(if release { "-O" } else { "-Onone" })
        .args([
            "-target",
            &format!("{arch}-apple-macosx{oldest}"),
            "-sdk",
            &sdk,
        ])
        .arg("-o")
        .arg(&library)
        .arg(source)
        .status()
        .expect("swiftc runs: install the Command Line Tools with xcode-select --install");
    assert!(status.success(), "{source} did not compile");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=apple_services");
    // Swift's own libraries have been part of macOS since 10.14.4; the SDK says where.
    println!(
        "cargo:rustc-link-search=native={}",
        Path::new(&sdk).join("usr/lib/swift").display()
    );
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}

fn output(command: &mut Command) -> String {
    let output = command.output().expect("xcrun runs");
    assert!(
        output.status.success(),
        "xcrun could not find the macOS SDK"
    );
    String::from_utf8(output.stdout)
        .expect("a path")
        .trim()
        .to_owned()
}
