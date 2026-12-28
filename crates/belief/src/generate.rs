//! 知識だけから候補の `Game` を作る。
//!
//! 相手のデッキを事前分布から引き、知識の出来事を前から順にたどって、隠れた値を埋める。
//! 隠れた値は、引いた個体・選んだ個体・非公開で加えたカードの種類。
//! 埋めた記録（仮説）と、たどり直した相手の手札・デッキから、公開の盤面を使って `Game` を組み立てる。重みは使わない。
//! 払ったPPか場に出た値が観測者の見た値と合わない試行は捨てて、引き直す（上限あり）。
//! 厳密に扱えない所は、名前を付けた近似で進めて数える。真の盤面は受け取らない。

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{
    BoardLoss, CardDb, CardId, DrawMethod, EnterSource, Event, Game, HandOrigin, Held, InstanceId,
    Latent, LeaveTo, Picker, ReserveCard, ReserveMutation, ReserveZone, Rng, Seat, SeatSet,
    Selector, Trace, UnordMap, UnordSet, Zone,
};

use crate::HandStep;
use crate::check::Hypothesis;
use crate::hand::option_changes;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal};
use crate::prior::{CardCounts, DeckPrior, count_cards};
use crate::public::{OpponentHidden, UnitPrivate, Zones};
use crate::{Replay, Reserve};

/// 手札の誘発を起こした個体のIDを公開記録から求める。
fn hand_origin_actor(
    origin: &HandOrigin,
    subject: Option<InstanceId>,
    events: &[KnowledgeEvent],
    at: usize,
    seat: Seat,
) -> Option<InstanceId> {
    match origin {
        HandOrigin::AllyEvolved { .. }
        | HandOrigin::EnemySuperEvolved { .. }
        | HandOrigin::CardEnters { .. } => subject,
        HandOrigin::CardPlayed { .. } => played_actor_before(events, at, seat),
        _ => None,
    }
}

/// `at` までに `seat` が最後にプレイしたカードの手札での個体ID。
fn played_actor_before(events: &[KnowledgeEvent], at: usize, seat: Seat) -> Option<InstanceId> {
    events[..=at].iter().rev().find_map(|event| match event {
        KnowledgeEvent::Leave {
            seat: owner,
            to: LeaveTo::Played,
            cards: Reveal::Known(ids),
            ..
        } if *owner == seat => ids.first().copied(),
        _ => None,
    })
}

/// 生成が近似した所の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ApproxKind {
    /// 手札のカードのコピーとして場に出たユニットに、手札の分を持たせなかった。
    HandCopyState,
    /// 非公開で加えたカードの種類を、相手のデッキのカードから一様に選んだ。
    GeneratedKind,
    /// 結び付きの分からない隠れた選択を、選択の条件に適合する個体から一様に選んだ。
    /// 結果を隠す選択肢の組を一様に選び直したとき（当て先が分からず選び直せなかったときを含む）もこの種類。
    HiddenPick,
    /// 乱数で選ぶ数が分からないので1枚にした。
    PickCount,
    /// コピー元を、コピー元の集まりから一様に選んだ。
    CopySource,
    /// コピー元の集まりが空だったので、デッキのカードから作ったことにした。
    /// 真の対局にはコピー元がある（`CopyOf` は元があるときだけ積む）ので、ここへ来るのは生成が元を取れなかったとき。
    CopySourceMissing,
    /// 見えずに手札・デッキから出たカードを、その領域から一様に選んだ。
    HiddenLeave,
    /// 見えずに変身した結果を、後で公開された変身先から推測した。
    /// 変身先は、手札で自身を変身させるカードの変身先か、相手のデッキの種類を選ぶ変身の結果。
    /// 変身先の分からない変身の変身先をデッキのカードから選んだ。
    Transform,
    /// 同じ段で加えたカードのまとまりを、直前に加えた個体とした。
    GatheredGuess,
    /// 見えずに出た公開の種類のカードを、手札・デッキの個体の1つに結び付けた。
    VirtualReveal,
    /// 後で公開される個体を、公開の時点までに引いた。
    RevealedFirst,
    /// 絞って引くカードが足りず、条件を緩めた。
    DrawRelaxed,
    /// 引くカードが足りなかった。
    DrawShortfall,
    /// 知識の出来事を当てられなかった。仮説と `Game` が食い違う。
    /// 真の記録はたどり直せる（fuzz が毎手確かめる）ので、ここへ来るのは生成が埋めた値の誤り。
    ReplayFailed,
    /// たどり直した手札・デッキの枚数が公開の枚数と違ったので、枚数を合わせた。仮説と `Game` が食い違う。
    SizeRepaired,
    /// 消滅の枚数が公開の枚数に足りなかったので、デッキのカードの種類で埋めた。消滅の中身は核が読まない。
    BanishedFilled,
    /// 融合の素材の種類を、直前に消滅に加わった手札のカードの種類とした。
    FuseMaterials,
    /// 払ったPPか場に出た値が合わない試行を捨てて引き直した。`at` は捨てた試行の数（出来事の番号ではない）。
    Retried,
}

/// 生成が近似した所と、知識の出来事の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Approximation {
    pub kind: ApproxKind,
    pub at: usize,
}

/// 生成した候補。
#[derive(Clone, Debug)]
pub struct Candidate {
    /// 完全な `Game`（封をしない）。
    pub game: Game,
    /// 相手のデッキのリストと、隠れた個体ごとのカードの種類を含む仮説。
    pub hypothesis: Hypothesis,
    /// 生成が近似した所。
    pub approximations: Vec<Approximation>,
}

/// 生成できない理由。出来事の種類を理由に止めない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenerateError {
    /// 事前分布が、見えたカードをすべて含むデッキを返せない。
    PriorExhausted,
    /// 内部の不変条件の破れ。
    Invariant(&'static str),
}

impl core::fmt::Display for GenerateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            GenerateError::PriorExhausted => write!(f, "the prior cannot hold the seen cards"),
            GenerateError::Invariant(what) => write!(f, "invariant broken: {what}"),
        }
    }
}

impl core::error::Error for GenerateError {}

enum KnowledgeStorage<'a> {
    Borrowed(&'a PlayerKnowledge),
    Owned(PlayerKnowledge),
}

impl KnowledgeStorage<'_> {
    fn as_ref(&self) -> &PlayerKnowledge {
        match self {
            KnowledgeStorage::Borrowed(knowledge) => knowledge,
            KnowledgeStorage::Owned(knowledge) => knowledge,
        }
    }
}

/// 観測者の知識から候補を作る。初期化時の準備を複数の seed で使い回す。
pub struct Generator<'a> {
    db: &'a CardDb,
    knowledge: KnowledgeStorage<'a>,
    prepared: Prepared,
    shared: Shared,
}

impl<'a> Generator<'a> {
    /// 観測者の知識を借りて候補生成の準備をする。
    pub fn new(db: &'a CardDb, knowledge: &'a PlayerKnowledge) -> Self {
        Self::build(db, KnowledgeStorage::Borrowed(knowledge))
    }

    /// 観測者の知識を受け取り、所有したまま候補生成に使う。
    pub fn new_owned(db: &'a CardDb, knowledge: PlayerKnowledge) -> Self {
        Self::build(db, KnowledgeStorage::Owned(knowledge))
    }

    fn build(db: &'a CardDb, knowledge: KnowledgeStorage<'a>) -> Self {
        let prepared = Prepared::new(db, knowledge.as_ref());
        Self {
            db,
            knowledge,
            prepared,
            shared: Shared::default(),
        }
    }

    /// 候補生成に使う観測者の知識。
    pub fn knowledge(&self) -> &PlayerKnowledge {
        self.knowledge.as_ref()
    }

    /// 事前分布と seed から候補を作る。同じ入力なら同じ候補を返す。
    pub fn generate(&self, prior: &dyn DeckPrior, seed: u64) -> Result<Candidate, GenerateError> {
        generate_inner(
            self.db,
            self.knowledge.as_ref(),
            &self.prepared,
            &self.shared,
            prior,
            seed,
        )
    }
}

/// 知識・事前分布・seed から候補を1つ作る。候補ごとに準備が必要。
pub fn generate(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &dyn DeckPrior,
    seed: u64,
) -> Result<Candidate, GenerateError> {
    Generator::new(db, knowledge).generate(prior, seed)
}

fn generate_inner(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prepared: &Prepared,
    shared: &Shared,
    prior: &dyn DeckPrior,
    seed: u64,
) -> Result<Candidate, GenerateError> {
    // 払ったPPと場に出たユニットの画面に出る値は、観測者が見た値。合わない試行は捨てて引き直す。
    // 捨てた試行は、返す候補の `Retried` に数を書く。
    let mut best: Option<(usize, Candidate)> = None;
    for attempt in 0..ATTEMPTS {
        let mixed = seed ^ (attempt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        // 合わない値の数が今の最良に並んだ試行は、最良を入れ替えない。途中で止めても結果は変わらない。
        let limit = best.as_ref().map_or(usize::MAX, |(m, _)| *m);
        let Some((mismatches, mut candidate)) = Gen::new(
            db,
            knowledge,
            prepared,
            shared,
            mixed,
            seed,
            attempt % 2 == 0,
        )
        .run(prior, limit)?
        else {
            continue;
        };
        if attempt > 0 {
            candidate.approximations.push(Approximation {
                kind: ApproxKind::Retried,
                at: attempt,
            });
        }
        if mismatches == 0 {
            return Ok(candidate);
        }
        if best.as_ref().is_none_or(|(m, _)| mismatches < *m) {
            // 最後に返す候補には、`Retried` を足し直す。
            candidate
                .approximations
                .retain(|a| a.kind != ApproxKind::Retried);
            best = Some((mismatches, candidate));
        }
    }
    // どの試行も合わなければ、合わない値が最も少ない試行を返す。捨てた試行の数に数える。
    let mut candidate = best.expect("at least one attempt").1;
    candidate.approximations.push(Approximation {
        kind: ApproxKind::Retried,
        at: ATTEMPTS - 1,
    });
    Ok(candidate)
}

/// 試行の最大の回数（初回を含む）。単純さのために棄却で観測に合わせ、回数の分だけ時間を使う。
const ATTEMPTS: usize = 48;

/// 個体の起源を割り当てるために、事前分布からデッキを引く回数の上限。
const ORIGIN_DRAWS: usize = 8;
/// 同じ `SoftMode` で試す回数の上限。
const SOFT_MODE_DRAWS: usize = 3;

/// 推測で初期の個体に結び付けた種類（`soft_pins`）の扱い。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SoftMode {
    /// 後で名前が付く同じ種類の個体と同じ実体にしてよい。事前分布には多いほうの枚数を渡す。
    Merged,
    /// 後で名前が付く個体とは別の実体にする。事前分布には枚数の和を渡す。
    Separate,
    /// 推測を外す。
    Off,
}

impl SoftMode {
    fn next(self) -> Self {
        match self {
            Self::Merged => Self::Separate,
            Self::Separate | Self::Off => Self::Off,
        }
    }
}

/// 観測者の知識に名前が出る相手の個体。
#[derive(Clone, Debug)]
struct OriginEntry {
    id: InstanceId,
    /// 最初に名前が出た知識の出来事の番号。
    first: usize,
    /// 観測者が知っているカードの種類。分からなければ `None`。
    kind: Option<CardId>,
    /// 個体が公開されて手札かデッキを離れる出来事の番号。
    left: usize,
}

/// 観測者に見えない相手の個体を作る出来事の枠。
#[derive(Clone, Debug)]
struct OriginSlot {
    event: usize,
    /// 作れるカードの種類。`None` なら制約なし。
    allowed: Option<BTreeSet<CardId>>,
    /// 作る枚数。正確な枚数が分からなければ上限。
    capacity: usize,
    /// 手札で働く能力による変身の枠か。マッチングではほかの枠や初期デッキを先に試す。
    hand_group: bool,
    /// 変身元の種類。`TransformKind` の枠で、候補のデッキから容量を決める。
    source_kind: Option<CardId>,
}

impl OriginSlot {
    fn accepts(&self, kind: Option<CardId>) -> bool {
        match (&self.allowed, kind) {
            (None, _) | (_, None) => true,
            (Some(allowed), Some(kind)) => allowed.contains(&kind),
        }
    }
}

/// 試行と seed をまたいで使う値。必要になったときに求める。
#[derive(Default)]
struct Shared {
    /// 非公開の付与先を推定するための対応表。
    grant_plan: core::cell::OnceCell<GrantPlan>,
    /// カードDBの効果で生成される種類と変身先の種類。
    created_and_transformed: core::cell::OnceCell<(BTreeSet<CardId>, BTreeSet<CardId>)>,
}

/// `Leave` で公開された種類を個体に割り当てる処理。出来事の順に実行する。
enum LeaveAction {
    /// 公開された個体に種類を割り当てる。
    Pin {
        id: InstanceId,
        kind: CardId,
        /// デッキを出る出来事の番号。それまではデッキに残す。
        keep: Option<usize>,
        /// 初期デッキから引く期限。
        needed: Option<usize>,
    },
    /// 種類だけが公開されたカードを初期デッキの個体に仮に割り当てる。
    Virtual { at: usize, kinds: Vec<CardId> },
}

/// カードDBと観測者の知識から作り、試行と seed をまたいで使う準備。
struct Prepared {
    observer: Seat,
    /// 相手の初期デッキの個体ID。非公開の個体には仮のIDを振る。
    pool: Vec<InstanceId>,
    /// 観測者に見えない相手の初期手札の枚数。
    hidden_initial_hand: usize,
    /// 候補内で次に振る仮の個体ID。
    next_synth: u32,
    /// 相手だけが知る変身で次に振る個体ID。
    next_hidden: u32,
    /// 観測者の知識に名前が出る相手の個体。
    origin_entries: Vec<OriginEntry>,
    /// 個体が最初に公開される出来事の番号・引く期限・公開される前にいた領域。
    needed_other_info: UnordMap<InstanceId, (usize, usize, ReserveZone)>,
    /// 相手の手札を離れる個体ごとに、引く期限と手札を離れる出来事の番号を記録する。
    hand_leaves: UnordMap<InstanceId, (usize, usize)>,
    /// 相手の手札・デッキに隠れて加わったコピーの出来事の番号と、コピー元の種類の候補。
    /// 値が `None` なら種類は絞らない。
    copy_enter_kinds: UnordMap<usize, Option<BTreeSet<CardId>>>,
    /// 知識の出来事が、初期リストの宣言のほかに名指す個体。入れ替えの相手にしない。
    named: UnordSet<InstanceId>,
    /// 各個体を最後に名指す知識の出来事の番号。それより前に手札・デッキから消すと矛盾する。
    last_named: UnordMap<InstanceId, usize>,
    /// マリガンで戻る位置に引く、隠れた引きの出来事の番号。公開される個体は引けない。
    protected_draws: UnordSet<usize>,
    /// マリガンで戻る手札の位置。そこに引くカードは、公開される個体にしない。
    returned_positions: UnordSet<(Seat, usize)>,
    /// 席ごとの、マリガンで手札を戻す最後の出来事の番号。これより前の引きだけが、戻る位置に当たりうる。
    mulligan_end: [usize; 2],
    /// 相手の非公開の引きの枠。1枚ごとに出来事の番号と引き方を持つ。
    slots: Vec<(usize, DrawMethod)>,
    /// 相手の燃えた引き。出来事の番号の昇順に、番号と引き方を持つ。公開される個体は割り当てない。
    burns: Vec<(usize, DrawMethod)>,
    /// 観測者の燃えた引きで種類が分かるもの。出来事の番号の昇順に、番号と種類と引き方を持つ。
    own_burns: Vec<(usize, CardId, DrawMethod)>,
    /// 種類を公開して領域を出た個体の種類と出来事の番号。
    leave_kinds: UnordMap<InstanceId, CardId>,
    leave_at: UnordMap<InstanceId, usize>,
    /// 隠れた選択のうち、選んだ個体が手札から出る（変身するか、すぐ次に手札を離れる）もの。
    /// 後で公開される個体を、ほかに選べる個体があるうちは選ばない。
    pick_avoids_pinned: UnordSet<usize>,
    /// `Leave` の種類の割り当てを出来事の順に並べる。
    leave_actions: Vec<LeaveAction>,
    has_virtual_leaves: bool,
    /// `Pick` が初期デッキの個体を名指す出来事（出来事の番号, ID）。
    picked_pool_ids: Vec<(usize, InstanceId)>,
    /// 乱数を含まないときの `pinned`・`needed_pool`・`keep_in_deck`。
    pinned_base: BTreeMap<InstanceId, CardId>,
    needed_pool_base: Vec<(usize, InstanceId)>,
    keep_in_deck_base: Vec<(usize, InstanceId)>,
    /// 相手の隠れた個体を作る出来事の枠（手札の変身の枠を除く）。
    origin_slots: Vec<OriginSlot>,
    /// 手札で自身を変身させるカードと変身先の組。手札での変身を推定する必要がなければ空。
    self_transforms: Vec<(CardId, CardId)>,
}

struct Gen<'a> {
    db: &'a CardDb,
    knowledge: &'a PlayerKnowledge,
    shared: &'a Shared,
    prep: &'a Prepared,
    observer: Seat,
    opp: Seat,
    /// 候補を作るための乱数。対局の乱数とは別に持ち、候補を作っても対局の乱数は進めない。
    rng: Rng,
    seed: u64,
    /// 手札への隠れた付与の当て先を、公開の付与に合わせて優先するか。試行ごとに交互に切り替え、優先しない試行では全体から選ぶ。
    prefer_grant_targets: bool,
    /// 払ったPPか場に出た値が、プレイした個体の状態と合わなかった回数。
    mismatches: usize,
    replay: Replay<'a>,
    completed: Vec<Event>,
    approx: Vec<Approximation>,
    /// 相手の初期のデッキの個体のID（初期リストの並び）。
    pool: Vec<InstanceId>,
    /// 相手の初期デッキを復元するときに参照する `pool` の次の添え字。
    initial_deck_cursor: usize,
    /// 相手の隠れた個体を作る出来事の枠。
    origin_slots: Vec<OriginSlot>,
    /// 起源の割り当てで各出来事に振り分けた個体の並び。キーは出来事の番号。
    origins: BTreeMap<usize, Vec<InstanceId>>,
    /// 公開された種類（初期の個体と、非公開で作られた個体）。
    pinned: BTreeMap<InstanceId, CardId>,
    /// 割り当てた、初期の個体のカードの種類。
    kind_of: BTreeMap<InstanceId, CardId>,
    /// 公開されるまでに引かれていなければならない個体（期限の出来事の番号, ID）。
    /// 整列の後で末尾に足すので、期限の昇順とは限らない。
    needed_pool: Vec<(usize, InstanceId)>,
    /// 推測で結び付けた公開の種類を持つ個体（見えずに出たカード・コピー元・融合の対象）。
    soft_pins: Vec<InstanceId>,
    /// `soft_pins` の各個体がどの出来事まで手札かデッキに残る必要があるかを示す番号。
    soft_present: BTreeMap<InstanceId, usize>,
    /// 観測者が相手のカードをコピーした出来事の番号と、コピーしたカードの種類。
    copy_kinds: UnordMap<usize, CardId>,
    /// 直前のコピーの出来事の番号と、同じ効果でコピー元にした個体。
    last_copy: Option<(usize, Vec<InstanceId>)>,
    /// 後で公開される個体のうち、相手の初期手札に割り当てたもの。
    hand_pins: Vec<InstanceId>,
    /// デッキから出るまでデッキに置いておく個体（出来事の番号, ID）。
    keep_in_deck: Vec<(usize, InstanceId)>,
    /// 見えずに手札・デッキから出る、公開の種類のカードに結び付けた個体（出来事の番号 → ID）。
    virtual_leaves: BTreeMap<usize, Vec<InstanceId>>,
    /// 直前の隠れた選択の位置・まとまり・条件・選んだ個体・選んだ者。
    /// すぐ次の、同じ領域からの隠れた移動は、このまとまりの個体を使う（プレイヤーの選択も、複数枚を選んだときは同じ）。
    last_pick: Option<(
        usize,
        cardsim_core::GroupRef,
        Selector,
        Vec<InstanceId>,
        Picker,
    )>,
    /// 宣言したデッキに無く、変身でしか作れない種類。後で公開される個体が変身の結果でなければならない条件に使う。
    transform_only: BTreeSet<CardId>,
    /// 変身の元の手札の選択に要る条件（選択の番号、条件）。隠れた引きは、その番号までに、適合するカードを1枚手札に置く。
    required_hand: Vec<(usize, HandNeed)>,
    /// 非公開のまとまりに次に振る番号（席ごと）。
    next_private_group: [u32; 2],
    slot_cursor: usize,
    /// デッキのカードの種類（非公開で加えたカードの種類の候補）。
    deck_kinds: Vec<CardId>,
    next_synth: u32,
    hand_initial_kinds: Vec<CardId>,
    played: UnordMap<InstanceId, ReserveCard>,
    /// プレイで手札から出たカードの、手札でのコストが変わっていたか（個体IDごと）。
    played_cost_changed: UnordMap<InstanceId, bool>,
    /// 相手の起点グループに、候補の値で埋めた起点（まとまりごと）。
    filled_origins: UnordMap<cardsim_core::GroupRef, HandOrigin>,
    unit_private: Vec<(InstanceId, UnitPrivate)>,
    last_hand_banished: Vec<CardId>,
    banished: Vec<CardId>,
    /// 「それ」のまとまり（`Gathered` の番号ごとの個体）。結果を隠す選択肢の段は番号でまとまりを名指す。
    gathered: UnordMap<cardsim_core::GroupRef, Vec<InstanceId>>,
}

/// 手札で自身を変身させるカードと、その変身先。
fn self_transforms(db: &CardDb) -> Vec<(CardId, CardId)> {
    fn walk(card: CardId, effect: &cardsim_core::Effect, out: &mut Vec<(CardId, CardId)>) {
        if let cardsim_core::Effect::TransformThis(into) = effect {
            out.push((card, *into));
        }
        for inner in effect.nested() {
            walk(card, inner, out);
        }
    }
    let mut out = Vec::new();
    for def in db.iter() {
        for ability in &def.abilities {
            walk(def.id, &ability.effect, &mut out);
        }
    }
    // `db` の走査順に頼らず、乱数が選ぶ変身元の並びを固定する。
    out.sort_unstable();
    out
}
/// 効果が手札で `into` に変身するか。
fn transforms_into(effect: &cardsim_core::Effect, into: CardId) -> bool {
    matches!(effect, cardsim_core::Effect::TransformThis(target) if *target == into)
        || effect
            .nested()
            .into_iter()
            .any(|e| transforms_into(e, into))
}

/// 手札で変身するまでに必要な起点の数。
fn required_firings(effect: &cardsim_core::Effect) -> u32 {
    match effect {
        cardsim_core::Effect::If(cardsim_core::Cond::XRaisedAtLeast(n), _) => u32::from(*n),
        cardsim_core::Effect::Afterwards(inner) => required_firings(inner),
        // 起点ごとにXが1ずつ増えるので、すべての段の条件を満たすには最大の増加分が必要。
        cardsim_core::Effect::Seq(steps) => steps.iter().map(required_firings).max().unwrap_or(1),
        _ => 1,
    }
}

/// 効果がカード自身のコストを下げるなら、その負の変化。
fn self_discount(effect: &cardsim_core::Effect) -> Option<i32> {
    if let cardsim_core::Effect::ModifyCost(cardsim_core::effect::Target::This, n) = effect
        && i32::from(*n) < 0
    {
        return Some(i32::from(*n));
    }
    effect.nested().into_iter().find_map(self_discount)
}
/// 選択の席と領域（`Selector` が持つとき）。
fn selector_zone(selector: &Selector) -> Option<(Seat, ReserveZone)> {
    match selector {
        Selector::Zone { seat, zone, .. } | Selector::Choice { seat, zone, .. } => {
            Some((*seat, *zone))
        }
        _ => None,
    }
}

/// 選択の当て先のまとまり。
fn selector_group(selector: &Selector) -> Option<cardsim_core::GroupRef> {
    match selector {
        Selector::Group(group) => Some(*group),
        Selector::Element { group, .. } => Some(*group),
        _ => None,
    }
}

/// 選択の対象になり得るカードの枚数の上限。
fn selector_capacity(
    selector: &Selector,
    at: usize,
    group_caps: &UnordMap<cardsim_core::GroupRef, usize>,
    hand_before: &[[usize; 2]],
    deck_before: &[[usize; 2]],
    sizes_before: &[usize],
) -> usize {
    let zone_cap = |seat: Seat, zone: ReserveZone| match zone {
        ReserveZone::Hand => hand_before.get(at).map_or(0, |h| h[seat.index()]),
        ReserveZone::Deck => deck_before.get(at).map_or(0, |d| d[seat.index()]),
    };
    match selector {
        Selector::Group(group) => group_caps
            .get(group)
            .copied()
            .unwrap_or_else(|| sizes_before.get(at).copied().unwrap_or(0)),
        Selector::Element { .. } => 1,
        Selector::Zone { seat, zone, .. } | Selector::Choice { seat, zone, .. } => {
            zone_cap(*seat, *zone)
        }
        Selector::FuseTarget { seat, .. } => zone_cap(*seat, ReserveZone::Hand),
    }
}

/// 変身の元の手札の選択に要る条件。
#[derive(Clone)]
enum HandNeed {
    /// 絞り（乱数の手札の選択）。
    Filter(cardsim_core::CardFilter),
    /// 選択の枠（プレイヤーの手札の選択）。
    Choice(cardsim_core::ChoiceFilter),
}

impl HandNeed {
    /// 手札にあるカードが選択の時点で選べるか。手札のコスト（選択と同じ判定）で見る。
    fn matches_hand(&self, db: &CardDb, card: &ReserveCard) -> bool {
        match self {
            HandNeed::Filter(filter) => {
                let def = db.get(card.card());
                filter.matches_at(def, card.cost(def))
            }
            HandNeed::Choice(filter) => filter.matches_reserve_card(db, card),
        }
    }

    /// デッキにあって、これから手札に置くカードが条件に合うか。デッキのコストで見る。
    fn matches_deck(&self, db: &CardDb, card: &ReserveCard) -> bool {
        match self {
            HandNeed::Filter(filter) => {
                let def = db.get(card.card());
                filter.matches_at(def, cardsim_core::state::deck_card_cost(card, def))
            }
            // コストを見る選択だけ、デッキのコストで見る。ほかは同じ判定。
            HandNeed::Choice(cardsim_core::ChoiceFilter::AllyHandFollowerOfTribe {
                tribe,
                max_cost,
            }) => {
                let def = db.get(card.card());
                def.kind == cardsim_core::CardKind::Follower
                    && def.tribes.matches(*tribe)
                    && max_cost
                        .is_none_or(|max| cardsim_core::state::deck_card_cost(card, def) <= max)
            }
            HandNeed::Choice(filter) => filter.matches_reserve_card(db, card),
        }
    }
}

/// カードDBから生成先と変身先の種類を集める。
/// 試行で個体に割り当てた種類に絞らず、どの試行で最初に求めても同じ集合にする。
fn created_and_transformed(db: &CardDb) -> (BTreeSet<CardId>, BTreeSet<CardId>) {
    fn walk(
        effect: &cardsim_core::Effect,
        created: &mut BTreeSet<CardId>,
        transformed: &mut BTreeSet<CardId>,
    ) {
        let add = |set: &mut BTreeSet<CardId>, kind: CardId| {
            set.insert(kind);
        };
        match effect {
            cardsim_core::Effect::Summon(card, _)
            | cardsim_core::Effect::SummonForOpponent(card, _)
            | cardsim_core::Effect::AddToHand(card, _)
            | cardsim_core::Effect::AddToDeck(card, _) => add(created, *card),
            cardsim_core::Effect::SummonOneOf { cards, .. } => {
                for &card in cards {
                    add(created, card);
                }
            }
            cardsim_core::Effect::ReplaceDeck(cards) => {
                for &card in cards {
                    add(created, card);
                }
            }
            cardsim_core::Effect::TransformThis(into)
            | cardsim_core::Effect::Transform(_, into)
            | cardsim_core::Effect::TransformHandAndDeck { into, .. } => add(transformed, *into),
            _ => {}
        }
        for inner in effect.nested() {
            walk(inner, created, transformed);
        }
    }
    let mut created = BTreeSet::new();
    let mut transformed = BTreeSet::new();
    for def in db.iter() {
        for ability in &def.abilities {
            walk(&ability.effect, &mut created, &mut transformed);
        }
    }
    (created, transformed)
}

/// 隠れた選択のうち、選んだ個体が手札から出る（変身するか、すぐ次に同じ席の手札から隠れて出る）ものの番号。
/// その選択で後で公開される個体を選ぶと、公開の時点でその個体が手札に無くなる。
fn pick_avoidance(events: &[KnowledgeEvent]) -> UnordSet<usize> {
    // 隠れた変身が取るまとまり。まとまりは作った出来事に1つずつなので、変身は必ず選択より後。
    let mut taken: UnordSet<cardsim_core::GroupRef> = UnordSet::new();
    for event in events {
        if let KnowledgeEvent::Transform {
            at: selector,
            from: Reveal::Hidden,
            ..
        } = event
            && let Some(group) = selector_group(selector)
        {
            taken.insert(group);
        }
    }
    // 複数枚を選ぶ選択は、同じまとまりに `Pick` が続く。まとまりの最後の `Pick` の次の出来事が、選んだ個体を出す。
    // デッキに戻す移動は `Leave` ではなく `Enter`（`Moved`）で積まれる。
    let mut last: UnordMap<cardsim_core::GroupRef, usize> = UnordMap::new();
    for (at, event) in events.iter().enumerate() {
        if let KnowledgeEvent::Pick {
            from,
            out,
            picked: Reveal::Hidden,
            ..
        } = event
            && selector_zone(from).is_some_and(|(_, zone)| zone == ReserveZone::Hand)
        {
            last.insert(*out, at);
        }
    }
    let mut avoid = UnordSet::new();
    for (at, event) in events.iter().enumerate() {
        let KnowledgeEvent::Pick {
            from,
            out,
            picked: Reveal::Hidden,
            ..
        } = event
        else {
            continue;
        };
        let Some((seat, ReserveZone::Hand)) = selector_zone(from) else {
            continue;
        };
        // 【融合】の素材は、選んだ個体が素材として消える（1枚の選択も、すぐ次の移動と結び付けない）。
        let fused = matches!(
            from,
            Selector::Choice {
                filter: cardsim_core::ChoiceFilter::FusionMaterial(_),
                ..
            }
        );
        let leaves = last.get(out).is_some_and(|&last_at| {
            matches!(
                events.get(last_at + 1),
                Some(KnowledgeEvent::Leave {
                    seat: leave_seat,
                    from: ReserveZone::Hand,
                    cards: Reveal::Hidden,
                    ..
                }) if *leave_seat == seat
            ) || matches!(
                events.get(last_at + 1),
                Some(KnowledgeEvent::Enter {
                    seat: enter_seat,
                    zone: ReserveZone::Deck,
                    source: KnowledgeSource::Moved {
                        from: ReserveZone::Hand,
                    },
                    cards: Reveal::Hidden,
                    ..
                }) if *enter_seat == seat
            )
        });
        if fused || leaves || taken.contains(out) {
            avoid.insert(at);
        }
    }
    avoid
}

/// 選択で与えるテキストと登場時に公開されたテキストの対応表。
struct GrantPlan {
    /// 手札で選んだ個体に与えるテキストの並び（選択のまとまりごと、出来事の順）。
    picks: UnordMap<cardsim_core::GroupRef, Vec<(CardId, u8)>>,
    /// 登場時に公開された手札での付与の並び（個体IDごと）。
    played: UnordMap<InstanceId, Vec<(CardId, u8)>>,
}

/// 観測者の知識から非公開の選択に続く付与と登場時の公開の付与を集める。
fn grant_plan(events: &[KnowledgeEvent], opp: Seat) -> GrantPlan {
    let mut hand_groups: UnordSet<cardsim_core::GroupRef> = UnordSet::new();
    for event in events {
        if let KnowledgeEvent::Pick {
            from,
            out,
            picked: Reveal::Hidden,
            ..
        } = event
            && selector_zone(from) == Some((opp, ReserveZone::Hand))
        {
            hand_groups.insert(*out);
        }
    }
    let mut picks: UnordMap<cardsim_core::GroupRef, Vec<(CardId, u8)>> = UnordMap::new();
    for event in events {
        if let KnowledgeEvent::Mutate {
            at,
            op: ReserveMutation::GrantText { card, ability },
        } = event
            && let Some(group) = selector_group(at)
            && hand_groups.contains(&group)
        {
            picks.entry(group).or_default().push((*card, *ability));
        }
    }
    let mut played: UnordMap<InstanceId, Vec<(CardId, u8)>> = UnordMap::new();
    for event in events {
        if let KnowledgeEvent::Leave {
            seat,
            to: LeaveTo::Played,
            cards: Reveal::Known(ids),
            played: Some(play),
            ..
        } = event
            && *seat == opp
            && let Some(entry) = &play.entry
            && !entry.granted.is_empty()
        {
            for &id in ids {
                played.insert(id, entry.granted.clone());
            }
        }
    }
    GrantPlan { picks, played }
}

/// 個体ごとに、最初に名指した知識の出来事の番号。
fn first_named(events: &[KnowledgeEvent]) -> UnordMap<InstanceId, usize> {
    let mut first = UnordMap::new();
    let mut named: Vec<InstanceId> = Vec::new();
    for (at, event) in events.iter().enumerate() {
        named.clear();
        named_ids(event, &mut named);
        for &id in &named {
            first.entry(id).or_insert(at);
        }
    }
    first
}

/// 各個体を最後に名指す知識の出来事の番号を返す。
fn last_named(events: &[KnowledgeEvent]) -> UnordMap<InstanceId, usize> {
    let mut last = UnordMap::new();
    let mut named: Vec<InstanceId> = Vec::new();
    for (at, event) in events.iter().enumerate() {
        named.clear();
        named_ids(event, &mut named);
        for &id in &named {
            last.insert(id, at);
        }
    }
    last
}

/// 見えずに出る個体の候補から、後で公開される個体を、ほかに選べる個体があるうちは外す。
/// 外すと選ぶ数に足りないときは、全部の候補を残す。
/// 足りない分を先に乱数で決めると、後で公開された種類に合わせて選ぶ前に、適合する個体を落としてしまう。
fn unrevealed_candidates<T: Copy>(
    candidates: &[(InstanceId, T)],
    len: usize,
    avoided: impl Fn(InstanceId) -> bool,
) -> Vec<(InstanceId, T)> {
    let unspoken: Vec<(InstanceId, T)> = candidates
        .iter()
        .copied()
        .filter(|(id, _)| !avoided(*id))
        .collect();
    if unspoken.len() >= len {
        return unspoken;
    }
    candidates.to_vec()
}

/// 見えずに出る個体の候補から外す、後で公開される個体かどうか。
fn avoided_ids(
    pinned: &BTreeMap<InstanceId, CardId>,
    named: &UnordSet<InstanceId>,
    needed_pool: &[(usize, InstanceId)],
    id: InstanceId,
) -> bool {
    pinned.contains_key(&id) || named.contains(&id) || needed_pool.iter().any(|&(_, n)| n == id)
}

/// 割り当てた起源。
#[derive(Clone, Copy, Debug)]
enum MatchedOrigin {
    Initial,
    /// `pool` に推測で置いた個体と同じ個体として扱う。
    SoftInitial(InstanceId),
    Slot(usize),
}

/// 二部グラフの右側で個体1枚を受け入れる枠。
#[derive(Clone, Copy, Debug)]
enum OriginRight {
    Initial(CardId),
    SoftInitial(SoftUnit),
    Slot(usize),
}

/// 種類を推測した `pool` の個体。
#[derive(Clone, Copy, Debug)]
struct SoftUnit {
    id: InstanceId,
    kind: CardId,
    /// どの出来事まで手札かデッキに残る必要があるかを示す番号。
    present: usize,
}

/// 個体を出来事の枠か初期デッキの枠に割り当てる。
/// `soft_units` は種類を推測した `pool` の個体。同じ種類の個体を割り当てて統合できる。
/// 統合できるのは `soft.present` より後に手札かデッキを離れる個体だけ。
/// 同じ割り当てに偏らないように辺の順を乱数で変える。
fn match_origins(
    entries: &[OriginEntry],
    slots: &[OriginSlot],
    deck_units: &[CardId],
    soft_units: &[SoftUnit],
    rng: &mut Rng,
    relax_slots: bool,
    relax_initial: bool,
) -> Option<Vec<MatchedOrigin>> {
    let slot_units: usize = slots.iter().map(|slot| slot.capacity).sum();
    let mut rights: Vec<OriginRight> =
        Vec::with_capacity(deck_units.len() + soft_units.len() + slot_units);
    for (index, slot) in slots.iter().enumerate() {
        rights.extend(core::iter::repeat_n(
            OriginRight::Slot(index),
            slot.capacity,
        ));
    }
    for &kind in deck_units {
        rights.push(OriginRight::Initial(kind));
    }
    rights.extend(soft_units.iter().copied().map(OriginRight::SoftInitial));
    let mut adjacency: Vec<Vec<usize>> = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut row = Vec::new();
        let mut hand_group_row = Vec::new();
        for (right_index, right) in rights.iter().enumerate() {
            let (hand_group, ok) = match right {
                OriginRight::Initial(kind) => (
                    false,
                    relax_initial || entry.kind.is_none_or(|entry_kind| entry_kind == *kind),
                ),
                OriginRight::SoftInitial(soft) => (
                    false,
                    entry.kind.is_none_or(|entry_kind| entry_kind == soft.kind)
                        && entry.left > soft.present,
                ),
                OriginRight::Slot(index) => {
                    let slot = &slots[*index];
                    (
                        slot.hand_group,
                        slot.event < entry.first && (relax_slots || slot.accepts(entry.kind)),
                    )
                }
            };
            if !ok {
                continue;
            }
            if hand_group {
                hand_group_row.push(right_index);
            } else {
                row.push(right_index);
            }
        }
        if row.is_empty() && hand_group_row.is_empty() {
            return None;
        }
        rng.shuffle(&mut row);
        rng.shuffle(&mut hand_group_row);
        let mut edges = row;
        edges.extend(hand_group_row);
        adjacency.push(edges);
    }
    fn augment(
        left: usize,
        adjacency: &[Vec<usize>],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for &right in &adjacency[left] {
            if core::mem::replace(&mut seen[right], true) {
                continue;
            }
            if owner[right].is_none_or(|other| augment(other, adjacency, owner, seen)) {
                owner[right] = Some(left);
                return true;
            }
        }
        false
    }
    let mut owner: Vec<Option<usize>> = vec![None; rights.len()];
    let mut seen = vec![false; rights.len()];
    for left in 0..entries.len() {
        seen.fill(false);
        if !augment(left, &adjacency, &mut owner, &mut seen) {
            return None;
        }
    }
    let mut out: Vec<Option<MatchedOrigin>> = vec![None; entries.len()];
    for (right_index, assigned) in owner.iter().enumerate() {
        let Some(left) = *assigned else {
            continue;
        };
        out[left] = Some(match rights[right_index] {
            OriginRight::Initial(_) => MatchedOrigin::Initial,
            OriginRight::SoftInitial(soft) => MatchedOrigin::SoftInitial(soft.id),
            OriginRight::Slot(index) => MatchedOrigin::Slot(index),
        });
    }
    out.into_iter().collect()
}

/// 割り当ての結果。
struct SplitOrigins {
    /// 初期デッキの空き枠に割り当てた個体。
    initial: Vec<OriginEntry>,
    /// 同じ個体として扱う組。`pool` に推測で置いた個体IDと後で名前が付く個体を対応付ける。
    merged: Vec<(InstanceId, OriginEntry)>,
    /// 出来事が作る個体の並び。キーは出来事の番号。
    origins: BTreeMap<usize, Vec<InstanceId>>,
}

/// 割り当てを、初期デッキに入れる個体・推測した個体と統合する組・出来事が作る個体に分ける。
fn split_matches(
    entries: &[OriginEntry],
    slots: &[OriginSlot],
    matched: Vec<MatchedOrigin>,
) -> SplitOrigins {
    let mut initial = Vec::new();
    let mut merged = Vec::new();
    let mut origins: BTreeMap<usize, Vec<InstanceId>> = BTreeMap::new();
    for (entry, origin) in entries.iter().zip(matched) {
        match origin {
            MatchedOrigin::Initial => initial.push(entry.clone()),
            MatchedOrigin::SoftInitial(id) => merged.push((id, entry.clone())),
            MatchedOrigin::Slot(index) => {
                origins
                    .entry(slots[index].event)
                    .or_default()
                    .push(entry.id);
            }
        }
    }
    SplitOrigins {
        initial,
        merged,
        origins,
    }
}

impl Prepared {
    /// 知識の出来事を順に調べて、起源の割り当てと復元に必要な個体や枚数を集める。
    fn new(db: &CardDb, knowledge: &PlayerKnowledge) -> Self {
        let events = knowledge.events();
        let observer = knowledge.seat();
        let opp = observer.other();
        // 出来事が名指す個体のIDの最大。
        let mut max_id = 0u32;
        let mut max_hidden = InstanceId::hidden_base(opp);
        let mut see = |id: InstanceId| match id.hidden_owner() {
            None => max_id = max_id.max(id.0 + 1),
            Some(owner) if owner == opp => max_hidden = max_hidden.max(id.0 + 1),
            Some(_) => {}
        };
        let mut defined: UnordMap<InstanceId, usize> = UnordMap::new();
        let mut hand_count = [0usize; 2];
        let mut deck_count = [0usize; 2];
        let mut hand_before: Vec<[usize; 2]> = Vec::with_capacity(events.len());
        let mut deck_before: Vec<[usize; 2]> = Vec::with_capacity(events.len());
        let mut sizes_before: Vec<usize> = Vec::with_capacity(events.len());
        let mut named_buf: Vec<InstanceId> = Vec::new();
        let mut returned_positions: UnordSet<(Seat, usize)> = UnordSet::new();
        let mut mulligan_end = [0usize; 2];
        let mut slots: Vec<(usize, DrawMethod)> = Vec::new();
        let mut burns: Vec<(usize, DrawMethod)> = Vec::new();
        let mut own_burns: Vec<(usize, CardId, DrawMethod)> = Vec::new();
        let mut hidden_initial_hand = 0usize;
        let mut hidden_initial_deck = 0usize;
        let mut pool: Vec<InstanceId> = Vec::new();
        for (at, event) in events.iter().enumerate() {
            hand_before.push(hand_count);
            deck_before.push(deck_count);
            sizes_before.push(hand_count[opp.index()] + deck_count[opp.index()]);
            named_buf.clear();
            named_ids(event, &mut named_buf);
            for &id in &named_buf {
                see(id);
            }
            match event {
                KnowledgeEvent::Leave {
                    seat, from, len, ..
                } => match from {
                    ReserveZone::Hand => {
                        hand_count[seat.index()] = hand_count[seat.index()].saturating_sub(*len);
                    }
                    ReserveZone::Deck => {
                        deck_count[seat.index()] = deck_count[seat.index()].saturating_sub(*len);
                    }
                },
                KnowledgeEvent::Burned {
                    seat, method, kind, ..
                } => {
                    deck_count[seat.index()] = deck_count[seat.index()].saturating_sub(1);
                    if *seat == opp {
                        burns.push((at, method.clone()));
                    } else if let Reveal::Known(kind) = kind {
                        own_burns.push((at, *kind, method.clone()));
                    }
                }
                KnowledgeEvent::Enter {
                    seat,
                    zone,
                    at: pos,
                    source,
                    len,
                    ..
                } => {
                    // 手札からの移動は `Leave` でなく移動先の `Enter` になるので、ここで手札の枚数から引く。
                    // 枚数を減らさないと、後で手札の末尾に加わるカードをマリガンの引き直しと取り違える。
                    if matches!(
                        source,
                        KnowledgeSource::Moved {
                            from: ReserveZone::Hand
                        }
                    ) {
                        hand_count[seat.index()] = hand_count[seat.index()].saturating_sub(*len);
                    }
                    match zone {
                        ReserveZone::Hand => match pos {
                            Some(pos) if *pos < hand_count[seat.index()] => {
                                // マリガンで埋まった位置にカードを入れると、元のカードはデッキに戻る。
                                returned_positions.insert((*seat, *pos));
                                mulligan_end[seat.index()] = at;
                            }
                            _ => hand_count[seat.index()] += len,
                        },
                        ReserveZone::Deck => match pos {
                            Some(pos) => {
                                deck_count[seat.index()] =
                                    deck_count[seat.index()].max(*pos + *len);
                            }
                            None => deck_count[seat.index()] += len,
                        },
                    }
                }
                _ => {}
            }
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone,
                    source,
                    cards,
                    len,
                    ..
                } => {
                    if let Reveal::Known(ids) = cards {
                        for &id in ids {
                            see(id);
                            defined.entry(id).or_insert(at);
                        }
                        if *seat == opp
                            && *zone == ReserveZone::Deck
                            && matches!(source, KnowledgeSource::Initial { .. })
                        {
                            pool.extend(ids.iter().copied());
                        }
                    } else if *seat == opp {
                        match source {
                            KnowledgeSource::Drawn { method } => {
                                slots.extend(core::iter::repeat_n((at, method.clone()), *len));
                            }
                            KnowledgeSource::Initial { .. } if *zone == ReserveZone::Hand => {
                                hidden_initial_hand += len;
                            }
                            KnowledgeSource::Initial { .. } => hidden_initial_deck += len,
                            _ => {}
                        }
                    }
                }
                KnowledgeEvent::Leave {
                    cards: Reveal::Known(ids),
                    ..
                } => ids.iter().for_each(|&id| see(id)),
                KnowledgeEvent::Rekey { to, .. } => see(*to),
                KnowledgeEvent::TransformKind {
                    ids: Reveal::Known(pairs),
                    ..
                } => {
                    for &(_, new) in pairs {
                        see(new);
                        defined.entry(new).or_insert(at);
                    }
                }
                _ => {}
            }
        }
        // マリガンで戻る位置に引く隠れた引きは、公開される個体を引けない（draw の protect と同じ条件）。
        let mut protected_draws: UnordSet<usize> = UnordSet::new();
        for (at, event) in events.iter().enumerate() {
            if let KnowledgeEvent::Enter {
                seat,
                at: Some(pos),
                source: KnowledgeSource::Drawn { .. },
                cards: Reveal::Hidden,
                len,
                ..
            } = event
                && *seat == opp
                && at < mulligan_end[seat.index()]
                && (0..*len).any(|i| {
                    returned_positions.contains(&(*seat, *pos + i))
                        && *pos + i >= hand_before[at][seat.index()]
                })
            {
                protected_draws.insert(at);
            }
        }
        for p in &knowledge.board().players {
            p.board.iter().for_each(|u| see(u.id));
            p.leader_area.crests.iter().for_each(|c| see(c.id));
        }
        if let Some(pending) = &knowledge.board().pending
            && let cardsim_core::Activation::Play { card, .. } = &pending.activation
        {
            see(card.id);
        }
        for c in knowledge
            .own()
            .hand
            .iter()
            .chain(knowledge.own().deck.iter())
        {
            see(c.id);
        }
        let mut next_synth = max_id;
        let next_hidden = max_hidden;
        // 相手の初期デッキの個体には候補内で使う仮のIDを振る。
        // 後で見える個体を初期デッキに割り当てたら、空き枠の仮のIDを置き換える。
        for _ in 0..hidden_initial_deck {
            let id = InstanceId(next_synth);
            next_synth += 1;
            pool.push(id);
        }
        let mut named: UnordSet<InstanceId> = UnordSet::new();
        for event in events {
            if !matches!(
                event,
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::Initial { .. },
                    ..
                }
            ) {
                named_ids(event, &mut named);
            }
        }
        let first_names = first_named(events);
        let last_names = last_named(events);
        let is_observer = |id: InstanceId| {
            let own = knowledge.own();
            own.hand.iter().chain(own.deck.iter()).any(|c| c.id == id)
                || knowledge.board().players[observer.index()]
                    .board
                    .iter()
                    .any(|u| u.id == id)
        };
        // 公開された種類を集める。
        let mut leave_kinds: UnordMap<InstanceId, CardId> = UnordMap::new();
        let mut leave_at: UnordMap<InstanceId, usize> = UnordMap::new();
        let mut pinned_base: BTreeMap<InstanceId, CardId> = BTreeMap::new();
        let mut needed_pool_base: Vec<(usize, InstanceId)> = Vec::new();
        let mut keep_in_deck_base: Vec<(usize, InstanceId)> = Vec::new();
        let mut origin_entries: Vec<OriginEntry> = Vec::new();
        let mut needed_other_info: UnordMap<InstanceId, (usize, usize, ReserveZone)> =
            UnordMap::new();
        let mut leave_actions: Vec<LeaveAction> = Vec::new();
        let mut has_virtual_leaves = false;
        let mut hand_leaves: UnordMap<InstanceId, (usize, usize)> = UnordMap::new();
        for (at, event) in events.iter().enumerate() {
            let KnowledgeEvent::Leave {
                seat,
                from,
                cards,
                kinds: Reveal::Known(kinds),
                played,
                ..
            } = event
            else {
                continue;
            };
            match cards {
                Reveal::Known(ids) => {
                    for (&id, &kind) in ids.iter().zip(kinds) {
                        leave_kinds.insert(id, kind);
                        leave_at.insert(id, at);
                        if *seat == opp {
                            let deadline =
                                discount_deadline(db, knowledge, opp, at, kind, played.as_ref());
                            if *from == ReserveZone::Hand {
                                hand_leaves.entry(id).or_insert((deadline, at));
                            }
                            let in_pool = pool.contains(&id);
                            if in_pool && *from == ReserveZone::Deck {
                                // デッキから出る個体は、その時点までデッキにある。
                                pinned_base.insert(id, kind);
                                keep_in_deck_base.push((at, id));
                                leave_actions.push(LeaveAction::Pin {
                                    id,
                                    kind,
                                    keep: Some(at),
                                    needed: None,
                                });
                            } else if in_pool {
                                pinned_base.insert(id, kind);
                                needed_pool_base.push((deadline, id));
                                leave_actions.push(LeaveAction::Pin {
                                    id,
                                    kind,
                                    keep: None,
                                    needed: Some(deadline),
                                });
                            } else if defined.get(&id).is_none_or(|&d| d > at) && !is_observer(id) {
                                pinned_base.insert(id, kind);
                                origin_entries.push(OriginEntry {
                                    id,
                                    first: first_names.get(&id).copied().unwrap_or(at),
                                    kind: Some(kind),
                                    left: at,
                                });
                                needed_other_info.entry(id).or_insert((at, deadline, *from));
                                leave_actions.push(LeaveAction::Pin {
                                    id,
                                    kind,
                                    keep: None,
                                    needed: None,
                                });
                            }
                        }
                    }
                }
                Reveal::Hidden => {
                    // 場に出たカードの種類だけが見える場合は、相手の個体を推測する。
                    if *seat == opp {
                        leave_actions.push(LeaveAction::Virtual {
                            at,
                            kinds: kinds.clone(),
                        });
                        has_virtual_leaves = true;
                    }
                }
            }
        }
        // 公開された個体の領域の手がかり：選んだ個体として名指しされた相手の個体は、その時点で手札にあった。
        let mut picked_pool_ids: Vec<(usize, InstanceId)> = Vec::new();
        for (at, event) in events.iter().enumerate() {
            let KnowledgeEvent::Pick {
                picked: Reveal::Known(picked),
                ..
            } = event
            else {
                continue;
            };
            for &id in picked {
                if pool.contains(&id) {
                    picked_pool_ids.push((at, id));
                }
            }
        }
        origin_entries.sort_by_key(|entry| (entry.first, entry.id));
        origin_entries.dedup_by_key(|entry| entry.id);
        let pick_avoids_pinned = pick_avoidance(events);
        let mut id_kinds: UnordMap<InstanceId, CardId> = UnordMap::new();
        for card in knowledge
            .own()
            .hand
            .iter()
            .chain(knowledge.own().deck.iter())
        {
            id_kinds.insert(card.id, card.card());
        }
        for event in events {
            match event {
                KnowledgeEvent::Leave {
                    cards: Reveal::Known(ids),
                    kinds: Reveal::Known(kinds),
                    ..
                } => {
                    for (&id, &kind) in ids.iter().zip(kinds) {
                        id_kinds.insert(id, kind);
                    }
                }
                KnowledgeEvent::Enter {
                    source:
                        KnowledgeSource::Initial {
                            card: Reveal::Known(kind),
                        }
                        | KnowledgeSource::Generated {
                            card: Reveal::Known(kind),
                        },
                    cards: Reveal::Known(ids),
                    ..
                }
                | KnowledgeEvent::Enter {
                    source: KnowledgeSource::Returned { card: kind },
                    cards: Reveal::Known(ids),
                    ..
                } => {
                    for &id in ids {
                        id_kinds.insert(id, *kind);
                    }
                }
                KnowledgeEvent::TransformKind {
                    from,
                    into,
                    ids: Reveal::Known(pairs),
                    ..
                } => {
                    for &(old, new) in pairs {
                        id_kinds.insert(old, *from);
                        id_kinds.insert(new, *into);
                    }
                }
                KnowledgeEvent::Transform {
                    into: Reveal::Known(kind),
                    ids: Reveal::Known(ids),
                    ..
                } => {
                    for &id in ids {
                        id_kinds.insert(id, *kind);
                    }
                }
                KnowledgeEvent::HandGroupQueued {
                    snapshot: Reveal::Known(list),
                    ..
                } => {
                    for &(id, kind) in list {
                        id_kinds.insert(id, kind);
                    }
                }
                _ => {}
            }
        }
        let mut observer_kinds: BTreeSet<CardId> =
            knowledge.own_deck_list().iter().copied().collect();
        for card in knowledge
            .own()
            .hand
            .iter()
            .chain(knowledge.own().deck.iter())
        {
            observer_kinds.insert(card.card());
        }
        let observer_board = &knowledge.board().players[observer.index()];
        for unit in &observer_board.board {
            observer_kinds.insert(unit.card);
        }
        for crest in &observer_board.leader_area.crests {
            observer_kinds.insert(crest.card);
        }
        for event in events {
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    source,
                    cards,
                    ..
                } if *seat == observer => {
                    if let Reveal::Known(ids) = cards {
                        for id in ids {
                            if let Some(&kind) = id_kinds.get(id) {
                                observer_kinds.insert(kind);
                            }
                        }
                    }
                    match source {
                        KnowledgeSource::Initial {
                            card: Reveal::Known(kind),
                        }
                        | KnowledgeSource::Generated {
                            card: Reveal::Known(kind),
                        }
                        | KnowledgeSource::Returned { card: kind } => {
                            observer_kinds.insert(*kind);
                        }
                        _ => {}
                    }
                }
                KnowledgeEvent::Leave {
                    seat,
                    cards: Reveal::Known(ids),
                    kinds: Reveal::Known(kinds),
                    ..
                } if *seat == observer => {
                    observer_kinds.extend(kinds.iter().copied());
                    for id in ids {
                        if let Some(&kind) = id_kinds.get(id) {
                            observer_kinds.insert(kind);
                        }
                    }
                }
                KnowledgeEvent::TransformKind {
                    seat, from, into, ..
                } if *seat == observer => {
                    observer_kinds.insert(*from);
                    observer_kinds.insert(*into);
                }
                KnowledgeEvent::HandGroupQueued {
                    controller,
                    snapshot: Reveal::Known(list),
                    ..
                } if *controller == observer => {
                    observer_kinds.extend(list.iter().map(|&(_, kind)| kind));
                }
                _ => {}
            }
        }
        let mut origin_slots: Vec<OriginSlot> = Vec::new();
        let mut copy_enter_kinds: UnordMap<usize, Option<BTreeSet<CardId>>> = UnordMap::new();
        let mut group_caps: UnordMap<cardsim_core::GroupRef, usize> = UnordMap::new();
        for (at, event) in events.iter().enumerate() {
            match event {
                KnowledgeEvent::Enter { group, len, .. } => {
                    *group_caps.entry(*group).or_default() += *len;
                }
                KnowledgeEvent::Pick {
                    from,
                    by,
                    out,
                    picked,
                    count,
                    ..
                } => {
                    let n = match picked {
                        Reveal::Known(ids) => ids.len(),
                        Reveal::Hidden => match count {
                            Reveal::Known(n) => *n,
                            Reveal::Hidden => match from {
                                Selector::FuseTarget { .. } => 1,
                                _ => match by {
                                    Picker::Effect(_) => sizes_before[at],
                                    Picker::Player(_) | Picker::Random(_) => 1,
                                },
                            },
                        },
                    };
                    *group_caps.entry(*out).or_default() += n;
                }
                KnowledgeEvent::Gathered { group, cards } => {
                    let n = match cards {
                        Reveal::Known(ids) => ids.len(),
                        Reveal::Hidden => sizes_before[at],
                    };
                    group_caps
                        .entry(*group)
                        .and_modify(|cap| *cap = (*cap).max(n))
                        .or_insert(n);
                }
                KnowledgeEvent::Transform { out, ids, .. } => {
                    let n = match ids {
                        Reveal::Known(ids) => ids.len(),
                        Reveal::Hidden => sizes_before[at],
                    };
                    group_caps
                        .entry(*out)
                        .and_modify(|cap| *cap = (*cap).max(n))
                        .or_insert(n);
                }
                _ => {}
            }
        }
        for (at, event) in events.iter().enumerate() {
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    source,
                    cards: Reveal::Hidden,
                    len,
                    ..
                } if *seat == opp => match source {
                    KnowledgeSource::Generated { card } => {
                        if *len > 0 {
                            let allowed = match card {
                                Reveal::Known(kind) => Some(BTreeSet::from([*kind])),
                                Reveal::Hidden => None,
                            };
                            origin_slots.push(OriginSlot {
                                event: at,
                                allowed,
                                capacity: *len,
                                hand_group: false,
                                source_kind: None,
                            });
                        }
                    }
                    KnowledgeSource::CopyOf { from, of } => {
                        if *len > 0 {
                            let allowed = match of {
                                Reveal::Known(ids) => {
                                    let kinds: Option<BTreeSet<CardId>> =
                                        ids.iter().map(|id| id_kinds.get(id).copied()).collect();
                                    kinds.filter(|kinds| !kinds.is_empty())
                                }
                                Reveal::Hidden => selector_zone(from)
                                    .filter(|&(seat, _)| seat == observer)
                                    .and_then(|_| {
                                        (!observer_kinds.is_empty()).then(|| observer_kinds.clone())
                                    }),
                            };
                            copy_enter_kinds.insert(at, allowed.clone());
                            origin_slots.push(OriginSlot {
                                event: at,
                                allowed,
                                capacity: *len,
                                hand_group: false,
                                source_kind: None,
                            });
                        }
                    }
                    _ => {}
                },
                KnowledgeEvent::TransformKind {
                    seat,
                    from,
                    into,
                    ids: Reveal::Hidden,
                    ..
                } if *seat == opp => {
                    let capacity = sizes_before[at];
                    if capacity > 0 {
                        origin_slots.push(OriginSlot {
                            event: at,
                            allowed: Some(BTreeSet::from([*into])),
                            capacity,
                            hand_group: false,
                            source_kind: Some(*from),
                        });
                    }
                }
                KnowledgeEvent::Transform {
                    at: selector,
                    from,
                    into,
                    ids: Reveal::Hidden,
                    ..
                } => {
                    let capacity = match from {
                        Reveal::Known(ids) => ids.len(),
                        Reveal::Hidden => selector_capacity(
                            selector,
                            at,
                            &group_caps,
                            &hand_before,
                            &deck_before,
                            &sizes_before,
                        ),
                    };
                    if capacity > 0 {
                        let allowed = match into {
                            Reveal::Known(kind) => Some(BTreeSet::from([*kind])),
                            Reveal::Hidden => None,
                        };
                        origin_slots.push(OriginSlot {
                            event: at,
                            allowed,
                            capacity,
                            hand_group: false,
                            source_kind: None,
                        });
                    }
                }
                _ => {}
            }
        }
        // 個体の初出より前の公開された変身先にその種類がなければ、手札での変身元を調べる。
        let needs_hand_transforms = origin_entries.iter().any(|entry| {
            let Some(kind) = entry.kind else {
                return false;
            };
            !events[..entry.first].iter().any(|event| {
                matches!(
                    event,
                    KnowledgeEvent::Transform {
                        into: Reveal::Known(into),
                        ..
                    } if *into == kind
                )
            })
        });
        let self_transforms = if needs_hand_transforms {
            self_transforms(db)
        } else {
            Vec::new()
        };
        Self {
            observer,
            pool,
            hidden_initial_hand,
            next_synth,
            next_hidden,
            origin_entries,
            needed_other_info,
            hand_leaves,
            copy_enter_kinds,
            named,
            last_named: last_names,
            protected_draws,
            returned_positions,
            mulligan_end,
            slots,
            burns,
            own_burns,
            leave_kinds,
            leave_at,
            pick_avoids_pinned,
            leave_actions,
            has_virtual_leaves,
            picked_pool_ids,
            pinned_base,
            needed_pool_base,
            keep_in_deck_base,
            origin_slots,
            self_transforms,
        }
    }
}

/// 相手が印刷されたコストより少ないPPでプレイした個体を引く期限。
/// コストの差を埋めるまで手札の能力の起点を新しい順にたどる。
fn discount_deadline(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    opp: Seat,
    at: usize,
    kind: CardId,
    played: Option<&cardsim_core::PublicPlay>,
) -> usize {
    let Some(played) = played else {
        return at;
    };
    if played.played_as.is_some() || played.enhance > 0 {
        return at;
    }
    let def = db.get(kind);
    let mut missing = i32::from(def.cost) - i32::from(played.paid);
    if missing <= 0 {
        return at;
    }
    let events = &knowledge.events()[..at];
    let mut deadline = at;
    for (i, event) in events.iter().enumerate().rev() {
        let KnowledgeEvent::HandGroupQueued {
            controller,
            origin,
            subject,
            ..
        } = event
        else {
            continue;
        };
        if *controller != opp {
            continue;
        }
        let actor = hand_origin_actor(origin, *subject, events, i, *controller);
        let discount = def
            .card_abilities()
            .filter(|(_, ability)| {
                origin.fires(
                    db,
                    InstanceId::NONE,
                    opp,
                    actor,
                    Zone::HAND,
                    ability.trigger,
                )
            })
            .find_map(|(_, ability)| self_discount(&ability.effect));
        if let Some(n) = discount {
            deadline = i;
            missing += n;
            if missing <= 0 {
                break;
            }
        }
    }
    deadline
}

impl<'a> Gen<'a> {
    fn new(
        db: &'a CardDb,
        knowledge: &'a PlayerKnowledge,
        prep: &'a Prepared,
        shared: &'a Shared,
        mixed: u64,
        seed: u64,
        prefer_grant_targets: bool,
    ) -> Self {
        let observer = prep.observer;
        Self {
            db,
            knowledge,
            shared,
            prep,
            observer,
            opp: observer.other(),
            rng: Rng::new(mixed ^ 0xA5A5_5A5A_1234_8765),
            seed,
            prefer_grant_targets,
            mismatches: 0,
            replay: Replay::new(db, &[]),
            completed: Vec::new(),
            approx: Vec::new(),
            pool: Vec::new(),
            initial_deck_cursor: 0,
            origin_slots: Vec::new(),
            origins: BTreeMap::new(),
            pinned: BTreeMap::new(),
            kind_of: BTreeMap::new(),
            needed_pool: Vec::new(),
            hand_pins: Vec::new(),
            soft_pins: Vec::new(),
            soft_present: BTreeMap::new(),
            copy_kinds: UnordMap::new(),
            last_copy: None,
            keep_in_deck: Vec::new(),
            virtual_leaves: BTreeMap::new(),
            last_pick: None,
            transform_only: BTreeSet::new(),
            required_hand: Vec::new(),
            next_private_group: [0; 2],
            slot_cursor: 0,
            deck_kinds: Vec::new(),
            next_synth: prep.next_synth,
            hand_initial_kinds: Vec::new(),
            played: UnordMap::new(),
            played_cost_changed: UnordMap::new(),
            filled_origins: UnordMap::new(),
            unit_private: Vec::new(),
            last_hand_banished: Vec::new(),
            banished: Vec::new(),
            gathered: UnordMap::new(),
        }
    }

    /// 試行を実行する。合わない値の数が `limit` に達したら、最良を入れ替えられないので止めて `None` を返す。
    fn run(
        mut self,
        prior: &dyn DeckPrior,
        limit: usize,
    ) -> Result<Option<(usize, Candidate)>, GenerateError> {
        self.analyze_attempt();
        let deck = self.choose_origins(prior)?;
        let total = self.pool.len() + self.prep.hidden_initial_hand;
        if deck.len() != total {
            return Err(GenerateError::Invariant(
                "the sampled deck does not match the number of initial individuals",
            ));
        }
        self.assign(&deck);
        self.deck_kinds = deck.clone();
        self.plan_transform_only();
        self.plan_required_hand();
        self.plan_initial_hands();
        let events = self.knowledge.events();
        {
            for (at, known) in events.iter().enumerate() {
                let event = self.complete(at, known);
                if self.replay.apply(&event).is_err() {
                    self.mismatches += 1;
                    self.approx.push(Approximation {
                        kind: ApproxKind::ReplayFailed,
                        at,
                    });
                }
                let fires = match &event {
                    Event::HandGroupResolved {
                        group,
                        controller,
                        public,
                        ..
                    } if *controller == self.opp => Some((*group, *public)),
                    _ => None,
                };
                let hidden = match &event {
                    Event::HiddenOptions {
                        owner,
                        group,
                        n,
                        options,
                        active,
                    } => Some((*owner, *group, *n, options.clone(), *active)),
                    _ => None,
                };
                self.completed.push(event);
                if let Some((group, public)) = fires {
                    self.fire_hand_group(at, group, public);
                }
                if let Some((owner, group, n, options, active)) = hidden {
                    self.fire_hidden_options(at, owner, group, n, &options, active);
                }
                if self.mismatches >= limit {
                    return Ok(None);
                }
            }
        }
        let mismatches = self.mismatches;
        Ok(Some((mismatches, self.finish(deck)?)))
    }

    // ----- 試行ごとの準備 -------------------------------------------------

    /// 共通の準備に試行ごとの個体の割り当てを加える。
    fn analyze_attempt(&mut self) {
        let prep = self.prep;
        self.pool = prep.pool.clone();
        if prep.has_virtual_leaves {
            for action in &prep.leave_actions {
                match action {
                    LeaveAction::Pin {
                        id,
                        kind,
                        keep,
                        needed,
                    } => {
                        self.pinned.insert(*id, *kind);
                        if let Some(keep) = keep {
                            self.keep_in_deck.push((*keep, *id));
                        }
                        if let Some(needed) = needed {
                            self.needed_pool.push((*needed, *id));
                        }
                    }
                    LeaveAction::Virtual { at, kinds } => self.virtual_pending(*at, kinds),
                }
            }
        } else {
            self.pinned = prep.pinned_base.clone();
            self.needed_pool = prep.needed_pool_base.clone();
            self.keep_in_deck = prep.keep_in_deck_base.clone();
        }
        for &(at, id) in &prep.picked_pool_ids {
            if !self.needed_pool.iter().any(|&(_, n)| n == id) {
                self.needed_pool.push((at, id));
            }
        }
        let planned_hand_sources = self.plan_hand_transform_sources();
        self.plan_public_kinds();
        self.origin_slots = prep.origin_slots.clone();
        let opp = self.opp;
        let events = self.knowledge.events();
        let mut hand_group_slots: BTreeMap<(usize, CardId), usize> = BTreeMap::new();
        for (_source_id, into, deadline) in planned_hand_sources {
            let Some(KnowledgeEvent::HandGroupQueued {
                group, controller, ..
            }) = events.get(deadline)
            else {
                continue;
            };
            if *controller != opp {
                continue;
            }
            let Some(resolved) =
                events
                    .iter()
                    .enumerate()
                    .skip(deadline)
                    .find_map(|(index, event)| match event {
                        KnowledgeEvent::HandGroupResolved {
                            group: resolved_group,
                            controller,
                            ..
                        } if resolved_group == group && *controller == opp => Some(index),
                        _ => None,
                    })
            else {
                continue;
            };
            *hand_group_slots.entry((resolved, into)).or_default() += 1;
        }
        for ((event, kind), capacity) in hand_group_slots {
            self.origin_slots.push(OriginSlot {
                event,
                allowed: Some(BTreeSet::from([kind])),
                capacity,
                hand_group: true,
                source_kind: None,
            });
        }
        self.needed_pool.sort();
    }

    /// 出来事の枠に入らない個体と、推測で種類を割り当てた初期個体について、事前分布に要求する枚数を種類ごとに数える。
    fn forced_initial_counts(
        &self,
        soft: SoftMode,
        left_soft: &UnordSet<InstanceId>,
    ) -> CardCounts {
        let mut seen = CardCounts::new();
        for entry in &self.prep.origin_entries {
            let has_slot = self.origin_slots.iter().any(|slot| {
                slot.capacity > 0 && slot.event < entry.first && slot.accepts(entry.kind)
            });
            if !has_slot && let Some(kind) = entry.kind {
                *seen.entry(kind).or_default() += 1;
            }
        }
        if soft != SoftMode::Off {
            let mut pinned = CardCounts::new();
            let mut left = CardCounts::new();
            for id in &self.pool {
                if let Some(&kind) = self.pinned.get(id) {
                    let counts = if left_soft.contains(id) {
                        &mut left
                    } else {
                        &mut pinned
                    };
                    *counts.entry(kind).or_default() += 1;
                }
            }
            // 先に領域を離れた個体は後で名前が付く個体と統合できないので、枚数を足す。
            for (kind, count) in left {
                *seen.entry(kind).or_default() += count;
            }
            for (kind, count) in pinned {
                let required = seen.entry(kind).or_default();
                *required = match soft {
                    SoftMode::Merged => (*required).max(count),
                    SoftMode::Separate | SoftMode::Off => *required + count,
                };
            }
        }
        seen
    }

    /// 観測者に個体が見えない `Leave` に推測で割り当てた初期個体。
    fn soft_left_ids(&self) -> UnordSet<InstanceId> {
        self.virtual_leaves
            .values()
            .flat_map(|ids| ids.iter().copied())
            .collect()
    }

    /// 候補のデッキに合わせて `TransformKind` の枠の容量を更新する。
    fn slots_for_deck(&self, deck: &[CardId]) -> Vec<OriginSlot> {
        self.origin_slots
            .iter()
            .map(|slot| {
                let mut slot = slot.clone();
                if let Some(from) = slot.source_kind {
                    slot.capacity = self.transform_kind_capacity(slot.event, from, deck);
                }
                slot
            })
            .collect()
    }

    /// 出来事 `at` の直前に相手の手札とデッキにある変身元 `from` の枚数を、候補の初期デッキと知識から見積もる。
    fn transform_kind_capacity(&self, at: usize, from: CardId, deck: &[CardId]) -> usize {
        let mut counts = count_cards(deck.iter().copied());
        let events = self.knowledge.events();
        for (index, event) in events[..at.min(events.len())].iter().enumerate() {
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone,
                    source,
                    len,
                    ..
                } if *seat == self.opp && matches!(zone, ReserveZone::Hand | ReserveZone::Deck) => {
                    match source {
                        KnowledgeSource::Initial { .. }
                        | KnowledgeSource::Drawn { .. }
                        | KnowledgeSource::Moved { .. }
                        | KnowledgeSource::Generated {
                            card: Reveal::Hidden,
                        } => {}
                        KnowledgeSource::CopyOf { .. } => {
                            let possible =
                                self.prep
                                    .copy_enter_kinds
                                    .get(&index)
                                    .is_none_or(|allowed| {
                                        allowed.as_ref().is_none_or(|kinds| kinds.contains(&from))
                                    });
                            if possible {
                                *counts.entry(from).or_default() += *len;
                            }
                        }
                        KnowledgeSource::Generated {
                            card: Reveal::Known(kind),
                        } => {
                            *counts.entry(*kind).or_default() += *len;
                        }
                        KnowledgeSource::Returned { card } => {
                            *counts.entry(*card).or_default() += *len;
                        }
                    }
                }
                KnowledgeEvent::Leave {
                    seat,
                    from: zone,
                    kinds,
                    len,
                    ..
                } if *seat == self.opp && matches!(zone, ReserveZone::Hand | ReserveZone::Deck) => {
                    if let Reveal::Known(kinds) = kinds {
                        for &kind in kinds.iter().take(*len) {
                            if let Some(n) = counts.get_mut(&kind) {
                                *n = n.saturating_sub(1);
                            }
                        }
                    }
                }
                KnowledgeEvent::Burned {
                    seat,
                    kind: Reveal::Known(kind),
                    ..
                } if *seat == self.opp => {
                    if let Some(n) = counts.get_mut(kind) {
                        *n = n.saturating_sub(1);
                    }
                }
                KnowledgeEvent::TransformKind {
                    seat,
                    from: source,
                    into,
                    ..
                } if *seat == self.opp => {
                    let n = counts.remove(source).unwrap_or(0);
                    if n > 0 {
                        *counts.entry(*into).or_default() += n;
                    }
                }
                _ => {}
            }
        }
        counts.get(&from).copied().unwrap_or(0)
    }

    /// デッキを引き、個体を初期デッキと出来事の枠に割り当てる。
    fn choose_origins(&mut self, prior: &dyn DeckPrior) -> Result<Vec<CardId>, GenerateError> {
        let base_pool = self.pool.clone();
        let base_pinned = self.pinned.clone();
        let base_needed_pool = self.needed_pool.clone();
        let base_keep_in_deck = self.keep_in_deck.clone();
        let soft_ids = self.soft_pins.clone();
        let left_soft = self.soft_left_ids();
        // 統合した割り当ては期限や領域で成り立たないこともあるので、扱いを替えながら試す。
        let mut mode = SoftMode::Merged;
        let mut draws_in_mode = 0;
        let mut last_deck: Option<Vec<CardId>> = None;
        for _ in 0..ORIGIN_DRAWS {
            if draws_in_mode == SOFT_MODE_DRAWS {
                mode = mode.next();
                draws_in_mode = 0;
            }
            draws_in_mode += 1;
            self.pool = base_pool.clone();
            self.pinned = base_pinned.clone();
            self.needed_pool = base_needed_pool.clone();
            self.keep_in_deck = base_keep_in_deck.clone();
            self.hand_pins.clear();
            if mode == SoftMode::Off {
                for id in &soft_ids {
                    self.pinned.remove(id);
                    self.needed_pool.retain(|&(_, n)| n != *id);
                    self.keep_in_deck.retain(|&(_, n)| n != *id);
                }
            }
            let seen = self.forced_initial_counts(mode, &left_soft);
            let sampled = prior.sample(&seen, &mut self.rng);
            let Some(deck) = sampled else {
                mode = mode.next();
                draws_in_mode = 0;
                continue;
            };
            last_deck = Some(deck.clone());
            let mut counts = count_cards(deck.iter().copied());
            let mut soft_units: Vec<SoftUnit> = Vec::new();
            let mut feasible = true;
            if mode != SoftMode::Off {
                for id in &self.pool {
                    if let Some(&kind) = self.pinned.get(id) {
                        match counts.get_mut(&kind) {
                            Some(count) if *count > 0 => *count -= 1,
                            _ => {
                                feasible = false;
                                break;
                            }
                        }
                        if mode == SoftMode::Merged
                            && soft_ids.contains(id)
                            && !left_soft.contains(id)
                        {
                            soft_units.push(self.soft_unit(*id, kind));
                        }
                    }
                }
            }
            if !feasible {
                continue;
            }
            let mut deck_units: Vec<CardId> = Vec::new();
            for (&kind, &count) in &counts {
                deck_units.extend(core::iter::repeat_n(kind, count));
            }
            let slots = self.slots_for_deck(&deck);
            let Some(matched) = match_origins(
                &self.prep.origin_entries,
                &slots,
                &deck_units,
                &soft_units,
                &mut self.rng,
                false,
                false,
            ) else {
                continue;
            };
            let split = split_matches(&self.prep.origin_entries, &slots, matched);
            if !self.origins_have_uniform_kinds(&split.origins) {
                continue;
            }
            if !self.place_initial_entries(&split.initial, &split.merged) {
                continue;
            }
            self.origins = split.origins;
            return Ok(deck);
        }
        let Some(deck) = last_deck else {
            return Err(GenerateError::PriorExhausted);
        };
        self.pool = base_pool.clone();
        self.pinned = base_pinned;
        self.needed_pool = base_needed_pool;
        self.keep_in_deck = base_keep_in_deck;
        self.hand_pins.clear();
        if mode == SoftMode::Off {
            for id in &soft_ids {
                self.pinned.remove(id);
                self.needed_pool.retain(|&(_, n)| n != *id);
                self.keep_in_deck.retain(|&(_, n)| n != *id);
            }
        }
        let mut counts = count_cards(deck.iter().copied());
        let mut soft_units: Vec<SoftUnit> = Vec::new();
        if mode != SoftMode::Off {
            for id in &self.pool {
                if let Some(&kind) = self.pinned.get(id) {
                    if let Some(count) = counts.get_mut(&kind) {
                        *count = count.saturating_sub(1);
                    }
                    if mode == SoftMode::Merged && soft_ids.contains(id) && !left_soft.contains(id)
                    {
                        soft_units.push(self.soft_unit(*id, kind));
                    }
                }
            }
        }
        let mut deck_units: Vec<CardId> = Vec::new();
        for (&kind, &count) in &counts {
            deck_units.extend(core::iter::repeat_n(kind, count));
        }
        let slots = self.slots_for_deck(&deck);
        let matched = match_origins(
            &self.prep.origin_entries,
            &slots,
            &deck_units,
            &soft_units,
            &mut self.rng,
            true,
            false,
        );
        if let Some(matched) = matched {
            let split = split_matches(&self.prep.origin_entries, &slots, matched);
            if self.place_initial_entries(&split.initial, &split.merged) {
                self.note_origin_approximations(&split.origins);
                self.origins = split.origins;
                return Ok(deck);
            }
        }
        Err(GenerateError::PriorExhausted)
    }

    /// 種類を推測した個体 `id` の統合に必要な情報をまとめる。
    fn soft_unit(&self, id: InstanceId, kind: CardId) -> SoftUnit {
        SoftUnit {
            id,
            kind,
            present: self.soft_present.get(&id).copied().unwrap_or(0),
        }
    }

    /// 割り当てた個体の種類が枠の制約に適合しなければ、出来事に応じた近似を記録する。
    fn note_origin_approximations(&mut self, origins: &BTreeMap<usize, Vec<InstanceId>>) {
        let events = self.knowledge.events();
        for (&at, ids) in origins {
            let accepted = ids.iter().all(|id| {
                self.pinned.get(id).is_none_or(|kind| {
                    self.origin_slots.iter().any(|slot| {
                        slot.event == at
                            && slot.event < self.entry_first(*id)
                            && slot.accepts(Some(*kind))
                    })
                })
            });
            if accepted {
                continue;
            }
            let kind = match &events[at] {
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::Generated { .. } | KnowledgeSource::CopyOf { .. },
                    ..
                } => ApproxKind::GeneratedKind,
                _ => ApproxKind::Transform,
            };
            self.note(kind, at);
        }
    }

    fn entry_first(&self, id: InstanceId) -> usize {
        self.prep
            .origin_entries
            .iter()
            .find(|entry| entry.id == id)
            .map_or(usize::MAX, |entry| entry.first)
    }

    /// 同じ `Transform`・`Generated` の出来事に入れた個体の種類が揃っているか。
    fn origins_have_uniform_kinds(&self, origins: &BTreeMap<usize, Vec<InstanceId>>) -> bool {
        let events = self.knowledge.events();
        for (&at, ids) in origins {
            if ids.len() < 2 {
                continue;
            }
            let single_kind = matches!(
                &events[at],
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::Generated { .. },
                    ..
                } | KnowledgeEvent::Transform { .. }
            );
            if !single_kind {
                continue;
            }
            let mut kinds = ids.iter().filter_map(|id| self.pinned.get(id).copied());
            if let Some(first) = kinds.next()
                && kinds.any(|kind| kind != first)
            {
                return false;
            }
        }
        true
    }

    /// 初期デッキに割り当てた個体を初期手札と `pool` に置く。期限までに引く手順がなければ失敗する。
    /// `merged` の組は名前を後で公開される個体に揃え、両方の制約を引き継ぐ。
    fn place_initial_entries(
        &mut self,
        initial: &[OriginEntry],
        merged: &[(InstanceId, OriginEntry)],
    ) -> bool {
        let events = self.knowledge.events();
        let mut drawn: Vec<(usize, bool)> = Vec::new();
        let mut hidden_deck_leave = false;
        for (at, event) in events.iter().enumerate() {
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    source: KnowledgeSource::Drawn { method },
                    cards: Reveal::Hidden,
                    len,
                    ..
                } if *seat == self.opp => {
                    for _ in 0..*len {
                        drawn.push((at, *method == DrawMethod::Any));
                    }
                }
                KnowledgeEvent::Leave {
                    seat,
                    from: ReserveZone::Deck,
                    cards: Reveal::Hidden,
                    ..
                }
                | KnowledgeEvent::Burned {
                    seat,
                    card: Reveal::Hidden,
                    ..
                } if *seat == self.opp => hidden_deck_leave = true,
                _ => {}
            }
        }
        let mut from_deck: Vec<OriginEntry> = Vec::new();
        let mut hand_candidates: Vec<OriginEntry> = Vec::new();
        for entry in initial {
            let from = self
                .prep
                .needed_other_info
                .get(&entry.id)
                .map(|&(_, _, from)| from)
                .unwrap_or(ReserveZone::Hand);
            if from == ReserveZone::Deck {
                from_deck.push(entry.clone());
            } else {
                hand_candidates.push(entry.clone());
            }
        }
        let info = self.prep.needed_other_info.clone();
        let deadline_of = |entry: &OriginEntry| {
            info.get(&entry.id)
                .map(|&(_, deadline, _)| deadline)
                .unwrap_or(entry.first)
        };
        hand_candidates.sort_by_key(|entry| (entry.first, entry.id));
        let hand_take = hand_candidates.len().min(self.prep.hidden_initial_hand);
        let mut hand_selected: Vec<InstanceId> = hand_candidates[..hand_take]
            .iter()
            .map(|entry| entry.id)
            .collect();
        let mut pool_entries = from_deck;
        pool_entries.extend(hand_candidates[hand_take..].iter().cloned());
        let soft_count = self
            .pool
            .iter()
            .filter(|id| self.pinned.contains_key(id))
            .count();
        let free_pool = self.pool.len().saturating_sub(soft_count);
        if pool_entries.len() > free_pool {
            return false;
        }
        // 同じ個体に統合する組ごとに、引く期限とデッキに残す期間をまとめる。
        let mut merged_plans: Vec<(InstanceId, OriginEntry, Option<usize>, Option<usize>)> =
            Vec::with_capacity(merged.len());
        for (old_id, entry) in merged {
            if !self.pool.contains(old_id) || !self.pinned.contains_key(old_id) {
                return false;
            }
            let soft_deadline = self
                .needed_pool
                .iter()
                .filter(|&&(_, id)| id == *old_id)
                .map(|&(deadline, _)| deadline)
                .min();
            let soft_keep = self
                .keep_in_deck
                .iter()
                .filter(|&&(_, id)| id == *old_id)
                .map(|&(at, _)| at)
                .max();
            let (entry_keep, entry_deadline) = match self.prep.needed_other_info.get(&entry.id) {
                Some(&(at, _, ReserveZone::Deck)) => (Some(at), None),
                Some(&(_, deadline, _)) => (None, Some(deadline)),
                None => (None, Some(entry.first)),
            };
            let deadline = match (soft_deadline, entry_deadline) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let keep = match (soft_keep, entry_keep) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            merged_plans.push((*old_id, entry.clone(), deadline, keep));
        }
        let schedule = |entries: &[OriginEntry]| -> bool {
            let mut requirements: Vec<(usize, usize)> = entries
                .iter()
                .filter(|entry| {
                    info.get(&entry.id)
                        .is_none_or(|&(_, _, from)| from != ReserveZone::Deck)
                })
                .map(|entry| (deadline_of(entry), 0))
                .collect();
            for &(_, _, deadline, keep) in &merged_plans {
                if let Some(deadline) = deadline {
                    requirements.push((deadline, keep.unwrap_or(0)));
                }
            }
            requirements.sort_unstable();
            let mut slots = drawn.clone();
            for (deadline, keep) in requirements {
                let Some(position) = slots
                    .iter()
                    .position(|&(at, _)| at >= keep && at < deadline)
                else {
                    return false;
                };
                slots.remove(position);
            }
            true
        };
        if !schedule(&pool_entries) {
            return false;
        }
        for &(old_id, ref entry, deadline, keep) in &merged_plans {
            let Some(slot) = self.pool.iter().position(|&id| id == old_id) else {
                return false;
            };
            let kind = self
                .pinned
                .remove(&old_id)
                .or_else(|| self.pinned.get(&entry.id).copied());
            if let Some(kind) = kind {
                self.pinned.insert(entry.id, kind);
            }
            self.pool[slot] = entry.id;
            self.needed_pool
                .retain(|&(_, id)| id != old_id && id != entry.id);
            if let Some(deadline) = deadline {
                self.needed_pool.push((deadline, entry.id));
            }
            self.keep_in_deck
                .retain(|&(_, id)| id != old_id && id != entry.id);
            if let Some(keep) = keep {
                self.keep_in_deck.push((keep, entry.id));
            }
            for id in &mut self.soft_pins {
                if *id == old_id {
                    *id = entry.id;
                }
            }
        }
        for entry in &pool_entries {
            self.move_to_pool(entry.first, entry.id);
        }
        // 非公開のデッキ消滅の後で引いて公開される候補も残す。
        // 初期手札に割り当てた個体のうち、期限までに引けるものを1枚だけデッキに移す。
        if hidden_deck_leave {
            let mut eligible: Vec<OriginEntry> = Vec::new();
            for entry in &hand_candidates[..hand_take] {
                let Some(&(_, deadline, from)) = info.get(&entry.id) else {
                    continue;
                };
                if from != ReserveZone::Hand {
                    continue;
                }
                if !drawn
                    .iter()
                    .any(|&(at, unfiltered)| unfiltered && at < deadline)
                {
                    continue;
                }
                if pool_entries.len() >= free_pool {
                    break;
                }
                let mut trial = pool_entries.clone();
                trial.push(entry.clone());
                if schedule(&trial) {
                    eligible.push(entry.clone());
                }
            }
            if !eligible.is_empty() {
                let chosen = eligible[self.rng.below(eligible.len())].clone();
                hand_selected.retain(|&id| id != chosen.id);
                pool_entries.push(chosen.clone());
                self.move_to_pool(chosen.first, chosen.id);
            }
        }
        self.hand_pins = hand_selected;
        true
    }

    /// 初期手札に入る個体の並びを決める。割り当てのない枠には新しいIDを振る。
    fn plan_initial_hands(&mut self) {
        let events: Vec<(usize, usize)> = self
            .knowledge
            .events()
            .iter()
            .enumerate()
            .filter_map(|(at, event)| match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    source: KnowledgeSource::Initial { .. },
                    cards: Reveal::Hidden,
                    len,
                    ..
                } if *seat == self.opp => Some((at, *len)),
                _ => None,
            })
            .collect();
        let mut next = 0usize;
        let pins = self.hand_pins.clone();
        for (at, len) in events {
            let mut ids = Vec::with_capacity(len);
            for _ in 0..len {
                if let Some(&id) = pins.get(next) {
                    next += 1;
                    ids.push(id);
                } else {
                    ids.push(self.fresh_id());
                }
            }
            self.origins.insert(at, ids);
        }
    }

    /// 観測者に後で見える相手の個体 `id` を、`pool` の空いた枠に置く。
    fn move_to_pool(&mut self, published: usize, id: InstanceId) {
        let Some(slot) = self
            .pool
            .iter()
            .position(|candidate| !self.pinned.contains_key(candidate))
        else {
            return;
        };
        self.pool[slot] = id;
        if let Some(&(at, deadline, from)) = self.prep.needed_other_info.get(&id) {
            if from == ReserveZone::Deck {
                self.keep_in_deck.push((at, id));
            } else {
                self.needed_pool.push((deadline, id));
            }
        } else {
            self.needed_pool.push((published, id));
        }
    }

    /// 宣言したデッキに無く、ほかの効果が作らず、変身でしか作れない種類を集める。
    /// 後で公開された個体の種類がこれなら、その個体は隠れた変身の結果でなければならない。
    fn plan_transform_only(&mut self) {
        // 後で公開される個体の種類のうち、この試行のデッキに無いものだけを調べる。無ければ、効果の走査をしない（たいていの試行はここで戻る）。
        let wanted: BTreeSet<CardId> = self
            .pinned
            .values()
            .copied()
            .filter(|kind| !self.deck_kinds.contains(kind))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (created, transformed) = self
            .shared
            .created_and_transformed
            .get_or_init(|| created_and_transformed(self.db));
        for kind in wanted {
            if transformed.contains(&kind) && !created.contains(&kind) {
                self.transform_only.insert(kind);
            }
        }
    }

    /// `at` より後、`deadline` より前に、知識の公開の出来事で手札から出る個体。
    fn leaving_between(&self, at: usize, deadline: usize) -> UnordSet<InstanceId> {
        let mut leaving = UnordSet::new();
        for event in &self.knowledge.events()[at..deadline] {
            match event {
                KnowledgeEvent::Leave {
                    cards: Reveal::Known(ids),
                    ..
                }
                | KnowledgeEvent::Transform {
                    from: Reveal::Known(ids),
                    ..
                } => leaving.extend(ids.iter().copied()),
                _ => {}
            }
        }
        leaving
    }

    /// 後で公開される個体が変身でしか作れず、変身の元が手札の隠れた選択（絞りつき）のとき、選択までに絞りに適合するカードを1枚手札に置く。
    /// 置けなければ、その変身は空になり試行が棄却される。
    fn plan_required_hand(&mut self) {
        let mut required = Vec::new();
        let events = self.knowledge.events();
        for (&at, ids) in &self.origins {
            if !matches!(
                events.get(at),
                Some(KnowledgeEvent::Transform {
                    into: Reveal::Known(_),
                    ..
                })
            ) {
                continue;
            }
            for &id in ids {
                let Some(&kind) = self.pinned.get(&id) else {
                    continue;
                };
                if let Some((_, pick, filter)) = self.required_source(self.entry_first(id), kind) {
                    required.push((pick, filter));
                }
            }
        }
        required.sort_by_key(|(pick, _)| *pick);
        required.dedup_by_key(|(pick, _)| *pick);
        self.required_hand = required;
    }

    /// 後で公開される個体が手札での変身で生まれたと推測し、変身元のカードを起点までに引くよう割り当てる。
    /// 割り当てた個体ID・変身先の種類・変身の起点の出来事番号の組を返す。
    fn plan_hand_transform_sources(&mut self) -> Vec<(InstanceId, CardId, usize)> {
        let events = self.knowledge.events();
        let prep = self.prep;
        let sources = &prep.self_transforms;
        if sources.is_empty() {
            return Vec::new();
        }
        let entries = prep.origin_entries.clone();
        let mut planned = Vec::new();
        for entry in entries {
            let Some(kind) = entry.kind else {
                continue;
            };
            if !sources.iter().any(|&(_, target)| target == kind) {
                continue;
            }
            let by_public = events[..entry.first].iter().any(|event| {
                matches!(
                    event,
                    KnowledgeEvent::Transform {
                        into: Reveal::Known(into),
                        ..
                    } if *into == kind
                )
            });
            if by_public {
                continue;
            }
            let able: Vec<CardId> = sources
                .iter()
                .filter(|&&(_, target)| target == kind)
                .map(|&(source, _)| source)
                .collect();
            if able.is_empty() {
                continue;
            }
            let source = able[self.rng.below(able.len())];
            let Some((start, fire)) = self.hand_transform_events(entry.first, source, kind) else {
                continue;
            };
            let free: Vec<InstanceId> = self
                .pool
                .iter()
                .copied()
                .filter(|id| !self.pinned.contains_key(id))
                .collect();
            if free.is_empty() {
                continue;
            }
            let id = free[self.rng.below(free.len())];
            self.pinned.insert(id, source);
            self.soft_pins.push(id);
            self.require_present(id, start);
            self.needed_pool.push((start, id));
            self.note(ApproxKind::Transform, entry.first);
            planned.push((id, kind, fire));
        }
        planned
    }

    /// 個体は隠れていて種類だけが見える出来事を、種類の決まった個体に結び付ける。
    /// 相手が融合したカードは融合の時点の手札に [rule:fusion.revealed]、観測者がコピーした相手のカードはコピーの時点の相手の手札かデッキにある。
    /// 文面が名指しして手札に加えた個体が手札にあれば、初期の個体を当てない。
    fn plan_public_kinds(&mut self) {
        let prep = self.prep;
        let leave_kinds = &prep.leave_kinds;
        let leave_at = &prep.leave_at;
        let events = self.knowledge.events();
        let mut left = leave_at.clone();
        for (&at, ids) in &self.virtual_leaves {
            for &id in ids {
                left.entry(id).or_insert(at);
            }
        }
        let mut named: Vec<(InstanceId, CardId)> = Vec::new();
        // 1枚への【融合】は1ターンに1回なので、同じターンの同じ種類は別の個体。
        let mut fused: UnordMap<(u32, CardId), Vec<InstanceId>> = UnordMap::new();
        // 同じ効果でコピーするカードは別の個体 [rule:copy.enemy-deck-random] [rule:copy.enemy-hand-random]。
        let mut copied: Vec<InstanceId> = Vec::new();
        let mut last_copy = None;
        for (at, event) in events.iter().enumerate() {
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    source:
                        KnowledgeSource::Generated {
                            card: Reveal::Known(card),
                        }
                        | KnowledgeSource::Returned { card },
                    cards: Reveal::Known(ids),
                    ..
                } if *seat == self.opp => named.extend(ids.iter().map(|&id| (id, *card))),
                KnowledgeEvent::Leave {
                    cards: Reveal::Known(ids),
                    ..
                } => named.retain(|(id, _)| !ids.contains(id)),
                // 手札から隠れて出た個体（融合の素材など）は分からないので、残りを当てにしない。
                KnowledgeEvent::Leave {
                    seat,
                    from: ReserveZone::Hand,
                    cards: Reveal::Hidden,
                    ..
                } if *seat == self.opp => named.clear(),
                KnowledgeEvent::Pick {
                    from: Selector::FuseTarget { seat, card, turn },
                    picked: Reveal::Hidden,
                    ..
                } if *seat == self.opp => {
                    let taken = fused.entry((*turn, *card)).or_default();
                    let held = named
                        .iter()
                        .find(|(id, kind)| kind == card && !taken.contains(id))
                        .map(|&(id, _)| id);
                    let id =
                        held.or_else(|| self.hold_kind(at, *card, ReserveZone::Hand, taken, &left));
                    taken.extend(id);
                }
                KnowledgeEvent::Enter {
                    seat,
                    source:
                        KnowledgeSource::CopyOf {
                            from:
                                Selector::Zone {
                                    seat: owner, zone, ..
                                },
                            of: Reveal::Hidden,
                        },
                    cards: Reveal::Known(copies),
                    ..
                } if *seat == self.observer && *owner == self.opp => {
                    if last_copy != at.checked_sub(1) {
                        copied.clear();
                    }
                    last_copy = Some(at);
                    let kinds = copies.iter().find_map(|copy| {
                        leave_kinds.get(copy).copied().or_else(|| {
                            let own = self.knowledge.own();
                            own.hand
                                .iter()
                                .chain(own.deck.iter())
                                .find(|c| c.id == *copy)
                                .map(ReserveCard::card)
                        })
                    });
                    let Some(kind) = kinds else { continue };
                    self.copy_kinds.insert(at, kind);
                    let held = (*zone == ReserveZone::Hand)
                        .then(|| {
                            named
                                .iter()
                                .find(|(id, k)| *k == kind && !copied.contains(id))
                                .map(|&(id, _)| id)
                        })
                        .flatten();
                    let id = held.or_else(|| self.hold_kind(at, kind, *zone, &copied, &left));
                    copied.extend(id);
                }
                _ => {}
            }
        }
    }

    /// 出来事 `at` の時点で `zone` にある `kind` の初期の個体を決める。そこに居られる同じ種類の個体のうち、最も早く公開されるものを使い回す。
    /// 無ければ空いた初期の個体に結び付ける。`taken` は使えない個体。
    fn hold_kind(
        &mut self,
        at: usize,
        kind: CardId,
        zone: ReserveZone,
        taken: &[InstanceId],
        left: &UnordMap<InstanceId, usize>,
    ) -> Option<InstanceId> {
        let can_be_there = |this: &Self, id: InstanceId| {
            this.pool.contains(&id)
                && !taken.contains(&id)
                && left.get(&id).is_none_or(|&gone| gone > at)
                && match zone {
                    ReserveZone::Hand => !this.keep_in_deck.iter().any(|&(d, n)| n == id && d > at),
                    ReserveZone::Deck => !this.needed_pool.iter().any(|&(d, n)| n == id && d <= at),
                }
        };
        let reused = self
            .pinned
            .iter()
            .filter(|&(&id, &k)| k == kind && can_be_there(self, id))
            .map(|(&id, _)| id)
            .min_by_key(|id| left.get(id).copied().unwrap_or(usize::MAX));
        let id = match reused {
            Some(id) => id,
            None => {
                let free: Vec<InstanceId> = self
                    .pool
                    .iter()
                    .copied()
                    .filter(|id| !self.pinned.contains_key(id))
                    .collect();
                if free.is_empty() {
                    return None;
                }
                let id = free[self.rng.below(free.len())];
                self.pinned.insert(id, kind);
                self.soft_pins.push(id);
                id
            }
        };
        if self.soft_pins.contains(&id) {
            self.require_present(id, at);
        }
        match zone {
            ReserveZone::Hand => match self.needed_pool.iter_mut().find(|(_, n)| *n == id) {
                Some((deadline, _)) => *deadline = (*deadline).min(at),
                None => self.needed_pool.push((at, id)),
            },
            ReserveZone::Deck => self.keep_in_deck.push((at, id)),
        }
        Some(id)
    }

    /// 個体 `id` が出来事 `at` まで手札かデッキに残る必要があることを記録する。
    fn require_present(&mut self, id: InstanceId, at: usize) {
        let present = self.soft_present.entry(id).or_default();
        *present = (*present).max(at);
    }

    /// 手札の `source` を `into` に変身させる能力について、最初に働く起点と変身する起点の番号を返す。
    /// 最初の起点までに変身元を引く必要がある。
    fn hand_transform_events(
        &self,
        at: usize,
        source: CardId,
        into: CardId,
    ) -> Option<(usize, usize)> {
        let def = self.db.get(source);
        let (_, ability) = def
            .card_abilities()
            .find(|(_, ability)| transforms_into(&ability.effect, into))?;
        let required = required_firings(&ability.effect).max(1) as usize;
        let events = &self.knowledge.events()[..at];
        let mut fires = Vec::new();
        for (i, event) in events.iter().enumerate() {
            if let KnowledgeEvent::HandGroupQueued {
                controller,
                origin,
                subject,
                ..
            } = event
                && *controller == self.opp
                && origin.fires(
                    self.db,
                    InstanceId::NONE,
                    *controller,
                    hand_origin_actor(origin, *subject, events, i, *controller),
                    Zone::HAND,
                    ability.trigger,
                )
            {
                fires.push(i);
            }
        }
        if fires.len() < required {
            return None;
        }
        Some((fires[0], fires[required - 1]))
    }

    /// 相手の起点グループの能力を、たどり直した手札で働かせ直す。
    fn fire_hand_group(
        &mut self,
        at: usize,
        group: cardsim_core::GroupRef,
        public: cardsim_core::HandPublic,
    ) {
        let Ok(steps) = self.replay.hand_steps(group, public) else {
            return;
        };
        for step in steps {
            let event = match step {
                HandStep::Mutate { index, op } => Event::Mutate {
                    at: Selector::Element { group, index },
                    op,
                },
                HandStep::Transform { index, id, into } => {
                    let to = self.take_transform_result(at, into);
                    let next = self.next_private_group[self.opp.index()];
                    self.next_private_group[self.opp.index()] += 1;
                    let out = cardsim_core::GroupRef::private(self.opp, next);
                    Event::Transform {
                        at: Selector::Element { group, index },
                        from: self.lat(vec![id], false),
                        into: self.lat(into, false),
                        out,
                        ids: self.lat(vec![to], false),
                    }
                }
            };
            let event = Event::Private {
                owner: self.opp,
                event: Box::new(event),
            };
            if self.replay.apply(&event).is_err() {
                self.mismatches += 1;
                self.note(ApproxKind::ReplayFailed, at);
            }
            self.completed.push(event);
        }
    }

    /// 結果を隠す選択肢を候補の乱数で引き直し、変化を `Private` の段として積む [rule:visible.random-option-hidden]。
    /// 当て先は、`HiddenOptions` が名指す `Gathered` がまとめた、手札に加えた・引いたカード。
    fn fire_hidden_options(
        &mut self,
        at: usize,
        owner: Seat,
        group: cardsim_core::GroupRef,
        n: u8,
        options: &[cardsim_core::Effect],
        active: Option<Seat>,
    ) {
        // 観測者が持ち主なら、選んだ結果は知識に入っている。引き直さず、そのまま使う。
        if owner == self.observer {
            return;
        }
        self.note(ApproxKind::HiddenPick, at);
        let Some(ids) = self.gathered.get(&group).cloned() else {
            return;
        };
        // まとまりが空なら、core も変化を積まない（加えたカードがすべて燃えた）。
        if ids.is_empty() {
            return;
        }
        let mut pool: Vec<usize> = (0..options.len()).collect();
        let mut picked: Vec<usize> = Vec::new();
        while picked.len() < usize::from(n) && !pool.is_empty() {
            let index = self.rng.below(pool.len());
            picked.push(pool.remove(index));
        }
        picked.sort_unstable();
        let changes = option_changes(options, &cardsim_core::effect::Target::Added, owner, active);
        for index in picked {
            for op in &changes[index] {
                // 記録の当て先は core と同じ、まとまりのすべての個体 [rule:referent.same-sentence]。
                let event = Event::Private {
                    owner,
                    event: Box::new(Event::Mutate {
                        at: Selector::Group(group),
                        op: op.clone(),
                    }),
                };
                if self.replay.apply(&event).is_err() {
                    self.mismatches += 1;
                    self.note(ApproxKind::ReplayFailed, at);
                }
                self.completed.push(event);
            }
        }
    }
    /// 手札で働く能力による変身後の個体IDを割り当て表から取る。該当する個体がなければ新しいIDを振る。
    fn take_transform_result(&mut self, at: usize, into: CardId) -> InstanceId {
        let position = self.origins.get(&at).and_then(|ids| {
            ids.iter()
                .position(|id| self.pinned.get(id).copied() == Some(into))
        });
        if let Some(position) = position {
            let ids = self.origins.get_mut(&at).expect("the origin entry exists");
            let id = ids.remove(position);
            if ids.is_empty() {
                self.origins.remove(&at);
            }
            self.note(ApproxKind::Transform, at);
            id
        } else {
            self.fresh_id()
        }
    }

    /// 見えずに手札から場に出た、公開の種類のカードを、まだ種類の決まっていない初期の個体に結び付ける。
    fn virtual_pending(&mut self, at: usize, kinds: &[CardId]) {
        let mut ids = Vec::new();
        for &kind in kinds {
            let free: Vec<InstanceId> = self
                .pool
                .iter()
                .copied()
                .filter(|id| !self.pinned.contains_key(id))
                .collect();
            if free.is_empty() {
                continue;
            }
            let id = free[self.rng.below(free.len())];
            self.pinned.insert(id, kind);
            self.soft_pins.push(id);
            self.needed_pool.push((at, id));
            ids.push(id);
            self.approx.push(Approximation {
                kind: ApproxKind::VirtualReveal,
                at,
            });
        }
        self.virtual_leaves.insert(at, ids);
    }

    /// 公開された種類を除いた残りを、初期の個体に一様に配る。
    fn assign(&mut self, deck: &[CardId]) {
        let mut rest: Vec<CardId> = deck.to_vec();
        for (&id, &kind) in &self.pinned {
            if (self.pool.contains(&id) || self.hand_pins.contains(&id))
                && let Some(i) = rest.iter().position(|&k| k == kind)
            {
                rest.swap_remove(i);
            }
        }
        self.rng.shuffle(&mut rest);
        for &id in &self.pool.clone() {
            if let Some(&kind) = self.pinned.get(&id) {
                self.kind_of.insert(id, kind);
            } else {
                self.kind_of
                    .insert(id, rest.pop().expect("one kind per individual"));
            }
        }
        self.hand_initial_kinds = rest;
    }

    // ----- 出来事の埋め方 -------------------------------------------------

    fn fresh_id(&mut self) -> InstanceId {
        let id = InstanceId(self.next_synth);
        self.next_synth += 1;
        id
    }

    /// 観測者に見える値は `ALL`、見えない値は相手だけが知る。射影が知識と一致する。
    fn lat<T>(&self, truth: T, known: bool) -> Latent<T> {
        Latent::new(
            truth,
            if known {
                SeatSet::ALL
            } else {
                SeatSet::of(self.opp)
            },
        )
    }

    fn note(&mut self, kind: ApproxKind, at: usize) {
        self.approx.push(Approximation { kind, at });
    }

    /// 観測者に見えない起点の欄を、候補のその時点の状態で埋める。
    /// 相手の側の `Drawn` と、コスト変更の有無を伏せた `CardPlayed` が対象。
    fn fill_hand_origin(
        &self,
        origin: &HandOrigin,
        controller: Seat,
        subject: Option<InstanceId>,
        at: usize,
    ) -> HandOrigin {
        if controller == self.observer {
            return origin.clone();
        }
        match origin {
            HandOrigin::Drawn { .. } => {
                let Some(id) = self.replay.last_drawn[controller.index()] else {
                    return origin.clone();
                };
                let Some((_, card)) = self.replay.reserves()[controller.index()].get(id) else {
                    return origin.clone();
                };
                let def = self.db.get(card.card());
                HandOrigin::Drawn {
                    card: Some(card.card()),
                    cost: Some(card.cost(def)),
                    keywords: def.marks() | card.state().keywords,
                }
            }
            HandOrigin::CardPlayed { played } if played.cost_changed_follower.is_none() => {
                let events = self.knowledge.events();
                let Some(actor) = hand_origin_actor(origin, subject, events, at, controller) else {
                    return origin.clone();
                };
                let Some(&changed) = self.played_cost_changed.get(&actor) else {
                    return origin.clone();
                };
                let mut filled = *played;
                filled.cost_changed_follower = Some(changed);
                HandOrigin::CardPlayed { played: filled }
            }
            other => other.clone(),
        }
    }

    fn complete(&mut self, at: usize, known: &KnowledgeEvent) -> Event {
        match known {
            KnowledgeEvent::Enter {
                group,
                seat,
                zone,
                at: pos,
                source,
                cards,
                len,
            } => self.enter(at, *group, *seat, *zone, *pos, source, cards, *len),
            KnowledgeEvent::Leave {
                seat,
                to,
                from,
                played,
                cards,
                kinds,
                len,
            } => self.leave(at, *seat, *to, *from, played.clone(), cards, kinds, *len),
            KnowledgeEvent::Burned {
                seat,
                method,
                card,
                kind,
            } => self.burned(at, *seat, method, card, kind),
            KnowledgeEvent::DrawMissed {
                seat,
                filter,
                distinct,
            } => Event::DrawMissed {
                seat: *seat,
                filter: filter.clone(),
                distinct: *distinct,
            },
            KnowledgeEvent::Gathered { group, cards } => {
                let (ids, known) = match cards {
                    Reveal::Known(ids) => (ids.clone(), true),
                    Reveal::Hidden => {
                        self.note(ApproxKind::GatheredGuess, at);
                        let ids = self.gathered_guess();
                        (ids, false)
                    }
                };
                // 結果を隠す選択肢の段は、このまとまりを番号で名指す [rule:referent.same-sentence]。
                self.gathered.insert(*group, ids.clone());
                Event::Gathered {
                    group: *group,
                    cards: self.lat(ids, known),
                }
            }
            KnowledgeEvent::Pick {
                from,
                by,
                out,
                picked,
                count,
                required,
            } => self.pick(at, from, *by, *out, picked, count, *required),
            KnowledgeEvent::Mutate { at: sel, op } => {
                let op = match op {
                    ReserveMutation::Fuse { turn, .. } => {
                        self.note(ApproxKind::FuseMaterials, at);
                        ReserveMutation::Fuse {
                            materials: self.last_hand_banished.clone(),
                            turn: *turn,
                        }
                    }
                    other => other.clone(),
                };
                Event::Mutate {
                    at: sel.clone(),
                    op,
                }
            }
            KnowledgeEvent::Rekey { from, to } => {
                let (id, known) = match from {
                    Reveal::Known(id) => (*id, true),
                    Reveal::Hidden => (self.fresh_id(), false),
                };
                if let Some(card) = self.played.remove(&id) {
                    self.unit_private.push((*to, private_of(self.db, &card)));
                }
                Event::Rekey {
                    from: self.lat(id, known),
                    to: *to,
                }
            }
            KnowledgeEvent::TransformKind {
                seat,
                from,
                into,
                ids,
            } => self.transform_kind(at, *seat, *from, *into, ids),
            KnowledgeEvent::Transform {
                at: selector,
                from,
                into,
                out,
                ids,
            } => self.transform(at, selector, from, into, *out, ids),
            KnowledgeEvent::HandGroupQueued {
                group,
                controller,
                origin,
                snapshot,
                subject,
                public,
            } => {
                let (list, known) = match snapshot {
                    Reveal::Known(list) => (list.clone(), true),
                    Reveal::Hidden => (self.replay.expected_snapshot(*controller, origin), false),
                };
                let filled = self.fill_hand_origin(origin, *controller, *subject, at);
                self.filled_origins.insert(*group, filled.clone());
                Event::HandGroupQueued {
                    group: *group,
                    controller: *controller,
                    origin: filled,
                    snapshot: self.lat(list, known),
                    subject: *subject,
                    public: *public,
                }
            }
            KnowledgeEvent::HandGroupResolved {
                group,
                controller,
                origin,
                public,
            } => {
                let filled = self
                    .filled_origins
                    .get(group)
                    .cloned()
                    .unwrap_or_else(|| self.fill_hand_origin(origin, *controller, None, at));
                Event::HandGroupResolved {
                    group: *group,
                    controller: *controller,
                    origin: filled,
                    public: *public,
                }
            }
            KnowledgeEvent::Random {
                class,
                seat,
                n,
                value,
                drew,
            } => Event::Random {
                class: *class,
                seat: *seat,
                n: Latent::new(n.known().copied().unwrap_or(0), SeatSet::ALL),
                value: Latent::new(
                    value
                        .known()
                        .cloned()
                        .expect("the observer knows the value"),
                    SeatSet::ALL,
                ),
                drew: *drew,
            },
            KnowledgeEvent::HiddenOptions {
                owner,
                group,
                n,
                options,
                active,
            } => Event::HiddenOptions {
                owner: *owner,
                group: *group,
                n: *n,
                options: options.clone(),
                active: *active,
            },
        }
    }

    /// 出来事 `at` で相手のデッキに入る個体が後で手札を離れるなら、引く期限を付ける。
    /// 期限が無いとプレイの時点でもデッキに残っていることがある。
    fn draw_again_before_leaving_hand(&mut self, at: usize, ids: &[InstanceId]) {
        // デッキに入る個体は `needed_pool` に残っていない（作った個体は載らず、引くと外れ、場を通るとIDが変わる）。
        // 残っていると同じ個体に引きの枠を2つ割り当ててしまう。
        for &id in ids {
            debug_assert!(
                self.needed_pool.iter().all(|&(_, needed)| needed != id),
                "{id:?} enters the deck with a pending deadline"
            );
            if let Some(&(deadline, left)) = self.prep.hand_leaves.get(&id)
                && left > at
            {
                // 値引きの期限が移動より前なら、戻った後は手札から出る時までに引けばよい。
                self.needed_pool
                    .push((if deadline > at { deadline } else { left }, id));
            }
        }
    }

    /// 出来事 `at` が作る個体IDを割り当て表から取る。足りない分には新しいIDを振る。
    fn take_origin_ids(&mut self, at: usize, len: usize) -> Vec<InstanceId> {
        let assigned = self.origins.remove(&at).unwrap_or_default();
        let mut ids = Vec::with_capacity(len);
        for id in assigned {
            if ids.len() < len {
                ids.push(id);
            } else {
                self.mismatches += 1;
            }
        }
        while ids.len() < len {
            ids.push(self.fresh_id());
        }
        ids
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of the projected enter event are passed one by one"
    )]
    fn enter(
        &mut self,
        at: usize,
        group: cardsim_core::GroupRef,
        seat: Seat,
        zone: ReserveZone,
        pos: Option<usize>,
        source: &KnowledgeSource,
        cards: &Reveal<Vec<InstanceId>>,
        len: usize,
    ) -> Event {
        let ids_known = cards.known().is_some();
        let mut ids = cards.known().cloned().unwrap_or_default();
        let mut hidden_ids_source = None;
        let enter_source = match source {
            KnowledgeSource::Initial { card } => {
                let (kind, known) = match card {
                    Reveal::Known(kind) => (*kind, true),
                    Reveal::Hidden => {
                        if ids_known {
                            (
                                self.kind_of.get(&ids[0]).copied().unwrap_or(CardId::new(0)),
                                false,
                            )
                        } else if zone == ReserveZone::Deck {
                            // 相手の初期デッキは観測者に見えないので、候補の初期個体を順に使う。
                            ids = Vec::with_capacity(len);
                            for _ in 0..len {
                                if let Some(&id) = self.pool.get(self.initial_deck_cursor) {
                                    self.initial_deck_cursor += 1;
                                    ids.push(id);
                                }
                            }
                            let kind = ids
                                .first()
                                .and_then(|id| self.kind_of.get(id).copied())
                                .unwrap_or(CardId::new(0));
                            (kind, false)
                        } else {
                            // 見えずに作られた初期の手札。公開される個体なら、公開された種類。
                            ids = self.take_origin_ids(at, len);
                            let kind = match ids.first().and_then(|id| self.pinned.get(id)) {
                                Some(&kind) => kind,
                                None => self.hand_initial_kinds.pop().unwrap_or(CardId::new(0)),
                            };
                            (kind, false)
                        }
                    }
                };
                // 1枚ずつ積む出来事。
                EnterSource::Initial {
                    card: self.lat(kind, known),
                }
            }
            KnowledgeSource::Generated { card } => {
                let kind = match card {
                    Reveal::Known(kind) => *kind,
                    Reveal::Hidden => {
                        if !ids_known {
                            ids = self.take_origin_ids(at, len);
                        }
                        let pinned = ids.first().and_then(|id| self.pinned.get(id)).copied();
                        match pinned {
                            Some(kind) => kind,
                            None => {
                                self.note(ApproxKind::GeneratedKind, at);
                                self.deck_kinds[self.rng.below(self.deck_kinds.len())]
                            }
                        }
                    }
                };
                EnterSource::Generated { card: kind }
            }
            KnowledgeSource::Drawn { method } => {
                if !ids_known {
                    let pos = pos.unwrap_or(0);
                    let protect = (0..len).any(|i| {
                        at < self.prep.mulligan_end[seat.index()]
                            && self.prep.returned_positions.contains(&(seat, pos + i))
                            && pos + i >= self.replay.reserves()[seat.index()].hand.len()
                    });
                    ids = self.draw(at, seat, len, method, protect);
                }
                EnterSource::Drawn {
                    method: method.clone(),
                }
            }
            KnowledgeSource::CopyOf { from, of } => {
                let wanted: Vec<Option<CardId>> = self
                    .origins
                    .get(&at)
                    .map(|ids| ids.iter().map(|id| self.pinned.get(id).copied()).collect())
                    .unwrap_or_default();
                let of_ids = match of {
                    Reveal::Known(of) => of.clone(),
                    Reveal::Hidden => self.copy_sources(at, from, len, &wanted),
                };
                if !ids_known {
                    ids = self.take_origin_ids(at, of_ids.len());
                }
                hidden_ids_source = Some(of_ids.len());
                EnterSource::CopyOf {
                    from: from.clone(),
                    of: self.lat(of_ids, of.known().is_some()),
                }
            }
            KnowledgeSource::Moved { from } => {
                if !ids_known {
                    let redrawn = match zone {
                        ReserveZone::Deck => self.redrawn_after(at, seat, *from),
                        ReserveZone::Hand => UnordSet::new(),
                    };
                    ids = self.random_from_zone(at, seat, *from, len, None, &redrawn);
                    self.note(ApproxKind::HiddenLeave, at);
                }
                EnterSource::Moved { from: *from }
            }
            KnowledgeSource::Returned { card } => EnterSource::Returned { card: *card },
        };
        let _ = hidden_ids_source;
        // コピー元を取れなかったときは、作ったことにする。
        let enter_source = match enter_source {
            EnterSource::CopyOf { of, .. } if of.truth.is_empty() => {
                self.note(ApproxKind::CopySourceMissing, at);
                let kind = match self.copy_kinds.get(&at) {
                    Some(&kind) => kind,
                    None => self.deck_kinds[self.rng.below(self.deck_kinds.len())],
                };
                EnterSource::Generated { card: kind }
            }
            other => other,
        };
        let initial = matches!(source, KnowledgeSource::Initial { .. });
        if zone == ReserveZone::Deck && seat == self.opp && !initial {
            self.draw_again_before_leaving_hand(at, &ids);
        }
        Event::Enter {
            group,
            seat,
            zone,
            at: pos.unwrap_or(0),
            source: enter_source,
            cards: self.lat(ids, ids_known),
        }
    }

    /// 仮説のデッキで引き方に適合する個体と、絞り込みに使った最大コストを返す。同じ出来事で先に引いた個体 `drawn` は除く。
    /// 最大コストの引きは、適合するカードのうちデッキでの現在のコストが最大のものだけ [rule:deck.draw-highest-cost]。
    /// 条件にコストの式があるときは最大コストを判定できない。最大コストで絞り込まない場合は `None` を返す。
    fn drawable(
        &self,
        seat: Seat,
        method: &DrawMethod,
        drawn: &[InstanceId],
    ) -> (Vec<InstanceId>, Option<u8>) {
        let filter = method.filter();
        let mut matching: Vec<(InstanceId, u8)> = self.replay.reserves()[seat.index()]
            .deck
            .iter()
            .filter(|card| !drawn.contains(&card.id))
            .filter_map(|card| {
                let def = self.db.get(card.card());
                let cost = cardsim_core::state::deck_card_cost(card, def);
                filter
                    .is_none_or(|f| f.matches_at(def, cost))
                    .then_some((card.id, cost))
            })
            .collect();
        let highest = match method {
            DrawMethod::HighestCost(filter) if filter.cost.is_none() => {
                matching.iter().map(|&(_, cost)| cost).max()
            }
            _ => None,
        };
        if let Some(highest) = highest {
            matching.retain(|&(_, cost)| cost == highest);
        }
        (matching.into_iter().map(|(id, _)| id).collect(), highest)
    }

    /// 燃えた引きの個体を選ぶ [rule:zones.hand-limit]。引き方に適合するカードから、後で公開される個体を避けて選ぶ。
    /// 観測者自身の引きでは種類が分かっているので、種類も合わせる。
    /// 適合する個体がないか、後で必要になる個体や観測者が今も持つ個体しか適合しない場合は、観測と食い違う試行に数える。
    fn pick_burned(
        &mut self,
        at: usize,
        seat: Seat,
        method: &DrawMethod,
        kind: Option<CardId>,
    ) -> Option<InstanceId> {
        let (matching, _) = self.drawable(seat, method, &[]);
        let deck = &self.replay.reserves()[seat.index()].deck;
        let of_kind: Vec<InstanceId> = deck
            .iter()
            .filter(|card| kind.is_none_or(|kind| card.card() == kind))
            .map(|card| card.id)
            .collect();
        let mut candidates: Vec<InstanceId> = of_kind
            .iter()
            .copied()
            .filter(|id| matching.contains(id))
            .collect();
        if candidates.is_empty() {
            self.mismatches += 1;
            if method.filter().is_some() {
                self.note(ApproxKind::DrawRelaxed, at);
            }
            candidates = if of_kind.is_empty() {
                self.replay.reserves()[seat.index()]
                    .deck
                    .iter()
                    .map(|card| card.id)
                    .collect()
            } else {
                of_kind
            };
        }
        if candidates.is_empty() {
            return None;
        }
        // この後で現れる個体や観測者の手札・デッキに今もある個体は燃えていない。
        let later = self.named_after(at);
        let own = self.knowledge.own();
        let possible: Vec<InstanceId> = candidates
            .iter()
            .copied()
            .filter(|&id| {
                !later.contains(&id)
                    && !self.needed_pool.iter().any(|&(_, n)| n == id)
                    && !self.keep_in_deck.iter().any(|&(d, n)| n == id && d > at)
                    && (seat != self.observer
                        || !own.hand.iter().chain(own.deck.iter()).any(|c| c.id == id))
            })
            .collect();
        // 以前に名指しただけの個体や種類を推測で結び付けた個体は、ほかに候補があれば避ける。
        let free: Vec<InstanceId> = possible
            .iter()
            .copied()
            .filter(|&id| !avoided_ids(&self.pinned, &self.prep.named, &self.needed_pool, id))
            .collect();
        let pool = if !free.is_empty() {
            free
        } else if !possible.is_empty() {
            possible
        } else {
            self.mismatches += 1;
            candidates
        };
        let id = pool[self.rng.below(pool.len())];
        self.needed_pool.retain(|&(_, n)| n != id);
        Some(id)
    }

    /// 出来事 `at` より後の知識が個体 `id` を名指すか。
    fn named_later(&self, at: usize, id: InstanceId) -> bool {
        self.prep.last_named.get(&id).is_some_and(|&last| last > at)
    }

    /// 出来事 `at` より後の知識が名指す個体。
    fn named_after(&self, at: usize) -> UnordSet<InstanceId> {
        let mut later: UnordSet<InstanceId> = UnordSet::new();
        for event in &self.knowledge.events()[at + 1..] {
            named_ids(event, &mut later);
        }
        later
    }

    /// 燃えた引きの出来事を埋める。
    fn burned(
        &mut self,
        at: usize,
        seat: Seat,
        method: &DrawMethod,
        card: &Reveal<InstanceId>,
        kind: &Reveal<CardId>,
    ) -> Event {
        let id = match card {
            Reveal::Known(id) => *id,
            Reveal::Hidden => {
                self.note(ApproxKind::HiddenLeave, at);
                match self.pick_burned(at, seat, method, kind.known().copied()) {
                    Some(id) => id,
                    None => {
                        // 仮説のデッキが空なら、存在しない個体IDを記録してたどり直しを失敗させる。
                        self.note(ApproxKind::DrawShortfall, at);
                        self.fresh_id()
                    }
                }
            }
        };
        let (kind, kind_known) = match kind {
            Reveal::Known(kind) => (*kind, true),
            Reveal::Hidden => (
                self.replay.reserves()[seat.index()]
                    .get(id)
                    .map_or(CardId::new(0), |(_, card)| card.card()),
                false,
            ),
        };
        Event::Burned {
            seat,
            method: method.clone(),
            card: Latent::secret(id),
            kind: self.lat(kind, kind_known),
        }
    }

    /// 相手のデッキから `len` 枚を隠れて引く。公開される前に引かなければならない個体は、余裕が無くなったときに引く。
    /// 残りは絞りに適合するものから一様に選ぶ。
    /// 最大コストの引きでは、求めた最大コストで候補を絞る [rule:deck.draw-highest-cost]。
    fn draw(
        &mut self,
        at: usize,
        seat: Seat,
        len: usize,
        method: &DrawMethod,
        protect: bool,
    ) -> Vec<InstanceId> {
        let filter = method.filter();
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            let (matching, highest) = self.drawable(seat, method, &out);
            let matches = |id: InstanceId| matching.contains(&id);
            let deck_ids: Vec<InstanceId> = self.replay.reserves()[seat.index()]
                .deck
                .iter()
                .map(|c| c.id)
                .filter(|id| !out.contains(id))
                .filter(|id| !self.keep_in_deck.iter().any(|&(d, n)| n == *id && d > at))
                .collect();
            let mut pick = None;
            // 公開される個体ごとの引ける枠は、この1枚の中で変わらないので、1度だけ求めて使い回す。
            let reach = (seat == self.opp && !protect).then(|| self.reach_rows(at));
            // 今の1枚を使った後に残る引きに、公開される個体をすべて割り当てられなければ、今の1枚で引く。
            if let Some(reach) = reach.as_deref()
                && !self.assignable(reach, None)
            {
                // 絞りに適合する個体を `needed_pool` の先頭から調べる。
                // ほかの個体を残りの引きに割り当てられるものを優先し、無ければ絞りに適合する最初の個体を引く。
                // 整列の後で末尾に足すので期限の昇順とは限らないが、昇順にそろえると検査に落ちる候補が増える。
                let usable: Vec<InstanceId> = self
                    .needed_pool
                    .iter()
                    .map(|&(_, id)| id)
                    .filter(|id| deck_ids.contains(id) && matches(*id))
                    .collect();
                pick = usable
                    .iter()
                    .copied()
                    .find(|&id| self.assignable(reach, Some(id)))
                    .or_else(|| usable.first().copied());
                if pick.is_some() {
                    self.note(ApproxKind::RevealedFirst, at);
                }
            }
            // 後で変身するのに要る手札の条件（例：手札のスペルを選ぶ）を満たすカードが手札に無ければ、その条件を満たすカードを引く。
            // 置けなければその変身は空になり、試行が棄却される。
            // 選択までに公開の出来事で手札を出るカードは、置いたことにしない。
            // マリガンで戻る位置への引きは、後で公開される個体を引けない（ほかの分岐と同じ）。
            if pick.is_none() && seat == self.opp {
                let hand = &self.replay.reserves()[seat.index()].hand;
                let need = self.required_hand.iter().find_map(|(deadline, need)| {
                    if *deadline <= at {
                        return None;
                    }
                    // 条件を満たすカードが手札に無ければ、そのまま引く。あるときだけ、選択までに出るカードかを見る。
                    // 後で公開される個体は、選択が避けるので条件を満たさない。ほかに選べる個体があるうちは、その個体を当てにしない。
                    let has = hand
                        .iter()
                        .any(|c| need.matches_hand(self.db, c) && !self.pinned.contains_key(&c.id));
                    let satisfied = has && {
                        let leaving = self.leaving_between(at, *deadline);
                        hand.iter().any(|c| {
                            need.matches_hand(self.db, c)
                                && !self.pinned.contains_key(&c.id)
                                && !leaving.contains(&c.id)
                        })
                    };
                    (!satisfied).then_some(need)
                });
                if let Some(need) = need {
                    let needed: Vec<InstanceId> = if protect {
                        self.needed_pool.iter().map(|&(_, id)| id).collect()
                    } else {
                        Vec::new()
                    };
                    let matching: Vec<InstanceId> = deck_ids
                        .iter()
                        .copied()
                        .filter(|&id| {
                            matches(id)
                                && (!protect || !needed.contains(&id))
                                && self.replay.reserves()[seat.index()]
                                    .get(id)
                                    .is_some_and(|(_, card)| need.matches_deck(self.db, card))
                        })
                        .collect();
                    if !matching.is_empty() {
                        pick = Some(matching[self.rng.below(matching.len())]);
                    }
                }
            }
            if pick.is_none() {
                let needed: Vec<InstanceId> = self.needed_pool.iter().map(|&(_, id)| id).collect();
                let mut candidates: Vec<InstanceId> = deck_ids
                    .iter()
                    .copied()
                    .filter(|&id| matches(id) && (!protect || !needed.contains(&id)))
                    .collect();
                if candidates.is_empty() && protect && highest.is_none() {
                    candidates = deck_ids.clone();
                }
                if candidates.is_empty() {
                    candidates = deck_ids.iter().copied().filter(|&id| matches(id)).collect();
                }
                // 最大コストの個体がすべて後までデッキに残る必要があっても、引き方を優先し、試行に矛盾を記録する。
                if candidates.is_empty() && highest.is_some() {
                    candidates.clone_from(&matching);
                    self.mismatches += 1;
                }
                if candidates.is_empty() && filter.is_some() {
                    self.note(ApproxKind::DrawRelaxed, at);
                    candidates = deck_ids.clone();
                }
                if !candidates.is_empty() {
                    pick = Some(candidates[self.rng.below(candidates.len())]);
                }
            }
            match pick {
                Some(id) => {
                    out.push(id);
                    self.needed_pool.retain(|&(_, n)| n != id);
                }
                None => self.note(ApproxKind::DrawShortfall, at),
            }
            self.slot_cursor += 1;
        }
        out
    }

    /// 出来事 `at` の時点のデッキから、`slots[k]` で個体 `id` のコストが最大になりうるかを見積もる。
    /// 条件に適合し、かつコストが `cost` より高いカードを `slots[k]` より前に引き切れるかを調べる。引いて燃える分も数える。
    /// より高い適合カードが `slots[k]` より後までデッキに残る必要があれば、対象から外す。
    fn may_be_highest_at(
        &self,
        at: usize,
        k: usize,
        filter: &cardsim_core::CardFilter,
        id: InstanceId,
        cost: u8,
    ) -> bool {
        if filter.cost.is_some() {
            return true;
        }
        let until = self.prep.slots[k].0;
        let mut higher = 0usize;
        for card in &self.replay.reserves()[self.opp.index()].deck {
            let def = self.db.get(card.card());
            let other = cardsim_core::state::deck_card_cost(card, def);
            if card.id == id || other <= cost || !filter.matches_at(def, other) {
                continue;
            }
            if self
                .keep_in_deck
                .iter()
                .any(|&(d, n)| n == card.id && d > until)
            {
                return false;
            }
            higher += 1;
        }
        let burns = self
            .prep
            .burns
            .iter()
            .filter(|&&(burn, _)| at < burn && burn < until)
            .count();
        higher <= k.saturating_sub(self.slot_cursor) + burns
    }

    /// 公開される個体ごとに、引ける枠を `slots` の添字の昇順で返す。個体の順は `needed_pool` に従う。
    /// 出来事 `at` で今引く1枚より後、公開期限より前の枠のうち、個体が引き方の条件に適合するものを選ぶ。
    /// 最大コストの引きは、その時点で最大コストになりえないと見積もった個体の候補から外す。
    /// 燃えた引きは枠に含めない。
    fn reach_rows(&self, at: usize) -> Vec<(InstanceId, Vec<usize>)> {
        let from = (self.slot_cursor + 1).min(self.prep.slots.len());
        // マリガンで戻す位置への引きには、公開される個体を割り当てられない。
        let open: Vec<usize> = (from..self.prep.slots.len())
            .filter(|&k| !self.prep.protected_draws.contains(&self.prep.slots[k].0))
            .collect();
        self.needed_pool
            .iter()
            .map(|&(deadline, id)| {
                // 実際の引きと同じコストで判定する。
                // 個体がたどり直しのデッキにあれば今の状態のコスト、無ければ印刷されたコスト（将来の引きまでのコスト変更は参照しない）。
                let basis = self.kind_of.get(&id).map(|&kind| {
                    let def = self.db.get(kind);
                    let cost = self.replay.reserves()[self.opp.index()]
                        .get(id)
                        .map_or(def.cost, |(_, card)| {
                            cardsim_core::state::deck_card_cost(card, def)
                        });
                    (def, cost)
                });
                let row = open
                    .iter()
                    .copied()
                    .filter(|&k| {
                        let (slot, method) = &self.prep.slots[k];
                        *slot < deadline
                            && match (&basis, method.filter()) {
                                (Some((def, cost)), Some(f)) => f.matches_at(def, *cost),
                                _ => true,
                            }
                            && match (&basis, method) {
                                (Some((_, cost)), DrawMethod::HighestCost(filter)) => {
                                    self.may_be_highest_at(at, k, filter, id, *cost)
                                }
                                _ => true,
                            }
                    })
                    .collect();
                (id, row)
            })
            .collect()
    }

    /// `reach` の公開される個体（`skip` の個体を除く）を、引きにすべて割り当てられるか。
    /// 二部グラフの最大マッチング（増加路）で判定する。
    fn assignable(&self, reach: &[(InstanceId, Vec<usize>)], skip: Option<InstanceId>) -> bool {
        fn augment(
            i: usize,
            reach: &[(InstanceId, Vec<usize>)],
            owner: &mut [Option<usize>],
            seen: &mut [bool],
        ) -> bool {
            for &k in &reach[i].1 {
                if core::mem::replace(&mut seen[k], true) {
                    continue;
                }
                if owner[k].is_none_or(|j| augment(j, reach, owner, seen)) {
                    owner[k] = Some(i);
                    return true;
                }
            }
            false
        }
        let mut owner = vec![None; self.prep.slots.len()];
        let mut seen = vec![false; self.prep.slots.len()];
        (0..reach.len())
            .filter(|&i| Some(reach[i].0) != skip)
            .all(|i| {
                seen.fill(false);
                augment(i, reach, &mut owner, &mut seen)
            })
    }

    /// コピー元の個体を `len` 枚、コピー元の集まりから一様に選ぶ。
    /// 観測者のコピーは、コピーの種類と同じ種類で、同じ効果でまだ選んでいない個体から選ぶ。
    fn copy_sources(
        &mut self,
        at: usize,
        from: &Selector,
        len: usize,
        wanted: &[Option<CardId>],
    ) -> Vec<InstanceId> {
        let mut candidates = self.selector_ids(from);
        if let Some(&kind) = self.copy_kinds.get(&at) {
            let mut chosen = match self.last_copy.take() {
                Some((last, chosen)) if last + 1 == at => chosen,
                _ => Vec::new(),
            };
            let reserves = self.replay.reserves();
            candidates.retain(|id| {
                !chosen.contains(id)
                    && reserves
                        .iter()
                        .any(|r| r.get(*id).is_some_and(|(_, card)| card.card() == kind))
            });
            if candidates.is_empty() {
                self.last_copy = Some((at, chosen));
                return Vec::new();
            }
            let id = candidates[self.rng.below(candidates.len())];
            chosen.push(id);
            self.last_copy = Some((at, chosen));
            self.note(ApproxKind::CopySource, at);
            return vec![id];
        }
        if candidates.is_empty() {
            return Vec::new();
        }
        self.note(ApproxKind::CopySource, at);
        let mut out = Vec::new();
        for index in 0..len.max(1) {
            let kind = wanted.get(index).copied().flatten();
            let kind_of = |this: &Self, id: InstanceId| {
                this.replay
                    .reserves()
                    .iter()
                    .find_map(|reserve| reserve.get(id).map(|(_, card)| card.card()))
            };
            let pool: Vec<InstanceId> = match kind {
                Some(kind) => {
                    let matching: Vec<InstanceId> = candidates
                        .iter()
                        .copied()
                        .filter(|&id| kind_of(self, id) == Some(kind))
                        .collect();
                    if matching.is_empty() {
                        candidates.clone()
                    } else {
                        matching
                    }
                }
                None => candidates.clone(),
            };
            out.push(pool[self.rng.below(pool.len())]);
        }
        out
    }

    /// `selector` を今のたどり直しの状態で評価した個体のID。
    fn selector_ids(&self, selector: &Selector) -> Vec<InstanceId> {
        let Ok(positions) = self.replay.resolve(selector) else {
            return Vec::new();
        };
        let reserves: &[Reserve; 2] = self.replay.reserves();
        positions
            .into_iter()
            .map(|(seat, zone, i)| match zone {
                ReserveZone::Hand => reserves[seat.index()].hand[i].id,
                ReserveZone::Deck => reserves[seat.index()].deck[i].id,
            })
            .collect()
    }

    /// 同じ段で加えたカードのまとまりの推定。直前までつながっている、相手の手札に入った出来事の個体。
    fn gathered_guess(&self) -> Vec<InstanceId> {
        let mut ids: Vec<InstanceId> = Vec::new();
        for event in self.completed.iter().rev() {
            match event {
                Event::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    cards,
                    ..
                } if *seat == self.opp => ids.extend(cards.truth.iter().rev().copied()),
                // 燃えた引きは手札に入らないだけで、「それ」のまとまりを区切らない [rule:referent.same-sentence]。
                Event::Burned { seat, .. } if *seat == self.opp => {}
                Event::HandGroupQueued { .. }
                | Event::HandGroupResolved { .. }
                | Event::Private { .. }
                | Event::Random { .. }
                | Event::Rekey { .. } => {}
                _ => break,
            }
        }
        ids.reverse();
        ids
    }

    /// 出来事 `at` より後に観測者が引いて燃やす分を、種類ごとに必要な枚数までデッキに残す。
    /// 持ち主は燃えたカードの種類を知る [rule:zones.hand-limit]。先に非公開でデッキから出る個体を選ぶときに、その種類を残すため。
    /// 同じ種類でもデッキでのコストが異なることがある。引き方の条件に適合する個体から乱数で選ぶ。
    /// 最大コストの引きに合うかは、ほかに何がデッキから出たかで決まり、ここでは分からない。合わない試行は引き直す。
    fn held_for_burns(&mut self, at: usize, seat: Seat, zone: ReserveZone) -> Vec<InstanceId> {
        let mut held = Vec::new();
        if seat != self.observer || zone != ReserveZone::Deck {
            return held;
        }
        let deck = &self.replay.reserves()[seat.index()].deck;
        for (_, kind, method) in self.prep.own_burns.iter().filter(|(burn, ..)| at < *burn) {
            let def = self.db.get(*kind);
            let cost =
                |card: &cardsim_core::ReserveCard| cardsim_core::state::deck_card_cost(card, def);
            let fitting: Vec<InstanceId> = deck
                .iter()
                .filter(|card| {
                    card.card() == *kind
                        && !held.contains(&card.id)
                        && method
                            .filter()
                            .is_none_or(|filter| filter.matches_at(def, cost(card)))
                })
                .map(|card| card.id)
                .collect();
            if !fitting.is_empty() {
                held.push(fitting[self.rng.below(fitting.len())]);
            }
        }
        held
    }

    /// 出来事 `at` でデッキに移っても、後で手札を離れるまでに引き直せたことにする個体。
    /// 引き直せる見込み（残りの引きの数 / 移った後のデッキの枚数）の割合で選ぶ。
    /// 必ず選ぶとデッキに移った候補が多くなりすぎ、選ばないとその可能性が候補から消える。
    fn redrawn_after(&mut self, at: usize, seat: Seat, from: ReserveZone) -> UnordSet<InstanceId> {
        let mut redrawn = UnordSet::new();
        if seat != self.opp || from != ReserveZone::Hand {
            return redrawn;
        }
        let reserve = &self.replay.reserves()[seat.index()];
        let deck = reserve.deck.len() + 1;
        let hand: Vec<InstanceId> = reserve.hand.iter().map(|card| card.id).collect();
        for id in hand {
            let Some(&(deadline, left)) = self.prep.hand_leaves.get(&id) else {
                continue;
            };
            if left <= at {
                continue;
            }
            let until = if deadline > at { deadline } else { left };
            // 絞りのある引きは、この個体を引けるとは限らないので数えない。
            let draws = self
                .prep
                .slots
                .iter()
                .filter(|(slot, method)| at < *slot && *slot < until && method.filter().is_none())
                .count();
            if self.rng.below(deck) < draws {
                redrawn.insert(id);
            }
        }
        redrawn
    }

    /// 席の領域から `len` 枚を一様に選ぶ（種類が `kinds` にあるものを先に）。
    /// `redrawn` の個体は、この後で名指すものでも選んでよい。
    fn random_from_zone(
        &mut self,
        at: usize,
        seat: Seat,
        zone: ReserveZone,
        len: usize,
        kind: Option<CardId>,
        redrawn: &UnordSet<InstanceId>,
    ) -> Vec<InstanceId> {
        let reserve = &self.replay.reserves()[seat.index()];
        let cards = match zone {
            ReserveZone::Hand => &reserve.hand,
            ReserveZone::Deck => &reserve.deck,
        };
        let mut candidates: Vec<(InstanceId, CardId)> = cards
            .iter()
            .filter(|c| kind.is_none_or(|k| c.card() == k))
            .map(|c| (c.id, c.card()))
            .collect();
        if candidates.len() < len {
            candidates = cards.iter().map(|c| (c.id, c.card())).collect();
        }
        // 後で公開される個体は、見えずに出た個体には選ばない。
        let avoided =
            |id: InstanceId| avoided_ids(&self.pinned, &self.prep.named, &self.needed_pool, id);
        let mut candidates = unrevealed_candidates(&candidates, len, avoided);
        // 上で全部の候補が残ったときも、この後で名指す個体は、ほかに選べる個体があるうちは選ばない。
        candidates = unrevealed_candidates(&candidates, len, |id| {
            self.named_later(at, id) && !redrawn.contains(&id)
        });
        // 観測者の個体は、今も観測者の手札・デッキにあるものを残し、もう無いものから選ぶ。
        if seat == self.observer {
            let own = self.knowledge.own();
            let gone: Vec<(InstanceId, CardId)> = candidates
                .iter()
                .copied()
                .filter(|(id, _)| !own.hand.iter().chain(own.deck.iter()).any(|c| c.id == *id))
                .collect();
            if gone.len() >= len {
                candidates = gone;
            }
        }
        let held = self.held_for_burns(at, seat, zone);
        let mut candidates = unrevealed_candidates(&candidates, len, |id| held.contains(&id));
        // 後で燃える分しか候補に残らなければ、以前に名指した個体も含めて、この後は現れない個体から選び直す。
        if !held.is_empty() && candidates.iter().all(|(id, _)| held.contains(id)) {
            let later = self.named_after(at);
            let own = self.knowledge.own();
            let reserve = &self.replay.reserves()[seat.index()];
            let others: Vec<(InstanceId, CardId)> = reserve
                .deck
                .iter()
                .map(|c| (c.id, c.card()))
                .filter(|(id, _)| {
                    !held.contains(id)
                        && !later.contains(id)
                        && !own.hand.iter().chain(own.deck.iter()).any(|c| c.id == *id)
                })
                .collect();
            if others.len() >= len {
                candidates = others;
            }
        }
        let mut out = Vec::new();
        while out.len() < len && !candidates.is_empty() {
            let i = self.rng.below(candidates.len());
            out.push(candidates.swap_remove(i).0);
        }
        out
    }

    /// 種類が分かっている隠れた `Leave` で、`kinds` の並びの種類を持つ個体を選ぶ。種類が足りない分は残りから選ぶ（候補の世界にその種類が無いとき）。
    ///
    /// 個体は観測者に隠れているが、種類は `kinds` で公開されている。選んだ個体のカードがその種類でなければ、`check` の `PublishedKind` が食い違う。
    fn random_from_zone_kinds(
        &mut self,
        at: usize,
        seat: Seat,
        zone: ReserveZone,
        len: usize,
        kinds: &[CardId],
    ) -> Vec<InstanceId> {
        let reserve = &self.replay.reserves()[seat.index()];
        let cards = match zone {
            ReserveZone::Hand => &reserve.hand,
            ReserveZone::Deck => &reserve.deck,
        };
        let candidates: Vec<(InstanceId, CardId)> =
            cards.iter().map(|card| (card.id, card.card())).collect();
        // 後で公開される個体は、見えずに出た個体には選ばない。
        let avoided =
            |id: InstanceId| avoided_ids(&self.pinned, &self.prep.named, &self.needed_pool, id);
        let mut candidates = unrevealed_candidates(&candidates, len, avoided);
        // 上で全部の候補が残ったときも、この後で名指す個体は、ほかに選べる個体があるうちは選ばない。
        candidates = unrevealed_candidates(&candidates, len, |id| self.named_later(at, id));
        // 観測者の個体は、今も観測者の手札・デッキにあるものを残し、もう無いものから選ぶ。
        if seat == self.observer {
            let own = self.knowledge.own();
            let gone: Vec<(InstanceId, CardId)> = candidates
                .iter()
                .copied()
                .filter(|(id, _)| !own.hand.iter().chain(own.deck.iter()).any(|c| c.id == *id))
                .collect();
            if gone.len() >= len {
                candidates = gone;
            }
        }
        let mut out = Vec::with_capacity(len);
        for &kind in kinds.iter().take(len) {
            let matching: Vec<usize> = candidates
                .iter()
                .enumerate()
                .filter(|(_, (_, card))| *card == kind)
                .map(|(index, _)| index)
                .collect();
            if !matching.is_empty() {
                let index = matching[self.rng.below(matching.len())];
                out.push(candidates.swap_remove(index).0);
            }
        }
        while out.len() < len && !candidates.is_empty() {
            let i = self.rng.below(candidates.len());
            out.push(candidates.swap_remove(i).0);
        }
        out
    }

    fn leave(
        &mut self,
        at: usize,
        seat: Seat,
        to: LeaveTo,
        from: ReserveZone,
        played: Option<cardsim_core::PublicPlay>,
        cards: &Reveal<Vec<InstanceId>>,
        kinds: &Reveal<Vec<CardId>>,
        len: usize,
    ) -> Event {
        let ids_known = cards.known().is_some();
        let ids = match cards {
            Reveal::Known(ids) => ids.clone(),
            Reveal::Hidden => match self.virtual_leaves.remove(&at) {
                Some(ids) if ids.len() == len => ids,
                // すぐ前の隠れた選択（【融合】の素材など）が選んだ個体が出る。同じ枠の選択は同じまとまりに足されるので、まとまりの個体を使う。
                // 選んだ数が見えた枚数と違えば（条件に適合する個体の数が観測と合わない仮説）、観測と食い違う試行として数え、条件に適合する個体から見えた枚数だけ選び直す。
                // 複数枚のプレイヤーの選択と、乱数・効果の選択は、その結果が隠れて出るときに同じ個体を使う。
                // 1枚のプレイヤーの選択（融合の素材など）は、対象の融合の個体を先に使わないよう結び付けない。
                // 結び付けるのは、同じ席・同じ領域の選択だけ（手札の選択の直後のデッキの消滅などは別）。
                _ if matches!(
                    &self.last_pick,
                    Some((pick_at, _, selector, _, by))
                        if pick_at + 1 == at
                            && (len > 1 || matches!(by, Picker::Random(_) | Picker::Effect(_)))
                            && selector_zone(selector) == Some((seat, from))
                ) =>
                {
                    let (_, out, selector, picked, _) =
                        self.last_pick.take().expect("checked above");
                    let in_zone = |this: &Self, id: InstanceId| {
                        this.replay.reserves()[seat.index()]
                            .position(id)
                            .is_some_and(|(zone, _)| zone == from)
                    };
                    let picked: Vec<InstanceId> = self
                        .replay
                        .groups()
                        .get(&out)
                        .cloned()
                        .unwrap_or(picked)
                        .into_iter()
                        .filter(|&id| in_zone(self, id))
                        .collect();
                    if picked.len() == len {
                        picked
                    } else {
                        self.mismatches += 1;
                        let mut candidates = self.selector_ids(&selector);
                        let mut ids = Vec::new();
                        while ids.len() < len && !candidates.is_empty() {
                            let i = self.rng.below(candidates.len());
                            ids.push(candidates.swap_remove(i));
                        }
                        ids
                    }
                }
                _ => {
                    self.note(ApproxKind::HiddenLeave, at);
                    match kinds {
                        // 種類が公開されている（デッキから場に出たカードなど）なら、その種類の個体を選ぶ。
                        Reveal::Known(kinds) => {
                            self.random_from_zone_kinds(at, seat, from, len, kinds)
                        }
                        Reveal::Hidden => {
                            self.random_from_zone(at, seat, from, len, None, &UnordSet::new())
                        }
                    }
                }
            },
        };
        // 最大コストの引きがある場合、手札から出るはずの個体がデッキに残っていれば、試行に矛盾を記録する。
        if from == ReserveZone::Hand
            && seat == self.opp
            && self
                .prep
                .slots
                .iter()
                .chain(&self.prep.burns)
                .any(|(_, method)| matches!(method, DrawMethod::HighestCost(_)))
            && self.replay.reserves()[seat.index()]
                .deck
                .iter()
                .any(|card| ids.contains(&card.id))
        {
            self.mismatches += 1;
        }
        // 出る個体の種類（仮説の個体の種類）。
        let reserve_kinds: Vec<CardId> = ids
            .iter()
            .map(|&id| {
                self.replay
                    .reserves()
                    .iter()
                    .find_map(|r| r.get(id))
                    .map(|(_, c)| c.card())
                    .unwrap_or(CardId::new(0))
            })
            .collect();
        let (kind_values, kinds_known) = match kinds {
            Reveal::Known(kinds) => (kinds.clone(), true),
            Reveal::Hidden => (reserve_kinds, false),
        };
        // 融合の素材の推測に使う値。
        // 素材は融合したプレイヤーだけが知るので [rule:fusion.revealed]、手札から消滅したカード（(card:90061140) の消滅も非公開）の種類を取る。
        if from == ReserveZone::Hand && matches!(to, LeaveTo::Banished) {
            self.last_hand_banished = kind_values.clone();
        }
        if matches!(to, LeaveTo::Played)
            && let Some(play) = &played
        {
            for &id in &ids {
                if let Some((_, card)) = self.replay.reserves().iter().find_map(|r| r.get(id)) {
                    let def = self.db.get(card.card());
                    let paid = match play.played_as {
                        Some(form) => self.db.get(form).cost,
                        None if play.enhance > 0 => play.enhance,
                        None => card.cost(def),
                    };
                    let entry_ok = play.entry.as_ref().is_none_or(|e| {
                        *e == cardsim_core::EntryView::of_play(self.db, card, play.played_as)
                    });
                    if paid != play.paid || !entry_ok {
                        self.mismatches += 1;
                    }
                }
            }
        }
        if matches!(to, LeaveTo::Played) {
            for &id in &ids {
                if let Some((_, card)) = self.replay.reserves().iter().find_map(|r| r.get(id)) {
                    let form = played
                        .as_ref()
                        .and_then(|play| play.played_as)
                        .unwrap_or(card.card());
                    let form_def = self.db.get(form);
                    let own_def = self.db.get(card.card());
                    let changed = form_def.kind == cardsim_core::CardKind::Follower
                        && card.cost(own_def) != own_def.cost;
                    self.played_cost_changed.insert(id, changed);
                    self.played.insert(id, card.clone());
                }
            }
        }
        // 相手の消滅の一覧（候補の隠れた値）。観測者自身の消滅は観測者自身の知識（`own`）が持つので入れない。
        // 手札の消滅の種類は持ち主だけが知る [rule:leave.banish-hand-hidden]。足りない分は `finish` がデッキの種類で埋める。
        if matches!(to, LeaveTo::Banished) && seat == self.observer.other() {
            self.banished.extend(kind_values.iter().copied());
        }
        Event::Leave {
            seat,
            to,
            from,
            played,
            cards: self.lat(ids, ids_known),
            kinds: self.lat(kind_values, kinds_known),
        }
    }

    fn pick(
        &mut self,
        at: usize,
        from: &Selector,
        by: Picker,
        out: cardsim_core::GroupRef,
        picked: &Reveal<Vec<InstanceId>>,
        count: &Reveal<usize>,
        required: bool,
    ) -> Event {
        let (ids, known) = match picked {
            Reveal::Known(ids) => (ids.clone(), true),
            Reveal::Hidden => {
                let mut candidates = self.selector_ids(from);
                // プレイヤーの選択は1枚ずつ積む。候補があれば選ぶ。
                let n = match (count, by) {
                    (Reveal::Known(n), _) => *n,
                    (Reveal::Hidden, Picker::Player(_)) => 1,
                    (Reveal::Hidden, Picker::Random(_)) => {
                        self.note(ApproxKind::PickCount, at);
                        1
                    }
                    // 条件に合うものをすべて選ぶ。
                    (Reveal::Hidden, Picker::Effect(_)) => candidates.len(),
                };
                // 選んだ個体が手札から出る選択では、後で公開されると知識に載っている個体を、ほかに選べる個体があるうちは選ばない（選ぶと、その個体が公開の時点で手札に無くなる）。
                if self.prep.pick_avoids_pinned.contains(&at) && n < candidates.len() {
                    // 生成したトークンのように、`pinned` に無くても後で名指す個体がある。
                    // 選ぶと手札から出て後で名指せないので、`pinned` の個体より先に外す。
                    let unnamed: Vec<InstanceId> = candidates
                        .iter()
                        .copied()
                        .filter(|&id| !self.named_later(at, id))
                        .collect();
                    if unnamed.len() >= n {
                        candidates = unnamed;
                    }
                    let unspoken: Vec<InstanceId> = candidates
                        .iter()
                        .copied()
                        .filter(|id| !self.pinned.contains_key(id))
                        .collect();
                    if unspoken.len() >= n {
                        candidates = unspoken;
                    }
                }
                // 優先する試行では、今回の付与を追加しても登場時の公開の並びと先頭から一致する個体を優先する。
                // 優先しない試行では全体から選び、優先しないと届かない付与先にも届くようにする。
                // 優先する個体だけでは必要な枚数に足りなければ全体から選ぶ。
                if self.prefer_grant_targets {
                    let grant_ops = self
                        .shared
                        .grant_plan
                        .get_or_init(|| grant_plan(self.knowledge.events(), self.opp))
                        .picks
                        .get(&out)
                        .cloned();
                    if let Some(ops) = grant_ops
                        && n > 0
                        && n < candidates.len()
                    {
                        let plan = self
                            .shared
                            .grant_plan
                            .get()
                            .expect("the grant plan was initialized above");
                        let reserves = self.replay.reserves();
                        let preferred: Vec<InstanceId> = candidates
                            .iter()
                            .copied()
                            .filter(|&id| {
                                let Some(expected) = plan.played.get(&id) else {
                                    return false;
                                };
                                let Some(card) =
                                    reserves.iter().find_map(|r| r.get(id)).map(|(_, c)| c)
                                else {
                                    return false;
                                };
                                let current = card.granted();
                                let end = current.len() + ops.len();
                                expected.starts_with(current)
                                    && expected.len() >= end
                                    && expected[current.len()..end] == ops[..]
                            })
                            .collect();
                        if preferred.len() >= n {
                            candidates = preferred;
                        }
                    }
                }
                self.note(ApproxKind::HiddenPick, at);
                let mut ids = Vec::new();
                while ids.len() < n && !candidates.is_empty() {
                    let i = self.rng.below(candidates.len());
                    ids.push(candidates.swap_remove(i));
                }
                // 選べなければプレイできない選択が空の試行は、観測者が見たプレイと矛盾する。
                if required && ids.is_empty() {
                    self.mismatches += 1;
                }
                // 乱数・効果の選択と、複数枚のプレイヤーの選択は、すぐ次の隠れた移動が同じ個体を使う（`leave`）。
                self.last_pick = Some((at, out, from.clone(), ids.clone(), by));
                (ids, false)
            }
        };
        Event::Pick {
            from: from.clone(),
            count: ids.len(),
            by,
            out,
            picked: self.lat(ids, known),
            required,
        }
    }

    /// 種類がまとめて変わった。枚数を知らなくても、たどり直した手札とデッキの `from` がそのまま対象になる。
    fn transform_kind(
        &mut self,
        at: usize,
        seat: Seat,
        from: CardId,
        into: CardId,
        ids: &Reveal<Vec<(InstanceId, InstanceId)>>,
    ) -> Event {
        let (pairs, known) = match ids {
            Reveal::Known(pairs) => (pairs.clone(), true),
            Reveal::Hidden => {
                let hand: Vec<(InstanceId, CardId)> = self.replay.reserves()[seat.index()]
                    .hand
                    .iter()
                    .map(|c| (c.id, c.card()))
                    .collect();
                let deck: Vec<(InstanceId, CardId)> = self.replay.reserves()[seat.index()]
                    .deck
                    .iter()
                    .map(|c| (c.id, c.card()))
                    .collect();
                let assigned = self.origins.remove(&at).unwrap_or_default();
                let mut used: UnordSet<InstanceId> = UnordSet::new();
                let mut pairs: Vec<(InstanceId, InstanceId)> = Vec::new();
                for new_id in assigned {
                    let want_hand = !matches!(
                        self.prep.needed_other_info.get(&new_id),
                        Some(&(_, _, ReserveZone::Deck))
                    );
                    let cards = if want_hand { &hand } else { &deck };
                    let pick = cards
                        .iter()
                        .find(|&&(id, card)| !used.contains(&id) && card == from);
                    match pick {
                        Some(&(old, _)) => {
                            used.insert(old);
                            pairs.push((old, new_id));
                        }
                        None => self.mismatches += 1,
                    }
                }
                for (id, card) in hand.iter().chain(deck.iter()) {
                    if *card == from && !used.contains(id) {
                        used.insert(*id);
                        pairs.push((*id, self.fresh_id()));
                    }
                }
                (pairs, false)
            }
        };
        Event::TransformKind {
            seat,
            from,
            into,
            ids: self.lat(pairs, known),
        }
    }

    /// 手札・デッキで変身する枚数は公開されないので、たどり直した盤面で当て先を評価する。
    fn transform(
        &mut self,
        at: usize,
        selector: &Selector,
        from: &Reveal<Vec<InstanceId>>,
        into: &Reveal<CardId>,
        out: cardsim_core::GroupRef,
        ids: &Reveal<Vec<InstanceId>>,
    ) -> Event {
        if let (Reveal::Known(old), Reveal::Known(new), Reveal::Known(kind)) = (from, ids, into) {
            return Event::Transform {
                at: selector.clone(),
                from: self.lat(old.clone(), true),
                into: self.lat(*kind, true),
                out,
                ids: self.lat(new.clone(), true),
            };
        }
        let old = self.selector_ids(selector);
        let assigned = self.origins.remove(&at).unwrap_or_default();
        let (kind, into_known) = match into {
            Reveal::Known(kind) => (*kind, true),
            // 変身先が観測者に知られていない。割り当てた個体があれば、その種類を使う。
            Reveal::Hidden => {
                let kind = match assigned.first().and_then(|id| self.pinned.get(id).copied()) {
                    Some(kind) => kind,
                    None => self.deck_kinds[self.rng.below(self.deck_kinds.len())],
                };
                self.note(ApproxKind::Transform, at);
                (kind, false)
            }
        };
        // 後で公開される個体の種類がこの変身でしか作れないのに、元の手札の選択が空なら、その世界は知識と矛盾する（変身の出来事だけが残り、結果の個体がどこにも無い）。
        // 選べるカードを手札に置ける試行だけが、この出来事を埋められる。
        if into_known && old.is_empty() && self.transform_needs_a_card(at, kind) {
            self.mismatches += 1;
        }
        let mut new = Vec::with_capacity(old.len());
        for id in assigned {
            if new.len() < old.len() {
                new.push(id);
            } else {
                self.mismatches += 1;
            }
        }
        while new.len() < old.len() {
            new.push(self.fresh_id());
        }
        Event::Transform {
            at: selector.clone(),
            from: self.lat(old, false),
            into: self.lat(kind, into_known),
            out,
            ids: self.lat(new, false),
        }
    }

    /// この変身の結果が、後で公開される個体で、その種類がこの変身でしか作れないとき、変身の元の手札の選択（フィルタつき）が空では知識と矛盾するか。
    /// 同じ種類の変身がこの後にもあれば、そちらが結果を作るかもしれないので、この変身を当てにしない。
    fn transform_needs_a_card(&self, at: usize, kind: CardId) -> bool {
        self.prep.origin_entries.iter().any(|entry| {
            entry.kind == Some(kind)
                && entry.first > at
                && self
                    .required_source(entry.first, kind)
                    .is_some_and(|(transform, _, _)| transform == at)
        })
    }

    /// 後で公開される個体 `published` の種類 `kind` が、宣言したデッキに無く、ほかの効果も作らない（変身でしか作れない）とき、その変身の番号、変身の元の手札の選択の番号、その条件。
    fn required_source(&self, published: usize, kind: CardId) -> Option<(usize, usize, HandNeed)> {
        if !self.transform_only.contains(&kind) {
            return None;
        }
        let events = self.knowledge.events();
        let transform = events[..published]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, event)| {
                matches!(
                    event,
                    KnowledgeEvent::Transform {
                        into: Reveal::Known(into),
                        ..
                    } if *into == kind
                )
                .then_some(i)
            })?;
        let group = match events.get(transform)? {
            KnowledgeEvent::Transform { at: selector, .. } => selector_group(selector)?,
            _ => return None,
        };
        let pick = events[..transform]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, event)| {
                match event {
                    // 乱数の手札の選択は、隠れた引きで満たす。
                    KnowledgeEvent::Pick {
                        from:
                            Selector::Zone {
                                zone: ReserveZone::Hand,
                                filter,
                                ..
                            },
                        out,
                        picked: Reveal::Hidden,
                        ..
                    } if *out == group => Some((i, HandNeed::Filter((**filter).clone()))),
                    // プレイヤーの手札の選択も、隠れた引きで満たす。
                    KnowledgeEvent::Pick {
                        from:
                            Selector::Choice {
                                zone: ReserveZone::Hand,
                                filter,
                                ..
                            },
                        out,
                        picked: Reveal::Hidden,
                        ..
                    } if *out == group => Some((i, HandNeed::Choice(*filter))),
                    _ => None,
                }
            })?;
        Some((transform, pick.0, pick.1))
    }

    // ----- 仕上げ -----------------------------------------------------------

    fn finish(mut self, deck: Vec<CardId>) -> Result<Candidate, GenerateError> {
        let opp = self.opp;
        let reserve = &self.replay.reserves()[opp.index()];
        let mut hand = reserve.hand.clone();
        let mut deck_cards = reserve.deck.clone();
        // 山札は順の無い集まりなので、残りのカードの並びは混ぜない。
        // 手札とデッキの枚数は公開。たどり直しがずれたときは、領域の間とデッキの余りで合わせる。
        let (want_hand, want_deck) = {
            let p = &self.knowledge.board().players[opp.index()];
            (p.hand_len, p.deck_len)
        };
        if hand.len() != want_hand || deck_cards.len() != want_deck {
            self.approx.push(Approximation {
                kind: ApproxKind::SizeRepaired,
                at: self.knowledge.events().len(),
            });
            while hand.len() > want_hand {
                deck_cards.push(hand.pop().expect("a hand card"));
            }
            while hand.len() < want_hand && !deck_cards.is_empty() {
                hand.push(deck_cards.pop().expect("a deck card"));
            }
            deck_cards.truncate(want_deck);
            while deck_cards.len() < want_deck {
                let kind = self.deck_kinds[self.rng.below(self.deck_kinds.len())];
                let id = self.fresh_id();
                deck_cards.push(ReserveCard::new(id, kind));
            }
            while hand.len() < want_hand {
                let kind = self.deck_kinds[self.rng.below(self.deck_kinds.len())];
                let id = self.fresh_id();
                hand.push(ReserveCard::new(id, kind));
            }
        }
        // 消滅の枚数は公開の盤面の枚数の勘定から決まる。公開された分のほかは、デッキの種類で埋める。
        let want_banished = self.knowledge.board().players[opp.index()].banished_len;
        let mut banished = self.banished.clone();
        if banished.len() != want_banished {
            self.approx.push(Approximation {
                kind: ApproxKind::BanishedFilled,
                at: self.knowledge.events().len(),
            });
            banished.truncate(want_banished);
            while banished.len() < want_banished {
                banished.push(self.deck_kinds[self.rng.below(self.deck_kinds.len())]);
            }
        }
        let at = self.knowledge.events().len();
        let mut units = Vec::new();
        for u in &self.knowledge.board().players[opp.index()].board {
            // コピーは元の個体の手札の分を受け継ぐ。
            let source = if u.copy_source == InstanceId::NONE {
                u.id
            } else {
                u.copy_source
            };
            if source == InstanceId::HAND_COPY {
                // コピーした手札の個体は見えないので、手札の分を持たないものとする。
                self.approx.push(Approximation {
                    kind: ApproxKind::HandCopyState,
                    at,
                });
            }
            let private = self
                .unit_private
                .iter()
                .find(|(id, _)| *id == source)
                .map(|(_, p)| p.clone())
                .unwrap_or_else(|| default_private(self.db, u.card));
            units.push((
                u.id,
                after_board_loss(self.db, u.card, private, u.board_loss),
            ));
        }
        let next_id = self
            .next_synth
            .max(max_reserve_id(&hand, &deck_cards))
            .max(self.knowledge.board().next_free_id());
        let hidden = OpponentHidden {
            zones: Zones {
                hand,
                deck: deck_cards,
                banished,
            },
            units,
            // 有効化は観測者に見えない。相手の手番が来たら、候補の側で有効化して使える [rule:extra-pp.arm-hidden]。
            extra_pp_armed: false,
            next_id,
            next_hidden_id: self.prep.next_hidden,
        };
        let game = self.knowledge.board().assemble(
            self.observer,
            self.knowledge.own(),
            &hidden,
            self.seed,
        );
        let mut completed = Trace::new();
        for event in self.completed {
            completed.push(event);
        }
        let mut opponent_deck = deck;
        opponent_deck.sort_unstable();
        Ok(Candidate {
            game,
            hypothesis: Hypothesis {
                opponent_deck,
                completed,
            },
            approximations: self.approx,
        })
    }
}

fn max_reserve_id(hand: &[ReserveCard], deck: &[ReserveCard]) -> u32 {
    hand.iter()
        .chain(deck)
        .filter(|c| !c.id.is_hidden_alloc())
        .map(|c| c.id.0 + 1)
        .max()
        .unwrap_or(0)
}

/// 手札のカード `card` が場に出たときのユニットの隠れた欄。
fn private_of(db: &CardDb, card: &ReserveCard) -> UnitPrivate {
    let def = db.get(card.card());
    UnitPrivate {
        fused_kinds: card.fused_kinds() as u8,
        held: card.state().held & Held::of(def),
    }
}

/// 手札を経ずに場に出たユニットの隠れた欄。
fn default_private(db: &CardDb, card: CardId) -> UnitPrivate {
    UnitPrivate {
        fused_kinds: 0,
        held: Held::of(db.get(card)),
    }
}

/// 場に出たときの隠れた欄に、場で受けた公開の喪失を当てる。
fn after_board_loss(
    db: &CardDb,
    card: CardId,
    mut private: UnitPrivate,
    loss: BoardLoss,
) -> UnitPrivate {
    match loss {
        BoardLoss::None => {}
        BoardLoss::LastWords => {
            private.held = private.held.without(Held::of_last_words(db, card));
        }
        BoardLoss::All => {
            private.held = Held::NONE;
        }
    }
    private
}

/// 知識の出来事が名指す個体のID。
fn named_ids(event: &KnowledgeEvent, out: &mut impl Extend<InstanceId>) {
    fn ids(r: &Reveal<Vec<InstanceId>>, out: &mut impl Extend<InstanceId>) {
        if let Reveal::Known(v) = r {
            out.extend(v.iter().copied());
        }
    }
    match event {
        KnowledgeEvent::Enter { cards, source, .. } => {
            ids(cards, out);
            if let KnowledgeSource::CopyOf { of, .. } = source {
                ids(of, out);
            }
        }
        KnowledgeEvent::Leave { cards, .. } | KnowledgeEvent::Gathered { cards, .. } => {
            ids(cards, out);
        }
        KnowledgeEvent::Pick { picked, .. } => ids(picked, out),
        KnowledgeEvent::Burned { card, .. } => {
            if let Reveal::Known(id) = card {
                out.extend([*id]);
            }
        }
        KnowledgeEvent::Rekey { from, .. } => {
            if let Reveal::Known(id) = from {
                out.extend([*id]);
            }
        }
        KnowledgeEvent::TransformKind { ids: new, .. } => {
            if let Reveal::Known(pairs) = new {
                out.extend(pairs.iter().flat_map(|&(old, new)| [old, new]));
            }
        }
        KnowledgeEvent::Transform { from, ids: new, .. } => {
            ids(from, out);
            ids(new, out);
        }
        KnowledgeEvent::HandGroupQueued {
            snapshot, subject, ..
        } => {
            if let Reveal::Known(list) = snapshot {
                out.extend(list.iter().map(|(id, _)| *id));
            }
            out.extend(subject.iter().copied());
        }
        KnowledgeEvent::Mutate { .. }
        | KnowledgeEvent::DrawMissed { .. }
        | KnowledgeEvent::HandGroupResolved { .. }
        | KnowledgeEvent::HiddenOptions { .. }
        | KnowledgeEvent::Random { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::{
        Ability, CardDef, CardFilter, CardKind, ChoiceFilter, Effect, Tribes, Trigger,
    };

    /// 手札のカードは選択と同じ手札のコスト、デッキから置くカードはデッキのコストで見る。
    #[test]
    fn a_required_hand_uses_the_cost_of_the_zone() {
        let mut db = CardDb::new();
        let id = CardId::new(90);
        db.insert(CardDef {
            id,
            kind: CardKind::Follower,
            cost: 5,
            ..Default::default()
        });
        let mut card = ReserveCard::new(InstanceId(1), id);
        card.state_mut().cost = cardsim_core::Timed::settled(0);
        card.state_mut().deck_cost_add = -3;
        let filter = HandNeed::Filter(CardFilter {
            kind: Some(CardKind::Follower),
            max_cost: Some(2),
            ..CardFilter::ANY
        });
        assert!(!filter.matches_hand(&db, &card));
        assert!(filter.matches_deck(&db, &card));
        let choice = HandNeed::Choice(ChoiceFilter::AllyHandFollowerOfTribe {
            tribe: Tribes::NONE,
            max_cost: Some(2),
        });
        assert!(!choice.matches_hand(&db, &card));
        assert!(choice.matches_deck(&db, &card));
    }

    /// 「その後、」に続くXの条件からも、変身に必要な起点の数を求める [rule:resolve.afterwards]。
    #[test]
    fn a_spellboost_count_after_afterwards_is_the_required_firings() {
        let effect = Effect::Afterwards(Box::new(Effect::If(
            cardsim_core::Cond::XRaisedAtLeast(5),
            Box::new(Effect::TransformThis(CardId::new(91))),
        )));
        assert_eq!(required_firings(&effect), 5);
        // 条件を判定する前にXが1増えるので、5回目の起点で変身する。
        let raising = Effect::Seq(vec![Effect::RaiseX(1), effect]);
        assert_eq!(required_firings(&raising), 5);
    }

    /// 複数枚を選ぶ選択は、同じまとまりの `Pick` が続く。まとまりの最後の次の移動で出るなら、先の `Pick` も避ける。
    #[test]
    fn a_pick_that_leaves_after_another_pick_is_avoided() {
        let group = cardsim_core::GroupRef::public(1);
        let pick = || KnowledgeEvent::Pick {
            from: Selector::Choice {
                seat: Seat::Second,
                zone: ReserveZone::Hand,
                filter: cardsim_core::ChoiceFilter::AllyHandCard,
                exclude: Vec::new(),
            },
            by: Picker::Player(Seat::Second),
            out: group,
            picked: Reveal::Hidden,
            count: Reveal::Hidden,
            required: false,
        };
        let events = vec![
            pick(),
            pick(),
            KnowledgeEvent::Leave {
                seat: Seat::Second,
                to: LeaveTo::Cemetery,
                from: ReserveZone::Hand,
                played: None,
                cards: Reveal::Hidden,
                kinds: Reveal::Hidden,
                len: 2,
            },
        ];
        let avoid = pick_avoidance(&events);
        assert!(avoid.contains(&0), "{avoid:?}");
        assert!(avoid.contains(&1), "{avoid:?}");
        let events = vec![
            pick(),
            pick(),
            KnowledgeEvent::Enter {
                group: cardsim_core::GroupRef::public(2),
                seat: Seat::Second,
                zone: ReserveZone::Deck,
                at: Some(0),
                source: KnowledgeSource::Moved {
                    from: ReserveZone::Hand,
                },
                cards: Reveal::Hidden,
                len: 2,
            },
        ];
        let avoid = pick_avoidance(&events);
        assert!(avoid.contains(&0), "{avoid:?}");
        assert!(avoid.contains(&1), "{avoid:?}");
    }

    #[test]
    fn the_first_naming_event_of_an_individual_is_kept() {
        let id = InstanceId(5);
        let rekey = KnowledgeEvent::Rekey {
            from: Reveal::Known(id),
            to: InstanceId(6),
        };
        let hidden = KnowledgeEvent::Rekey {
            from: Reveal::Hidden,
            to: InstanceId(7),
        };
        let first = first_named(&[hidden.clone(), rekey.clone(), rekey]);
        assert_eq!(first.get(&id), Some(&1));
        assert_eq!(first.get(&InstanceId(8)), None);
    }

    #[test]
    fn the_sources_of_a_hidden_transform_are_ordered_by_card_id() {
        let into = CardId::new(90);
        let mut db = CardDb::new();
        for id in [CardId::new(30), CardId::new(10), CardId::new(20)] {
            db.insert(CardDef {
                id,
                abilities: vec![Ability::new(Trigger::Fanfare, Effect::TransformThis(into))],
                ..Default::default()
            });
        }
        assert_eq!(
            self_transforms(&db),
            vec![
                (CardId::new(10), into),
                (CardId::new(20), into),
                (CardId::new(30), into),
            ]
        );
    }

    /// 枠の種類の制約に適合しない個体は割り当てられない。
    #[test]
    fn an_individual_does_not_enter_a_slot_of_another_kind() {
        let entry = OriginEntry {
            id: InstanceId(1),
            first: 5,
            kind: Some(CardId::new(10)),
            left: 5,
        };
        let slots = [OriginSlot {
            event: 1,
            allowed: Some(BTreeSet::from([CardId::new(20)])),
            capacity: 1,
            hand_group: false,
            source_kind: None,
        }];
        let deck = [CardId::new(30)];
        let mut rng = Rng::new(1);
        assert!(match_origins(&[entry], &slots, &deck, &[], &mut rng, false, false).is_none());
    }

    /// 種類が適合する枠でも、個体の初出より後の出来事には割り当てられない。
    #[test]
    fn an_individual_enters_a_slot_before_it_is_named() {
        let entry = OriginEntry {
            id: InstanceId(1),
            first: 5,
            kind: Some(CardId::new(10)),
            left: 5,
        };
        let slots = [OriginSlot {
            event: 1,
            allowed: Some(BTreeSet::from([CardId::new(10)])),
            capacity: 1,
            hand_group: false,
            source_kind: None,
        }];
        let mut rng = Rng::new(1);
        let matched = match_origins(
            core::slice::from_ref(&entry),
            &slots,
            &[],
            &[],
            &mut rng,
            false,
            false,
        )
        .expect("the slot takes the individual");
        assert!(matches!(matched[0], MatchedOrigin::Slot(0)));
        let later_slots = [OriginSlot {
            event: 6,
            ..slots[0].clone()
        }];
        let mut rng = Rng::new(1);
        assert!(
            match_origins(
                core::slice::from_ref(&entry),
                &later_slots,
                &[],
                &[],
                &mut rng,
                false,
                false,
            )
            .is_none(),
            "the slot after the first naming does not take the individual"
        );
    }

    /// 種類が同じなら、推測した初期個体と後で名前が付く個体を統合できる。
    #[test]
    fn a_named_individual_can_take_the_soft_initial_card_of_its_kind() {
        let entry = OriginEntry {
            id: InstanceId(1),
            first: 5,
            kind: Some(CardId::new(10)),
            left: 5,
        };
        let soft = [SoftUnit {
            id: InstanceId(7),
            kind: CardId::new(10),
            present: 3,
        }];
        let mut rng = Rng::new(1);
        let matched = match_origins(&[entry], &[], &[], &soft, &mut rng, false, false)
            .expect("the soft card takes the individual");
        assert!(matches!(
            matched[0],
            MatchedOrigin::SoftInitial(InstanceId(7))
        ));
    }

    /// 種類を推測した時点ですでに手札かデッキを離れていた個体とは統合できない。
    #[test]
    fn a_named_individual_that_left_first_does_not_take_the_soft_initial_card() {
        let entry = OriginEntry {
            id: InstanceId(1),
            first: 5,
            kind: Some(CardId::new(10)),
            left: 5,
        };
        let soft = [SoftUnit {
            id: InstanceId(7),
            kind: CardId::new(10),
            present: 8,
        }];
        let mut rng = Rng::new(1);
        assert!(match_origins(&[entry], &[], &[], &soft, &mut rng, false, false).is_none());
    }

    /// 見えずに出る個体は、後で公開される個体を、ほかに選べる個体があるうちは選ばない。
    #[test]
    fn a_hidden_leave_does_not_take_a_card_revealed_later() {
        let candidates = vec![
            (InstanceId(1), CardId::new(10)),
            (InstanceId(2), CardId::new(20)),
            (InstanceId(3), CardId::new(30)),
            (InstanceId(4), CardId::new(40)),
        ];
        let pinned = BTreeMap::from([(InstanceId(1), CardId::new(22))]);
        let named: UnordSet<InstanceId> = [InstanceId(2)].into_iter().collect();
        let needed_pool = vec![(0, InstanceId(3))];
        let avoided = |id: InstanceId| avoided_ids(&pinned, &named, &needed_pool, id);
        assert_eq!(
            unrevealed_candidates(&candidates, 1, avoided),
            vec![(InstanceId(4), CardId::new(40))]
        );
    }

    /// 外すと選ぶ数に足りないときは、全部の候補を残す。後で公開された種類に適合する個体を、種類で選ぶ前に落とさない。
    #[test]
    fn a_hidden_leave_short_of_other_cards_keeps_every_candidate() {
        let candidates = vec![
            (InstanceId(1), CardId::new(10)),
            (InstanceId(2), CardId::new(20)),
            (InstanceId(3), CardId::new(30)),
            (InstanceId(4), CardId::new(40)),
        ];
        let pinned = BTreeMap::from([
            (InstanceId(1), CardId::new(22)),
            (InstanceId(2), CardId::new(22)),
        ]);
        let named: UnordSet<InstanceId> = UnordSet::new();
        let needed_pool: Vec<(usize, InstanceId)> = Vec::new();
        let avoided = |id: InstanceId| avoided_ids(&pinned, &named, &needed_pool, id);
        assert_eq!(unrevealed_candidates(&candidates, 3, avoided), candidates);
    }
}
