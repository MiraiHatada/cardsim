//! ターン計画：あるプレイヤーが `Phase::Main` の始まりからターン終了までに取る行動の列を、盤面の転置表を引きながら深さ優先で列挙する。
//!
//! "計画"とは、自分の行動の列で、ターンが自分の手を離れたときに終わる。
//! 行動はプレイ・攻撃・進化・【アクト】・自分の選択の段階での選択・【融合】・エクストラPP・ターン終了。
//!
//! - 相手のターンが始まった（`Phase::Main(opponent)`。普通の終わり）。
//! - 対局が終わった（`Phase::Over`）。
//! - 相手が何かを選ばなければならない（`Phase::Choosing(opponent)`）。自分の決断ではないので葉にする。
//!   相手も最善の計画で答える形は、この列挙に無い。上の2つと別に数えるのは、その盤面にまだ未解決の起動（`Game::pending`）が残っているから。
//!
//! `EndTurn` はどの `Main` の状態でも `Game::legal_actions` にあるので、早く終えるのも常に1本の分岐になる。
//! 乱数の効果はサンプリングしない。
//! 候補の盤面の seed がその出目を決め、各盤面は持っている乱数の状態で1度だけたどる（同じ盤面を何度も引く形は扱わない）。
//! 乱数の状態が違えば別の盤面として扱う。
//!
//! # 盤面のマージ
//!
//! 転置表は2種類（[`PlanKey`]）。
//!
//! - [`PlanKey::StateHash`] = [`Game::state_hash_with_internals`]：実体番号・`next_id`・乱数状態も区別するハッシュ。
//!   盤面の配置が同じでも実体番号や乱数状態が異なればキーが変わりうる。
//!   64ビットのハッシュなので異なる状態の衝突も起こりうる。
//! - [`PlanKey::BoardKey`] = [`board_key`]：実体番号を正規化した盤面のハッシュ。
//!   乱数状態などを含めないため、マージには [`board_key`] に記す制約がある。
//!
//! [`PlanKey::None`] は何もマージせず、盤面ではなく行動の列を数える。
//! 実際の対局のターンでは数がすぐ膨れるので、小さい盤面か、上限を超えたことを答えるだけの用途向け。

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use cardsim_core::{
    Action, Activation, AttackTarget, CardDb, Enactment, Game, InstanceId, Outcome, Phase, Seat,
};

/// 探索がすでに訪れた盤面をどうマージするか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlanKey {
    /// マージしない。行動の列をすべて数える（葉は残さない）。
    #[default]
    None,
    /// [`Game::state_hash_with_internals`]：盤面に加え、実体番号と乱数の状態も含む。
    StateHash,
    /// [`board_key`]：実体番号を正規化し、乱数状態などを除いた盤面のハッシュ。
    BoardKey,
}

/// 計画が終わる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LeafKind {
    /// 自分のターンが終わり、相手のターンが始まった。
    OpponentTurn,
    /// 相手が何かを選ばなければならない。ターンの残りは自分の計画ではない。
    OpponentChoice,
    /// 対局が終わった（攻撃が致命だった・デッキが尽きた など）。
    GameOver(Outcome),
}

/// 探索が記録した、形ごとの葉の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeafKinds {
    pub opponent_turn: usize,
    pub opponent_choice: usize,
    pub game_over: usize,
}

impl LeafKinds {
    pub fn total(&self) -> usize {
        self.opponent_turn + self.opponent_choice + self.game_over
    }

    fn add(&mut self, kind: LeafKind) {
        match kind {
            LeafKind::OpponentTurn => self.opponent_turn += 1,
            LeafKind::OpponentChoice => self.opponent_choice += 1,
            LeafKind::GameOver(_) => self.game_over += 1,
        }
    }
}

/// 探索を終了する盤面の分類・キーと、そこへ至る行動の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanLeaf {
    pub kind: LeafKind,
    /// 葉の盤面の [`PlanKey`]（[`PlanKey::None`] では0）。
    pub key: u64,
    /// 探索した盤面からこの葉までの行動。[`PlanConfig::keep_actions`] が立っていなければ空。
    pub actions: Vec<Action>,
}

/// 同じ [`PlanKey::BoardKey`] に至った2本の行動の列。1つの盤面として扱って失うものが無いかを調べるために残す。
/// 呼び出し側は探索した盤面から [`replay`] で両方を再生し、その先に起こりうることを比べる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeProbe {
    pub key: u64,
    /// 最初にその盤面へ至った列。
    pub first: Vec<Action>,
    /// 同じキーの盤面へ後から至った列。
    pub second: Vec<Action>,
}

/// `enumerate_plans` の呼び出しごとの探索上限と記録内容。
#[derive(Clone, Debug)]
pub struct PlanConfig {
    /// この数の状態を展開したら止める（それまでの葉は残る）。
    pub max_nodes: usize,
    /// この時間で止める（64回の展開ごとに確かめる）。`None` は時間の上限なし。
    pub max_time: Option<Duration>,
    /// 葉ごとに行動の列を1本残す（葉を再生するのに要る。メモリを食う）。
    pub keep_actions: bool,
    /// [`MergeProbe`] をこの数まで残す（0なら残さない）。[`PlanKey::BoardKey`] のときだけ働く。
    pub max_probes: usize,
}

impl Default for PlanConfig {
    fn default() -> Self {
        Self {
            max_nodes: 100_000,
            max_time: Some(Duration::from_secs(2)),
            keep_actions: false,
            max_probes: 0,
        }
    }
}

/// `enumerate_plans` の呼び出しごとの探索結果。
#[derive(Clone, Debug, Default)]
pub struct PlanReport {
    /// 盤面をどうマージしたか。
    pub key: PlanKey,
    /// 相異なる葉。見つけた順（1つの盤面につき1件。同じ葉に複数の行動の列が至っても1度だけ数える）。
    pub leaves: Vec<PlanLeaf>,
    /// 計画の数。盤面のキーを使うときは相異なる葉、[`PlanKey::None`] では行動の列。
    pub plans: usize,
    /// 展開した状態の数（探索した盤面を1つと数える）。
    pub nodes: usize,
    /// 探索の辺のために呼んだ `Game::clone` の回数（試した行動1つにつき1回）。
    pub clones: usize,
    /// キーがすでに表にあった子。その部分木はもう探索していない。
    pub merges: usize,
    pub kinds: LeafKinds,
    /// 探索が `max_nodes` か `max_time` に当たった。それまでの葉は一部でしかない。
    pub truncated: bool,
    pub elapsed: Duration,
    pub probes: Vec<MergeProbe>,
}

/// `game` から `seat` のターン内の計画を列挙する。重複の判定方法は `key` で指定する。
/// 相手の行動待ちか終局の盤面は探索せず葉として数える。マリガンの盤面ではパニックする。
///
/// `PlanKey::StateHash` と `PlanKey::BoardKey` はキーごとに盤面を1度だけ展開する。
/// `PlanKey::None` はすべての行動の並びをたどるため、大きい盤面では探索上限で打ち切る。
pub fn enumerate_plans(
    db: &CardDb,
    game: &Game,
    seat: Seat,
    key: PlanKey,
    config: &PlanConfig,
) -> PlanReport {
    // 時間の上限は画面とCPUに要り、そのぶん `max_time` を使う探索は決定的でない。
    let now = Instant::now;
    let mut search = PlanSearch {
        db,
        me: seat,
        key,
        config,
        seen: HashSet::new(),
        leaf_keys: HashSet::new(),
        owners: HashMap::new(),
        path: Vec::new(),
        leaves: Vec::new(),
        probes: Vec::new(),
        plans: 0,
        nodes: 0,
        clones: 0,
        merges: 0,
        kinds: LeafKinds::default(),
        truncated: false,
        deadline: config.max_time.map(|d| now() + d),
    };
    let start = now();
    search.run(game);
    let elapsed = start.elapsed();
    search.into_report(elapsed)
}

/// `game` から `actions` を再生する。記録した計画（[`PlanLeaf::actions`]）や [`MergeProbe`] を確かめるため。
pub fn replay(db: &CardDb, game: &Game, actions: &[Action]) -> Result<Game, String> {
    let mut g = game.clone();
    for &action in actions {
        g.step(db, action)
            .map_err(|_| format!("{action:?} is not legal after {actions:?}"))?;
    }
    Ok(g)
}

/// 実体番号を領域と位置で正規化した盤面のハッシュ。
///
/// `players`・`phase`・`turn`・`pending` をハッシュに含める。
/// `next_id`・乱数状態・トリガーのキューは含めない。
///
/// 実体番号は手札・場・クレストの位置と、デッキでは中身（カードIDと状態）の順から割り当て直す。
/// デッキの並びは意味を持たないので、同じ集まりなら並びが違っても同じ番号になる。
/// 処理待ちの起動や選択の参照先も同じ対応で書き換え、参照するカードを保つ。
/// 場のユニットのコピー元（`Unit::copy_source`）も同じ対応で書き換える。
/// コピー元が領域に無いときは、その個体を後から引き当てることが無いので同じ値にまとめる。
/// トリガーのキューは `Game::step` から戻った盤面では空になるため省く。
///
/// 乱数状態を除くため、同じキーにまとめた盤面でも後続のランダム効果の結果は異なりうる。
/// マージでは先に到達した盤面の後続だけを探索する。
/// 別の行動順の出目を失う場合があり、`MergeProbe` はマージした行動の並びを保存してその違いを調べるために使う。
///
/// `DefaultHasher` の64ビット値。同じ値でも異なる盤面の可能性がある。
/// 実行中の比較用であり永続化しない。
pub fn board_key(game: &Game) -> u64 {
    let mut g = game.clone();
    canonical_ids(&mut g);
    let mut hasher = DefaultHasher::new();
    g.players.hash(&mut hasher);
    g.phase.hash(&mut hasher);
    g.turn.hash(&mut hasher);
    g.pending.hash(&mut hasher);
    hasher.finish()
}

// 正規の番号：席ごとに、領域ごとの固定のタグと、その領域の中の位置。
// 参照（処理待ちの起動と選択）も同じ対応で振り直すので、"相手の場の1番" はカードの実体番号が何であれ1つの番号になる。
const HAND_TAG: u32 = 0;
const BOARD_TAG: u32 = 16;
const CREST_TAG: u32 = 32;
const DECK_TAG: u32 = 48;
const SEAT_STRIDE: u32 = 10_000;
/// プレイしているカードは、対象を選んでいる間どの領域にも無い。
const PLAYING_TAG: u32 = u32::MAX - 2;
/// どの領域にも無い個体への参照。用途は2つ。
/// 処理待ちの参照では想定外であり、起きると余分にマージされうる。
/// コピー元では元が場を離れた後に起こる。その個体を後から引き当てる読みは無いので、同じ値にまとめても盤面を取りこぼさない。
const GONE_TAG: u32 = u32::MAX - 3;

fn canonical_ids(game: &mut Game) {
    let mut map: HashMap<InstanceId, InstanceId> = HashMap::new();
    for seat in [Seat::First, Seat::Second] {
        let base = seat.index() as u32 * SEAT_STRIDE;
        let p = &game.players[seat.index()];
        for (i, h) in p.hand.iter().enumerate() {
            map.insert(h.id, InstanceId(base + HAND_TAG + i as u32));
        }
        for (i, u) in p.board.iter().enumerate() {
            map.insert(u.id, InstanceId(base + BOARD_TAG + i as u32));
        }
        for (i, c) in p.leader_area.crests.iter().enumerate() {
            map.insert(c.id, InstanceId(base + CREST_TAG + i as u32));
        }
    }
    for seat in [Seat::First, Seat::Second] {
        let base = seat.index() as u32 * SEAT_STRIDE;
        let p = &mut game.players[seat.index()];
        for (i, h) in p.hand.iter_mut().enumerate() {
            h.id = InstanceId(base + HAND_TAG + i as u32);
        }
        for (i, u) in p.board.iter_mut().enumerate() {
            u.id = InstanceId(base + BOARD_TAG + i as u32);
        }
        for (i, c) in p.leader_area.crests.iter_mut().enumerate() {
            c.id = InstanceId(base + CREST_TAG + i as u32);
        }
        // デッキのカードの番号が効くのは、手札から戻されたカードの同一性だけ。
        // 【スペルブースト時】のキューもその番号でカードを見つけるが、ここではキューは空。
        // 山札は順の無い集まりなので、並びではなく中身（カードIDと状態）で決めた順に振る。
        let mut order: Vec<usize> = (0..p.deck.len()).collect();
        order.sort_by(|&a, &b| p.deck[a].deck_order(&p.deck[b]));
        for (i, &index) in order.iter().enumerate() {
            let id = InstanceId(base + DECK_TAG + i as u32);
            let old = core::mem::replace(&mut p.deck[index].id, id);
            map.insert(old, id);
        }
    }
    // コピー元も同じ対応で振り直す。
    // `Unit::hand_state_source` はコピーを作るときに値を引き継ぎ、`Unit::reveal_hand_state` は `NONE` に戻すだけで、領域に無い元の個体を引き当てる読みは無い。
    // 領域に無い元は同じ値にまとめる。予約の値はそのまま残す。
    for seat in [Seat::First, Seat::Second] {
        for unit in &mut game.players[seat.index()].board {
            unit.copy_source = canonical_copy_source(unit.copy_source, &map);
        }
    }
    if let Some(pending) = &mut game.pending {
        let canonical = |id: InstanceId| map.get(&id).copied().unwrap_or(InstanceId(GONE_TAG));
        match &mut pending.activation {
            Activation::Play { card, .. } => card.id = InstanceId(PLAYING_TAG),
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => {
                *unit = canonical(*unit);
            }
            Activation::Fuse { card } => *card = canonical(*card),
        }
        for slot in &mut pending.slots {
            for picked in &mut slot.picked {
                *picked = canonical(*picked);
            }
        }
        match &mut pending.draft.enactment {
            Enactment::Play { id, .. } => *id = InstanceId(PLAYING_TAG),
            Enactment::Evolve { unit, .. }
            | Enactment::Engage { unit, .. }
            | Enactment::Fuse { target: unit, .. } => *unit = canonical(*unit),
            Enactment::Attack {
                attacker, target, ..
            } => {
                *attacker = canonical(*attacker);
                if let AttackTarget::Unit(id) = target {
                    *id = canonical(*id);
                }
            }
            Enactment::ArmExtraPp { .. } | Enactment::EndTurn { .. } => {}
        }
        if let Enactment::Fuse { materials, .. } = &mut pending.draft.enactment {
            for (id, _) in materials {
                *id = canonical(*id);
            }
        }
        if let Some(unit) = &mut pending.draft.enactment.before_mut().unit {
            unit.id = canonical(unit.id);
        }
    }
}

/// コピー元を `map` の対応で振り直す。個体を指さない予約の値はそのまま残し、対応の無い元は `GONE_TAG` にする。
fn canonical_copy_source(id: InstanceId, map: &HashMap<InstanceId, InstanceId>) -> InstanceId {
    if id == InstanceId::NONE || id == InstanceId::HAND_COPY {
        id
    } else {
        map.get(&id).copied().unwrap_or(InstanceId(GONE_TAG))
    }
}

/// マージを調べるために覚えておく行動の列の数。相異なるキーがこれより多い盤面では覚えるのをやめる。
/// すでに取った [`MergeProbe`] は残る。
const OWNERS_CAP: usize = 20_000;

struct PlanSearch<'a> {
    db: &'a CardDb,
    me: Seat,
    key: PlanKey,
    config: &'a PlanConfig,
    /// これまでに展開した状態のキー（[`PlanKey::None`] では空）。
    seen: HashSet<u64>,
    /// これまでに記録した葉のキー（葉の盤面を1度だけ数えるため）。
    leaf_keys: HashSet<u64>,
    /// 展開したキーごとに、最初にそこへ至った行動の列（マージを調べている間だけ）。
    owners: HashMap<u64, Vec<Action>>,
    path: Vec<Action>,
    leaves: Vec<PlanLeaf>,
    probes: Vec<MergeProbe>,
    plans: usize,
    nodes: usize,
    clones: usize,
    merges: usize,
    kinds: LeafKinds,
    truncated: bool,
    deadline: Option<Instant>,
}

impl PlanSearch<'_> {
    fn run(&mut self, root: &Game) {
        match self.leaf_kind(root) {
            Some(kind) => self.record_leaf(root, kind),
            None => {
                if self.key != PlanKey::None {
                    let key = self.key_of(root);
                    self.seen.insert(key);
                    self.remember_owner(key);
                }
                self.visit(root);
            }
        }
    }

    // 時間の上限は画面とCPUに要り、そのぶん `max_time` を使う探索は決定的でない。
    fn visit(&mut self, game: &Game) {
        self.nodes += 1;
        if self.nodes > self.config.max_nodes {
            self.truncated = true;
            return;
        }
        if self.nodes.is_multiple_of(64)
            && let Some(deadline) = self.deadline
            && Instant::now() >= deadline
        {
            self.truncated = true;
            return;
        }
        for action in game.legal_actions(self.db) {
            let mut child = game.clone();
            self.clones += 1;
            child
                .step(self.db, action)
                .unwrap_or_else(|_| panic!("{action:?} was legal but rejected"));
            self.path.push(action);
            match self.leaf_kind(&child) {
                Some(kind) => self.record_leaf(&child, kind),
                None if self.key == PlanKey::None => self.visit(&child),
                None => {
                    let key = self.key_of(&child);
                    if self.seen.insert(key) {
                        self.remember_owner(key);
                        self.visit(&child);
                    } else {
                        self.merges += 1;
                        self.record_probe(key);
                    }
                }
            }
            self.path.pop();
            if self.truncated {
                return;
            }
        }
    }

    /// `game` で探索するターンが終わるなら、その終わり方。`None` なら自分の決断が続く。
    fn leaf_kind(&self, game: &Game) -> Option<LeafKind> {
        match game.phase {
            Phase::Main(seat) | Phase::Choosing(seat) if seat == self.me => None,
            Phase::Main(_) => Some(LeafKind::OpponentTurn),
            Phase::Choosing(_) => Some(LeafKind::OpponentChoice),
            Phase::Over(outcome) => Some(LeafKind::GameOver(outcome)),
            Phase::Mulligan(_) => unreachable!("a mulligan is not inside a turn"),
        }
    }

    fn key_of(&self, game: &Game) -> u64 {
        match self.key {
            PlanKey::None => 0,
            PlanKey::StateHash => game.state_hash_with_internals(),
            PlanKey::BoardKey => board_key(game),
        }
    }

    fn record_leaf(&mut self, game: &Game, kind: LeafKind) {
        self.kinds.add(kind);
        if self.key == PlanKey::None {
            self.plans += 1;
            return;
        }
        let key = self.key_of(game);
        if !self.leaf_keys.insert(key) {
            return;
        }
        self.plans += 1;
        let actions = if self.config.keep_actions {
            self.path.clone()
        } else {
            Vec::new()
        };
        self.leaves.push(PlanLeaf { kind, key, actions });
    }

    fn remember_owner(&mut self, key: u64) {
        if self.probes.len() >= self.config.max_probes || self.owners.len() >= OWNERS_CAP {
            return;
        }
        self.owners.insert(key, self.path.clone());
    }

    fn record_probe(&mut self, key: u64) {
        if self.probes.len() >= self.config.max_probes {
            return;
        }
        let Some(first) = self.owners.get(&key) else {
            return;
        };
        self.probes.push(MergeProbe {
            key,
            first: first.clone(),
            second: self.path.clone(),
        });
    }

    fn into_report(self, elapsed: Duration) -> PlanReport {
        PlanReport {
            key: self.key,
            leaves: self.leaves,
            plans: self.plans,
            nodes: self.nodes,
            clones: self.clones,
            merges: self.merges,
            kinds: self.kinds,
            truncated: self.truncated,
            elapsed,
            probes: self.probes,
        }
    }
}
