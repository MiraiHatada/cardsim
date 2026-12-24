//! リーダーやフォロワーを回復する効果。

use super::*;
use crate::common;
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{Ability, CardDef, Effect, Evolution, Trigger};

#[test]
fn ordinance_member_evolves_on_zero_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &[HEALING_SISTER], 6);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 20;
    me.board = vec![unit(600, ORDINANCE_MEMBER, 2, 2)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.life, 20);
    assert_eq!(
        me.board[0].evolution,
        Evolution::Evolved,
        "ordinance member evolved"
    );
}

/// 《文面:10164130》
///
/// 3回復と、進化で3ダメージ。
#[test]
fn sarefa_heals_and_evolve_damages_all() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164130], 5);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 18);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 2-life follower is destroyed");
    assert_eq!(opp.board[0].life, 2);
}

/// 手札の(card:10262310) をプレイして自分の場の0番のフォロワーを+0/+1する。
fn guard_the_first_follower(db: &CardDb, g: &mut Game) {
    g.step(db, Action::Play { hand: 0 }).unwrap();
    g.step(db, Action::Choose(Pick::Ally(0))).unwrap();
}

/// 《文面:10361120》
///
/// 自分のターンに2回+されても回復は1回。次の自分のターンにはまた回復する [rule:crest.once-per-own-turn]。
#[test]
fn saint_paladin_member_heals_once_in_each_of_its_own_turns() {
    let db = common::card_db();
    let mut g = setup(&db, &[10361120, 10262310, 10262310, 10262310], 10);
    common::player_mut(&mut g, Seat::First).life = 15;

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    guard_the_first_follower(&db, &mut g);
    guard_the_first_follower(&db, &mut g);
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 4, "buffed twice");
    assert_eq!(me.life, 16, "only the first buff of the turn heals");

    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    guard_the_first_follower(&db, &mut g);
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 5);
    assert_eq!(me.life, 17, "heals again in its own next turn");
}

/// 《文面:10361120》
///
/// 自分のターンに1度も回復していなくても、相手のターンに+されたときは回復しない [rule:crest.once-per-own-turn]。
#[test]
fn saint_paladin_member_does_not_heal_in_the_enemy_turn() {
    let mut db = common::card_db();
    // 相手のターン中に+するため、自分のほかのフォロワーを+0/+1する【ラストワード】を持たせる。
    db.get_mut(CardId::new(QUICKBLADER)).unwrap().abilities = vec![Ability::new(
        Trigger::last_words(),
        Effect::Buff(EffectTarget::OtherAllyFollowers, 0, 1),
    )];
    let mut g = setup(&db, &[], 10);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![
        unit(600, 10361120, 2, 2),
        unit_with_keywords(601, QUICKBLADER, 1, 1, Keywords::WARD),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];

    g.step(&db, Action::EndTurn).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(1),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 3, "buffed in the enemy's turn");
    assert_eq!(me.life, 15, "no heal in the enemy's turn");
}
/// 《文面:10361120》
///
/// 第10弾環境では同じターンに2回+されると2回復する。
#[test]
fn saint_paladin_member_of_the_tenth_environment_heals_every_time_it_is_buffed() {
    let mut db = common::card_db();
    cardsim_cards::install_at(&mut db, &[cardsim_cards::PATCH_11_0]).expect("the old version");
    let mut g = setup(&db, &[10361120, 10262310, 10262310], 10);
    common::player_mut(&mut g, Seat::First).life = 15;

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    guard_the_first_follower(&db, &mut g);
    guard_the_first_follower(&db, &mut g);
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 4, "buffed twice");
    assert_eq!(me.life, 17, "each buff heals");
}

// (card:11161310) はリーダーを1回復し、【エンハンス_3】なら2枚引く。
#[test]
fn blessing_of_the_fount_heals_and_draws_when_enhanced() {
    let db = common::card_db();
    for (pp, drawn) in [(2, 0), (3, 2)] {
        let mut g = setup(&db, &[FOUNT], pp);
        common::player_mut(&mut g, Seat::First).life = 10;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(g.player(Seat::First).life, 11, "PP {pp}");
        assert_eq!(g.player(Seat::First).hand.len(), drawn, "PP {pp}");
    }
}

// (card:11162110) は自分のリーダーが回復したとき、相手のフォロワー1枚に3ダメージ。出したときの回復にも働く。
#[test]
fn crafty_merchant_damages_a_follower_on_each_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &[CRAFTY_MERCHANT, FOUNT], 5);
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 1, 10)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 4);
    assert_eq!(g.player(Seat::First).life, 12);
}

// 最初の回復で(card:90064220) が働き、(card:10361120) に+1/+1する。
// 団員の回復で祈祷がもう一度働くが、団員の回復は1ターンに1回なのでそこで止まる [rule:crest.once-per-own-turn]。
#[test]
fn elanas_prayer_with_the_holy_knight_member_stops_after_two_buffs() {
    let db = common::card_db();
    let mut g = setup(&db, &[FOUNT], 2);
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10361120),
        amulet(601, ELANAS_PRAYER, None),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (4, 4));
    assert_eq!(me.life, 12, "1 from the spell and 1 from the member");
    assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::First));
}

// (card:11162110) と(card:90064220) は相手のターン中の回復には反応しない。
// 味方フォロワーの【ラストワード】でリーダーを回復して確かめる。
#[test]
fn a_heal_on_the_opponent_turn_does_not_work_for_own_turn_watchers() {
    let mut db = common::card_db();
    let healer = CardId::new(999_990);
    db.insert(CardDef {
        id: healer,
        kind: CardKind::Follower,
        cost: 1,
        atk: 0,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::last_words(),
            Effect::Heal(EffectTarget::OwnLeader, 2.into()),
        )],
        ..Default::default()
    });
    let mut g = setup(&db, &[], 1);
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, CRAFTY_MERCHANT),
        amulet(601, ELANAS_PRAYER, None),
        board_card(&db, 602, healer.raw()),
    ];
    g.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit_with_keywords(950, QUICKBLADER, 1, 9, Keywords::STORM)];
    attack(&mut g, &db, 0, Target::Follower(2));
    let me = g.player(Seat::First);
    assert_eq!(me.life, 12, "the last words heal");
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3), "no buff");
    assert_eq!(g.player(Seat::Second).board[0].life, 9, "no damage");
}
