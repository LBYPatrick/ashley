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
    // Tab order starts with five agents, three appearance modes, then the accent colors.
    let groups = [
        (0, "agent", "claude"),
        (5, "mode", "auto"),
        (8, "preset", "blue"),
        (18, "language", "auto"),
        (24, "shortcut_bar", "standard"),
        (27, "session_filter", "all"),
        (30, "toast_position", "bottom-center"),
    ];
    for (cursor, key, default) in groups {
        seed();
        let mut model = load_settings();
        for _ in 0..40 {
            if model.settings_cursor == cursor {
                break;
            }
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
    check_invalid_file();
}
