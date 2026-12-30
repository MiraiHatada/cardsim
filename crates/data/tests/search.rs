//! 目録の検索。名前・文面・クラス・コスト・種類・タイプ・キーワード・レアリティ・弾・使えるカードの集合で絞る。
//!
//! 目録と `CardDb` は手で作る。取得したデータを読まない。
//! 期待値のIDは、問い合わせの条件から手で選ぶ（実装の走査を写さない）。

use cardsim_core::{CardDb, CardDef, CardId, CardKind, CardSet, Class, Keywords, Rarity, Tribes};
use cardsim_data::{CardCatalog, CardQuery, CardText, ImportedCard, ImportedCatalog};

/// 試験のカードのID。
const ALPHA: u32 = 1;
const BETA: u32 = 2;
const GAMMA: u32 = 3;
const ASCII: u32 = 4;
const HIRAGANA: u32 = 5;
const TOKEN_CARD: u32 = 6;
const UNSCRIPTED: u32 = 7;
const ALPHA_REPRINT: u32 = 8;
const ECHO: u32 = 9;
const ZETA: u32 = 10;

/// 取り込む1枚。名前・クラス・種類・コスト・レアリティ・弾は与え、ほかは既定。
fn imported(
    id: u32,
    name: &str,
    class: Class,
    kind: CardKind,
    cost: u8,
    rarity: Option<Rarity>,
    card_set: u32,
) -> ImportedCard {
    ImportedCard {
        id,
        base_card_id: id,
        name: name.to_string(),
        class,
        kind,
        cost,
        rarity,
        card_set_id: card_set,
        rotation: true,
        image_hash: format!("test-art-{id}"),
        text_fingerprint: u64::from(id),
        ..Default::default()
    }
}

/// 本体と進化後の文面を持つカード。
fn with_text(mut card: ImportedCard, text: &str, evo_text: Option<&str>) -> ImportedCard {
    card.text = CardText::plain_lines(text);
    card.evo_text = evo_text.map(CardText::plain_lines);
    card
}

/// スタイルを持つカード。
fn with_style(mut card: ImportedCard, name: &str) -> ImportedCard {
    card.styles.push(cardsim_data::ImportedStyle {
        name: name.to_string(),
        image_hash: format!("test-style-{}", card.id),
        ..Default::default()
    });
    card
}

/// 試験の目録。スタイル・進化後の文面・トークン・再録・レアリティの無いカードを含む。
fn catalog() -> CardCatalog {
    let alpha_tribes = vec![(2, "兵士".to_string())];
    let alpha = with_style(
        with_text(
            imported(
                ALPHA,
                "アルファの剣士",
                Class::Sword,
                CardKind::Follower,
                2,
                Some(Rarity::Gold),
                10010,
            ),
            "アルファの文面。\n二行目の語。",
            Some("アルファの進化後の文面。"),
        ),
        "アルファの別姿",
    );
    let alpha = ImportedCard {
        tribes: alpha_tribes,
        ..alpha
    };
    let mut reprint = alpha.clone();
    reprint.id = ALPHA_REPRINT;
    reprint.base_card_id = ALPHA;
    reprint.card_set_id = 10004;
    reprint.image_hash = format!("test-art-{ALPHA_REPRINT}");
    reprint.text_fingerprint = alpha.text_fingerprint;

    let beta = with_text(
        imported(
            BETA,
            "ベータの魔法",
            Class::Rune,
            CardKind::Spell,
            5,
            Some(Rarity::Silver),
            10010,
        ),
        "手札を1枚引く。",
        None,
    );
    let gamma = with_text(
        imported(
            GAMMA,
            "ガンマの守り",
            Class::Neutral,
            CardKind::Amulet,
            1,
            Some(Rarity::Bronze),
            10004,
        ),
        "守りの文面。",
        None,
    );
    // 目録のタイプは妖精。`CardDb` のタイプはレヴィオン。タイプの条件は `CardDb` だけを読む。
    let ascii = with_style(
        with_text(
            imported(
                ASCII,
                "Alpha strike",
                Class::Dragon,
                CardKind::Follower,
                3,
                Some(Rarity::Legend),
                10010,
            ),
            "The HELLO word.",
            None,
        ),
        "alpha style",
    );
    let ascii = ImportedCard {
        tribes: vec![(5, "妖精".to_string())],
        ..ascii
    };
    let hiragana = with_text(
        imported(
            HIRAGANA,
            "ひらがなのカード",
            Class::Forest,
            CardKind::Follower,
            1,
            Some(Rarity::Bronze),
            10010,
        ),
        "ひらがなの文面。",
        None,
    );
    let mut token = with_text(
        imported(
            TOKEN_CARD,
            "アルファの分身",
            Class::Neutral,
            CardKind::Follower,
            1,
            Some(Rarity::Bronze),
            10010,
        ),
        "アルファ",
        None,
    );
    token.is_token = true;
    let unscripted = with_text(
        imported(
            UNSCRIPTED,
            "デルタの残留",
            Class::Neutral,
            CardKind::Follower,
            7,
            Some(Rarity::Gold),
            10010,
        ),
        "名前だけで出る。",
        None,
    );
    let echo = with_text(
        imported(
            ECHO,
            "エコーの試験",
            Class::Haven,
            CardKind::Follower,
            2,
            Some(Rarity::Gold),
            10010,
        ),
        "特殊なキーワードを持つ。",
        None,
    );
    let zeta = with_text(
        imported(
            ZETA,
            "ゼータの呪文",
            Class::Abyss,
            CardKind::Spell,
            3,
            None,
            10009,
        ),
        "レアリティなし。",
        None,
    );
    CardCatalog::from_import(ImportedCatalog {
        fetched_at: None,
        cards: vec![
            alpha, reprint, beta, gamma, ascii, hiragana, token, unscripted, echo, zeta,
        ],
    })
    .expect("the test cards load")
}

/// `CardDb` のカード定義。名前は目録から入るので、ここではIDだけ合わせる。
fn definition(
    id: u32,
    class: Class,
    kind: CardKind,
    cost: u8,
    tribes: Tribes,
    keywords: Keywords,
) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("card-{id}"),
        class,
        kind,
        cost,
        tribes,
        keywords,
        ..Default::default()
    }
}

/// 試験のカードデータベース。`UNSCRIPTED` のカードは入れない。
fn db() -> CardDb {
    let mut db = CardDb::new();
    db.insert(definition(
        ALPHA,
        Class::Sword,
        CardKind::Follower,
        2,
        Tribes::OFFICER,
        Keywords::WARD,
    ));
    db.insert(definition(
        BETA,
        Class::Rune,
        CardKind::Spell,
        5,
        Tribes::NONE,
        Keywords::NONE,
    ));
    db.insert(definition(
        GAMMA,
        Class::Neutral,
        CardKind::Amulet,
        1,
        Tribes::ARTIFACT,
        Keywords::NONE,
    ));
    db.insert(definition(
        ASCII,
        Class::Dragon,
        CardKind::Follower,
        3,
        Tribes::LEVIN,
        Keywords::NONE,
    ));
    db.insert(definition(
        HIRAGANA,
        Class::Forest,
        CardKind::Follower,
        1,
        Tribes::NONE,
        Keywords::NONE,
    ));
    db.insert(definition(
        ECHO,
        Class::Haven,
        CardKind::Follower,
        2,
        Tribes::NONE,
        Keywords::WARD.union(Keywords::DRAIN),
    ));
    db.insert(definition(
        ZETA,
        Class::Abyss,
        CardKind::Spell,
        3,
        Tribes::NONE,
        Keywords::NONE,
    ));
    db
}

/// `query` の検索結果。
fn search(query: &CardQuery) -> Vec<u32> {
    catalog()
        .search(&db(), query)
        .into_iter()
        .map(CardId::raw)
        .collect()
}

/// 何も与えない検索はトークン以外のカードをすべて返し、並びはコストの昇順、同じならカードIDの昇順。
#[test]
fn a_query_with_no_conditions_returns_every_card_in_cost_then_id_order() {
    assert_eq!(
        search(&CardQuery::default()),
        vec![GAMMA, HIRAGANA, ALPHA, ECHO, ASCII, ZETA, BETA, UNSCRIPTED]
    );
}

/// 名前はカード名とスタイル名のどれかに当たる。スタイル違いは元のカードとして1回だけ出る。
#[test]
fn the_name_matches_the_card_and_its_styles() {
    let name = CardQuery {
        name: Some("アルファ".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&name), vec![ALPHA]);
    let style = CardQuery {
        name: Some("別姿".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&style), vec![ALPHA]);
    let both = CardQuery {
        name: Some("alpha".to_string()),
        ..Default::default()
    };
    // カード名とスタイル名の両方に当たるが、カードは1回だけ。
    assert_eq!(search(&both), vec![ASCII]);
}

/// 文面は本体と進化後のどちらかに当たる。
#[test]
fn the_text_matches_the_body_and_the_evolution() {
    let body = CardQuery {
        text: Some("アルファの文面".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&body), vec![ALPHA]);
    let evolved = CardQuery {
        text: Some("進化後".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&evolved), vec![ALPHA]);
    let other = CardQuery {
        text: Some("手札を1枚引く".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&other), vec![BETA]);
}

/// `name_or_text` は名前か文面の片方に検索語があればよい。`name` と `text` に同じ語を指定すると両方に必要になる。
#[test]
fn a_name_or_text_word_needs_only_one_of_the_two() {
    for (word, found) in [
        ("剣士", ALPHA),
        ("別姿", ALPHA),
        ("進化後", ALPHA),
        ("1枚引く", BETA),
    ] {
        let query = CardQuery {
            name_or_text: Some(word.to_string()),
            ..Default::default()
        };
        assert_eq!(search(&query), vec![found], "{word}");
    }
    let both_fields = CardQuery {
        name: Some("剣士".to_string()),
        text: Some("剣士".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&both_fields), Vec::<u32>::new());
    let with_a_class = CardQuery {
        name_or_text: Some("剣士".to_string()),
        classes: vec![Class::Rune],
        ..Default::default()
    };
    assert_eq!(search(&with_a_class), Vec::<u32>::new());
}

/// 行をまたぐ語は当たらない。
#[test]
fn the_text_does_not_match_across_a_line_break() {
    let across = CardQuery {
        text: Some("文面。二行目".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&across), Vec::<u32>::new());
    let line = CardQuery {
        text: Some("二行目".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&line), vec![ALPHA]);
}

/// 英字の大文字と小文字だけを同一視する。ひらがなとカタカナは同一視しない。
#[test]
fn ascii_letters_ignore_case_but_kana_does_not() {
    let lower = CardQuery {
        text: Some("hello".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&lower), vec![ASCII]);
    let upper = CardQuery {
        name: Some("ALPHA".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&upper), vec![ASCII]);
    let hiragana = CardQuery {
        name: Some("ひらがな".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&hiragana), vec![HIRAGANA]);
    let katakana = CardQuery {
        name: Some("ヒラガナ".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&katakana), Vec::<u32>::new());
}

/// クラス・種類・タイプは、与えた集合のどれかに当たるカードだけを返す。
#[test]
fn the_classes_kinds_and_tribes_filter() {
    let classes = CardQuery {
        classes: vec![Class::Rune, Class::Abyss],
        ..Default::default()
    };
    assert_eq!(search(&classes), vec![ZETA, BETA]);
    let kinds = CardQuery {
        kinds: vec![CardKind::Amulet],
        ..Default::default()
    };
    assert_eq!(search(&kinds), vec![GAMMA]);
    let follower_or_amulet = CardQuery {
        kinds: vec![CardKind::Follower, CardKind::Amulet],
        ..Default::default()
    };
    assert_eq!(
        search(&follower_or_amulet),
        vec![GAMMA, HIRAGANA, ALPHA, ECHO, ASCII]
    );
    let officers = CardQuery {
        tribes: Tribes::OFFICER,
        ..Default::default()
    };
    assert_eq!(search(&officers), vec![ALPHA]);
    let levin = CardQuery {
        tribes: Tribes::LEVIN,
        ..Default::default()
    };
    assert_eq!(search(&levin), vec![ASCII]);
    // 目録のタイプ（妖精）は読まない。
    let pixie = CardQuery {
        tribes: Tribes::PIXIE,
        ..Default::default()
    };
    assert_eq!(search(&pixie), Vec::<u32>::new());
    let either = CardQuery {
        tribes: Tribes::OFFICER.union(Tribes::ARTIFACT),
        ..Default::default()
    };
    assert_eq!(search(&either), vec![GAMMA, ALPHA]);
}

/// コストの範囲は両端を含む。片方だけでもよい。
#[test]
fn the_cost_range_includes_both_ends() {
    let from_two_to_three = CardQuery {
        min_cost: Some(2),
        max_cost: Some(3),
        ..Default::default()
    };
    assert_eq!(search(&from_two_to_three), vec![ALPHA, ECHO, ASCII, ZETA]);
    let one = CardQuery {
        min_cost: Some(1),
        max_cost: Some(1),
        ..Default::default()
    };
    assert_eq!(search(&one), vec![GAMMA, HIRAGANA]);
    let at_least_five = CardQuery {
        min_cost: Some(5),
        ..Default::default()
    };
    assert_eq!(search(&at_least_five), vec![BETA]);
    let at_most_one = CardQuery {
        max_cost: Some(1),
        ..Default::default()
    };
    assert_eq!(search(&at_most_one), vec![GAMMA, HIRAGANA]);
}

/// キーワードは与えたものをすべて持つカードだけを返す。
#[test]
fn the_keywords_all_have_to_be_present() {
    let ward = CardQuery {
        keywords: Keywords::WARD,
        ..Default::default()
    };
    assert_eq!(search(&ward), vec![ALPHA, ECHO]);
    let drain = CardQuery {
        keywords: Keywords::DRAIN,
        ..Default::default()
    };
    assert_eq!(search(&drain), vec![ECHO]);
    let both = CardQuery {
        keywords: Keywords::WARD.union(Keywords::DRAIN),
        ..Default::default()
    };
    assert_eq!(search(&both), vec![ECHO]);
}

/// レアリティは目録の値で、弾は再録を含む印刷の弾で絞る。
#[test]
fn the_rarities_and_card_sets_filter() {
    let gold = CardQuery {
        rarities: vec![Rarity::Gold],
        ..Default::default()
    };
    assert_eq!(search(&gold), vec![ALPHA, ECHO, UNSCRIPTED]);
    let bronze = CardQuery {
        rarities: vec![Rarity::Bronze],
        ..Default::default()
    };
    assert_eq!(search(&bronze), vec![GAMMA, HIRAGANA]);
    let set_four = CardQuery {
        card_sets: vec![CardSet::new(4)],
        ..Default::default()
    };
    // 再録は元のカードとして1回だけ。
    assert_eq!(search(&set_four), vec![GAMMA, ALPHA]);
    let set_nine = CardQuery {
        card_sets: vec![CardSet::new(9)],
        ..Default::default()
    };
    assert_eq!(search(&set_nine), vec![ZETA]);
    let sets = CardQuery {
        card_sets: vec![CardSet::new(4), CardSet::new(9)],
        ..Default::default()
    };
    assert_eq!(search(&sets), vec![GAMMA, ALPHA, ZETA]);
}

/// 使えるカードの集合に入るカードだけを返す。空の集合は何も返さない。
#[test]
fn the_legal_set_filters() {
    let legal = CardQuery {
        legal: Some([ALPHA, BETA, GAMMA].map(CardId::new).into_iter().collect()),
        ..Default::default()
    };
    assert_eq!(search(&legal), vec![GAMMA, ALPHA, BETA]);
    let empty = CardQuery {
        legal: Some(std::collections::BTreeSet::new()),
        ..Default::default()
    };
    assert_eq!(search(&empty), Vec::<u32>::new());
}

/// 与えた条件はANDで重ねる。
#[test]
fn conditions_are_combined_with_and() {
    let name_and_class = CardQuery {
        name: Some("アルファ".to_string()),
        classes: vec![Class::Rune],
        ..Default::default()
    };
    assert_eq!(search(&name_and_class), Vec::<u32>::new());
    let text_and_class = CardQuery {
        text: Some("文面".to_string()),
        classes: vec![Class::Forest],
        ..Default::default()
    };
    assert_eq!(search(&text_and_class), vec![HIRAGANA]);
    let name_and_text = CardQuery {
        name: Some("アルファ".to_string()),
        text: Some("進化後".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&name_and_text), vec![ALPHA]);
    let keyword_and_class = CardQuery {
        keywords: Keywords::WARD,
        classes: vec![Class::Haven],
        ..Default::default()
    };
    assert_eq!(search(&keyword_and_class), vec![ECHO]);
}

/// `CardDb` に無いカードは、名前と文面だけなら出て、`CardDb` の値を読む条件を与えると出ない。
#[test]
fn a_card_outside_the_card_db_is_returned_only_by_name_and_text() {
    let name = CardQuery {
        name: Some("デルタ".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&name), vec![UNSCRIPTED]);
    let text = CardQuery {
        text: Some("名前だけ".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&text), vec![UNSCRIPTED]);
    let cost = CardQuery {
        name: Some("デルタ".to_string()),
        max_cost: Some(10),
        ..Default::default()
    };
    assert_eq!(search(&cost), Vec::<u32>::new());
    let class = CardQuery {
        name: Some("デルタ".to_string()),
        classes: vec![Class::Neutral],
        ..Default::default()
    };
    assert_eq!(search(&class), Vec::<u32>::new());
}

/// トークンは名前が当たっても出ない。
#[test]
fn tokens_are_never_returned() {
    let name = CardQuery {
        name: Some("分身".to_string()),
        ..Default::default()
    };
    assert_eq!(search(&name), Vec::<u32>::new());
}
