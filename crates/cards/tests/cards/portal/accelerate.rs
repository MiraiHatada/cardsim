//! 【アクセラレート】。

use super::*;
use crate::common;

/// 《文面:10671112》
///
/// 通常のプレイにはPPが足りず、【アクセラレート】のコストは払えるなら、スペルとしてプレイできる [rule:accelerate.auto]。
#[test]
fn accelerate_plays_the_spell_only_when_pp_is_short_of_the_cost() {
    let db = common::card_db();
    // PP 3 < 6: アクセラレートで(card:10671110) を場に出す。
    // ファンファーレのドローはなく、2 PPを払う。
    let mut g = setup(&db, &Setup::new(&[INFERIOR_TOY], 3));
    let hand_before = g.player(Seat::First).hand.len();
    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("play");
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 1);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(INFERIOR_TOY));
    assert_eq!(me.hand.len(), hand_before - 1, "no fanfare draw");
    assert!(
        moments.iter().any(|moment| matches!(
            moment.event,
            cardsim_core::ViewEvent::PutInCemetery { seat: Seat::First, card }
                if card == CardId::new(INFERIOR_TOY)
        )),
        "the card itself goes to the cemetery, not the accelerated form"
    );
    assert_eq!(me.cemetery, 1, "the card itself");
    assert_eq!(me.combo, 1);
    // PP 6: フォロワーとしてプレイする。
    let mut g = setup(&db, &Setup::new(&[INFERIOR_TOY], 6));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.pp, me.board.len(), me.hand.len()), (0, 1, 3));
    assert_eq!(me.cemetery, 0);
    // PP 1 < 2: どちらの形でもプレイできない。
    let g = setup(&db, &Setup::new(&[INFERIOR_TOY], 1));
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    // 場が満杯でもスペルの形はプレイできる。
    let mut g = setup(&db, &Setup::new(&[CLUMSY_PUPPET], 3));
    common::player_mut(&mut g, Seat::First).board = (0..5)
        .map(|i| unit(600 + i, common::QUICKBLADER, 1, 1, 0))
        .collect();
    assert!(g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
}

/// (card:90074320) でコスト2になった(card:10672110) は、コスト2のプレイが【アクセラレート】より優先される《カードQ&A:10672110》 [rule:accelerate.auto]。
#[test]
fn cost_two_clumsy_puppet_is_played_as_a_follower_not_accelerated() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[CLUMSY_PUPPET], 3));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(-3);
    let def = db.get(CardId::new(CLUMSY_PUPPET));
    assert_eq!(g.player(Seat::First).hand[0].raw_cost(def), 2);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.pp, 1, "paid 2 as a follower");
    assert_eq!(me.cemetery, 0, "not played as a spell");
    assert_eq!(me.board.len(), 2);
    assert!(
        me.board
            .iter()
            .all(|u| u.card == CardId::new(CLUMSY_PUPPET) && u.evolution == Evolution::Evolved),
        "the normal play evolves both"
    );
}

/// 手札でのコスト変更は本体のコストにだけかかり、アクセラレートのコストは変わらない。
/// エクストラPPを有効にしたときだけ残りPPに含める [rule:accelerate.cost]。
#[test]
fn accelerate_cost_ignores_hand_cost_changes_and_extra_pp_only_when_armed() {
    let db = common::card_db();

    // 本体のコストを+1しても【アクセラレート】のコストは2のまま。
    let mut g = setup(&db, &Setup::new(&[INFERIOR_TOY], 2));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(1);
    let def = db.get(CardId::new(INFERIOR_TOY));
    assert_eq!(g.player(Seat::First).hand[0].raw_cost(def), 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, 0, "paid the accelerate cost 2");

    // 残りPP1では、エクストラPPのスイッチを入れるまでアクセラレートできない。
    let mut g = setup(&db, &Setup::new(&[INFERIOR_TOY], 1));
    common::player_mut(&mut g, Seat::First).extra_pp = true;
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    g.step(&db, Action::ArmExtraPp).unwrap();
    assert!(g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 0, "paid 1 PP and the extra PP");
    assert!(!me.extra_pp, "the extra PP was spent");
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(INFERIOR_TOY));
}

/// 《文面:10844122》
///
/// 《文面:10901112》
///
/// アクセラレートのコストを払い、PP最大値の上昇と2ダメージが働く。
#[test]
fn lumiore_raises_max_pp_and_jailer_damages_at_accelerate() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[LUMIORE], 3));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.max_pp, me.pp), (4, 0));

    let mut g = setup(&db, &Setup::new(&[JAILER], 1));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 5, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
    assert!(g.player(Seat::First).board.is_empty());
}

/// 残りPPが5以上なら(card:10672110) は【アクセラレート】できない 《FAQ:y9jxauh4t9》。
/// 場が埋まっていればフォロワーとしてもプレイできない。
#[test]
fn clumsy_puppet_cannot_be_accelerated_with_enough_pp() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[CLUMSY_PUPPET], 5));
    common::player_mut(&mut g, Seat::First).board = (0..5)
        .map(|i| unit(600 + i, common::QUICKBLADER, 1, 1, 0))
        .collect();
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
}
