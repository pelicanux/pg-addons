use super::*;
use crate::native::state::QueueExternalState;

fn draft(files: Value) -> QueueDraft {
    QueueDraft {
        mod_id: 1,
        initial_file_id: None,
        entries: vec![QueueEntryState {
            mod_id: 1,
            name: "Alfa".into(),
            selected_file: files[0]["file_id"].as_u64(),
            details: Some(json!({ "files": files })),
            installed: false,
            required: true,
            checked: true,
            error: None,
        }],
        external: Vec::new(),
        warnings: Vec::new(),
        selected_files: Default::default(),
        optional_files: Default::default(),
        checked_overrides: Default::default(),
        return_to_detail: true,
    }
}

#[test]
fn the_choice_of_files_is_only_skipped_without_a_choice() {
    let file = |id: u64, category: u64| json!({ "file_id": id, "file_name": "a.zip", "category_id": category });
    let single = draft(json!([file(1, 1)]));
    assert!(nothing_to_choose(&single));

    assert!(!nothing_to_choose(&draft(json!([file(1, 1), file(2, 1)]))), "two main files");
    assert!(!nothing_to_choose(&draft(json!([file(1, 1), file(2, 3)]))), "an optional file");
    assert!(!nothing_to_choose(&draft(json!([]))), "nothing the manager can download");
    let mut other = single.clone();
    other.warnings.push("unverified".into());
    assert!(!nothing_to_choose(&other), "requirements that could not be checked");
    let mut other = single.clone();
    other.external.push(QueueExternalState { kind: "external".into(), name: "Tool".into(), url: None, installed: false });
    assert!(!nothing_to_choose(&other), "something from another site");
    let mut other = single.clone();
    other.entries.push(single.entries[0].clone());
    assert!(!nothing_to_choose(&other), "another mod");
}
