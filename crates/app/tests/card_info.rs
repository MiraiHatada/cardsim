//! カード情報の欄に渡す値。進化後の文面の比較と別の形の取得。

use cardsim_app::{
    AltForm, AltFormInfo, BoardView, CardInfo, EvolvedLine, HandView, Visibility, evolved_lines,
};
use cardsim_core::{CardDef, CardId, CardKind, Game, Seat};
use cardsim_data::{CardCatalog, CardText, TextLine, TextSection};

/// 段の並びから文面を作る。
fn text(sections: &[&[&str]]) -> CardText {
    CardText {
        sections: sections
            .iter()
            .map(|lines| TextSection {
                lines: lines
                    .iter()
                    .map(|line| TextLine {
                        text: line.to_string(),
                        ..TextLine::default()
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// 段ごとに指定した `(行の文字列, 本体にもあるか)` を比較結果の型に変換する。
fn lines(sections: &[&[(&str, bool)]]) -> Option<Vec<Vec<EvolvedLine>>> {
    Some(
        sections
            .iter()
            .map(|section| {
                section
                    .iter()
                    .map(|&(text, in_body)| EvolvedLine {
                        text: text.to_string(),
                        in_body,
                    })
                    .collect()
            })
            .collect(),
    )
}

#[test]
fn an_evolved_text_equal_to_the_body_shows_nothing() {
    let body = text(&[&["a", "b"], &["c"]]);
    assert_eq!(evolved_lines(&body, &body.clone()), None);
}

#[test]
fn a_difference_only_in_the_section_breaks_shows_nothing() {
    let body = text(&[&["a", "b"]]);
    assert_eq!(evolved_lines(&body, &text(&[&["a"], &["b"]])), None);
}

#[test]
fn an_empty_evolved_text_shows_nothing() {
    assert_eq!(evolved_lines(&text(&[&["a"]]), &CardText::default()), None);
}

#[test]
fn an_added_line_is_told_apart_from_the_lines_of_the_body() {
    assert_eq!(
        evolved_lines(&text(&[&["a"]]), &text(&[&["a", "b"]])),
        lines(&[&[("a", true), ("b", false)]])
    );
}

#[test]
fn a_removed_line_leaves_the_others_as_lines_of_the_body() {
    assert_eq!(
        evolved_lines(&text(&[&["a", "b", "c"]]), &text(&[&["a", "c"]])),
        lines(&[&[("a", true), ("c", true)]])
    );
}

#[test]
fn a_line_between_common_lines_is_not_of_the_body() {
    assert_eq!(
        evolved_lines(&text(&[&["a", "c"]]), &text(&[&["a", "x", "c"]])),
        lines(&[&[("a", true), ("x", false), ("c", true)]])
    );
}

#[test]
fn a_line_of_the_body_answers_for_only_one_evolved_line() {
    assert_eq!(
        evolved_lines(&text(&[&["a"]]), &text(&[&["a", "a"]])),
        lines(&[&[("a", true), ("a", false)]])
    );
    assert_eq!(
        evolved_lines(&text(&[&["a", "a"]]), &text(&[&["a", "a", "x"]])),
        lines(&[&[("a", true), ("a", true), ("x", false)]])
    );
}

#[test]
fn only_one_of_two_swapped_lines_is_of_the_body() {
    assert_eq!(
        evolved_lines(&text(&[&["a", "b"]]), &text(&[&["b", "a"]])),
        lines(&[&[("b", true), ("a", false)]])
    );
}

#[test]
fn lines_with_nothing_in_common_are_not_of_the_body() {
    assert_eq!(
        evolved_lines(&text(&[&["a"]]), &text(&[&["x", "y"]])),
        lines(&[&[("x", false), ("y", false)]])
    );
    // 一部しか一致しない行は別の行として扱う。
    assert_eq!(
        evolved_lines(&text(&[&["ab"]]), &text(&[&["a"]])),
        lines(&[&[("a", false)]])
    );
}

#[test]
fn every_evolved_line_is_new_when_the_body_has_no_text() {
    assert_eq!(
        evolved_lines(&CardText::default(), &text(&[&["x"]])),
        lines(&[&[("x", false)]])
    );
}

#[test]
fn the_evolved_lines_keep_their_sections() {
    assert_eq!(
        evolved_lines(&text(&[&["a"], &["b"]]), &text(&[&["a"], &["c"], &["b"]])),
        lines(&[&[("a", true)], &[("c", false)], &[("b", true)]])
    );
}

/// 別の形を持つフォロワー。
const BASE: CardId = CardId::new(601);
const ACCELERATE: CardId = CardId::new(602);
const CRYSTAL: CardId = CardId::new(603);

fn def(id: CardId, kind: CardKind, cost: u8) -> CardDef {
    CardDef {
        id,
        name: format!("form test {}", id.raw()),
        kind,
        cost,
        atk: 2,
        life: 3,
        ..Default::default()
    }
}

/// `id` のカードだけでデッキを組み、手札の1枚目のカード情報を返す。
/// 別の形のコストを目録ではなく `db` から引くことを確かめるため、目録を作った後で `db` のコストだけを1上げる。
fn info_of(id: CardId) -> CardInfo {
    let mut db = cardsim_testcards::db();
    let mut base = def(BASE, CardKind::Follower, 7);
    base.alt_forms = vec![ACCELERATE, CRYSTAL];
    db.insert(base);
    db.insert(def(ACCELERATE, CardKind::Spell, 1));
    db.insert(def(CRYSTAL, CardKind::Amulet, 2));
    let metas = db.iter().map(|def| {
        let mut meta = cardsim_testcards::meta(def);
        meta.text = CardText::plain_lines(&format!("text of {}", def.id.raw()));
        meta
    });
    let catalog = CardCatalog::from_metas(10010, metas).expect("distinct ids");
    for form in [ACCELERATE, CRYSTAL] {
        let cost = db.get(form).cost + 1;
        db.get_mut(form).expect("inserted above").cost = cost;
    }
    let game = Game::new(&db, [vec![id; 40], vec![id; 40]], 7).expect("the deck is in the db");
    let board = BoardView::build(
        &game,
        &db,
        &catalog,
        Visibility::for_seats([true; 2], false),
    );
    match &board.seat(Seat::First).hand[0] {
        HandView::FaceUp(card) => card.info.clone().expect("the card is in the db"),
        HandView::Hidden => panic!("the hand is shown"),
    }
}

#[test]
fn the_accelerate_and_crystallize_forms_come_with_their_kind_cost_and_text() {
    let info = info_of(BASE);
    assert_eq!(
        info.alt_forms,
        vec![
            AltFormInfo {
                form: AltForm::Accelerate,
                cost: 2,
                text: "text of 602".to_string(),
            },
            AltFormInfo {
                form: AltForm::Crystallize,
                cost: 3,
                text: "text of 603".to_string(),
            },
        ]
    );
    assert_eq!(info.alt_forms[0].form.kind(), CardKind::Spell);
    assert_eq!(info.alt_forms[1].form.kind(), CardKind::Amulet);
}
