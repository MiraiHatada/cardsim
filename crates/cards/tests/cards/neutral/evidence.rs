//! (card:90001210) を加える第10弾の天使と、(card:11004112)、(card:11002210)。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, Keywords, Phase, Pick, Seat};

/// 《文面:11001110》
#[test]
fn angel_of_love_exias_adds_evidence_and_can_rush() {
    let db = card_db();
    let mut game = setup(&db, &[EXIAS], 2);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 1), "printed 2/1");
    assert!(me.board[0].keywords.contains(Keywords::RUSH), "rush");
    assert_eq!(hand_ids(&game, Seat::First), vec![DIVINE_EVIDENCE]);

    // 【突進】: 出たターンでも相手のフォロワーを攻撃できる。
    assert!(
        game.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "rush attacks a follower on the turn it is played"
    );
}

/// 《文面:11002110》
#[test]
fn angel_of_faith_dunames_damages_a_follower_and_adds_evidence_on_play_and_evolve() {
    let db = card_db();

    let mut game = setup(&db, &[DUNAMES], 3);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3, "2 damage");
    assert_eq!(hand_ids(&game, Seat::First), vec![DIVINE_EVIDENCE]);

    // 【進化時】も同じ能力が働く。
    let mut game = setup(&db, &[], 0);
    common::player_mut(&mut game, Seat::First).board = vec![board_card(&db, 600, DUNAMES)];
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE)];
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (4, 4),
        "evolve gives +2/+2"
    );
    assert_eq!(game.player(Seat::Second).board[0].life, 3, "2 damage");
    assert_eq!(hand_ids(&game, Seat::First), vec![DIVINE_EVIDENCE]);
}

/// 《文面:11003110》
#[test]
fn angel_of_longing_curios_damages_all_enemy_followers_and_adds_two_evidence() {
    let db = card_db();
    let mut game = setup(&db, &[CURIOS], 5);
    enemy_followers(&db, &mut game, &[1, 3, 5]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 2, "the 1-life follower is destroyed");
    assert_eq!(
        (opp.board[0].life, opp.board[1].life),
        (1, 3),
        "2 damage to every enemy follower"
    );
    let me = game.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 5), "printed 2/5");
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
    assert_eq!(hand_ids(&game, Seat::First), vec![DIVINE_EVIDENCE; 2]);
}

/// 《文面:11004110》
#[test]
fn god_of_the_ideal_rezeal_deals_nine_and_gains_its_crest_on_super_evolve() {
    let db = card_db();
    let mut game = setup(&db, &[REZEAL], 9);
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 5, 12, Keywords::NONE)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3, "9 damage");

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (12, 12), "+3/+3");
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(
        me.leader_area.crests[0].card,
        CardId::new(REZEAL_CREST),
        "the crest"
    );
}

/// 《文面:11004112》
///
/// プレイしたフォロワーが解決前に場を離れた場合は何も与えない。次にプレイしたフォロワーには働く [rule:play.follower-played-gone]。
#[test]
fn rezeals_crest_handles_the_played_follower_leaving_the_board() {
    let db = common::db_with_leaving_follower();
    let mut game = setup(&db, &[common::LEAVING_FOLLOWER, QUICKBLADER], 2);
    hold_crest(&mut game, Seat::First, 800, REZEAL_CREST, None);

    let moments = game.step_recording(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        moments.iter().any(|m| matches!(
            m.event,
            cardsim_core::ViewEvent::AbilityFired { card, .. } if card == CardId::new(REZEAL_CREST)
        )),
        "the crest works even though the played follower left"
    );
    assert!(
        game.player(Seat::First).board.is_empty(),
        "the played follower returned to hand"
    );
    assert_eq!(hand_ids(&game, Seat::First).len(), 2);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let played = &game.player(Seat::First).board[0];
    assert_eq!(played.card, CardId::new(QUICKBLADER));
    assert_eq!(
        played.granted,
        vec![(CardId::new(REZEAL_CREST), 1)],
        "the next played follower gets the granted last word"
    );
    assert!(played.keywords.contains(Keywords::CANNOT_ATTACK));
}

/// 《文面:11004112》
#[test]
fn rezeals_crest_stops_the_played_follower_from_attacking_and_returns_it_on_death() {
    let db = card_db();
    let mut game = setup(&db, &[QUICKBLADER], 1);
    hold_crest(&mut game, Seat::First, 800, REZEAL_CREST, None);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let played = &game.player(Seat::First).board[0];
    assert!(
        played.keywords.contains(Keywords::CANNOT_ATTACK),
        "cannot attack"
    );
    assert_eq!(
        played.granted,
        vec![(CardId::new(REZEAL_CREST), 1)],
        "the same-named last word is granted"
    );
    assert!(
        !game
            .legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "no attack until end of turn"
    );

    // 相手のターンに破壊されると、【ラストワード】が同名のカードを自分の場に出す。
    common::player_mut(&mut game, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 5, 5, Keywords::NONE)];
    game.step(&db, Action::EndTurn).unwrap();
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1, "the same-named card is summoned");
    assert_eq!(me.board[0].card, CardId::new(QUICKBLADER));
    assert_eq!((me.board[0].atk, me.board[0].life), (1, 1));
}

/// (card:11004112) の「それ」は自分がプレイしたフォロワーを指し、先に場にいたフォロワーには働かない《カードQ&A:11004110》。
#[test]
fn rezeals_crest_applies_only_to_the_played_follower() {
    let db = card_db();
    let mut game = setup(&db, &[QUICKBLADER], 2);
    common::player_mut(&mut game, Seat::First).board =
        vec![unit(600, QUICKBLADER, 1, 1, Keywords::NONE)];
    hold_crest(&mut game, Seat::First, 800, REZEAL_CREST, None);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert!(
        !me.board[0].keywords.contains(Keywords::CANNOT_ATTACK),
        "the follower already on the board is not affected"
    );
    assert!(me.board[0].granted.is_empty());
    assert!(me.board[1].keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(
        me.board[1].granted,
        vec![(CardId::new(REZEAL_CREST), 1)],
        "only the played follower gets the granted text"
    );
}

/// 《文面:11002210》
#[test]
fn godslaying_scene_banishes_a_follower_and_gives_the_opponent_evidence_at_turn_end() {
    let db = card_db();
    assert_eq!(db.get(CardId::new(GODSLAYING_SCENE)).countdown, Some(3));
    let mut game = setup(&db, &[GODSLAYING_SCENE], 6);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(3));

    common::player_mut(&mut game, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 2, Keywords::NONE),
        unit(701, QUICKBLADER, 1, 2, Keywords::NONE),
    ];
    game.step(&db, Action::EndTurn).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 1, "the evidence goes to the opponent");
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 2, "one follower banished, one evidence");
    let evidence = opp
        .board
        .iter()
        .find(|u| u.card == CardId::new(DIVINE_EVIDENCE))
        .expect("the evidence is on the opponent's field");
    assert_eq!(evidence.sigils, 1, "evidence 1");
    assert_eq!(opp.banished, vec![CardId::new(QUICKBLADER)]);
    assert_eq!(opp.cemetery, 0, "banished, not destroyed");

    // 【カウントダウン_3】は自分のターン開始時に1減る。
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].countdown, Some(2));
}
