//! Builds the NGX shim when NVIDIA's DLSS SDK (`DLSS_SDK`) and the Vulkan SDK (`VULKAN_SDK`) are installed; without
//! them the crate is a stub that reports DLSS as missing. Nothing of either SDK is in the repository.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=src/ngx.c");
    for v in ["DLSS_SDK", "VULKAN_SDK"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64") {
        return;
    }
    let (Ok(sdk), Ok(vulkan)) = (env::var("DLSS_SDK"), env::var("VULKAN_SDK")) else { return };
    let (sdk, vulkan) = (Path::new(&sdk), Path::new(&vulkan));
    let dll = sdk.join("lib/Windows_x86_64/rel/nvngx_dlss.dll");
    if !dll.is_file() || !sdk.join("include/nvsdk_ngx_vk.h").is_file() || !vulkan.join("Include/vulkan/vulkan.h").is_file() {
        println!("cargo:warning=DLSS_SDK or VULKAN_SDK is set but incomplete: building without DLSS");
        return;
    }
    cc::Build::new().file("src/ngx.c").include(sdk.join("include")).include(vulkan.join("Include")).warnings(false).compile("mc3_ngx");
    println!("cargo:rustc-link-search=native={}", sdk.join("lib/Windows_x86_64/x64").display());
    let static_crt = env::var("CARGO_CFG_TARGET_FEATURE").is_ok_and(|f| f.split(',').any(|f| f == "crt-static"));
    println!("cargo:rustc-link-lib=static={}", if static_crt { "nvsdk_ngx_s" } else { "nvsdk_ngx_d" });
    for l in ["advapi32", "user32"] {
        println!("cargo:rustc-link-lib={l}");
    }
    println!("cargo:rustc-cfg=ngx");
    // The DLL goes beside the executable, where the engine looks for it: OUT_DIR is target/<profile>/build/<crate>/out.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    if let Some(dir) = out.ancestors().nth(3) {
        let to = dir.join("nvngx_dlss.dll");
        let size = |p: &Path| fs::metadata(p).ok().map(|m| m.len());
        if size(&dll) != size(&to) && let Err(e) = fs::copy(&dll, &to) {
            println!("cargo:warning=nvngx_dlss.dll not copied to {}: {e}", to.display());
        }
    }
}
