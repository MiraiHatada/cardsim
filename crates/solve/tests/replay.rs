//! 見つかった手順を、値を与えず seed の乱数で指して勝つ。

mod common;

use std::collections::BTreeSet;

use cardsim_core::{CardId, Event, Outcome, Phase, RandomValue};
use cardsim_solve::{Answer, Next, Plan, Question, solve};

use common::*;

#[test]
fn a_found_plan_wins_with_seeded_values() {
    let db = db();
    // 相手が山札から引いたカードを集める。手順の分岐は何を引いても適合するので、違うカードが出る seed でも通る。
    let mut drawn_kinds: BTreeSet<CardId> = BTreeSet::new();
    let mut with_enemy_draw = 0;
    for (name, game) in found_positions(&db) {
        let question = own(&game);
        let solution = solve(&db, &question, |_| true).expect("the position is supported");
        let Answer::Found(plan) = solution.answer else {
            panic!("{name} must be found: {:?}", solution.answer);
        };
        let mut drawn = Vec::new();
        // 手順を多くの seed で指す。出た値で手順の分岐をたどる。
        for seed in 0..32u64 {
            drawn.extend(follow(&db, &question, &plan, seed, name));
        }
        if !drawn.is_empty() {
            with_enemy_draw += 1;
        }
        drawn_kinds.extend(drawn);
    }
    assert!(
        with_enemy_draw > 0,
        "the positions include draws for the enemy"
    );
    assert!(
        drawn_kinds.len() > 1,
        "the seeds draw different cards for the enemy: {drawn_kinds:?}"
    );
}

/// `plan` を `seed` の乱数でルートからたどる。値を与えず、記録に出た値で分岐を選ぶ。
/// 相手が山札から引いたカードを返す。
fn follow(
    db: &cardsim_core::CardDb,
    question: &Question,
    plan: &Plan,
    seed: u64,
    name: &str,
) -> Vec<CardId> {
    let root_turn = question.game().turn;
    let (Phase::Main(solver) | Phase::Choosing(solver)) = question.game().phase else {
        panic!("the question is not inside a turn");
    };
    let mut game = question.game().clone();
    game.renew_random(seed);
    let mut node = plan.root();
    let mut counted = 0u32;
    let mut drawn = Vec::new();
    loop {
        let action = plan.node(node).action;
        let start = game.trace().expect("the question is sealed").len();
        game.step(db, action).expect("the plan is legal");
        if !matches!(action, cardsim_core::Action::Choose(_)) {
            counted += 1;
        }
        let recorded: Vec<RandomValue> = game
            .trace()
            .expect("the question is sealed")
            .events()
            .skip(start)
            .filter_map(|event| match event {
                Event::Random { value, .. } => Some(value.truth.clone()),
                _ => None,
            })
            .collect();
        for value in &recorded {
            if let RandomValue::DeckCard { seat, card, .. } = value
                && *seat != solver
            {
                drawn.push(*card);
            }
        }
        let branch = plan
            .node(node)
            .branches
            .iter()
            .find(|branch| branch.matches(&recorded))
            .unwrap_or_else(|| panic!("{name} seed {seed}: no branch for the values {recorded:?}"));
        assert!(
            counted <= plan.length(),
            "{name} seed {seed}: {counted} actions is longer than the plan"
        );
        match branch.next {
            Next::Node(next) => node = next,
            Next::Win => {
                assert_eq!(
                    game.phase,
                    Phase::Over(Outcome::Win(solver)),
                    "{name} seed {seed}: the plan says a win but the game is {:?}",
                    game.phase
                );
                assert_eq!(game.turn, root_turn, "{name} seed {seed}: the turn changed");
                return drawn;
            }
        }
    }
}
