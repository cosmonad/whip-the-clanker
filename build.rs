#[path = "build/icon.rs"]
mod icon;
#[path = "src/labels.rs"]
mod labels;
use std::{env, fs, path::PathBuf};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        icon::embed();
    }
    println!("cargo:rerun-if-env-changed=WHIP_FONT");
    println!("cargo:rerun-if-changed=src/labels.rs");
    let path = PathBuf::from(
        env::var_os("WHIP_FONT")
            .filter(|p| !p.is_empty())
            .expect("Set WHIP_FONT to the path of a TTF or OTF font before building."),
    );
    println!("cargo:rerun-if-changed={}", path.display());
    let bytes =
        fs::read(&path).unwrap_or_else(|e| panic!("Cannot read WHIP_FONT {}: {e}", path.display()));
    labels::validate_font(&bytes).unwrap_or_else(|e| panic!("Invalid WHIP_FONT: {e}"));
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("whip.font"),
        bytes,
    )
    .expect("Cannot stage WHIP_FONT");
}
