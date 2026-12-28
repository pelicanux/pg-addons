use super::*;
use peligames_gpu_screen_recorder::capture::{library::Details, output_folder};
use std::path::PathBuf;

fn folder(fixture: &Fixture) -> PathBuf {
    let game = fixture.game();
    let folder = output_folder(&game.key, &game.name).unwrap();
    assert!(folder.starts_with(&fixture.profile.root));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn library(fixture: &Fixture) -> String {
    json(find(&fixture.view(), "library"))
}

/// Id of the only card, as the launcher would send it back.
fn first_card(fixture: &Fixture) -> String {
    let library = library(fixture);
    let start = library.find("library.clip.").expect("a video card");
    library[start..].split('"').next().unwrap().into()
}

#[test]
fn a_video_is_opened_and_renamed_from_its_card() {
    let fixture = Fixture::new();
    assert!(library(&fixture).contains("Nenhum vídeo deste jogo ainda."));
    let folder = folder(&fixture);
    let recorded = folder.join("session-0b0d1a52-9f5e-4d57-8a51-2f7a3f1f6a10.mkv");
    std::fs::write(&recorded, b"not a real video").unwrap();
    std::fs::write(folder.join("notes.txt"), b"ignored").unwrap();
    let shown = library(&fixture);
    assert!(shown.contains("1 vídeo") && shown.contains("Gravação 2"));
    assert!(!shown.contains("session-") && !shown.contains("notes"));

    let card = first_card(&fixture);
    fixture.act(&card, None).unwrap();
    assert!(library(&fixture).contains("library.open.primary"));
    let opened = fixture.act("library.open.primary", None).unwrap();
    assert_eq!(opened["open_file"], recorded.to_str().unwrap());

    std::fs::write(folder.join("Taken.mkv"), b"other").unwrap();
    let rename = card.replace("clip", "rename");
    let refusal = |name: &str| fixture.act(&rename, Some(name)).unwrap_err().message;
    assert!(refusal("Taken").contains("Já existe"));
    assert!(refusal("a/b").contains("1 a 120"));
    assert!(refusal("GG.").contains("sem ponto no final"));
    fixture.act(&rename, Some("Chefe final")).unwrap();
    assert!(!recorded.exists() && folder.join("Chefe final.mkv").is_file());
    let shown = library(&fixture);
    assert!(shown.contains("Chefe final") && shown.contains("library.open.primary"));

    std::fs::remove_file(folder.join("Chefe final.mkv")).unwrap();
    assert!(refusal("Outro nome").contains("não está mais na pasta"));
    assert!(fixture.act("library.open.primary", None).is_err());
    assert!(!library(&fixture).contains("library.open.primary"));
    assert!(fixture.act(&card, None).is_err());
}

#[test]
fn a_growing_recording_is_not_read_again_on_each_view() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READS: AtomicUsize = AtomicUsize::new(0);
    let mut fixture = Fixture::new();
    fixture.service.native.clips = clips::Clips::reading_with(|_, _, _| {
        READS.fetch_add(1, Ordering::SeqCst);
        Ok(Details {
            pending: true,
            ..Default::default()
        })
    });
    let settled = |fixture: &Fixture| {
        fixture.view();
        while fixture.service.native.clips.reading() {
            std::thread::yield_now();
        }
        READS.load(Ordering::SeqCst)
    };
    let recording = folder(&fixture).join("session.mkv");
    let options = fixture.game().options();
    fixture.service.native.start.fixture(&options, None);
    for size in 1..=4 {
        std::fs::write(&recording, vec![0; size]).unwrap();
        assert_eq!(settled(&fixture), 1);
    }
    // It is read for real once the capture ends.
    fixture.service.native.start.finish(None);
    assert_eq!(settled(&fixture), 2);
}

#[test]
fn many_videos_are_split_into_pages_and_survive_deletions() {
    let fixture = Fixture::new();
    let folder = folder(&fixture);
    let cards = || library(&fixture).matches("library.clip.").count();
    for number in 0..12 {
        std::fs::write(folder.join(format!("clip {number}.mp4")), b"").unwrap();
    }
    assert_eq!(cards(), 12);
    assert!(!library(&fixture).contains("library.next"));
    std::fs::write(folder.join("extra.webm"), b"").unwrap();
    assert!(library(&fixture).contains("13 vídeos"));
    fixture.act("library.next", None).unwrap();
    assert_eq!(cards(), 1);
    std::fs::remove_file(folder.join("extra.webm")).unwrap();
    assert_eq!(cards(), 12);
    // Back on the only page left, so a new second page does not open by itself.
    std::fs::write(folder.join("extra.webm"), b"").unwrap();
    assert_eq!(cards(), 12);
}

#[test]
fn videos_stay_visible_but_untouched_during_a_capture() {
    let fixture = Fixture::new();
    std::fs::write(folder(&fixture).join("clip.mkv"), b"").unwrap();
    let card = first_card(&fixture);
    fixture.act(&card, None).unwrap();
    let options = fixture.game().options();
    fixture.service.native.start.fixture(&options, None);
    assert!(library(&fixture).contains("Gravando agora."));
    let rename = card.replace("clip", "rename");
    assert!(fixture.act(&rename, Some("other")).is_err());
}
