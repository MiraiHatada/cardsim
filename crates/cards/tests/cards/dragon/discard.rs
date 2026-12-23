//! 手札を捨てる。捨てられたときに働く能力。

use super::*;
use crate::common;
use cardsim_core::ReserveCard;

// 《文面:10642310》
// 捨てる手札と相手のフォロワーのどちらかが選べなければプレイできない《カードQ&A:10642310》 [rule:discard.spell-needs-choice]。
// 手札から選んで捨てる選択は、スペルを出す時点で行う [rule:discard.choose-at-play]。
#[test]
fn choose_discard_spell_needs_another_hand_card() {
    let db = card_db();
    let mut game = common::init_game(&db);
    enemy_follower(&mut game, 1, 5, Keywords::NONE);
    set_hand_and_pp(&mut game, Seat::First, &[RED_FLOW], 3);
    assert!(!can_play(&db, &game, 0), "nothing else to discard");

    set_hand_and_pp(&mut game, Seat::First, &[RED_FLOW, QUICKBLADER], 3);
    assert!(can_play(&db, &game, 0));
    let mut moments = Vec::new();
    moments.extend(
        game.step_recording(&db, Action::Play { hand: 0 })
            .expect("play"),
    );
    moments.extend(
        game.step_recording(&db, Action::Choose(Pick::Hand(0)))
            .expect("choose the discarded card"),
    );
    moments.extend(
        game.step_recording(&db, Action::Choose(Pick::Enemy(0)))
            .expect("choose the destroyed follower"),
    );
    let me = game.player(Seat::First);
    assert!(me.hand.is_empty());
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                if card.truth == CardId::new(QUICKBLADER)
        )),
        "the discarded card is the Quickblader"
    );
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::PutInCemetery { seat: Seat::First, card }
                if card == CardId::new(RED_FLOW)
        )),
        "the played spell is the Red Flow"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the discarded card and the spell itself"
    );
    assert!(game.player(Seat::Second).board.is_empty());

    // 相手の場にフォロワーがいなければ、捨てる手札があってもプレイできない。
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[RED_FLOW, QUICKBLADER], 3);
    assert!(!can_play(&db, &game, 0), "no enemy follower");
}

// (card:10521310) はスペルしか捨てられない。
#[test]
fn spell_filter_discard_needs_a_spell() {
    let db = card_db();
    let mut game = common::init_game(&db);
    enemy_follower(&mut game, 1, 6, Keywords::NONE);
    set_hand_and_pp(
        &mut game,
        Seat::First,
        &[10521310, QUICKBLADER, QUICKBLADER],
        3,
    );
    assert!(!can_play(&db, &game, 0));
    set_hand_and_pp(&mut game, Seat::First, &[10521310, QUICKBLADER, ABYSS], 3);
    assert!(can_play(&db, &game, 0));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.legal_actions(&db),
        vec![Action::Choose(Pick::Hand(1))],
        "only the spell is a candidate"
    );
    let enemy_life = game.player(Seat::Second).life;
    game.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    // 捨てた(card:90044330) はスペルの後に働き、相手のリーダーへ1ダメージ。
    assert_eq!(game.player(Seat::Second).life, enemy_life - 1);
    assert!(
        game.player(Seat::Second).board.is_empty(),
        "3 + 3 on a 6-life follower"
    );
}

// (card:10942310) は手札2枚を選ぶので、2枚無いとプレイできない [rule:discard.spell-needs-choice]。
#[test]
fn two_card_discard_spell_needs_two_cards() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[10942310, QUICKBLADER], 3);
    assert!(!can_play(&db, &game, 0));
    set_hand_and_pp(
        &mut game,
        Seat::First,
        &[10942310, QUICKBLADER, QUICKBLADER],
        3,
    );
    assert!(can_play(&db, &game, 0));
    let enemy_life = game.player(Seat::Second).life;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert!(game.player(Seat::First).hand.is_empty());
    assert_eq!(game.player(Seat::Second).life, enemy_life - 3);
}

// (card:10842120) は手札が空でも【ファンファーレ】で引き、回復する。
#[test]
fn fanfare_discard_without_cards_still_draws_and_heals() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 10;
    set_hand_and_pp(&mut game, Seat::First, &[10842120], 2);
    assert!(can_play(&db, &game, 0));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First), "no choice to make");
    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), 1, "drew one");
    assert_eq!(me.life, 11);
}

// (card:10844120) は2枚捨てるが、1枚しか無ければその1枚だけ捨てる。
#[test]
fn fanfare_discards_as_many_as_possible() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[10844120, QUICKBLADER], 8);
    let enemy_life = game.player(Seat::Second).life;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert!(game.player(Seat::First).hand.is_empty());
    assert_eq!(game.player(Seat::Second).life, enemy_life - 4);
}

// (card:10644110) が(card:10644120) を捨てると、(card:10642310) 2枚が手札に加わる。
// 捨てられたカードの能力で、同名の1枚が場に出る。
#[test]
fn sagatsumatsu_discards_voralai() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[10644110, VORALAI], 7);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let moments = game
        .step_recording(&db, Action::Choose(Pick::Hand(0)))
        .expect("choose the discarded card");
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::Discarded { seat: Seat::First, card }
                if card.truth == CardId::new(VORALAI)
        )),
        "the discarded card is the Voralei"
    );
    let me = game.player(Seat::First);
    let hand: Vec<_> = me.hand.iter().map(ReserveCard::card).collect();
    assert_eq!(hand, vec![CardId::new(RED_FLOW); 2]);
    let board: Vec<_> = me.board.iter().map(|u| u.card).collect();
    assert_eq!(board, vec![CardId::new(10644110), CardId::new(VORALAI)]);
    assert_eq!(me.cemetery, 1, "the discarded Voralei");
}

// (card:10521110) は【ファンファーレ】で手札1枚を捨ててリーダーを3回復し、スペルなら6回復する。
#[test]
fn philanthropist_heals_six_for_a_spell() {
    let db = card_db();
    for (other, healed) in [(QUICKBLADER, 3), (RED_FLOW, 6)] {
        let mut game = common::init_game(&db);
        common::player_mut(&mut game, Seat::First).life = 10;
        set_hand_and_pp(&mut game, Seat::First, &[10521110, other], 6);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
        assert_eq!(game.player(Seat::First).life, 10 + healed);
    }
}

// (card:10142110) は捨てられたとき、味方のフォロワー1枚を+1/+0。
#[test]
fn kit_buffs_an_ally_when_discarded() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_hand_and_pp(&mut game, Seat::First, &[DRAGONEWT, 10142110], 3); // (card:10641110) が捨てる
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].atk, 2 + 1);
}

// (card:10644120) は【進化時】に(card:90044330) 1枚、【超進化時】に3枚を手札に加える。
#[test]
fn voralai_evolve_adds_abyss() {
    let db = card_db();
    for (action, added) in [
        (Action::Evolve { unit: 0 }, 1),
        (Action::SuperEvolve { unit: 0 }, 3),
    ] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 8;
        p1.hand.clear();
        p1.board = vec![common::make_unit_with_tribes(
            1,
            VORALAI,
            CardKind::Follower,
            0,
            2,
            Keywords::BANE,
            0,
            cardsim_core::Tribes::ENCROACHER,
        )];
        game.step(&db, action).unwrap();
        let hand = &game.player(Seat::First).hand;
        assert_eq!(hand.len(), added);
        assert!(hand.iter().all(|h| h.card() == CardId::new(ABYSS)));
    }
}

/// 《文面:11042310》
///
/// 手札に証拠アミュレットがあると、その1枚を捨てて元のコスト5以上を引く。無ければ4ダメージだけ。
#[test]
fn collection_bloom_discards_a_clue_and_draws_an_expensive_card() {
    let db = card_db();
    let mut game = setup(&db, &[COLLECTION_BLOOM, CLUE, common::QUICKBLADER], 2);
    common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER, 10544110]);
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, common::QUICKBLADER, 1, 10)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 6);
    assert_eq!(
        hand_ids(&game, Seat::First),
        vec![common::QUICKBLADER, 10544110],
        "the clue is discarded and the expensive card is drawn"
    );
    assert_eq!(
        game.player(Seat::First).cemetery,
        2,
        "the spell and the clue"
    );

    // 証拠・アミュレットが無ければ、捨てずに引かない。
    let mut game = setup(&db, &[COLLECTION_BLOOM, common::QUICKBLADER], 2);
    common::set_deck(&mut game, Seat::First, &[common::QUICKBLADER, 10544110]);
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, common::QUICKBLADER, 1, 10)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 6);
    assert_eq!(hand_ids(&game, Seat::First), vec![common::QUICKBLADER]);
    assert_eq!(game.player(Seat::First).cemetery, 1, "only the spell");
}

/// 《文面:11043110》
///
/// 証拠・アミュレットを捨てたときだけPP最大値が+1する。
#[test]
fn robber_discards_a_clue_to_raise_the_max_pp() {
    let db = card_db();
    let mut game = setup(&db, &[OBLIVIATION_ROBBER, CLUE, common::QUICKBLADER], 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![common::QUICKBLADER]);
    assert_eq!(game.player(Seat::First).cemetery, 1);
    assert_eq!(game.player(Seat::First).max_pp, 5);

    let mut game = setup(&db, &[OBLIVIATION_ROBBER, common::QUICKBLADER], 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![common::QUICKBLADER]);
    assert_eq!(game.player(Seat::First).cemetery, 0);
    assert_eq!(game.player(Seat::First).max_pp, 4, "no clue: no boost");
}
