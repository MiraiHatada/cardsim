//! ビューア・runner・タイムラインが共有する行動の説明。

use cardsim_core::{Action, Phase, Pick, Seat, Target};
use cardsim_describe::describe_action;
use cardsim_locale::Locale;

mod common;

/// 席の印と、行動の文。
#[test]
fn the_action_text_names_the_acting_seat_and_what_it_does() {
    let (db, catalog) = common::cards();
    let mut game = common::game(&db, 12345);

    // 先攻のマリガン。
    let desc = describe_action(
        &game,
        &catalog,
        Action::Mulligan { swap: 0b0101 },
        Locale::Ja,
    );
    assert_eq!(desc, "[先攻] マリガン: 2枚交換");

    // 先攻のマリガンを進める。
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();

    // 後攻のマリガン。
    let desc2 = describe_action(
        &game,
        &catalog,
        Action::Mulligan { swap: 0b0001 },
        Locale::Ja,
    );
    assert_eq!(desc2, "[後攻] マリガン: 1枚交換");
    game.step(&db, Action::Mulligan { swap: 0 }).unwrap();

    // メインフェーズ（先攻）。
    assert_eq!(game.phase, Phase::Main(Seat::First));
    let end_turn_desc = describe_action(&game, &catalog, Action::EndTurn, Locale::Ja);
    assert_eq!(end_turn_desc, "[先攻] ターン終了");

    if !game.player(Seat::First).hand.is_empty() {
        let card_id = game.player(Seat::First).hand[0].card();
        let card_name = catalog.get(card_id).map(|m| m.def.name.as_str()).unwrap();
        let play_desc = describe_action(&game, &catalog, Action::Play { hand: 0 }, Locale::Ja);
        assert_eq!(play_desc, format!("[先攻] プレイ: {card_name}"));
    }

    // エクストラPPの有効化。
    game.phase = Phase::Main(Seat::Second);
    let arm_desc = describe_action(&game, &catalog, Action::ArmExtraPp, Locale::Ja);
    assert_eq!(arm_desc, "[後攻] エクストラPPを有効化");

    // 攻撃。
    let atk_desc = describe_action(
        &game,
        &catalog,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
        Locale::Ja,
    );
    assert_eq!(atk_desc, "[後攻] 攻撃: ? → リーダー");

    // 選択。
    let choose_enemy_desc =
        describe_action(&game, &catalog, Action::Choose(Pick::Enemy(0)), Locale::Ja);
    assert_eq!(choose_enemy_desc, "[後攻] 選択: 相手の ?");

    let choose_ally_desc =
        describe_action(&game, &catalog, Action::Choose(Pick::Ally(0)), Locale::Ja);
    assert_eq!(choose_ally_desc, "[後攻] 選択: 自分の ?");

    let choose_hand_desc =
        describe_action(&game, &catalog, Action::Choose(Pick::Hand(0)), Locale::Ja);
    let expected_hand_card_name = catalog
        .get(game.player(Seat::Second).hand[0].card())
        .unwrap()
        .def
        .name
        .as_str();
    assert_eq!(
        choose_hand_desc,
        format!("[後攻] 選択: 手札の {expected_hand_card_name}")
    );
}
