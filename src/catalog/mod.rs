mod cli;
pub mod install;
mod project;
mod source;
mod template;
pub use cli::command;
pub use project::detect;
pub use source::Catalog;
pub use template::prompt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, io, path::Path};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Definition {
    pub name: String,
    pub description: String,
    pub output: String,
    pub preamble: String,
    pub epilogue: String,
    pub extends: String,
    pub components: Option<Vec<String>>,
    pub resources: Option<Vec<String>>,
    #[serde(rename = "components+")]
    pub components_append: Vec<String>,
    #[serde(rename = "resources+")]
    pub resources_append: Vec<String>,
    pub workflow: Option<Workflow>,
    pub checklist: Vec<String>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Workflow {
    pub name: String,
    pub steps: Vec<Step>,
}
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Step {
    pub name: String,
    pub instructions: Vec<String>,
    pub validation: String,
}

pub struct Document {
    pub output: String,
    pub content: String,
}

fn check_name(name: &str) -> Result<(), String> {
    if (source::valid_path(name) || name == ".") && !name.contains('/') {
        Ok(())
    } else {
        Err(format!("invalid skill name {name:?}"))
    }
}

const WORKFLOW_RULES: &str = concat!(
    "**IMPORTANT — Sequential Workflow Orchestration Rules:**\n",
    "- Execute steps in numbered order. Never jump ahead.\n",
    "- After completing each step, validate it succeeded before proceeding.\n",
    "- If validation fails, fix the issue in the current step before moving on. Retry up to 2 times.\n",
    "- If a step fails after retries, report to the user: what failed, what you tried, and suggested next steps.\n",
    "- On unrecoverable failure, rollback partial changes so the codebase is left clean.\n",
    "- Announce each step before starting (e.g., \"Step 1: Analyzing the codebase...\").\n"
);
fn workflow(w: &Workflow) -> String {
    let mut lines = vec![format!("## Workflow: {}\n", w.name), WORKFLOW_RULES.into()];
    for (i, s) in w.steps.iter().enumerate() {
        lines.push(format!("### Step {}: {}", i + 1, s.name));
        for (j, line) in s.instructions.iter().enumerate() {
            lines.push(format!("{}. {line}", j + 1));
        }
        lines.push(format!("- **Validation:** {}\n", s.validation));
    }
    lines.join("\n")
}
impl Catalog {
    pub fn load(&self, name: &str) -> Result<Definition, String> {
        self.load_parent(name, &mut HashSet::new())
    }
    fn load_parent(&self, name: &str, seen: &mut HashSet<String>) -> Result<Definition, String> {
        check_name(name)?;
        if !seen.insert(name.into()) {
            return Err(format!("skill inheritance cycle at {name:?}"));
        }
        let data = self
            .read(&format!("skills/{name}.jsonc"))
            .map_err(|e| format!("load skill {name:?}: {e}"))?;
        let def: Definition =
            json5::from_str(&data).map_err(|e| format!("parse skill {name:?}: {e}"))?;
        self.resolve_definition(def, seen)
    }
    fn resolve_definition(
        &self,
        mut def: Definition,
        seen: &mut HashSet<String>,
    ) -> Result<Definition, String> {
        if !def.extends.is_empty() {
            let parent = self.load_parent(&def.extends, seen)?;
            for (child, base, extra) in [
                (
                    &mut def.components,
                    parent.components,
                    &mut def.components_append,
                ),
                (
                    &mut def.resources,
                    parent.resources,
                    &mut def.resources_append,
                ),
            ] {
                if child.is_none() {
                    let mut merged = base.unwrap_or_default();
                    merged.append(extra);
                    *child = Some(merged);
                }
                extra.clear();
            }
            def.extends.clear();
        }
        Ok(def)
    }
    pub fn document(&self, name: &str) -> Result<String, String> {
        check_name(name)?;
        for candidate in [format!("a-{name}"), name.to_string()] {
            match self.read(&format!("generated/{candidate}/SKILL.md")) {
                Ok(text) => return Ok(text),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        let stem = name.strip_prefix("a-").unwrap_or(name);
        if self.file(&format!("skills/{stem}.jsonc")) {
            return Ok(self.assemble(stem, None)?.content);
        }
        Err(format!(
            "skill {name:?} not found; use 'ash list' to see available skills"
        ))
    }
    pub fn assemble(&self, name: &str, project: Option<&Value>) -> Result<Document, String> {
        let def = self.load(name)?;
        self.render_definition(name, def, project)
    }
    pub fn render_definition(
        &self,
        name: &str,
        def: Definition,
        project: Option<&Value>,
    ) -> Result<Document, String> {
        let def = self.resolve_definition(def, &mut HashSet::from([name.to_string()]))?;
        if def.name.is_empty() || def.description.is_empty() || def.output.is_empty() {
            return Err(format!(
                "skill {name:?} requires name, description and output"
            ));
        }
        let mut parts = vec![
            "---".into(),
            format!("name: {}", def.name),
            format!("description: {}", def.description),
            "---\n".into(),
        ];
        if !def.preamble.is_empty() {
            parts.push(format!("{}\n", def.preamble));
        }
        if let Some(w) = def.workflow {
            parts.push(workflow(&w));
        }
        parts.push("---\n".into());
        for component in def.components.unwrap_or_default() {
            let paths = if component.contains(['*', '?', '[']) {
                let paths = self
                    .matches(&component)
                    .map_err(|e| format!("component pattern {component:?}: {e}"))?;
                if paths.is_empty() {
                    parts.push(format!(
                        "<!-- WARNING: No files matched pattern: {component} -->\n"
                    ));
                }
                paths
            } else if self.file(&component) {
                vec![component]
            } else {
                parts.push(format!(
                    "<!-- WARNING: Component not found: {component} -->\n"
                ));
                vec![]
            };
            for path in paths {
                let text = self
                    .read(&path)
                    .map_err(|e| format!("read component {path:?}: {e}"))?;
                parts.push(
                    template::render(&text, project)
                        .map_err(|e| format!("render component {path:?}: {e}"))?,
                );
                parts.push("\n".into());
            }
        }
        let mut resources = Vec::new();
        for resource in def.resources.unwrap_or_default() {
            if self.file(&resource) {
                resources.push(resource);
            } else {
                parts.push(format!(
                    "<!-- WARNING: Resource not found: {resource} -->\n"
                ));
            }
        }
        if !resources.is_empty() {
            parts.extend(
                [
                    "---\n",
                    "## Reference Resources\n",
                    "Use these code templates as reference when implementing:\n",
                ]
                .map(str::to_string),
            );
        }
        for resource in resources {
            let text = self.read(&resource).map_err(|e| e.to_string())?;
            let path = Path::new(&resource);
            let lang = match path.extension().and_then(|e| e.to_str()) {
                Some("py") => "python",
                Some("ts" | "tsx") => "typescript",
                Some("js" | "jsx") => "javascript",
                Some("json") => "json",
                Some("sh") => "bash",
                _ => "",
            };
            parts.push(format!(
                "### `{}`\n\n```{lang}\n{}\n```\n",
                path.file_name().unwrap().to_string_lossy(),
                text.trim_end()
            ));
        }
        if !def.checklist.is_empty() {
            let mut lines = vec!["## Completion Checklist\n".into()];
            lines.extend(def.checklist.into_iter().map(|s| format!("- [ ] {s}")));
            parts.extend(["---\n".into(), lines.join("\n"), String::new()]);
        } else if !def.epilogue.is_empty() {
            parts.extend(["---\n".into(), format!("{}\n", def.epilogue)]);
        }
        Ok(Document {
            output: def.output,
            content: parts.join("\n"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;
    fn fixtures() -> Value {
        serde_json::from_str(include_str!("../../tests/fixtures/parity/python.json")).unwrap()
    }
    #[test]
    fn bundled_documents_and_prompts_match_reference() {
        let catalog = Catalog::embedded_for_test();
        let fixtures = fixtures();
        let skills = fixtures["bundled"].as_object().unwrap();
        assert_eq!(catalog.names().unwrap().len(), skills.len());
        for (name, expected) in skills {
            let doc = catalog.assemble(name, None).unwrap();
            assert_eq!(doc.output, expected["output"]);
            assert_eq!(
                format!("{:x}", Sha256::digest(&doc.content)),
                expected["sha256"],
                "{name}"
            );
            let text = prompt(&doc.content, "add login $HOME `literal`\nnext line", None).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(text)),
                expected["prompt_sha256"],
                "{name}"
            );
        }
    }
    #[test]
    fn renders_template_cases() {
        for case in fixtures()["templates"].as_array().unwrap() {
            let input = case["source"].as_str().unwrap();
            assert_eq!(
                template::render(input, Some(&case["context"])).unwrap(),
                case["expected"],
                "{input}"
            );
        }
    }
    #[test]
    fn detects_reference_projects() {
        for case in fixtures()["projects"].as_array().unwrap() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("project");
            fs::create_dir(&root).unwrap();
            for (name, content) in case["files"].as_object().unwrap() {
                let dest = root.join(name);
                fs::create_dir_all(dest.parent().unwrap()).unwrap();
                fs::write(dest, content.as_str().unwrap()).unwrap();
            }
            assert_eq!(detect(&root), case["expected"]);
        }
    }
    #[test]
    fn custom_catalog_matches_reference() {
        let f = fixtures();
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in f["custom_files"].as_object().unwrap() {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text.as_str().unwrap()).unwrap();
        }
        let catalog = Catalog::new(dir.path().to_str());
        for case in f["custom"].as_array().unwrap() {
            let doc = catalog
                .assemble(case["name"].as_str().unwrap(), Some(&case["context"]))
                .unwrap();
            assert_eq!(doc.output, case["output"]);
            assert_eq!(doc.content, case["expected"]);
        }
    }
}
