//! NR Control settings kept in the game's dlssnr-amd.ini, so they can change
//! without a reinstall. Names, values and defaults are upstream's.
use crate::neural_config::{flag, get, layers, put, sections, Sections};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Switch,
    /// The values as written in the INI.
    Choice(&'static [&'static str]),
    Number(u8, u8),
}

#[derive(Clone, Copy)]
enum Place {
    Section(&'static str),
    /// The layer that runs; RenoDX layers prefix the key with NR.
    Layer,
}

struct Definition {
    id: &'static str,
    place: Place,
    key: &'static str,
    kind: Kind,
    default: &'static str,
}

const fn define(
    id: &'static str,
    place: Place,
    key: &'static str,
    kind: Kind,
    default: &'static str,
) -> Definition {
    Definition {
        id,
        place,
        key,
        kind,
        default,
    }
}

const DEFINITIONS: [Definition; 10] = [
    define(
        "anti-latency",
        Place::Section("AntiLatency"),
        "Enabled",
        Kind::Switch,
        "0",
    ),
    define("frame-reuse", Place::Layer, "FrameReuse", Kind::Switch, "0"),
    define(
        "frame-reuse-mode",
        Place::Layer,
        "FrameReuseMode",
        Kind::Choice(&["0", "1", "2", "3"]),
        "0",
    ),
    define(
        "frame-reuse-frames",
        Place::Layer,
        "FrameReuseFrames",
        Kind::Number(1, 7),
        "1",
    ),
    define(
        "frame-reuse-pacing",
        Place::Layer,
        "FrameReusePacing",
        Kind::Switch,
        "1",
    ),
    define(
        "residency",
        Place::Section("Network"),
        "Residency",
        Kind::Choice(&["auto", "resident", "offload", "minimal"]),
        "auto",
    ),
    define(
        "memory-guard",
        Place::Section("Network"),
        "Memory Guard",
        Kind::Switch,
        "0",
    ),
    define(
        "history-precision",
        Place::Section("Network"),
        "History Precision",
        Kind::Choice(&["16", "32"]),
        "16",
    ),
    define(
        "osd",
        Place::Section("Network"),
        "OSD",
        Kind::Choice(&["switch", "always", "cost", "off"]),
        "switch",
    ),
    define(
        "hud-fix",
        Place::Section("HudFix"),
        "Mode",
        Kind::Choice(&["off", "auto", "game", "captured"]),
        "off",
    ),
];

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Setting {
    pub id: &'static str,
    /// 0 or 1 for switches.
    pub value: String,
    pub kind: Kind,
}

impl Definition {
    /// Section and key in this configuration, or `None` when it cannot say
    /// which layer runs.
    fn location(&self, sections: &Sections) -> Option<(String, String)> {
        match self.place {
            Place::Section(section) => Some((section.into(), self.key.into())),
            Place::Layer => {
                let layers = layers(sections);
                let several = flag(get(sections, "NRControl", "Layers"), false);
                if several && layers.len() > 1 {
                    return None;
                }
                let layer = layers.into_iter().next()?;
                // Upstream runs a missing or unknown style as RenoDX.
                let renodx = get(sections, &layer, "Processing")
                    .is_none_or(|style| !style.eq_ignore_ascii_case("wilsjo2"));
                let prefix = if renodx { "NR" } else { "" };
                Some((layer, format!("{prefix}{}", self.key)))
            }
        }
    }

    /// The installed version has this setting: its INI has the key, or its menu
    /// texts, whose names start with it, describe it.
    fn available(&self, sections: &Sections, texts: &str, section: &str, key: &str) -> bool {
        let name = match self.place {
            Place::Section(_) => format!("msgid \"[{section}] {key}"),
            Place::Layer => format!("msgid \"{key}."),
        };
        get(sections, section, key).is_some() || texts.lines().any(|line| line.starts_with(&name))
    }

    fn value(&self, saved: Option<&str>) -> String {
        let saved = saved.unwrap_or(self.default).trim();
        match self.kind {
            Kind::Switch => u8::from(flag(Some(saved), self.default == "1")).to_string(),
            Kind::Choice(choices) => choices
                .iter()
                .find(|choice| choice.eq_ignore_ascii_case(saved))
                .unwrap_or(&self.default)
                .to_string(),
            Kind::Number(..) if self.accepts(saved) => saved.into(),
            Kind::Number(..) => self.default.into(),
        }
    }

    fn accepts(&self, value: &str) -> bool {
        match self.kind {
            Kind::Switch => matches!(value, "0" | "1"),
            Kind::Choice(choices) => choices.contains(&value),
            Kind::Number(min, max) => value
                .parse::<u8>()
                .is_ok_and(|value| (min..=max).contains(&value)),
        }
    }
}

/// The settings this installation has. `texts` is its English menu catalogue;
/// `plugin` tells the OptiScaler route from the ReShade ones.
pub fn read(ini: &str, texts: &str, plugin: bool) -> Vec<Setting> {
    let sections = sections(ini);
    let mut settings: Vec<_> = DEFINITIONS
        .iter()
        .filter_map(|definition| {
            let (section, key) = definition.location(&sections)?;
            definition
                .available(&sections, texts, &section, &key)
                .then(|| Setting {
                    id: definition.id,
                    value: definition.value(get(&sections, &section, &key)),
                    kind: definition.kind,
                })
        })
        .collect();
    // 0.1.0 had frame reuse on OptiScaler only; 0.1.1 brought its modes and ReShade.
    let modes = settings
        .iter()
        .any(|setting| setting.id == "frame-reuse-mode");
    if !plugin && !modes {
        settings.retain(|setting| setting.id != "frame-reuse");
    }
    settings
}

/// Change one setting; everything else in the file stays as it is.
pub fn write(ini: &str, texts: &str, id: &str, value: &str) -> Result<String, String> {
    let sections = sections(ini);
    let definition = DEFINITIONS
        .iter()
        .find(|definition| definition.id == id && definition.accepts(value))
        .ok_or("Invalid NR setting")?;
    let (section, key) = definition
        .location(&sections)
        .filter(|(section, key)| definition.available(&sections, texts, section, key))
        .ok_or("This installation does not have this NR setting")?;
    Ok(put(ini, &section, &key, Some(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "; keep\r\n[Network]\r\nResidency = Offload\r\nOSD = switch\r\n[HudFix]\r\nMode = off\r\n[Layer1]\r\nProcessing=renodx\r\nNRFrameReuseFrames=30\r\n";
    const TEXTS: &str = "msgid \"[AntiLatency] Enabled. Starts\"\nmsgid \"NRFrameReuse. NR\"\nmsgid \"FrameReuse. NR\"\nmsgid \"NRFrameReuseMode. Two\"\n";

    fn value(ini: &str, texts: &str, id: &str) -> Option<String> {
        read(ini, texts, true)
            .into_iter()
            .find(|setting| setting.id == id)
            .map(|setting| setting.value)
    }

    #[test]
    fn only_settings_of_the_installed_version_appear() {
        let ids: Vec<_> = read(INI, TEXTS, true)
            .iter()
            .map(|setting| setting.id)
            .collect();
        assert_eq!(
            ids,
            [
                "anti-latency",
                "frame-reuse",
                "frame-reuse-mode",
                "frame-reuse-frames",
                "residency",
                "osd",
                "hud-fix"
            ]
        );
        let old: Vec<_> = read(
            "[Network]\nModel=X\n[Layer1]\nProcessing=renodx\n",
            "",
            true,
        );
        assert!(old.is_empty());
        assert!(write(INI, "", "anti-latency", "1").is_err());
        assert!(write(INI, TEXTS, "memory-guard", "1").is_err());
    }

    #[test]
    fn frame_reuse_on_reshade_needs_the_version_that_brought_it() {
        let v010 = "msgid \"NRFrameReuse. NR\"\n";
        let ini = "[Layer1]\nProcessing=renodx\n";
        let shown = |texts, plugin| !read(ini, texts, plugin).is_empty();
        assert!(shown(v010, true));
        assert!(!shown(v010, false));
        assert!(shown(TEXTS, false));
    }

    #[test]
    fn values_follow_upstream_defaults_and_limits() {
        assert_eq!(value(INI, TEXTS, "residency").as_deref(), Some("offload"));
        assert_eq!(value(INI, TEXTS, "anti-latency").as_deref(), Some("0"));
        assert_eq!(
            value(INI, TEXTS, "frame-reuse-frames").as_deref(),
            Some("1")
        );
        for (id, invalid) in [
            ("residency", "Offload"),
            ("anti-latency", "true"),
            ("frame-reuse-frames", "8"),
            ("frame-reuse-frames", "0"),
            ("frame-reuse-mode", "4"),
            ("unknown", "1"),
            ("osd", "off\n[Network]"),
        ] {
            assert!(write(INI, TEXTS, id, invalid).is_err(), "{id} {invalid}");
        }
    }

    #[test]
    fn a_change_keeps_the_rest_of_the_file_and_uses_the_running_layers_key() {
        let changed = write(INI, TEXTS, "anti-latency", "1").unwrap();
        let changed = write(&changed, TEXTS, "frame-reuse", "1").unwrap();
        let parsed = sections(&changed);
        assert_eq!(get(&parsed, "AntiLatency", "Enabled"), Some("1"));
        assert_eq!(get(&parsed, "Layer1", "NRFrameReuse"), Some("1"));
        assert_eq!(get(&parsed, "Network", "Residency"), Some("Offload"));
        assert!(changed.starts_with("; keep\r\n"));

        let classic = INI.replace("renodx", "wilsjo2");
        let changed = write(&classic, TEXTS, "frame-reuse", "1").unwrap();
        let parsed = sections(&changed);
        assert_eq!(get(&parsed, "Layer1", "FrameReuse"), Some("1"));
        assert_eq!(get(&parsed, "Layer1", "NRFrameReuse"), None);
    }

    #[test]
    fn a_stack_of_layers_is_left_to_nr_control() {
        let second = format!("{INI}[Layer2]\r\nProcessing=wilsjo2\r\n");
        assert!(value(&second, TEXTS, "frame-reuse").is_some());
        let stack = format!("{second}[NRControl]\r\nLayers = 1\r\n");
        assert_eq!(value(&stack, TEXTS, "frame-reuse"), None);
        assert!(write(&stack, TEXTS, "frame-reuse", "1").is_err());
        assert!(value(&stack, TEXTS, "anti-latency").is_some());
    }
}
