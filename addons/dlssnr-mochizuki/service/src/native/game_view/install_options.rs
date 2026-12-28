//! Choices the installer applies: starting network, its quality and the
//! OptiScaler loader name. What appears follows the prepared backend.
use super::{annotated_row, choice, option, pills, select, text, Control, Game, Text};
use peligames_dlssnr_mochizuki::{
    networks::NeuralModel,
    optiscaler_loader,
    quality::{OptimizedNetwork, Quality},
};

const NETWORKS: [&str; 5] = [
    "small",
    "experimental",
    "small-optimized",
    "original",
    "optimized",
];
const LEVELS: [&str; 4] = ["quality", "balanced", "performance", "ultra"];

impl Game {
    pub(super) fn int4(&self) -> bool {
        self.inspection.mixed_int4
            && if self.inspection.unified_networks {
                self.network() == "optimized"
            } else {
                self.network() == "original" && self.draft.mixed_int4.unwrap_or(false)
            }
    }

    pub(super) fn network_enabled(&self, network: &str) -> bool {
        let state = &self.inspection;
        match network {
            "small" => state.selectable && state.small,
            "experimental" => state.unified_networks && state.experimental && state.small,
            "small-optimized" => state.unified_networks && state.small_optimized && state.small,
            "original" => state.original,
            "optimized" => state.unified_networks && state.mixed_int4 && state.original,
            _ => false,
        }
    }

    pub(super) fn network(&self) -> &str {
        let saved = self
            .inspection
            .selected_network
            .as_deref()
            .unwrap_or_default();
        let model = self.draft.model.as_deref().unwrap_or_else(|| {
            if saved.contains("SMALL") {
                match saved {
                    // 0.1.0 replaced the experimental network with the optimized one.
                    "CC_SMALL_FP8_EXPERIMENTAL" if self.inspection.experimental => "experimental",
                    "CC_SMALL_FP8_EXPERIMENTAL" | "CC_SMALL_FP8_OPTIMIZED" => "small-optimized",
                    _ => "small",
                }
            } else if saved.contains("OPTIMIZED") || saved.contains("INT4_MIXED") {
                "optimized"
            } else if saved.is_empty() && self.inspection.small {
                "small"
            } else {
                "original"
            }
        });
        if self.network_enabled(model) {
            model
        } else if self.network_enabled("small") {
            "small"
        } else {
            "original"
        }
    }

    pub(super) fn model(&self) -> NeuralModel {
        match self.network() {
            "small" => NeuralModel::Small,
            "experimental" => NeuralModel::Experimental,
            "small-optimized" => NeuralModel::SmallOptimized,
            _ => NeuralModel::Original,
        }
    }

    /// The optimized network whose level can be chosen, if this backend or
    /// installation still has levels.
    pub(super) fn quality(&self) -> Option<(OptimizedNetwork, &Quality)> {
        match self.network() {
            "optimized" if self.inspection.optimized => self
                .inspection
                .quality
                .as_ref()
                .map(|quality| (OptimizedNetwork::Original, quality)),
            "small-optimized" => self
                .inspection
                .small_quality
                .as_ref()
                .map(|quality| (OptimizedNetwork::Small, quality)),
            _ => None,
        }
    }

    pub(super) fn level(&self) -> Option<u8> {
        self.quality()
            .map(|(_, quality)| self.draft.level.unwrap_or(quality.level))
    }

    pub(super) fn chooses_optiscaler_dll(&self) -> bool {
        self.route() == "optiscaler" && !self.inspection.optiscaler_dlls.is_empty()
    }

    pub(super) fn optiscaler_dll(&self) -> Option<&str> {
        self.chooses_optiscaler_dll().then(|| {
            self.draft
                .optiscaler_dll
                .as_deref()
                .or(self.inspection.optiscaler_dll)
                .unwrap_or(optiscaler_loader::DEFAULT)
        })
    }

    fn network_label(&self, network: &str) -> &'static str {
        match network {
            "small" => "new",
            "experimental" => "experimental",
            "small-optimized" => "new_optimized",
            "original" => "original",
            _ if !self.inspection.optimized => "int4",
            _ if self.inspection.small_optimized => "original_optimized",
            _ => "optimized",
        }
    }
}

pub(super) fn network_controls(t: &Text, game: &Game, enabled: bool) -> Vec<Control> {
    let mut controls = Vec::new();
    if game.inspection.unified_networks || game.inspection.selectable {
        let hint = if game.inspection.small {
            game.network()
        } else {
            "missing_small"
        };
        controls.push(pills(
            t,
            "game.network",
            "network",
            game.network(),
            t.get(&format!("network_{hint}")),
            NETWORKS
                .into_iter()
                .filter(|network| {
                    let state = &game.inspection;
                    match *network {
                        "experimental" => state.unified_networks && state.experimental,
                        "small-optimized" => state.unified_networks && state.small_optimized,
                        "optimized" => state.unified_networks,
                        _ => true,
                    }
                })
                .map(|network| {
                    option(
                        network,
                        t.get(game.network_label(network)),
                        t.get(&format!("network_{network}")),
                        game.network_enabled(network),
                    )
                }),
            enabled,
        ));
    } else if game.inspection.ready {
        controls.push(text(String::new(), t.get("network_legacy")));
    }
    if let (Some((_, quality)), Some(level)) = (game.quality(), game.level()) {
        controls.push(select(
            t,
            "game.level",
            "quality",
            &level.to_string(),
            quality
                .levels
                .iter()
                .map(|level| choice(&level.to_string(), t.get(LEVELS[usize::from(*level)]))),
            enabled,
        ));
    }
    controls
}

pub(super) fn loader_control(t: &Text, game: &Game, enabled: bool) -> Option<Control> {
    let value = game.optiscaler_dll()?;
    Some(annotated_row(
        t.get("optiscaler_dll"),
        t.get("optiscaler_dll_hint"),
        Control::Select {
            id: "game.optiscaler-dll".into(),
            label: String::new(),
            value: value.into(),
            choices: game
                .inspection
                .optiscaler_dlls
                .iter()
                .map(|name| {
                    choice(
                        name,
                        if *name == optiscaler_loader::DEFAULT {
                            format!("{name} ({})", t.get("default"))
                        } else {
                            (*name).into()
                        },
                    )
                })
                .collect(),
            enabled,
        },
    ))
}
