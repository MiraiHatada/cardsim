//! 行動の説明は、見る側に手札を隠す規則に従う。

use cardsim_core::{Action, Phase, Pick, Seat};
use cardsim_describe::{describe_candidate, describe_step};
use cardsim_locale::Locale;

mod common;

/// 非公開の手札から選んだカード名を行動ログと探索候補に含めない。
#[test]
fn a_face_down_hand_pick_is_not_named() {
    let (db, catalog) = common::cards();
    let mut game = common::game(&db, 12345);
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();
    // 説明文の生成は段階と手札を参照する。合法性の検査は行わない。
    game.phase = Phase::Choosing(Seat::First);
    let first = catalog
        .get(game.player(Seat::First).hand[0].card())
        .unwrap()
        .def
        .name
        .clone();
    let pick = Action::Choose(Pick::Hand(0));
    let play = Action::Play { hand: 0 };
    let hidden = [false; 2];
    let face_up = [true, false];

    assert_eq!(
        describe_step(&game, &catalog, pick, hidden, Locale::Ja),
        "[先攻] 選択: 手札の 1 枚"
    );
    assert_eq!(
        describe_step(&game, &catalog, pick, face_up, Locale::Ja),
        format!("[先攻] 選択: 手札の {first}")
    );
    // 席がプレイしたカードは両方のプレイヤーに見える。
    assert_eq!(
        describe_step(&game, &catalog, play, hidden, Locale::Ja),
        format!("[先攻] プレイ: {first}")
    );
    // 未選択の候補では非公開のカード名を隠して手札の位置だけを表示する。
    assert_eq!(
        describe_candidate(
            &game,
            &catalog,
            play,
            Some(Action::EndTurn),
            hidden,
            Locale::Ja
        ),
        "[先攻] プレイ: 手札の1枚目"
    );
    assert_eq!(
        describe_candidate(&game, &catalog, pick, None, hidden, Locale::Ja),
        "[先攻] 選択: 手札の1枚目"
    );
    assert_eq!(
        describe_candidate(&game, &catalog, play, Some(play), hidden, Locale::Ja),
        format!("[先攻] プレイ: {first}")
    );
    assert_eq!(
        describe_candidate(
            &game,
            &catalog,
            play,
            Some(Action::EndTurn),
            face_up,
            Locale::Ja
        ),
        format!("[先攻] プレイ: {first}")
    );
}
