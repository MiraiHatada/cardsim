//! 【ネクロマンス】とフォロワーを場に出す効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Evolution, Keywords, Pick, Seat};

#[test]
fn lesser_mummy_gains_storm_when_necromancy_is_paid() {
    let db = common::card_db();

    // 墓場が3枚では【ネクロマンス_4】が働かず、疾走を持たず、墓場も減らない。
    let mut g = setup(&db, &[LESSER_MUMMY], 2);
    common::player_mut(&mut g, Seat::First).cemetery = 3;
    assert_eq!(g.player(Seat::First).cemetery, 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert!(!me.board[0].keywords.contains(Keywords::STORM));
    assert_eq!(me.cemetery, 3);

    // 墓場が4枚なら【ネクロマンス_4】が働き、疾走を得て墓場が4枚減る。
    let mut g = setup(&db, &[LESSER_MUMMY], 2);
    common::player_mut(&mut g, Seat::First).cemetery = 4;
    assert_eq!(g.player(Seat::First).cemetery, 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert!(me.board[0].keywords.contains(Keywords::STORM));
    assert_eq!(me.cemetery, 0, "necromancy 4");
}

#[test]
fn night_song_live_necromancy_deals_damage_to_the_enemy_leader() {
    let db = common::card_db();

    // 墓場が5枚では【ネクロマンス_6】は働かない。解決後にスペル自身が墓場へ行き、墓場は6枚。
    let mut g = setup(&db, &[NIGHT_SONG_LIVE], 3);
    common::player_mut(&mut g, Seat::First).cemetery = 5;
    assert_eq!(g.player(Seat::Second).life, 20);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 6);
    assert_eq!(g.player(Seat::Second).life, 20);

    // 墓場が6枚なら【ネクロマンス_6】が働き、相手リーダーに2ダメージ。
    let mut g = setup(&db, &[NIGHT_SONG_LIVE], 3);
    common::player_mut(&mut g, Seat::First).cemetery = 6;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 1); // 6 + 1（スペル）- 6 = 1
    assert_eq!(g.player(Seat::Second).life, 18);
}

#[test]
fn strongest_charm_copies_the_damaged_follower_with_its_life() {
    let db = common::card_db();

    let mut g = setup(&db, &[STRONGEST_CHARM], 7);
    let mut victim = unit(700, QUICKBLADER, 3, 5);
    victim.life = 2; // ダメージを受けている状態
    common::player_mut(&mut g, Seat::Second).board = vec![victim];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    // 相手の場から消滅し、ダメージを受けた後の体力のままコピーが自分の場に出る。
    assert!(g.player(Seat::Second).board.is_empty());
    assert!(
        g.player(Seat::Second)
            .banished
            .contains(&CardId::new(QUICKBLADER))
    );
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(QUICKBLADER));
    assert_eq!(me.board[0].life, 2);
}

/// 《文面:10151110》
/// 出した(card:90051120) は疾走を得て、自分のリーダーが1ダメージを受ける。
#[test]
fn eraral_bat_enters_with_storm_and_leader_takes_damage() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151110], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the played follower and the token");
    assert_eq!(me.board[1].card, CardId::new(BAT));
    assert!(
        me.board[1].keywords.contains(Keywords::STORM),
        "the token has storm"
    );
    assert_eq!(me.life, 19, "the leader takes 1 damage");
}

/// 《文面:10153120》
/// 墓場が4枚あれば2回で合計4ダメージ。ファンファーレの+2で4枚に届く場合も働く。
#[test]
fn ortros_cemetery_then_necromancy_twice() {
    let db = common::card_db();

    let mut g = setup(&db, &[10153120], 2);
    common::player_mut(&mut g, Seat::First).cemetery = 4;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 20)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).cemetery,
        6,
        "4 in the cemetery plus 2 from the fanfare"
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).cemetery, 2, "necromancy 4");
    assert_eq!(g.player(Seat::Second).board[0].life, 16, "2 damage twice");

    let mut g = setup(&db, &[10153120], 2);
    common::player_mut(&mut g, Seat::First).cemetery = 2;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 20)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    // ファンファーレの+2で墓場はちょうど4になり、ネクロマンスは働く。4枚使う。
    assert_eq!(g.player(Seat::Second).board[0].life, 16);
    assert_eq!(g.player(Seat::First).cemetery, 0, "necromancy 4");
}

/// 《文面:10153130》
/// 墓場が8枚なら進化し、出た(card:90051130) が死者として【必殺】を持つ。
#[test]
fn mukan_necromancy_evolves_and_buffs_entering_undead() {
    let db = common::card_db();

    let mut g = setup(&db, &[10153130], 4);
    common::player_mut(&mut g, Seat::First).cemetery = 8;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 0, "necromancy 8");
    assert_eq!(me.board[0].evolution, Evolution::Evolved, "this evolves");
    assert_eq!(me.board.len(), 2, "the evolution summons one token");
    assert_eq!(me.board[1].card, CardId::new(GHOST));
    assert!(
        me.board[1].keywords.contains(Keywords::BANE),
        "the undead follower gains bane on entering"
    );

    // 墓場が7枚では進化しない。
    let mut g = setup(&db, &[10153130], 4);
    common::player_mut(&mut g, Seat::First).cemetery = 7;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 7);
    assert_eq!(me.board[0].evolution, Evolution::None);
    assert_eq!(me.board.len(), 1);
}

/// 《文面:10154110》
/// 2匹出て、墓場が6枚なら両方とも+2/+0される。
#[test]
fn cerberus_summons_dogs_and_buffs_with_necromancy() {
    let db = common::card_db();
    let mut g = setup(&db, &[10154110], 8);
    common::player_mut(&mut g, Seat::First).cemetery = 6;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    let cards: Vec<u32> = me.board.iter().map(|u| u.card.raw()).collect();
    assert_eq!(
        cards,
        vec![10154110, MIMI, COCO],
        "summoned in the stated order"
    );
    assert_eq!(me.cemetery, 0, "necromancy 6");
    assert_eq!(
        (me.board[1].atk, me.board[1].life),
        (4, 1),
        "the 2/1 token gains +2/+0"
    );
    assert_eq!(
        (me.board[2].atk, me.board[2].life),
        (3, 2),
        "the 1/2 token gains +2/+0"
    );
    assert_eq!(me.board[0].atk, 6, "this follower is not one of the others");

    // 超進化では【リアニメイト_1】が2回働く。
    common::player_mut(&mut g, Seat::First).destroyed_followers =
        vec![CardId::new(QUICKBLADER), CardId::new(QUICKBLADER)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5, "two followers are reanimated");
}

/// 《文面:10252120》
/// (card:90051140) が2枚出る。
#[test]
fn corpse_soldier_summons_two_zombies() {
    let db = common::card_db();
    let mut g = setup(&db, &[10252120], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(
        me.board[1..]
            .iter()
            .all(|u| u.card == CardId::new(PUTRID_ZOMBIE))
    );
}

/// 《文面:10252310》
/// (card:90051120) が2枚出る。
#[test]
fn bat_taming_summons_two_bats() {
    let db = common::card_db();
    let mut g = setup(&db, &[10252310], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(me.board.iter().all(|u| u.card == CardId::new(BAT)));
}

/// 《文面:90054310》
/// 2枚出て、どちらも【突進】を持つ。
#[test]
fn scream_spread_summons_two_with_rush() {
    let db = common::card_db();
    let mut g = setup(&db, &[SCREAM_SPREAD], 0);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(me.board.iter().all(|u| u.card == CardId::new(LULUNAI)));
    assert!(me.board.iter().all(|u| u.keywords.contains(Keywords::RUSH)));
}

/// 《文面:11053110》
///
/// 【ファンファーレ】は【必殺】持ちの(card:90051130) を出す。
#[test]
fn grave_nurse_fanfare_summons_a_bane_ghost() {
    let db = common::card_db();
    let mut g = setup(&db, &[11053110], 7);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    let ghost = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(GHOST))
        .expect("the fanfare ghost");
    assert!(
        ghost.keywords.contains(Keywords::BANE),
        "the ghost has bane"
    );
}

/// 《文面:11052310》
#[test]
fn last_will_hearing_summons_and_adds_evidence() {
    let db = common::card_db();
    let mut g = setup(&db, &[11052310], 1);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(CLUE));
    assert_eq!(me.board[0].sigils, 1, "evidence 1");
    assert_eq!(hand_ids(&g, Seat::First), vec![CLUE]);
}
