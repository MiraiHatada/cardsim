//! コスト：コストの増減と、コストを条件にする効果。

use super::*;
use crate::common;
use cardsim_core::Evolution;

// 手札で働く能力 [rule:in-hand.named-enters]。
// (card:10631110) が場に出るたびに(card:10634120) のコストが-1。
#[test]
fn kargadensra_cheapens_when_a_celestial_hand_enters() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KARGADENSRA, CELESTIAL_GIFT], 10));
    let slot = hand_index(&g, CELESTIAL_GIFT);
    step(&mut g, &db, Action::Play { hand: slot }); // (card:10631110) 2枚

    let k = hand_card(&g, KARGADENSRA);
    assert_eq!(k.cost(db.get(k.card())), 8, "10 cost -2 for two hands");
}

/// 《文面:10332210》
/// アクトでコストが変わったフォロワーを出すと引いてカウントが減る 《カードQ&A:10332210》。
#[test]
fn truth_research_lab_engage_changes_the_cost_and_the_trigger_draws() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_RESEARCH_LAB, QUON], 3, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(5));
    step(&mut g, &db, Action::Engage { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0))); // (card:10134110)
    let quon = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(QUON))
        .expect("quon stays in the hand");
    assert_eq!(
        (
            quon.state().cost.permanent(),
            quon.state().atk_mod,
            quon.state().life_mod
        ),
        (1, 1, 1),
        "cost +1 and +1/+1"
    );
    common::player_mut(&mut g, Seat::First).pp = 8;
    let slot = hand_index(&g, QUON);
    step(&mut g, &db, Action::Play { hand: slot }); // コスト8になった(card:10134110)
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1, "the cost changed, so draw one");
    assert_eq!(me.board[0].countdown, Some(4), "the countdown decreases");

    // 《カードQ&A:10332210》 の3つ目。コストが元と同じに戻っていれば働かない。
    let mut g = setup(
        &db,
        &Setup::evolve(vec![TRUTH_RESEARCH_LAB, FIVE_ELEMENT_ASCETIC], 3, 10),
    );
    step(&mut g, &db, Action::Play { hand: 0 });
    common::player_mut(&mut g, Seat::First).pp = 4;
    step(&mut g, &db, Action::Play { hand: 0 }); // コストの変わっていないフォロワー
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 0, "no cost change, so no draw");
    assert_eq!(
        me.board[0].countdown,
        Some(5),
        "the countdown does not decrease"
    );
}

// 「…が場に出たとき」の段では、出たカードごとに手札の能力が場のカードの能力より先に働く [rule:in-hand.named-enters] [rule:resolve.same-trigger-order]。
// 実機：手札に(card:10634120) がある状態で(card:10632110) をプレイした。
// フォロワーが場に出るたびに、手札のコスト-1、リーダーの1回復の順に働いた。
#[test]
fn kargadensra_cheapens_before_the_student_heals_for_each_celestial_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KARGADENSRA, CELESTIAL_STUDENT], 10));
    common::player_mut(&mut g, Seat::First).life = 10;

    let moments = g
        .step_recording(&db, Action::Play { hand: 1 })
        .expect("the student is played");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![
            KARGADENSRA,
            CELESTIAL_STUDENT,
            KARGADENSRA,
            CELESTIAL_STUDENT
        ],
        "the hand card and the board card work in turn for each entry"
    );
    assert_eq!(hand_cost(&db, &g, KARGADENSRA), 8);
    assert_eq!(g.player(Seat::First).life, 12);
}

// フォロワーが場に出ると、出た側の手札・クレスト・場の能力を処理してから相手の場の見張りを処理する [rule:play.stage] [rule:resolve.same-trigger-order]。
#[test]
fn enemy_board_watcher_runs_after_all_own_enter_stages() {
    // (card:10724112)
    const GILDARIA_CREST: u32 = 10724112;
    // (card:10911210)
    const FOREST_TRAP: u32 = 10911210;
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![KARGADENSRA, CELESTIAL_HAND], 10));
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::First).board = vec![unit_from_db(&db, 600, CELESTIAL_STUDENT)];
    push_crest(&mut g, Seat::First, GILDARIA_CREST, Some(1));
    common::player_mut(&mut g, Seat::Second).board = vec![common::make_unit(
        900,
        FOREST_TRAP,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
    )];

    let moments = g
        .step_recording(&db, Action::Play { hand: 1 })
        .expect("the celestial hand enters");
    let fired: Vec<u32> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { card, .. } => Some(card.raw()),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![KARGADENSRA, GILDARIA_CREST, CELESTIAL_STUDENT, FOREST_TRAP],
        "the own hand, crest, and board stages run before the opponent board"
    );
    assert_eq!(hand_cost(&db, &g, KARGADENSRA), 9);
    assert_eq!(g.player(Seat::First).life, 11, "the student heals 1");
    assert_eq!(g.player(Seat::Second).life, 19, "the crest damages 1");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the trap destroys itself"
    );
    assert_eq!(g.player(Seat::First).board.len(), 1);
    assert!(board_unit(&g, Seat::First, CELESTIAL_STUDENT).is_some());
}

// 実機の場：(card:10332210)、(card:10834120)、(card:90031120) 2枚。
// 研究施設の【アクト】でコストを+1した(card:10431120) をプレイした。
// 研究施設で1枚引いてカウントを-1した後に、フォロワーの登場で働く能力が手札をスペルブーストした [rule:play.loot-or-fused]。
// この順なら引いたカードもスペルブーストを受ける。
#[test]
fn research_lab_draws_before_ginger_boosts_the_drawn_card() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TRUTH_RESEARCH_LAB, HOMEROOM], 10));
    let board = [
        unit_from_db(&db, 600, GINGER),
        unit_from_db(&db, 601, GUARDIAN_GOLEM),
        unit_from_db(&db, 602, GUARDIAN_GOLEM),
    ];
    common::player_mut(&mut g, Seat::First).board = board.into();
    let deck = common::deck_cards(&mut g, WONDERWITCH_EMIL, 10);
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    // (card:10332210) を場の4枠目に出し、【アクト】で手札のフォロワーのコストを+1する。
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Engage { unit: 3 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    let lab = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(TRUTH_RESEARCH_LAB))
        .expect("the research lab stays on the board");
    assert_eq!(lab.countdown, Some(4), "the research lab counts down");
    assert!(hand_has(&g, WONDERWITCH_EMIL), "the lab draws one card");
    assert_eq!(
        spellboosts(&g, WONDERWITCH_EMIL),
        1,
        "the drawn card is in hand when ginger boosts it"
    );
}

/// 《文面:10333110》
/// コストが3ならコピーは出ず、変わっていれば2枚出る。
/// 超進化した本体のコピーは超進化している 《FAQ:h0bp1fbaf7qv》。
#[test]
fn truth_uniter_copies_depend_on_the_cost_and_carry_super_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_UNITER], 3, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 1, "cost 3, so no copies");

    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_UNITER], 4, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(1); // コスト4
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 3, "two copies");
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 4, "one more at super evolve");
    assert_eq!(
        board[3].evolution,
        Evolution::SuperEvolved,
        "FAQ h0bp1fbaf7qv"
    );
}

/// コピーはこのターンに攻撃したかを写さないので、攻撃後に超進化して出たコピーも同じターンに攻撃できる [rule:copy.no-attack-state]。
#[test]
fn truth_uniter_super_evolve_copy_can_attack_after_the_original_attacked() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_UNITER], 4, 10));
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(1);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, common::QUICKBLADER, 0, 10, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First).board.len(),
        3,
        "two copies from the fanfare"
    );
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    );
    assert!(
        g.player(Seat::First).board[0].out_of_attacks(),
        "the original attacked"
    );
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 4);
    let copy = &me.board[3];
    assert_eq!(copy.evolution, Evolution::SuperEvolved);
    assert_eq!(copy.attacks, 0, "the attack state is not copied");
    assert!(
        g.legal_actions(&db).iter().any(|action| matches!(
            action,
            Action::Attack {
                attacker: 3,
                target: cardsim_core::Target::Follower(0),
            }
        )),
        "the copy can attack this turn"
    );
}

/// 《文面:10333310》
/// 手札のフォロワーのコストが上がり、相手のフォロワーが1枚壊れる。
#[test]
fn false_ritual_raises_a_hand_cost_and_destroys_a_random_enemy() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FALSE_RITUAL, QUON], 2, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0)];
    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Hand(0)));
    assert_eq!(hand_cost(&db, &g, QUON), 8, "cost +1");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "destroy one at random"
    );
}

/// 《文面:90034310》
/// 手札のフォロワーのコストが上がり、相手のフォロワーがすべて壊れる。
#[test]
fn false_proof_raises_follower_costs_and_destroys_the_enemy_board() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FALSE_PROOF, QUON], 4, 10));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 3, 3, Keywords::NONE, 0),
        unit(701, QUICKBLADER, 4, 4, Keywords::NONE, 0),
    ];
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_cost(&db, &g, QUON), 8, "follower costs +1");
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "destroy all enemy followers"
    );
}

/// コストが0の(card:10032120) のプレイでも働く 《カードQ&A:10332210#1》。
#[test]
fn truth_research_lab_triggers_on_a_follower_played_for_zero() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![TRUTH_RESEARCH_LAB, BLAZE], 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    let blaze = hand_card_mut(&mut g, BLAZE);
    blaze.state_mut().spellboosts = 10;
    blaze.state_mut().cost = cardsim_core::Timed::settled(-10);
    assert_eq!(hand_cost(&db, &g, BLAZE), 0);
    let slot = hand_index(&g, BLAZE);
    step(&mut g, &db, Action::Play { hand: slot });
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(4));
    assert_eq!(g.player(Seat::First).hand.len(), 1);
}

/// 相手の(card:90044310) でコストが5になった(card:10001130) でも働く 《カードQ&A:10332210#2》。
/// コストが9だった(card:10032120) は10に戻るので働かない 《カードQ&A:10332210#3》。
#[test]
fn truth_research_lab_compares_the_cost_raised_by_the_frost_breath() {
    let db = common::card_db();
    for (card, boosts, cost, fires) in [(GOLIATH, 0, 5, true), (BLAZE, 1, 10, false)] {
        let mut g = setup(&db, &Setup::main(vec![TRUTH_RESEARCH_LAB, card], 10));
        step(&mut g, &db, Action::Play { hand: 0 });
        let held = hand_card_mut(&mut g, card);
        held.state_mut().spellboosts = boosts;
        held.state_mut().cost = cardsim_core::Timed::settled(-i32::from(boosts));
        step(&mut g, &db, Action::EndTurn);
        common::player_mut(&mut g, Seat::Second).hand = vec![common::make_hand_card(950, 90044310)];
        common::player_mut(&mut g, Seat::Second).pp = 10;
        step(&mut g, &db, Action::Play { hand: 0 });
        step(&mut g, &db, Action::Choose(Pick::Mode(1)));
        step(&mut g, &db, Action::EndTurn);
        common::player_mut(&mut g, Seat::First).pp = 10;
        assert_eq!(hand_cost(&db, &g, card), cost);
        let countdown = g.player(Seat::First).board[0].countdown.unwrap();
        let hand = g.player(Seat::First).hand.len();
        let slot = hand_index(&g, card);
        step(&mut g, &db, Action::Play { hand: slot });
        let me = g.player(Seat::First);
        assert_eq!(me.board[0].countdown, Some(countdown - u8::from(fires)));
        assert_eq!(me.hand.len(), hand - 1 + usize::from(fires));
    }
}
