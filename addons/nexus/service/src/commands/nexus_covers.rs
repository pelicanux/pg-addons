//! Which games of the library have mods turned on, for the button on their covers.
use super::{
    nexus_deployment::ProcessSnapshot,
    nexus_local::{committed, NexusGame},
    nexus_profile,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// How many folders up from the program the mods may be.
const DEEPEST: usize = 6;

/// A game of the library of PeliGames.
pub(crate) struct LibraryGame {
    pub id: String,
    pub directory: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Modded {
    pub id: String,
    pub running: bool,
}

/// Reads the last saved list, without waiting for an installation that may be running.
pub(crate) fn modded(library: &[LibraryGame]) -> Result<Vec<Modded>, String> {
    let games = committed()?;
    Ok(among(&games, library, &ProcessSnapshot::take()))
}

fn among(games: &[NexusGame], library: &[LibraryGame], processes: &ProcessSnapshot) -> Vec<Modded> {
    let on = |game: &&NexusGame| game.mods.iter().any(|item| item.installed && item.enabled);
    let mut waiting: Vec<(PathBuf, &NexusGame)> = games
        .iter()
        .filter(on)
        .filter_map(|game| Some((canonical(game.game["directory"].as_str()?), game)))
        .collect();
    let mut found = Vec::new();
    for entry in library {
        if waiting.is_empty() {
            break;
        }
        let Some(folder) = entry.directory.as_deref().map(canonical) else { continue };
        let at = |folder: &Path| waiting.iter().position(|(root, _)| root == folder);
        // The library may have the folder of the program, inside the one with the mods.
        if let Some(index) = folder.ancestors().take(DEEPEST).find_map(at) {
            let game = waiting[index].1;
            found.push(Modded { id: entry.id.clone(), running: nexus_profile::running_in(processes, game) });
        }
    }
    found
}

fn canonical(folder: impl AsRef<Path>) -> PathBuf {
    fs::canonicalize(&folder).unwrap_or_else(|_| folder.as_ref().to_path_buf())
}
