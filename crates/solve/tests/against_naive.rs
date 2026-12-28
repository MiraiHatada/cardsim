//! 表も深さの広げ方も使わない素朴な解き方と比べる。
//!
//! シムの対局から取った小さな局面で、あるか無いかと最短の長さが一致することを確かめる。

mod common;

use cardsim_core::{Action, CardDb, Game, HiddenGame, Phase, Seat};
use cardsim_solve::{Answer, Goal, Question, solve};

use common::*;

/// 素朴な解き方の結果。
#[derive(Clone, Copy, Debug, Default)]
struct Naive {
    /// 目標を達成できる手順のうち最も短いものの長さ。
    win: Option<u32>,
    /// 深さか節の数の上限に当たった。
    cut: bool,
    /// 見えないカードに左右される分岐があった。
    hidden: bool,
}

/// 素朴な解き方。表を使わず、深さを広げず、渡された深さまで全部を再帰で調べる。
/// 見えないカードの扱いは `solve` を呼ばず、テストの側で書く。
fn naive_search(
    db: &CardDb,
    game: &HiddenGame,
    asker: Asker,
    depth: u32,
    budget: &mut usize,
) -> Naive {
    if *budget == 0 {
        return Naive {
            cut: true,
            ..Naive::default()
        };
    }
    *budget -= 1;
    if reaches_goal(game, asker) {
        return Naive {
            win: Some(0),
            ..Naive::default()
        };
    }
    if is_terminal(game, asker.seat) {
        return Naive::default();
    }
    let mut best: Option<u32> = None;
    let mut cut = false;
    let (actions, dropped) = game.legal_actions_with_dropped(db);
    let mut hidden = dropped;
    for action in actions {
        let cost = match action {
            Action::Choose(_) => 0,
            _ => 1,
        };
        if cost > depth {
            cut = true;
            continue;
        }
        let result = naive_action(db, game, action, asker, depth - cost, cost, budget);
        hidden |= result.hidden;
        if let Some(length) = result.win {
            best = Some(best.map_or(length, |old| old.min(length)));
        }
        cut |= result.cut;
    }
    Naive {
        win: best,
        cut,
        hidden,
    }
}

/// 行動のすべての乱数の分岐を調べ、どの分岐でも目標を達成できるときだけ達成できるとする。
fn naive_action(
    db: &CardDb,
    game: &HiddenGame,
    action: Action,
    asker: Asker,
    remaining: u32,
    cost: u32,
    budget: &mut usize,
) -> Naive {
    let mut leaves = Vec::new();
    match every_value(db, game, action, asker, &mut Vec::new(), &mut leaves) {
        Err(Stop::Hidden) => {
            return Naive {
                hidden: true,
                ..Naive::default()
            };
        }
        // 何手かけても達成できない値が1つでもあれば、この行動では達成できない。
        Err(Stop::Never) => return Naive::default(),
        Ok(()) => {}
    }
    let mut longest = 0;
    let mut cut = false;
    let mut hidden = false;
    for (_, leaf) in leaves {
        if reaches_goal(&leaf, asker) {
            continue;
        }
        let child = naive_search(db, &leaf, asker, remaining, budget);
        hidden |= child.hidden;
        match child.win {
            Some(length) => longest = longest.max(length),
            None => {
                cut |= child.cut;
                return Naive {
                    win: None,
                    cut,
                    hidden,
                };
            }
        }
    }
    Naive {
        win: Some(cost.saturating_add(longest)),
        cut,
        hidden,
    }
}

fn is_terminal(game: &HiddenGame, seat: Seat) -> bool {
    match game.phase() {
        Phase::Over(_) | Phase::Mulligan(_) => true,
        Phase::Main(s) => s != seat,
        Phase::Choosing(s) => s != seat,
    }
}

/// `question` の見えないカードの中身を抜いた盤面から、深さ5まで素朴に解く。
fn naive(db: &CardDb, question: &Question, seat: Seat, goal: Goal) -> Naive {
    let game = hide(question);
    let asker = Asker {
        seat,
        turn: game.turn(),
        goal,
    };
    let mut budget = 50_000;
    naive_search(db, &game, asker, 5, &mut budget)
}

/// 問いの立場。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Standpoint {
    Own,
    HandOnly,
}

impl Standpoint {
    fn question(self, game: Game) -> Question {
        match self {
            Self::Own => Question::own(game),
            Self::HandOnly => Question::hand_only(game),
        }
        .expect("the position is inside a turn")
    }

    /// この立場から見えないカードを、丸ごと別のカードに替えた盤面。
    fn replaced(self, game: &Game, seat: Seat) -> Game {
        let mut game = game.clone();
        replace_hidden_cards(&mut game, seat);
        if self == Self::HandOnly {
            replace_own_deck(&mut game, seat);
        }
        game
    }
}

#[test]
fn the_solver_matches_the_naive_search_on_small_positions() {
    let db = db();
    for standpoint in [Standpoint::Own, Standpoint::HandOnly] {
        let mut positions = 0;
        let mut found = 0;
        let mut compared_hidden = 0;
        for seed in 0..8u64 {
            for game in simulate(&db, 100 + seed) {
                let game = reduce(game);
                let seat = match game.phase {
                    Phase::Main(seat) => seat,
                    Phase::Choosing(seat) => seat,
                    _ => continue,
                };
                let question = standpoint.question(game.clone());
                let solution = solve(&db, &question, |_| true);

                // 見えないカードをすべて別のカードに替えても、答えと行動を流した回数は変わらない。
                let replaced = standpoint.question(standpoint.replaced(&game, seat));
                let other = solve(&db, &replaced, |_| true);
                assert_eq!(
                    solution.answer, other.answer,
                    "{standpoint:?}, seed {seed}, turn {}, seat {seat:?}: the answer depends on the hidden cards",
                    game.turn
                );
                assert_eq!(
                    solution.steps, other.steps,
                    "{standpoint:?}, seed {seed}, turn {}, seat {seat:?}: the work depends on the hidden cards",
                    game.turn
                );
                compared_hidden += 1;

                let naive = naive(&db, &question, seat, Goal::Lethal);
                if naive.cut {
                    continue;
                }
                positions += 1;
                match &solution.answer {
                    Answer::Found(plan) => {
                        assert_eq!(
                            naive.win,
                            Some(plan.length()),
                            "{standpoint:?}, seed {seed}, turn {}, seat {seat:?}: the solver found {} actions, the naive {}",
                            game.turn,
                            plan.length(),
                            naive.win.map_or("none".to_string(), |n| n.to_string()),
                        );
                        found += 1;
                    }
                    Answer::NoWin { hidden_branches: _ } => {
                        assert_eq!(
                            naive.win, None,
                            "{standpoint:?}, seed {seed}, turn {}, seat {seat:?}: the naive found a win",
                            game.turn
                        );
                    }
                    Answer::Unknown { .. } => panic!("the solve was not cut off"),
                }
            }
        }
        assert!(
            positions >= 80,
            "{standpoint:?}: too few compared positions: {positions}"
        );
        assert!(
            found >= 8,
            "{standpoint:?}: too few found positions: {found}"
        );
        assert!(
            compared_hidden >= 80,
            "{standpoint:?}: too few positions compared with replaced hidden cards: {compared_hidden}"
        );
        println!(
            "{standpoint:?}: compared {positions} positions with the naive search, {found} found, \
             {compared_hidden} with replaced hidden cards"
        );
    }
}

#[test]
fn the_solver_matches_the_naive_search_when_the_opponents_crest_burns_them() {
    let db = db();
    let mut positions = 0;
    let mut found = 0;
    let mut wins_by_ending_the_turn = 0;
    for seed in 0..8u64 {
        for (index, game) in simulate(&db, 100 + seed).into_iter().enumerate() {
            let mut game = reduce(game);
            let seat = match game.phase {
                Phase::Main(seat) => seat,
                Phase::Choosing(seat) => seat,
                _ => continue,
            };
            set_crest(&mut game, seat.other(), BURNDNITE_CREST);
            // クレストの2ダメージだけで倒せる体力と、攻撃を1回足せば倒せる体力を混ぜる。
            set_life(&mut game, seat.other(), 1 + (index % 3) as i32);
            let question = Question::own(game.clone()).expect("the position is inside a turn");
            let solution = solve(&db, &question, |_| true);

            let naive = naive(&db, &question, seat, Goal::Lethal);
            if naive.cut {
                continue;
            }
            positions += 1;
            match &solution.answer {
                Answer::Found(plan) => {
                    assert_eq!(
                        naive.win,
                        Some(plan.length()),
                        "seed {seed}, turn {}, seat {seat:?}: the solver found {} actions, the naive {}",
                        game.turn,
                        plan.length(),
                        naive.win.map_or("none".to_string(), |n| n.to_string()),
                    );
                    found += 1;
                    if !plan.is_empty() && ends_the_turn_to_win(plan, plan.root()) {
                        wins_by_ending_the_turn += 1;
                    }
                }
                Answer::NoWin { hidden_branches: _ } => {
                    assert_eq!(
                        naive.win, None,
                        "seed {seed}, turn {}, seat {seat:?}: the naive found a win",
                        game.turn
                    );
                }
                Answer::Unknown { .. } => panic!("the solve was not cut off"),
            }
        }
    }
    println!(
        "compared {positions} positions, {found} found, {wins_by_ending_the_turn} of them by ending the turn"
    );
    assert!(positions >= 80, "too few compared positions: {positions}");
    assert!(
        wins_by_ending_the_turn >= 40,
        "too few wins by ending the turn: {wins_by_ending_the_turn}"
    );
}

#[test]
fn the_clear_board_solver_matches_the_naive_search_on_small_positions() {
    let db = db();
    let mut positions = 0;
    let mut found = 0;
    let mut found_with_actions = 0;
    let mut compared_hidden = 0;
    for seed in 0..8u64 {
        for game in simulate(&db, 100 + seed) {
            let game = reduce(game);
            let seat = match game.phase {
                Phase::Main(seat) => seat,
                Phase::Choosing(seat) => seat,
                _ => continue,
            };
            let question = Question::own(game.clone())
                .expect("the position is inside a turn")
                .with_goal(Goal::ClearBoard);
            let solution = solve(&db, &question, |_| true);

            // 相手の見えないカードを丸ごと別のカードに替えても、答えと調べた局面の数は変わらない。
            let mut replaced = game.clone();
            replace_hidden_cards(&mut replaced, seat);
            let other = solve(
                &db,
                &Question::own(replaced)
                    .expect("a turn")
                    .with_goal(Goal::ClearBoard),
                |_| true,
            );
            assert_eq!(
                solution.answer, other.answer,
                "seed {seed}, turn {}, seat {seat:?}: the answer depends on the hidden cards",
                game.turn
            );
            assert_eq!(
                solution.steps, other.steps,
                "seed {seed}, turn {}, seat {seat:?}: the work depends on the hidden cards",
                game.turn
            );
            compared_hidden += 1;

            let naive = naive(&db, &question, seat, Goal::ClearBoard);

            if naive.cut {
                continue;
            }
            positions += 1;
            match &solution.answer {
                Answer::Found(plan) => {
                    assert_eq!(
                        naive.win,
                        Some(plan.length()),
                        "seed {seed}, turn {}, seat {seat:?}: the solver cleared the board in {} actions, the naive {}",
                        game.turn,
                        plan.length(),
                        naive.win.map_or("none".to_string(), |n| n.to_string()),
                    );
                    found += 1;
                    if plan.length() > 0 {
                        found_with_actions += 1;
                    }
                }
                Answer::NoWin { hidden_branches: _ } => {
                    assert_eq!(
                        naive.win, None,
                        "seed {seed}, turn {}, seat {seat:?}: the naive cleared the board",
                        game.turn
                    );
                }
                Answer::Unknown { .. } => panic!("the solve was not cut off"),
            }
        }
    }
    assert!(positions >= 80, "too few compared positions: {positions}");
    assert!(found >= 8, "too few found positions: {found}");
    assert!(
        found_with_actions >= 8,
        "too few found positions that need an action: {found_with_actions}"
    );
    assert!(
        compared_hidden >= 80,
        "too few positions compared with replaced hidden cards: {compared_hidden}"
    );
    println!(
        "compared {positions} positions with the naive search for the clear board, {found} found \
         ({found_with_actions} with actions), {compared_hidden} with replaced hidden cards"
    );
}
