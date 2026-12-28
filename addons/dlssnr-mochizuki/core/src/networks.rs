//! Networks each backend generation offers and how its installer names them.

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NeuralModel {
    Auto,
    Small,
    Experimental,
    SmallOptimized,
    Original,
}

/// Capability detection keeps RDNA3 and older packages on their original CLI.
pub fn unified(script: &str) -> bool {
    script.contains("--model)")
        && (original_optimized(script) || script.contains("CC_SILVER_AARDWOLD_INT4_MIXED"))
}
/// The faster 310.8.0 network, which replaced int4 mixed in 0.0.8.3.
pub fn original_optimized(script: &str) -> bool {
    script.contains("CC_SILVER_AARDWOLD_OPTIMIZED")
}
pub fn experimental(script: &str) -> bool {
    script.contains("CC_SMALL_FP8_EXPERIMENTAL")
}
/// The faster 310.9.16 network, which replaced the experimental one in 0.1.0.
pub fn small_optimized(script: &str) -> bool {
    script.contains("CC_SMALL_FP8_OPTIMIZED")
}
pub fn selectable(script: &str) -> bool {
    unified(script) || (script.contains("--new-model)") && script.contains("--old-model)"))
}

/// The install.sh arguments that choose the starting network. `int4` asks for
/// the faster 310.8.0 network, whatever this backend calls it.
pub fn arguments(
    script: &str,
    model: Option<NeuralModel>,
    int4: bool,
    has_small: bool,
    has_original: bool,
) -> Result<Vec<&'static str>, String> {
    // Every supported backend requires the original weights, even in auto mode.
    if !has_original {
        return Err("MODEL_BIN_NOT_FOUND".into());
    }
    let from_small = matches!(
        model,
        Some(NeuralModel::Small | NeuralModel::Experimental | NeuralModel::SmallOptimized)
    );
    if from_small && int4 {
        return Err("int4 misto só funciona com o modelo original (310.8.0).".into());
    }
    if model == Some(NeuralModel::Experimental) && !experimental(script) {
        return Err(
            "A rede experimental só existe nos backends Mochizuki de 0.0.8 a 0.0.9. Escolha outra rede."
                .into(),
        );
    }
    if model == Some(NeuralModel::SmallOptimized) && !small_optimized(script) {
        return Err(
            "A rede nova otimizada exige o backend Mochizuki 0.1.0 ou mais recente.".into(),
        );
    }
    let selectable = selectable(script);
    if from_small && (!selectable || !has_small) {
        return Err(
            "Modelo novo indisponível. Atualize o backend e extraia a DLL 310.9.16 no assistente."
                .into(),
        );
    }
    if !selectable {
        return Ok(vec![]);
    }
    let old = model == Some(NeuralModel::Original) || int4 || !has_small;
    if !unified(script) {
        return Ok(vec![if old { "--old-model" } else { "--new-model" }]);
    }
    let network = if int4 && original_optimized(script) {
        "CC_SILVER_AARDWOLD_OPTIMIZED"
    } else if int4 {
        "CC_SILVER_AARDWOLD_INT4_MIXED"
    } else if old {
        "CC_SILVER_AARDWOLD"
    } else {
        match model {
            Some(NeuralModel::Experimental) => "CC_SMALL_FP8_EXPERIMENTAL",
            Some(NeuralModel::SmallOptimized) => "CC_SMALL_FP8_OPTIMIZED",
            _ => "CC_SMALL_FP8",
        }
    };
    Ok(vec!["--model", network])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_respects_cache_and_int4_on_the_two_flag_backends() {
        let script = "--new-model) newmodel=1;;\n--old-model) newmodel=0;;";
        let select =
            |model, int4, small, original| arguments(script, Some(model), int4, small, original);
        for (model, int4, small, expected) in [
            (NeuralModel::Auto, false, true, "--new-model"),
            (NeuralModel::Auto, false, false, "--old-model"),
            (NeuralModel::Auto, true, true, "--old-model"),
            (NeuralModel::Original, false, true, "--old-model"),
        ] {
            assert_eq!(select(model, int4, small, true).unwrap(), [expected]);
        }
        assert!(select(NeuralModel::Small, true, true, true).is_err());
        assert!(select(NeuralModel::Small, false, false, true).is_err());
        assert!(select(NeuralModel::Original, false, true, false).is_err());
        let old = |model| arguments("old backend", model, false, true, true);
        assert!(old(Some(NeuralModel::Small)).is_err());
        assert!(old(None).unwrap().is_empty());
    }

    #[test]
    fn every_generation_receives_the_names_its_installer_accepts() {
        const INT4: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_EXPERIMENTAL|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_INT4_MIXED)";
        const V008_3: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_EXPERIMENTAL|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED) ;; CC_SILVER_AARDWOLD_INT4_MIXED)";
        const CURRENT: &str = "--model) CC_SMALL_FP8|CC_SMALL_FP8_OPTIMIZED|CC_SILVER_AARDWOLD|CC_SILVER_AARDWOLD_OPTIMIZED)";
        for (script, model, int4, expected) in [
            (INT4, NeuralModel::Small, false, Some("CC_SMALL_FP8")),
            (INT4, NeuralModel::Auto, false, Some("CC_SMALL_FP8")),
            (
                INT4,
                NeuralModel::Original,
                false,
                Some("CC_SILVER_AARDWOLD"),
            ),
            (
                INT4,
                NeuralModel::Original,
                true,
                Some("CC_SILVER_AARDWOLD_INT4_MIXED"),
            ),
            (
                INT4,
                NeuralModel::Auto,
                true,
                Some("CC_SILVER_AARDWOLD_INT4_MIXED"),
            ),
            (
                INT4,
                NeuralModel::Experimental,
                false,
                Some("CC_SMALL_FP8_EXPERIMENTAL"),
            ),
            (INT4, NeuralModel::SmallOptimized, false, None),
            (
                V008_3,
                NeuralModel::Original,
                true,
                Some("CC_SILVER_AARDWOLD_OPTIMIZED"),
            ),
            (
                V008_3,
                NeuralModel::Experimental,
                false,
                Some("CC_SMALL_FP8_EXPERIMENTAL"),
            ),
            (V008_3, NeuralModel::SmallOptimized, false, None),
            (CURRENT, NeuralModel::Small, false, Some("CC_SMALL_FP8")),
            (
                CURRENT,
                NeuralModel::SmallOptimized,
                false,
                Some("CC_SMALL_FP8_OPTIMIZED"),
            ),
            (
                CURRENT,
                NeuralModel::Original,
                false,
                Some("CC_SILVER_AARDWOLD"),
            ),
            (
                CURRENT,
                NeuralModel::Original,
                true,
                Some("CC_SILVER_AARDWOLD_OPTIMIZED"),
            ),
            (CURRENT, NeuralModel::Experimental, false, None),
            (CURRENT, NeuralModel::SmallOptimized, true, None),
        ] {
            assert!(unified(script));
            let result = arguments(script, Some(model), int4, true, true);
            assert_eq!(
                result.ok(),
                expected.map(|network| vec!["--model", network]),
                "{model:?} int4={int4}"
            );
        }
        // Without the 310.9.16 weights only the 310.8.0 networks can be chosen.
        assert!(arguments(
            CURRENT,
            Some(NeuralModel::SmallOptimized),
            false,
            false,
            true
        )
        .is_err());
        assert_eq!(
            arguments(CURRENT, None, false, false, true).unwrap(),
            ["--model", "CC_SILVER_AARDWOLD"]
        );
    }
}
