//! クレスト：リーダーが持つ能力。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::ViewEvent;

// (card:10124130)：ラストワードでクレストを残し、そのクレストのラストワードで場に戻る。
#[test]
fn kagemitsu_returns_from_its_crest() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 600, KAGEMITSU)];
    put_in_hand(&mut game, Seat::First, &[DISASTER_BREATH], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert!(me.board.is_empty());
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(KAGEMITSU_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));

    for _ in 0..4 {
        game.step(&db, Action::EndTurn).unwrap();
    }
    let me = game.player(Seat::First);
    assert!(me.leader_area.crests.is_empty());
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(KAGEMITSU));
}

/// (card:10124130) の【ラストワード】で、すでに(card:10124132) を持つときは2つ目を持たない《カードQ&A:10124130》 [rule:crest.no-duplicate]。
#[test]
fn kagemitsu_does_not_stack_a_second_crest() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 600, KAGEMITSU)];
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: common::test_id(800),
            card: CardId::new(KAGEMITSU_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    put_in_hand(&mut game, Seat::First, &[DISASTER_BREATH], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1, "no second crest");
    assert_eq!(me.leader_area.crests[0].card, CardId::new(KAGEMITSU_CREST));
}

#[test]
fn unkei_banishes_and_adds_a_coin() {
    let db = card_db();
    let mut game = common::init_game(&db);
    set_enemy_lives(&db, &mut game, &[5]);
    put_in_hand(&mut game, Seat::First, &[UNKEI], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.banished.len(), 1);
    assert_eq!(opp.cemetery, 0);
    assert_eq!(coins(&game), 1);
}

#[test]
fn unkei_super_evolve_gives_the_crest_that_adds_coins() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[UNKEI], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(coins(&game), 1, "no target: the coin still comes");
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 8;
    p1.sep = 2;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(UNKEI_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(coins(&game), 2, "crest adds a coin at turn end");
}

// (card:10622310)：強化でプレイするとクレストのカウントが4で始まる。
// 以後の強化プレイのたびに(card:10621110) を出す。
// クレストを与えたプレイ自身では出さない [rule:play.held-at-play]。
#[test]
fn march_crest_summons_on_enhanced_plays() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[MARCH, REIKINKA, REIKINKA], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(MARCH_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(4));
    assert!(me.board.is_empty(), "the giving play does not count");

    common::player_mut(&mut game, Seat::First).pp = 3;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::First).board.is_empty(), "not enhanced");
    common::player_mut(&mut game, Seat::First).pp = 5;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(VALIANT_SOLDIER));
}

/// 《文面:10324120》
#[test]
fn octrice_gains_its_crest_and_adds_loot_on_evolve() {
    let db = card_db();
    let mut game = hand_game(&db, &[10324120], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let crest = &game.player(Seat::First).leader_area.crests[0];
    assert_eq!((crest.card.raw(), crest.countdown), (10324122, Some(8)));

    let mut game = evolvable_game(&db, &[], 10);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 700, 10324120)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        hand_ids(&game, Seat::First),
        vec![common::GOLDEN_SWORD, common::GOLDEN_NECKLACE]
    );
}

/// 《文面:10324122》
/// 《文面:90024310》
#[test]
fn octrice_crest_counts_loot_and_leaves_the_afterglow() {
    let db = card_db();
    let mut game = hand_game(&db, &[common::GOLDEN_CUP], 10);
    let crest = cardsim_core::Crest {
        id: common::test_id(800),
        card: CardId::new(10324122),
        countdown: Some(1),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    };
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .crests
        .push(crest);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let afterglow = 90024310;
    assert!(game.player(Seat::First).leader_area.crests.is_empty());
    assert!(hand_ids(&game, Seat::First).contains(&afterglow));

    let mut game = hand_game(&db, &[afterglow], 10);
    set_enemy_lives(&db, &mut game, &[3]);
    let life = game.player(Seat::Second).life;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::Second).life, life - 1);
}

/// 《文面:10324122》
/// 《カードQ&A:10324120》財宝を2枚同時に融合しても-1。
#[test]
fn octrice_crest_counts_one_fusion_of_two_loot_cards_once() {
    let db = card_db();
    let mut game = hand_game(
        &db,
        &[
            RETURNING_SWORD_FLASH,
            common::GOLDEN_CUP,
            common::GOLDEN_SHOES,
        ],
        4,
    );
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: common::test_id(800),
            card: CardId::new(10324122),
            countdown: Some(8),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    game.step(&db, Action::Fuse { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    game.step(&db, Action::Choose(Pick::Hand(2))).unwrap();
    if game
        .legal_actions(&db)
        .contains(&Action::Choose(Pick::Done))
    {
        game.step(&db, Action::Choose(Pick::Done)).unwrap();
    }
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].countdown,
        Some(7)
    );
}

// 実機：【エンハンス】でプレイしたときのクレストの能力は、スペルをプレイしたときの場のカードの能力より先に処理する
// [rule:play.spell-played-order] [rule:crest.stage-order]。
// 場を海賊旗込みの5枚で埋めているので(card:10621110) は出てすぐ消滅し、その後に海賊旗が割れる。
// 《文面:10622310》
// 《文面:10622312》
// 《文面:90021210》
#[test]
fn the_march_crest_summons_before_the_pirate_flag_counts_down() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[MARCH, MARCH], 10);
    // 1枚目でクレストを持つ。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = common::player_mut(&mut game, Seat::First);
    let mut flag = card_unit(&db, 600, PIRATE_FLAG);
    flag.countdown = Some(1);
    me.board = vec![
        flag,
        follower(601, QUICKBLADER, 1, 1),
        follower(602, QUICKBLADER, 1, 1),
        follower(603, QUICKBLADER, 1, 1),
        follower(604, QUICKBLADER, 1, 1),
    ];
    me.pp = 3;

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the second march is played");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(format!("fired {}", card.raw())),
            ViewEvent::Destroyed { card, .. } => Some(format!("destroyed {}", card.raw())),
            ViewEvent::LeaderDamaged { seat, amount } => Some(format!("damaged {seat:?} {amount}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            format!("fired {MARCH_CREST}"),
            format!("fired {PIRATE_FLAG}"),
            format!("destroyed {PIRATE_FLAG}"),
            format!("fired {PIRATE_FLAG}"),
            "damaged Second 2".to_string(),
        ],
        "the crest summons the soldier first, then the flag counts down and breaks"
    );
    let me = game.player(Seat::First);
    assert!(
        me.board
            .iter()
            .all(|u| u.card != CardId::new(VALIANT_SOLDIER)),
        "the soldier cannot stay on the full board"
    );
    assert!(
        me.banished.contains(&CardId::new(VALIANT_SOLDIER)),
        "the soldier appears and is banished before the flag counts down"
    );
    assert!(
        me.board.iter().all(|u| u.card != CardId::new(PIRATE_FLAG)),
        "the flag breaks at 0"
    );
    assert_eq!(me.board.len(), 4);
    assert_eq!(game.player(Seat::Second).life, 18);
}

// 実機：場に(card:10022210) があり、(card:10622312) を持つ。
// (card:10622110) を【エンハンス_4】でプレイすると、自身が+2/+2を受けた。
// クレストで(card:10621110) が場に出た後、王冠の+1/+1が近衛兵、兵士の順に働いた [rule:play.enhance-played]。
#[test]
fn enhanced_guardsman_gets_the_crown_after_the_march_crest_summons() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[LOYAL_GUARDSMAN], 4);
    let mut crown = card_unit(&db, 600, CROWN);
    crown.countdown = Some(4);
    let me = common::player_mut(&mut game, Seat::First);
    me.board = vec![crown];
    me.leader_area.crests.push(cardsim_core::Crest {
        id: common::test_id(800),
        card: CardId::new(MARCH_CREST),
        countdown: Some(2),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    });

    let moments = game
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the guardsman is played");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![MARCH_CREST, CROWN, CROWN],
        "the crest summons the soldier, then the crown buffs the guardsman and the soldier"
    );
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[0].card, CardId::new(CROWN));
    assert_eq!(me.board[1].card, CardId::new(LOYAL_GUARDSMAN));
    assert_eq!((me.board[1].atk, me.board[1].life), (6, 6));
    assert_eq!(me.board[2].card, CardId::new(VALIANT_SOLDIER));
    assert_eq!((me.board[2].atk, me.board[2].life), (3, 3));
}

// 「プレイしたとき」の段は、プレイしたカードの能力で破壊されたカードの【ラストワード】より先 [rule:play.stage]。
// 実機：(card:10622312) を持ち、(card:10623110) を【エンハンス_6】でプレイした。
// 相手の(card:10702110) を破壊すると、(card:10621110) が出た後に相手が1枚引いた。
#[test]
fn the_march_crest_summons_before_the_destroyed_followers_last_words() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[FIERCE_TACTICIAN], 6);
    common::player_mut(&mut game, Seat::First)
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: common::test_id(800),
            card: CardId::new(MARCH_CREST),
            countdown: Some(2),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    enemy_followers_of(&db, &mut game, GODS_REPORTER, 1);

    game.step(&db, Action::Play { hand: 0 })
        .expect("the tactician is played");
    let moments = game
        .step_recording(&db, Action::Choose(Pick::Enemy(0)))
        .expect("the reporter is chosen");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![MARCH_CREST, GODS_REPORTER],
        "the crest summons the soldier before the enemy draws"
    );
}

// 《文面:11124120》
//
// 《文面:11124122》
#[test]
fn twilight_gift_crest_grows_with_snowmen_and_hits_by_its_count() {
    let db = card_db();
    let countdown = |game: &Game| {
        game.player(Seat::First)
            .leader_area
            .crests
            .first()
            .and_then(|c| c.countdown)
    };

    let mut game = evolvable_game(&db, &[11124120], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::BANE)
    );
    assert_eq!(countdown(&game), None, "no crest without enhance");

    let mut game = evolvable_game(&db, &[11124120], 4);
    set_enemy_lives(&db, &mut game, &[9]);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(countdown(&game), Some(2));
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board[1].card.raw(), 90001120);
    assert_eq!(countdown(&game), Some(3));

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 6);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(countdown(&game), Some(2));
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 4);
}
