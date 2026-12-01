use minijinja::{Environment, context, value::ValueKind};
use serde_json::Value;

pub fn render(text: &str, project: Option<&Value>) -> Result<String, String> {
    let Some(project) = project.filter(|v| !v.is_null()) else {
        return Ok(text.into());
    };
    if !text.contains("{{") && !text.contains("{%") {
        return Ok(text.into());
    }
    let mut env = Environment::new();
    env.set_keep_trailing_newline(true);
    env.set_unknown_method_callback(minijinja_contrib::pycompat::unknown_method_callback);
    env.set_formatter(|out, state, value| match value.kind() {
        ValueKind::Bool => out
            .write_str(if value.is_true() { "True" } else { "False" })
            .map_err(Into::into),
        ValueKind::None => out.write_str("None").map_err(Into::into),
        _ => minijinja::escape_formatter(out, state, value),
    });
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let Ok(template) = env.template_from_str(&normalized) else {
        return Ok(text.into());
    };
    template
        .render(context!(project=>project))
        .map_err(|e| e.to_string())
}

pub fn prompt(document: &str, question: &str, project: Option<&Value>) -> Result<String, String> {
    let body = document
        .strip_prefix("---\n")
        .and_then(|s| {
            s.split_once("\n---")
                .map(|(_, tail)| tail.trim_start_matches('\n'))
        })
        .unwrap_or(document);
    let mut body = render(body, project)?.trim().to_string();
    if !question.is_empty() {
        body.push_str(&format!("\n\n<command-args>\n{question}\n</command-args>"));
    }
    Ok(body)
}
