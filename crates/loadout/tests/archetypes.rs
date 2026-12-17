//! 組み込みのアーキタイプの一覧の読み方。

use cardsim_core::Class;
use cardsim_loadout::{BuiltinArchetypes, archetypes};

/// 埋め込んだ一覧をパニックせずに読める。
#[test]
fn the_embedded_list_reads() {
    archetypes();
}

/// コメントと空行を飛ばす。複数の属性や、属性を省いて説明だけを書いた行を読める。
/// 説明の欄が空なら、省略したときと同じく説明は無い。別のクラスなら同名のアーキタイプを読める。
#[test]
fn the_list_reads_keys_classes_names_attributes_and_description() {
    let list = BuiltinArchetypes::parse(
        "# comment\n\n\
         aggro-abyss | abyss | アグロナイトメア | 進化, 連携\n\
         ramp-dragon | dragon | ランプドラゴン |  | デッキのコストを1つに寄せる。\n\
         aggro-abyss-2 | dragon | アグロナイトメア |  |\n",
    )
    .expect("the list reads");
    let entries = list.entries();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].key, "aggro-abyss");
    assert_eq!(entries[0].class, Class::Abyss);
    assert_eq!(entries[0].name, "アグロナイトメア");
    assert_eq!(
        entries[0].attributes,
        ["進化".to_string(), "連携".to_string()]
    );
    assert_eq!(entries[0].description, None);
    assert_eq!(entries[1].attributes, Vec::<String>::new());
    assert_eq!(
        entries[1].description,
        Some("デッキのコストを1つに寄せる。".to_string())
    );
    assert_eq!(entries[2].class, Class::Dragon);
    assert_eq!(entries[2].name, "アグロナイトメア");
    assert_eq!(entries[2].description, None);
    assert_eq!(
        list.get("ramp-dragon").map(|entry| entry.name.as_str()),
        Some("ランプドラゴン")
    );
}

/// 壊れた行は行番号つきのエラーにする。
#[test]
fn malformed_lines_and_duplicates_report_the_line() {
    let cases = [
        ("aggro-abyss | abyss\n", "expected 3 to 5 fields"),
        ("a | abyss | 名前 | x | y | z\n", "expected 3 to 5 fields"),
        ("Aggro | abyss | 名前\n", "key"),
        ("aggro_abyss | abyss | 名前\n", "key"),
        ("a | elf | 名前\n", "unknown class"),
        ("a | abyss | \n", "name"),
        ("a | abyss | 名前 | 進化,,連携\n", "attribute"),
        ("a | abyss | 名前 | 進化 | 説明\u{1}\n", "description"),
        ("a | abyss | 名前\n\na | dragon | 別\n", "appears twice"),
        ("a | abyss | 名前\n\nb | abyss | 名前\n", "already exists"),
    ];
    for (text, needle) in cases {
        let error = BuiltinArchetypes::parse(text).expect_err("the line is malformed");
        assert!(error.contains("archetypes.txt line"), "{text:?}: {error}");
        assert!(error.contains(needle), "{text:?}: {error}");
    }
    let error = BuiltinArchetypes::parse("\na | abyss | 名前\nb | elf | 別\n")
        .expect_err("the second line has no class");
    assert!(error.contains("line 3"), "{error}");
}
