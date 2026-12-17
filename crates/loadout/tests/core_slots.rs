//! 確定枠の表の読み方と、デッキから求めた候補の並べ方。

use cardsim_core::{CardId, Class};
use cardsim_loadout::{
    BuiltinArchetypes, CoreSlotCandidate, CoreSlots, DeckList, Environment, FormatWord,
};

fn builtins(text: &str) -> BuiltinArchetypes {
    BuiltinArchetypes::parse(text).expect("the archetype list reads")
}

fn deck(class: Class, entries: &[(u32, u32)]) -> DeckList {
    DeckList::from_entries(
        class,
        entries.iter().map(|&(id, count)| (CardId::new(id), count)),
    )
}

fn keys(candidates: &[CoreSlotCandidate]) -> Vec<&str> {
    candidates
        .iter()
        .map(|candidate| candidate.key.as_str())
        .collect()
}

/// 不正な行のエラーにファイル名・行番号・理由が含まれる。
#[test]
fn malformed_core_slots_report_the_file_and_line() {
    let list = builtins("a | sword | 型A\nb | sword | 型B\n");
    let cases = [
        ("a 100:1\n", 1, "before the first header"),
        ("[legacy 10.0]\na 100:1\n", 1, "unknown format word"),
        ("[rotation ten.0]\na 100:1\n", 1, "environment"),
        ("[rotation 10]\na 100:1\n", 1, "environment"),
        ("[rotation 10.]\na 100:1\n", 1, "environment"),
        ("[rotation 10.1.2]\na 100:1\n", 1, "environment"),
        ("[rotation 100.0]\na 100:1\n", 1, "environment"),
        ("[rotation x.0]\na 100:1\n", 1, "environment"),
        ("[rotation 10.999]\na 100:1\n", 1, "environment"),
        (
            "[rotation 10.0]\na 100:1\n[rotation 10.0]\nb 200:1\n",
            3,
            "appears twice",
        ),
        (
            "[rotation 10.0]\na 100:1\na 200:1\n",
            3,
            "in the same header",
        ),
        ("[rotation 10.0]\nz 100:1\n", 2, "not in the archetype list"),
        ("[rotation 10.0]\na\n", 2, "no core slots"),
        ("[rotation 10.0]\na xx:1\n", 2, "card ID"),
        (
            "[rotation 10.0]\na 100:1 100:2\n",
            2,
            "card 100 appears twice",
        ),
        ("[rotation 10.0]\na 100:4\n", 2, "count"),
        ("[rotation 10.0]\na 100:0\n", 2, "count"),
    ];
    for (text, line, needle) in cases {
        let error = CoreSlots::parse(text, &list).expect_err("the table is malformed");
        assert!(
            error.contains(&format!("core_slots.txt line {line}:")),
            "{text:?}: {error}"
        );
        assert!(error.contains(needle), "{text:?}: {error}");
    }
}

/// 同じ弾では型ごとに指定リビジョン以下で最も新しい行を使う。
/// 最初の行より前のリビジョン、別の弾、別の形式の語では候補に出ない。
/// 区切りの記述順で選ばないように、新しいリビジョンを間に書く。
#[test]
fn rows_follow_the_newest_revision_in_the_same_set_and_never_cross_sets_or_words() {
    let list = builtins("alpha | sword | 型A\nbeta | sword | 型B\n");
    let table = CoreSlots::parse(
        "[rotation 10.1]\nalpha 100:3\nbeta 200:2\n\
         [rotation 10.3]\nalpha 100:2\n\
         [rotation 10.2]\nalpha 100:1\n",
        &list,
    )
    .expect("the table reads");
    let deck = deck(Class::Sword, &[(100, 3), (200, 3)]);
    let at = |environment| table.candidates(&list, &deck, FormatWord::Rotation, environment);
    let first = at(Environment::new(10, 1));
    assert_eq!(keys(&first), ["alpha", "beta"]);
    assert_eq!((first[0].matched, first[0].total), (3, 3));
    assert_eq!((first[1].matched, first[1].total), (2, 2));
    let second = at(Environment::new(10, 2));
    assert_eq!(keys(&second), ["beta", "alpha"]);
    assert_eq!((second[0].matched, second[0].total), (2, 2));
    assert_eq!((second[1].matched, second[1].total), (1, 1));
    for revision in [3, 4] {
        let latest = at(Environment::new(10, revision));
        assert_eq!(keys(&latest), ["alpha", "beta"]);
        assert_eq!(
            (latest[0].matched, latest[0].total),
            (2, 2),
            "the newest row at or below the requested revision applies"
        );
    }
    assert!(at(Environment::new(10, 0)).is_empty());
    assert!(at(Environment::new(9, 2)).is_empty());
    assert!(at(Environment::new(11, 0)).is_empty());
    assert!(
        table
            .candidates(&list, &deck, FormatWord::Unlimited, Environment::new(10, 2))
            .is_empty(),
        "another format word does not inherit the rows"
    );
}

/// 確定枠を満たす割合の高い順、同率なら確定枠の合計枚数が多い順、それも同じなら一覧の順に並べる。
/// 合計枚数の多い型は一覧で後ろに置き、最後の2候補は一覧の順を表の順ともキーの順とも逆にする。
/// 40枚未満でも数え、デッキとクラスが違う型は除く。
#[test]
fn candidates_order_by_fraction_then_total_then_list_order() {
    let list = builtins(
        "narrow | sword | ひき\n\
         wide | sword | ひろ\n\
         small | sword | ちい\n\
         large | sword | おお\n\
         tie-b | sword | どう2\n\
         tie-a | sword | どう\n\
         other | dragon | りゅう\n",
    );
    let table = CoreSlots::parse(
        "[rotation 10.0]\n\
         wide 100:3 101:3\n\
         narrow 200:2\n\
         small 500:2\n\
         large 600:3 601:1\n\
         tie-a 700:2\n\
         tie-b 710:2\n\
         other 800:2\n",
        &list,
    )
    .expect("the table reads");
    let deck = deck(
        Class::Sword,
        &[
            (100, 2),
            (101, 2),
            (200, 2),
            (500, 1),
            (600, 2),
            (700, 1),
            (710, 1),
            (800, 2),
        ],
    );
    assert_ne!(deck.total(), 40);
    let candidates = table.candidates(&list, &deck, FormatWord::Rotation, Environment::new(10, 0));
    assert_eq!(
        keys(&candidates),
        ["narrow", "wide", "large", "small", "tie-b", "tie-a"]
    );
    let wide = &candidates[1];
    assert_eq!((wide.matched, wide.total), (4, 6));
    let narrow = &candidates[0];
    assert_eq!((narrow.matched, narrow.total), (2, 2));
}

/// カードごとにデッキと確定枠の少ない方の枚数を足す。確定枠の3分の1を満たす型は残し、未満の型は除く。
#[test]
fn the_third_threshold_keeps_one_third_and_drops_less() {
    let list = builtins("edge | sword | 端\nbelow | sword | 下\n");
    let table = CoreSlots::parse("[rotation 10.0]\nedge 300:3\nbelow 400:3 401:1\n", &list)
        .expect("the table reads");
    let small = deck(Class::Sword, &[(300, 1), (400, 1)]);
    let candidates = table.candidates(&list, &small, FormatWord::Rotation, Environment::new(10, 0));
    assert_eq!(keys(&candidates), ["edge"]);
    assert_eq!((candidates[0].matched, candidates[0].total), (1, 3));
    let plenty = deck(Class::Sword, &[(300, 3), (400, 4)]);
    let candidates = table.candidates(
        &list,
        &plenty,
        FormatWord::Rotation,
        Environment::new(10, 0),
    );
    assert_eq!(keys(&candidates), ["edge", "below"]);
    assert_eq!((candidates[1].matched, candidates[1].total), (3, 4));
}
