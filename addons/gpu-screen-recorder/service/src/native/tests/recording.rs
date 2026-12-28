use super::*;
use peligames_gpu_screen_recorder::failure::{Failure, FailureKind};

#[test]
fn simple_choices_save_at_once_and_reveal_only_what_matters() {
    let fixture = Fixture::new();
    let saved = || {
        saved_settings(&fixture.game().key)
            .unwrap()
            .unwrap()
            .selection
    };
    let capture = || json(find(&fixture.view(), "capture"));
    let start = capture();
    assert!(start.contains("capture.record.primary") && start.contains("capture.replay.start"));
    assert!(!start.contains("capture.noise") && !start.contains("Personalizada"));
    fixture.toggle("capture.microphone");
    assert!(capture().contains("capture.noise"));
    fixture.toggle("capture.noise");
    assert!(saved().microphone && saved().microphone_noise_reduction);
    fixture.toggle("capture.noise");
    fixture.toggle("capture.microphone");
    assert!(!saved().microphone && !saved().microphone_noise_reduction);
    fixture.act("capture.sound", Some("computer")).unwrap();
    assert_eq!(saved().output_source, "default_output");
    fixture.act("capture.sound", Some("none")).unwrap();
    assert!(!saved().desktop_audio);
    fixture
        .game()
        .change(&fixture.service, &Text::new("en"), capture::ID, |options| {
            options.selection.fps = 144
        })
        .unwrap();
    assert!(capture().contains("Personalizada"));
}

#[test]
fn each_capture_state_shows_one_explanation_and_only_its_own_buttons() {
    let fixture = Fixture::new();
    let key = fixture.game().key;
    let status = |phase: &str, recording, replay| CaptureStatus {
        phase: phase.into(),
        game_key: Some(key.clone()),
        game_name: Some("Hades".into()),
        recording,
        replay,
        ..Default::default()
    };
    let shows = |status: CaptureStatus, present: &[&str]| {
        let capture = fixture.capture(status);
        for id in [
            "capture.record.primary",
            "capture.cancel",
            "capture.stop.primary",
            "capture.replay.save.primary",
            "capture.replay.stop",
            "capture.long.start",
            "capture.long.stop",
            "capture.other.stop",
            "capture.quality",
        ] {
            assert_eq!(
                capture.contains(&format!("\"{id}\"")),
                present.contains(&id),
                "{id}: {capture}"
            );
        }
        capture
    };
    shows(
        status("idle", false, false),
        &["capture.record.primary", "capture.quality"],
    );
    shows(status("starting", false, true), &["capture.cancel"]);
    let recording = shows(status("active", true, false), &["capture.stop.primary"]);
    assert!(recording.contains("Os ajustes voltam quando você parar."));
    let replay = ["capture.replay.save.primary", "capture.replay.stop"];
    shows(
        status("active", false, true),
        &[&replay[..], &["capture.long.start"]].concat(),
    );
    shows(
        status("active", true, true),
        &[&replay[..], &["capture.long.stop"]].concat(),
    );
    let video = fixture.profile.root.join("Replay.mkv");
    std::fs::write(&video, b"").unwrap();
    let saved = CaptureStatus {
        last_file: Some(video.to_string_lossy().into_owned()),
        ..status("active", false, true)
    };
    let saved = shows(saved, &[&replay[..], &["capture.long.start"]].concat());
    assert!(saved.contains("Último vídeo") && saved.contains("Replay.mkv"));
    let other = CaptureStatus {
        game_key: Some("other".into()),
        game_name: Some("Celeste".into()),
        ..status("active", true, false)
    };
    let other = shows(other, &["capture.other.stop"]);
    assert!(other.contains("Gravando outro jogo: Celeste"));
}

#[test]
fn failures_offer_the_way_out_and_leave_when_a_choice_changes() {
    let mut fixture = Fixture::new();
    let options = fixture.game().options();
    let start = fixture.service.native.start.clone();
    for language in ["pt-BR", "en"] {
        fixture.context.language = language.into();
        for (kind, fix) in [
            (FailureKind::GameAudio, "capture.fix.sound.primary"),
            (FailureKind::Portal, ""),
            (FailureKind::Codec, "capture.fix.codec.primary"),
            (FailureKind::Encoder, ""),
            (FailureKind::NoiseReduction, "capture.fix.noise.primary"),
            (FailureKind::Timeout, ""),
            (FailureKind::Busy, ""),
            (FailureKind::Other, ""),
        ] {
            start.fixture(&options, Some(Failure::new(kind, "frase do núcleo")));
            let view = json(find(&fixture.view(), "capture"));
            assert!(
                view.contains("\"capture.retry\"") && view.contains(fix),
                "{kind:?}"
            );
            // The sentence of the core is only a technical detail.
            assert_eq!(view.contains("frase do núcleo"), kind == FailureKind::Other);
            fixture.act("capture.quality", Some("light")).unwrap();
            assert!(!json(&fixture.view()).contains("capture.retry"));
        }
        start.fixture(&options, Some(Failure::new(FailureKind::Canceled, "")));
        assert!(json(&fixture.view()).contains("capture.record.primary"));
    }
}

#[test]
fn a_start_in_progress_blocks_changes_until_it_ends() {
    let mut fixture = Fixture::new();
    let options = fixture.game().options();
    fixture.service.native.start.fixture(&options, None);
    let view = fixture.view();
    assert_eq!(view.refresh_ms, Some(BUSY_REFRESH_MS));
    assert!(json(&view).contains("Preparando a gravação"));
    for id in [
        "capture.quality",
        "capture.record.primary",
        "runtime.remove",
        "runtime.repair",
    ] {
        assert!(fixture.act(id, Some("light")).is_err(), "{id}");
    }
    fixture.context.app_id = Some("Steam:native::504230".into());
    let other = json(&fixture.view());
    assert!(other.contains("Gravando outro jogo: Hades") && !other.contains("capture.other.stop"));
}

#[test]
fn a_capture_started_inside_the_game_replaces_what_the_panel_remembers() {
    let fixture = Fixture::new();
    let options = fixture.game().options();
    let start = &fixture.service.native.start;
    let capture = || json(find(&fixture.view(), "capture"));
    start.fixture(
        &options,
        Some(Failure::new(FailureKind::GameAudio, "no sound")),
    );
    assert!(capture().contains("Não achei o som do jogo") && !start.replay());
    // The bridge of the in-game panel reports through the same notification.
    let notify = fixture.service.notify();
    let status = |phase: &str, replay| CaptureStatus {
        phase: phase.into(),
        game_key: Some(options.game_key.clone()),
        replay,
        ..Default::default()
    };
    notify(status("starting", true));
    notify(status("active", true));
    // The recorder clears the kind when it stops, and "Try again" still needs it.
    notify(status("idle", false));
    assert!(start.replay());
    assert!(capture().contains("Pronto para gravar"));
}

#[test]
fn notices_use_the_catalogs_and_keep_the_technical_sentence_behind_an_icon() {
    let fixture = Fixture::new();
    fixture.view();
    // The recording ended by itself just before the click.
    assert_eq!(
        fixture.job_error("capture.stop.primary"),
        "A gravação já tinha terminado."
    );
    // A refusal in "More settings" is explained in that page, which hides the tabs.
    fixture.act("more.open", None).unwrap();
    let refused = fixture
        .act("more.frame-rate", Some("fast"))
        .unwrap_err()
        .message;
    assert_eq!(refused, "Não consegui salvar esse ajuste.");
    let page = json(&fixture.view().subpage.unwrap());
    assert!(page.contains("\"more.technical-detail\"") && page.contains("FPS"));
    assert!(!json(&fixture.view().categories).contains("technical-detail"));
    fixture.act("more.frame-rate", Some("144")).unwrap();
    assert!(!json(&fixture.view()).contains("Detalhe técnico"));
}

#[test]
fn the_technical_detail_belongs_to_one_game_and_does_not_outlive_the_visit() {
    let mut fixture = Fixture::new();
    let explained = |fixture: &Fixture| json(&fixture.view()).contains("Detalhe técnico");
    let refuse = |fixture: &Fixture| {
        fixture.view();
        let game = fixture.game();
        let refusal = &fixture.service.native.refusal;
        refusal.note(Some(game.key), capture::ID, "disk is full");
        assert!(explained(fixture) && explained(fixture));
    };
    refuse(&fixture);
    fixture.service.native.leave();
    assert!(!explained(&fixture));
    refuse(&fixture);
    let first = fixture.context.clone();
    fixture.context.game_id = Some("/games/Celeste".into());
    fixture.context.app_id = Some("Steam:native::504230".into());
    assert!(!explained(&fixture));
    fixture.context = first;
    assert!(!explained(&fixture));
}

#[test]
fn losing_the_race_to_the_in_game_shortcut_is_not_a_failure() {
    let fixture = Fixture::new();
    let options = fixture.game().options();
    let start = &fixture.service.native.start;
    let notify = fixture.service.notify();
    let status = |phase: &str| {
        notify(CaptureStatus {
            phase: phase.into(),
            game_key: Some(options.game_key.clone()),
            ..Default::default()
        })
    };
    let busy = || Some(Failure::new(FailureKind::Busy, "another capture"));
    let capture = || json(find(&fixture.view(), "capture"));
    // The shortcut wins while the start of the panel waits for its turn.
    start.fixture(&options, None);
    status("active");
    start.finish(busy());
    status("idle");
    assert!(capture().contains("Pronto para gravar"));
    // The shortcut had already announced its capture when the panel began to wait.
    status("active");
    start.fixture(&options, busy());
    status("idle");
    assert!(capture().contains("Pronto para gravar"));
    // Without another capture, the recorder really is busy.
    start.fixture(&options, busy());
    assert!(capture().contains("ainda está terminando"));
}

#[test]
fn a_running_download_locks_the_recorder_in_every_panel_and_language() {
    let mut fixture = Fixture::new();
    let (finish, finished) = std::sync::mpsc::channel::<()>();
    let job = fixture.service.blocking_job(move || {
        let _ = finished.recv();
        Ok(Value::Null)
    });
    let manage = |fixture: &Fixture| {
        let view = serde_json::to_value(fixture.view()).unwrap();
        let enabled = |id: &str| search(&view, &|found| found == id).unwrap()["enabled"] == true;
        (enabled("runtime.repair"), enabled("runtime.remove"))
    };
    assert_eq!(manage(&fixture), (false, false));
    let refused = |fixture: &Fixture, id: &str| fixture.act(id, None).unwrap_err().message;
    for id in ["runtime.repair", "runtime.remove", "capture.stop.primary"] {
        let message = refused(&fixture, id);
        assert_eq!(message, "Espere terminar o que o gravador já está fazendo.");
    }
    fixture.context.language = "en".into();
    assert!(refused(&fixture, "runtime.remove").starts_with("Wait for the recorder"));
    drop(finish);
    let job = json!({"id": job.unwrap()["job"]});
    while fixture
        .profile
        .call(&fixture.service, "job.inspect", job.clone())
        .unwrap()["done"]
        != true
    {
        std::thread::yield_now();
    }
    assert_eq!(manage(&fixture), (true, true));
}
