//! Every crate of the workspace has a feature here, is in `full`, is an optional dependency and is
//! listed in the documentation, so that a new crate cannot be forgotten.

use std::fs;
use std::path::Path;

#[test]
fn every_crate_has_a_feature() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    let manifest = fs::read_to_string(here.join("Cargo.toml")).unwrap();
    let lib = fs::read_to_string(here.join("src/lib.rs")).unwrap();
    let features = manifest
        .split("\n[features]")
        .nth(1)
        .unwrap()
        .split("\n[dependencies]")
        .next()
        .unwrap();
    let full = features
        .split("full = [")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap();

    let mut seen = 0;
    for group in fs::read_dir(&root).unwrap() {
        for dir in fs::read_dir(group.unwrap().path()).unwrap() {
            let dir = dir.unwrap().path();
            let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
            let Some(feature) = name.strip_prefix("cartnip-") else {
                continue;
            };
            if !dir.join("Cargo.toml").exists() {
                continue;
            }
            seen += 1;
            let module = feature.replace('-', "_");
            assert!(
                features.contains(&format!("\n{feature} = [")),
                "no feature `{feature}`"
            );
            assert!(
                features.contains(&format!("\"dep:{name}\"")),
                "`{feature}` does not turn on `{name}`"
            );
            assert!(
                full.contains(&format!("\"{feature}\"")),
                "`{feature}` is not in `full`"
            );
            assert!(
                manifest.contains(&format!(
                    "\n{name} = {{ workspace = true, optional = true }}"
                )),
                "`{name}` is not an optional dependency"
            );
            assert!(
                lib.contains(&format!("pub use {} as {module};", name.replace('-', "_"))),
                "`{name}` is not re-exported"
            );
            assert!(
                lib.contains(&format!("- `{feature}`: ")),
                "`{feature}` is not documented"
            );
        }
    }
    assert!(
        seen > 70,
        "found only {seen} crates: did the layout change?"
    );
}
