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
    AbilityHome, BoardLoss, CardDb, CardId, EnterSource, Event, Game, HandOrigin, Held, InstanceId,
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
        HandOrigin::CardPlayed => played_actor_before(events, at, seat),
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

/// 知識と事前分布と seed から候補を作る。同じ入力なら同じ候補を返す。
pub fn generate(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &dyn DeckPrior,
    seed: u64,
) -> Result<Candidate, GenerateError> {
    // 払ったPPと場に出たユニットの画面に出る値は、観測者が見た値。合わない試行は捨てて引き直す。
    // 捨てた試行は、返す候補の `Retried` に数を書く。
    let mut best: Option<(usize, Candidate)> = None;
    let shared = Shared::default();
    for attempt in 0..ATTEMPTS {
        let mixed = seed ^ (attempt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        // 合わない値の数が今の最良に並んだ試行は、最良を入れ替えない。途中で止めても結果は変わらない。
        let limit = best.as_ref().map_or(usize::MAX, |(m, _)| *m);
        let Some((mismatches, mut candidate)) =
            Gen::new(db, knowledge, &shared, mixed, seed).run(prior, limit)?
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

/// 試行をまたいで変わらない値。使うときまで作らない。
#[derive(Default)]
struct Shared {
    /// 手札で自身を変身させるカードと、その変身先。
    self_transforms: core::cell::OnceCell<Vec<(CardId, CardId)>>,
    /// 個体ごとに、最初に名指した知識の出来事の番号。
    first_named: core::cell::OnceCell<UnordMap<InstanceId, usize>>,
    /// 選んだ個体が手札から出る隠れた選択の番号。
    pick_avoids_pinned: core::cell::OnceCell<UnordSet<usize>>,
    /// 後で公開される個体の種類のうち、効果が作るものと変身で作るもの。
    created_and_transformed: core::cell::OnceCell<(BTreeSet<CardId>, BTreeSet<CardId>)>,
}

/// `plan_transforms` が積んだ、後で公開される変身の結果の由来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlannedTransform {
    /// 公開の変身（変身先が見える）の結果。
    Public,
    /// 見えずに変身した結果（手札で自身を変身させるカードの変身先を推測した）。
    Hidden,
}

impl PlannedTransform {
    /// `self` の変身が、`planned` の当て先を取ってよいか。見えずに変身した結果は、見えずに変身した結果のための当て先だけを取る。
    /// 公開の変身はどちらも取れる。
    fn can_use(self, planned: Self) -> bool {
        self == Self::Public || planned == Self::Hidden
    }
}

struct Gen<'a> {
    db: &'a CardDb,
    knowledge: &'a PlayerKnowledge,
    shared: &'a Shared,
    observer: Seat,
    opp: Seat,
    /// 候補を作るための乱数。対局の乱数とは別に持ち、候補を作っても対局の乱数は進めない。
    rng: Rng,
    seed: u64,
    /// 払ったPPか場に出た値が、プレイした個体の状態と合わなかった回数。
    mismatches: usize,
    replay: Replay<'a>,
    completed: Vec<Event>,
    approx: Vec<Approximation>,
    /// 相手の初期のデッキの個体のID（初期リストの並び）。
    pool: Vec<InstanceId>,
    /// 見えずに作られた初期の手札の枚数。
    hidden_initial_hand: usize,
    /// 公開された種類（初期の個体と、非公開で作られた個体）。
    pinned: BTreeMap<InstanceId, CardId>,
    /// 割り当てた、初期の個体のカードの種類。
    kind_of: BTreeMap<InstanceId, CardId>,
    /// 公開されるまでに引かれていなければならない初期の個体（公開の出来事の番号, ID）。番号の昇順。
    needed_pool: Vec<(usize, InstanceId)>,
    /// 推測で結び付けた公開の種類を持つ個体（見えずに出たカード・コピー元・融合の対象）。
    soft_pins: Vec<InstanceId>,
    /// 観測者が相手のカードをコピーした出来事の番号と、コピーしたカードの種類。
    copy_kinds: UnordMap<usize, CardId>,
    /// 直前のコピーの出来事の番号と、同じ効果でコピー元にした個体。
    last_copy: Option<(usize, Vec<InstanceId>)>,
    /// 見えずに作られた初期の手札に当たる、公開される個体。
    hand_pins: Vec<InstanceId>,
    /// 公開されるまでに作られていなければならない、初期のリストにない個体。
    needed_other: Vec<(usize, InstanceId)>,
    /// マリガンで戻る位置に引く、隠れた引きの出来事の番号。公開される個体は引けない。
    protected_draws: UnordSet<usize>,
    /// 知識の出来事が、初期リストの宣言のほかに名指す個体。入れ替えの相手にしない。
    named: UnordSet<InstanceId>,
    /// マリガンで戻る手札の位置。そこに引くカードは、公開される個体にしない。
    returned_positions: UnordSet<(Seat, usize)>,
    /// 席ごとの、マリガンで手札を戻す最後の出来事の番号。これより前の引きだけが、戻る位置に当たりうる。
    mulligan_end: [usize; 2],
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
    /// 隠れた選択のうち、選んだ個体が手札から出る（変身するか、すぐ次に手札を離れる）もの。
    /// 後で公開される個体を、ほかに選べる個体があるうちは選ばない。
    pick_avoids_pinned: UnordSet<usize>,
    /// 宣言したデッキに無く、変身でしか作れない種類。後で公開される個体が変身の結果でなければならない条件に使う。
    transform_only: BTreeSet<CardId>,
    /// 変身の元の手札の選択に要る条件（選択の番号、条件）。隠れた引きは、その番号までに、適合するカードを1枚手札に置く。
    required_hand: Vec<(usize, HandNeed)>,
    /// 変身してできたと見た、後で公開される個体（公開の出来事の番号、ID、種類、由来）。
    transformed: Vec<(usize, InstanceId, CardId, PlannedTransform)>,
    /// 相手の持ち主だけが知る変身に次に振る個体のID。
    next_hidden: u32,
    /// 相手の持ち主だけが知る出来事のまとまりの次の番号。
    next_private_group: u32,
    /// 隠れて引く枚数（出来事の番号, 1枚）。
    slots: Vec<(usize, Option<cardsim_core::CardFilter>)>,
    slot_cursor: usize,
    /// デッキのカードの種類（非公開で加えたカードの種類の候補）。
    deck_kinds: Vec<CardId>,
    next_synth: u32,
    hand_initial_kinds: Vec<CardId>,
    played: UnordMap<InstanceId, ReserveCard>,
    unit_private: Vec<(InstanceId, UnitPrivate)>,
    last_hand_banished: Vec<CardId>,
    banished: Vec<CardId>,
    /// 「それ」のまとまり（`Gathered` の番号ごとの個体）。結果を隠す選択肢の段は番号でまとまりを名指す。
    gathered: UnordMap<cardsim_core::GroupRef, Vec<InstanceId>>,
}

/// 手札で自身を変身させるカードと、その変身先。
fn self_transforms(db: &CardDb) -> Vec<(CardId, CardId)> {
    fn walk(card: CardId, effect: &cardsim_core::Effect, out: &mut Vec<(CardId, CardId)>) {
        if let cardsim_core::Effect::TransformInHand(into) = effect {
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
    matches!(effect, cardsim_core::Effect::TransformInHand(target) if *target == into)
        || effect
            .nested()
            .into_iter()
            .any(|e| transforms_into(e, into))
}

/// 手札で働く能力が効くまでに要る起点の数。【スペルブースト時】の回数の条件は、その回数。
fn required_firings(effect: &cardsim_core::Effect) -> u32 {
    match effect {
        cardsim_core::Effect::If(cardsim_core::Cond::SpellboostsAtLeast(n), _) => u32::from(*n),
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
                let def = db.get(card.card);
                filter.matches_at(def, card.cost(def))
            }
            HandNeed::Choice(filter) => filter.matches_reserve_card(db, card),
        }
    }

    /// デッキにあって、これから手札に置くカードが条件に合うか。デッキのコストで見る。
    fn matches_deck(&self, db: &CardDb, card: &ReserveCard) -> bool {
        match self {
            HandNeed::Filter(filter) => {
                let def = db.get(card.card);
                filter.matches_at(def, cardsim_core::state::deck_card_cost(card, def))
            }
            // コストを見る選択だけ、デッキのコストで見る。ほかは同じ判定。
            HandNeed::Choice(cardsim_core::ChoiceFilter::AllyHandFollowerOfTribe {
                tribe,
                max_cost,
            }) => {
                let def = db.get(card.card);
                def.kind == cardsim_core::CardKind::Follower
                    && def.tribes.matches(*tribe)
                    && max_cost
                        .is_none_or(|max| cardsim_core::state::deck_card_cost(card, def) <= max)
            }
            HandNeed::Choice(filter) => filter.matches_reserve_card(db, card),
        }
    }
}

/// 効果が作るカードの種類と、変身で作るカードの種類。`wanted` の種類だけを集める。
fn created_and_transformed(
    db: &CardDb,
    wanted: &BTreeSet<CardId>,
) -> (BTreeSet<CardId>, BTreeSet<CardId>) {
    fn walk(
        effect: &cardsim_core::Effect,
        wanted: &BTreeSet<CardId>,
        created: &mut BTreeSet<CardId>,
        transformed: &mut BTreeSet<CardId>,
    ) {
        let add = |set: &mut BTreeSet<CardId>, kind: CardId| {
            if wanted.contains(&kind) {
                set.insert(kind);
            }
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
            cardsim_core::Effect::TransformInHand(into)
            | cardsim_core::Effect::Transform(_, into)
            | cardsim_core::Effect::TransformHandAndDeck { into, .. } => add(transformed, *into),
            _ => {}
        }
        for inner in effect.nested() {
            walk(inner, wanted, created, transformed);
        }
    }
    let mut created = BTreeSet::new();
    let mut transformed = BTreeSet::new();
    for def in db.iter() {
        for ability in &def.abilities {
            walk(&ability.effect, wanted, &mut created, &mut transformed);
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

/// 隠れた生成・コピーが `new_ids` で取る、後で公開される個体。生成がその個体を作るのに、変身の当て先に取られると、公開の時点で手札に無くなる。
/// 生成の枠ごとに、変身の当て先にできない個体とできる個体のうち（公開、ID）の早い方を取る。貪欲なので、作れない並びが残る。
/// 変身の枠は元が空なら個体を作らず、それを計画の時点で決められないので、割り当てとしては解いていない。
fn reserved_for_generations(
    events: &[KnowledgeEvent],
    needed_other: &[(usize, InstanceId)],
    pinned: &BTreeMap<InstanceId, CardId>,
    first: &UnordMap<InstanceId, usize>,
    sources: &[(CardId, CardId)],
    opp: Seat,
    initial_hand: usize,
) -> UnordSet<InstanceId> {
    let mut pool: Vec<(usize, InstanceId)> = Vec::new();
    // 生成が作る個体（変身の当て先にできない個体）の数。生成の枠は、この分だけ先に埋まる。
    let mut ineligible: Vec<(usize, InstanceId)> = Vec::new();
    for (index, &(published, to)) in needed_other.iter().enumerate() {
        if index < initial_hand {
            // 初期の手札の個体は、初期の手札の出来事が作る。
            continue;
        }
        let into = pinned[&to];
        let by_public = events[..published].iter().enumerate().any(|(at, event)| {
            matches!(event, KnowledgeEvent::Transform { into: Reveal::Known(kind), .. } if *kind == into)
                && first.get(&to).is_none_or(|&named| named > at)
        });
        if by_public || sources.iter().any(|(_, target)| *target == into) {
            // 公開の変身・手札で自身を変身させるカードが作る。生成の枠は使わない。
            continue;
        }
        // 変身の当て先になれるのは、公開までの最後の隠れた生成・コピーより後に隠れた変身がある個体だけ（`plan_transforms` の条件と同じ）。
        // そうでない個体は生成が作る。
        let last_hidden = events[..published].iter().rposition(|event| {
            matches!(
                event,
                KnowledgeEvent::Transform {
                    into: Reveal::Hidden,
                    ids: Reveal::Hidden,
                    ..
                }
            )
        });
        let last_generated = events[..published].iter().rposition(|event| {
            matches!(
                event,
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    source: KnowledgeSource::Generated { .. } | KnowledgeSource::CopyOf { .. },
                    cards: Reveal::Hidden,
                    ..
                } if *seat == opp
            )
        });
        if last_hidden.is_some_and(|at| last_generated.is_none_or(|generated| at > generated)) {
            pool.push((published, to));
        } else {
            ineligible.push((published, to));
        }
    }
    pool.sort();
    ineligible.sort();
    // 生成の `new_ids` は、その時点の `needed_other` の先頭（公開が生成より後）から取る。
    // 生成より前の変身に当てられる個体も、生成の方が先に取れば生成の分として予約する。
    // 変身の当て先にできない個体は、そのまま生成の枠を埋める。
    let mut reserved = UnordSet::new();
    for (at, event) in events.iter().enumerate() {
        let len = match event {
            KnowledgeEvent::Enter {
                seat,
                zone: ReserveZone::Hand,
                source: KnowledgeSource::Generated { .. } | KnowledgeSource::CopyOf { .. },
                cards: Reveal::Hidden,
                len,
                ..
            } if *seat == opp => *len,
            _ => continue,
        };
        for _ in 0..len {
            let ineligible_next = ineligible.iter().position(|&(deadline, _)| deadline > at);
            let pool_next = pool.iter().position(|&(deadline, _)| deadline > at);
            match (ineligible_next, pool_next) {
                (Some(i), Some(p)) if ineligible[i] < pool[p] => {
                    ineligible.remove(i);
                }
                (_, Some(p)) => {
                    reserved.insert(pool.remove(p).1);
                }
                (Some(i), None) => {
                    ineligible.remove(i);
                }
                (None, None) => break,
            }
        }
    }
    reserved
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

impl<'a> Gen<'a> {
    fn new(
        db: &'a CardDb,
        knowledge: &'a PlayerKnowledge,
        shared: &'a Shared,
        mixed: u64,
        seed: u64,
    ) -> Self {
        let observer = knowledge.seat();
        Self {
            db,
            knowledge,
            shared,
            observer,
            opp: observer.other(),
            rng: Rng::new(mixed ^ 0xA5A5_5A5A_1234_8765),
            mismatches: 0,
            seed,
            replay: Replay::new(db, &[]),
            completed: Vec::new(),
            approx: Vec::new(),
            pool: Vec::new(),
            hidden_initial_hand: 0,
            pinned: BTreeMap::new(),
            kind_of: BTreeMap::new(),
            needed_pool: Vec::new(),
            needed_other: Vec::new(),
            hand_pins: Vec::new(),
            soft_pins: Vec::new(),
            copy_kinds: UnordMap::new(),
            last_copy: None,
            keep_in_deck: Vec::new(),
            returned_positions: UnordSet::new(),
            protected_draws: UnordSet::new(),
            named: UnordSet::new(),
            mulligan_end: [0; 2],
            virtual_leaves: BTreeMap::new(),
            last_pick: None,
            pick_avoids_pinned: UnordSet::new(),
            transform_only: BTreeSet::new(),
            required_hand: Vec::new(),
            transformed: Vec::new(),
            next_hidden: InstanceId::hidden_base(observer.other()),
            next_private_group: 0,
            slots: Vec::new(),
            slot_cursor: 0,
            deck_kinds: Vec::new(),
            next_synth: 0,
            hand_initial_kinds: Vec::new(),
            played: UnordMap::new(),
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
        self.analyze();
        // 見えた初期の個体の種類を含む相手のデッキを引く。
        // 見えずに作られた初期の手札には、公開の時点までに作られていなければならない個体が当たる。
        let hand_pins: Vec<InstanceId> = self
            .needed_other
            .iter()
            .map(|&(_, id)| id)
            .take(self.hidden_initial_hand)
            .collect();
        let seen: CardCounts = count_cards(
            self.pinned
                .iter()
                .filter(|(id, _)| self.pool.contains(id) || hand_pins.contains(id))
                .map(|(_, &kind)| kind),
        );
        self.hand_pins = hand_pins;
        let deck = match prior.sample(&seen, &mut self.rng) {
            Some(deck) => deck,
            None => {
                // 推測で結び付けた種類（見えずに出たカード・コピー）を外して、もう一度引く。
                let hand_pins = self.hand_pins.clone();
                for id in &self.soft_pins {
                    if !hand_pins.contains(id) {
                        self.pinned.remove(id);
                        self.needed_pool.retain(|&(_, n)| n != *id);
                        self.keep_in_deck.retain(|&(_, n)| n != *id);
                    }
                }
                let seen: CardCounts = count_cards(
                    self.pinned
                        .iter()
                        .filter(|(id, _)| self.pool.contains(id) || hand_pins.contains(id))
                        .map(|(_, &kind)| kind),
                );
                prior
                    .sample(&seen, &mut self.rng)
                    .ok_or(GenerateError::PriorExhausted)?
            }
        };
        let total = self.pool.len() + self.hidden_initial_hand;
        if deck.len() != total {
            return Err(GenerateError::Invariant(
                "the sampled deck does not match the number of initial individuals",
            ));
        }
        self.assign(&deck);
        self.deck_kinds = deck.clone();
        self.plan_transform_only();
        self.plan_required_hand();
        let events = self.knowledge.events();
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
                } => Some((*owner, *group, *n, options.clone())),
                _ => None,
            };
            self.completed.push(event);
            if let Some((group, public)) = fires {
                self.fire_hand_group(at, group, public);
            }
            if let Some((owner, group, n, options)) = hidden {
                self.fire_hidden_options(at, owner, group, n, &options);
            }
            if self.mismatches >= limit {
                return Ok(None);
            }
        }
        let mismatches = self.mismatches;
        Ok(Some((mismatches, self.finish(deck)?)))
    }

    // ----- 前の準備 -------------------------------------------------------

    /// 知識の出来事を前から調べて、初期の個体・公開される個体・隠れて引く枚数を集める。
    fn analyze(&mut self) {
        let events = self.knowledge.events();
        let opp = self.opp;
        // 出来事が名指す個体のIDの最大。
        let mut max_id = 0u32;
        let mut max_hidden = self.next_hidden;
        let mut see = |id: InstanceId| match id.hidden_owner() {
            None => max_id = max_id.max(id.0 + 1),
            Some(owner) if owner == opp => max_hidden = max_hidden.max(id.0 + 1),
            Some(_) => {}
        };
        let mut defined: UnordMap<InstanceId, usize> = UnordMap::new();
        let mut hand_count = [0usize; 2];
        let mut hand_before: Vec<[usize; 2]> = Vec::with_capacity(events.len());
        for (at, event) in events.iter().enumerate() {
            hand_before.push(hand_count);
            match event {
                KnowledgeEvent::Leave {
                    seat,
                    from: ReserveZone::Hand,
                    len,
                    ..
                } => hand_count[seat.index()] = hand_count[seat.index()].saturating_sub(*len),
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    at: pos,
                    len,
                    ..
                } => {
                    if *pos < hand_count[seat.index()] {
                        // 手札の埋まっている位置に入れる出来事（マリガン）：そこにあったカードはデッキに戻る。
                        self.returned_positions.insert((*seat, *pos));
                        self.mulligan_end[seat.index()] = at;
                    } else {
                        hand_count[seat.index()] += len;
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
                            self.pool.extend(ids.iter().copied());
                        }
                    } else if *seat == opp {
                        match source {
                            KnowledgeSource::Drawn { filter } => {
                                self.slots
                                    .extend(core::iter::repeat_n((at, filter.clone()), *len));
                            }
                            KnowledgeSource::Initial { .. } => self.hidden_initial_hand += len,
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
        for (at, event) in events.iter().enumerate() {
            if let KnowledgeEvent::Enter {
                seat,
                at: pos,
                source: KnowledgeSource::Drawn { .. },
                cards: Reveal::Hidden,
                len,
                ..
            } = event
                && *seat == opp
                && at < self.mulligan_end[seat.index()]
                && (0..*len).any(|i| {
                    self.returned_positions.contains(&(*seat, *pos + i))
                        && *pos + i >= hand_before[at][seat.index()]
                })
            {
                self.protected_draws.insert(at);
            }
        }
        // 公開された個体の領域の手がかり：選んだ個体として名指しされた相手の個体は、その時点で手札にあった。
        for (at, event) in events.iter().enumerate() {
            let KnowledgeEvent::Pick {
                picked: Reveal::Known(picked),
                ..
            } = event
            else {
                continue;
            };
            for &id in picked {
                if self.pool.contains(&id) && !self.needed_pool.iter().any(|&(_, n)| n == id) {
                    self.needed_pool.push((at, id));
                }
            }
        }
        for p in &self.knowledge.board().players {
            p.board.iter().for_each(|u| see(u.id));
            p.leader_area.crests.iter().for_each(|c| see(c.id));
        }
        if let Some(pending) = &self.knowledge.board().pending
            && let cardsim_core::Activation::Play { card, .. } = &pending.activation
        {
            see(card.id);
        }
        for c in self
            .knowledge
            .own()
            .hand
            .iter()
            .chain(self.knowledge.own().deck.iter())
        {
            see(c.id);
        }
        self.next_synth = max_id;
        self.next_hidden = max_hidden;
        for event in events {
            if !matches!(
                event,
                KnowledgeEvent::Enter {
                    source: KnowledgeSource::Initial { .. },
                    ..
                }
            ) {
                named_ids(event, &mut self.named);
            }
        }
        // 公開された種類を集める。
        let mut leave_kinds: UnordMap<InstanceId, CardId> = UnordMap::new();
        let mut leave_at: UnordMap<InstanceId, usize> = UnordMap::new();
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
                        let deadline = self.discount_deadline(at, kind, played.as_ref());
                        self.pin(id, kind, at, deadline, *from, &defined);
                    }
                }
                Reveal::Hidden => {
                    // 見えずに場に出た相手のカード。相手の個体の1つに結び付ける。
                    if *seat == opp {
                        self.virtual_pending(at, kinds);
                    }
                }
            }
        }
        self.plan_transforms();
        self.plan_public_kinds(&leave_kinds, &leave_at);
        self.pick_avoids_pinned = self
            .shared
            .pick_avoids_pinned
            .get_or_init(|| pick_avoidance(events))
            .clone();
        self.needed_pool.sort();
        self.needed_other.sort();
    }

    /// 宣言したデッキに無く、ほかの効果が作らず、変身でしか作れない種類を集める。
    /// 後で公開された個体の種類がこれなら、その個体は隠れた変身の結果でなければならない。
    fn plan_transform_only(&mut self) {
        // 後で公開される個体の種類のうち、この試行のデッキに無いものだけを調べる。無ければ、効果の走査をしない（たいていの試行はここで戻る）。
        let all: BTreeSet<CardId> = self.pinned.values().copied().collect();
        let wanted: BTreeSet<CardId> = all
            .iter()
            .copied()
            .filter(|kind| !self.deck_kinds.contains(kind))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (created, transformed) = self
            .shared
            .created_and_transformed
            .get_or_init(|| created_and_transformed(self.db, &all));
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
        for &(published, _, kind, _) in &self.transformed {
            if let Some((_, pick, filter)) = self.required_source(published, kind) {
                required.push((pick, filter));
            }
        }
        required.sort_by_key(|(pick, _)| *pick);
        required.dedup_by_key(|(pick, _)| *pick);
        self.required_hand = required;
    }

    /// 登場の記録の無い公開された個体のうち、変身でできる種類のものを結び付ける。
    /// 結び付けないと、初期の手札の個体に当たり、変身先のトークンを初期のデッキに数えてしまう。
    ///
    /// 公開の能力の変身の後に変身先が公開されたら、その変身の当て先の個体がそれになる。
    /// それ以外で、手札のカードが自身で変身してできる種類は、そのカードを種類の決まっていない初期の個体に置き、能力が働くのに要る回数の起点までに引く。
    /// 相手のデッキの種類を選ぶ変身（`TransformChosenToEnemyDeckCopy`）のように、変身先も個体も観測者に見えない変身も、後で公開された個体を当て先にする。
    /// 変身先の種類は、後で公開された個体の種類から決める。
    /// 変身は候補が働かせ直してこの個体を作る。読むのは観測者が見た公開の種類と起点だけ。
    ///
    /// 積む当て先は、公開の変身のためのものと、見えずに変身した結果のためのものがある。
    /// 後者は、手札で自身を変身させるカードの変身先から推測したものと、見えずに変身した結果から推測したもので、公開の変身の当て先を先に使ってはならない。
    fn plan_transforms(&mut self) {
        if self.needed_other.is_empty() {
            return;
        }
        self.needed_other.sort();
        let events = self.knowledge.events();
        let shared = self.shared;
        let first = shared.first_named.get_or_init(|| first_named(events));
        let sources = shared
            .self_transforms
            .get_or_init(|| self_transforms(self.db));
        let reserved = reserved_for_generations(
            events,
            &self.needed_other,
            &self.pinned,
            first,
            sources,
            self.opp,
            self.hidden_initial_hand,
        );
        for (published, to) in core::mem::take(&mut self.needed_other) {
            if reserved.contains(&to) {
                self.needed_other.push((published, to));
                continue;
            }
            let into = self.pinned[&to];
            let by_public = events[..published].iter().enumerate().any(|(at, event)| {
                matches!(event, KnowledgeEvent::Transform { into: Reveal::Known(kind), .. } if *kind == into)
                    && first.get(&to).is_none_or(|&named| named > at)
            });
            if by_public {
                self.transformed
                    .push((published, to, into, PlannedTransform::Public));
                continue;
            }
            let able: Vec<CardId> = sources
                .iter()
                .filter(|(_, target)| *target == into)
                .map(|(source, _)| *source)
                .collect();
            if able.is_empty() {
                // 手札で自身を変身させるカードでは作れない種類。
                // 変身先も個体も見えない変身が、公開までの最後の隠れた手札の追加（生成・コピー）より後にあるときだけ、その結果がこの個体だとみなす。
                // 後ろに隠れた生成があれば、そちらの方が新しい説明になる。変身先の種類は、後で公開されたこの個体の種類から決める。
                let last_hidden = events[..published].iter().rposition(|event| {
                    matches!(
                        event,
                        KnowledgeEvent::Transform {
                            into: Reveal::Hidden,
                            ids: Reveal::Hidden,
                            ..
                        }
                    )
                });
                let last_generated = events[..published].iter().rposition(|event| {
                    matches!(
                        event,
                        KnowledgeEvent::Enter {
                            seat,
                            zone: ReserveZone::Hand,
                            source: KnowledgeSource::Generated { .. }
                                | KnowledgeSource::CopyOf { .. },
                            cards: Reveal::Hidden,
                            ..
                        } if *seat == self.opp
                    )
                });
                if last_hidden
                    .is_some_and(|at| last_generated.is_none_or(|generated| at > generated))
                {
                    self.note(ApproxKind::Transform, published);
                    self.transformed
                        .push((published, to, into, PlannedTransform::Hidden));
                } else {
                    self.needed_other.push((published, to));
                }
                continue;
            }
            self.note(ApproxKind::Transform, published);
            let source = able[self.rng.below(able.len())];
            self.transformed
                .push((published, to, into, PlannedTransform::Hidden));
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
            let deadline = self.firing_deadline(published, source, into);
            self.needed_pool.push((deadline, id));
        }
    }

    /// 個体は隠れていて種類だけが見える出来事を、種類の決まった個体に結び付ける。
    /// 相手が融合したカードは融合の時点の手札に [rule:fusion.revealed]、観測者がコピーした相手のカードはコピーの時点の相手の手札かデッキにある。
    /// 文面が名指しして手札に加えた個体が手札にあれば、初期の個体を当てない。
    fn plan_public_kinds(
        &mut self,
        leave_kinds: &UnordMap<InstanceId, CardId>,
        leave_at: &UnordMap<InstanceId, usize>,
    ) {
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
                                .map(|c| c.card)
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
        match zone {
            ReserveZone::Hand => match self.needed_pool.iter_mut().find(|(_, n)| *n == id) {
                Some((deadline, _)) => *deadline = (*deadline).min(at),
                None => self.needed_pool.push((at, id)),
            },
            ReserveZone::Deck => self.keep_in_deck.push((at, id)),
        }
        Some(id)
    }

    /// 変身の時点 `at` で `into` になる個体のID。後で公開される個体を先に使う。
    /// `origin` の変身が取ってよい当て先だけを使う（見えずに変身した結果は、見えずに変身した結果のための当て先だけ）。
    fn transform_id(&mut self, at: usize, into: CardId, origin: PlannedTransform) -> InstanceId {
        self.transformed
            .iter()
            .position(|&(published, _, kind, planned)| {
                kind == into && published > at && origin.can_use(planned)
            })
            .map(|i| self.transformed.remove(i).1)
            .unwrap_or_else(|| {
                let id = InstanceId(self.next_hidden);
                self.next_hidden += 1;
                id
            })
    }
    /// カード `source` が `into` に変身する能力が、公開の時点 `at` までに働くには、遅くともいつまでに引くか。
    /// 能力が要る回数の起点を後ろから数える。
    fn firing_deadline(&self, at: usize, source: CardId, into: CardId) -> usize {
        let def = self.db.get(source);
        let Some((_, ability)) = def
            .card_abilities()
            .find(|(_, ability)| transforms_into(&ability.effect, into))
        else {
            return at;
        };
        let mut required = required_firings(&ability.effect);
        let events = &self.knowledge.events()[..at];
        let mut deadline = at;
        for (i, event) in events.iter().enumerate().rev() {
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
                deadline = i;
                required = required.saturating_sub(1);
                if required == 0 {
                    break;
                }
            }
        }
        deadline
    }

    /// プレイの時点 `at` で公開された個体を、遅くともいつまでに引くか。
    ///
    /// 印刷のコストより安く払ったカードは、手札で働く能力でコストが下がった。
    /// カード `kind` の能力が働く起点を後ろから数え、差を埋める最初の起点までに引く。
    /// 読むのは公開の払ったPPと起点だけで、合わない試行は引き直しに任せる。
    fn discount_deadline(
        &self,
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
        let def = self.db.get(kind);
        let mut missing = i32::from(def.cost) - i32::from(played.paid);
        if missing <= 0 {
            return at;
        }
        let events = &self.knowledge.events()[..at];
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
            if *controller != self.opp {
                continue;
            }
            let actor = hand_origin_actor(origin, *subject, events, i, *controller);
            let discount = def
                .card_abilities()
                .filter(|(_, ability)| {
                    origin.fires(
                        self.db,
                        InstanceId::NONE,
                        self.opp,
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
                    let to = self.transform_id(at, into, PlannedTransform::Hidden);
                    let out = cardsim_core::GroupRef(
                        cardsim_core::GroupRef::PRIVATE | self.next_private_group,
                    );
                    self.next_private_group += 1;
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
        let changes = option_changes(options, &cardsim_core::effect::Target::Added);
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
    /// 公開された個体 `id` の種類を記録する。相手の個体なら、公開の時点までに引くものとして数える。
    fn pin(
        &mut self,
        id: InstanceId,
        kind: CardId,
        at: usize,
        deadline: usize,
        from: ReserveZone,
        defined: &UnordMap<InstanceId, usize>,
    ) {
        let in_pool = self.pool.contains(&id);
        if in_pool && from == ReserveZone::Deck {
            // デッキから出る個体は、その時点までデッキにある。
            self.pinned.insert(id, kind);
            self.keep_in_deck.push((at, id));
        } else if in_pool {
            self.pinned.insert(id, kind);
            self.needed_pool.push((deadline, id));
        } else if defined.get(&id).is_none_or(|&d| d > at) && !self.is_observer_id(id) {
            self.pinned.insert(id, kind);
            self.needed_other.push((at, id));
        }
    }

    /// 観測者の手札・デッキ・場にある個体か。
    fn is_observer_id(&self, id: InstanceId) -> bool {
        let own = self.knowledge.own();
        own.hand.iter().chain(own.deck.iter()).any(|c| c.id == id)
            || self.knowledge.board().players[self.observer.index()]
                .board
                .iter()
                .any(|u| u.id == id)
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
            } => self.leave(at, *seat, *to, *from, *played, cards, kinds, *len),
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
                Event::HandGroupQueued {
                    group: *group,
                    controller: *controller,
                    origin: origin.clone(),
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
            } => Event::HandGroupResolved {
                group: *group,
                controller: *controller,
                origin: origin.clone(),
                public: *public,
            },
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
            } => Event::HiddenOptions {
                owner: *owner,
                group: *group,
                n: *n,
                options: options.clone(),
            },
        }
    }

    /// 手札の `seat` に入る `len` 枚のうち、まだ埋まっていない個体のID。公開される前に作られていなければならない個体を先に使う。
    fn new_ids(&mut self, at: usize, len: usize) -> Vec<InstanceId> {
        let mut ids = Vec::with_capacity(len);
        for _ in 0..len {
            if let Some(i) = self.needed_other.iter().position(|&(d, _)| d > at) {
                ids.push(self.needed_other.remove(i).1);
            } else {
                ids.push(self.fresh_id());
            }
        }
        ids
    }

    fn enter(
        &mut self,
        at: usize,
        group: cardsim_core::GroupRef,
        seat: Seat,
        zone: ReserveZone,
        pos: usize,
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
                        } else {
                            // 見えずに作られた初期の手札。公開される個体なら、公開された種類。
                            ids = self.new_ids(at, len);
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
                            ids = self.new_ids(at, len);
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
            KnowledgeSource::Drawn { filter } => {
                if !ids_known {
                    let protect = (0..len).any(|i| {
                        at < self.mulligan_end[seat.index()]
                            && self.returned_positions.contains(&(seat, pos + i))
                            && pos + i >= self.replay.reserves()[seat.index()].hand.len()
                    });
                    ids = self.draw(at, seat, len, filter.as_ref(), protect);
                }
                EnterSource::Drawn {
                    filter: filter.clone(),
                }
            }
            KnowledgeSource::CopyOf { from, of } => {
                let of_ids = match of {
                    Reveal::Known(of) => of.clone(),
                    Reveal::Hidden => self.copy_sources(at, from, len),
                };
                if !ids_known {
                    ids = self.new_ids(at, of_ids.len());
                }
                hidden_ids_source = Some(of_ids.len());
                EnterSource::CopyOf {
                    from: from.clone(),
                    of: self.lat(of_ids, of.known().is_some()),
                }
            }
            KnowledgeSource::Moved { from } => {
                if !ids_known {
                    ids = self.random_from_zone(seat, *from, len, None);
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
        Event::Enter {
            group,
            seat,
            zone,
            at: pos,
            source: enter_source,
            cards: self.lat(ids, ids_known),
        }
    }

    /// 相手のデッキから `len` 枚を隠れて引く。公開される前に引かなければならない個体は、余裕が無くなったときに引く。
    /// 残りは絞りに適合するものから一様に選ぶ。
    fn draw(
        &mut self,
        at: usize,
        seat: Seat,
        len: usize,
        filter: Option<&cardsim_core::CardFilter>,
        protect: bool,
    ) -> Vec<InstanceId> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            let matches = |this: &Self, id: InstanceId| {
                let Some((_, card)) = this.replay.reserves()[seat.index()].get(id) else {
                    return false;
                };
                let def = this.db.get(card.card);
                filter.is_none_or(|f| {
                    f.matches_at(def, cardsim_core::state::deck_card_cost(card, def))
                })
            };
            let deck_ids: Vec<InstanceId> = self.replay.reserves()[seat.index()]
                .deck
                .iter()
                .map(|c| c.id)
                .filter(|id| !out.contains(id))
                .filter(|id| !self.keep_in_deck.iter().any(|&(d, n)| n == *id && d > at))
                .collect();
            let mut pick = None;
            // 公開される個体ごとの引ける枠は、この1枚の中で変わらないので、1度だけ求めて使い回す。
            let reach = (seat == self.opp && !protect).then(|| self.reach_rows());
            // 今の1枚を使った後に残る引きに、公開される個体をすべて割り当てられなければ、今の1枚で引く。
            if let Some(reach) = reach.as_deref()
                && !self.assignable(reach, None)
            {
                // 期限が近い個体を、絞りに適合するものから先に引く。
                // 残りの引きで残りの個体を割り当てられるものを優先し、無ければ期限が最も近いものを引く。
                let usable: Vec<InstanceId> = self
                    .needed_pool
                    .iter()
                    .map(|&(_, id)| id)
                    .filter(|id| deck_ids.contains(id) && matches(self, *id))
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
                            matches(self, id)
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
                    .filter(|&id| matches(self, id) && (!protect || !needed.contains(&id)))
                    .collect();
                if candidates.is_empty() && protect {
                    candidates = deck_ids.clone();
                }
                if candidates.is_empty() {
                    candidates = deck_ids
                        .iter()
                        .copied()
                        .filter(|&id| matches(self, id))
                        .collect();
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

    /// 公開される個体（`needed_pool` の並び）ごとに、今の1枚より後の引きのうち、期限より前で、絞りに適合する引きの番号（`slots` の添字の昇順）を返す。
    fn reach_rows(&self) -> Vec<(InstanceId, Vec<usize>)> {
        let from = (self.slot_cursor + 1).min(self.slots.len());
        // マリガンで戻す位置への引きには、公開される個体を割り当てられない。
        let open: Vec<usize> = (from..self.slots.len())
            .filter(|&k| !self.protected_draws.contains(&self.slots[k].0))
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
                        let (slot, filter) = &self.slots[k];
                        *slot < deadline
                            && match (&basis, filter) {
                                (Some((def, cost)), Some(f)) => f.matches_at(def, *cost),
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
        let mut owner = vec![None; self.slots.len()];
        let mut seen = vec![false; self.slots.len()];
        (0..reach.len())
            .filter(|&i| Some(reach[i].0) != skip)
            .all(|i| {
                seen.fill(false);
                augment(i, reach, &mut owner, &mut seen)
            })
    }

    /// コピー元の個体を `len` 枚、コピー元の集まりから一様に選ぶ。
    /// 観測者のコピーは、コピーの種類と同じ種類で、同じ効果でまだ選んでいない個体から選ぶ。
    fn copy_sources(&mut self, at: usize, from: &Selector, len: usize) -> Vec<InstanceId> {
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
                        .any(|r| r.get(*id).is_some_and(|(_, card)| card.card == kind))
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
        (0..len.max(1))
            .map(|_| candidates[self.rng.below(candidates.len())])
            .collect()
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

    /// 席の領域から `len` 枚を一様に選ぶ（種類が `kinds` にあるものを先に）。
    fn random_from_zone(
        &mut self,
        seat: Seat,
        zone: ReserveZone,
        len: usize,
        kind: Option<CardId>,
    ) -> Vec<InstanceId> {
        let reserve = &self.replay.reserves()[seat.index()];
        let cards = match zone {
            ReserveZone::Hand => &reserve.hand,
            ReserveZone::Deck => &reserve.deck,
        };
        let mut candidates: Vec<(InstanceId, CardId)> = cards
            .iter()
            .filter(|c| kind.is_none_or(|k| c.card == k))
            .map(|c| (c.id, c.card))
            .collect();
        if candidates.len() < len {
            candidates = cards.iter().map(|c| (c.id, c.card)).collect();
        }
        // 後で公開される個体は、見えずに出た個体には選ばない。
        let avoided =
            |id: InstanceId| avoided_ids(&self.pinned, &self.named, &self.needed_pool, id);
        let mut candidates = unrevealed_candidates(&candidates, len, avoided);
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
            cards.iter().map(|card| (card.id, card.card)).collect();
        // 後で公開される個体は、見えずに出た個体には選ばない。
        let avoided =
            |id: InstanceId| avoided_ids(&self.pinned, &self.named, &self.needed_pool, id);
        let mut candidates = unrevealed_candidates(&candidates, len, avoided);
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
                        // 種類が公開されている（引いてあふれたカードなど）なら、その種類の個体を選ぶ。
                        Reveal::Known(kinds) => self.random_from_zone_kinds(seat, from, len, kinds),
                        Reveal::Hidden => self.random_from_zone(seat, from, len, None),
                    }
                }
            },
        };
        // 出る個体の種類（仮説の個体の種類）。
        let reserve_kinds: Vec<CardId> = ids
            .iter()
            .map(|&id| {
                self.replay
                    .reserves()
                    .iter()
                    .find_map(|r| r.get(id))
                    .map(|(_, c)| c.card)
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
                    let def = self.db.get(card.card);
                    let paid = match play.played_as {
                        Some(form) => self.db.get(form).cost,
                        None if play.enhance > 0 => play.enhance,
                        None => card.cost(def),
                    };
                    let entry_ok = play
                        .entry
                        .is_none_or(|e| e == cardsim_core::EntryView::of(self.db, card));
                    if paid != play.paid || !entry_ok {
                        self.mismatches += 1;
                    }
                }
            }
        }
        if matches!(to, LeaveTo::Played) {
            for &id in &ids {
                if let Some((_, card)) = self.replay.reserves().iter().find_map(|r| r.get(id)) {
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
                if self.pick_avoids_pinned.contains(&at) && n < candidates.len() {
                    let unspoken: Vec<InstanceId> = candidates
                        .iter()
                        .copied()
                        .filter(|id| !self.pinned.contains_key(id))
                        .collect();
                    if unspoken.len() >= n {
                        candidates = unspoken;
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
                let reserve = &self.replay.reserves()[seat.index()];
                let old: Vec<InstanceId> = reserve
                    .hand
                    .iter()
                    .chain(reserve.deck.iter())
                    .filter(|c| c.card == from)
                    .map(|c| c.id)
                    .collect();
                let new = self.new_ids(at, old.len());
                (old.into_iter().zip(new).collect(), false)
            }
        };
        Event::TransformKind {
            seat,
            from,
            into,
            ids: self.lat(pairs, known),
        }
    }

    /// 手札の変身。枚数は公開されないので、当て先をたどり直した手札で評価する。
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
        let (kind, into_known, planned) = match into {
            Reveal::Known(kind) => (*kind, true, None),
            // 変身先が観測者に知られていない。後で公開される変身の結果が計画にあれば、その種類と個体を使う。
            Reveal::Hidden => {
                let planned = if old.is_empty() {
                    None
                } else {
                    self.take_planned_transform(at)
                };
                match planned {
                    Some((id, kind)) => (kind, false, Some(id)),
                    None => {
                        self.note(ApproxKind::Transform, at);
                        (
                            self.deck_kinds[self.rng.below(self.deck_kinds.len())],
                            false,
                            None,
                        )
                    }
                }
            }
        };
        // 後で公開される個体の種類がこの変身でしか作れないのに、元の手札の選択が空なら、その世界は知識と矛盾する（変身の出来事だけが残り、結果の個体がどこにも無い）。
        // 選べるカードを手札に置ける試行だけが、この出来事を埋められる。
        if into_known && old.is_empty() && self.transform_needs_a_card(at, kind) {
            self.mismatches += 1;
        }
        let mut planned = planned;
        let origin = if into_known {
            PlannedTransform::Public
        } else {
            PlannedTransform::Hidden
        };
        let new: Vec<InstanceId> = old
            .iter()
            .map(|_| {
                planned
                    .take()
                    .unwrap_or_else(|| self.transform_id(at, kind, origin))
            })
            .collect();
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
        self.transformed.iter().any(|&(published, _, planned, _)| {
            planned == kind
                && published > at
                && self
                    .required_source(published, kind)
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

    /// 変身の結果に当てる個体のうち、この時点より後に公開されるものを1つ取る。
    /// 公開の変身のための当て先は取らない（後に来る公開の変身が使う）。
    fn take_planned_transform(&mut self, at: usize) -> Option<(InstanceId, CardId)> {
        let i = self
            .transformed
            .iter()
            .position(|&(published, _, _, origin)| {
                published > at && origin == PlannedTransform::Hidden
            })?;
        let (_, id, kind, _) = self.transformed.remove(i);
        Some((id, kind))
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
            next_hidden_id: self.next_hidden,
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
    let def = db.get(card.card);
    UnitPrivate {
        fused_kinds: card.fused_kinds(db) as u8,
        granted: card.granted().to_vec(),
        held: card.state.held & Held::of(def),
    }
}

/// 手札を経ずに場に出たユニットの隠れた欄。
fn default_private(db: &CardDb, card: CardId) -> UnitPrivate {
    UnitPrivate {
        fused_kinds: 0,
        granted: Vec::new(),
        held: Held::of(db.get(card)),
    }
}

/// 場に出たときの隠れた欄に、場で受けた公開の喪失を当てる。
/// 手札で与えられたテキストは場で与えられたテキストより前に持っていたので、喪失はどれにも及ぶ [rule:grant.lose-lastword]。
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
            private.granted.retain(|&(c, ai)| {
                let ability = &db.get(c).abilities[usize::from(ai)];
                !(ability.home == AbilityHome::Granted && ability.trigger.is_last_words())
            });
        }
        BoardLoss::All => {
            private.held = Held::NONE;
            private.granted.clear();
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
        card.state.cost_mod = 0;
        card.state.deck_cost_add = -3;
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

    /// 複数枚を選ぶ選択は、同じまとまりの `Pick` が続く。まとまりの最後の次の移動で出るなら、先の `Pick` も避ける。
    #[test]
    fn a_pick_that_leaves_after_another_pick_is_avoided() {
        let group = cardsim_core::GroupRef(1);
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
                group: cardsim_core::GroupRef(2),
                seat: Seat::Second,
                zone: ReserveZone::Deck,
                at: 0,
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
    fn a_hidden_transform_uses_only_a_hidden_plan() {
        use PlannedTransform::{Hidden, Public};
        assert!(!Hidden.can_use(Public));
        assert!(Hidden.can_use(Hidden));
        assert!(Public.can_use(Public));
        assert!(Public.can_use(Hidden));
    }

    #[test]
    fn the_sources_of_a_hidden_transform_are_ordered_by_card_id() {
        let into = CardId::new(90);
        let mut db = CardDb::new();
        for id in [CardId::new(30), CardId::new(10), CardId::new(20)] {
            db.insert(CardDef {
                id,
                abilities: vec![Ability::new(
                    Trigger::Fanfare,
                    Effect::TransformInHand(into),
                )],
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

    /// 隠れた生成は、その後で公開される個体を `new_ids` で取る。変身の当て先に先に取らせない。
    #[test]
    fn a_hidden_generation_reserves_the_card_revealed_after_it() {
        let generated = InstanceId(20);
        let transformed = InstanceId(30);
        let reveal = |cards: Vec<InstanceId>| KnowledgeEvent::Leave {
            seat: Seat::Second,
            to: LeaveTo::Played,
            from: ReserveZone::Hand,
            played: None,
            cards: Reveal::Known(cards),
            kinds: Reveal::Known(vec![CardId::new(22)]),
            len: 1,
        };
        let events = vec![
            KnowledgeEvent::Enter {
                group: cardsim_core::GroupRef(0),
                seat: Seat::Second,
                zone: ReserveZone::Hand,
                at: 0,
                source: KnowledgeSource::Generated {
                    card: Reveal::Hidden,
                },
                cards: Reveal::Hidden,
                len: 1,
            },
            KnowledgeEvent::Transform {
                at: Selector::Group(cardsim_core::GroupRef(1)),
                from: Reveal::Hidden,
                into: Reveal::Hidden,
                out: cardsim_core::GroupRef(2),
                ids: Reveal::Hidden,
            },
            reveal(vec![generated]),
            reveal(vec![transformed]),
        ];
        let needed = vec![(2, generated), (3, transformed)];
        let pinned = BTreeMap::from([(generated, CardId::new(22)), (transformed, CardId::new(22))]);
        let first = first_named(&events);
        let reserved =
            reserved_for_generations(&events, &needed, &pinned, &first, &[], Seat::Second, 0);
        assert!(reserved.contains(&generated), "{reserved:?}");
        assert!(!reserved.contains(&transformed), "{reserved:?}");
    }

    /// 生成より前の変身は、生成が作る個体の当て先に数えない。生成の後の変身だけを割り当てる。
    #[test]
    fn a_generation_between_transforms_reserves_a_card() {
        let first = InstanceId(20);
        let second = InstanceId(30);
        let reveal = |id| KnowledgeEvent::Leave {
            seat: Seat::Second,
            to: LeaveTo::Played,
            from: ReserveZone::Hand,
            played: None,
            cards: Reveal::Known(vec![id]),
            kinds: Reveal::Known(vec![CardId::new(22)]),
            len: 1,
        };
        let events = vec![
            KnowledgeEvent::Transform {
                at: Selector::Group(cardsim_core::GroupRef(0)),
                from: Reveal::Hidden,
                into: Reveal::Hidden,
                out: cardsim_core::GroupRef(9),
                ids: Reveal::Hidden,
            },
            KnowledgeEvent::Enter {
                group: cardsim_core::GroupRef(1),
                seat: Seat::Second,
                zone: ReserveZone::Hand,
                at: 0,
                source: KnowledgeSource::Generated {
                    card: Reveal::Hidden,
                },
                cards: Reveal::Hidden,
                len: 1,
            },
            KnowledgeEvent::Transform {
                at: Selector::Group(cardsim_core::GroupRef(2)),
                from: Reveal::Hidden,
                into: Reveal::Hidden,
                out: cardsim_core::GroupRef(9),
                ids: Reveal::Hidden,
            },
            reveal(first),
            reveal(second),
        ];
        let needed = vec![(3, first), (4, second)];
        let pinned = BTreeMap::from([(first, CardId::new(22)), (second, CardId::new(22))]);
        let named = first_named(&events);
        let reserved =
            reserved_for_generations(&events, &needed, &pinned, &named, &[], Seat::Second, 0);
        assert_eq!(reserved.len(), 1);
        assert!(reserved.contains(&first), "{reserved:?}");
        assert!(!reserved.contains(&second), "{reserved:?}");
    }

    /// 生成のすぐ後に公開される個体（変身の当て先にできない個体）は、生成の枠を埋める。
    /// その分は変身の当て先から予約しない。
    #[test]
    fn an_ineligible_reveal_fills_the_generation_slot() {
        let generated = InstanceId(20);
        let first = InstanceId(30);
        let second = InstanceId(40);
        let reveal = |id| KnowledgeEvent::Leave {
            seat: Seat::Second,
            to: LeaveTo::Played,
            from: ReserveZone::Hand,
            played: None,
            cards: Reveal::Known(vec![id]),
            kinds: Reveal::Known(vec![CardId::new(22)]),
            len: 1,
        };
        let transform = |group| KnowledgeEvent::Transform {
            at: Selector::Group(cardsim_core::GroupRef(group)),
            from: Reveal::Hidden,
            into: Reveal::Hidden,
            out: cardsim_core::GroupRef(9),
            ids: Reveal::Hidden,
        };
        let events = vec![
            transform(0),
            KnowledgeEvent::Enter {
                group: cardsim_core::GroupRef(1),
                seat: Seat::Second,
                zone: ReserveZone::Hand,
                at: 0,
                source: KnowledgeSource::Generated {
                    card: Reveal::Hidden,
                },
                cards: Reveal::Hidden,
                len: 1,
            },
            reveal(generated),
            transform(2),
            reveal(first),
            reveal(second),
        ];
        let needed = vec![(2, generated), (4, first), (5, second)];
        let pinned = BTreeMap::from([
            (generated, CardId::new(22)),
            (first, CardId::new(22)),
            (second, CardId::new(22)),
        ]);
        let named = first_named(&events);
        let reserved =
            reserved_for_generations(&events, &needed, &pinned, &named, &[], Seat::Second, 0);
        assert!(reserved.is_empty(), "{reserved:?}");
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
