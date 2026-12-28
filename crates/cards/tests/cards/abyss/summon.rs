//! 【ネクロマンス】とフォロワーを場に出す効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Evolution, Keywords, Pick, Seat};

// 墓場が指定の値に達していれば、その分の墓場を消費して能力が働く [rule:necromance.spend]。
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

// スペル自身は解決後に墓場へ送られるので、プレイ時の墓場枚数で判定する [rule:necromance.spell-self]。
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

// コピーは進化の状態を引き継ぎ、そのターンに場に出たフォロワーとして扱う [rule:copy.keeps-evolution] [rule:copy.enchantment]。
#[test]
fn strongest_charm_copy_keeps_evolution_and_is_a_new_follower() {
    let db = common::card_db();

    // 未進化のコピーは場に出たターンには攻撃できない。
    let mut g = setup(&db, &[STRONGEST_CHARM], 7);
    let victim = unit(700, OLIVIE, 4, 4);
    common::player_mut(&mut g, Seat::Second).board = vec![victim];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let copy = &g.player(Seat::First).board[0];
    assert_eq!(copy.entered_turn, g.turn, "treated as entered this turn");
    assert_eq!(copy.evolution, Evolution::None);
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "an unevolved copy has no rush or storm"
    );

    // コピー元が進化済みなら、その状態を引き継ぎ、場に出たターンにもフォロワーを攻撃できる。
    let mut g = setup(&db, &[STRONGEST_CHARM], 7);
    let mut victim = unit(700, OLIVIE, 6, 6);
    victim.max_life = 6;
    victim.evolution = Evolution::Evolved;
    common::player_mut(&mut g, Seat::Second).board = vec![victim, unit(701, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let copy = &g.player(Seat::First).board[0];
    assert_eq!(copy.evolution, Evolution::Evolved, "evolution is copied");
    assert_eq!(copy.entered_turn, g.turn);
    let legal = g.legal_actions(&db);
    assert!(
        legal.contains(&Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        }),
        "an evolved copy can attack a follower this turn"
    );
    assert!(
        !legal.contains(&Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        }),
        "it cannot attack the leader this turn"
    );

    // 場が埋まっていれば、コピーは出た直後に消滅する。
    let mut g = setup(&db, &[STRONGEST_CHARM], 7);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, OLIVIE, 4, 4)];
    common::player_mut(&mut g, Seat::First).board =
        (0..5).map(|i| unit(600 + i, QUICKBLADER, 1, 1)).collect();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 5, "no room for the copy");
    assert_eq!(me.banished, vec![CardId::new(OLIVIE)]);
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
/// 墓場が8枚なら進化し、場に出た死者フォロワーの(card:90051130) が【必殺】を得る [rule:play.tribe-enters]。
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
    common::player_mut(&mut g, Seat::First)
        .tally
        .destroyed_followers = vec![CardId::new(QUICKBLADER), CardId::new(QUICKBLADER)];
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

/// 《文面:10851130》
///
/// 自分のリーダーの体力が相手より大きいときだけ働き、同点では働かない [rule:cond.leader-life-greater]。
#[test]
fn bunny_devil_summons_bats_only_when_own_life_is_greater() {
    let db = common::card_db();
    for (own, enemy, bats) in [(20, 19, 2), (20, 20, 0), (18, 20, 0)] {
        let mut g = setup(&db, &[10851130], 2);
        common::player_mut(&mut g, Seat::First).life = own;
        common::player_mut(&mut g, Seat::Second).life = enemy;
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let board = &g.player(Seat::First).board;
        assert_eq!(board.len(), 1 + bats, "own {own}, enemy {enemy}");
        assert!(board[1..].iter().all(|u| u.card == CardId::new(BAT)));
    }
}

// (card:11153310) が出すのは(card:90001130)。
// そのターンに自分のリーダーへのダメージがあれば(card:90001140) に替わる。
#[test]
fn hellhounds_snow_day_swaps_the_token_after_own_leader_damage() {
    let db = common::card_db();
    let mut g = setup(&db, &[SNOW_DAY], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board: Vec<CardId> = g.player(Seat::First).board.iter().map(|u| u.card).collect();
    assert_eq!(board, vec![CardId::new(SNOW_KNIGHT)]);

    let mut g = setup(&db, &[SPIDERESS, SNOW_DAY], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board: Vec<CardId> = g.player(Seat::First).board.iter().map(|u| u.card).collect();
    assert_eq!(
        board,
        vec![CardId::new(SPIDERESS), CardId::new(WILD_SNOWMAN)]
    );
}

// (card:11152120) の【進化時】は(card:11161120) を出す。
#[test]
fn almina_evolve_summons_the_reindeer() {
    let db = common::card_db();
    let mut g = setup(&db, &[ALMINA], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let reindeer = &g.player(Seat::First).board[1];
    assert_eq!(reindeer.card, CardId::new(11161120));
    assert_eq!((reindeer.atk, reindeer.life), (2, 4));
    assert!(reindeer.keywords.contains(Keywords::RUSH));
}

/// 相手の場にフォロワーがいなくても【進化時】のネクロマンスは働き、墓場を4消費する 《カードQ&A:10153120》。
#[test]
fn ortros_consumes_the_cemetery_without_enemy_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, 10153120, 2, 2)];
    common::player_mut(&mut g, Seat::First).cemetery = 4;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).cemetery, 0);
    assert_eq!(g.player(Seat::Second).life, 20);
}
