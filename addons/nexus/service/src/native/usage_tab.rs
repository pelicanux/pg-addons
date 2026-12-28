//! `Como usar` category: the whole path in four steps.
use super::{
    controls::{self, section},
    UiText,
};
use peligames_addon_kit::native_ui::{Category, Control};

pub(super) fn category(t: &UiText) -> Category {
    let steps = [
        (
            t.pick("1. Conecte sua conta", "1. Connect your account"),
            t.pick(
                "Só é preciso para o catálogo e as coleções do Nexus.",
                "Only needed for the Nexus catalog and collections.",
            ),
        ),
        (
            t.pick("2. Adicione um mod", "2. Add a mod"),
            t.pick(
                "Em Mods: pelo catálogo, por um arquivo seu ou por uma coleção.",
                "In Mods: from the catalog, a file of yours or a collection.",
            ),
        ),
        (
            t.pick("3. Clique em Abrir com mods", "3. Click Play with mods"),
            t.pick(
                "O botão Jogar comum pode abrir o jogo sem eles.",
                "The regular Play button may start the game without them.",
            ),
        ),
        (
            t.pick("4. Mudou de ideia?", "4. Changed your mind?"),
            t.pick(
                "Desligue o mod na lista ou use Gerenciar › Restaurar o jogo ao original.",
                "Turn the mod off in the list, or use Manage › Restore the original game.",
            ),
        ),
    ];
    let steps = steps.map(|(label, text)| Control::Text { label: label.into(), text: text.into() });
    controls::category("usage", t.pick("Como usar", "How to use"), "info-title", "", vec![section("", steps.into())])
}
