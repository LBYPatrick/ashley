use super::*;
use serde_json::json;
use std::{fs, process::Command};

fn press(model: &mut Model, key: K) {
    model.key(KeyEvent::from(key)).unwrap();
}

fn load_settings() -> Model {
    Model::new(Some(env!("CARGO_MANIFEST_DIR")), "settings")
}

fn click_label(model: &mut Model, label: &str) {
    let frame = model.view();
    for (y, row) in frame.cells().iter().enumerate() {
        let line: String = row.iter().map(|(ch, _)| *ch).collect();
        if let Some(byte) = line.find(label) {
            let x = line[..byte].chars().count();
            model
                .mouse(MouseEventKind::Down(MouseButton::Left), x, y)
                .unwrap();
            return;
        }
    }
    let lines: Vec<String> = frame
        .cells()
        .iter()
        .map(|row| row.iter().map(|(ch, _)| *ch).collect())
        .collect();
    panic!("Missing visible control {label}:\n{}", lines.join("\n"));
}

fn initial_prefs() -> Value {
    json!({"agent":"codex", "language":"ja", "shortcut_bar":"off",
           "session_filter":"finished", "toast_position":"top-left", "plugin":{"enabled":true}})
}

fn initial_theme() -> Value {
    json!({"mode":"light", "preset":"purple", "plugin_color":"orange"})
}

fn seed() {
    save(&home().join("prefs.json"), &initial_prefs()).unwrap();
    save(&home().join("theme.json"), &initial_theme()).unwrap();
}

fn check_item_resets() {
    let groups = [
        (0, "agent", "claude"),
        (1, "mode", "auto"),
        (2, "preset", "blue"),
        (3, "language", "auto"),
        (4, "shortcut_bar", "standard"),
        (5, "session_filter", "all"),
        (6, "toast_position", "bottom-center"),
    ];
    for (cursor, key, default) in groups {
        seed();
        let mut model = load_settings();
        for _ in 0..cursor {
            press(&mut model, K::Tab);
        }
        assert_eq!(model.settings_cursor, cursor);
        press(&mut model, K::Char('r'));
        let reopened = load_settings();
        let mut actual = json!({"prefs":reopened.prefs, "theme":reopened.theme});
        let mut expected = json!({"prefs":initial_prefs(), "theme":initial_theme()});
        let location = if matches!(key, "mode" | "preset") {
            "theme"
        } else {
            "prefs"
        };
        assert_eq!(
            actual[location][key].as_str().unwrap_or(default),
            default,
            "{key}"
        );
        actual[location].as_object_mut().unwrap().remove(key);
        expected[location].as_object_mut().unwrap().remove(key);
        assert_eq!(
            actual, expected,
            "Reset Item changed another setting for {key}"
        );
        assert_eq!(model.agent, reopened.agent);
        assert_eq!(model.language, reopened.language);
        assert_eq!(model.activity_filter, reopened.activity_filter);
    }
}

fn check_reset_all() {
    seed();
    let mut model = load_settings();
    for cancel in [K::Enter, K::Esc] {
        press(&mut model, K::Char('R'));
        assert!(model.focus == Focus::Confirm);
        press(&mut model, cancel);
        assert!(model.focus == Focus::Normal);
        assert_eq!(data(&home().join("prefs.json")), initial_prefs());
        assert_eq!(data(&home().join("theme.json")), initial_theme());
    }
    press(&mut model, K::Char('R'));
    press(&mut model, K::Tab);
    press(&mut model, K::Enter);
    assert_eq!(model.screen, "settings");
    let reopened = load_settings();
    for m in [&model, &reopened] {
        assert_eq!(m.agent, 0);
        assert_eq!(m.language, 0);
        assert_eq!(m.activity_filter, 0);
        for (key, default) in [
            ("agent", "claude"),
            ("language", "auto"),
            ("shortcut_bar", "standard"),
            ("session_filter", "all"),
            ("toast_position", "bottom-center"),
        ] {
            assert_eq!(m.prefs[key].as_str().unwrap_or(default), default);
        }
        assert_eq!(m.theme["mode"].as_str().unwrap_or("auto"), "auto");
        assert_eq!(m.theme["preset"].as_str().unwrap_or("blue"), "blue");
        assert_eq!(m.theme["plugin_color"], "orange");
        assert_eq!(m.prefs["plugin"], json!({"enabled":true}));
    }
}

fn check_narrow_mouse_controls() {
    seed();
    let mut prefs = initial_prefs();
    prefs["language"] = json!("en");
    save(&home().join("prefs.json"), &prefs).unwrap();
    let mut model = load_settings();
    model.w = 40;
    model.h = 24;
    click_label(&mut model, "Reset Item");
    assert_eq!(model.agent, 0);
    // Reopen Settings with focus on the default coding agent.
    model.open("settings");
    press(&mut model, K::BackTab);
    click_label(&mut model, "Reset All");
    assert!(model.focus == Focus::Confirm);
    click_label(&mut model, "Cancel");
    assert_eq!(data(&home().join("theme.json")), initial_theme());
    click_label(&mut model, "Reset All");
    click_label(&mut model, "Confirm");
    assert!(model.focus == Focus::Normal);
    assert_eq!(load_settings().theme["preset"], "blue");
}

fn check_first_run() {
    fs::remove_file(home().join("theme.json")).unwrap();
    let mut model = Model::new(Some(env!("CARGO_MANIFEST_DIR")), "compose");
    assert!(model.first_run);
    model.open("settings");
    press(&mut model, K::Char('R'));
    press(&mut model, K::Tab);
    press(&mut model, K::Enter);
    assert_eq!(model.screen, "settings");
    press(&mut model, K::Esc);
    assert_eq!(model.screen, "compose");
    assert!(!model.first_run);
    assert!(!load_settings().first_run);
}

fn check_responsive_settings() {
    seed();
    let mut model = load_settings();
    model.language = 0;
    fn text(model: &Model) -> String {
        model
            .view()
            .cells()
            .iter()
            .map(|row| row.iter().map(|(c, _)| *c).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
    model.w = 100;
    model.h = 26;
    let wide = text(&model);
    let agent_column = wide
        .lines()
        .find(|l| l.contains("Kilo Code"))
        .unwrap()
        .find("Kilo Code")
        .unwrap();
    assert!(agent_column > model.w / 3);
    assert!(
        wide.lines()
            .any(|l| l.contains("Appearance") && l.find("Appearance").unwrap() < agent_column)
    );
    click_label(&mut model, "Appearance");
    assert_eq!(model.settings_cursor, 1);
    press(&mut model, K::Home);
    press(&mut model, K::Down);
    let saved = model.theme.clone();
    // Resizing keeps the active field, unsaved focus, and the current preference.
    model.w = 38;
    model.h = 48;
    assert!(text(&model).contains("Coding agent"));
    assert!(text(&model).contains("Dark"));
    model.h = 20;
    assert!(!text(&model).contains("Coding agent"));
    assert!(text(&model).contains("Dark"));
    assert_eq!(model.settings_choice, Some(1));
    assert_eq!(model.theme, saved);
    press(&mut model, K::Enter);
    assert_eq!(model.theme["mode"], "dark");
    assert!(model.settings_choice.is_none());
    press(&mut model, K::Enter);
    press(&mut model, K::Esc);
    assert_eq!(model.screen, "settings");
    click_label(&mut model, "Language");
    click_label(&mut model, "English");
    assert_eq!(load_settings().prefs["language"], "en");
    model.w = 26;
    model.h = 12;
    press(&mut model, K::End);
    press(&mut model, K::Enter);
    press(&mut model, K::End);
    assert!(text(&model).contains("Bottom right"));
    press(&mut model, K::Enter);
    assert_eq!(load_settings().prefs["toast_position"], "bottom-right");
}

fn check_agent_logo_controls() {
    seed();
    let mut model = load_settings();
    model.language = 0;
    (model.w, model.h) = (110, 34);
    let frame = model.view();
    let cells = frame.cells();
    let braille = |ch: char| ('\u{2801}'..='\u{28ff}').contains(&ch);
    let mut logos = Vec::new();
    let choice_column = cells
        .iter()
        .find_map(|row| {
            let text: String = row.iter().map(|(ch, _)| *ch).collect();
            let (start, _) = text.rsplit_once("Coding agent")?;
            start
                .contains("Coding agent")
                .then(|| start.chars().count())
        })
        .unwrap();
    // The choice list is on the right. Each logo occupies two terminal rows.
    let logo_rows: Vec<_> = cells
        .iter()
        .enumerate()
        .filter_map(|(y, row)| {
            let x = row
                .iter()
                .enumerate()
                .skip(choice_column)
                .find_map(|(x, (ch, _))| braille(*ch).then_some(x))?;
            let pixels: String = row[choice_column..]
                .iter()
                .map(|(ch, _)| *ch)
                .filter(|ch| ('\u{2800}'..='\u{28ff}').contains(ch))
                .collect();
            Some((x, y, pixels))
        })
        .collect();
    let (_, keys, _) = settings::OPTIONS[0];
    assert_eq!(logo_rows.len(), keys.len() * 2);
    for (i, pair) in logo_rows.as_chunks::<2>().0.iter().enumerate() {
        let (x, y, _) = pair[1];
        assert_eq!(pair[0].1 + 1, y);
        logos.push(format!("{}\n{}", pair[0].2, pair[1].2));
        model
            .mouse(MouseEventKind::Down(MouseButton::Left), x, y)
            .unwrap();
        assert_eq!(model.prefs["agent"], keys[i]);
        assert_eq!(load_settings().agent, i);
    }
    logos.sort();
    logos.dedup();
    assert_eq!(logos.len(), keys.len());
    model.w = 40;
    model.h = 18;
    press(&mut model, K::Enter);
    let frame = model.view();
    let cells = frame.cells();
    let choices: Vec<String> = cells
        .iter()
        .map(|r| r.iter().map(|(ch, _)| *ch).collect())
        .collect();
    assert!(
        choices
            .iter()
            .any(|line| line.contains("[KI] Kilo Code") && line.contains('✓'))
    );
    press(&mut model, K::Home);
    press(&mut model, K::Enter);
    assert_eq!(load_settings().agent, 0);
}

fn check_invalid_file() {
    seed();
    let mut model = load_settings();
    let before = fs::read(home().join("prefs.json")).unwrap();
    fs::write(home().join("theme.json"), b"invalid").unwrap();
    press(&mut model, K::Char('R'));
    press(&mut model, K::Tab);
    assert!(model.key(KeyEvent::from(K::Enter)).is_err());
    assert_eq!(fs::read(home().join("prefs.json")).unwrap(), before);
    assert_eq!(fs::read(home().join("theme.json")).unwrap(), b"invalid");
}

#[test]
fn settings_reset_actions() {
    if std::env::var_os("ASHLEY_ISOLATED_SETTINGS_RESET").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::settings_reset_tests::settings_reset_actions",
                "--nocapture",
            ])
            .env("HOME", dir.path())
            .env("USERPROFILE", dir.path())
            .env("LC_ALL", "C")
            .env("ASHLEY_ISOLATED_SETTINGS_RESET", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    check_item_resets();
    check_reset_all();
    check_narrow_mouse_controls();
    check_first_run();
    check_responsive_settings();
    check_agent_logo_controls();
    check_invalid_file();
}

#[test]
fn saved_toast_preview_stays_in_place_while_browsing() {
    let mut model = load_settings();
    model.language = 0;
    model.first_run = false;
    model.prefs = json!({});
    model.settings_cursor = 6;
    for (w, h) in [(100, 32), (42, 50)] {
        (model.w, model.h) = (w, h);
        for (i, arrow) in ["↖", "↑", "↗", "↙", "↓", "↘"].into_iter().enumerate() {
            let (_, keys, labels) = settings::OPTIONS[6];
            model.settings_choice = Some((i + 1) % keys.len());
            model.prefs["toast_position"] = json!(keys[i]);
            let frame = model.view();
            let rows: Vec<String> = frame
                .cells()
                .iter()
                .map(|r| r.iter().map(|(ch, _)| *ch).collect())
                .collect();
            let saved = format!("{arrow} {}", labels[i]);
            assert!(
                rows.iter()
                    .any(|r| r.contains("Toast position") && r.contains(&saved))
            );
            assert!(rows.iter().any(|r| r.contains(&saved) && r.contains('✓')));
        }
    }
}

#[test]
fn accent_preview_uses_the_active_palette_color() {
    let mut model = load_settings();
    (model.w, model.h) = (100, 32);
    model.language = 0;
    model.first_run = false;
    model.prefs = json!({});
    model.settings_cursor = 2;
    for mode in ["dark", "light"] {
        for preset in settings::OPTIONS[2].1 {
            model.theme = json!({"mode":mode, "preset":preset});
            model.mono = false;
            let frame = model.view();
            let rows = frame.cells();
            let row = rows
                .iter()
                .find(|r| {
                    r.iter()
                        .map(|(ch, _)| *ch)
                        .collect::<String>()
                        .contains("Accent color")
                        && r.iter().any(|(ch, _)| *ch == '█')
                })
                .unwrap();
            let (_, ink) = row.iter().find(|(ch, _)| *ch == '█').unwrap();
            let mut sample = frame::Frame::new(1, 1, &model.palettes, &model.theme, false);
            sample.put(0, 0, "█", frame::Style::Accent);
            let accent = sample.cells()[0][0].1;
            let foreground = |style: &str| {
                style
                    .split_once("38;2;")
                    .unwrap()
                    .1
                    .split_once(";48;2;")
                    .unwrap()
                    .0
                    .to_owned()
            };
            assert_eq!(foreground(ink), foreground(accent), "{mode}-{preset}");
        }
    }
}
