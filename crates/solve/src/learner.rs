//! 手順を繰り返し試し、評価の高い手順に含まれる手を選びやすくする（入れ子の方策適応、NRPA）。
//!
//! [`find`](crate::find) は深さ優先なので、序盤で選んだ手の先に分岐が多いと、別の手を試すまでに時間がかかる。
//! こちらは試行のたびに開始局面から手を選び直す。すべての手順を試したかどうかは分からないので「無い」とは答えない。
//!
//! 1回の試行では乱数の値を1通りしか試さないので、偶然勝てただけかもしれない。
//! 見つけた手順は、乱数の値を全部試して確かめてから返す（[`Learner::prove`]）。

use alloc::vec::Vec;
use core::convert::Infallible;

use cardsim_core::{
    Action, CardDb, CardId, HiddenGame, Pick, Rng, Seat, Target, UnordMap, UnordSet,
};

use crate::mark::{MAX_LINE, Win};
use crate::plan::{Branch, Next, Node, NodeId, Plan};
use crate::rules::{Rules, action_cost};
use crate::runner::{Ran, Runner, Spread};
use crate::score::score;
use crate::{Answer, Goal, Question, Solution};

/// 入れ子の段の数。
const LEVELS: u32 = 3;
/// 各段で下の段を繰り返す回数の上限。最上段を終えても手順が見つからなければ、重みを0に戻してやり直す。
const ITERATIONS: u32 = 30;
/// 最高点以上の試行で同じ手順がこの回数続けて再現されたら、その段を切り上げる。最高点未満の試行は数えない。
const CONVERGED: u32 = 3;
/// 最高点の手順に含まれる各手の重みに加える値。
const ALPHA: i32 = DOUBLE as i32;
/// 序盤で試行が終わるのを避けるため、ほかの手があれば「ターン終了」の重みを下げる。選ばれやすさは同じ重みの手の約8分の1。
const END_TURN: i32 = 3 * DOUBLE as i32;
// 乱数の値によっては勝てない分岐で探索が終わらなくなるため、ルート以外では分岐ごとに探索を切り上げる。
// 手順を見つけるのに時間がかかった問いほど長く探す。目安は分岐までの行動の実行回数を次の範囲に収めた値。
const MIN_BRANCH_STEPS: u64 = 10_000;
const MAX_BRANCH_STEPS: u64 = 500_000;
/// リーサルの探索で相手の体力を重視するための係数。
const LIFE_FIRST: i64 = 1_000;

/// `question` の目標を達成する手順を、遊んで学びながら1つ探す。手順は最短とは限らない。
///
/// 答えは [`Answer::Found`] か [`Answer::Unknown`]（`tested` は0）で、「無い」とは答えない。
/// 行動を実行する前に毎回 `keep_going` にそれまでの実行回数を渡し、`false` が返ったら打ち切る。
/// 入力と `seed` が同じで同じ回数で打ち切れば、答えも [`Solution::steps`] も同じになる。
/// 同じ局面を何度も遊ぶので、[`Solution::hidden_branches`] は出会うたびに数える。
/// 呼び出すスレッドのスタックは [`crate::STACK_BYTES`] 以上にする。
pub fn learn(
    db: &CardDb,
    question: &Question,
    seed: u64,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Solution {
    // 手番があり、見えない札の中身を隠せることは問いの作成時に確認済み。
    let root = question.hide().expect("the question was checked when made");
    let seat = root.active().expect("the question is inside a turn");
    let rules = Rules::new(db, seat, root.turn(), question.goal());
    let mut learner = Learner {
        runner: Runner::new(rules, &mut keep_going),
        rng: Rng::new(seed),
        banned: UnordSet::new(),
        proven: UnordMap::new(),
        nodes: Vec::new(),
    };
    let answer = learner.run(&root);
    learner.runner.solution(answer)
}

/// 手を区別するには、手札や場の位置や個体の番号ではなくカードIDを使う。
/// 位置で区別すると、手札が1枚減って位置がずれただけで別の手になり、重みを引き継げない。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Move {
    Play(Option<CardId>),
    Attack(Option<CardId>, Aim),
    Evolve(Option<CardId>),
    SuperEvolve(Option<CardId>),
    Engage(Option<CardId>),
    Fuse(Option<CardId>),
    /// 選ぶ段階の手。最初の欄は、選ばせているカード。
    Choose(Option<CardId>, Aim),
    ArmExtraPp,
    EndTurn,
}

/// 手の対象。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Aim {
    EnemyLeader,
    Enemy(Option<CardId>),
    Ally(Option<CardId>),
    Hand(Option<CardId>),
    Mode(usize),
    Done,
}

/// 重みを割り当てる単位。`nth` はこの試行ですでに同じ手を指した回数。
/// 同じカードを出し直すコンボでは、1回目と2回目で良い使い方が違う。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Name {
    action: Move,
    nth: u8,
}

/// 手ごとの重み。
type Policy = UnordMap<Name, i32>;

/// 重みがこの値だけ大きい手は、2倍選ばれやすい。
const DOUBLE: u32 = 256;

/// ある局面で選べた手の1つ。
#[derive(Clone, Copy)]
struct Offer {
    name: Name,
    bias: i32,
}

/// 試行中の1手。`offers` のうち直前の `end` から今回の `end` の手前までが候補で、`chosen` は選んだ手の添え字。
#[derive(Clone, Copy)]
struct Choice {
    action: Action,
    chosen: usize,
    end: usize,
}

/// 1回の試行で指した手順と各手の候補。
#[derive(Clone, Default)]
struct Line {
    choices: Vec<Choice>,
    offers: Vec<Offer>,
}

impl Line {
    /// 別の分岐でも手順を試せるように、各行動に位置によらない手の情報を添える。
    fn hints(&self) -> Vec<Hint> {
        self.choices
            .iter()
            .map(|choice| Hint {
                action: choice.action,
                intent: self.offers[choice.chosen].name.action,
            })
            .collect()
    }

    fn same_moves(&self, other: &Self) -> bool {
        self.choices.len() == other.choices.len()
            && self
                .choices
                .iter()
                .zip(&other.choices)
                .all(|(a, b)| self.offers[a.chosen].name == other.offers[b.chosen].name)
    }
}

/// 確かめる手順の1手。別の乱数の結果で手札の位置がずれても、中身で同じ手を探せる。
#[derive(Clone, Copy)]
struct Hint {
    action: Action,
    intent: Move,
}

/// 試行の結果。
struct Rollout {
    value: i64,
    line: Line,
}

/// 試行や学習の終了条件。
enum Ended<T> {
    /// 目標に届かなかった。
    Missed(T),
    /// 目標を達成する手順。
    Won(Line),
    /// この分岐の回数を使い切った。
    Spent,
    /// `keep_going` が `false` を返した。
    Stopped,
}

/// 局面を確かめた結果。
enum Proof {
    Won(Win),
    Failed,
    Stopped,
}

/// 探索の開始局面と打ち切りの条件。
#[derive(Clone, Copy)]
struct Start<'g> {
    game: &'g HiddenGame,
    /// ここまでの節の数。
    depth: usize,
    /// 直近の `Action::Choose` 以外の行動で使ったカード。選択中の手を区別するために使う。
    source: Option<CardId>,
    /// 回数がこれに達したら切り上げる。
    deadline: u64,
}

struct Learner<'a> {
    runner: Runner<'a>,
    rng: Rng,
    /// 続きの見つからない分岐がある手。局面のキーと行動の組。
    banned: UnordSet<(u64, Action)>,
    /// すべての分岐で目標を達成できると確認した手順。同じ局面に至る分岐で節を共有する。
    proven: UnordMap<u64, Win>,
    nodes: Vec<Node>,
}

impl Learner<'_> {
    fn run(&mut self, root: &HiddenGame) -> Answer {
        if self.runner.rules.reaches_goal(root) {
            return Answer::Found(Plan::empty());
        }
        let start = Start {
            game: root,
            depth: 0,
            source: None,
            deadline: u64::MAX,
        };
        match self.prove(start, &[]) {
            Proof::Won(win) => Answer::Found(Plan::finish(&self.nodes, win.node, win.length)),
            Proof::Failed | Proof::Stopped => Answer::Unknown { tested: 0 },
        }
    }

    /// `start` から、乱数のどの値でも目標を達成できる手順を作る。`hint` は試行で目標を達成した手順の残り。
    ///
    /// `hint` の手順を続けられなければ、この局面から探し直す。
    /// 続きの見つからない分岐がある手は、この局面では以後使わない。
    fn prove(&mut self, start: Start<'_>, hint: &[Hint]) -> Proof {
        let game = start.game;
        if start.depth >= MAX_LINE || self.runner.rules.is_terminal(game) {
            return Proof::Failed;
        }
        let key = game.state_hash_up_to_ids();
        if let Some(&win) = self.proven.get(&key)
            && start.depth + win.height <= MAX_LINE
        {
            return Proof::Won(win);
        }
        let mut hint = hint.to_vec();
        loop {
            if self.runner.steps() >= start.deadline {
                return Proof::Failed;
            }
            let Some(action) = self.follow(game, key, start.source, &hint) else {
                match self.search(start) {
                    Ended::Won(line) => {
                        hint = line.hints();
                        continue;
                    }
                    Ended::Stopped => return Proof::Stopped,
                    Ended::Spent => return Proof::Failed,
                }
            };
            match self.prove_action(start, action, &hint[1..]) {
                Proof::Won(win) => {
                    self.proven.insert(key, win);
                    return Proof::Won(win);
                }
                Proof::Stopped => return Proof::Stopped,
                Proof::Failed => {
                    // この局面の上限に達したなら、手の良し悪しは分からないので覚えない。
                    // 分岐の側の上限で切り上げた手も続きが無いとは言い切れないが、選び直し続けないように使わないことにする。
                    if self.runner.steps() >= start.deadline {
                        return Proof::Failed;
                    }
                    self.banned.insert((key, action));
                    hint.clear();
                }
            }
        }
    }

    /// 分岐を切り上げる回数。親の分岐の上限は超えない。
    fn branch_deadline(&self, parent: u64) -> u64 {
        let steps = self.runner.steps();
        let room = steps.clamp(MIN_BRANCH_STEPS, MAX_BRANCH_STEPS);
        parent.min(steps.saturating_add(room))
    }

    /// `hint` の最初の手に対応する合法手を探す。
    fn follow(
        &mut self,
        game: &HiddenGame,
        key: u64,
        source: Option<CardId>,
        hint: &[Hint],
    ) -> Option<Action> {
        let Hint { action, intent } = *hint.first()?;
        let actions = self.runner.legal_actions(game);
        let seat = self.runner.rules.seat;
        let usable = |&candidate: &Action| {
            !self.banned.contains(&(key, candidate))
                && name_of(game, seat, source, candidate) == intent
        };
        if actions.contains(&action) && usable(&action) {
            return Some(action);
        }
        actions.iter().copied().find(usable)
    }

    /// `action` の実行時に取りうる乱数の値の組ごとに、続きの手順を作る。
    fn prove_action(&mut self, start: Start<'_>, action: Action, rest: &[Hint]) -> Proof {
        let mut leaves = Vec::new();
        let spread = self
            .runner
            .spread(start.game, action, &mut |rules, values, trial| {
                if rules.reaches_goal(&trial) {
                    leaves.push((values.to_vec(), None));
                    true
                } else if rules.is_terminal(&trial) {
                    false
                } else {
                    leaves.push((values.to_vec(), Some(trial)));
                    true
                }
            });
        match spread {
            Spread::Open => {}
            Spread::Dead => return Proof::Failed,
            Spread::Stopped => return Proof::Stopped,
        }
        let source = match action {
            Action::Choose(_) => start.source,
            _ => card_of(&name_of(
                start.game,
                self.runner.rules.seat,
                start.source,
                action,
            )),
        };
        let mut branches = Vec::with_capacity(leaves.len());
        let mut length = 0;
        let mut height = 0;
        for (values, state) in leaves {
            let next = match state {
                None => Next::Win,
                Some(game) => {
                    let child = Start {
                        game: &game,
                        depth: start.depth + 1,
                        source,
                        deadline: self.branch_deadline(start.deadline),
                    };
                    match self.prove(child, rest) {
                        Proof::Won(win) => {
                            length = length.max(win.length);
                            height = height.max(win.height);
                            Next::Node(win.node)
                        }
                        Proof::Failed => return Proof::Failed,
                        Proof::Stopped => return Proof::Stopped,
                    }
                }
            };
            branches.push(Branch { values, next });
        }
        let node = NodeId::new(self.nodes.len());
        self.nodes.push(Node { action, branches });
        Proof::Won(Win {
            node,
            length: action_cost(action) + length,
            height: height + 1,
        })
    }

    /// `start` から試行と学習を繰り返し、目標を達成する手順を1つ探す。
    fn search(&mut self, start: Start<'_>) -> Ended<Infallible> {
        // 指せる手が無いと実行回数が増えず、打ち切りの判定にも進めない。
        let key = start.game.state_hash_up_to_ids();
        let actions = self.runner.legal_actions(start.game);
        if actions
            .iter()
            .all(|&action| self.banned.contains(&(key, action)))
        {
            return Ended::Spent;
        }
        loop {
            match self.nested(LEVELS, &Policy::new(), start) {
                Ended::Missed(_) => {}
                Ended::Won(line) => return Ended::Won(line),
                Ended::Spent => return Ended::Spent,
                Ended::Stopped => return Ended::Stopped,
            }
        }
    }

    /// `level` 段の学習。下の段を繰り返し、最高点の手順に含まれる手の重みを上げる。
    fn nested(&mut self, level: u32, policy: &Policy, start: Start<'_>) -> Ended<Rollout> {
        if level == 0 {
            return self.play(policy, start);
        }
        let mut policy = policy.clone();
        let mut best: Option<Rollout> = None;
        let mut repeats = 0;
        for _ in 0..ITERATIONS {
            let rollout = match self.nested(level - 1, &policy, start) {
                Ended::Missed(rollout) => rollout,
                other => return other,
            };
            if best.as_ref().is_none_or(|best| rollout.value >= best.value) {
                let repeated = best
                    .as_ref()
                    .is_some_and(|best| best.line.same_moves(&rollout.line));
                repeats = if repeated { repeats + 1 } else { 0 };
                best = Some(rollout);
            }
            if let Some(best) = &best {
                adapt(&mut policy, &best.line);
            }
            if repeats >= CONVERGED {
                break;
            }
        }
        match best {
            Some(best) => Ended::Missed(best),
            None => Ended::Spent,
        }
    }

    /// 重みに従って手を選びながら、行き止まりか目標の達成まで進む。
    fn play(&mut self, policy: &Policy, start: Start<'_>) -> Ended<Rollout> {
        let seat = self.runner.rules.seat;
        let mut game = start.game.clone();
        let mut source = start.source;
        let mut used: Vec<(Move, u8)> = Vec::new();
        let mut line = Line::default();
        let mut weights = Vec::new();
        for _ in start.depth..MAX_LINE {
            if self.runner.rules.is_terminal(&game) {
                break;
            }
            if self.runner.steps() >= start.deadline {
                return Ended::Spent;
            }
            let mut actions = self.runner.legal_actions(&game);
            if !self.banned.is_empty() {
                let key = game.state_hash_up_to_ids();
                actions.retain(|&action| !self.banned.contains(&(key, action)));
            }
            if actions.is_empty() {
                break;
            }
            let from = line.offers.len();
            let others = actions.iter().any(|&action| action != Action::EndTurn);
            for &action in &actions {
                let intent = name_of(&game, seat, source, action);
                let nth = used
                    .iter()
                    .find(|(used, _)| *used == intent)
                    .map_or(0, |&(_, count)| count);
                let bias = if others && action == Action::EndTurn {
                    -END_TURN
                } else {
                    0
                };
                line.offers.push(Offer {
                    name: Name {
                        action: intent,
                        nth,
                    },
                    bias,
                });
            }
            let total = weigh(policy, &line.offers[from..], &mut weights);
            let mut pick = scale(self.rng.next_u64(), total);
            let mut index = 0;
            while pick >= weights[index] {
                pick -= weights[index];
                index += 1;
            }
            let action = actions[index];
            let chosen = from + index;
            let mut values = Vec::new();
            let reached = loop {
                match self.runner.run(&game, action, &values) {
                    Ran::Reached(trial) => break Some(trial),
                    Ran::Values(choices) => {
                        let pick = self.rng.below(choices.len());
                        values.push(choices[pick].clone());
                    }
                    Ran::Refused => break None,
                    Ran::Stopped => return Ended::Stopped,
                }
            };
            let Some(next) = reached else {
                break;
            };
            line.choices.push(Choice {
                action,
                chosen,
                end: line.offers.len(),
            });
            if self.runner.rules.reaches_goal(&next) {
                return Ended::Won(line);
            }
            let intent = line.offers[chosen].name.action;
            match used.iter_mut().find(|(used, _)| *used == intent) {
                Some((_, count)) => *count = count.saturating_add(1),
                None => used.push((intent, 1)),
            }
            if !matches!(action, Action::Choose(_)) {
                source = card_of(&intent);
            }
            game = next;
        }
        Ended::Missed(Rollout {
            value: self.value(&game),
            line,
        })
    }

    /// 試行終了時の評価値。リーサルでは [`score`] からさらに相手の体力に比例して減点する。
    fn value(&self, game: &HiddenGame) -> i64 {
        let rules = &self.runner.rules;
        let life = match rules.goal {
            Goal::Lethal => i64::from(game.side(rules.seat.other()).life),
            Goal::ClearBoard => 0,
        };
        score(rules, game) - LIFE_FIRST * life
    }
}

/// `r` を `0..total` に縮める。
fn scale(r: u64, total: u64) -> u64 {
    ((u128::from(r) * u128::from(total)) >> 64) as u64
}

/// 指数関数を折れ線で近似し、選ばれやすさを整数で表す。`below` は各手の重みから最大の重みを引いた値（0以下）。
fn ratio(below: i32) -> u64 {
    let below = below.unsigned_abs();
    let halvings = below / DOUBLE;
    if halvings >= 32 {
        0
    } else {
        u64::from(2 * DOUBLE - below % DOUBLE) << 30 >> halvings
    }
}

/// `offers` それぞれの選ばれやすさを `weights` に置き、合計を返す。
fn weigh(policy: &Policy, offers: &[Offer], weights: &mut Vec<u64>) -> u64 {
    let logit = |offer: &Offer| policy.get(&offer.name).copied().unwrap_or(0) + offer.bias;
    let top = offers.iter().map(logit).max().unwrap_or(0);
    weights.clear();
    weights.extend(offers.iter().map(|offer| ratio(logit(offer) - top)));
    weights.iter().sum()
}

/// `line` で選んだ手の重みに [`ALPHA`] を足す。選んだ手を含む全候補の重みから、選択確率に応じた値を引く。
fn adapt(policy: &mut Policy, line: &Line) {
    let mut changes: Vec<(Name, i32)> = Vec::new();
    let mut weights = Vec::new();
    let mut from = 0;
    for choice in &line.choices {
        let offers = &line.offers[from..choice.end];
        from = choice.end;
        let total = weigh(policy, offers, &mut weights);
        changes.push((line.offers[choice.chosen].name, ALPHA));
        for (offer, &weight) in offers.iter().zip(&weights) {
            let share = u128::from(weight) * u128::from(ALPHA.unsigned_abs()) / u128::from(total);
            changes.push((offer.name, -(share as i32)));
        }
    }
    for (name, change) in changes {
        *policy.entry(name).or_insert(0) += change;
    }
}

/// 行動が指す手札や場の位置をカードIDに読み替える。
fn name_of(game: &HiddenGame, seat: Seat, source: Option<CardId>, action: Action) -> Move {
    let hand = |index: usize| {
        game.hand(seat)
            .nth(index)
            .and_then(|(_, card)| card.map(|(card, _)| card))
    };
    let ally = |index: usize| game.side(seat).board.get(index).map(|unit| unit.card);
    let enemy = |index: usize| {
        game.side(seat.other())
            .board
            .get(index)
            .map(|unit| unit.card)
    };
    match action {
        Action::Play { hand: index } => Move::Play(hand(index)),
        Action::Attack { attacker, target } => Move::Attack(
            ally(attacker),
            match target {
                Target::Leader => Aim::EnemyLeader,
                Target::Follower(index) => Aim::Enemy(enemy(index)),
            },
        ),
        Action::Evolve { unit } => Move::Evolve(ally(unit)),
        Action::SuperEvolve { unit } => Move::SuperEvolve(ally(unit)),
        Action::Engage { unit } => Move::Engage(ally(unit)),
        Action::Fuse { hand: index } => Move::Fuse(hand(index)),
        Action::Choose(pick) => Move::Choose(
            source,
            match pick {
                Pick::Enemy(index) => Aim::Enemy(enemy(index)),
                Pick::EnemyLeader => Aim::EnemyLeader,
                Pick::Ally(index) => Aim::Ally(ally(index)),
                Pick::Hand(index) => Aim::Hand(hand(index)),
                Pick::Mode(mode) => Aim::Mode(mode),
                Pick::Done => Aim::Done,
            },
        ),
        Action::ArmExtraPp => Move::ArmExtraPp,
        Action::EndTurn => Move::EndTurn,
        Action::Mulligan { .. } => unreachable!("a question is inside a turn"),
    }
}

/// その手で使うカード。
fn card_of(action: &Move) -> Option<CardId> {
    match *action {
        Move::Play(card)
        | Move::Attack(card, _)
        | Move::Evolve(card)
        | Move::SuperEvolve(card)
        | Move::Engage(card)
        | Move::Fuse(card)
        | Move::Choose(card, _) => card,
        Move::ArmExtraPp | Move::EndTurn => None,
    }
}
