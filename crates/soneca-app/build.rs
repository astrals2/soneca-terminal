use std::{env, fs, path::PathBuf};

fn main() {
    const PERSONAL_ICON_DIR: &str = "SONECA_PERSONAL_ICON_DIR";
    println!("cargo:rerun-if-env-changed={PERSONAL_ICON_DIR}");

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest path"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output path"));
    let public_assets = manifest.join("../../assets");
    let personal_assets = env::var_os(PERSONAL_ICON_DIR).map(PathBuf::from);
    let png = match &personal_assets {
        Some(directory) => directory.join("soneca.png"),
        None => public_assets.join("soneca-256.png"),
    };

    println!("cargo:rerun-if-changed={}", png.display());
    fs::copy(png, output.join("window-icon.png")).expect("copy Soneca window icon");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico = personal_assets.unwrap_or(public_assets).join("soneca.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    let icon = output.join("soneca.ico");
    fs::copy(ico, &icon).expect("copy Soneca executable icon");
    let icon_path = icon.to_str().expect("Unicode icon path").replace('\\', "/");
    let resource = output.join("soneca.rc");
    fs::write(&resource, format!("1 ICON \"{icon_path}\"\n")).expect("write Windows resource");
    embed_resource::compile(resource, embed_resource::NONE)
        .manifest_required()
        .expect("embed Soneca icon in the Windows executable");
}
