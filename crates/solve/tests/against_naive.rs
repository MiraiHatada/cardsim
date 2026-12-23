//! 表も深さの広げ方も使わない素朴な解き方と比べる。
//!
//! シムの対局から取った小さな局面で、あるか無いかと最短の長さが一致することを確かめる。

mod common;

use cardsim_core::{
    Action, ActionError, CardDb, CardId, Game, Outcome, Phase, RandomClass, RandomRequest,
    RandomValue, Seat,
};
use cardsim_solve::{Answer, Goal, Next, NodeId, Plan, Question, solve};

use common::*;

/// 素朴な解き方の結果。
#[derive(Clone, Copy, Debug, Default)]
struct Naive {
    /// 目標を達成できる手順のうち最も短いものの長さ。
    win: Option<u32>,
    /// 深さか節の数の上限に当たった。
    cut: bool,
    /// 中身の見えないカードの乱数に当たる分岐があった。
    hidden: bool,
}

/// 乱数の値の分岐で、先へ進めない理由。
#[derive(Clone, Copy, Debug)]
enum Stop {
    /// この値では何手かけても達成できない。
    Never,
    /// 中身の見えないカードの値。
    Hidden,
}

/// 素朴な解き方。表を使わず、深さを広げず、渡された深さまで全部を再帰で調べる。目標はリーサル。
fn naive_search(
    db: &CardDb,
    game: &Game,
    seat: Seat,
    turn: u32,
    depth: u32,
    budget: &mut usize,
) -> Naive {
    naive_search_with_goal(db, game, seat, turn, depth, Goal::Lethal, budget)
}

/// 目標を指定した素朴な解き方。表を使わず、深さを広げず、渡された深さまで全部を再帰で調べる。
fn naive_search_with_goal(
    db: &CardDb,
    game: &Game,
    seat: Seat,
    turn: u32,
    depth: u32,
    goal: Goal,
    budget: &mut usize,
) -> Naive {
    if *budget == 0 {
        return Naive {
            cut: true,
            ..Naive::default()
        };
    }
    *budget -= 1;
    if reaches_goal(game, seat, goal) {
        return Naive {
            win: Some(0),
            ..Naive::default()
        };
    }
    if is_terminal(game, seat) {
        return Naive::default();
    }
    let mut best: Option<u32> = None;
    let mut cut = false;
    let mut hidden = false;
    for action in game.legal_actions(db) {
        let cost = match action {
            Action::Choose(_) => 0,
            _ => 1,
        };
        if cost > depth {
            cut = true;
            continue;
        }
        let result = naive_action(
            db,
            game,
            action,
            seat,
            turn,
            depth - cost,
            cost,
            goal,
            budget,
        );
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
#[expect(
    clippy::too_many_arguments,
    reason = "the recursion carries the action, the goal, the values and the budget"
)]
fn naive_action(
    db: &CardDb,
    game: &Game,
    action: Action,
    seat: Seat,
    turn: u32,
    remaining: u32,
    cost: u32,
    goal: Goal,
    budget: &mut usize,
) -> Naive {
    let mut values = Vec::new();
    let mut leaves = Vec::new();
    match naive_values(db, game, action, seat, turn, &mut values, &mut leaves) {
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
    for leaf in leaves {
        if reaches_goal(&leaf, seat, goal) {
            continue;
        }
        let child = naive_search_with_goal(db, &leaf, seat, turn, remaining, goal, budget);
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

/// 行動の乱数の値をすべて並べ、終わった盤面を `leaves` に置く。
/// 中身の見えないカードの値は `Stop::Hidden`、この値では何手かけても達成できないなら `Stop::Never`。
fn naive_values(
    db: &CardDb,
    game: &Game,
    action: Action,
    seat: Seat,
    turn: u32,
    values: &mut Vec<RandomValue>,
    leaves: &mut Vec<Game>,
) -> Result<(), Stop> {
    let mut trial = game.clone();
    trial.give_values(values.clone());
    match trial.step(db, action) {
        Ok(()) => {
            leaves.push(trial);
            Ok(())
        }
        Err(ActionError::NeedsValue(request)) => {
            // 相手のターンに入った後は、見えないカードの乱数だけ打ち切る。公開の乱数と山札切れは処理を続ける。
            if request.turn != turn && is_hidden(&request, seat) {
                return Err(Stop::Never);
            }
            let candidates: Vec<RandomValue> = if request.any_deck_card && request.seat != seat {
                // 相手の山札の全部から1枚引くだけの乱数は、何を引いても目標を達成できるかは変わらない。
                // 先頭の1枚で代表させて先へ進む。
                vec![request.candidates[0].clone()]
            } else if is_hidden(&request, seat) {
                return Err(Stop::Hidden);
            } else {
                let mut seen: Vec<RandomValue> = Vec::new();
                for candidate in &request.candidates {
                    if !seen.contains(candidate) {
                        seen.push(candidate.clone());
                    }
                }
                seen
            };
            for value in candidates {
                values.push(value);
                naive_values(db, game, action, seat, turn, values, leaves)?;
                values.pop();
            }
            Ok(())
        }
        Err(ActionError::Illegal) => panic!("{action:?} was legal but rejected"),
        Err(ActionError::Unseen { .. }) => panic!("{action:?} asked an unseen card"),
        Err(ActionError::RandomValue) => panic!("the values do not follow the request"),
    }
}

/// 中身の見えないカードの乱数か。`solve` と同じ決まりで判定する。
fn is_hidden(request: &RandomRequest, seat: Seat) -> bool {
    let by_request = request.class != RandomClass::Public
        && request.seat != seat
        && !request
            .candidates
            .iter()
            .all(|candidate| matches!(candidate, RandomValue::DeckOut { .. }));
    by_request
        || request
            .candidates
            .iter()
            .any(|candidate| is_hidden_value(candidate, seat))
}

fn is_hidden_value(value: &RandomValue, seat: Seat) -> bool {
    match value {
        RandomValue::HandCard { seat: owner, .. } | RandomValue::DeckCard { seat: owner, .. } => {
            *owner != seat
        }
        _ => false,
    }
}

/// 解くプレイヤーの勝ちか。相手の最初の入力待ちで探索が止まるので、ここで判定する決着はすべて問いの範囲内にある。
fn is_win(game: &Game, seat: Seat) -> bool {
    matches!(game.phase, Phase::Over(Outcome::Win(winner)) if winner == seat)
}

/// この局面で目標を達成したか。`solve` の判定を呼ばず、テストの側で書く。
fn reaches_goal(game: &Game, seat: Seat, goal: Goal) -> bool {
    if is_win(game, seat) {
        // 勝てば相手の場は意味を失うので、フォロワーを全部いなくする目標でも勝ちを達成と数える。
        return true;
    }
    match goal {
        Goal::Lethal => false,
        // ターン終了を選ぶ前の自分の入力待ちで判定する。処理中の選択待ちとアミュレットは対象外。
        Goal::ClearBoard => {
            matches!(game.phase, Phase::Main(s) if s == seat)
                && game
                    .player(seat.other())
                    .board
                    .iter()
                    .all(|unit| !unit.is_follower() || unit.is_dead())
        }
    }
}

fn is_terminal(game: &Game, seat: Seat) -> bool {
    match game.phase {
        Phase::Over(_) | Phase::Mulligan(_) => true,
        Phase::Main(s) => s != seat,
        Phase::Choosing(s) => s != seat,
    }
}

/// 合法手を一様に選ぶ対局から、各ターンの初めの局面を集める。
fn simulate(db: &CardDb, seed: u64) -> Vec<Game> {
    let cards = [
        FAIRY,
        QUICKBLADER,
        FORESIGHT,
        WHITE_FOX,
        GARDEN,
        ARROW,
        FIRE_LIZARD,
        MARAUDER,
    ];
    let deck: Vec<CardId> = (0..40)
        .map(|i| CardId::new(cards[i % cards.len()]))
        .collect();
    let mut game = Game::new(db, [deck.clone(), deck], seed).expect("a valid game");
    let mut out = Vec::new();
    let mut last_turn = [u32::MAX; 2];
    let mut rng = seed;
    for _ in 0..400 {
        if game.deciding_seat().is_none() {
            break;
        }
        if let Phase::Main(seat) = game.phase
            && game.turn != last_turn[seat.index()]
        {
            last_turn[seat.index()] = game.turn;
            out.push(game.clone());
        }
        let actions = game.legal_actions(db);
        if actions.is_empty() {
            break;
        }
        rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let index = (rng >> 33) as usize % actions.len();
        if game.step(db, actions[index]).is_err() {
            break;
        }
    }
    out
}

/// 手札・場・デッキを、素朴な解き方が終わる大きさまで小さくする。
fn reduce(mut game: Game) -> Game {
    for seat in [Seat::First, Seat::Second] {
        let player = &mut game.players[seat.index()];
        player.hand.truncate(2);
        let deck: Vec<_> = player.deck.iter().take(3).cloned().collect();
        player.deck = deck.into();
        player.board.truncate(2);
        player.max_pp = 10;
        player.pp = 10;
        player.ep = 0;
        player.sep = 0;
        player.turns_taken = 5;
        player.extra_pp = false;
        player.extra_pp_armed = false;
        player.evolved_this_turn = false;
        player.leader_marks = cardsim_core::Timed::new();
        player.deck_bottom = cardsim_core::DeckBottom::Reaper;
    }
    game.pending = None;
    game
}

#[test]
fn the_solver_matches_the_naive_search_on_small_positions() {
    let db = db();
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
            let question = Question::own(game.clone()).expect("the position is inside a turn");
            let solution = solve(&db, &question, |_| true).expect("the position is supported");

            // 相手の見えないカードを丸ごと別のカードに替えても、答えと調べた局面の数は変わらない。
            let mut replaced = game.clone();
            replace_hidden_cards(&mut replaced, seat);
            let other = solve(&db, &Question::own(replaced).expect("a turn"), |_| true)
                .expect("the position is supported");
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

            let mut budget = 50_000;
            let naive = naive_search(&db, &game, seat, game.turn, 5, &mut budget);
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
    assert!(positions >= 80, "too few compared positions: {positions}");
    assert!(found >= 8, "too few found positions: {found}");
    assert!(
        compared_hidden >= 80,
        "too few positions compared with replaced hidden cards: {compared_hidden}"
    );
    println!(
        "compared {positions} positions with the naive search, {found} found, \
         {compared_hidden} with replaced hidden cards"
    );
}

/// 手順に「ターン終了」で勝つ分岐があるか。
fn ends_the_turn_to_win(plan: &Plan, node: NodeId) -> bool {
    let node = plan.node(node);
    node.branches.iter().any(|branch| match branch.next {
        Next::Win => node.action == Action::EndTurn,
        Next::Node(next) => ends_the_turn_to_win(plan, next),
    })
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
            let solution = solve(&db, &question, |_| true).expect("the position is supported");

            let mut budget = 50_000;
            let naive = naive_search(&db, &game, seat, game.turn, 5, &mut budget);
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
            let solution = solve(&db, &question, |_| true).expect("the position is supported");

            // 相手の見えないカードを丸ごと別のカードに替えても、答えと調べた局面の数は変わらない。
            let mut replaced = game.clone();
            replace_hidden_cards(&mut replaced, seat);
            let other = solve(
                &db,
                &Question::own(replaced)
                    .expect("a turn")
                    .with_goal(Goal::ClearBoard),
                |_| true,
            )
            .expect("the position is supported");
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

            let mut budget = 50_000;
            let naive = naive_search_with_goal(
                &db,
                &game,
                seat,
                game.turn,
                5,
                Goal::ClearBoard,
                &mut budget,
            );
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
