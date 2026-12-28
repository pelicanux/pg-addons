use super::*;
use peligames_gpu_screen_recorder::capture::selection::Selection;

#[test]
fn more_settings_open_by_level_and_close_when_a_capture_starts() {
    let fixture = Fixture::new();
    assert!(fixture.view().subpage.is_none());
    fixture.act("more.open", None).unwrap();
    let page = json(&fixture.view().subpage.unwrap());
    assert!(page.contains("more.replay-seconds") && page.contains("more.detail"));
    assert!(page.contains("more.sound-source") && !page.contains("more.microphone-source"));
    assert!(!page.contains("more.codec"));
    fixture.act("more.level", Some("advanced")).unwrap();
    fixture.act("more.rate-control", Some("cbr")).unwrap();
    let page = json(&fixture.view().subpage.unwrap());
    assert!(page.contains("more.codec") && page.contains("more.bitrate"));
    assert!(page.contains("Test GPU") && page.contains("H.264") && !page.contains("VP9\""));
    fixture.act("more.level", Some("common")).unwrap();
    assert!(!json(&fixture.view().subpage.unwrap()).contains("more.detail"));
    let options = fixture.game().options();
    let start = &fixture.service.native.start;
    start.fixture(&options, None);
    assert!(fixture.view().subpage.is_none());
    start.finish(None);
    assert!(fixture.view().subpage.is_none());
    fixture.act("more.open", None).unwrap();
    fixture.act("more.close", None).unwrap();
    assert!(fixture.view().subpage.is_none());
    fixture.act("more.open", None).unwrap();
    assert!(fixture.view().subpage.is_some());
    fixture.service.native.leave();
    assert!(fixture.view().subpage.is_none());
}

#[test]
fn detailed_settings_save_only_complete_and_possible_values() {
    let fixture = Fixture::new();
    let saved = || fixture.game().options();
    fixture.view();
    fixture.act("more.open", None).unwrap();
    for (typed, seconds) in [("120", 120), ("9", 9), ("900", 900)] {
        fixture.act("more.replay-seconds", Some(typed)).unwrap();
        assert_eq!(saved().replay_seconds, seconds);
    }
    for typed in ["", "0", "901", "4.5", "1000"] {
        let refused = fixture.act("more.replay-seconds", Some(typed)).unwrap_err();
        assert_eq!(refused.message, "Use um número inteiro de 1 a 900.");
        assert_eq!(fixture.field("more.replay-seconds")["value"], 900);
    }
    fixture.act("more.level", Some("advanced")).unwrap();
    fixture.act("more.rate-control", Some("cbr")).unwrap();
    assert_eq!(fixture.field("more.bitrate")["step"], 1000);
    assert!(fixture.act("more.bitrate", Some("250000")).is_err());
    assert_eq!(
        saved().selection.bitrate_kbps,
        Selection::default().bitrate_kbps
    );
    fixture.act("more.bitrate", Some("50000")).unwrap();
    assert_eq!(saved().selection.bitrate_kbps, 50_000);
    fixture.act("more.codec", Some("hevc")).unwrap();
    fixture.act("more.format", Some("webm")).unwrap();
    assert_eq!(saved().selection.codec, "auto");
    assert!(fixture.act("more.codec", Some("h264")).is_err());
    assert!(fixture.act("more.frame-rate", Some("fast")).is_err());
    assert!(fixture.act("more.unknown", Some("1")).is_err());
    fixture
        .act("more.sound-source", Some("app:Browser"))
        .unwrap();
    fixture.view();
    fixture.act("more.open", None).unwrap();
    let view = json(&fixture.view());
    // The application is closed now, but it is still the choice.
    assert!(view.contains("Browser (não encontrado agora)") && view.contains("Personalizado"));
}

#[test]
fn shortcuts_and_folder_apply_to_every_game_and_explain_refusals() {
    let fixture = Fixture::new();
    let general = || json(find(&fixture.view(), "general"));
    let refusal = |id: &str, value: &str| fixture.act(id, Some(value)).unwrap_err().message;
    assert!(general().contains("Alt_L+F6"));
    fixture
        .act("general.key.record", Some("Control_L+F9"))
        .unwrap();
    assert!(general().contains("Control_L+F9"));
    assert!(refusal("general.key.replay", "Control_L+F9").contains("outra ação"));
    assert!(refusal("general.key.replay", "Escape").contains("não funciona"));
    assert!(refusal("general.key.replay", "Control_L+k").contains("busca"));
    assert!(refusal("general.key.replay", "F8").contains("overlay"));
    fixture.act("general.key.record.clear", None).unwrap();
    assert!(!general().contains("general.key.record.clear"));
    assert!(general().contains("general.key.replay.clear"));

    let folder = fixture.profile.root.join("other videos");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_string_lossy().into_owned();
    fixture.act("general.folder.pick", Some(&folder)).unwrap();
    assert!(general().contains("other videos") && general().contains("general.folder.default"));
    assert!(refusal("general.folder.pick", "relative/folder").contains("Escolha outra"));
    let options = fixture.game().options();
    fixture.service.native.start.fixture(&options, None);
    assert!(refusal("general.folder.pick", &folder).contains("Pare a gravação"));
    assert!(general().contains("Pare a gravação para trocar a pasta."));
}

/// Names that the launcher sends for a recorded shortcut.
#[test]
fn shortcuts_recorded_by_the_launcher_are_understood() {
    let names = (1..=24)
        .map(|n| format!("F{n}"))
        .chain(('a'..='z').chain('0'..='9').map(String::from))
        .chain(
            [
                "Insert",
                "Delete",
                "Home",
                "End",
                "Page_Up",
                "Page_Down",
                "Left",
                "Right",
                "Up",
                "Down",
                "space",
                "Tab",
                "BackSpace",
                "Return",
                "minus",
                "equal",
                "comma",
                "period",
                "slash",
                "semicolon",
                "apostrophe",
                "bracketleft",
                "bracketright",
                "backslash",
                "grave",
                "Pause",
                "Caps_Lock",
                "Scroll_Lock",
                "Print",
                "KP_Enter",
                "KP_Add",
                "KP_Subtract",
                "KP_Multiply",
                "KP_Divide",
                "KP_Decimal",
                "KP_0",
                "KP_9",
            ]
            .map(String::from),
        );
    for name in names {
        for modifiers in ["", "Alt_L+", "Control_L+Shift_L+"] {
            let shortcut = format!("{modifiers}{name}");
            assert!(
                peligames_gpu_screen_recorder::capture::key::parse(&shortcut).is_ok(),
                "{shortcut}"
            );
        }
    }
}
