//! 与えられたテキスト（`Effect::GrantText`）を使うカード。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10261120》
///
/// 与えられたテキストは持ち主のターン終了時にだけ働く。
#[test]
fn dams_destroys_the_follower_at_its_controllers_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[DAMS], 2);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].granted.len(),
        1,
        "the text was granted"
    );

    // 与えた側（自分）のターン終了時には破壊されない。付与元も残る。
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::Second).board.len(), 1);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![DAMS],
        "the card that gave the text stays"
    );
    // 持ち主（相手）のターン終了時に破壊される。
    g.step(&db, Action::EndTurn).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![DAMS],
        "the card that gave the text stays"
    );
}

/// 《文面:10261120》
///
/// 相手のフォロワーがいなくて対象を選べなくても、付与元は自分のターン終了時に自分のテキストを働かせない。
#[test]
fn dams_without_a_target_does_not_destroy_itself() {
    let db = card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, DAMS, 2, 2)];

    g.step(&db, Action::EndTurn).unwrap();

    assert_eq!(board_ids(&g, Seat::First), vec![DAMS]);
}

/// 《文面:10364112》
///
/// 与えられたテキストは持ち主のターン終了時に消滅させる。
#[test]
fn himeka_crest_grants_cannot_attack_and_banishes_at_turn_end() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![unit(600, HIMEKA, 0, 4)];
    me.leader_area.crests = vec![crest(HIMEKA_CREST, Some(4))];
    // X = 1（クレストは1つ）。2枚のうち攻撃力4以下の1枚だけが選ばれる。
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 4, 5), unit(701, QUICKBLADER, 5, 5)];

    g.step(&db, Action::EndTurn).unwrap();
    let opp = g.player(Seat::Second);
    let given: Vec<usize> = (0..opp.board.len())
        .filter(|&i| !opp.board[i].granted.is_empty())
        .collect();
    assert_eq!(
        given,
        vec![0],
        "only 1 follower with attack 4 or less is chosen"
    );
    assert!(opp.board[0].keywords.contains(Keywords::CANNOT_ATTACK));
    assert_eq!(
        g.player(Seat::First).leader_area.crests.len(),
        1,
        "the crest stays at its controller's turn end"
    );
    assert_eq!(g.player(Seat::Second).cemetery, 0, "not banished yet");

    // 与えられたテキストは持ち主（相手）のターン終了時に働き、消滅する（墓場には行かない）。
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        board_ids(&g, Seat::Second),
        vec![QUICKBLADER],
        "only the card with the granted text is banished"
    );
    assert_eq!(
        g.player(Seat::First).leader_area.crests.len(),
        1,
        "the crest does not banish itself"
    );
    assert!(
        g.player(Seat::Second)
            .banished
            .contains(&CardId::new(QUICKBLADER)),
        "banished cards go to the banished zone, not the cemetery"
    );
}

/// (card:10364112) は(card:10364110) が場に無いと働かない。
#[test]
fn himeka_crest_does_nothing_without_himeka() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(HIMEKA_CREST, Some(4))];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::EndTurn).unwrap();
    assert!(g.player(Seat::Second).board[0].granted.is_empty());
}

/// 能力を与えるフォロワーの枚数を決めるとき、【信仰】はクレストに数えない 《カードQ&A:10364110》。
/// クレスト1つと信仰1つなら、攻撃力4以下の2枚のうち選ばれるのは1枚。
#[test]
fn himeka_crest_does_not_count_faith() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![unit(600, HIMEKA, 0, 4)];
    me.leader_area.crests = vec![crest(HIMEKA_CREST, Some(4))];
    me.leader_area.faiths = vec![cardsim_core::Faith {
        source: CardId::new(10664120),
        value: 3,
        granted: Vec::new(),
    }];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 4, 5), unit(701, QUICKBLADER, 4, 5)];
    g.step(&db, Action::EndTurn).unwrap();
    let given = g
        .player(Seat::Second)
        .board
        .iter()
        .filter(|u| !u.granted.is_empty())
        .count();
    assert_eq!(given, 1);
}
