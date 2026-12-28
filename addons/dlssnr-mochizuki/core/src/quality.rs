//! Level of the optimized networks' faster layers. The key moved between
//! backend generations and 0.1.2 dropped it, so the INI itself is the capability.
use crate::neural_config::{get, put, sections};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OptimizedNetwork {
    /// CC_SILVER_AARDWOLD_OPTIMIZED, made from the 310.8.0 model.
    #[default]
    Original,
    /// CC_SMALL_FP8_OPTIMIZED, made from the 310.9.16 model.
    Small,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Quality {
    pub level: u8,
    /// Distinct levels, from the closest picture to the fastest.
    pub levels: &'static [u8],
    /// Saved in the game's INI, so it can change without a reinstall.
    pub installed: bool,
}

impl OptimizedNetwork {
    /// 0.0.8.3 and 0.0.9 used [Network]; 0.1.0 and 0.1.1 one section per network.
    fn keys(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Original => &[
                ("CC_SILVER_AARDWOLD_OPTIMIZED", "Layers"),
                ("Network", "OptimizedLayers"),
            ],
            Self::Small => &[("CC_SMALL_FP8_OPTIMIZED", "Layers")],
        }
    }

    fn levels(self) -> &'static [u8] {
        match self {
            Self::Original => &[0, 1, 2, 3],
            // Upstream treats 1 (Balanced) as Quality on this network.
            Self::Small => &[0, 2, 3],
        }
    }
}

fn find(text: &str, network: OptimizedNetwork) -> Option<(&'static str, &'static str, u8)> {
    let sections = sections(text);
    network.keys().iter().find_map(|&(section, key)| {
        let level = get(&sections, section, key)?.parse().ok()?;
        (level <= 3).then_some((section, key, level))
    })
}

/// The level saved in the game, else the default of the backend's INI template.
pub fn inspect(installed: &str, template: &str, network: OptimizedNetwork) -> Option<Quality> {
    read(installed, network)
        .map(|quality| Quality {
            installed: true,
            ..quality
        })
        .or_else(|| read(template, network))
}

/// `None` when this configuration has no level for the network.
pub fn read(text: &str, network: OptimizedNetwork) -> Option<Quality> {
    let (_, _, level) = find(text, network)?;
    let levels = network.levels();
    Some(Quality {
        level: if levels.contains(&level) { level } else { 0 },
        levels,
        installed: false,
    })
}

pub fn write(text: &str, network: OptimizedNetwork, level: u8) -> Result<String, String> {
    if level > 3 {
        return Err("Invalid optimized-network quality level".into());
    }
    let (section, key, _) =
        find(text, network).ok_or("This installation has no optimized-network quality levels")?;
    Ok(put(text, section, key, Some(&level.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use OptimizedNetwork::{Original, Small};

    const V009: &str = "; keep\r\n[Network]\r\nModel=CC_SILVER_AARDWOLD_OPTIMIZED\r\nOptimizedLayers = 3 ; default\r\n[Layer4]\r\nOptimizedLayers=2\r\n[NRControl]\r\nLayers = 0\r\n";
    const V010: &str = "[Network]\nModel = CC_SMALL_FP8_OPTIMIZED\n\n[CC_SILVER_AARDWOLD_OPTIMIZED]\nLayers = 3\n\n[CC_SMALL_FP8_OPTIMIZED]\nLayers = 0\n\n[NRControl]\nLayers = 0\n";
    const V012: &str = "[Network]\nModel = CC_SMALL_FP8_OPTIMIZED\n\n[NRControl]\nLayers = 0\n";

    #[test]
    fn each_generation_exposes_only_the_levels_it_has() {
        fn level(text: &str, network: OptimizedNetwork) -> Option<u8> {
            read(text, network).map(|quality| quality.level)
        }
        assert_eq!(level(V009, Original), Some(3));
        assert_eq!(level(V009, Small), None);
        assert_eq!(level(V010, Original), Some(3));
        assert_eq!(level(V010, Small), Some(0));
        assert_eq!(level(V012, Original), None);
        assert_eq!(level(V012, Small), None);
        for invalid in ["999", "-1", "auto"] {
            let text = format!("[Network]\nOptimizedLayers={invalid}\n");
            assert_eq!(level(&text, Original), None);
        }
        let balanced = V010.replace("Layers = 0\n\n[NR", "Layers = 1\n\n[NR");
        assert_eq!(level(&balanced, Small), Some(0));
    }

    #[test]
    fn the_saved_level_wins_over_the_template() {
        let saved = inspect(V009, V010, Original).unwrap();
        assert!(saved.installed && saved.level == 3);
        let default = inspect(V009, V010, Small).unwrap();
        assert!(!default.installed && default.level == 0);
        assert_eq!(inspect(V012, V012, Small), None);
    }

    #[test]
    fn a_level_edits_only_its_own_key() {
        for choice in 0..=3 {
            let old = write(V009, Original, choice).unwrap();
            let values = sections(&old);
            assert_eq!(read(&old, Original).unwrap().level, choice);
            assert_eq!(get(&values, "Layer4", "OptimizedLayers"), Some("2"));
            assert_eq!(get(&values, "NRControl", "Layers"), Some("0"));
            assert!(old.contains("; keep\r\n"));
            let new = write(V010, Original, choice).unwrap();
            assert_eq!(read(&new, Original).unwrap().level, choice);
            assert_eq!(read(&new, Small), read(V010, Small));
        }
        let small = write(V010, Small, 2).unwrap();
        assert_eq!(read(&small, Small).unwrap().level, 2);
        assert_eq!(read(&small, Original).unwrap().level, 3);
        assert_eq!(get(&sections(&small), "NRControl", "Layers"), Some("0"));
        assert!(write(V009, Original, 4).is_err());
        assert!(write(V009, Small, 0).is_err());
        assert!(write(V012, Small, 0).is_err());
    }
}
