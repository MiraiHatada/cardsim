//! ロイヤルのクイズ。先にPPを使い、【エンハンス_6】を働かせずにプレイする。
//!
//! 後攻の7ターン目（通算14ターン目）から11手。初期PPの8にはエクストラPPの1を含める。

use cardsim_core::{CardDb, Evolution, Game, Keywords, Outcome, Phase, Seat, Tribes};
use cardsim_solve::Answer;

use crate::common::*;
use crate::line::{Cue, Gauge, Nth, Step, after_moves, gauge, observe_second, play_line, step};
use crate::measure::{Expected, hand_only, measure};
use crate::{assert_finds, assert_learns, assert_no_win, assert_wins, both, second_turn};

/// (card:10124130)。2/2。超進化すると【疾走】を持つ。
const KAGEMITSU: u32 = 10124130;
/// (card:10124110)。5コスト3/5の【疾走】。
const ALBERT: u32 = 10124110;
/// (card:10322210)。1コストのアミュレット。【アクト】で財宝を2枚加える。
const LAIR: u32 = 10322210;
/// (card:10424110)。4コスト3/2の【突進】。
/// 【ファンファーレ】で同じフォロワーを出す。【エンハンス_6】ならプレイした方に【疾走】、効果で出た方に【必殺】を付与する。
const ZETA: u32 = 10424110;
/// (card:10324122)。財宝のプレイでカウントが1減る。
/// カウントが0になると【ラストワード】で(card:90024310) を手札に加える。
const OCTRIS_CREST: u32 = 10324122;
/// (card:10403110)。
const GRAN: u32 = 10403110;
/// (card:10031210)。土の印を持つアミュレット。
const CAULDRON: u32 = 10031210;
/// (card:90021310)。相手のフォロワーかリーダーに1ダメージ。
const GILDED_BLADE: u32 = 90021310;
/// (card:90024310)。相手の場とリーダーへの割りふりダメージは合計4点。
const REMNANT: u32 = 90024310;

const ME: Seat = Seat::Second;
const FOE: Seat = Seat::First;

const LINE: [Step<Gauge>; 11] = [
    step(&[Cue::Play(QUICKBLADER)], gauge(7, 11)),
    step(&[Cue::Play(LAIR)], gauge(6, 11)),
    step(&[Cue::Engage(LAIR), Cue::ChooseMode(0)], gauge(6, 11)),
    step(
        &[Cue::Play(GILDED_BLADE), Cue::ChooseEnemyLeader],
        gauge(5, 10),
    ),
    // PPが5なので【エンハンス_6】は働かず、4PPで2体が場に出る [rule:cost.enhance]。
    step(&[Cue::Play(ZETA)], gauge(1, 10)),
    step(&[Cue::Attack(ZETA, Nth(GRAN, 0))], gauge(1, 10)),
    // 先に攻撃した方は戦闘で破壊されたので、同じカードIDで残った方を指せる。
    step(&[Cue::Attack(ZETA, Nth(GRAN, 0))], gauge(1, 10)),
    // 相手の場にフォロワーが無いので、4ダメージはすべてリーダーに向かう [rule:damage.distribute-with-leader]。
    step(&[Cue::Play(REMNANT)], gauge(0, 6)),
    step(&[Cue::SuperEvolve(KAGEMITSU)], gauge(0, 6)),
    step(&[Cue::AttackLeader(KAGEMITSU)], gauge(0, 1)),
    step(&[Cue::AttackLeader(QUICKBLADER)], gauge(0, 0)),
];

/// 相手の体力が `life` の最初の盤面。
fn quiz(db: &CardDb, life: i32) -> Game {
    let mut game = second_turn(db, 7, 14);
    let player = &mut game.players[ME.index()];
    player.life = 18;
    player.max_pp = 7;
    player.pp = 8;
    player.cemetery = 8;
    set_ep(&mut game, ME, 1, 1);
    let turn = game.turn;
    set_board(
        &mut game,
        ME,
        &[(KAGEMITSU, 2, 2, Keywords::NONE, turn, Tribes::NONE)],
    );
    set_hand(&mut game, ME, &[QUICKBLADER, ALBERT, LAIR, ZETA]);
    set_deck(&mut game, ME, &[FAIRY; 28]);
    set_crest(&mut game, ME, OCTRIS_CREST);
    game.players[ME.index()].leader_area.crests[0].countdown = Some(1);

    set_board(
        &mut game,
        FOE,
        &[(GRAN, 5, 4, Keywords::NONE, 10, Tribes::NONE)],
    );
    game.players[FOE.index()].board[0].evolution = Evolution::Evolved;
    let mut cauldron = amulet_unit(&mut game, CAULDRON, 10);
    cauldron.sigils = 4;
    game.players[FOE.index()].board.push(cauldron);
    game.players[FOE.index()].max_pp = 7;
    set_life(&mut game, FOE, life);
    set_hand(&mut game, FOE, &[FAIRY; 5]);
    set_deck(&mut game, FOE, &[FAIRY; 27]);
    crate::assign_tribes(db, &mut game);
    game
}

#[test]
fn the_moves_of_the_quiz_win() {
    let db = db();
    let mut game = quiz(&db, 11);
    play_line(&db, &mut game, 1, &LINE, observe_second);
    assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)));
}

#[test]
fn after_the_lair_gives_the_loot_the_last_eight_moves_are_solved() {
    let db = db();
    for (name, game) in both(&after_moves(&db, quiz(&db, 11), &LINE[..3]), ME) {
        assert_wins(&db, &game, 8, name);
    }
}

#[test]
fn one_more_life_has_no_win_after_the_lair() {
    let db = db();
    for (name, game) in both(&after_moves(&db, quiz(&db, 12), &LINE[..3]), ME) {
        let (answer, _) = assert_no_win(&db, &game, name);
        assert_eq!(
            answer,
            Answer::NoWin {
                hidden_branches: false
            },
            "{name}"
        );
    }
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_eleven_from_the_first_board() {
    let db = db();
    measure(&db, &own(&quiz(&db, 11)), Expected::Win(11));
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn one_more_life_has_no_win_in_the_whole_quiz() {
    let db = db();
    measure(&db, &own(&quiz(&db, 12)), Expected::NoWin);
}

#[test]
#[ignore = "searches the whole quiz; takes long in a release build"]
fn the_whole_quiz_wins_in_eleven_without_knowing_the_own_deck() {
    let db = db();
    measure(&db, &hand_only(quiz(&db, 11)), Expected::Win(11));
}

#[test]
fn a_line_is_found_in_the_whole_quiz_within_the_step_limit() {
    let db = db();
    assert_finds(&db, &own(&quiz(&db, 11)), 11, 300_000);
}

#[test]
fn learning_finds_a_line_in_the_whole_quiz() {
    let db = db();
    assert_learns(&db, &own(&quiz(&db, 11)), 300_000);
}
