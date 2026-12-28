//! Recursive dependency & file group resolver (port of queueGraph.ts + fileGroups.ts + nexusLinks.ts).
use crate::native::state::{QueueDraft, QueueEntryState, QueueExternalState};
use crate::commands::api::{self, GameView};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_QUEUE_FILES: usize = 16;

pub(crate) fn nexus_file_category(file: &Value) -> u64 {
    if let Some(id) = file["category_id"].as_u64() {
        return id;
    }
    match file["category_name"].as_str().unwrap_or("").to_ascii_uppercase().as_str() {
        "MAIN" => 1,
        "UPDATE" => 2,
        "OPTIONAL" => 3,
        "OLD_VERSION" => 4,
        "MISCELLANEOUS" => 5,
        "REMOVED" => 6,
        "ARCHIVED" => 7,
        _ => 0,
    }
}

pub(crate) fn is_obsolete_file(file: &Value) -> bool {
    matches!(nexus_file_category(file), 4 | 6 | 7)
}

/// Exclusive main files (category 1 or fallback non-optional) vs independent additional files.
pub(crate) fn partition_queue_files(
    files: &[Value],
    selected: Option<u64>,
) -> (Vec<Value>, Vec<Value>) {
    let available: Vec<Value> = files
        .iter()
        .filter(|f| {
            let fname = f["file_name"].as_str().unwrap_or("");
            let fid = f["file_id"].as_u64();
            api::supported_archive_file(fname) && (!is_obsolete_file(f) || fid == selected)
        })
        .cloned()
        .collect();
    let has_main = available.iter().any(|f| nexus_file_category(f) == 1);
    let main: Vec<Value> = available
        .iter()
        .filter(|f| {
            let cat = nexus_file_category(f);
            if has_main {
                cat == 1 || cat == 4
            } else {
                cat != 3
            }
        })
        .cloned()
        .collect();
    let main_ids: BTreeSet<u64> = main.iter().filter_map(|f| f["file_id"].as_u64()).collect();
    let additional: Vec<Value> = available
        .into_iter()
        .filter(|f| {
            let fid = f["file_id"].as_u64().unwrap_or(0);
            !main_ids.contains(&fid) && !is_obsolete_file(f)
        })
        .collect();
    (main, additional)
}

pub(crate) fn parse_nexus_mod_link(url: &str) -> Option<(String, u64)> {
    let trimmed = url.trim();
    let rest = trimmed.strip_prefix("https://")?;
    let without_host = rest
        .strip_prefix("www.nexusmods.com/")
        .or_else(|| rest.strip_prefix("nexusmods.com/"))?;
    let parts: Vec<&str> = without_host.split(['/', '?', '#']).filter(|s| !s.is_empty()).collect();
    if parts.len() >= 3 && parts[1] == "mods" {
        let id = parts[2].parse::<u64>().ok().filter(|n| *n > 0)?;
        return Some((parts[0].to_ascii_lowercase(), id));
    }
    None
}

fn is_optional_note(notes: &str) -> bool {
    let lower = notes.to_ascii_lowercase();
    lower.contains("optional") || lower.contains("opcional")
}

fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub(crate) fn build_queue(
    rt: &tokio::runtime::Runtime,
    game: &GameView,
    domain: &str,
    mod_id: u64,
    initial_details: Value,
    file_id: Option<u64>,
    selected_files: BTreeMap<u64, u64>,
    optional_files: BTreeMap<u64, BTreeSet<u64>>,
    checked_overrides: BTreeMap<u64, bool>,
    return_to_detail: bool,
) -> QueueDraft {
    let mut entries: Vec<QueueEntryState> = Vec::new();
    let mut external: Vec<QueueExternalState> = Vec::new();
    let mut seen: BTreeMap<u64, usize> = BTreeMap::new();
    let mut warnings: BTreeSet<String> = BTreeSet::new();

    struct Frame {
        id: u64,
        name: String,
        notes: String,
        known: Option<Value>,
        selected: Option<u64>,
    }

    let mut queue = std::collections::VecDeque::new();
    let mod_name = initial_details["info"]["name"]
        .as_str()
        .unwrap_or("Mod")
        .to_string();
    queue.push_back(Frame {
        id: mod_id,
        name: mod_name,
        notes: String::new(),
        known: Some(initial_details),
        selected: file_id,
    });

    while let Some(frame) = queue.pop_front() {
        let sel = selected_files.get(&frame.id).copied().or(frame.selected);
        let required = frame.id == mod_id || !is_optional_note(&frame.notes);
        if let Some(&idx) = seen.get(&frame.id) {
            let e = &mut entries[idx];
            if required {
                e.required = true;
                e.checked = !e.installed;
            }
            continue;
        }
        if seen.len() >= MAX_QUEUE_FILES {
            warnings.insert(format!("Máximo de {MAX_QUEUE_FILES} mods por fila atingido."));
            continue;
        }

        let game_dom = if game.adapter.is_empty() {
            &game.nexus_domain
        } else {
            &game.adapter
        };
        let installed = frame.id != mod_id
            && (game.mods.iter().any(|m| {
                m.domain.as_deref() == Some(domain) && m.mod_id == Some(frame.id)
            }) || game.detected_mods.iter().any(|d| d.mod_id == Some(frame.id) && game_dom == domain));

        let idx = entries.len();
        seen.insert(frame.id, idx);
        entries.push(QueueEntryState {
            mod_id: frame.id,
            name: frame.name.clone(),
            details: None,
            selected_file: sel,
            installed,
            required,
            checked: !installed && (required || checked_overrides.get(&frame.id).copied().unwrap_or(false)),
            error: None,
        });

        if installed && frame.id != mod_id {
            continue;
        }

        let fetched = if let Some(known) = frame.known {
            if sel.is_none() || known["requirements_file_id"].as_u64() == sel {
                Ok(known)
            } else {
                rt.block_on(api::catalog_mod_details(domain, frame.id, sel))
            }
        } else {
            rt.block_on(api::catalog_mod_details(domain, frame.id, sel))
        };

        match fetched {
            Ok(value) => {
                let files_arr = value["files"].as_array().cloned().unwrap_or_default();
                let real_name = value["info"]["name"]
                    .as_str()
                    .unwrap_or(&entries[idx].name)
                    .to_string();
                entries[idx].name = real_name.clone();

                let (main_files, additional_files) = partition_queue_files(&files_arr, sel);
                let mut chosen_file = entries[idx].selected_file;
                if chosen_file.is_some_and(|cf| !main_files.iter().any(|f| f["file_id"].as_u64() == Some(cf))) {
                    chosen_file = None;
                }
                if chosen_file.is_none() {
                    let req_fid = value["requirements_file_id"].as_u64();
                    if req_fid.is_some_and(|rf| main_files.iter().any(|f| f["file_id"].as_u64() == Some(rf))) {
                        chosen_file = req_fid;
                    } else {
                        chosen_file = main_files.iter()
                            .find(|file| file["is_primary"].as_bool() == Some(true))
                            .or_else(|| main_files.first())
                            .and_then(|file| file["file_id"].as_u64());
                    }
                }
                entries[idx].selected_file = chosen_file;

                let main_details = if chosen_file.is_some()
                    && value["requirements_file_id"].as_u64().is_some()
                    && value["requirements_file_id"].as_u64() != chosen_file
                {
                    rt.block_on(api::catalog_mod_details(domain, frame.id, chosen_file))
                        .unwrap_or_else(|_| value.clone())
                } else {
                    value.clone()
                };

                let mut req_blocks = vec![main_details["requirements"].clone()];
                let extra_ids: BTreeSet<u64> = additional_files
                    .iter()
                    .filter_map(|f| f["file_id"].as_u64())
                    .collect();
                if let Some(chosen_extras) = optional_files.get(&frame.id) {
                    for &extra_fid in chosen_extras {
                        if !extra_ids.contains(&extra_fid) {
                            continue;
                        }
                        if value["requirements_file_id"].as_u64() == Some(extra_fid) {
                            req_blocks.push(value["requirements"].clone());
                        } else if let Ok(ed) = rt.block_on(api::catalog_mod_details(domain, frame.id, Some(extra_fid))) {
                            req_blocks.push(ed["requirements"].clone());
                        }
                    }
                }

                for reqs in &req_blocks {
                    if !reqs["complete"].as_bool().unwrap_or(false)
                        || reqs["error"].as_str().is_some_and(|e| !e.is_empty())
                    {
                        warnings.insert(format!(
                            "{}: não foi possível verificar todos os requisitos automaticamente.",
                            real_name
                        ));
                    }
                    for item in reqs["items"].as_array().into_iter().flatten() {
                        let kind = item["kind"].as_str().unwrap_or("external");
                        let rname = item["name"].as_str().unwrap_or("").to_string();
                        let rnotes = item["notes"].as_str().unwrap_or("").to_string();
                        let rurl = item["url"].as_str().map(str::to_string);
                        if kind == "nexus" {
                            if let Some((tdom, tid)) = rurl.as_deref().and_then(parse_nexus_mod_link) {
                                if tdom == domain {
                                    queue.push_back(Frame {
                                        id: tid,
                                        name: rname,
                                        notes: rnotes,
                                        known: None,
                                        selected: None,
                                    });
                                    continue;
                                }
                            }
                        }
                        if !external.iter().any(|ex| ex.url == rurl && ex.name == rname) {
                            let norm = normalize_name(&rname);
                            let detected = game.detected_mods.iter().any(|dm| {
                                let dnorm = normalize_name(&dm.name);
                                dnorm == norm
                                    || (dnorm == "ue4ss" && matches!(norm.as_str(), "ue4ss" | "reue4ss"))
                            });
                            external.push(QueueExternalState {
                                kind: kind.to_string(),
                                name: rname,
                                url: rurl,
                                installed: detected,
                            });
                        }
                    }
                }
                entries[idx].details = Some(value);
            }
            Err(err) => {
                entries[idx].error = Some(err);
            }
        }
    }

    QueueDraft {
        mod_id,
        initial_file_id: file_id,
        entries,
        external,
        warnings: warnings.into_iter().collect(),
        selected_files,
        optional_files,
        checked_overrides,
        return_to_detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mod_links_and_partitions_files() {
        assert_eq!(
            parse_nexus_mod_link("https://www.nexusmods.com/valheim/mods/234?tab=files"),
            Some(("valheim".into(), 234))
        );
        assert_eq!(parse_nexus_mod_link("http://nexusmods.com/valheim/mods/1"), None);

        let files = vec![
            serde_json::json!({ "file_id": 1, "file_name": "main.zip", "category_id": 1 }),
            serde_json::json!({ "file_id": 2, "file_name": "opt.zip", "category_id": 3 }),
            serde_json::json!({ "file_id": 3, "file_name": "old.zip", "category_id": 4 }),
            serde_json::json!({ "file_id": 4, "file_name": "patch.zip", "category_id": 2 }),
        ];
        let (main, add) = partition_queue_files(&files, None);
        assert_eq!(main.len(), 1); // MAIN only when obsolete is unselected
        assert_eq!(add.len(), 2); // OPTIONAL (3) + UPDATE (2)
        let (main_sel, add_sel) = partition_queue_files(&files, Some(3));
        assert_eq!(main_sel.len(), 2); // MAIN (1) + selected OLD_VERSION (4)
        assert_eq!(add_sel.len(), 2);

        // Only what the installer opens is offered.
        for name in ["a.ZIP", "b.package", "c.ts4script", "d.fbpack", "0123456789abcdef.patch_0"] {
            assert!(api::supported_archive_file(name), "{name}");
        }
        for name in ["a.tar.gz", "b.asi", "readme.txt"] {
            assert!(!api::supported_archive_file(name), "{name}");
        }
    }
}
