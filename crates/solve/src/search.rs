//! 深さを1つずつ広げる探索。

use alloc::vec::Vec;

use cardsim_core::{
    Action, ActionError, CardDb, Cond, Effect, EvolutionKind, EvolutionMethod, Game, Outcome,
    Phase, RandomClass, RandomRequest, RandomValue, Seat, UnordMap,
};

use crate::plan::{Branch, BranchValue, Next, Node, NodeId, Plan};
use crate::{Answer, Goal, Solution};

/// 表に持つ、ある局面で分かったこと。
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    /// `length` 手以内に目標を達成できる手順と、その節。
    win: Option<(u32, NodeId)>,
    /// `n` 手以内には達成できない。
    none_through: Option<u32>,
    /// 何手かけても達成できない。
    never: bool,
}

/// 局面を調べた結果。
enum SearchOutcome {
    Win { length: u32, node: NodeId },
    NoWin { complete: bool },
    Stopped,
}

/// 行動を調べた結果。
enum ActionOutcome {
    Win {
        length: u32,
    },
    NoWin {
        complete: bool,
    },
    /// 中身の見えないカードの乱数に当たった。達成と数えず、値も試さない。
    Hidden,
    Stopped,
}

pub(crate) struct Search<'a> {
    db: &'a CardDb,
    seat: Seat,
    /// 問いの局面のターン番号。乱数の要求が相手のターンに入った後かを判定する。
    turn: u32,
    goal: Goal,
    keep_going: &'a mut dyn FnMut(u64) -> bool,
    steps: u64,
    replays: u64,
    deck_requests: u64,
    hidden_branches: u64,
    memo: UnordMap<u64, Known>,
    nodes: Vec<Node>,
}

impl<'a> Search<'a> {
    pub(crate) fn new(
        db: &'a CardDb,
        seat: Seat,
        turn: u32,
        goal: Goal,
        keep_going: &'a mut dyn FnMut(u64) -> bool,
    ) -> Self {
        Self {
            db,
            seat,
            turn,
            goal,
            keep_going,
            steps: 0,
            replays: 0,
            deck_requests: 0,
            hidden_branches: 0,
            memo: UnordMap::new(),
            nodes: Vec::new(),
        }
    }

    pub(crate) fn run(&mut self, root: &Game) -> Solution {
        // 最初から目標を達成している問いは、0手の手順を「見つかった」として返す。
        // 選ぶ途中の局面は行動を処理し終えていないので、`reaches_goal` は達成と数えない。
        if self.reaches_goal(root) {
            return self.solution(Answer::Found(Plan::empty()));
        }
        let mut completed: Option<u32> = None;
        loop {
            if !(self.keep_going)(self.steps) {
                return self.solution(Answer::Unknown {
                    tested: completed.unwrap_or(0),
                });
            }
            let depth = completed.map_or(0, |depth| depth.saturating_add(1));
            match self.search(root, depth) {
                SearchOutcome::Win { length, node } => {
                    let nodes = core::mem::take(&mut self.nodes);
                    return self.solution(Answer::Found(Plan::finish(&nodes, node, length)));
                }
                SearchOutcome::NoWin { complete: true } => {
                    return self.solution(Answer::NoWin {
                        hidden_branches: self.hidden_branches > 0,
                    });
                }
                SearchOutcome::NoWin { complete: false } => completed = Some(depth),
                SearchOutcome::Stopped => {
                    return self.solution(Answer::Unknown {
                        tested: completed.unwrap_or(0),
                    });
                }
            }
        }
    }

    fn solution(&self, answer: Answer) -> Solution {
        Solution {
            answer,
            steps: self.steps,
            replays: self.replays,
            deck_requests: self.deck_requests,
            hidden_branches: self.hidden_branches,
        }
    }

    fn search(&mut self, game: &Game, depth: u32) -> SearchOutcome {
        let key = game.state_hash();
        if let Some(known) = self.memo.get(&key).copied() {
            if known.never {
                return SearchOutcome::NoWin { complete: true };
            }
            if let Some((length, node)) = known.win
                && length <= depth
            {
                return SearchOutcome::Win { length, node };
            }
            if let Some(none) = known.none_through
                && depth <= none
            {
                return SearchOutcome::NoWin { complete: false };
            }
        }
        let result = self.visit(game, depth);
        if !matches!(result, SearchOutcome::Stopped) {
            self.remember(key, depth, &result);
        }
        result
    }

    fn remember(&mut self, key: u64, depth: u32, result: &SearchOutcome) {
        let mut known = self.memo.get(&key).copied().unwrap_or_default();
        match *result {
            SearchOutcome::Win { length, node } => {
                debug_assert!(!known.never, "a state cannot be both won and never won");
                if known.win.is_none_or(|(old, _)| length < old) {
                    known.win = Some((length, node));
                }
            }
            SearchOutcome::NoWin { complete: true } => known.never = true,
            SearchOutcome::NoWin { complete: false } => {
                known.none_through = Some(known.none_through.map_or(depth, |old| old.max(depth)));
            }
            SearchOutcome::Stopped => return,
        }
        self.memo.insert(key, known);
    }

    /// この局面が解くプレイヤーの勝ちか。
    ///
    /// 探索は相手の最初の入力待ちで止まるので、ここで判定する決着はすべて問いの範囲内にある。
    /// 相手の山札切れなど、相手のターン開始時の処理で決まる勝ちも数える。
    fn is_win(&self, game: &Game) -> bool {
        matches!(game.phase, Phase::Over(Outcome::Win(seat)) if seat == self.seat)
    }

    /// この局面で問いの目標を達成したか。目標によって変わるのはこの判定だけ。
    fn reaches_goal(&self, game: &Game) -> bool {
        if self.is_win(game) {
            // 勝てば相手の場は意味を失うので、フォロワーを全部いなくする目標でも勝ちを達成と数える。
            return true;
        }
        match self.goal {
            Goal::Lethal => false,
            Goal::ClearBoard => self.is_own_input_wait(game) && self.enemy_board_is_clear(game),
        }
    }

    /// ターン終了を選ぶ前の自分の入力待ちか。行動の処理中に選択を待つ `Phase::Choosing` は含めない。
    /// 相手の最初の入力待ちで探索が止まるため、自分の `Phase::Main` は問いのターン内に限られる。
    fn is_own_input_wait(&self, game: &Game) -> bool {
        matches!(game.phase, Phase::Main(seat) if seat == self.seat)
    }

    /// 相手の場にフォロワーが1体もいないか。アミュレットは数えない。
    fn enemy_board_is_clear(&self, game: &Game) -> bool {
        game.player(self.seat.other())
            .board
            .iter()
            .all(|unit| !unit.is_follower() || unit.is_dead())
    }

    /// これ以上進んでも目標を達成できない局面か。決着か、相手の入力待ち。
    fn is_terminal(&self, game: &Game) -> bool {
        match game.phase {
            Phase::Over(_) | Phase::Mulligan(_) => true,
            Phase::Main(seat) => seat != self.seat,
            // 相手のターン開始時の処理で相手に選択を求めた場合も、そこで探索を止める。
            // 自分のターンの間に相手が選ぶ段階は、今のカードプールでは起きない。
            // 起きたら「相手が何を選んでも達成できる」を確かめる必要があるので、達成と数えない葉にする。
            Phase::Choosing(seat) => seat != self.seat,
        }
    }

    fn visit(&mut self, game: &Game, depth: u32) -> SearchOutcome {
        debug_assert!(
            !self.reaches_goal(game),
            "a position that reaches the goal is handled by the caller"
        );
        if self.is_terminal(game) {
            return SearchOutcome::NoWin { complete: true };
        }
        let mut any_cut = false;
        for action in game.legal_actions(self.db) {
            let cost = action_cost(action);
            if cost > depth {
                any_cut = true;
                continue;
            }
            match self.action(game, action, depth - cost, cost) {
                outcome @ SearchOutcome::Win { .. } => return outcome,
                SearchOutcome::NoWin { complete } => {
                    if !complete {
                        any_cut = true;
                    }
                }
                SearchOutcome::Stopped => return SearchOutcome::Stopped,
            }
        }
        SearchOutcome::NoWin { complete: !any_cut }
    }

    /// 行動を調べる。乱数の分岐はすべて試し、どの値でも達成できるときだけ達成できるとする。
    fn action(&mut self, game: &Game, action: Action, remaining: u32, cost: u32) -> SearchOutcome {
        // 中身の見えない手札を乱数を挟まずに読む能力が働く行動は、達成と数えず、値も試さない。
        if self.reads_the_unseen_hand(game, action) {
            self.hidden_branches += 1;
            return SearchOutcome::NoWin { complete: true };
        }
        let mut values = Vec::new();
        let mut recorded = Vec::new();
        let mut branches = Vec::new();
        let mut longest = cost;
        let outcome = self.explore(
            game,
            action,
            &mut values,
            &mut recorded,
            remaining,
            cost,
            &mut branches,
            &mut longest,
        );
        match outcome {
            ActionOutcome::Win { length } => {
                let id = NodeId::new(self.nodes.len());
                self.nodes.push(Node { action, branches });
                SearchOutcome::Win { length, node: id }
            }
            ActionOutcome::NoWin { complete } => SearchOutcome::NoWin { complete },
            // 中身の見えないカードの分岐は、深さを広げても達成と数えられない。
            ActionOutcome::Hidden => SearchOutcome::NoWin { complete: true },
            ActionOutcome::Stopped => SearchOutcome::Stopped,
        }
    }

    /// 値を足しながら行動を流し、乱数の分岐をたどる。
    ///
    /// `values` は流し直しに与える値、`recorded` は手順の分岐に残す値（相手の引きは何を引いてもよい値になる）。
    #[expect(
        clippy::too_many_arguments,
        reason = "the recursion carries the action, the values so far and where the tree is built"
    )]
    fn explore(
        &mut self,
        game: &Game,
        action: Action,
        values: &mut Vec<RandomValue>,
        recorded: &mut Vec<BranchValue>,
        remaining: u32,
        cost: u32,
        branches: &mut Vec<Branch>,
        longest: &mut u32,
    ) -> ActionOutcome {
        let mut trial = game.clone();
        trial.give_values(values.clone());
        self.steps += 1;
        let stop_after = !(self.keep_going)(self.steps);
        let request = match trial.step(self.db, action) {
            Ok(()) => {
                if self.reaches_goal(&trial) {
                    branches.push(Branch {
                        values: recorded.clone(),
                        next: Next::Win,
                    });
                    *longest = (*longest).max(cost);
                    return ActionOutcome::Win { length: *longest };
                }
                if stop_after {
                    return ActionOutcome::Stopped;
                }
                return match self.search(&trial, remaining) {
                    SearchOutcome::Win { length, node } => {
                        branches.push(Branch {
                            values: recorded.clone(),
                            next: Next::Node(node),
                        });
                        *longest = (*longest).max(cost.saturating_add(length));
                        ActionOutcome::Win { length: *longest }
                    }
                    SearchOutcome::NoWin { complete } => ActionOutcome::NoWin { complete },
                    SearchOutcome::Stopped => ActionOutcome::Stopped,
                };
            }
            Err(ActionError::NeedsValue(request)) => request,
            Err(ActionError::Illegal) => panic!("{action:?} was legal but rejected"),
            Err(ActionError::Unseen { .. }) => panic!("{action:?} asked an unseen card"),
            Err(ActionError::RandomValue) => {
                panic!("the given values do not follow the request of {action:?}")
            }
        };
        self.replays += 1;
        if stop_after {
            return ActionOutcome::Stopped;
        }
        // 相手のターンに入った後の見えないカードの乱数は、値を試さず、その行動では目標を達成できないとみなす。
        // 例えば(card:10564122) は引いたカードのコストで効果が変わるため、先頭の1枚で代表させられない。
        // ほとんどの「ターン終了」で相手の開始時ドローが起きるため、ここでの打ち切りは `hidden_branches` に数えない。
        // 相手が何を引いてもその後の能力で勝てる手順も、ここで探索から外れる。
        // 公開の乱数と山札切れは自分のターン中と同じように処理する。
        if request.turn != self.turn && self.is_hidden(&request) {
            return ActionOutcome::NoWin { complete: true };
        }
        self.count_deck_request(&request);
        let seen = if request.any_deck_card && request.seat != self.seat {
            // 自分のターン中に相手が山札全体から1枚引いても、引いたカードは相手の最初の入力待ちまでの目標達成を左右しない。
            // 引いたカードの「これを引いたとき」は自身だけを変え、「自分が引いたとき」は持ち主のターンにだけ働く。
            // ターン開始時の(card:90061140) は、手札の枚数だけで乱数を要求するかが決まり、要求があれば上で打ち切る。
            // (card:10404110) の【直接召喚】と(card:10341110) の条件つきドローは山札の中身で働くかが決まる。
            // どちらも勝ちを負けにはしないが、代表に選んだカードしだいで手順の分岐が実際の乱数に適合しないことがある。
            // 引いたカードの中身を読む進化は `reads_the_unseen_hand` が達成と数えない。
            // そのため先頭の1枚で代表させて先へ進み、ほかの候補は試さない。
            alloc::vec![(
                request.candidates[0].clone(),
                BranchValue::OpponentDraw(request.seat),
            )]
        } else if self.is_hidden(&request) {
            self.hidden_branches += 1;
            return ActionOutcome::Hidden;
        } else {
            let mut seen: Vec<(RandomValue, BranchValue)> = Vec::new();
            for candidate in &request.candidates {
                if seen.iter().any(|(value, _)| value == candidate) {
                    continue;
                }
                seen.push((candidate.clone(), BranchValue::Value(candidate.clone())));
            }
            seen
        };
        let mut cut = false;
        for (value, recorded_value) in seen {
            values.push(value);
            recorded.push(recorded_value);
            let outcome = self.explore(
                game, action, values, recorded, remaining, cost, branches, longest,
            );
            values.pop();
            recorded.pop();
            match outcome {
                ActionOutcome::Win { .. } => {}
                // 何手かけても達成できない値が1つでもあれば、この行動では達成できない。残りの値は試さない。
                ActionOutcome::NoWin { complete: true } => {
                    return ActionOutcome::NoWin { complete: true };
                }
                ActionOutcome::NoWin { complete: false } => cut = true,
                ActionOutcome::Hidden => return ActionOutcome::Hidden,
                ActionOutcome::Stopped => return ActionOutcome::Stopped,
            }
        }
        if cut {
            return ActionOutcome::NoWin { complete: false };
        }
        ActionOutcome::Win { length: *longest }
    }

    /// 中身の見えないカードの乱数か。
    ///
    /// 相手プレイヤーの公開でない乱数は、こちらが値を知り得ないので、候補の種類によらず見えない。
    /// 山札切れの値だけは除く（勝つか負けるかは公開の `deck_bottom` で決まる）。
    /// 候補の種類でも調べる（自分の側の乱数でも、相手のカードを候補にすれば見えない）。
    fn is_hidden(&self, request: &RandomRequest) -> bool {
        let by_request = request.class != RandomClass::Public
            && request.seat != self.seat
            && !request
                .candidates
                .iter()
                .all(|candidate| matches!(candidate, RandomValue::DeckOut { .. }));
        by_request
            || request
                .candidates
                .iter()
                .any(|candidate| self.is_hidden_value(candidate))
    }

    /// この値が中身の見えないカードか。相手プレイヤーの手札と山札のカードがこれにあたる。
    fn is_hidden_value(&self, value: &RandomValue) -> bool {
        match value {
            RandomValue::HandCard { seat, .. } | RandomValue::DeckCard { seat, .. } => {
                *seat != self.seat
            }
            _ => false,
        }
    }

    fn count_deck_request(&mut self, request: &RandomRequest) {
        if request.class == RandomClass::Constrained
            && request.candidates.iter().any(
                |value| matches!(value, RandomValue::DeckCard { seat, .. } if *seat == self.seat),
            )
        {
            self.deck_requests += 1;
        }
    }

    /// この行動で、中身の見えない手札を乱数を挟まずに読む能力が働きうるか。
    ///
    /// 今のカードプールで相手の手札の中身を読むのは、(card:10502120) の【進化時】の条件（`Cond::HandTopOriginalCostsExceed`）だけ。
    /// この条件は相手の手札の元のコストを読むので、相手の手札の中身が分からないこの立場では成り立つかが定まらない。
    /// そのため、この能力が働く進化は、見えないカードに結果を左右される分岐として達成と数えない。
    /// 調べるのは、`Action::Evolve`・`Action::SuperEvolve` で進化するフォロワーの能力だけ。【進化時】【超進化時】はこの2つの行動でだけ働く。
    /// 効果による進化でも働く「これが進化したとき」やほかのカードの能力で相手の手札を読むものは、今のカードプールに無い。
    ///
    /// 乱数を挟まずに読む能力を一般的に見分ける仕組みは、手札や山札の中身が分からない立場を解くときに決める。
    fn reads_the_unseen_hand(&self, game: &Game, action: Action) -> bool {
        let (unit, kind) = match action {
            Action::Evolve { unit } => (unit, EvolutionKind::Evolved),
            Action::SuperEvolve { unit } => (unit, EvolutionKind::SuperEvolved),
            _ => return false,
        };
        let Some(follower) = game.players[self.seat.index()].board.get(unit) else {
            return false;
        };
        // 印刷された能力と、与えられたテキストの両方を見る。
        follower.abilities(self.db).any(|(card, index, trigger)| {
            trigger.fires_on_evolution(
                self.db,
                follower.id,
                self.seat,
                follower.card,
                follower.tribes,
                follower.keywords,
                kind,
                EvolutionMethod::Points,
            ) && effect_reads_the_unseen_hand(
                &self.db.get(card).abilities[usize::from(index)].effect,
            )
        })
    }
}

/// 効果の木構造が、相手の手札か山札の中身を読む条件を含むか。
///
/// `Effect::If`・`Effect::IfElse` の条件はここで直に調べ、入れ子の効果は `Effect::nested` でたどる。
/// 値の中の `Value::If` は `Effect::settled_conds` が返す分だけを調べる。
/// `settled_conds` はターン終了時に決める条件を集めるので、値の中の条件をすべて拾うわけではない。
/// 今のカードプールでこの条件は `Effect::If` にだけ現れる。
fn effect_reads_the_unseen_hand(effect: &Effect) -> bool {
    let direct = match effect {
        Effect::If(cond, _) | Effect::IfElse(cond, _, _) => condition_reads_the_unseen_hand(cond),
        _ => false,
    };
    direct
        || effect
            .settled_conds()
            .iter()
            .any(|cond| condition_reads_the_unseen_hand(cond))
        || effect
            .nested()
            .into_iter()
            .any(effect_reads_the_unseen_hand)
}

/// 相手の手札か山札の中身を読む条件か。新しい条件を足したら、ここで決める（`match` がコンパイルを止める）。
fn condition_reads_the_unseen_hand(cond: &Cond) -> bool {
    match cond {
        Cond::HandTopOriginalCostsExceed(_) => true,
        Cond::Not(inner) => condition_reads_the_unseen_hand(inner),
        // ほかの条件は、能力の持ち主の手札・山札か公開の値だけを読む。持ち主が解くプレイヤーなら見える。
        // 相手が持ち主なら、これらの条件を読む能力は相手のターン終了時か相手自身の行動でしか働かず、問いの範囲に入らない。
        Cond::Enhanced(_)
        | Cond::Overflow
        | Cond::SuperEvolving
        | Cond::MaxPpAtLeast(_)
        | Cond::OwnLeaderLifeAtMost(_)
        | Cond::SuperEvolveTurn
        | Cond::HandSpellsAtLeast(_)
        | Cond::OwnBoardAtLeast(_)
        | Cond::OwnSuperEvolvedFollower
        | Cond::OwnEvolvedFollower
        | Cond::ThisEvolved
        | Cond::DiscardedKind(_)
        | Cond::ThisCostIs(_)
        | Cond::ThisCostAtMost(_)
        | Cond::OwnLeaderDamagedThisTurn
        | Cond::OwnLifeBelowEnemy
        | Cond::HandAndDeckAtLeast(..)
        | Cond::AttackingFollower
        | Cond::EngagedDamaged
        | Cond::AttackedLeaderLastTurn
        | Cond::RallyAtLeast(_)
        | Cond::OwnTurn
        | Cond::GaugeAtLeast(_)
        | Cond::ComboAtLeast(_)
        | Cond::ArtifactKindsAtLeast(_)
        | Cond::OwnFollowerOriginalCostAtLeast(_)
        | Cond::FusedCostAtLeast(_)
        | Cond::FusedKindsAtLeast(_)
        | Cond::DeckHighlander
        | Cond::OwnAmuletsAtLeast(_)
        | Cond::OwnCardOriginalCostAtLeast(_)
        | Cond::OwnCardsOfOriginalCostAtLeast { .. }
        | Cond::Chose(_)
        | Cond::ChoseAlly(..)
        | Cond::HandSameCostAtLeast(_)
        | Cond::OwnLifeAboveEnemy
        | Cond::OwnLastWordsCard
        | Cond::SpellboostsAtLeast(_)
        | Cond::EnteredThisBattleNamedAtLeast(..)
        | Cond::OwnNamedOnBoard(_)
        | Cond::BothMaxPpAtLeast(_)
        | Cond::NoAllyFollowerAttackedThisTurn
        | Cond::ThisLifeAtMost(_)
        | Cond::ThisAtkLessThanLife
        | Cond::ThisAtkGreaterThanLife
        | Cond::ActedAmuletThisTurn(_)
        | Cond::HandCountAtLeast(_)
        | Cond::ThisSuperEvolved
        | Cond::BattleEvolvesAtLeast(_)
        | Cond::PlayedOriginalCostsInclude(_)
        | Cond::OtherCardOfOriginalCostOnBoard(_)
        | Cond::DeckHighlanderAtPlay => false,
    }
}

/// 手順の長さに数える行動か。`Action::Choose` は対象を選ぶだけで、人の数え方ではその手の一部。
fn action_cost(action: Action) -> u32 {
    match action {
        Action::Choose(_) => 0,
        _ => 1,
    }
}
