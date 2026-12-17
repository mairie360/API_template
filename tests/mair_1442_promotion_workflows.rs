//! MAIR-1442: an API generated from this template must run newman, ZAP and k6 (and the GDPR
//! prod gates) in the nightly gates and in the manual promotions. This guard fails when one of
//! the three workflows is missing, so a copy of the template cannot silently lose the gates.

use std::path::Path;

const PROMOTION_WORKFLOWS: [&str; 3] = [
    "promote-staging.yml",
    "promote-prod.yml",
    "nightly-gates.yml",
];

#[test]
fn mair_1442_the_promotion_workflows_are_present() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    let missing: Vec<_> = PROMOTION_WORKFLOWS
        .iter()
        .filter(|name| !dir.join(name).is_file())
        .collect();
    assert!(
        missing.is_empty(),
        "missing workflows (copy them from Auth_API): {missing:?}"
    );
}

#[test]
fn mair_1442_the_promotion_workflows_target_the_apis_stack() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    for name in PROMOTION_WORKFLOWS {
        let text = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        assert!(
            text.contains("stack: apis") || name == "nightly-gates.yml",
            "{name} must run the `apis` stack"
        );
        assert!(text.contains("package_name:"), "{name} names no package");
    }
}
