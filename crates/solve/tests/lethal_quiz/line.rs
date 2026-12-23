//! カードIDから手札や場の番号を求め、合法手に含まれる行動だけを指す。

use core::fmt::Debug;

use cardsim_core::{Action, CardDb, CardId, Game, Pick, Target};

/// 相手の場のカードをカードIDと出た順で指定する。第2欄は同じカードIDの中での番号（古い順、0オリジン） [rule:order.board]。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Nth(pub(crate) u32, pub(crate) usize);

/// 行動の指定。同じカードIDが複数あれば、手札では一番左、味方の場では最も古いカードを指す [rule:order.board]。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Cue {
    ArmExtraPp,
    Play(u32),
    Engage(u32),
    SuperEvolve(u32),
    Attack(u32, Nth),
    AttackLeader(u32),
    ChooseAlly(u32),
    ChooseHand(u32),
    ChooseEnemy(Nth),
    ChooseEnemyLeader,
    ChooseMode(usize),
    EndTurn,
}

/// 手順の1手。プレイや【アクト】に伴う選択も `cues` に含める。`after` は指した直後の盤面の値。
pub(crate) struct Step<T> {
    pub(crate) cues: &'static [Cue],
    pub(crate) after: T,
}

pub(crate) const fn step<T>(cues: &'static [Cue], after: T) -> Step<T> {
    Step { cues, after }
}

/// 各手の直後に確かめる自分のPPと相手の体力。`pp` が `None` なら、PPは確かめない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gauge {
    pp: Option<u8>,
    enemy_life: i32,
}

pub(crate) const fn gauge(pp: u8, enemy_life: i32) -> Gauge {
    Gauge {
        pp: Some(pp),
        enemy_life,
    }
}

/// 相手のターンに入った後の値。自分のPPは確かめない。
pub(crate) const fn life_only(enemy_life: i32) -> Gauge {
    Gauge {
        pp: None,
        enemy_life,
    }
}

/// 後攻のPPと先攻リーダーの体力を取り出す。`expected` のPPが `None` ならPPは取り出さない。
pub(crate) fn observe_second(_: &CardDb, game: &Game, expected: &Gauge) -> Gauge {
    let [first, second] = &game.players;
    Gauge {
        pp: expected.pp.map(|_| second.pp),
        enemy_life: first.life,
    }
}

/// `cue` を現在の局面での行動に変換する。行動するプレイヤーや指定のカードが無ければ `None`。
fn action(game: &Game, cue: Cue) -> Option<Action> {
    let seat = game.deciding_seat()?;
    let me = &game.players[seat.index()];
    let foe = &game.players[seat.other().index()];
    let held = |card: u32| me.hand.iter().position(|c| c.card() == CardId::new(card));
    let ally = |card: u32| me.board.iter().position(|u| u.card == CardId::new(card));
    let enemy = |Nth(card, nth): Nth| {
        foe.board
            .iter()
            .enumerate()
            .filter(|(_, u)| u.card == CardId::new(card))
            .nth(nth)
            .map(|(index, _)| index)
    };
    Some(match cue {
        Cue::ArmExtraPp => Action::ArmExtraPp,
        Cue::Play(card) => Action::Play { hand: held(card)? },
        Cue::Engage(card) => Action::Engage { unit: ally(card)? },
        Cue::SuperEvolve(card) => Action::SuperEvolve { unit: ally(card)? },
        Cue::Attack(attacker, target) => Action::Attack {
            attacker: ally(attacker)?,
            target: Target::Follower(enemy(target)?),
        },
        Cue::AttackLeader(attacker) => Action::Attack {
            attacker: ally(attacker)?,
            target: Target::Leader,
        },
        Cue::ChooseAlly(card) => Action::Choose(Pick::Ally(ally(card)?)),
        Cue::ChooseHand(card) => Action::Choose(Pick::Hand(held(card)?)),
        Cue::ChooseEnemy(target) => Action::Choose(Pick::Enemy(enemy(target)?)),
        Cue::ChooseEnemyLeader => Action::Choose(Pick::EnemyLeader),
        Cue::ChooseMode(mode) => Action::Choose(Pick::Mode(mode)),
        Cue::EndTurn => Action::EndTurn,
    })
}

/// `cues` を順に指す。指せない行動があれば、その行動を返して止める。
pub(crate) fn try_cues(db: &CardDb, game: &mut Game, cues: &[Cue]) -> Result<(), Cue> {
    for &cue in cues {
        let action = action(game, cue)
            .filter(|action| game.legal_actions(db).contains(action))
            .ok_or(cue)?;
        game.step(db, action).map_err(|_| cue)?;
    }
    Ok(())
}

/// `steps` を順に指し、各手の直後に盤面の値を確かめる。失敗時に表示する手の番号は `first` から数える。
pub(crate) fn play_line<T: PartialEq + Debug>(
    db: &CardDb,
    game: &mut Game,
    first: usize,
    steps: &[Step<T>],
    observe: impl Fn(&CardDb, &Game, &T) -> T,
) {
    for (number, step) in (first..).zip(steps) {
        if let Err(cue) = try_cues(db, game, step.cues) {
            panic!("move {number}: {cue:?} is not legal");
        }
        assert_eq!(
            observe(db, game, &step.after),
            step.after,
            "after move {number}"
        );
    }
}

/// `steps` を順に指して途中の局面を作る。各手の期待値は確かめない。
pub(crate) fn after_moves<T>(db: &CardDb, mut game: Game, steps: &[Step<T>]) -> Game {
    for (number, step) in (1..).zip(steps) {
        if let Err(cue) = try_cues(db, &mut game, step.cues) {
            panic!("move {number}: {cue:?} is not legal");
        }
    }
    game
}
