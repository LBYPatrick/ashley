use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Package {
    name: Option<String>,
    dependencies: Option<BTreeMap<String, Value>>,
    dev_dependencies: Option<BTreeMap<String, Value>>,
}

pub fn detect(root: &Path) -> Value {
    let mut flags = BTreeMap::new();
    for key in "python typescript javascript go rust java dart c cpp shell react nextjs vue svelte fastapi django flask express flutter docker makefile git ci_github ci_gitlab npm pnpm yarn uv pip cargo has_tests has_readme".split_whitespace() {
        flags.insert(key, Value::Bool(false));
    }
    flags.insert(
        "name",
        json!(
            root.file_name()
                .map(|s| s.to_string_lossy())
                .unwrap_or_else(|| root.to_string_lossy())
        ),
    );
    let file = |name: &str| root.join(name).is_file();
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap_or_default();
    for (key, names) in [
        (
            "python",
            &[
                "pyproject.toml",
                "setup.py",
                "setup.cfg",
                "requirements.txt",
                "uv.lock",
            ][..],
        ),
        ("pip", &["requirements.txt"]),
        ("uv", &["uv.lock"]),
        ("javascript", &["package.json"]),
        ("typescript", &["tsconfig.json"]),
        ("go", &["go.mod"]),
        ("cpp", &["CMakeLists.txt"]),
        ("makefile", &["Makefile"]),
        ("ci_gitlab", &[".gitlab-ci.yml"]),
        ("rust", &["Cargo.toml"]),
        ("cargo", &["Cargo.toml"]),
        ("java", &["pom.xml", "build.gradle"]),
        ("dart", &["pubspec.yaml"]),
        ("docker", &["Dockerfile", "docker-compose.yml"]),
        (
            "has_readme",
            &["README.md", "README.rst", "README.txt", "README"],
        ),
    ] {
        flags.insert(key, json!(names.iter().any(|name| file(name))));
    }
    let py = read("pyproject.toml").to_lowercase();
    for key in ["fastapi", "django", "flask"] {
        flags.insert(key, json!(py.contains(key)));
    }
    flags.insert("flutter", json!(read("pubspec.yaml").contains("flutter")));
    flags.insert("git", json!(root.join(".git").exists()));
    flags.insert("ci_github", json!(root.join(".github/workflows").is_dir()));
    flags.insert(
        "has_tests",
        json!(
            ["tests", "test", "__tests__", "spec"]
                .iter()
                .any(|n| root.join(n).is_dir())
        ),
    );
    flags.insert(
        "shell",
        json!([root.to_path_buf(), root.join("scripts")].iter().any(|d| {
            fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().ends_with(".sh"))
        })),
    );
    for (name, key) in [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("package-lock.json", "npm"),
    ] {
        if file(name) {
            flags.insert(key, json!(true));
            break;
        }
    }
    if let Ok(package) = serde_json::from_str::<Package>(&read("package.json")) {
        if let Some(name) = package.name {
            flags.insert("name", json!(name));
        }
        for deps in [package.dependencies, package.dev_dependencies]
            .into_iter()
            .flatten()
        {
            for key in ["typescript", "react", "vue", "svelte", "express"] {
                if deps.contains_key(key) {
                    flags.insert(key, json!(true));
                }
            }
            if deps.contains_key("next") {
                flags.insert("nextjs", json!(true));
            }
            if deps.contains_key("next") || deps.contains_key("react-dom") {
                flags.insert("react", json!(true));
            }
        }
    }
    json!(flags)
}
