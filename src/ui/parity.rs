use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
pub(super) struct Reference {
    pub(super) styles: Vec<[String; 3]>,
    pub(super) screens: HashMap<String, Vec<Vec<(usize, String)>>>,
}
pub(super) fn ansi([fg, bg, attrs]: &[String; 3]) -> String {
    if fg.is_empty() && bg.is_empty() {
        return "\x1b[0m".into();
    }
    let color = |s: &str| {
        let c = u32::from_str_radix(s, 16).unwrap();
        format!("{};{};{}", c >> 16, (c >> 8) & 255, c & 255)
    };
    let a = match attrs.as_str() {
        "1" => "1;",
        "32" => "7;",
        _ => "",
    };
    format!("\x1b[0;{a}38;2;{};48;2;{}m", color(fg), color(bg))
}
#[test]
fn terminal_cells_match_reference() {
    if std::env::var_os("ASHLEY_ISOLATED_UI_GOLDENS").is_none() {
        let home = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::parity::terminal_cells_match_reference",
                "--nocapture",
            ])
            .env("HOME", home.path())
            .env("ASHLEY_HOME", home.path().join(".ashley"))
            .env("ASHLEY_ISOLATED_UI_GOLDENS", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let fixtures = [
        (
            100,
            30,
            "dark",
            "blue",
            true,
            include_str!("testdata/operations.json"),
        ),
        (
            100,
            30,
            "dark",
            "blue",
            false,
            include_str!("testdata/dark-blue.json"),
        ),
        (
            40,
            24,
            "light",
            "purple",
            false,
            include_str!("testdata/compact-light-purple.json"),
        ),
        (
            80,
            24,
            "dark",
            "ocean",
            true,
            include_str!("testdata/mono-dark-ocean.json"),
        ),
        (
            100,
            30,
            "dark",
            "blue",
            false,
            include_str!("testdata/interactive.json"),
        ),
    ];
    let mut failures = Vec::new();
    for (w, h, mode, preset, mono, data) in fixtures {
        let reference: Reference = serde_json::from_str(data).unwrap();
        let styles: Vec<_> = reference.styles.iter().map(ansi).collect();

        for scene in reference.screens.keys() {
            let scene = scene.as_str();
            let s = match scene {
                "stats-populated" => "stats",
                "community-edit" => "community",
                "toast-top" => "hub",
                "compose-draft" | "compose-name" | "compose-ja" => "compose",
                "palette" | "home-ja" => "hub",
                "create-files" | "create-workflow" | "create-preview-step" | "creator-ja" => {
                    "create"
                }
                "vibe-search" => "vibe",
                "library-ja" => "skills.sh",
                "settings-zh" => "settings",
                _ => scene,
            };
            let mut m = Model::new(Some(env!("CARGO_MANIFEST_DIR")), s);
            m.cwd = "/".into();
            m.mono = mono;
            m.w = w;
            m.h = h;
            m.first_run = false;
            m.agent = 0;
            m.mode = 0;
            m.language = 0;
            m.theme = serde_json::json!({"mode":mode,"preset":preset});
            m.prefs = serde_json::json!({});
            m.activity_filter = 0;
            m.settings_cursor = 0;
            if matches!(s, "vibe" | "about") {
                m.refresh()
            }
            if scene.ends_with("-ja") {
                m.language = 3
            }
            if scene.ends_with("-zh") {
                m.language = 1
            }
            match scene {
                "stats-populated" => {
                    m.stats = serde_json::json!({"total":13,"top_skills":[{"name":"debug","count":8},{"name":"feat","count":4},{"name":"raw","count":1}],"by_agent":[{"name":"codex","count":9},{"name":"claude","count":4}]})
                }
                "community-edit" => {
                    m.bundles = [true, false, false];
                    m.installed_bundles = [false, false, true];
                }
                "toast-top" => {
                    m.prefs["toast_position"] = "top-right".into();
                    m.notify("Skills synced", "", None);
                }
                "compose-draft" | "compose-name" => {
                    m.draft = "Repair login.\nKeep existing sessions.".into();
                    m.name = "Login repair".into();
                    m.skill = "debug".into();
                    if scene == "compose-name" {
                        m.input = m.name.clone();
                        m.focus = Focus::Name
                    }
                }
                "palette" => {
                    m.focus = Focus::Palette;
                    m.input = "version".into()
                }
                "vibe-search" => {
                    m.filter = "debug".into();
                    m.focus = Focus::Search;
                    m.refresh()
                }
                "create-files" | "create-workflow" | "create-preview-step" => {
                    for (s, n) in [("demo", 0), ("Demo skill", 1), ("", 2), ("Test it.", 3)] {
                        m.creator.paste(s);
                        if n < 3 {
                            m.creator
                                .key(KeyEvent::from(K::Tab), m.root.as_deref())
                                .unwrap();
                        }
                    }
                    let count = match scene {
                        "create-files" => 1,
                        "create-workflow" => 2,
                        _ => 3,
                    };
                    for _ in 0..count {
                        m.creator
                            .key(KeyEvent::new(K::Char('n'), M::CONTROL), m.root.as_deref())
                            .unwrap();
                    }
                }
                _ => {}
            }
            let f = m.view();
            let actual = f.cells();
            let mut count = 0;
            let mut diff = vec![];
            for (y, row) in reference.screens[scene].iter().enumerate() {
                let mut x = 0;
                for (style, txt) in row {
                    let expanded;
                    let expected_text = if txt == "<pad>" {
                        // Keep a right-aligned version in the same column when its length changes.
                        let used: usize = row
                            .iter()
                            .filter(|(_, text)| text != "<pad>")
                            .map(|(_, text)| {
                                unicode_width::UnicodeWidthStr::width(
                                    text.replace("<ver>", crate::VERSION.trim()).as_str(),
                                )
                            })
                            .sum();
                        expanded = " ".repeat(w.saturating_sub(used));
                        &expanded
                    } else if txt.contains("<ver>") {
                        expanded = txt.replace("<ver>", crate::VERSION.trim());
                        &expanded
                    } else {
                        txt
                    };
                    for c in expected_text.chars() {
                        let (g, a) = actual[y][x];
                        let expected = styles[*style].as_str();
                        if c != g || expected != a {
                            count += 1;
                            if diff.len() < 4 {
                                diff.push(format!(
                                    "({x},{y}) {g:?}/{a:?} expected {c:?}/{expected:?}"
                                ))
                            }
                        }
                        x += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                    }
                }
            }
            if count > 0 {
                failures.push(format!(
                    "{w}x{h}/{scene}: {count} different cells. {}",
                    diff.join(", ")
                ))
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"))
}
