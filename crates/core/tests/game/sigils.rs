//! 場の印の種類（【土の印】・【証拠】）[rule:earth-sigil.untargetable] [rule:evidence.enter] ほか。

use crate::cards::sigils::*;
use cardsim_core::{Action, CardId, CardKind, Keywords, Phase, Pick, Seat};

/// 先攻の手札を `hand` にし、PPを10にしたゲーム。場と墓場は空。
fn game(hand: &[u32]) -> (cardsim_core::CardDb, cardsim_core::Game) {
    let db = sigil_db();
    let mut g = build_game(&db, [deck(1, 30), deck(2, 30)], 3);
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| make_hand_card(900 + i as u32, card))
        .collect();
    me.max_pp = 10;
    me.pp = 10;
    (db, g)
}

fn clue(g: &cardsim_core::Game, seat: Seat) -> Option<&cardsim_core::Unit> {
    g.player(seat)
        .board
        .iter()
        .find(|u| u.card == CardId::new(CLUE_AMULET))
}

// ----- 相手の能力で選べない（`candidates` を直接） -------------------

// 《FAQ:c3qs5tyrhkq》。印を持つカードは相手の能力で選べない [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
// `chosen_by_enemy` が相手側の候補から印アミュレットを外すことを土の印と証拠の両方で確かめる。
#[test]
fn an_enemy_choice_skips_a_sigil_amulet() {
    for (card, sigils) in [(SIGIL_AMULET, 2), (CLUE_AMULET, 2)] {
        let (db, mut g) = game(&[BOARD_DESTROY]);
        player_mut(&mut g, Seat::Second).board =
            vec![amulet(7001, card, sigils), amulet(7002, PLAIN, 0)];

        g.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(matches!(g.phase, Phase::Choosing(Seat::First)));
        let legal = g.legal_actions(&db);
        assert!(
            !legal.contains(&Action::Choose(Pick::Enemy(0))),
            "the opponent's sigil amulet ({card}) cannot be chosen"
        );
        assert!(
            legal.contains(&Action::Choose(Pick::Enemy(1))),
            "an amulet without sigils can be chosen"
        );
    }
}

// 《用語集:選ぶ》：対象を選ぶスペルは、指定された数の対象をすべて選べるときにだけプレイできる。
// 相手の場が印アミュレットだけなら、選ぶ対象が無いのでプレイできない。
#[test]
fn a_choice_spell_is_unplayable_when_only_a_sigil_amulet_is_left() {
    for card in [SIGIL_AMULET, CLUE_AMULET] {
        let (db, mut g) = game(&[BOARD_DESTROY]);
        player_mut(&mut g, Seat::Second).board = vec![amulet(7001, card, 2)];

        let legal = g.legal_actions(&db);
        assert!(
            !legal.contains(&Action::Play { hand: 0 }),
            "a spell without a target to choose cannot be played"
        );
    }
}

// ----- 場に出たときの合算 -------------------------------------------------

// 証拠は場に出ると1になり、同じ種類（証拠）のアミュレットだけを消滅させて合算する [rule:evidence.enter] [rule:evidence.merge-only-evidence]。
// 合算で消えた証拠の「場で消滅したとき」は働く [rule:leave.banished-trigger]。
#[test]
fn evidence_merges_with_evidence_only_and_heals_when_banished() {
    let (db, mut g) = game(&[CLUE_AMULET, CLUE_AMULET]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, SIGIL_AMULET, 1)];

    // 1枚目：土の印とは合算しない。
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the earth sigil stays");
    assert_eq!(
        me.board
            .iter()
            .find(|u| u.card == CardId::new(SIGIL_AMULET))
            .unwrap()
            .sigils,
        1,
        "the earth sigil keeps its own count"
    );
    assert_eq!(clue(&g, Seat::First).unwrap().sigils, 1);
    assert!(me.banished.is_empty());
    assert_eq!(me.life, 18, "nothing was banished yet");

    // 2枚目：1枚目の証拠が消滅し、数を合算する。消滅した1枚目の回復が働く。
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2, "the earth sigil and the new clue");
    assert_eq!(clue(&g, Seat::First).unwrap().sigils, 2, "1 + 1");
    assert!(me.banished.contains(&CardId::new(CLUE_AMULET)));
    assert_eq!(me.life, 20, "the banished clue healed the leader");
    assert_eq!(
        me.cards_sent_to_cemetery, 0,
        "banish does not fill the cemetery"
    );
}

// ----- 証拠を減らす -------------------------------------------------------

// 自分の場の証拠を1減らすと数が減り、0になると破壊される。
// 破壊なので墓場が増え、「場で消滅したとき」は働かない [rule:evidence.subtract] [rule:leave.banished-trigger]。
#[test]
fn consuming_the_last_evidence_destroys_it() {
    let (db, mut g) = game(&[CONSUME_CLUE, CONSUME_CLUE]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, CLUE_AMULET, 2)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert_eq!(clue(&g, Seat::First).unwrap().sigils, 1, "2 - 1");
    assert_eq!(g.player(Seat::First).life, 18);

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert!(clue(&g, Seat::First).is_none(), "evidence 0 is destroyed");
    assert_eq!(
        me.destroyed_amulets,
        vec![CardId::new(CLUE_AMULET)],
        "the destroyed evidence"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 3,
        "the two spells and the destroyed evidence"
    );
    assert!(!me.banished.contains(&CardId::new(CLUE_AMULET)));
    assert_eq!(
        me.life, 18,
        "the banished-from-field ability does not work on destruction"
    );
}

// 《カードQ&A:11073310》：証拠が1のときに「証拠を-2」しても働かない。減らない・破壊されない。
#[test]
fn consuming_more_evidence_than_the_count_does_nothing() {
    let (db, mut g) = game(&[CONSUME_TWO_CLUES]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, CLUE_AMULET, 1)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert_eq!(
        clue(&g, Seat::First).unwrap().sigils,
        1,
        "nothing is consumed"
    );
    assert_eq!(me.cards_sent_to_cemetery, 1, "only the spell");
    assert!(!me.banished.contains(&CardId::new(CLUE_AMULET)));
}

// 《カードQ&A:11073310》：「証拠を-2して、…」は、証拠が2未満なら続きも働かない。
#[test]
fn insufficient_evidence_does_not_run_the_continuation() {
    let (db, mut g) = game(&[CONSUME_TWO_THEN_DESTROY, CONSUME_TWO_THEN_DESTROY]);
    let me = player_mut(&mut g, Seat::First);
    me.board = vec![amulet(7001, CLUE_AMULET, 1)];
    player_mut(&mut g, Seat::Second).board = vec![follower(8001, 1)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert_eq!(
        clue(&g, Seat::First).unwrap().sigils,
        1,
        "nothing is consumed"
    );
    assert_eq!(
        g.player(Seat::Second).board.len(),
        1,
        "the continuation does not work"
    );

    // 証拠が2あれば、0まで減らして破壊し、続きも働く。
    player_mut(&mut g, Seat::First).board[0].sigils = 2;
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert!(clue(&g, Seat::First).is_none(), "evidence 2 - 2 = 0");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the continuation destroyed the enemy follower"
    );
}

// ----- 破壊と消滅 ---------------------------------------------------------

// 能力で破壊されると「場で消滅したとき」は働かない [rule:leave.banished-trigger]。
#[test]
fn destroying_evidence_does_not_work_the_banished_trigger() {
    let (db, mut g) = game(&[BOARD_DESTROY]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, CLUE_AMULET, 2)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    let me = g.player(Seat::First);
    assert!(clue(&g, Seat::First).is_none());
    assert_eq!(
        me.destroyed_amulets,
        vec![CardId::new(CLUE_AMULET)],
        "the destroyed evidence"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the spell and the destroyed evidence"
    );
    assert_eq!(me.life, 18);
}

// 消滅させると「場で消滅したとき」が働き、墓場は増えない [rule:leave.banished-trigger] [rule:leave.banish]。
#[test]
fn banishing_evidence_works_the_banished_trigger() {
    let (db, mut g) = game(&[BOARD_BANISH]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, CLUE_AMULET, 2)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    let me = g.player(Seat::First);
    assert!(clue(&g, Seat::First).is_none());
    assert!(me.banished.contains(&CardId::new(CLUE_AMULET)));
    assert_eq!(me.cards_sent_to_cemetery, 1, "only the spell");
    assert_eq!(me.life, 20, "the banished clue healed the leader");
}

// 場のアミュレットをすべて消滅させる効果も消滅なので、証拠の「場で消滅したとき」が働く [rule:earth-sigil.banish] [rule:leave.banished-trigger]。
#[test]
fn banishing_all_amulets_works_the_banished_trigger() {
    let (db, mut g) = game(&[BANISH_AMULETS]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, SIGIL_AMULET, 1), amulet(7002, CLUE_AMULET, 2)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.banished.contains(&CardId::new(CLUE_AMULET)));
    assert_eq!(me.life, 20, "the banished clue healed the leader");
}

// 全体破壊では、土の印は「能力では破壊できない」で残り、証拠はその防ぎを持たないので破壊される [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
#[test]
fn destroying_all_amulets_keeps_earth_sigils_and_destroys_evidence() {
    let (db, mut g) = game(&[DESTROY_AMULETS]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![amulet(7001, SIGIL_AMULET, 1), amulet(7002, CLUE_AMULET, 2)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(SIGIL_AMULET));
    assert_eq!(
        me.destroyed_amulets,
        vec![CardId::new(CLUE_AMULET)],
        "only the evidence"
    );
    assert_eq!(
        me.cards_sent_to_cemetery, 2,
        "the spell and the destroyed evidence"
    );
    assert_eq!(
        me.life, 18,
        "the banished-from-field ability does not work on destruction"
    );
}

// ----- 付与された「場で消滅したとき」と、消滅のほかの経路 -----------------

// 付与されたテキストも、受け取ったカードが場から消滅したときに働く [rule:grant.lose-lastword]。
#[test]
fn a_granted_banished_trigger_works() {
    let (db, mut g) = game(&[GRANT_BANISHED, BOARD_BANISH]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 17;
    me.board = vec![amulet(7001, PLAIN, 0)];

    g.step(&db, Action::Play { hand: 0 }).expect("grant");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    assert_eq!(g.player(Seat::First).board[0].granted.len(), 1);

    g.step(&db, Action::Play { hand: 0 }).expect("banish");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(
        g.player(Seat::First).life,
        20,
        "the granted trigger healed 3"
    );
}

// コピーを奪うために場から消滅させたカードの「場で消滅したとき」も働く [rule:leave.banished-trigger]。
#[test]
fn stealing_a_copy_works_the_banished_trigger() {
    let (db, mut g) = game(&[STEAL]);
    player_mut(&mut g, Seat::Second).life = 18;
    player_mut(&mut g, Seat::Second).board = vec![follower(8001, BANISHED_FOLLOWER)];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(Pick::Enemy(0))).expect("choose");
    let op = g.player(Seat::Second);
    assert!(op.board.is_empty());
    assert!(op.banished.contains(&CardId::new(BANISHED_FOLLOWER)));
    assert_eq!(
        op.life, 20,
        "the banished follower healed its owner's leader"
    );
    assert_eq!(g.player(Seat::First).board.len(), 1, "the copy");
}

// 場を離れる代わりに消滅するキーワードで場から消えたカードの「場で消滅したとき」も働く [rule:leave.ghost] [rule:leave.banished-trigger]。
#[test]
fn a_follower_banished_on_leave_works_the_trigger() {
    let (db, mut g) = game(&[BOARD_DESTROY]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![make_unit(
        7001,
        GHOST_WITH_TRIGGER,
        CardKind::Follower,
        1,
        1,
        Keywords::BANISH_ON_LEAVE,
        0,
    )];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.banished.contains(&CardId::new(GHOST_WITH_TRIGGER)));
    assert_eq!(me.cards_sent_to_cemetery, 1, "only the spell");
    assert_eq!(me.life, 20, "the banished follower healed the leader");
}

// 手札に戻す効果でも、場を離れる代わりに消滅するキーワードが働き、場で消滅したときを積む [rule:leave.ghost-bounce] [rule:leave.banished-trigger]。
#[test]
fn returning_a_banished_on_leave_follower_works_the_trigger() {
    let (db, mut g) = game(&[RETURN_TO_HAND]);
    let me = player_mut(&mut g, Seat::First);
    me.life = 18;
    me.board = vec![make_unit(
        7001,
        GHOST_WITH_TRIGGER,
        CardKind::Follower,
        1,
        1,
        Keywords::BANISH_ON_LEAVE,
        0,
    )];

    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(Pick::Ally(0))).expect("choose");
    let me = g.player(Seat::First);
    assert!(me.board.is_empty());
    assert!(me.banished.contains(&CardId::new(GHOST_WITH_TRIGGER)));
    assert_eq!(me.cards_sent_to_cemetery, 1, "only the spell");
    assert_eq!(me.life, 20, "the banished follower healed the leader");
}
