//! 【連携】を条件にするカード。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10721310)：3ダメージ。攻撃できない付与は【連携_10】のときだけ（プレイした時点で数える）。
#[test]
fn higa_no_chouritsu_grants_only_at_rally_10() {
    let db = card_db();
    for (rally, granted) in [(9, false), (10, true)] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.tally.followers_entered = rally;
        p1.hand = vec![common::make_hand_card(100, HIGA_NO_CHOURITSU)];
        common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            3,
            5,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        )];
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let target = &game.player(Seat::Second).board[0];
        assert_eq!(target.life, 2, "rally {rally}");
        assert_eq!(
            target.keywords.contains(Keywords::CANNOT_ATTACK),
            granted,
            "rally {rally}"
        );
    }
}

// プレイしたフォロワー・効果で場に出たフォロワーは【連携】の数に入り、アミュレットは入らない [rule:rally.count]。
// 場の上限で出られなかったフォロワーも入らない [rule:rally.overflow-not-counted]。
#[test]
fn rally_counter_tracks_played_and_summoned_followers_not_amulets_or_overflow() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![
        common::make_hand_card(100, QUICKBLADER),
        common::make_hand_card(101, CROWN),
        common::make_hand_card(102, REINFORCEMENTS),
        common::make_hand_card(103, REINFORCEMENTS),
    ];
    assert_eq!(game.player(Seat::First).tally.followers_entered, 0);

    // プレイしたフォロワーは1増える。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.followers_entered, 1);

    // アミュレットでは増えない。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.followers_entered, 1);

    // (card:10522310) の【エンハンス_4】は(card:90021110) を最大4体出す。場には3体まで入り（2 + 3 = 5）、4体目はあふれる。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 5);
    assert_eq!(game.player(Seat::First).tally.followers_entered, 4);

    // 場が満杯なので、もう1枚の(card:10522310) は(card:90021110) を出さない。
    common::player_mut(&mut game, Seat::First).pp = 10;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.followers_entered, 4);
}

#[test]
fn silent_draw_damages_one_or_all_at_rally_10() {
    let db = card_db();
    for (rally, expected_lives) in [(9, vec![2, 5]), (10, vec![3])] {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.tally.followers_entered = rally;
        p1.board = vec![
            follower(1, QUICKBLADER, 1, 2),
            follower(2, QUICKBLADER, 1, 2),
        ];
        p1.hand = vec![common::make_hand_card(100, SILENT_DRAW)];
        common::player_mut(&mut game, Seat::Second).board = vec![
            follower(200, QUICKBLADER, 1, 8),
            follower(201, QUICKBLADER, 1, 5),
        ];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
        let lives: Vec<i32> = game
            .player(Seat::Second)
            .board
            .iter()
            .map(|u| u.life)
            .collect();
        assert_eq!(lives, expected_lives, "rally {rally}");
    }
}

/// フォロワー自身の【ファンファーレ】と【連携】の数には、そのフォロワー自身を含めない [rule:rally.not-self]。
/// 連携19でプレイしても超進化しない 《カードQ&A:10224110》 《FAQ:7t33ctn0hv_0》。
#[test]
fn silent_gildaria_does_not_count_itself_super_evolves_at_rally_twenty_and_triggers_on_other_followers()
 {
    let db = card_db();

    // 連携19では自身を数えないので、超進化しない。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.tally.followers_entered = 19;
    p1.hand = vec![common::make_hand_card(100, SILENT_GILDARIA)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.tally.followers_entered, 20);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].evolution, Evolution::None);

    // 連携20：超進化し、【突進】を持つ(card:90021120) 2体を出し、出た(card:90021120) ごとに相手のフォロワーすべてへ1ダメージ。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.tally.followers_entered = 20;
    p1.hand = vec![
        common::make_hand_card(100, SILENT_GILDARIA),
        common::make_hand_card(101, QUICKBLADER),
    ];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(200, QUICKBLADER, 1, 5)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.tally.followers_entered, 23);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[0].evolution, Evolution::SuperEvolved);
    assert_eq!(me.board[0].atk, 7);
    assert_eq!(me.board[0].life, 7);
    for u in &me.board[1..] {
        assert_eq!(u.card, CardId::new(STEEL_KNIGHT));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
    assert_eq!(game.player(Seat::Second).board[0].life, 3);

    // もう1体フォロワーをプレイすると、このカードの相手フォロワー全体への1ダメージがまた働く。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 2);
}

#[test]
fn harmony_gildaria_gains_crest_evolves_and_grants_rush_on_own_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.tally.followers_entered = 20;
    p1.hand = vec![common::make_hand_card(100, HARMONY_GILDARIA)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.tally.followers_entered, 23);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(GILDARIA_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(1));
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[0].evolution, Evolution::Evolved);
    for u in &me.board[1..] {
        assert_eq!(u.card, CardId::new(STEEL_KNIGHT));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
    // 出た(card:90021120) 2体それぞれについてクレストが働き、相手のリーダーへ1点ずつ。
    // プレイしたカード自身の能力で得たクレストは、そのカード自身のプレイには働かず、後に出たカードから働く [rule:play.held-at-play]。
    assert_eq!(game.player(Seat::Second).life, 18);
}

// 同じファンファーレの前半で場に出したフォロワーも、プレイした時点の数で判定する [rule:rally.snapshot-at-play]。
#[test]
fn bunny_and_baron_summons_copy_deals_4_at_rally_twenty_and_desperado_shot_hits_twice() {
    let db = card_db();

    // 連携19：プレイしたカードと、そのプレイで場に出るコピーは数えないので、リーダーにダメージなし。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.tally.followers_entered = 19;
    p1.hand = vec![common::make_hand_card(100, BUNNY_BARON)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).tally.followers_entered, 21);
    assert_eq!(game.player(Seat::First).board.len(), 2);
    assert_eq!(game.player(Seat::Second).life, 20);

    // プレイした時点の連携が20なら、相手のリーダーへ4点。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.pp = 6;
    p1.ep = 2;
    p1.tally.followers_entered = 20;
    p1.hand = vec![common::make_hand_card(100, BUNNY_BARON)];
    common::player_mut(&mut game, Seat::Second).board = vec![
        follower(200, QUICKBLADER, 1, 4),
        follower(201, QUICKBLADER, 1, 4),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.tally.followers_entered, 22);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[0].card, CardId::new(BUNNY_BARON));
    assert_eq!(me.board[1].card, CardId::new(BUNNY_BARON));
    assert_eq!(game.player(Seat::Second).life, 16);

    // (card:10824110) を進化：(card:90024330) を手札に加える。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(DESPERADO_SHOT)
    );

    // (card:90024330) はランダムな相手フォロワーに4ダメージを2回与え、体力4の2体を倒す。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::Second).board.is_empty());
}
