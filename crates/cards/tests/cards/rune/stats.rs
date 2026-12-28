//! 攻撃力・体力：進化・強化・最大体力・リーダーの体力の変更。

use super::*;
use crate::common;
use cardsim_core::{Outcome, Phase, Target};

// 《文面:10534110》
// 《文面:10534112》
// 最大値が2下がると、現在体力も新しい最大値まで下がる [rule:stats.leader-max-life]。
// ファンファーレでクレストを得た本体自身には、そのクレストは働かない [rule:stats.leader-max-life-own-entry]。
#[test]
fn rinkle_crest_lowers_the_enemy_max_life() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![RINKLE, RINKLE], 10));
    let slot = hand_index(&g, RINKLE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(
        (g.player(Seat::Second).life, g.player(Seat::Second).max_life),
        (20, 20),
        "the first only gains the crest (no reaction)"
    );
    let slot = hand_index(&g, RINKLE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(
        (g.player(Seat::Second).life, g.player(Seat::Second).max_life),
        (18, 18),
        "the second entry gives -2"
    );
}

// (card:10534112) は出来事の時点の名前で照合する [rule:resolve.subject-filter-at-event]。
// 名指しのカードが場に出て解決前に場を離れても、相手のリーダーの最大体力は2下がる。
// 別のカードが場に出ても働かない。
#[test]
fn rinkle_crest_checks_the_entering_name_at_the_event() {
    let db = common::db_with_spell(Effect::Seq(vec![
        Effect::Summon(CardId::new(RINKLE), 1.into()),
        Effect::ReturnToHand(EffectTarget::Summoned),
    ]));
    let mut g = setup(&db, &Setup::new(vec![common::TEST_SPELL], 1));
    push_crest(&mut g, Seat::First, RINKLE_CREST, None);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the named follower left before the crest resolved"
    );
    assert_eq!(g.player(Seat::Second).max_life, 18);

    let db = common::db_with_spell(Effect::Seq(vec![
        Effect::Summon(CardId::new(QUICKBLADER), 1.into()),
        Effect::ReturnToHand(EffectTarget::Summoned),
    ]));
    let mut g = setup(&db, &Setup::new(vec![common::TEST_SPELL], 1));
    push_crest(&mut g, Seat::First, RINKLE_CREST, None);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        g.player(Seat::First).board.is_empty(),
        "another follower left before the crest resolved"
    );
    assert_eq!(g.player(Seat::Second).max_life, 20);
}

// 最大値は0で止まり、0になったらその時点で決着する [rule:stats.leader-max-life-zero]。
#[test]
fn rinkle_crest_ends_the_game_at_zero_max_life() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![RINKLE, RINKLE], 10));
    {
        let opp = common::player_mut(&mut g, Seat::Second);
        opp.max_life = 1;
        opp.life = 1;
    }
    let slot = hand_index(&g, RINKLE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::Second).life, 1);
    let slot = hand_index(&g, RINKLE);
    step(&mut g, &db, Action::Play { hand: slot });

    assert_eq!(g.player(Seat::Second).max_life, 0, "stops at 0");
    assert_eq!(g.player(Seat::Second).life, 0);
    assert_eq!(g.phase, Phase::Over(Outcome::Win(Seat::First)));
}

// 場に出た同名の他のフォロワーを数える [rule:count.same-name-entered]。
// 「他の」なので、場に出るこのフォロワー自身は数えない [rule:count.same-name-entered]。
#[test]
fn immersive_subject_is_buffed_with_five_others() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(
            vec![
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
            ],
            10,
        ),
    );
    for _ in 0..5 {
        let slot = hand_index(&g, IMMERSIVE_SUBJECT);
        step(&mut g, &db, Action::Play { hand: slot });
    }
    assert_eq!(g.player(Seat::First).board.len(), 5);
    assert!(
        g.player(Seat::First)
            .board
            .iter()
            .all(|u| (u.atk, u.life) == (2, 2)),
        "the first five do not get +3/+3"
    );

    // 場を1つ空けるため、相手の5/5と交戦させて1体失う（(card:10931110) は【突進】を持つ）。
    common::player_mut(&mut g, Seat::Second).board = vec![unit_with_tribes(
        7001,
        GUARDIAN_GOLEM,
        5,
        5,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::from_id(12),
    )];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );
    assert_eq!(g.player(Seat::First).board.len(), 4);

    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    let slot = hand_index(&g, IMMERSIVE_SUBJECT);
    step(&mut g, &db, Action::Play { hand: slot });

    let last = g
        .player(Seat::First)
        .board
        .last()
        .expect("the last subject to enter");
    assert_eq!(
        (last.card, last.atk, last.life),
        (CardId::new(IMMERSIVE_SUBJECT), 5, 5),
        "the other five are on the board, so +3/+3"
    );
}

// 場の上限で出られなかったフォロワーでは「場に出たとき」は働かない [rule:zones.board-overflow-created]。
// 場に出られなかった(card:10931110) は数えない [rule:count.same-name-entered]。
#[test]
fn immersive_subject_does_not_count_one_that_could_not_enter() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::main(
            vec![
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                IMMERSIVE_SUBJECT,
                RESEARCHER,
                IMMERSIVE_SUBJECT,
            ],
            10,
        ),
    );
    for _ in 0..3 {
        let slot = hand_index(&g, IMMERSIVE_SUBJECT);
        step(&mut g, &db, Action::Play { hand: slot });
    }
    // (card:10932110)（4コスト）を出して場が4体になり、(card:10931110) 2体のうち1体だけが入る。
    let slot = hand_index(&g, RESEARCHER);
    step(&mut g, &db, Action::Play { hand: slot });
    assert!(
        g.player(Seat::First)
            .banished
            .contains(&CardId::new(IMMERSIVE_SUBJECT)),
        "the subject that could not enter at the fifth slot is banished"
    );
    assert_eq!(g.player(Seat::First).board.len(), 5);

    // 1体を交戦で失って枠を空け、次のターンに手札の(card:10931110) を出す。
    common::player_mut(&mut g, Seat::Second).board = vec![unit_with_tribes(
        7001,
        GUARDIAN_GOLEM,
        5,
        5,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::from_id(12),
    )];
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    );
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    let slot = hand_index(&g, IMMERSIVE_SUBJECT);
    step(&mut g, &db, Action::Play { hand: slot });

    let last = g
        .player(Seat::First)
        .board
        .last()
        .expect("the last subject to enter");
    assert_eq!(
        (last.atk, last.life),
        (2, 2),
        "the one that could not enter is not counted as another"
    );
}

/// このバトルで(card:10931110) が `entered` 枚出て、うち `on_board` 枚が場に残った状態で `card` をプレイする。
/// このプレイで新たに出た(card:10931110) の攻撃力と体力を出た順に返す。
fn subjects_entering_with(card: u32, entered: u16, on_board: usize) -> Vec<(i32, i32)> {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![card], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = (0..on_board)
            .map(|i| unit(9001 + i as u32, IMMERSIVE_SUBJECT, 2, 2, Keywords::RUSH, 0))
            .collect();
        me.tally.entered_by_card = vec![(CardId::new(IMMERSIVE_SUBJECT), entered)];
    }
    step(&mut g, &db, Action::Play { hand: 0 });
    g.player(Seat::First)
        .board
        .iter()
        .skip(on_board)
        .filter(|u| u.card == CardId::new(IMMERSIVE_SUBJECT))
        .map(|u| (u.atk, u.life))
        .collect()
}

// 同じ能力で場に出ても、後から出た分は数えない [rule:count.same-name-entered]。
// 1枚目は2/2、2枚目は5/5 《カードQ&A:10931110》。
#[test]
fn immersive_subjects_entering_together_count_only_those_before_them() {
    assert_eq!(subjects_entering_with(SEFIE, 4, 2), [(2, 2), (5, 5)]);
}

// すでに3枚出ているので、【エンハンス_8】で出る3枚が数える「他の」枚数は順に3枚、4枚、5枚。
#[test]
fn immersive_subjects_of_an_enhanced_researcher_count_in_order_of_entry() {
    assert_eq!(
        subjects_entering_with(RESEARCHER, 3, 1),
        [(2, 2), (2, 2), (5, 5)]
    );
}

#[test]
fn immersive_subjects_entering_after_five_others_are_all_buffed() {
    assert_eq!(subjects_entering_with(SEFIE, 5, 2), [(5, 5), (5, 5)]);
}

// 数えるのはこのバトル中に出た枚数で、場に残っている数ではない [rule:count.same-name-entered]。
#[test]
fn immersive_subjects_count_those_that_left_the_board() {
    for on_board in 0..=2 {
        assert_eq!(
            subjects_entering_with(SEFIE, 4, on_board),
            [(2, 2), (5, 5)],
            "{on_board} of the four are still on the board"
        );
    }
}

// 現在の攻撃力・体力と同じだけ+する。
// 体力の分は最大値も上がる [rule:stats.double]。
// ダメージを受けた2/1〔最大3〕なら4/2〔最大4〕。
#[test]
fn pamela_crest_doubles_stats() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut damaged = unit(9001, QUICKBLADER, 2, 1, Keywords::NONE, 1);
        damaged.max_life = 3;
        me.board = vec![damaged, earth_sigil_amulet(9002, 10)];
        push_crest(&mut g, Seat::First, PAMELA_CREST, Some(1));
    }
    step(&mut g, &db, Action::EndTurn);

    let follower = &g.player(Seat::First).board[0];
    assert_eq!((follower.atk, follower.life), (4, 2), "2/1 -> 4/2");
    assert_eq!(follower.max_life, 4, "max life also +1");
    assert!(
        !g.player(Seat::First).board.iter().any(|u| u.sigils > 0),
        "the ritual spends 10 sigils"
    );
}

/// 《文面:10132320》
/// 体力と最大値が1になる [rule:stats.set-life]。
/// 次の相手のターンに攻撃できない [rule:grant.until-opponent-turn-end]。
/// 《カードQ&A:10132320》 の「進化させると6/3」を期待値に使う。
#[test]
fn snowawake_sets_life_to_one_and_forbids_attacking() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![SNOWAWAKE], 8, 10));
    common::player_mut(&mut g, Seat::Second).board = vec![unit_from_db(&db, 700, GOLIATH)];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));
    let goliath = &g.player(Seat::Second).board[0];
    assert_eq!(
        (goliath.atk, goliath.life, goliath.max_life),
        (4, 1, 1),
        "life and the maximum are 1"
    );
    assert!(
        goliath.keywords.contains(Keywords::CANNOT_ATTACK),
        "it cannot attack followers or the leader"
    );
    assert_eq!(
        goliath.keyword_parts.until(Seat::Second),
        Keywords::CANNOT_ATTACK
    );

    common::player_mut(&mut g, Seat::Second).turns_taken = 10;
    step(&mut g, &db, Action::EndTurn); // 相手のターン
    assert!(
        g.legal_actions(&db)
            .iter()
            .all(|a| !matches!(a, Action::Attack { .. })),
        "no attack because it cannot attack"
    );
    // 《カードQ&A:10132320》: 4/5 → 4/1を進化させると6/3（最大値1に+2/+2）。
    step(&mut g, &db, Action::Evolve { unit: 0 });
    let goliath = &g.player(Seat::Second).board[0];
    assert_eq!(
        (goliath.atk, goliath.life, goliath.max_life),
        (6, 3, 3),
        "card Q&A 10132320 says 6/3"
    );
}
