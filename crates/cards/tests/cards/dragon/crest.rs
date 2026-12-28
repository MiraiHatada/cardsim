//! リーダーが持つクレスト。

use super::*;
use crate::common;

// (card:10744112) は、リーダーの体力が最大のとき、回復した値が0でも1ダメージを与える [rule:crest.healed-zero]。
#[test]
fn a_zero_heal_triggers_the_crest() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold(&mut game, Seat::First, ASHEN_CREST, None);
    assert_eq!(game.player(Seat::First).life, 20);
    play(&db, &mut game, Seat::First, BUTLER, 10);
    assert_eq!(
        game.player(Seat::First).life,
        19,
        "the heal restores 0, and the crest deals 1"
    );
}

#[test]
fn crests_are_in_the_card_id_table() {
    let db = card_db();
    let elder = db.get(CardId::new(ELDER_CREST));
    assert_eq!(elder.kind, CardKind::Crest);
    assert_eq!(elder.countdown, Some(2));
    assert_eq!(db.get(CardId::new(SCORCHING_CREST)).countdown, None);
}

// 【カウントダウン】は持ち主のターン開始時に進み、ターン終了時の能力は自分のターンごとに働く。
#[test]
fn elder_dragon_crest_summons_and_counts_down() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, ELDER, 10);
    let me = game.player(Seat::First);
    assert_eq!(me.board.len(), 2, "elder + winged dragon");
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.player(Seat::First).board.len(),
        3,
        "crest summons at turn end"
    );
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].countdown,
        Some(2)
    );
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].countdown,
        Some(1)
    );
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 4);
    game.step(&db, Action::EndTurn).unwrap();
    assert!(
        game.player(Seat::First).leader_area.crests.is_empty(),
        "gone at 0"
    );
    let dragons = game
        .player(Seat::First)
        .board
        .iter()
        .filter(|u| u.card == WINGED_DRAGON)
        .count();
    assert_eq!(dragons, 3);
}

// 【超進化時】にクレストのカウントが+2。
#[test]
fn elder_dragon_super_evolve_adds_count() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, ELDER, 10);
    let p = common::player_mut(&mut game, Seat::First);
    p.turns_taken = 8;
    p.board[0].entered_turn = 0;
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].countdown,
        Some(4)
    );
}

// 同じクレストを2つ持つことはない。
#[test]
fn same_crest_is_not_held_twice() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, TUBE_RIDE, 10);
    play(&db, &mut game, Seat::First, TUBE_RIDE, 10);
    assert_eq!(game.player(Seat::First).leader_area.crests.len(), 1);
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].countdown,
        Some(4)
    );
}

// (card:10144112) はターン開始時にリーダーへ1ダメージ。
// 回復したとき（0でも）さらに1ダメージを自分のターンごとに1回。
#[test]
fn scorching_crest_punishes_healing_once_per_turn() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold(&mut game, Seat::Second, SCORCHING_CREST, None);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).life, 19, "turn start damage");

    common::player_mut(&mut game, Seat::Second).life = 15;
    play(&db, &mut game, Seat::Second, BUTLER, 10);
    assert_eq!(
        game.player(Seat::Second).life,
        17,
        "healed 3, then 1 damage"
    );
    play(&db, &mut game, Seat::Second, BUTLER, 10);
    assert_eq!(game.player(Seat::Second).life, 20, "second heal: no damage");

    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).life, 19);
    play(&db, &mut game, Seat::Second, BUTLER, 10);
    assert_eq!(
        game.player(Seat::Second).life,
        19,
        "0-ish heal still triggers"
    );
}

// (card:10544122) は攻撃する海洋フォロワーを+1/+0し、自分のターンごとに(card:90041130) 1枚を手札に加える。
#[test]
fn yuube_crest_buffs_attacking_ocean_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold(&mut game, Seat::First, YUUBE_CREST, None);
    let p = common::player_mut(&mut game, Seat::First);
    p.hand.clear();
    p.board = vec![
        unit(&db, 600, ORCA.raw()),
        unit(&db, 601, ORCA.raw()),
        unit(&db, 602, QUICKBLADER),
    ];
    let base = db.get(ORCA).atk;
    for attacker in 0..3 {
        game.step(
            &db,
            Action::Attack {
                attacker,
                target: Target::Leader,
            },
        )
        .unwrap();
    }
    let me = game.player(Seat::First);
    assert_eq!(me.board[0].atk, base + 1);
    assert_eq!(me.board[1].atk, base + 1);
    assert_eq!(
        me.board[2].atk,
        db.get(CardId::new(QUICKBLADER)).atk,
        "not ocean"
    );
    let orcas = me.hand.iter().filter(|h| h.card() == ORCA).count();
    assert_eq!(orcas, 1, "once per turn");
    let quick = db.get(CardId::new(QUICKBLADER)).atk;
    assert_eq!(game.player(Seat::Second).life, 20 - 2 * (base + 1) - quick);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        game.player(Seat::First).board[0].atk,
        base,
        "until end of turn"
    );
}

// (card:10841132) は場に出る海洋フォロワーを+1/+1。
#[test]
fn wadatsumi_crest_buffs_entering_ocean_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold(&mut game, Seat::First, WADATSUMI_CREST, None);
    play(&db, &mut game, Seat::First, ORCA.raw(), 10);
    play(&db, &mut game, Seat::First, QUICKBLADER, 10);
    let me = game.player(Seat::First);
    let orca = db.get(ORCA);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (orca.atk + 1, orca.life + 1)
    );
    assert_eq!(me.board[1].atk, db.get(CardId::new(QUICKBLADER)).atk);
}

// (card:10344120) はクレストを持ち、【エンハンス_7】で【疾走】。
// ダメージを受けて生き残ると、自分のターンに1回だけ3ダメージ。
#[test]
fn extreme_manifestation_garmiyu_crest_enhance_and_trigger() {
    let db = common::card_db();
    let mut g = setup(&db, &[GARMIYU], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1, "holds the crest");
    assert_eq!(me.leader_area.crests[0].card, CardId::new(GARMIYU_CREST));
    assert!(
        !me.board[0].keywords.contains(Keywords::STORM),
        "not enhanced"
    );

    // エンハンス7: 【疾走】。
    let mut g = setup(&db, &[GARMIYU], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM),
        "enhanced 7"
    );

    // 《文面:10344120》
    // ダメージを受けて生き残ると、自分のターンに1回だけ3ダメージ。
    let mut g = setup(&db, &[GARMIYU_FANG], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, GARMIYU, 5, 20)];
    let mut dummy = follower(700, QUICKBLADER, 1, 30);
    dummy.max_life = 30;
    common::player_mut(&mut g, Seat::Second).board = vec![dummy];
    attack(&db, &mut g, 0, Target::Follower(0));
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        22,
        "5 damage + 3 damage"
    );
    // 同じターンにもう一度ダメージを受けても（(card:90044320) の1ダメージ）、3ダメージは働かない。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        21,
        "once per own turn, so only 1 damage"
    );

    // 相手のターン中は働かない。相手のフォロワーに攻撃されても3ダメージは出ない。
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![follower(600, GARMIYU, 5, 20)];
    let mut dummy = follower(700, QUICKBLADER, 1, 30);
    dummy.max_life = 30;
    common::player_mut(&mut g, Seat::Second).board = vec![follower(701, QUICKBLADER, 1, 1), dummy];
    g.step(&db, Action::EndTurn).unwrap();
    attack(&db, &mut g, 0, Target::Follower(0));
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 30, "does not work on the opponent turn");
}

// (card:10344122) は自分のターンごとに1回だけ(card:90044320) を手札に加える。
#[test]
fn garmiyu_crest_adds_the_fang_once_per_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[GARMIYU], 5);
    let mut dummy = follower(700, QUICKBLADER, 1, 40);
    dummy.max_life = 40;
    common::player_mut(&mut g, Seat::Second).board = vec![dummy];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First)
        .board
        .push(follower(601, QUICKBLADER, 1, 20));

    // 場に出したターンは攻撃できないので、ターンを1回まわしてから攻撃する。
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    attack(&db, &mut g, 0, Target::Follower(0));
    let fangs = hand_ids(&g, Seat::First)
        .iter()
        .filter(|&&c| c == GARMIYU_FANG)
        .count();
    assert_eq!(fangs, 1, "adds one fang");
    // 同じターンに別の自分のフォロワーもダメージを受けて生き残るが、加えるのは1回だけ。
    attack(&db, &mut g, 1, Target::Follower(0));
    let fangs = hand_ids(&g, Seat::First)
        .iter()
        .filter(|&&c| c == GARMIYU_FANG)
        .count();
    assert_eq!(fangs, 1, "once per own turn");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        31,
        "40 - 5 - 3 (attack and first 3 damage) - 1 (second follower attack)"
    );
}

/// 《文面:10844110》
/// 《文面:10844112》
#[test]
fn drake_alzard_grows_with_earlier_copies_and_returns_through_its_crest() {
    use cardsim_core::{CardId, Evolution, Seat};
    let db = card_db();
    let id = 10844110;
    let mut game = setup(&db, &[], 10);
    play(&db, &mut game, Seat::First, id, 10);
    assert_eq!(game.player(Seat::First).board[0].atk, 4);
    play(&db, &mut game, Seat::First, id, 10);
    assert_eq!(game.player(Seat::First).board[1].atk, 5);
    play(&db, &mut game, Seat::First, id, 10);
    let third = &game.player(Seat::First).board[2];
    assert_eq!(third.evolution, Evolution::Evolved);
    assert_eq!(third.atk, 4 + 2 + 2);

    let mut game = setup(&db, &[], 10);
    let crest = cardsim_core::Crest {
        id: common::test_id(800),
        card: CardId::new(10844112),
        countdown: Some(1),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    };
    common::player_mut(&mut game, Seat::Second)
        .leader_area
        .crests
        .push(crest);
    game.step(&db, cardsim_core::Action::EndTurn).unwrap();
    let def = db.get(CardId::new(id));
    let returned = game
        .player(Seat::Second)
        .hand
        .iter()
        .find(|h| h.card().raw() == id)
        .expect("the crest adds the card");
    assert_eq!(returned.cost(def), 2);
}

/// 《文面:10844110》
#[test]
fn drake_alzard_gains_its_crest_when_destroyed() {
    use cardsim_core::{Action, Seat};
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First).board = vec![follower(700, 10844110, 1, 1)];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(950, 10021110, 5, 5)];
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(
        game.player(Seat::First).leader_area.crests[0].card.raw(),
        10844112
    );
}

/// (card:10144112) を持つリーダーが0回復しても、1ダメージの能力は働く 《カードQ&A:10144110#2》。
#[test]
fn scorching_crest_triggers_on_a_heal_of_zero() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold(&mut game, Seat::First, SCORCHING_CREST, None);
    play(&db, &mut game, Seat::First, BUTLER, 10);
    assert_eq!(game.player(Seat::First).life, 19);
}

/// 【超進化時】で相手にクレストを持たせるが、相手がすでに持っていれば2つ目は持たない 《カードQ&A:10144110#3》。
#[test]
fn burnite_super_evolve_does_not_give_a_second_scorching_crest() {
    let db = card_db();
    for held in [false, true] {
        let mut game = setup(&db, &[], 7);
        common::player_mut(&mut game, Seat::First).board = vec![unit(&db, 1, 10144110)];
        if held {
            hold(&mut game, Seat::Second, SCORCHING_CREST, None);
        }
        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        let crests = &game.player(Seat::Second).leader_area.crests;
        assert_eq!(crests.len(), 1, "held before: {held}");
        assert_eq!(crests[0].card, CardId::new(SCORCHING_CREST));
    }
}
