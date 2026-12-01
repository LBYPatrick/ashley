use serde_json::{Value, json};

#[test]
fn release_waits_for_checks_and_all_four_packages() {
    let workflow: Value =
        serde_yaml::from_str(include_str!("../.github/workflows/release.yaml")).unwrap();
    let jobs = &workflow["jobs"];
    assert_eq!(jobs["package"]["needs"], json!(["version", "gate"]));
    assert_eq!(
        jobs["package"]["strategy"]["matrix"],
        json!({"platform":["darwin","linux"], "arch":["arm64","amd64"]})
    );
    assert_eq!(jobs["publish"]["needs"], json!(["version", "package"]));
    assert_eq!(jobs["publish"]["permissions"], json!({"contents": "write"}));
}
