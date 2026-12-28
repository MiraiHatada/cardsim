//! 実戦のリーサルクイズを使った回帰テスト。
//!
//! 途中の局面は最初の盤面から手順を指して作る。期待値は公式の文面から手で数える。
//! 相手の手札と両方の山札を替えても `solve` の勝敗判定と勝ちまでの手数が変わらないことを確かめる。
//! 「手札だけの本人」の立場でも「本人」と同じ手数で勝てることを確かめる。
//! 最初の盤面からの探索を測るテストには問ごとに `#[ignore]` を付け、[`measure`] で答えと測定値を1行に出力する。

#[path = "../common/mod.rs"]
mod common;
mod line;
mod measure;

mod bounced_rhinoceros;
mod enhance_by_pp;
mod random_arrows;
mod spellboost_draws;
mod turn_start_damage;

use std::mem;

use cardsim_core::{CardDb, CardId, Game, Phase, ReserveCard, Seat};
use cardsim_solve::{Answer, Plan, Question, Solution, learn, solve};

use common::*;

/// 通算 `turn` ターン目に後攻が行動する局面のひな型。`turn` は偶数。
fn second_turn(db: &CardDb, seed: u64, turn: u32) -> Game {
    let mut game = base_game(db, seed);
    game.turn = turn;
    game.phase = Phase::Main(Seat::Second);
    for player in &mut game.players {
        player.turns_taken = turn / 2;
    }
    game
}

/// 場の各カードに定義どおりのタイプを書き込む。
fn assign_tribes(db: &CardDb, game: &mut Game) {
    for player in &mut game.players {
        for unit in &mut player.board {
            unit.tribes = db.get(unit.card).tribes;
        }
    }
}

/// `me` から見えないカードの中身を替えた局面。
/// 相手の手札と山札は `replace_hidden_cards` で替え、自分の山札は `own` で埋める。
fn replaced(game: &Game, me: Seat, own: u32) -> Game {
    let mut game = game.clone();
    replace_hidden_cards(&mut game, me);
    for card in &mut game.players[me.index()].deck {
        *card = ReserveCard::with_state(card.id, CardId::new(own), mem::take(card.state_mut()));
    }
    game
}

/// `game` と、見えないカードの中身を替えた局面。
fn both(game: &Game, me: Seat) -> [(&'static str, Game); 2] {
    [
        ("as given", game.clone()),
        ("other hidden cards", replaced(game, me, GARDEN)),
    ]
}

/// 打ち切らずに解く。
fn solved(db: &CardDb, game: &Game) -> Solution {
    solve(db, &own(game), |_| true)
}

/// 「本人」と「手札だけの本人」のどちらでも、解の手数が `length` で、返された手順を指すと勝てることを確かめる。
/// 「本人」の探索で行動を流した回数を返す。
fn assert_wins(db: &CardDb, game: &Game, length: u32, name: &str) -> u64 {
    assert_wins_hand_only(db, game, length, name);
    assert_wins_for(db, &own(game), length, name)
}

/// 「手札だけの本人」の立場で、解の手数が `length` で、返された手順を指すと勝てることを確かめる。
fn assert_wins_hand_only(db: &CardDb, game: &Game, length: u32, name: &str) {
    let question = Question::hand_only(game.clone()).expect("a question inside a turn");
    assert_wins_for(db, &question, length, &format!("{name}, hand only"));
}

/// 解の手数が `length` で、返された手順を指すと勝てることを確かめる。探索で行動を流した回数を返す。
fn assert_wins_for(db: &CardDb, question: &Question, length: u32, name: &str) -> u64 {
    let solution = solve(db, question, |_| true);
    let Answer::Found(ref plan) = solution.answer else {
        panic!("{name}: {length} moves win: {:?}", solution.answer);
    };
    assert_eq!(plan.length(), length, "{name}");
    follow(db, question, plan, 0, name);
    solution.steps
}

/// 勝ち筋が無いことを確かめ、答えと探索中に指した手の総数を返す。
fn assert_no_win(db: &CardDb, game: &Game, name: &str) -> (Answer, u64) {
    let solution = solved(db, game);
    assert_find_gives_up(db, &own(game), name);
    assert!(
        matches!(solution.answer, Answer::NoWin { .. }),
        "{name}: there is no win: {:?}",
        solution.answer
    );
    (solution.answer, solution.steps)
}

/// 見えないカードの中身を替えた局面どうしで、答えが中身まで同じことを確かめる。
fn assert_same_answer(answers: &[Answer]) {
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "the answer depends on hidden cards: {answers:?}"
    );
}

/// 行動の実行回数を `max_steps` 回に制限しても `find` が勝ち筋を見つけることを確かめる。`shortest` は最短の手数。
fn assert_finds(db: &CardDb, question: &Question, shortest: u32, max_steps: u64) -> Plan {
    let found = find_within(db, question, max_steps);
    let plan = plan_of(&found)
        .unwrap_or_else(|| panic!("no line in {} step calls", found.steps))
        .clone();
    assert!(plan.length() >= shortest, "shorter than the shortest win");
    follow(db, question, &plan, 0, "found line");
    plan
}

/// 行動の実行回数を `max_steps` 回に制限しても `learn` が勝ち筋を見つけ、その手順がどの分岐でも勝つことを確かめる。
fn assert_learns(db: &CardDb, question: &Question, max_steps: u64) {
    let solution = learn(db, question, 0, |steps| steps < max_steps);
    let Answer::Found(ref plan) = solution.answer else {
        panic!("no line in {} step calls", solution.steps);
    };
    assert_every_branch_wins(db, question, plan, "learned line");
    follow(db, question, plan, 0, "learned line");
}
