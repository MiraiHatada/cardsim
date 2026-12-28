//! ウィッチのクイズ。カードを引きつつスペルブーストを進め、引いたカードを使わずに勝つ。
//!
//! 後攻の9ターン目（通算18ターン目）の盤面から9手。

use cardsim_core::{CardDb, Game, Keywords, Outcome, Phase, Seat, Tribes};
use cardsim_solve::{Question, solve};

use crate::common::*;
use crate::line::{Cue, Gauge, Step, gauge, observe_second, play_line, step, try_cues};
use crate::measure::{Expected, hand_only, measure};
use crate::{assert_learns, assert_no_win, assert_same_answer, assert_wins, replaced, second_turn};

/// (card:10031210)。土の印を持つアミュレット。
const CAULDRON: u32 = 10031210;
/// (card:10833310)。2枚引く。Xが5以上なら、自分のリーダーの体力とPPも2ずつ回復する。
const NAPTIME: u32 = 10833310;
/// (card:10834110)。6コスト5/5の【疾走】。Xに応じてトークンを手札に加える。
const TETRA: u32 = 10834110;
/// (card:10132310)。3コストのスペル。
const TEACHINGS: u32 = 10132310;
/// (card:90034340)。相手のフォロワーすべてに5ダメージ。
const DELTA_CANNON: u32 = 90034340;
/// (card:90034350)。選んだ味方のフォロワーは1ターンに2回攻撃できる。
const SEND_PACKING: u32 = 90034350;
/// (card:10254110)。
const GINSETSU: u32 = 10254110;
/// (card:90054130)。【突進】と【守護】。
const FOX: u32 = 90054130;
/// (card:10032120)。コスト10で、この手番には使えない。
const BLAZE_DESTROYER: u32 = 10032120;

const ME: Seat = Seat::Second;
const FOE: Seat = Seat::First;

const LINE: [Step<Gauge>; 9] = [
    step(&[Cue::ArmExtraPp], gauge(9, 16)),
    step(&[Cue::Play(FORESIGHT)], gauge(8, 16)),
    // 先にスペルをプレイしたのでブーストは5回 [rule:spellboost.each-spell]。PPを3払い、2回復する。
    step(&[Cue::Play(NAPTIME)], gauge(7, 16)),
    // スペルブースト20回で(card:90034340) と(card:90034350) を手札に加える。
    step(&[Cue::Play(TETRA)], gauge(1, 16)),
    step(&[Cue::Play(DELTA_CANNON)], gauge(0, 16)),
    // 残りのPPは0で、エクストラPPの1を使う [rule:extra-pp.commit]。
    step(
        &[Cue::Play(SEND_PACKING), Cue::ChooseAlly(TETRA)],
        gauge(0, 16),
    ),
    step(&[Cue::SuperEvolve(TETRA)], gauge(0, 16)),
    step(&[Cue::AttackLeader(TETRA)], gauge(0, 8)),
    step(&[Cue::AttackLeader(TETRA)], gauge(0, 0)),
];

/// 相手の体力が `life` で、自分の山札を `deck` だけにした最初の盤面。
fn quiz(db: &CardDb, life: i32, deck: u32) -> Game {
    let mut game = second_turn(db, 3, 18);
    let player = &mut game.players[ME.index()];
    player.life = 12;
    player.max_pp = 9;
    player.pp = 9;
    player.extra_pp = true;
    set_ep(&mut game, ME, 0, 1);
    let mut cauldron = amulet_unit(&mut game, CAULDRON, 16);
    cauldron.sigils = 3;
    game.players[ME.index()].board = vec![cauldron];
    set_hand(&mut game, ME, &[FORESIGHT, NAPTIME, TETRA, TEACHINGS]);
    let hand = &mut game.players[ME.index()].hand;
    for (slot, boosts) in [(1, 4), (2, 18)] {
        let state = hand[slot].state_mut();
        state.spellboosts = boosts;
        state.x_raised = boosts;
    }
    set_deck(&mut game, ME, &[deck; 20]);

    let fox = (FOX, 2, 3, Keywords::WARD | Keywords::RUSH, 17, Tribes::NONE);
    set_board(
        &mut game,
        FOE,
        &[
            (GINSETSU, 5, 9, Keywords::NONE, 17, Tribes::NONE),
            fox,
            fox,
            fox,
            fox,
        ],
    );
    set_life(&mut game, FOE, life);
    set_hand(&mut game, FOE, &[FAIRY; 5]);
    set_deck(&mut game, FOE, &[FAIRY; 20]);
    crate::assign_tribes(db, &mut game);
    game
}

/// 引いたカードをプレイできない局面と、自分の山札をプレイ可能なカードに替えた局面。
/// 自分の山札を替えるときは相手の手札と山札も替える。
fn positions(db: &CardDb, life: i32) -> [(&'static str, Game); 3] {
    let game = quiz(db, life, BLAZE_DESTROYER);
    let foresight = replaced(&game, ME, FORESIGHT);
    let tetra = replaced(&game, ME, TETRA);
    [
        ("destroyer deck", game),
        ("foresight deck and other enemy cards", foresight),
        ("tetra deck and other enemy cards", tetra),
    ]
}

#[test]
fn the_moves_win_whatever_is_drawn() {
    let db = db();
    for deck in [BLAZE_DESTROYER, FORESIGHT, TETRA, FAIRY] {
        let mut game = quiz(&db, 16, deck);
        play_line(&db, &mut game, 1, &LINE, observe_second);
        assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)), "deck {deck}");
    }
}

#[test]
fn the_first_board_is_solved_in_nine() {
    let db = db();
    for (name, game) in positions(&db, 16) {
        assert_wins(&db, &game, 9, name);
    }
}

#[test]
fn learning_finds_a_line_in_the_whole_quiz() {
    let db = db();
    for (_, game) in positions(&db, 16) {
        assert_learns(&db, &own(&game), 300_000);
    }
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_nine_from_the_first_board() {
    let db = db();
    let game = quiz(&db, 16, BLAZE_DESTROYER);
    measure(&db, &own(&game), Expected::Win(9));
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn one_more_life_has_no_win_in_the_whole_quiz() {
    let db = db();
    let game = quiz(&db, 17, BLAZE_DESTROYER);
    measure(&db, &own(&game), Expected::NoWin);
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_nine_without_knowing_the_own_deck() {
    let db = db();
    let game = quiz(&db, 16, BLAZE_DESTROYER);
    measure(&db, &hand_only(game), Expected::Win(9));
}

/// 「手札だけの本人」の立場では、自分の山札の中身を替えても答えと行動を流した回数は変わらない。
#[test]
fn the_own_deck_does_not_change_the_hand_only_answer() {
    let db = db();
    let [fairy, destroyer] = [FAIRY, BLAZE_DESTROYER].map(|deck| {
        let question = Question::hand_only(quiz(&db, 16, deck)).expect("a question inside a turn");
        let solution = solve(&db, &question, |_| true);
        (solution.answer, solution.steps)
    });
    assert_eq!(fairy, destroyer);
}

#[test]
fn one_more_life_has_no_win_from_the_first_board() {
    let db = db();
    let answers = positions(&db, 17).map(|(name, game)| assert_no_win(&db, &game, name).0);
    assert_same_answer(&answers);
}

/// (card:10833310) を先にプレイすると、スペルブーストが5回に達せず、体力もPPも回復しない [rule:resolve.if-covers-rest]。
#[test]
fn naptime_first_has_no_win() {
    let db = db();
    let mut answers = Vec::new();
    for (name, mut game) in positions(&db, 16) {
        try_cues(&db, &mut game, &[Cue::Play(NAPTIME)]).expect("naptime can be played first");
        assert_eq!(game.players[ME.index()].pp, 6, "{name}");
        answers.push(assert_no_win(&db, &game, name).0);
    }
    assert_same_answer(&answers);
}
