//! `learn` が返す手順と打ち切りの判定を確かめる。

mod common;

use cardsim_core::effect::{Event, Target};
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Effect, Game, Keywords, OptionReveal, Phase, Seat,
    Tribes, TurnSide, Watch,
};
use cardsim_solve::{Answer, Goal, Plan, Question, Solution, learn, solve};

use common::*;

/// 行動を `limit` 回実行したら打ち切る `learn`。
fn learn_within(db: &CardDb, question: &Question, seed: u64, limit: u64) -> Solution {
    learn(db, question, seed, |steps| steps < limit)
}

/// `solution` に手順があれば、乱数の値をすべて試して検証し、乱数の種を変えた対局でも手順をたどる。
fn assert_the_answer_holds(db: &CardDb, question: &Question, solution: &Solution, name: &str) {
    match &solution.answer {
        Answer::Found(plan) => {
            assert_every_branch_wins(db, question, plan, name);
            for seed in 0..8 {
                follow(db, question, plan, seed, name);
            }
        }
        Answer::Unknown { tested: 0 } => {}
        answer => panic!("{name}: `learn` answers {answer:?}"),
    }
}

fn found(solution: &Solution) -> Option<&Plan> {
    match &solution.answer {
        Answer::Found(plan) => Some(plan),
        _ => None,
    }
}

#[test]
fn a_found_line_wins_on_every_branch() {
    let db = db();
    for (name, game, shortest) in found_positions(&db) {
        let question = own(&game);
        let solution = learn_within(&db, &question, 0, 100_000);
        let plan = found(&solution)
            .unwrap_or_else(|| panic!("{name}: no line in {} step calls", solution.steps));
        assert!(
            plan.length() >= shortest,
            "{name}: shorter than the shortest"
        );
        assert_the_answer_holds(&db, &question, &solution, name);
    }
}

#[test]
fn a_clear_board_line_is_found_and_wins() {
    let db = db();
    let mut found_with_actions = 0;
    for seed in 0..4u64 {
        for game in simulate(&db, 100 + seed) {
            let game = reduce(game);
            if !matches!(game.phase, Phase::Main(_) | Phase::Choosing(_)) {
                continue;
            }
            let question = Question::own(game)
                .expect("the position is inside a turn")
                .with_goal(Goal::ClearBoard);
            let exact = solve(&db, &question, |_| true);
            let Some(plan) = found(&exact) else {
                continue;
            };
            if plan.is_empty() {
                continue;
            }
            let solution = learn_within(&db, &question, seed, 100_000);
            assert!(
                found(&solution).is_some(),
                "seed {seed}: `solve` clears the board but `learn` does not"
            );
            assert_the_answer_holds(&db, &question, &solution, "clear board");
            found_with_actions += 1;
        }
    }
    assert!(
        found_with_actions >= 4,
        "too few positions to clear: {found_with_actions}"
    );
}

#[test]
fn a_position_without_a_win_is_never_found() {
    let db = db();
    let mut positions = 0;
    for seed in 0..4u64 {
        for game in simulate(&db, 100 + seed) {
            let game = reduce(game);
            if !matches!(game.phase, Phase::Main(_) | Phase::Choosing(_)) {
                continue;
            }
            let question = own(&game);
            if !matches!(solve(&db, &question, |_| true).answer, Answer::NoWin { .. }) {
                continue;
            }
            positions += 1;
            for learn_seed in 0..3 {
                let solution = learn_within(&db, &question, learn_seed, 2_000);
                assert_eq!(
                    solution.answer,
                    Answer::Unknown { tested: 0 },
                    "seed {seed}, turn {}: there is no win",
                    game.turn
                );
            }
        }
    }
    assert!(
        positions >= 40,
        "too few positions without a win: {positions}"
    );
}

/// 相手の手札に何が加わるかで勝ち筋が分かれ、その中身は本人に分からない。
#[test]
fn a_line_that_depends_on_the_opponents_secret_is_never_found() {
    let (db, game) = secret_choice_position();
    for seed in 0..4 {
        let solution = learn_within(&db, &own(&game), seed, 2_000);
        assert_eq!(solution.answer, Answer::Unknown { tested: 0 });
    }
}

/// (card:10313310) が【守護】に当たれば勝ち、もう1体に当たれば勝てない局面。
fn a_coin_toss(db: &CardDb) -> Game {
    let mut game = base_game(db, 40);
    game.turn = 5;
    set_hand(&mut game, Seat::First, &[ARROW]);
    set_board(
        &mut game,
        Seat::First,
        &[(FAIRY, 1, 1, Keywords::NONE, 4, Tribes::PIXIE)],
    );
    set_board(
        &mut game,
        Seat::Second,
        &[
            (WHITE_FOX, 1, 1, Keywords::WARD, 0, Tribes::NONE),
            (FAIRY, 1, 1, Keywords::NONE, 0, Tribes::PIXIE),
        ],
    );
    set_life(&mut game, Seat::Second, 1);
    game
}

#[test]
fn a_line_that_wins_only_with_luck_is_not_found() {
    let db = db();
    let question = own(&a_coin_toss(&db));
    assert!(matches!(
        solve(&db, &question, |_| true).answer,
        Answer::NoWin { .. }
    ));
    for seed in 0..8 {
        let solution = learn_within(&db, &question, seed, 2_000);
        assert_eq!(
            solution.answer,
            Answer::Unknown { tested: 0 },
            "seed {seed}"
        );
    }
}

/// 自分のターン終了時に両リーダーからランダムに1人を選び、20ダメージを与えるフォロワー。
const GAMBLER: u32 = 999_301;

/// 決着のついた分岐には続きが無い。負けた分岐を除外すると、運が良ければ勝てるだけの手順を返してしまう。
#[test]
fn a_gamble_that_can_lose_the_game_is_not_found() {
    let mut db = db();
    let damage = |target| Effect::Damage(target, 20.into());
    db.insert(CardDef {
        id: CardId::new(GAMBLER),
        name: "test".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::RandomOptions(
                OptionReveal::Both,
                1,
                vec![damage(Target::EnemyLeader), damage(Target::OwnLeader)],
            ),
        )],
        ..Default::default()
    });
    let mut game = base_game(&db, 40);
    game.turn = 5;
    set_board(
        &mut game,
        Seat::First,
        &[(GAMBLER, 1, 1, Keywords::NONE, 4, Tribes::NONE)],
    );
    let question = own(&game);
    assert!(matches!(
        solve(&db, &question, |_| true).answer,
        Answer::NoWin { .. }
    ));
    for seed in 0..8 {
        let solution = learn_within(&db, &question, seed, 2_000);
        assert_eq!(
            solution.answer,
            Answer::Unknown { tested: 0 },
            "seed {seed}"
        );
    }
}

#[test]
fn the_same_seed_gives_the_same_answer_and_the_same_work() {
    let db = db();
    for (name, game, _) in found_positions(&db) {
        let question = own(&game);
        let first = learn_within(&db, &question, 3, 100_000);
        let second = learn_within(&db, &question, 3, 100_000);
        assert_eq!(first, second, "{name}");
    }
}

#[test]
fn no_action_runs_after_the_search_is_told_to_stop() {
    let db = db();
    let question = own(&a_coin_toss(&db));
    for limit in [0, 1, 7, 100] {
        let mut calls = Vec::new();
        // `false` を1回だけ返す。打ち切り後も探索を続けると呼び出し回数と実行回数が増える。
        let solution = learn(&db, &question, 0, |steps| {
            calls.push(steps);
            calls.len() != limit + 1
        });
        assert_eq!(calls.len(), limit + 1, "limit {limit}: {calls:?}");
        assert_eq!(solution.steps, limit as u64);
        assert_eq!(solution.answer, Answer::Unknown { tested: 0 });
    }
}
