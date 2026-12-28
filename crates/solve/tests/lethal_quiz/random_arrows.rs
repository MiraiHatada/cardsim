//! エルフのクイズ。(card:10313310) の対象がどのように選ばれても勝つ。
//! (card:10503210) とプレイ順を逆にすると、対象の選ばれ方によっては勝てない。
//!
//! 後攻の8ターン目（通算16ターン目）の盤面から16手。

use cardsim_core::{
    CardDb, Evolution, Game, Keywords, Outcome, Phase, ReserveMutation, ReserveZone, Seat, Tribes,
};

use crate::common::*;
use crate::line::{
    Cue, Gauge, Nth, Step, after_moves, gauge, observe_second, play_line, step, try_cues,
};
use crate::measure::{Expected, measure};
use crate::{assert_learns, assert_no_win, assert_wins, both, second_turn};

/// (card:10112210)。【アクト】で味方のフォロワーを+1/+1する。
const ROCK: u32 = 10112210;
/// (card:10503210)。プレイしたカードと同じ元のコストのカードが場にあると、カウントが進む。
const WORLD: u32 = 10503210;
/// (card:90011310)。0コストのスペル。自分のリーダーを1回復する。
const BOUNTY: u32 = 90011310;
/// (card:10112130)。【ファンファーレ】で味方の別のカードを戻し、【超進化時】にPPを3回復する。
const CARBUNCLE: u32 = 10112130;
/// (card:10113130)。味方のフォロワーが場を離れるたびに手札でのコストが下がる。
const BAYLE: u32 = 10113130;
/// (card:10012310)。味方のカードを手札に戻し、相手のフォロワーから無作為に選んだ1体に2ダメージ。
const BUG_ALERT: u32 = 10012310;
/// (card:10662210)。
const SCRIPTURE: u32 = 10662210;
/// (card:90064110)。【守護】。
const CAVALIER: u32 = 90064110;
/// (card:10663210)。
const TOME: u32 = 10663210;
/// (card:10362110)。【守護】。
const SUPPLICANT: u32 = 10362110;
/// (card:10361110)。
const DEVOTEE: u32 = 10361110;
/// 相手のリーダーが持つクレスト。順に(card:10264122)、(card:10364122)、
/// (card:10361112)、(card:10362112)。
const ENEMY_CRESTS: [u32; 4] = [10264122, 10364122, 10361112, 10362112];

const ME: Seat = Seat::Second;
const FOE: Seat = Seat::First;

/// (card:10313310) をプレイする手の番号。
const ARROW_MOVE: usize = 9;

const LINE: [Step<Gauge>; 16] = [
    step(&[Cue::ArmExtraPp], gauge(8, 20)),
    step(&[Cue::Play(BOUNTY)], gauge(8, 20)),
    step(&[Cue::Play(BOUNTY)], gauge(8, 20)),
    step(&[Cue::Play(BOUNTY)], gauge(8, 20)),
    step(
        &[Cue::Play(CARBUNCLE), Cue::ChooseAlly(WORLD)],
        gauge(6, 20),
    ),
    // 同じカードIDのうち左にある方を選ぶので、コスト1の(card:10113130) をプレイできる。
    step(
        &[Cue::Play(BAYLE), Cue::ChooseEnemy(Nth(CAVALIER, 0))],
        gauge(5, 20),
    ),
    step(&[Cue::SuperEvolve(CARBUNCLE)], gauge(8, 20)),
    // これを6枚目にプレイする。次のスペル自身も数えるので【コンボ】は7 [rule:combo.count]。
    step(&[Cue::Play(WORLD)], gauge(7, 20)),
    step(&[Cue::Play(ARROW)], gauge(6, 20)),
    // ぶっとびで相手の体力が1減る [rule:evolve.super-knockout]。
    step(&[Cue::Attack(CARBUNCLE, Nth(SUPPLICANT, 0))], gauge(6, 19)),
    step(&[Cue::Play(RHINOCEROUS)], gauge(3, 19)),
    step(&[Cue::AttackLeader(RHINOCEROUS)], gauge(3, 11)),
    step(
        &[Cue::Play(BUG_ALERT), Cue::ChooseAlly(RHINOCEROUS)],
        gauge(2, 11),
    ),
    // 残りのPPは2で、エクストラPPの1を足して払う [rule:extra-pp.commit]。
    step(&[Cue::Play(RHINOCEROUS)], gauge(0, 11)),
    step(
        &[Cue::Engage(ROCK), Cue::ChooseAlly(RHINOCEROUS)],
        gauge(0, 11),
    ),
    step(&[Cue::AttackLeader(RHINOCEROUS)], gauge(0, 0)),
];

/// 相手の体力が `life` の最初の盤面。
fn quiz(db: &CardDb, life: i32) -> Game {
    let mut game = second_turn(db, 16, 16);
    let player = &mut game.players[ME.index()];
    player.life = 11;
    player.max_pp = 8;
    player.pp = 8;
    player.extra_pp = true;
    player.cemetery = 20;
    set_ep(&mut game, ME, 0, 1);
    let rock = amulet_unit(&mut game, ROCK, 14);
    let mut world = amulet_unit(&mut game, WORLD, 14);
    world.countdown = Some(4);
    game.players[ME.index()].board = vec![rock, world];
    set_hand(
        &mut game,
        ME,
        &[
            RHINOCEROUS,
            BOUNTY,
            BOUNTY,
            BOUNTY,
            BAYLE,
            BAYLE,
            CARBUNCLE,
            ARROW,
            BUG_ALERT,
        ],
    );
    // 左の(card:10113130) はコストが1になっている。
    game.players[ME.index()].hand[4].apply_mutation(
        db,
        ReserveZone::Hand,
        &ReserveMutation::AddCost(-7),
    );
    set_deck(&mut game, ME, &[SPIKE_DRAGON; 19]);

    let ward = Keywords::WARD;
    set_board(
        &mut game,
        FOE,
        &[
            (CAVALIER, 2, 4, ward, 15, Tribes::NONE),
            (SUPPLICANT, 5, 8, ward, 13, Tribes::NONE),
            (DEVOTEE, 0, 4, Keywords::NONE, 15, Tribes::NONE),
        ],
    );
    let mut scripture = amulet_unit(&mut game, SCRIPTURE, 13);
    scripture.countdown = Some(2);
    let mut tome = amulet_unit(&mut game, TOME, 15);
    tome.countdown = Some(1);
    let board = &mut game.players[FOE.index()].board;
    board[1].evolution = Evolution::SuperEvolved;
    board[1].max_life = 9;
    board.insert(0, scripture);
    board.insert(2, tome);
    for crest in ENEMY_CRESTS {
        set_crest(&mut game, FOE, crest);
    }
    game.players[FOE.index()].max_pp = 8;
    set_life(&mut game, FOE, life);
    set_hand(&mut game, FOE, &[FAIRY; 5]);
    set_deck(&mut game, FOE, &[FAIRY; 26]);
    crate::assign_tribes(db, &mut game);
    game
}

/// (card:10362110) の体力。
fn supplicant_life(game: &Game) -> i32 {
    game.players[FOE.index()]
        .board
        .iter()
        .find(|unit| unit.card == cardsim_core::CardId::new(SUPPLICANT))
        .expect("the supplicant is still on the board")
        .life
}

#[test]
fn the_moves_win_however_the_arrows_hit() {
    let db = db();
    for seed in 0..64 {
        let mut game = quiz(&db, 20);
        game.renew_random(seed);
        play_line(&db, &mut game, 1, &LINE[..ARROW_MOVE], observe_second);
        let life = supplicant_life(&game);
        assert!(
            (1..=5).contains(&life),
            "seed {seed}: the supplicant has {life} life"
        );
        play_line(
            &db,
            &mut game,
            ARROW_MOVE + 1,
            &LINE[ARROW_MOVE..],
            observe_second,
        );
        assert_eq!(game.phase, Phase::Over(Outcome::Win(ME)), "seed {seed}");
    }
}

/// プレイ順を逆にすると(card:10313310) の【コンボ】が6になり、対象の選ばれ方によっては勝てない [rule:combo.count]。
#[test]
fn arrows_before_the_world_win_only_with_luck() {
    let db = db();
    let mut order: Vec<&Step<Gauge>> = LINE.iter().collect();
    order.swap(ARROW_MOVE - 2, ARROW_MOVE - 1);
    let wins = (0..64)
        .filter(|&seed| {
            let mut game = quiz(&db, 20);
            game.renew_random(seed);
            order
                .iter()
                .all(|step| try_cues(&db, &mut game, step.cues).is_ok())
                && game.phase == Phase::Over(Outcome::Win(ME))
        })
        .count();
    assert!((1..64).contains(&wins), "{wins} of 64 seeds win");
}

#[test]
#[ignore = "searches the whole quiz up to a step limit; takes long in a release build"]
fn the_whole_quiz_is_never_denied_within_the_step_limit() {
    let db = db();
    let known = u32::try_from(LINE.len()).expect("a short line");
    measure(&db, &own(&quiz(&db, 20)), Expected::Cut(known));
}

#[test]
fn the_last_seven_moves_after_the_arrows_are_solved() {
    let db = db();
    for (name, game) in both(&after_moves(&db, quiz(&db, 20), &LINE[..ARROW_MOVE]), ME) {
        assert_wins(&db, &game, 7, name);
    }
}

#[test]
fn learning_finds_the_last_seven_moves_after_the_arrows() {
    let db = db();
    let game = after_moves(&db, quiz(&db, 20), &LINE[..ARROW_MOVE]);
    assert_learns(&db, &own(&game), 200_000);
}

#[test]
#[ignore = "plays the whole quiz up to 30 million step calls; takes long in a release build"]
fn learning_finds_a_line_however_the_arrows_hit() {
    let db = db();
    assert_learns(&db, &own(&quiz(&db, 20)), 30_000_000);
}

#[test]
fn one_more_life_has_no_win_after_the_arrows() {
    let db = db();
    let mut answers = Vec::new();
    for (name, game) in both(&after_moves(&db, quiz(&db, 21), &LINE[..ARROW_MOVE]), ME) {
        answers.push(assert_no_win(&db, &game, name).0);
    }
    assert_eq!(answers[0], answers[1]);
}
