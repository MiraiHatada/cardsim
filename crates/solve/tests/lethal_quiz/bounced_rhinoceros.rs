//! エルフのクイズ。相手の【バリア】と【守護】を突破し、(card:10113140) を出し直して勝つ。
//!
//! 先攻8ターン目の盤面から17手。

use cardsim_core::{
    CardDb, CardId, Evolution, Game, Keywords, Outcome, Phase, ReserveMutation, ReserveZone, Seat,
    Tribes, Unit,
};
use cardsim_solve::{Answer, solve};

use crate::common::*;
use crate::line::{Cue, Nth, Step, after_moves, play_line, step};
use crate::measure::{Expected, measure};
use crate::{assert_learns, assert_no_win, assert_same_answer, assert_wins, both};

/// (card:10113210)。3コストのアミュレット。【アクト】で自身を破壊し、味方の別のカードを手札に戻す。
const STAFF: u32 = 10113210;
/// (card:10112210)。2コストのアミュレット。【アクト】で自身を破壊し、味方のフォロワーを+1/+1する。
const ROCK: u32 = 10112210;
/// (card:10031210)。土の印を持つアミュレット。
const CAULDRON: u32 = 10031210;
/// (card:10234120)。6コスト5/5。
const NORMAN: u32 = 10234120;
/// (card:90031120)。3コスト3/3、【守護】。
const GOLEM: u32 = 90031120;
/// (card:90011310)。0コストのスペル。自分のリーダーの体力を1回復する。
const BOUNTY: u32 = 90011310;
/// (card:10112130)。2コスト2/2。【ファンファーレ】で味方の別のカードを手札に戻し、【超進化時】にPPを3回復する。
const CARBUNCLE: u32 = 10112130;
/// (card:10113130)。8コスト4/4。手札にある間は味方のフォロワーが場を離れるたびにコストが1下がる。
const BAYLE: u32 = 10113130;
/// (card:10012110)。1コスト1/1。【コンボ】3以上でプレイすると相手のフォロワーに3ダメージ [rule:combo.count]。
const MAY: u32 = 10012110;

/// 各手の直後に確かめる盤面の値。
#[derive(Debug, PartialEq)]
struct After {
    pp: u8,
    combo: u8,
    enemy_life: i32,
    /// 相手の場に残る(card:90031120) の【バリア】の有無。場の番号順に並べる。
    golem_barriers: &'static [bool],
    /// 手札の(card:10113130) のコスト。手札に無ければ `None`。
    bayle_cost: Option<u8>,
    /// 場の(card:10113140) の攻撃力と体力。場に無ければ `None`。
    rhino: Option<(i32, i32)>,
}

const fn after(
    pp: u8,
    combo: u8,
    enemy_life: i32,
    golem_barriers: &'static [bool],
    bayle_cost: Option<u8>,
    rhino: Option<(i32, i32)>,
) -> After {
    After {
        pp,
        combo,
        enemy_life,
        golem_barriers,
        bayle_cost,
        rhino,
    }
}

/// 2体の(card:90031120) のうち、新しい方（1番）を先に、古い方（0番）を後に攻撃する。
const LINE: [Step<After>; 17] = [
    // 1〜3手目：(card:90011310) を3枚使い切る。
    step(
        &[Cue::Play(BOUNTY)],
        after(8, 1, 20, &[true, true], Some(3), None),
    ),
    step(
        &[Cue::Play(BOUNTY)],
        after(8, 2, 20, &[true, true], Some(3), None),
    ),
    step(
        &[Cue::Play(BOUNTY)],
        after(8, 3, 20, &[true, true], Some(3), None),
    ),
    // 4手目：(card:90011110) をプレイ。
    step(
        &[Cue::Play(FAIRY)],
        after(7, 4, 20, &[true, true], Some(3), None),
    ),
    // 5手目：(card:90011110) で1体目のゴーレムを攻撃。
    // ゴーレムは【バリア】を失い [rule:damage.leader-barrier]、攻撃側は破壊される。
    step(
        &[Cue::Attack(FAIRY, Nth(GOLEM, 1))],
        after(7, 4, 20, &[true, false], Some(2), None),
    ),
    // 6手目：(card:10012110) で1体目のゴーレムを破壊。
    step(
        &[Cue::Play(MAY), Cue::ChooseEnemy(Nth(GOLEM, 1))],
        after(6, 5, 20, &[true], Some(2), None),
    ),
    // 7手目：(card:10112130) で(card:10012110) を戻す。
    step(
        &[Cue::Play(CARBUNCLE), Cue::ChooseAlly(MAY)],
        after(4, 6, 20, &[true], Some(1), None),
    ),
    // 8手目：(card:10112130) を超進化。
    step(
        &[Cue::SuperEvolve(CARBUNCLE)],
        after(7, 6, 20, &[true], Some(1), None),
    ),
    // 9手目：(card:10012110) で2体目のゴーレムの【バリア】を剥がす。
    step(
        &[Cue::Play(MAY), Cue::ChooseEnemy(Nth(GOLEM, 0))],
        after(6, 7, 20, &[false], Some(1), None),
    ),
    // 10手目：(card:10113140) をプレイ。
    step(
        &[Cue::Play(RHINOCEROUS)],
        after(3, 8, 20, &[false], Some(1), Some((8, 2))),
    ),
    // 11手目：(card:10112210) の【アクト】で(card:10113140) を強化。
    step(
        &[Cue::Engage(ROCK), Cue::ChooseAlly(RHINOCEROUS)],
        after(3, 8, 20, &[false], Some(1), Some((9, 3))),
    ),
    // 12手目：(card:10112130) で2体目のゴーレムを破壊。
    // ぶっとびで相手の体力が1減る [rule:evolve.super-knockout]。
    step(
        &[Cue::Attack(CARBUNCLE, Nth(GOLEM, 0))],
        after(3, 8, 19, &[], Some(1), Some((9, 3))),
    ),
    // 13手目：(card:10113140) でリーダーを攻撃。
    step(
        &[Cue::AttackLeader(RHINOCEROUS)],
        after(3, 8, 10, &[], Some(1), Some((9, 3))),
    ),
    // 14手目：(card:10113210) の【アクト】で(card:10113140) を戻す。
    step(
        &[Cue::Engage(STAFF), Cue::ChooseAlly(RHINOCEROUS)],
        after(3, 8, 10, &[], Some(0), None),
    ),
    // 15手目：(card:10113130) で(card:10234120) に4ダメージ。
    step(
        &[Cue::Play(BAYLE), Cue::ChooseEnemy(Nth(NORMAN, 0))],
        after(3, 9, 10, &[], None, None),
    ),
    // 16手目：(card:10113140) を出し直す。
    step(
        &[Cue::Play(RHINOCEROUS)],
        after(0, 10, 10, &[], None, Some((10, 2))),
    ),
    // 17手目：(card:10113140) でリーダーを攻撃して勝つ。
    step(
        &[Cue::AttackLeader(RHINOCEROUS)],
        after(0, 10, 0, &[], None, Some((10, 2))),
    ),
];

/// 場に置くフォロワー。`evolved` なら進化した状態にする。IDは `Game::alloc_id` で振る。
fn follower(
    game: &mut Game,
    card: u32,
    atk: i32,
    life: i32,
    keywords: Keywords,
    evolved: bool,
) -> Unit {
    set_board(
        game,
        Seat::Second,
        &[(card, atk, life, keywords, 12, Tribes::NONE)],
    );
    let mut unit = game.players[Seat::Second.index()]
        .board
        .pop()
        .expect("the follower just placed");
    if evolved {
        unit.evolution = Evolution::Evolved;
    }
    unit
}

/// 先攻の8ターン目（通算15ターン目）の盤面。
/// 撮影からは両者のデッキと相手の手札の中身が分からないため、(card:90011110) で埋める。
fn quiz(db: &CardDb) -> Game {
    let mut game = base_game(db, 80);
    game.turn = 15;
    game.players[Seat::First.index()].turns_taken = 8;
    game.players[Seat::Second.index()].turns_taken = 7;

    let me = &mut game.players[Seat::First.index()];
    me.life = 17;
    me.max_pp = 8;
    me.pp = 8;
    set_ep(&mut game, Seat::First, 0, 2);
    let staff = amulet_unit(&mut game, STAFF, 13);
    let rock = amulet_unit(&mut game, ROCK, 13);
    game.players[Seat::First.index()].board = vec![staff, rock];
    set_hand(
        &mut game,
        Seat::First,
        &[
            BOUNTY,
            BOUNTY,
            CARBUNCLE,
            BAYLE,
            RHINOCEROUS,
            FAIRY,
            BOUNTY,
            ROCK,
            MAY,
        ],
    );
    // (card:10113130) はコストが3になっている。
    game.players[Seat::First.index()].hand[3].apply_mutation(
        db,
        ReserveZone::Hand,
        &ReserveMutation::AddCost(-5),
    );
    set_deck(&mut game, Seat::First, &[FAIRY; 23]);

    let mut cauldron = amulet_unit(&mut game, CAULDRON, 12);
    cauldron.sigils = 5;
    // 進化した5/5は7/7 [rule:evolve.bonus]。ダメージを受けて体力が2まで減っている。
    let mut norman = follower(&mut game, NORMAN, 7, 2, Keywords::NONE, true);
    norman.max_life = 7;
    let golem_keywords = Keywords::WARD | Keywords::BARRIER;
    let second_golem = follower(&mut game, GOLEM, 3, 3, golem_keywords, false);
    let first_golem = follower(&mut game, GOLEM, 3, 3, golem_keywords, false);
    game.players[Seat::Second.index()].board = vec![cauldron, norman, second_golem, first_golem];
    set_hand(&mut game, Seat::Second, &[FAIRY; 6]);
    set_deck(&mut game, Seat::Second, &[FAIRY; 24]);
    crate::assign_tribes(db, &mut game);
    game
}

/// 盤面から期待値と比較する項目を取り出す。
fn observe(db: &CardDb, game: &Game, _: &After) -> After {
    let me = &game.players[Seat::First.index()];
    let enemy = &game.players[Seat::Second.index()];
    let barriers: Vec<bool> = enemy
        .board
        .iter()
        .filter(|unit| unit.card == CardId::new(GOLEM))
        .map(|unit| unit.keywords.contains(Keywords::BARRIER))
        .collect();
    let golem_barriers: &'static [bool] = match barriers[..] {
        [] => &[],
        [false] => &[false],
        [true] => &[true],
        [false, true] => &[false, true],
        [true, false] => &[true, false],
        [true, true] => &[true, true],
        _ => panic!("unexpected golems: {barriers:?}"),
    };
    After {
        pp: me.pp,
        combo: me.combo,
        enemy_life: enemy.life,
        golem_barriers,
        bayle_cost: me
            .hand
            .iter()
            .find(|card| card.card() == CardId::new(BAYLE))
            .map(|card| card.cost(db.get(card.card()))),
        rhino: me
            .board
            .iter()
            .find(|unit| unit.card == CardId::new(RHINOCEROUS))
            .map(|unit| (unit.atk, unit.life)),
    }
}

/// 最初の盤面から `count` 手を指した局面。
fn position(db: &CardDb, count: usize) -> Game {
    after_moves(db, quiz(db), &LINE[..count])
}

#[test]
fn the_moves_of_the_quiz_win() {
    let db = db();
    let mut game = quiz(&db);
    play_line(&db, &mut game, 1, &LINE, observe);
    assert_eq!(game.phase, Phase::Over(Outcome::Win(Seat::First)));
    // (card:10113130) の4ダメージで(card:10234120) も破壊されている。
    let left: Vec<CardId> = game.players[Seat::Second.index()]
        .board
        .iter()
        .map(|unit| unit.card)
        .collect();
    assert_eq!(left, [CardId::new(CAULDRON)]);
}

#[test]
fn the_last_seven_moves_are_solved_in_seven() {
    let db = db();
    for (name, game) in both(&position(&db, 10), Seat::First) {
        assert_wins(&db, &game, 7, name);
    }
}

#[test]
fn learning_finds_the_last_seven_moves() {
    let db = db();
    assert_learns(&db, &own(&position(&db, 10)), 200_000);
}

#[test]
#[ignore = "plays the whole quiz up to 30 million step calls; takes long in a release build"]
fn learning_finds_a_line_in_the_whole_quiz() {
    let db = db();
    assert_learns(&db, &own(&quiz(&db)), 30_000_000);
}

/// 残り6手で相手のリーダーにちょうど20ダメージ。
/// ぶっとびの1点 [rule:evolve.super-knockout] と(card:10113140) の攻撃2回（9点と10点）。
#[test]
fn the_last_six_moves_tell_one_point_of_life_apart() {
    let db = db();
    let exact = position(&db, 11);
    let mut over = exact.clone();
    set_life(&mut over, Seat::Second, 21);

    for (name, game) in both(&exact, Seat::First) {
        assert_wins(&db, &game, 6, name);
    }
    for (name, game) in both(&over, Seat::First) {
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
#[ignore = "searches the whole quiz up to a step limit; takes long in a release build"]
fn the_whole_quiz_is_never_denied_within_the_step_limit() {
    let db = db();
    let known = u32::try_from(LINE.len()).expect("a short line");
    measure(&db, &own(&quiz(&db)), Expected::Cut(known));
}

/// 最初の盤面からの探索を途中で打ち切ると「無い」ではなく「分からない」と答える。
#[test]
fn the_whole_quiz_cut_short_is_unknown() {
    let db = db();
    let mut answers = Vec::new();
    for (name, game) in both(&quiz(&db), Seat::First) {
        let solution = solve(&db, &own(&game), |steps| steps < 10_000);
        assert!(
            matches!(solution.answer, Answer::Unknown { .. }),
            "{name}: the search is cut short: {:?}",
            solution.answer
        );
        answers.push(solution.answer);
    }
    assert_same_answer(&answers);
}
