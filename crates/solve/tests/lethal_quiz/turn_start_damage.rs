//! ドラゴンのクイズ。自分のターン中には決着せず、相手のターン開始時にクレストのダメージで勝つ。
//!
//! 後攻の8ターン目（通算16ターン目）の盤面から8手。

use cardsim_core::{
    CardDb, Evolution, Game, Keywords, Outcome, Phase, ReserveMutation, ReserveZone, Seat, Tribes,
};

use crate::common::*;
use crate::line::{
    Cue, Gauge, Nth, Step, after_moves, gauge, life_only, observe_second, play_line, step,
};
use crate::measure::{Expected, hand_only, measure};
use crate::{
    assert_finds, assert_learns, assert_no_win, assert_same_answer, assert_wins, both, second_turn,
};

/// (card:10344122)。
const GALMIEUX_CREST: u32 = 10344122;
/// (card:10344120)。
const GALMIEUX: u32 = 10344120;
/// (card:10644120)。手札から捨てると同じカードが場に出る。
/// 超進化すると(card:90044330) を手札に3枚加える。
const VORLALAI: u32 = 10644120;
/// (card:10643310)。
const BEHEADING_BLADES: u32 = 10643310;
/// (card:10642310)。手札を1枚捨て、相手のフォロワー1枚を破壊する。
const SPILLING_RED: u32 = 10642310;
/// (card:10644110)。7コストの【疾走】。手札を1枚捨て、(card:10642310) を2枚加える。
const SAGATSUMATSU: u32 = 10644110;
/// (card:90044330)。捨てると相手のリーダーに1ダメージ。
const DEPTHS: u32 = 90044330;
/// (card:10634110)。【ドレイン】。
const SHYMM: u32 = 10634110;
/// (card:10634112)。
const SHYMM_CREST: u32 = 10634112;
/// (card:10631110)。【突進】。
const CRYSTALSPAWN: u32 = 10631110;
/// (card:10144112)。持ち主のターン開始時に1ダメージ。
const FLAME_CREST: u32 = 10144112;

const ME: Seat = Seat::Second;
const FOE: Seat = Seat::First;

const LINE: [Step<Gauge>; 8] = [
    // 捨てたカードの効果で別の(card:10644120) が場に出る。
    step(
        &[
            Cue::Play(SPILLING_RED),
            Cue::ChooseHand(VORLALAI),
            Cue::ChooseEnemy(Nth(SHYMM, 0)),
        ],
        gauge(9, 11),
    ),
    step(&[Cue::SuperEvolve(VORLALAI)], gauge(9, 11)),
    // ぶっとびで相手の体力が1減る [rule:evolve.super-knockout]。
    step(&[Cue::Attack(VORLALAI, Nth(CRYSTALSPAWN, 0))], gauge(9, 10)),
    step(
        &[Cue::Play(SAGATSUMATSU), Cue::ChooseHand(DEPTHS)],
        gauge(2, 9),
    ),
    step(
        &[
            Cue::Play(SPILLING_RED),
            Cue::ChooseHand(DEPTHS),
            Cue::ChooseEnemy(Nth(SHYMM, 0)),
        ],
        gauge(1, 8),
    ),
    step(
        &[
            Cue::Play(SPILLING_RED),
            Cue::ChooseHand(DEPTHS),
            Cue::ChooseEnemy(Nth(CRYSTALSPAWN, 0)),
        ],
        gauge(0, 7),
    ),
    step(&[Cue::AttackLeader(SAGATSUMATSU)], gauge(0, 2)),
    // 相手のターン開始時にクレストで2ダメージ [rule:turn-start.crests-first]。
    step(&[Cue::EndTurn], life_only(0)),
];

/// 相手の体力が `life` の初期盤面。`burn` を指定した場合は相手のリーダーにそのクレストを加える。
fn quiz(db: &CardDb, life: i32, burn: Option<u32>) -> Game {
    let mut game = second_turn(db, 3, 16);
    let player = &mut game.players[ME.index()];
    player.life = 18;
    player.max_pp = 10;
    player.pp = 10;
    set_ep(&mut game, ME, 0, 1);
    set_crest(&mut game, ME, GALMIEUX_CREST);
    set_hand(
        &mut game,
        ME,
        &[
            GALMIEUX,
            VORLALAI,
            VORLALAI,
            BEHEADING_BLADES,
            SPILLING_RED,
            SPILLING_RED,
            SAGATSUMATSU,
        ],
    );
    // (card:10643310) はコストが3になっている。
    game.players[ME.index()].hand[3].apply_mutation(
        db,
        ReserveZone::Hand,
        &ReserveMutation::AddCost(-4),
    );
    set_deck(&mut game, ME, &[FAIRY; 26]);

    set_board(
        &mut game,
        FOE,
        &[
            (SHYMM, 4, 5, Keywords::DRAIN, 13, Tribes::NONE),
            (SHYMM, 1, 2, Keywords::DRAIN, 15, Tribes::NONE),
            (CRYSTALSPAWN, 1, 1, Keywords::RUSH, 15, Tribes::NONE),
            (CRYSTALSPAWN, 1, 1, Keywords::RUSH, 15, Tribes::NONE),
        ],
    );
    game.players[FOE.index()].board[0].evolution = Evolution::SuperEvolved;
    set_crest(&mut game, FOE, SHYMM_CREST);
    if let Some(crest) = burn {
        set_crest(&mut game, FOE, crest);
    }
    game.players[FOE.index()].max_pp = 8;
    set_ep(&mut game, FOE, 1, 0);
    set_life(&mut game, FOE, life);
    set_hand(&mut game, FOE, &[FAIRY; 7]);
    set_deck(&mut game, FOE, &[FAIRY; 21]);
    crate::assign_tribes(db, &mut game);
    game
}

#[test]
fn the_moves_win_at_the_opponents_turn_start() {
    let db = db();
    let mut game = quiz(&db, 11, Some(BURNDNITE_CREST));
    play_line(&db, &mut game, 1, &LINE, observe_second);
    assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)));
    assert_eq!(game.turn, 17);
}

#[test]
fn without_the_burndnite_crest_two_life_remain() {
    let db = db();
    let game = after_moves(&db, quiz(&db, 11, None), &LINE);
    assert_eq!(game.players[FOE.index()].life, 2);
    assert_eq!(game.phase, Phase::Main(FOE));
}

#[test]
fn without_the_crest_nine_life_falls_to_the_last_attack() {
    let db = db();
    let game = after_moves(&db, quiz(&db, 9, None), &LINE[..7]);
    assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)));
    assert_eq!(game.turn, 16);
}

#[test]
fn the_one_damage_crest_wins_from_ten_life() {
    let db = db();
    let game = after_moves(&db, quiz(&db, 10, Some(FLAME_CREST)), &LINE);
    assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)));
    assert_eq!(game.turn, 17);
}

#[test]
fn after_the_super_knockout_the_last_five_moves_are_solved() {
    let db = db();
    let start = quiz(&db, 11, Some(BURNDNITE_CREST));
    for (name, game) in both(&after_moves(&db, start, &LINE[..3]), ME) {
        assert_wins(&db, &game, 5, name);
    }
}

#[test]
fn one_more_life_has_no_win_after_the_super_knockout() {
    let db = db();
    let start = quiz(&db, 12, Some(BURNDNITE_CREST));
    let mut answers = Vec::new();
    for (name, game) in both(&after_moves(&db, start, &LINE[..3]), ME) {
        answers.push(assert_no_win(&db, &game, name).0);
    }
    assert_same_answer(&answers);
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_eight_from_the_first_board() {
    let db = db();
    let game = quiz(&db, 11, Some(BURNDNITE_CREST));
    measure(&db, &own(&game), Expected::Win(8));
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn one_more_life_has_no_win_in_the_whole_quiz() {
    let db = db();
    let game = quiz(&db, 12, Some(BURNDNITE_CREST));
    measure(&db, &own(&game), Expected::NoWin);
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_eight_without_knowing_the_own_deck() {
    let db = db();
    let game = quiz(&db, 11, Some(BURNDNITE_CREST));
    measure(&db, &hand_only(game), Expected::Win(8));
}

/// 1手目を指した後は最短で残り7手。相手のターン開始時に勝つので、最後の手は「ターン終了」。
#[test]
fn a_line_ending_the_turn_is_found_after_the_first_move() {
    let db = db();
    let start = quiz(&db, 11, Some(BURNDNITE_CREST));
    let game = after_moves(&db, start, &LINE[..1]);
    let plan = assert_finds(&db, &own(&game), 7, 300_000);
    assert!(ends_the_turn_to_win(&plan, plan.root()));
}

#[test]
fn learning_finds_a_line_ending_the_turn_after_the_super_knockout() {
    let db = db();
    let start = quiz(&db, 11, Some(BURNDNITE_CREST));
    let game = after_moves(&db, start, &LINE[..3]);
    assert_learns(&db, &own(&game), 300_000);
}
