//! 指定した手が合法かを判定する `Game::is_legal` のテスト。

use crate::common::*;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    ACTION_SPACE, Ability, Action, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Effect,
    Evolution, FusionFilter, Game, Keywords, Outcome, Phase, Pick, Player, Seat, Target, Trigger,
};

const PICK_AND_BUFF: u32 = 100;
/// 1PPで【アクト】できるアミュレット。
const ENGAGER: u32 = 101;
/// カード3を素材に【融合】できるフォロワー。
const FUSER: u32 = 102;

fn attack(attacker: usize, target: Target) -> Action {
    Action::Attack { attacker, target }
}

/// 先攻のターン。手札にコスト1のフォロワー1枚、自分の場に攻撃できるフォロワー2体、相手の場にフォロワー1体。
/// 進化・超進化・エクストラPPが使える。
fn table(db: &CardDb) -> Game {
    let mut game = build_game(db, [deck(1, 40), deck(1, 40)], 1);
    let unit = |id| make_unit(id, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0);
    let me = player_mut(&mut game, Seat::First);
    me.hand = vec![make_hand_card(1, 1)];
    me.board = vec![unit(101), unit(102)];
    (me.max_pp, me.pp) = (10, 10);
    (me.turns_taken, me.ep, me.sep) = (10, 2, 2);
    me.extra_pp = true;
    player_mut(&mut game, Seat::Second).board = vec![unit(201)];
    game
}

/// フォロワーとアミュレットが混在する場で合法手の種類と順序を確かめる。
/// 一覧と `is_legal` は判定条件を共有するので、一覧を手で書いた期待値と比べる。
#[test]
fn a_mixed_board_offers_exactly_these_actions_in_this_order() {
    let mut db = db();
    for card in [
        CardDef {
            id: CardId::new(ENGAGER),
            name: "engage: nothing".to_string(),
            kind: CardKind::Amulet,
            cost: 1,
            abilities: vec![Ability::new(Trigger::Engage(1), Effect::Seq(Vec::new()))],
            ..Default::default()
        },
        CardDef {
            id: CardId::new(FUSER),
            name: "fuses with card 3".to_string(),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            abilities: vec![
                Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                    ChoiceFilter::FusionMaterial(FusionFilter::Names(
                        CardId::new(3),
                        CardId::new(3),
                    )),
                    9,
                ),
            ],
            ..Default::default()
        },
    ] {
        db.insert(card);
    }
    let mut game = table(&db);
    let amulet = |id, card| make_unit(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    let me = player_mut(&mut game, Seat::First);
    me.hand.push(make_hand_card(2, FUSER));
    me.board.insert(1, amulet(103, ENGAGER));
    // 進化済みで、このターンに攻撃したフォロワー。
    me.board[2].evolution = Evolution::Evolved;
    me.board[2].attacks = 1;
    let enemy = &mut player_mut(&mut game, Seat::Second).board;
    enemy.insert(0, amulet(202, 9));
    enemy.push(make_unit(
        203,
        1,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        0,
    ));

    let evolve = Action::Evolve { unit: 0 };
    let super_evolve = Action::SuperEvolve { unit: 0 };
    let all = vec![
        Action::Play { hand: 0 },
        Action::Play { hand: 1 },
        attack(0, Target::Leader),
        attack(0, Target::Follower(1)),
        attack(0, Target::Follower(2)),
        evolve,
        super_evolve,
        Action::Engage { unit: 1 },
        Action::ArmExtraPp,
        Action::EndTurn,
    ];
    assert_eq!(game.legal_actions(&db), all);

    let without = |gone: Action| -> Vec<Action> {
        all.iter()
            .copied()
            .filter(|&action| action != gone)
            .collect()
    };
    let changed = |change: fn(&mut Player)| {
        let mut game = game.clone();
        change(player_mut(&mut game, Seat::First));
        game.legal_actions(&db)
    };
    assert_eq!(changed(|me| me.ep = 0), without(evolve));
    assert_eq!(changed(|me| me.sep = 0), without(super_evolve));
    assert_eq!(
        changed(|me| me.extra_pp_armed = true),
        without(Action::ArmExtraPp)
    );
    // 素材が手札に入ると【融合】できる。
    let fused = changed(|me| me.hand.push(make_hand_card(3, 3)));
    assert_eq!(
        fused[2..4],
        [Action::Play { hand: 2 }, Action::Fuse { hand: 1 }]
    );
    assert_eq!(fused.len(), all.len() + 2);
}

/// ビットマスクや添え字に型の最大値を指定した行動。
fn far_outside() -> Vec<Action> {
    let n = usize::MAX;
    vec![
        Action::Mulligan { swap: u8::MAX },
        Action::Play { hand: n },
        Action::Fuse { hand: n },
        attack(n, Target::Leader),
        attack(n, Target::Follower(n)),
        attack(0, Target::Follower(n)),
        Action::Evolve { unit: n },
        Action::SuperEvolve { unit: n },
        Action::Engage { unit: n },
        Action::Choose(Pick::Enemy(n)),
        Action::Choose(Pick::Ally(n)),
        Action::Choose(Pick::Hand(n)),
        Action::Choose(Pick::Mode(n)),
    ]
}

/// 行動空間の範囲外の手は、行動番号が合法手と重なっても拒否する。
#[test]
fn values_outside_the_action_space_are_refused() {
    let db = db();
    let game = table(&db);
    for (outside, legal) in [
        (Action::Play { hand: 9 }, attack(0, Target::Leader)),
        (attack(0, Target::Follower(5)), attack(1, Target::Leader)),
        (Action::Evolve { unit: 5 }, Action::SuperEvolve { unit: 0 }),
        (Action::SuperEvolve { unit: 5 }, Action::ArmExtraPp),
        (Action::Choose(Pick::Hand(9)), Action::EndTurn),
    ] {
        assert_eq!(outside.index(), legal.index(), "{outside:?}");
        assert!(game.is_legal(&db, legal), "{legal:?}");
        assert!(!game.is_legal(&db, outside), "{outside:?}");
        assert!(game.clone().step(&db, outside).is_err(), "{outside:?}");
    }
    for action in far_outside() {
        assert!(!game.is_legal(&db, action), "{action:?}");
    }
}

/// マリガンでは手札4枚に対応する下位4ビットだけを使える。ほかの段階の手は拒否する。
#[test]
fn a_mulligan_takes_only_the_bits_of_its_hand() {
    let db = db();
    let game = Game::new(&db, [deck(1, 40), deck(1, 40)], 1).expect("valid decks");
    assert!(game.is_legal(&db, Action::Mulligan { swap: 15 }));
    for swap in [16, 31, u8::MAX] {
        assert!(!game.is_legal(&db, Action::Mulligan { swap }), "{swap}");
    }
    assert!(!game.is_legal(&db, Action::EndTurn));
    assert!(!game.is_legal(&db, Action::Play { hand: 0 }));
}

/// 対象の選択中は現在の枠の候補だけを選べる。【融合】の素材を選ぶときと違い、途中で選択を終えられない。
#[test]
fn a_choice_takes_only_the_candidates_of_the_open_slot() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(PICK_AND_BUFF),
        name: "pick and buff".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(Trigger::Spell, Effect::Buff(EffectTarget::Chosen(0), 1, 1))
                .choose(ChoiceFilter::AllyFollower, 1),
        ],
        ..Default::default()
    });
    let mut game = table(&db);
    player_mut(&mut game, Seat::First).hand =
        vec![make_hand_card(1, PICK_AND_BUFF), make_hand_card(2, 1)];
    game.step(&db, Action::Play { hand: 0 })
        .expect("the spell starts a choice");
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert!(game.is_legal(&db, Action::Choose(Pick::Ally(0))));
    assert!(game.is_legal(&db, Action::Choose(Pick::Ally(1))));
    for action in [
        Action::Choose(Pick::Done),
        Action::Choose(Pick::Hand(0)),
        Action::Choose(Pick::Enemy(0)),
        // 行動番号はそれぞれ `Ally(0)`、`Hand(0)` と重なる。
        Action::Choose(Pick::Enemy(5)),
        Action::Choose(Pick::Ally(5)),
        Action::Play { hand: 0 },
        Action::EndTurn,
    ] {
        assert!(!game.is_legal(&db, action), "{action:?}");
    }
    for action in far_outside() {
        assert!(!game.is_legal(&db, action), "{action:?}");
    }
}

#[test]
fn nothing_is_legal_after_the_game_is_over() {
    let db = db();
    let mut game = table(&db);
    game.phase = Phase::Over(Outcome::Draw);
    for i in 0..ACTION_SPACE {
        let action = Action::from_index(i).expect("inside the action space");
        assert!(!game.is_legal(&db, action), "{action:?}");
    }
}
