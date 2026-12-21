/// Where the app is distributed. Decided by the environment variable `APP_VARIANT`, which
/// vite.config.ts reads as well. Without it, the build is one for development.
const VARIANTS: [&str; 3] = ["direct", "mas", "msstore"];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(variant, values(\"direct\", \"mas\", \"msstore\"))");
    println!("cargo::rerun-if-env-changed=APP_VARIANT");
    if let Ok(variant) = std::env::var("APP_VARIANT")
        && !variant.is_empty()
    {
        assert!(
            VARIANTS.contains(&variant.as_str()),
            "unknown APP_VARIANT: {variant}"
        );
        println!("cargo::rustc-cfg=variant=\"{variant}\"");
    }
    tauri_build::build();
}
