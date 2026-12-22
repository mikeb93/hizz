/// Where the app is distributed. Decided by the environment variable `APP_VARIANT`, which
/// vite.config.ts reads as well. Without it, the build is one for development.
const VARIANTS: [&str; 3] = ["direct", "mas", "msstore"];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(variant, values(\"direct\", \"mas\", \"msstore\"))");
    println!("cargo::rerun-if-env-changed=APP_VARIANT");
    let variant = std::env::var("APP_VARIANT").unwrap_or_default();
    // The updater is a package of its own, which only a feature can leave out.
    assert_eq!(
        variant == "direct",
        std::env::var_os("CARGO_FEATURE_UPDATES").is_some(),
        "the feature \"updates\" belongs to APP_VARIANT=direct"
    );
    if !variant.is_empty() {
        assert!(
            VARIANTS.contains(&variant.as_str()),
            "unknown APP_VARIANT: {variant}"
        );
        println!("cargo::rustc-cfg=variant=\"{variant}\"");
    }
    println!("cargo::rerun-if-changed=tauri.conf.json");
    let config = std::fs::read_to_string("tauri.conf.json").expect("tauri.conf.json is missing");
    let config: serde_json::Value = serde_json::from_str(&config).expect("invalid configuration");
    let homepage = config["bundle"]["homepage"]
        .as_str()
        .expect("homepage is missing");
    println!("cargo::rustc-env=HOMEPAGE={homepage}");
    tauri_build::build();
}
