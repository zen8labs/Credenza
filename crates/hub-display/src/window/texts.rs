//! The `Texts` global of `texts.slint`: what the `.slint` files say.

use hub_core::Language;
use slint_interpreter::ComponentInstance;

use crate::window::render::shared;

/// Has `window` say everything in `language`.
pub fn show(window: &ComponentInstance, language: Language) {
    for (name, text) in all(language) {
        if let Err(error) = window.set_global_property("Texts", name, shared(text)) {
            tracing::warn!(?error, property = name, "failed to set a text");
        }
    }
}

fn all(language: Language) -> [(&'static str, &'static str); 4] {
    let texts = &language.texts().ui;
    [
        ("nothing-to-show", texts.nothing_to_show),
        ("open", texts.open),
        ("play", texts.play),
        ("credit", texts.credit),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ui;

    #[test]
    fn the_window_has_every_text_and_no_other() {
        let ui = ui::source();
        let window = ui::compile_plain(&ui, [&ui::built_in(&ui); 5]).unwrap();
        let texts = window.global_properties("Texts").unwrap();
        let mut declared: Vec<_> = texts.map(|(name, _)| name).collect();
        let mut set = all(Language::English).map(|(name, _)| name);
        declared.sort();
        set.sort();
        assert_eq!(declared, set);
    }
}
