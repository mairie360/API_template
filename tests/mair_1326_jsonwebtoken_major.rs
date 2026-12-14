//! A service generated from the template must build a single jsonwebtoken: the one of
//! mairie360_api_lib, whose public API exposes its key, header and error types. The template's own
//! dev-dependency stayed on jsonwebtoken 11 while the lib moved to 12 (RUSTSEC-2026-0620), so two
//! majors were compiled and the tests signed tokens with the older one. Renovate bumps the lib and
//! jsonwebtoken in the same PR.

use std::fs;
use std::path::Path;

fn read(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// Versions of `package` in a `Cargo.lock`.
fn locked_versions(lock: &str, package: &str) -> Vec<String> {
    let name = format!("name = \"{package}\"");
    let lines: Vec<&str> = lock.lines().collect();
    lines
        .windows(2)
        .filter(|pair| pair[0].trim() == name)
        .filter_map(|pair| pair[1].trim().strip_prefix("version = "))
        .map(|version| version.trim_matches('"').to_owned())
        .collect()
}

#[test]
fn mair_1326_one_jsonwebtoken_major_the_one_of_the_lib() {
    let versions = locked_versions(&read("Cargo.lock"), "jsonwebtoken");
    assert_eq!(
        versions.len(),
        1,
        "Cargo.lock builds several jsonwebtoken: {versions:?}"
    );
    assert!(
        versions[0].starts_with("12."),
        "jsonwebtoken {} is older than the one of mairie360_api_lib 7",
        versions[0]
    );
}

#[test]
fn mair_1326_lock_reader_sees_every_version() {
    let lock = "[[package]]\nname = \"jsonwebtoken\"\nversion = \"11.1.0\"\n\n[[package]]\nname = \"jsonwebtoken\"\nversion = \"12.0.0\"\n";
    assert_eq!(
        locked_versions(lock, "jsonwebtoken"),
        vec!["11.1.0".to_owned(), "12.0.0".to_owned()]
    );
}

#[test]
fn mair_1326_renovate_moves_the_lib_and_jsonwebtoken_together() {
    let config: serde_json::Value =
        serde_json::from_str(&read("renovate.json")).expect("renovate.json is JSON");
    let grouped = config["packageRules"]
        .as_array()
        .expect("packageRules")
        .iter()
        .any(|rule| {
            let names: Vec<&str> = rule["matchPackageNames"]
                .as_array()
                .map(|names| names.iter().filter_map(|n| n.as_str()).collect())
                .unwrap_or_default();
            rule["groupName"].is_string()
                && names.contains(&"mairie360_api_lib")
                && names.contains(&"jsonwebtoken")
        });
    assert!(
        grouped,
        "no Renovate group holds mairie360_api_lib and jsonwebtoken"
    );
}
