//! 見えない札の中身を替えても、見つけた手順で勝てることを確かめる。
//!
//! 探索で中身を抜いた札にランダムに選んだカードを入れ、乱数も引き直して最後まで指す。

mod common;

use cardsim_core::{CardDb, Game, Keywords, Phase, Seat, Tribes};
use cardsim_solve::{Answer, Question, solve};

use common::*;

#[test]
fn a_found_plan_wins_whatever_is_in_the_unseen_cards() {
    let db = db();
    let found = replay_every_found_plan(&db, positions(&db, 3), 6);
    assert!(found >= 30, "too few found positions: {found}");
    // 相手だけが知る選択で勝ち筋が分かれる局面。手順を見つけたら、詰め直した盤面のどれかで負ける。
    let (db, game) = secret_choice_position();
    let secret = vec![("a secret choice of the opponent".to_string(), game)];
    replay_every_found_plan(&db, secret, 6);
}

/// 局面と詰め方を増やした版。手で回す。
#[test]
#[ignore = "takes long"]
fn a_found_plan_wins_on_many_stuffed_boards() {
    let db = db();
    let found = replay_every_found_plan(&db, positions(&db, 40), 200);
    println!("replayed {found} found positions");
}

/// 自分の山札を知らずに勝てるなら、知っていても同じ手数以下で勝てる。
/// どの局面も【直接召喚】の条件を満たすカードを持たない。
#[test]
fn a_win_without_knowing_the_own_deck_is_a_win_with_it() {
    let db = db();
    let mut found = 0;
    for (name, game) in positions(&db, 8) {
        let hand_only = Question::hand_only(game.clone()).expect("a question inside a turn");
        let Answer::Found(without) = solve(&db, &hand_only, |_| true).answer else {
            continue;
        };
        found += 1;
        let answer = solve(&db, &own(&game), |_| true).answer;
        let Answer::Found(with) = answer else {
            panic!("{name}: the win disappears when the deck is known: {answer:?}");
        };
        assert!(
            with.length() <= without.length(),
            "{name}: knowing the deck makes the plan longer"
        );
    }
    assert!(found >= 30, "too few found positions: {found}");
}

/// 両方の立場で勝ち筋を探し、見つけた手順の数を返す。各手順を `boards` 通りの盤面で指す。
fn replay_every_found_plan(db: &CardDb, positions: Vec<(String, Game)>, boards: u64) -> usize {
    let pool = filler_pool(db);
    let mut found = 0;
    for (name, game) in positions {
        let standpoints = [
            ("own", own(&game)),
            (
                "hand only",
                Question::hand_only(game).expect("a question inside a turn"),
            ),
        ];
        for (standpoint, question) in standpoints {
            let Answer::Found(plan) = solve(db, &question, |_| true).answer else {
                continue;
            };
            found += 1;
            for seed in 0..boards {
                let board = stuffed(&question, &pool, seed);
                follow_on(
                    db,
                    board,
                    &plan,
                    &format!("{name} {standpoint} board {seed}"),
                );
            }
        }
    }
    found
}

fn positions(db: &CardDb, seeds: u64) -> Vec<(String, Game)> {
    let mut out: Vec<(String, Game)> = found_positions(db)
        .into_iter()
        .map(|(name, game, _)| (name.to_string(), game))
        .collect();
    out.extend(cost_condition_positions(db));
    // 合法手を一様に選ぶ対局の局面。勝ち筋のある局面が出るように、相手の体力を小さくし、半分にはクレストを付与する。
    for seed in 0..seeds {
        for (index, game) in simulate(db, 100 + seed).into_iter().enumerate() {
            let mut game = reduce(game);
            let (Phase::Main(seat) | Phase::Choosing(seat)) = game.phase else {
                continue;
            };
            if index % 2 == 0 {
                set_crest(&mut game, seat.other(), BURNDNITE_CREST);
            }
            set_life(&mut game, seat.other(), 1 + (index % 4) as i32);
            out.push((format!("seed {seed} index {index}"), game));
        }
    }
    out
}

/// 相手の見えない手札の中身を尋ねる条件を通らないと勝てない局面。
/// 中身を尋ねた分岐を勝ちと数えれば、詰め直した盤面で勝てない手順ができる。
fn cost_condition_positions(db: &CardDb) -> Vec<(String, Game)> {
    // (card:10502120) の【進化時】で【守護】を破壊できるかは、相手の手札の元のコストしだい。
    let mut held = base_game(db, 36);
    held.turn = 7;
    set_hand(&mut held, Seat::First, &[GUNBAI, BATTLE_MERCHANT]);
    set_board(
        &mut held,
        Seat::First,
        &[(FAIRY, 3, 4, Keywords::NONE, 4, Tribes::PIXIE)],
    );
    set_board(
        &mut held,
        Seat::Second,
        &[(FAIRY, 1, 20, Keywords::WARD, 0, Tribes::PIXIE)],
    );
    set_hand(&mut held, Seat::Second, &[FAIRY, FAIRY, FAIRY]);
    set_ep(&mut held, Seat::First, 1, 0);
    set_life(&mut held, Seat::Second, 1);
    vec![("a cost condition on the unseen hand".to_string(), held)]
}
