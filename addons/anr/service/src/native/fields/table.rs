//! Every option of the pages, with the values that the programs document.
use super::{
    Field, Kind,
    Label::{Name, Told},
};
use crate::game::{
    ANR, DISABLE_HUDLESS, FG_PROVIDER, FORWARD, FORWARD_ANR, FORWARD_NVIDIA, NUKEMS, OVERLAY_MENU,
    RECORDER, Setting, UPSCALER,
};

const BOOLEAN: Kind = Kind::Switch(["true", "false"]);

pub(in crate::native) static COMMON: [Field; 2] = [
    Field {
        id: "setting.max_generated",
        setting: Setting::Anr("max_generated"),
        label: "multiplier",
        hint: "multiplier_hint",
        default: "5",
        kind: Kind::Pills(&[
            ("1", Name("2×")),
            ("2", Name("3×")),
            ("3", Name("4×")),
            ("4", Name("5×")),
            ("5", Name("6×")),
        ]),
    },
    Field {
        id: "setting.scene_cut",
        setting: Setting::Anr("scene_cut"),
        label: "scene_cut",
        hint: "scene_cut_hint",
        default: "1",
        kind: Kind::Switch(["1", "0"]),
    },
];

pub(in crate::native) static ADVANCED: [Field; 4] = [
    Field {
        id: "setting.path",
        setting: Setting::Anr("path"),
        label: "path",
        hint: "path_hint",
        default: "auto",
        kind: Kind::List(&[
            ("auto", Told("auto")),
            ("coopmat", Told("path_coopmat")),
            ("packed", Name("Packed (packed)")),
            ("dp4a", Name("INT8 (dp4a)")),
            ("portable", Told("path_portable")),
            ("portable-linalg", Told("path_linalg")),
            ("portable-xmx", Name("Intel XMX (portable-xmx)")),
            ("portable-xmx8", Name("Intel XMX 8 (portable-xmx8)")),
        ]),
    },
    Field {
        id: "setting.nits_per_unit",
        setting: Setting::Anr("nits_per_unit"),
        label: "nits",
        hint: "nits_hint",
        default: "80",
        kind: Kind::List(&[
            ("80", Name("80 nits")),
            ("100", Name("100 nits")),
            ("150", Name("150 nits")),
            ("200", Name("200 nits")),
            ("300", Name("300 nits")),
            ("400", Name("400 nits")),
        ]),
    },
    Field {
        id: "setting.provider",
        setting: FG_PROVIDER,
        label: "provider",
        hint: "provider_hint",
        default: NUKEMS,
        kind: Kind::List(&[
            (ANR, Name("Apex Neural Rendering")),
            (RECORDER, Told("recorder_choice")),
            (NUKEMS, Name("Nukems (FSR 3)")),
        ]),
    },
    Field {
        id: "setting.disable_hudless",
        setting: DISABLE_HUDLESS,
        label: "hudless",
        hint: "hudless_hint",
        default: "false",
        kind: BOOLEAN,
    },
];

pub(in crate::native) static OPTISCALER: [Field; 5] = [
    Field {
        id: "setting.menu_key",
        setting: Setting::OptiScaler("Menu", "ShortcutKey"),
        label: "menu_key",
        hint: "menu_key_hint",
        default: "0x2D",
        kind: Kind::Shortcut,
    },
    Field {
        id: "setting.menu_scale",
        setting: Setting::OptiScaler("Menu", "Scale"),
        label: "menu_scale",
        hint: "",
        default: "auto",
        kind: Kind::List(&[
            ("auto", Told("auto")),
            ("1.0", Name("100%")),
            ("1.25", Name("125%")),
            ("1.5", Name("150%")),
            ("1.75", Name("175%")),
            ("2.0", Name("200%")),
        ]),
    },
    Field {
        id: "setting.menu",
        setting: OVERLAY_MENU,
        label: "menu",
        hint: "menu_hint",
        default: "true",
        kind: BOOLEAN,
    },
    Field {
        id: "setting.show_fps",
        setting: Setting::OptiScaler("Menu", "ShowFps"),
        label: "show_fps",
        hint: "",
        default: "false",
        kind: BOOLEAN,
    },
    Field {
        id: "setting.upscaler",
        setting: UPSCALER,
        label: "upscaler",
        hint: "upscaler_hint",
        default: "auto",
        kind: Kind::List(&[
            ("auto", Told("auto")),
            (ANR, Name("Apex Neural Rendering")),
            ("dlss", Name("DLSS")),
            ("ffx", Name("FSR")),
            ("xess", Name("XeSS")),
            (RECORDER, Told("recorder_choice")),
        ]),
    },
];

const KEYS: Kind = Kind::List(&[
    ("F6", Name("F6")),
    ("F7", Name("F7")),
    ("F8", Name("F8")),
    ("F9", Name("F9")),
    ("F10", Name("F10")),
    ("F11", Name("F11")),
    ("F12", Name("F12")),
]);

pub(in crate::native) static RECORDER_KEYS: [Field; 2] = [
    Field {
        id: "setting.record_key",
        setting: Setting::Recorder("record_key"),
        label: "record_key",
        hint: "",
        default: "F6",
        kind: KEYS,
    },
    Field {
        id: "setting.capture_key",
        setting: Setting::Recorder("capture_key"),
        label: "capture_key",
        hint: "",
        default: "F9",
        kind: KEYS,
    },
];

pub(in crate::native) static RECORDER_ADVANCED: [Field; 6] = [
    Field {
        id: "setting.capture_frames",
        setting: Setting::Recorder("capture_frames"),
        label: "capture_frames",
        hint: "",
        default: "8",
        kind: Kind::Pills(&[
            ("4", Name("4")),
            ("8", Name("8")),
            ("16", Name("16")),
            ("32", Name("32")),
        ]),
    },
    Field {
        id: "setting.record_mode",
        setting: Setting::Recorder("record_mode"),
        label: "record_mode",
        hint: "",
        default: "interleaved",
        kind: Kind::List(&[
            ("interleaved", Told("record_mode_all")),
            ("generated", Told("record_mode_generated")),
        ]),
    },
    Field {
        id: "setting.record_present",
        setting: Setting::Recorder("record_present"),
        label: "record_present",
        hint: "",
        default: "bypass",
        kind: Kind::List(&[
            ("bypass", Told("record_present_real")),
            ("keep", Told("record_present_all")),
        ]),
    },
    Field {
        id: "setting.forward",
        setting: FORWARD,
        label: "forward",
        hint: "",
        default: "",
        kind: Kind::List(&[
            (FORWARD_ANR, Name("Apex Neural Rendering")),
            (FORWARD_NVIDIA, Name("NVIDIA DLSS-G")),
            ("", Told("forward_none")),
        ]),
    },
    Field {
        id: "setting.record_max_seconds",
        setting: Setting::Recorder("record_max_seconds"),
        label: "record_max_seconds",
        hint: "",
        default: "300",
        kind: Kind::Pills(&[
            ("60", Name("1 min")),
            ("180", Name("3 min")),
            ("300", Name("5 min")),
            ("600", Name("10 min")),
        ]),
    },
    Field {
        id: "setting.record_free_gb",
        setting: Setting::Recorder("record_free_gb"),
        label: "record_free_gb",
        hint: "record_free_gb_hint",
        default: "50",
        kind: Kind::Pills(&[
            ("10", Name("10 GB")),
            ("25", Name("25 GB")),
            ("50", Name("50 GB")),
            ("100", Name("100 GB")),
        ]),
    },
];
