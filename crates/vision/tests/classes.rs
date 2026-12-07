//! クラス名の入力。

use cardsim_core::Class;
use cardsim_vision::art::parse_class;

#[test]
fn canonical_class_names_are_case_insensitive() {
    for (name, class) in [
        ("neutral", Class::Neutral),
        ("forest", Class::Forest),
        ("sword", Class::Sword),
        ("rune", Class::Rune),
        ("dragon", Class::Dragon),
        ("abyss", Class::Abyss),
        ("haven", Class::Haven),
        ("portal", Class::Portal),
        ("ABYSS", Class::Abyss),
    ] {
        assert_eq!(parse_class(name), Ok(class), "{name}");
    }
}

#[test]
fn legacy_class_names_are_rejected() {
    for name in [
        "elf",
        "royal",
        "witch",
        "nightmare",
        "blood",
        "vampire",
        "shadow",
        "necro",
        "bishop",
        "nemesis",
    ] {
        assert!(parse_class(name).is_err(), "{name}");
    }
}

#[test]
fn an_unknown_class_lists_the_canonical_names() {
    let error = parse_class("nothing").expect_err("an unknown class");
    assert!(error.contains("canonical:"), "{error}");
    assert!(error.contains("abyss"), "{error}");
    assert!(!error.contains("legacy aliases:"), "{error}");
}
