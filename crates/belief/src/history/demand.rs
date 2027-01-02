//! 知識だけから分かる需要を数える。乱数シードに依存しないので、候補を作るたびに数え直す必要は無い。
//!
//! 需要は「この出来事より前に、この種類のカードが手札かデッキに必要」という条件。
//! どこから来るか（デッキの初期のカードか、作ったカードか）はここでは決めない。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use cardsim_core::{
    Activation, CardDb, CardDef, CardFilter, CardId, ChoiceFilter, DrawMethod, FusionFilter,
    GroupRef, HandOrigin, InstanceId, LeaveTo, Narrow, Picker, PublicPlay, ReserveCard,
    ReserveMutation, ReserveZone, Seat, Selector, Tribes, Zone, state::deck_card_cost,
};

use super::assign::Slots;
use super::cards::{CardChanges, HandSource};
use super::range;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal};
use crate::prior::CardCounts;

/// 手札に要る1枚。
#[derive(Clone, Debug)]
pub(super) struct Demand {
    pub kind: CardId,
    /// この出来事より前に手札に要る。
    pub deadline: usize,
    /// 使い切る前に手札にあることを求められる最初の出来事。無ければ期限と同じ。
    pub present_by: usize,
    /// 手札にあれば足り、使い切る必要が無いか。
    pub presence: bool,
    /// 知識の中での個体の名前。個体を指定しない需要は `None`。
    pub name: Option<InstanceId>,
    /// 使った時の値が合う枠。見込みで、重みだけに使う。求めていなければ `None`。
    pub fit: Option<Slots>,
}

impl Demand {
    pub(super) fn new(kind: CardId, deadline: usize, name: Option<InstanceId>) -> Self {
        Self {
            kind,
            deadline,
            present_by: deadline,
            presence: false,
            name,
            fit: None,
        }
    }
}

/// 後の出来事まで山札に残す必要がある札。
#[derive(Clone, Debug)]
pub(super) struct Hold {
    pub at: usize,
    pub kind: CardId,
    pub name: Option<InstanceId>,
    /// その出来事で山札から出るか、別の種類に変わるか。コピーや選択なら山札にあればよい。
    pub consumes: bool,
}

/// 相手が捨てた札や、相手の手札で消滅・変身した札のうち、個体も種類も分からないもの。
#[derive(Clone, Debug)]
pub(super) struct Loss {
    /// この出来事より前に、失う札が手札に要る。
    pub at: usize,
    /// 失う枚数。変身は枚数が分からないので上限を使う。
    pub len: usize,
    /// 失う札の条件に合う種類。条件が無ければ `None`。
    pub kinds: Option<BTreeSet<CardId>>,
    /// このときの手札の枚数。
    pub held: usize,
    /// 生成・コピーで手札に加えた札と、公開されて手札に戻った札の合計枚数の上限。
    pub made: usize,
    /// そのうち、隠れた変身で置き換わったかもしれない札の枚数の上限。
    pub turned: usize,
    /// 手札にあるだけで満たせる需要のうち、失う札の条件に合うものの数。需要を足さない場合の重みに使う。
    pub known: usize,
    /// 変身先を作る `Analysis::creations` の添え字。この変身を出どころに選んだ需要の数だけ変身元の札が要る。
    pub creation: Option<usize>,
}

impl Loss {
    /// この種類が失う札の候補に含まれるか。
    pub(super) fn fits(&self, kind: CardId) -> bool {
        self.kinds
            .as_ref()
            .is_none_or(|kinds| kinds.contains(&kind))
    }
}

/// 手札の `from` 枚の中から `len` 枚を一様に選んで抜く出来事。
#[derive(Clone, Copy, Debug)]
pub(super) struct HandPick {
    /// 選ぶ出来事の番号。
    pub at: usize,
    pub from: usize,
    pub len: usize,
    /// 【融合】する札の種類。その札は `from` に入らない。
    pub fusing: Option<CardId>,
}

/// 出来事を順にたどりながら数えた相手の手札の枚数。
#[derive(Default)]
struct HandCount {
    held: usize,
    /// 生成・コピーで手札に加えた札と、公開されて手札に戻った札の合計枚数の上限。
    made: usize,
    /// 隠れた変身で置き換わったかもしれない札の枚数の上限。
    turned: usize,
}

/// 引きの枠の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotKind {
    Draw,
    /// マリガンの引き直し。戻す札は引けない。
    Redraw,
    /// 引いて燃えるか、引いてすぐ場に出る。山札からは出るが、手札では使えない。
    Burned,
}

/// カードを作る出来事。需要の出どころの候補。
#[derive(Clone, Debug)]
pub(super) struct Creation {
    pub at: usize,
    /// 作れる枚数。変身のように枚数が読めないものは `usize::MAX`。
    pub capacity: usize,
    /// 作る種類。分からなければ `None`。
    pub kind: Option<CardId>,
    /// この出来事で作る種類が1つか。コピーは1枚ごとに種類が違ってよい。
    pub one_kind: bool,
    /// 作った先の領域。
    pub zone: ReserveZone,
    /// コピー元や一括変身の変身元として相手の手札かデッキに必要なカード。
    pub source: CreationSource,
    /// 観測者の札のコピー。
    pub of_observer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CreationSource {
    /// 元のカードは要らない。
    None,
    /// 作るのと同じ種類のカードが要る。
    SameKind,
    /// この種類のカードが要る。
    Kind(CardId),
}

/// 相手の引き1枚。
#[derive(Clone, Debug)]
pub(super) struct DrawSlot {
    pub at: usize,
    pub method: DrawMethod,
    pub kind: SlotKind,
}

/// 知識から数えた需要と、進め直しのために前もって求めた情報。
#[derive(Clone, Debug)]
pub(super) struct Analysis {
    /// 個体ID（両方の席）ごとの、知識から分かる種類。
    pub kinds: BTreeMap<InstanceId, CardId>,
    /// 相手の手札の需要。期限の順。
    pub demands: Vec<Demand>,
    /// 山札に残す必要がある札。
    pub deck_holds: Vec<Hold>,
    /// 手札の需要とは別に出どころを決める札。山札にあれば足りる札と、ほかの需要にまとめた手札の札。
    /// デッキリストに無い種類は抽選で選べないので、どの出来事で作ったかを決めないと本当の経歴を再現できない。
    pub unheld: Vec<Demand>,
    /// 公開で生まれた相手の個体。出どころは既知。
    pub born: BTreeSet<InstanceId>,
    /// 引いた札のうち場に出たもの・出なかったもの。
    puts: Puts,
    /// 対局中に公開で生まれた相手の個体ごとの、誕生時の出来事と領域。初期の個体は含まない。
    pub births: BTreeMap<InstanceId, (usize, ReserveZone)>,
    /// `births` の個体が公開で手札かデッキを離れた出来事。
    departures: BTreeMap<InstanceId, usize>,
    /// 観測者の個体ごとの、手札かデッキに居たと分かる最後の出来事。終わりに居れば `usize::MAX`。
    pub own_present: BTreeMap<InstanceId, usize>,
    /// マリガンで戻す札が入る引きの枠の番号。
    pub doomed: BTreeSet<usize>,
    /// これより前の枠では、戻す札を引けない。引き直しが無ければ0。
    pub returned_at: usize,
    /// 相手の引き。出来事の順。
    pub slots: Vec<DrawSlot>,
    /// 相手の山札の札に掛かった公開の変更と、その出来事。絞って引く枠に合うかは、変更後のコストで見る。
    deck_changes: Vec<(usize, cardsim_core::CardFilter, ReserveMutation)>,
    pub creations: Vec<Creation>,
    /// 相手が手札のどの札を失ったか分からない出来事の並び。
    pub losses: Vec<Loss>,
    /// 相手がカードを引けなかった出来事のうち、条件だけで判定できるもの。
    /// 条件に合う札が山札に残らないので、相手が該当する札をすべて消滅させた直後も含める。
    pub misses: Vec<(usize, cardsim_core::CardFilter)>,
    /// 相手の山札の札のうち条件に合うものの枚数が見えた出来事と、条件と枚数。0枚は `misses` で扱う。
    pub deck_counts: Vec<(usize, cardsim_core::CardFilter, usize)>,
    /// 相手の山札から個体も種類も非公開のまま札が出た出来事と枚数。
    pub deck_exits: Vec<(usize, usize)>,
    /// 個体が非公開のまま相手の手札がすべて出た出来事。【融合】する札だけが残る場合も含め、その種類を記録する。
    pub whole_exits: Vec<(usize, Option<CardId>)>,
    /// 相手の手札から一様に選んだ札が手札を離れるか変身した出来事。
    pub hand_picks: Vec<HandPick>,
    /// 相手の手札と山札の札が種類ごと変身した出来事と変身前後の種類。
    pub kind_changes: Vec<(usize, CardId, CardId)>,
    /// 相手の個体ごとに、その個体を最後に名指した出来事。
    pub last_named: BTreeMap<InstanceId, usize>,
    /// 事前分布に渡す、相手の初期のデッキに必ずあるカード。
    pub seen: CardCounts,
    /// 相手の初期の個体のうち、公開されている種類。
    pub known_initial: Vec<CardId>,
    /// 相手の初期手札のうち、種類が見えない札が手札に加わった出来事。1枚につき1件。
    pub hidden_initial_hand: Vec<usize>,
    /// 相手の初期デッキのうち種類が見えない札の枚数。
    pub hidden_initial_deck: usize,
    /// 相手の手札で能力が働きうる出来事があったか。カードが自身の能力で変身した可能性がある。
    hand_fired: bool,
    /// 手札で自身を変身させる能力の変身先。
    hand_targets: BTreeSet<CardId>,
    /// 手札で自身の能力により変身するカードを変身先ごとにまとめたもの。
    pub hand_sources: BTreeMap<CardId, Vec<HandSource>>,
    /// 観測者のカードを相手がコピーしうる。見えないコピー・生成・変身があった。
    copies_observer: bool,
    /// 相手が観測者の手札・デッキ・場からコピーしうるカードの種類。
    observer_cards: BTreeSet<CardId>,
    /// 観測者のデッキのリストの種類。
    observer_deck: BTreeSet<CardId>,
    /// 効果が作るか変身で生むカード。
    creatable: BTreeSet<CardId>,
    /// 知識が名指す公開の個体IDの次の値。名前の無い個体の仮IDの始まり。
    pub next_synth: u32,
    /// 相手だけが知る個体IDの次の値。
    pub next_hidden: u32,
}

/// 手札にあることだけが必要な札の種類と、それが分かった出来事。
pub(super) type Presence = (usize, CardId);

/// 知識を順に読む間に記録する、相手の個体名ごとの状態。
struct NameState {
    /// 次に手札で必要になるまでに引く必要があるか。
    in_deck: bool,
}

impl Analysis {
    /// 需要が公開で生まれた個体を名指しているか。
    pub(super) fn is_born(&self, demand: &Demand) -> bool {
        demand.name.is_some_and(|name| self.born.contains(&name))
    }

    /// `demand` と同じ種類で、期限より前に公開で生まれ、期限までに公開で出ていない個体を探す。
    /// 手札に生まれた個体を優先し、生まれたときの出来事と領域を返す。
    pub(super) fn born_source(&self, demand: &Demand) -> Option<(usize, ReserveZone)> {
        // 個体を名指す需要は別の個体では満たせない。名指した個体が公開で生まれたかは `is_born` で判定する。
        if demand.name.is_some() {
            return None;
        }
        self.births
            .iter()
            .filter(|&(name, &(born, _))| {
                born < demand.deadline
                    && self.kinds.get(name) == Some(&demand.kind)
                    && self
                        .departures
                        .get(name)
                        .is_none_or(|&left| left >= demand.deadline)
            })
            .map(|(_, &birth)| birth)
            .min_by_key(|&(born, zone)| (zone != ReserveZone::Hand, born))
    }

    /// 抽選の選択肢に無い経路でも `demand` を満たせる可能性があるか。
    pub(super) fn may_come_unlisted(&self, demand: &Demand) -> bool {
        // 公開で生まれた個体は、作る所が残っていなければ挙がらない。
        self.born_source(demand).is_some()
            // 作った札が手札の能力で変身すると、変身元が山札に要らない。
            || self.hand_targets.contains(&demand.kind)
            // 種類ごとに変身する場合も、作った札が変身元なら山札に無くてよい。
            || self.creations.iter().any(|c| {
                c.at < demand.deadline
                    && c.kind == Some(demand.kind)
                    && matches!(c.source, CreationSource::Kind(_))
            })
    }

    /// 引きの枠の数。番号は、初期の手札の隠れた札の後に、引きを出来事の順に並べる。
    pub(super) fn slot_count(&self) -> usize {
        self.hidden_initial_hand.len() + self.slots.len()
    }

    /// 出来事 `limit` より前の枠の数。枠は出来事の順に並ぶので、戻り値はその範囲の終端（含まない）でもある。
    pub(super) fn slots_before(&self, limit: usize) -> usize {
        let hand = self.hidden_initial_hand.partition_point(|&at| at < limit);
        if hand < self.hidden_initial_hand.len() {
            hand
        } else {
            hand + self.slots.partition_point(|slot| slot.at < limit)
        }
    }

    /// `slot` 番の枠の出来事。
    pub(super) fn slot_at(&self, slot: usize) -> usize {
        self.hidden_initial_hand
            .get(slot)
            .copied()
            .unwrap_or_else(|| self.slots[slot - self.hidden_initial_hand.len()].at)
    }

    /// `at` 番の出来事で手札に来た札が `def` でありうるか。来た直後に場へ出たか出なかったかで、種類が絞れる。
    pub(super) fn may_arrive(&self, at: usize, def: &CardDef) -> bool {
        match self.puts.fates.get(&at) {
            None => true,
            Some(Fate::Put(kind)) => def.id == *kind,
            Some(Fate::Stayed(filters)) => !filters
                .iter()
                .any(|filter| filter.matches_at(def, def.cost)),
        }
    }

    /// `at` 番の出来事で引いた札が、すぐ場に出たか。
    pub(super) fn put_at_once(&self, at: usize) -> bool {
        matches!(self.puts.fates.get(&at), Some(Fate::Put(_)))
    }

    /// `at` 番の退出が、まとまりの札を場に出したものなら、そのまとまり。
    pub(super) fn put_from(&self, at: usize) -> Option<GroupRef> {
        self.puts.from.get(&at).copied()
    }
    /// この枠の引き方で `def` を引けるか。初期手札には条件が無い。
    ///
    /// コストは、`since` 番の出来事から枠までに山札の札が受けた変更を当てた値。
    /// 印刷されたコストで判定すると、実際に引いた枠の重みが下限まで落ちることがある。
    fn draws(&self, db: &CardDb, slot: usize, def: &CardDef, since: usize) -> bool {
        if !self.may_arrive(self.slot_at(slot), def) {
            return false;
        }
        let Some(filter) = slot
            .checked_sub(self.hidden_initial_hand.len())
            .and_then(|i| self.slots[i].method.filter())
        else {
            return true;
        };
        let until = self.slot_at(slot);
        let mut card = ReserveCard::new(InstanceId(0), def.id);
        for (at, selects, op) in &self.deck_changes {
            if (since..until).contains(at) && selects.matches_at(def, deck_card_cost(&card, def)) {
                card.apply_mutation(db, ReserveZone::Deck, op);
            }
        }
        filter.matches_at(def, deck_card_cost(&card, def))
    }

    pub(super) fn slot_kind(&self, slot: usize) -> SlotKind {
        slot.checked_sub(self.hidden_initial_hand.len())
            .map_or(SlotKind::Draw, |i| self.slots[i].kind)
    }

    /// 手札で使う需要を満たせる枠。`from` 番以降で、`limit` より前のもの。
    /// `since` は、札が山札に加わった出来事。初めから山札にある札は0。
    ///
    /// 引いて燃える枠と、マリガンで戻す位置は、手札で使えない。
    pub(super) fn use_window(
        &self,
        db: &CardDb,
        def: &CardDef,
        since: usize,
        from: usize,
        limit: usize,
    ) -> Slots {
        (from..self.slot_count())
            .filter(|&slot| {
                self.slot_at(slot) < limit
                    && self.slot_kind(slot) != SlotKind::Burned
                    && !self.doomed.contains(&slot)
                    && self.draws(db, slot, def, since)
            })
            .collect()
    }

    /// 引けなかった出来事 `miss` より前に、`def` を山札から出せる枠。燃える枠も出したことになる。
    pub(super) fn miss_window(
        &self,
        db: &CardDb,
        def: &CardDef,
        from: usize,
        miss: usize,
    ) -> Slots {
        (from..self.slot_count())
            .filter(|&slot| {
                self.slot_at(slot) < miss
                    && !self.doomed.contains(&slot)
                    && self.draws(db, slot, def, 0)
            })
            .collect()
    }

    pub(super) fn new(db: &CardDb, knowledge: &PlayerKnowledge) -> Self {
        let events = knowledge.events();
        let observer = knowledge.seat();
        let opp = observer.other();
        let kinds = known_kinds(knowledge);
        let observer_cards = observer_cards(knowledge, &kinds);
        let changes = CardChanges::scan(db);
        let creatable: BTreeSet<CardId> = changes
            .created
            .union(&changes.transformed)
            .copied()
            .collect();

        let mut out = Self {
            kinds,
            demands: Vec::new(),
            deck_holds: Vec::new(),
            unheld: Vec::new(),
            born: BTreeSet::new(),
            births: BTreeMap::new(),
            puts: Puts::read(events),
            departures: BTreeMap::new(),
            own_present: own_present(knowledge),
            doomed: BTreeSet::new(),
            returned_at: 0,
            slots: Vec::new(),
            deck_changes: Vec::new(),
            creations: Vec::new(),
            losses: Vec::new(),
            misses: Vec::new(),
            deck_counts: Vec::new(),
            deck_exits: Vec::new(),
            whole_exits: Vec::new(),
            hand_picks: Vec::new(),
            kind_changes: Vec::new(),
            last_named: BTreeMap::new(),
            seen: CardCounts::new(),
            known_initial: Vec::new(),
            hidden_initial_hand: Vec::new(),
            hidden_initial_deck: 0,
            hand_fired: false,
            hand_targets: changes.hand_targets,
            hand_sources: changes.hand_sources,
            copies_observer: false,
            observer_cards,
            observer_deck: knowledge.own_deck_list().iter().copied().collect(),
            creatable,
            // 出来事が名指さない個体（場の札とクレスト、選択中のプレイの札、観測者の手札とデッキ）とも重ならないようにする。
            next_synth: own_cards(knowledge)
                .filter(|c| !c.id.is_hidden_alloc())
                .map(|c| c.id.0 + 1)
                .max()
                .unwrap_or(0)
                .max(knowledge.board().next_free_id()),
            next_hidden: InstanceId::hidden_base(opp),
        };
        let mut names: BTreeMap<InstanceId, NameState> = BTreeMap::new();

        let mut born: BTreeSet<InstanceId> = BTreeSet::new();
        let is_name = |id: InstanceId| id.hidden_owner() == Some(opp);
        let mut presence: Vec<Presence> = Vec::new();
        // 相手の手札の位置ごとに、見えない札を引いた枠の番号を記録する。引き直しは手札から札が出る前に限る。
        let mut opening: Vec<Option<usize>> = Vec::new();
        let mut mulligan = true;
        let mut hand = HandCount::default();

        let mut named = Vec::new();
        for (at, event) in events.iter().enumerate() {
            let mut redraw = false;
            match event {
                KnowledgeEvent::Enter {
                    seat,
                    zone: ReserveZone::Hand,
                    at: position,
                    source,
                    cards,
                    len,
                    ..
                } if *seat == opp => match source {
                    KnowledgeSource::Initial { card } => {
                        for i in 0..*len {
                            let hidden = matches!(card, Reveal::Hidden)
                                .then(|| out.hidden_initial_hand.len() + i);
                            let position = position.map_or(opening.len(), |p| p + i);
                            opening.insert(position.min(opening.len()), hidden);
                        }
                    }
                    KnowledgeSource::Drawn { .. } if mulligan => {
                        let slot = cards
                            .known()
                            .is_none()
                            .then(|| out.hidden_initial_hand.len() + out.slots.len());
                        match position.filter(|&p| p < opening.len()) {
                            Some(p) => {
                                if let Some(old) = core::mem::replace(&mut opening[p], slot) {
                                    out.doomed.insert(old);
                                }
                                redraw = true;
                            }
                            None => opening.push(slot),
                        }
                    }
                    _ => mulligan = false,
                },
                KnowledgeEvent::Leave {
                    seat,
                    from,
                    cards,
                    kinds,
                    len,
                    ..
                } if *seat == opp => {
                    mulligan = false;
                    if *from == ReserveZone::Deck
                        && matches!(cards, Reveal::Hidden)
                        && matches!(kinds, Reveal::Hidden)
                    {
                        out.deck_exits.push((at, *len));
                    }
                }
                KnowledgeEvent::TransformKind {
                    seat, from, into, ..
                } if *seat == opp => out.kind_changes.push((at, *from, *into)),
                KnowledgeEvent::Mutate {
                    at:
                        Selector::Zone {
                            seat,
                            zone: ReserveZone::Deck,
                            filter,
                            narrow: Narrow::All,
                        },
                    op,
                } if *seat == opp => out.deck_changes.push((at, (**filter).clone(), op.clone())),
                _ => {}
            }
            named.clear();
            named_ids(event, &mut named);
            for &id in &named {
                match id.hidden_owner() {
                    None => out.next_synth = out.next_synth.max(id.0 + 1),
                    Some(owner) if owner == opp => {
                        out.next_hidden = out.next_hidden.max(id.0 + 1);
                        out.last_named.insert(id, at);
                    }
                    Some(_) => {}
                }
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
                    let ids = cards.known().map(Vec::as_slice).unwrap_or_default();
                    match source {
                        KnowledgeSource::Initial { card } if *seat == opp => {
                            match card {
                                Reveal::Known(kind) => {
                                    out.known_initial.extend(core::iter::repeat_n(*kind, *len));
                                }
                                Reveal::Hidden if *zone == ReserveZone::Hand => {
                                    out.hidden_initial_hand
                                        .extend(core::iter::repeat_n(at, *len));
                                }
                                Reveal::Hidden => out.hidden_initial_deck += len,
                            }
                            for &id in ids.iter().filter(|&&id| is_name(id)) {
                                born.insert(id);
                                names.insert(
                                    id,
                                    NameState {
                                        in_deck: *zone == ReserveZone::Deck,
                                    },
                                );
                            }
                        }
                        KnowledgeSource::Initial { .. } => {}
                        KnowledgeSource::Generated { card } if *seat == opp => {
                            // 種類の見えない生成は、観測者の場のカードと同名のカードでありうる。
                            out.copies_observer |= card.known().is_none();
                            // 個体が見えれば、後で名指すのはその名前で、名前の無い需要の出どころにならない。
                            if cards.known().is_none() {
                                out.creations.push(Creation {
                                    at,
                                    capacity: *len,
                                    kind: card.known().copied(),
                                    one_kind: true,
                                    zone: *zone,
                                    source: CreationSource::None,
                                    of_observer: false,
                                });
                            }
                            out.note_born(&mut names, &mut born, ids, opp, *zone, at);
                        }
                        KnowledgeSource::Returned { .. } if *seat == opp => {
                            out.note_born(&mut names, &mut born, ids, opp, *zone, at);
                        }
                        KnowledgeSource::CopyOf { from, of } => {
                            let source_at = source_zone(events, at, from);
                            if *seat == opp {
                                let own = source_at.is_some_and(|(owner, _)| owner == opp);
                                out.copies_observer |= !own;
                                if cards.known().is_none() {
                                    out.creations.push(Creation {
                                        at,
                                        capacity: *len,
                                        kind: None,
                                        one_kind: false,
                                        zone: *zone,
                                        source: if own {
                                            CreationSource::SameKind
                                        } else {
                                            CreationSource::None
                                        },
                                        of_observer: !own,
                                    });
                                }
                                out.note_born(&mut names, &mut born, ids, opp, *zone, at);
                            }
                            // 相手のカードがコピー元なら、その時点でそこに居る。
                            if let Some((owner, from_zone)) = source_at
                                && owner == opp
                            {
                                match of {
                                    Reveal::Known(of) => {
                                        for &id in of {
                                            out.require(&mut names, id, at, from_zone, opp, false);
                                        }
                                    }
                                    Reveal::Hidden if *seat == observer => {
                                        for id in ids {
                                            let Some(&kind) = out.kinds.get(id) else {
                                                continue;
                                            };
                                            match from_zone {
                                                ReserveZone::Hand => presence.push((at, kind)),
                                                ReserveZone::Deck => {
                                                    out.require_kind(kind, at, from_zone, false);
                                                }
                                            }
                                        }
                                    }
                                    Reveal::Hidden => {}
                                }
                            }
                        }
                        KnowledgeSource::Drawn { method } if *seat == opp => {
                            if cards.known().is_none() {
                                if redraw {
                                    out.returned_at =
                                        out.hidden_initial_hand.len() + out.slots.len() + len;
                                }
                                let put = out.put_at_once(at);
                                out.slots.extend((0..*len).map(|_| DrawSlot {
                                    at,
                                    method: method.clone(),
                                    kind: if redraw {
                                        SlotKind::Redraw
                                    } else if put {
                                        SlotKind::Burned
                                    } else {
                                        SlotKind::Draw
                                    },
                                }));
                            }
                            if cards.known().is_none()
                                && let Some(&Fate::Put(kind)) = out.puts.fates.get(&at)
                            {
                                out.require_kind(kind, at, ReserveZone::Deck, true);
                            }
                            for &id in ids {
                                out.require(&mut names, id, at, ReserveZone::Deck, opp, true);
                                if let Some(name) = names.get_mut(&id) {
                                    name.in_deck = false;
                                }
                            }
                        }
                        KnowledgeSource::Moved { from } if *seat == opp => {
                            for &id in ids {
                                out.require(&mut names, id, at, *from, opp, true);
                                if let Some(name) = names.get_mut(&id) {
                                    name.in_deck = *zone == ReserveZone::Deck;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                KnowledgeEvent::Leave {
                    seat,
                    from,
                    cards,
                    kinds,
                    ..
                } if *seat == opp => match cards {
                    Reveal::Known(ids) => {
                        for &id in ids {
                            out.require(&mut names, id, at, *from, opp, true);
                            if out.births.contains_key(&id) {
                                out.departures.insert(id, at);
                            }
                        }
                    }
                    // 引いてすぐ場に出た札は、手札の需要ではなく、引くまで山札に残す札として数えた。
                    Reveal::Hidden if out.puts.at_once.contains(&at) => {}
                    Reveal::Hidden => {
                        if let Reveal::Known(kinds) = kinds {
                            for &kind in kinds {
                                out.require_kind(kind, at, *from, true);
                            }
                        }
                    }
                },
                KnowledgeEvent::Burned {
                    seat, method, card, ..
                } if *seat == opp => match card {
                    Reveal::Known(id) => {
                        out.require(&mut names, *id, at, ReserveZone::Deck, opp, true);
                    }
                    Reveal::Hidden => out.slots.push(DrawSlot {
                        at,
                        method: method.clone(),
                        kind: SlotKind::Burned,
                    }),
                },
                KnowledgeEvent::DeckLacks {
                    seat,
                    filter,
                    distinct,
                } if *seat == opp && !*distinct && !filter.reads_cost() => {
                    // 条件が複数ありうるときは、どれに合う札が無いかを言えない。
                    if let Some(filter) = filter.certain() {
                        out.misses.push((at, filter.clone()));
                    }
                }
                // 条件に合う札が山札に無いと分かるのは、1枚以上消滅したときは退出の直後、0枚なら選択の直後。
                KnowledgeEvent::Pick {
                    from:
                        Selector::Zone {
                            seat,
                            zone: ReserveZone::Deck,
                            filter,
                            narrow: Narrow::All,
                        },
                    by: Picker::Effect(_),
                    count: Reveal::Known(count),
                    leaves,
                    ..
                } if *seat == opp && filter.cost.is_none() && (*leaves || *count == 0) => {
                    if *count > 0 {
                        out.deck_counts.push((at, (**filter).clone(), *count));
                    }
                    out.misses
                        .push((at + 1 + usize::from(*count > 0), (**filter).clone()));
                }
                KnowledgeEvent::Pick { from, picked, .. } => match picked {
                    Reveal::Known(ids) => {
                        if let Some((_, zone)) = selector_zone(from) {
                            for &id in ids {
                                out.require(&mut names, id, at, zone, opp, false);
                            }
                        }
                    }
                    Reveal::Hidden => {
                        if let Selector::FuseTarget { seat, card, .. } = from
                            && *seat == opp
                        {
                            presence.push((at, *card));
                        }
                    }
                },
                KnowledgeEvent::Transform {
                    at: selector,
                    from,
                    into,
                    ids,
                    ..
                } => {
                    let touches = selector_zone(selector).is_none_or(|(seat, _)| seat == opp);
                    if touches {
                        // 行き先の見えない変身は、観測者のデッキのカードのコピーでありうる。
                        out.copies_observer |= into.known().is_none();
                        let zone = selector_zone(selector).map_or(ReserveZone::Hand, |(_, z)| z);
                        if let Reveal::Known(from) = from {
                            for &id in from {
                                out.require(&mut names, id, at, zone, opp, true);
                            }
                        }
                        if ids.known().is_none() {
                            out.creations.push(Creation {
                                at,
                                capacity: usize::MAX,
                                kind: into.known().copied(),
                                one_kind: true,
                                zone,
                                source: CreationSource::None,
                                of_observer: false,
                            });
                        }
                        let ids = ids.known().map(Vec::as_slice).unwrap_or_default();
                        out.note_born(&mut names, &mut born, ids, opp, zone, at);
                    }
                }
                KnowledgeEvent::TransformKind {
                    seat,
                    from,
                    into,
                    ids,
                } if *seat == opp => match ids {
                    Reveal::Known(pairs) => {
                        for &(old, new) in pairs {
                            let in_deck = names.get(&old).is_some_and(|n| n.in_deck);
                            if is_name(new) {
                                born.insert(new);
                                let zone = if in_deck {
                                    ReserveZone::Deck
                                } else {
                                    ReserveZone::Hand
                                };
                                out.births.insert(new, (at, zone));
                                names.insert(new, NameState { in_deck });
                            }
                        }
                    }
                    Reveal::Hidden => out.creations.push(Creation {
                        at,
                        capacity: usize::MAX,
                        kind: Some(*into),
                        one_kind: true,
                        zone: ReserveZone::Hand,
                        source: CreationSource::Kind(*from),
                        of_observer: false,
                    }),
                },
                // 手札で働く能力でカードが変身することがある。
                KnowledgeEvent::HandGroupQueued { controller, .. } if *controller == opp => {
                    out.hand_fired = true;
                }
                _ => {}
            }
            out.count_hand(db, events, at, opp, redraw, &mut hand);
            // あるカードだけを残す捨て方で札が残ったら、そのカードが手札にあった。
            if let KnowledgeEvent::Pick {
                count: Reveal::Known(count),
                ..
            } = event
                && *count < hand.held
                && let Some(kept) = only_kept(events, at + 1, opp)
            {
                presence.push((at, kept));
            }
        }
        out.demands.sort_by_key(|d| (d.deadline, d.name, d.kind));
        let unborn = names
            .keys()
            .filter(|id| !born.contains(id))
            .copied()
            .collect();
        out.merge_presence(presence, &born);
        out.count_known_losses();
        out.born = born;
        out.seen = out.forced_initial(&unborn);
        debug_assert!((1..out.slot_count()).all(|slot| out.slot_at(slot - 1) <= out.slot_at(slot)));
        out.add_unheld_of_deck();
        out.set_fits(db, knowledge);
        out
    }

    /// 相手の手札の枚数を更新し、失った札の種類も個体も分からないときに `Loss` を記録する。
    /// 種類か個体が分かる札は既に需要に含まれる。`redraw` はマリガンの引き直し。
    fn count_hand(
        &mut self,
        db: &CardDb,
        events: &[KnowledgeEvent],
        at: usize,
        opp: Seat,
        redraw: bool,
        hand: &mut HandCount,
    ) {
        match &events[at] {
            KnowledgeEvent::Enter {
                seat,
                zone: ReserveZone::Hand,
                source,
                len,
                ..
            } if *seat == opp && !redraw => {
                hand.held += len;
                if !matches!(
                    source,
                    KnowledgeSource::Initial { .. }
                        | KnowledgeSource::Drawn { .. }
                        | KnowledgeSource::Moved {
                            from: ReserveZone::Deck
                        }
                ) {
                    hand.made += len;
                }
            }
            KnowledgeEvent::Enter {
                seat,
                zone: ReserveZone::Deck,
                source:
                    KnowledgeSource::Moved {
                        from: ReserveZone::Hand,
                    },
                len,
                ..
            } if *seat == opp => {
                // 山札へ戻した札は引き直して後の需要を満たせる。失う札にも数えると同じ札を二重に数えうる。
                hand.held = hand.held.saturating_sub(*len);
            }
            KnowledgeEvent::Leave {
                seat,
                to,
                from: ReserveZone::Hand,
                cards,
                kinds,
                len,
                ..
            } if *seat == opp => {
                if cards.known().is_none()
                    && kinds.known().is_none()
                    && !matches!(to, LeaveTo::Played | LeaveTo::Board(_))
                {
                    self.lose(db, events, at, opp, *len, hand);
                }
                if cards.known().is_none() && *len > 0 {
                    let fusing = fusing_kind(events, at, opp);
                    if let Some(kept) = only_kept(events, at, opp) {
                        self.whole_exits.push((at, Some(kept)));
                    } else if *len + usize::from(fusing.is_some()) >= hand.held {
                        self.whole_exits.push((at, fusing));
                    } else if fusing.is_some() && any_material(&events[at - 1]) {
                        self.hand_picks.push(HandPick {
                            at,
                            from: hand.held - 1,
                            len: *len,
                            fusing,
                        });
                    }
                }
                let born = cards.known().map_or(0, |ids| {
                    ids.iter().filter(|id| self.births.contains_key(id)).count()
                });
                hand.made = hand.made.saturating_sub(born);
                hand.held = hand.held.saturating_sub(*len);
            }
            KnowledgeEvent::Transform {
                at: selector,
                from: Reveal::Hidden,
                ids: Reveal::Hidden,
                ..
            } => {
                if let Some((lost_at, len, from)) = turned_from(events, at, opp, selector) {
                    if len < usize::MAX && from_whole_hand(from) {
                        self.hand_picks.push(HandPick {
                            at: lost_at,
                            from: hand.held,
                            len,
                            fusing: None,
                        });
                    }
                    self.losses.push(Loss {
                        at: lost_at,
                        len,
                        kinds: matching_kinds(db, from),
                        held: hand.held,
                        made: hand.made,
                        turned: hand.turned,
                        known: 0,
                        // この変身に対応する `Creation` は直前に追加済み。
                        creation: self.creations.len().checked_sub(1),
                    });
                    hand.turned = hand.turned.saturating_add(len.min(hand.held));
                }
            }
            // 手札の種類ごとの変身は、何枚変わったかが分からない。
            KnowledgeEvent::TransformKind {
                seat,
                ids: Reveal::Hidden,
                ..
            } if *seat == opp => hand.turned = hand.held,
            _ => {}
        }
        hand.made = hand.made.min(hand.held);
        hand.turned = hand.turned.min(hand.held);
    }

    /// 失う札の候補のうち、手札にあるだけで満たせる需要に既に数えた分を求める。
    fn count_known_losses(&mut self) {
        for loss in &mut self.losses {
            loss.known = self
                .demands
                .iter()
                .filter(|d| d.presence && d.deadline < loss.at && loss.fits(d.kind))
                .count();
        }
    }

    /// `at` で捨てたか消滅した手札のうち、個体も種類も分からない `len` 枚を記録する。
    /// 直前に手札から選んだ場合、選択の時点で条件に合う札が手札に要る。
    fn lose(
        &mut self,
        db: &CardDb,
        events: &[KnowledgeEvent],
        at: usize,
        opp: Seat,
        len: usize,
        hand: &HandCount,
    ) {
        // 手札に残る札の選択を直後の退出に結び付けない。
        let picked = at
            .checked_sub(1)
            .filter(|&before| moves_picked(&events[before]))
            .and_then(|before| hand_pick(events, before, opp).map(|(_, filter)| (before, filter)));
        self.losses.push(Loss {
            at: picked.map_or(at, |(before, _)| before),
            len,
            kinds: picked.and_then(|(_, filter)| matching_kinds(db, filter)),
            held: hand.held,
            made: hand.made,
            turned: hand.turned,
            known: 0,
            creation: None,
        });
    }

    /// 名指される需要に、使った時の値が合う枠を持たせる。合う枠が無ければ、範囲を持たない。
    fn set_fits(&mut self, db: &CardDb, knowledge: &PlayerKnowledge) {
        let judged = range::judge(db, knowledge, self);
        for demand in &mut self.demands {
            let Some(judged) = demand.name.and_then(|name| judged.get(&name)) else {
                continue;
            };
            let fit: Slots = judged
                .iter()
                .filter(|j| j.verdict != range::Verdict::Unfit)
                .map(|j| j.slot)
                .collect();
            demand.fit = (!fit.is_empty()).then_some(fit);
        }
    }

    /// 公開で生まれた相手の個体を記録する。デッキに入った札を手札で使うには、先に引く必要がある。
    fn note_born(
        &mut self,
        names: &mut BTreeMap<InstanceId, NameState>,
        born: &mut BTreeSet<InstanceId>,
        ids: &[InstanceId],
        opp: Seat,
        zone: ReserveZone,
        at: usize,
    ) {
        for &id in ids.iter().filter(|id| id.hidden_owner() == Some(opp)) {
            born.insert(id);
            self.births.insert(id, (at, zone));
            self.departures.remove(&id);
            names.insert(
                id,
                NameState {
                    in_deck: zone == ReserveZone::Deck,
                },
            );
        }
    }

    /// 手札にあればよい札の需要を、後で同じ種類の札を使い切る需要にまとめる。該当する需要が無ければ1件追加する。
    ///
    /// 同じ札で両方を満たせるので、二重に数えない。手札に必要な時点が複数あれば、最も早いものに合わせる。
    /// `born` の個体を名指す需要とはまとめない。手札に必要な時点では、その個体がまだ生まれていないことがある。
    pub(super) fn merge_presence(
        &mut self,
        mut presence: Vec<Presence>,
        born: &BTreeSet<InstanceId>,
    ) {
        presence.sort_unstable();
        for (at, kind) in presence {
            let used = self
                .demands
                .iter_mut()
                .filter(|d| {
                    d.kind == kind
                        && !d.presence
                        && d.deadline > at
                        && !d.name.is_some_and(|name| born.contains(&name))
                })
                .min_by_key(|d| d.deadline);
            if let Some(used) = used {
                used.present_by = used.present_by.min(at);
                self.unheld.push(Demand::new(kind, at, None));
            } else if !self.demands.iter().any(|d| d.presence && d.kind == kind) {
                let mut demand = Demand::new(kind, at, None);
                demand.presence = true;
                self.demands.push(demand);
            } else {
                self.unheld.push(Demand::new(kind, at, None));
            }
        }
        self.demands.sort_by_key(|d| (d.deadline, d.name, d.kind));
    }

    /// 山札に必要な札を、出どころを決める対象に加える。手札の需要が名指す個体と公開で生まれた個体は除く。
    fn add_unheld_of_deck(&mut self) {
        let mut counted: BTreeSet<InstanceId> =
            self.demands.iter().filter_map(|d| d.name).collect();
        for hold in &self.deck_holds {
            let fresh = hold
                .name
                .is_none_or(|name| !self.born.contains(&name) && counted.insert(name));
            if fresh {
                self.unheld.push(Demand::new(hold.kind, hold.at, hold.name));
            }
        }
        self.unheld.sort_by_key(|d| (d.deadline, d.name, d.kind));
    }

    /// 出来事 `at` の時点で `zone` に必要な個体 `id` を記録する。`consumes` は山札の札をその出来事で使い切るかどうか。
    fn require(
        &mut self,
        names: &mut BTreeMap<InstanceId, NameState>,
        id: InstanceId,
        at: usize,
        zone: ReserveZone,
        opp: Seat,
        consumes: bool,
    ) {
        if id.hidden_owner() != Some(opp) {
            return;
        }
        let kind = self.kinds.get(&id).copied();
        let name = names.entry(id).or_insert(NameState { in_deck: true });
        match zone {
            ReserveZone::Hand => {
                if name.in_deck
                    && let Some(kind) = kind
                {
                    self.demands.push(Demand::new(kind, at, Some(id)));
                }
                name.in_deck = false;
            }
            ReserveZone::Deck => {
                if let Some(kind) = kind {
                    self.deck_holds.push(Hold {
                        at,
                        kind,
                        name: Some(id),
                        consumes,
                    });
                }
                name.in_deck = true;
            }
        }
    }

    /// 名前の分からない1枚が、出来事 `at` の時点で `zone` に要る。
    fn require_kind(&mut self, kind: CardId, at: usize, zone: ReserveZone, consumes: bool) {
        match zone {
            ReserveZone::Hand => self.demands.push(Demand::new(kind, at, None)),
            ReserveZone::Deck => self.deck_holds.push(Hold {
                at,
                kind,
                name: None,
                consumes,
            }),
        }
    }

    /// 相手の初期のデッキに必ずあるカード。数えて言える分だけを入れる。
    fn forced_initial(&self, unborn: &BTreeSet<InstanceId>) -> CardCounts {
        let mut by_kind = CardCounts::new();
        for id in unborn {
            if let Some(&kind) = self.kinds.get(id) {
                *by_kind.entry(kind).or_default() += 1;
            }
        }
        let mut seen = CardCounts::new();
        for (kind, n) in by_kind {
            // 作る手段が何も無ければ、名前の数だけ要る。
            // あるときは、作れず、コピー元にもならない種類の最初の1枚だけが初期のデッキから来る。
            let forced = if !self.may_create(kind) {
                n
            } else {
                usize::from(!self.creatable.contains(&kind) && !self.may_copy_observer(kind))
            };
            if forced > 0 {
                seen.insert(kind, forced);
            }
        }
        for &kind in &self.known_initial {
            *seen.entry(kind).or_default() += 1;
        }
        seen
    }

    /// 初期デッキが `deck` の対局で `kind` が手に入りうるか。偽ならこのデッキでは需要を満たせない。
    pub(super) fn obtainable(&self, kind: CardId, deck: &CardCounts) -> bool {
        deck.contains_key(&kind)
            || (self.may_create(kind)
                && (self.creatable.contains(&kind) || self.may_copy_observer(kind)))
    }

    /// 観測者の札の中に `kind` がありうるか。見えた札とデッキのリストに無ければ、コピー元にはまずならない。
    pub(super) fn observer_may_hold(&self, kind: CardId) -> bool {
        self.observer_cards.contains(&kind) || self.observer_deck.contains(&kind)
    }

    fn may_copy_observer(&self, kind: CardId) -> bool {
        self.copies_observer && self.observer_cards.contains(&kind)
    }

    /// 名前の無い `kind` の個体が、相手の手札かデッキに作られうるか。
    fn may_create(&self, kind: CardId) -> bool {
        self.creations
            .iter()
            .any(|c| c.kind.is_none_or(|made| made == kind))
            || (self.hand_fired && self.hand_targets.contains(&kind))
    }

    /// 手札で `source` が `kind` に変身するなら、`source` が手札に要る期限。
    /// 期限までに変身に必要な回数だけ能力が働くよう、起点をさかのぼる。
    pub(super) fn hand_transform_deadline(
        db: &CardDb,
        knowledge: &PlayerKnowledge,
        source: &HandSource,
        before: usize,
    ) -> Option<usize> {
        let opp = knowledge.seat().other();
        let events = &knowledge.events()[..before];
        let fires: Vec<usize> = events
            .iter()
            .enumerate()
            .filter_map(|(i, event)| {
                let KnowledgeEvent::HandGroupQueued {
                    controller,
                    origin,
                    subject,
                    ..
                } = event
                else {
                    return None;
                };
                let actor = hand_origin_actor(origin, *subject, events, i, *controller);
                (*controller == opp && may_fire(db, origin, opp, actor, source.trigger))
                    .then_some(i)
            })
            .collect();
        fires
            .len()
            .checked_sub(source.required as usize)
            .map(|i| fires[i])
    }
}

/// 手札の誘発を起こした個体のIDを公開記録から求める。
pub(super) fn hand_origin_actor(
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

/// `at` の出来事が `seat` の手札からの見えない選択なら、選んだまとまりと条件。
fn hand_pick(events: &[KnowledgeEvent], at: usize, seat: Seat) -> Option<(GroupRef, &Selector)> {
    match events.get(at)? {
        KnowledgeEvent::Pick {
            from,
            out,
            picked: Reveal::Hidden,
            ..
        } if selector_zone(from) == Some((seat, ReserveZone::Hand)) => Some((*out, from)),
        _ => None,
    }
}

/// `at` の退出が、あるカードだけを残して手札をすべて出したものなら、残したカード。
fn only_kept(events: &[KnowledgeEvent], at: usize, seat: Seat) -> Option<CardId> {
    let (_, from) = hand_pick(events, at.checked_sub(1)?, seat)?;
    match from {
        Selector::Zone {
            filter,
            narrow: Narrow::Except(kept),
            ..
        } if **filter == CardFilter::ANY => Some(*kept),
        _ => None,
    }
}

/// `at` の出来事の `selector` が指す札の席と領域。まとまりは、それを作った選択か、札を加えた出来事までたどる。
fn source_zone(
    events: &[KnowledgeEvent],
    at: usize,
    selector: &Selector,
) -> Option<(Seat, ReserveZone)> {
    let (Selector::Group(group) | Selector::Element { group, .. }) = selector else {
        return selector_zone(selector);
    };
    (0..at).rev().find_map(|i| match &events[i] {
        KnowledgeEvent::Pick { from, out, .. } if out == group => {
            Some(source_zone(events, i, from))
        }
        KnowledgeEvent::Enter {
            group: made,
            seat,
            zone,
            ..
        } if made == group => Some(Some((*seat, *zone))),
        _ => None,
    })?
}

/// 選択と直後の退出を結び付けてよいか。プレイヤーの選択は `leaves` によらず候補に含める。
fn moves_picked(event: &KnowledgeEvent) -> bool {
    match event {
        KnowledgeEvent::Pick {
            by, leaves, count, ..
        } => matches!(by, Picker::Player(_)) || (*leaves && *count != Reveal::Known(0)),
        _ => false,
    }
}

/// 相手の手札で変身元の札が必要になる出来事の番号、枚数の上限、選択条件を返す。
///
/// 選択と変身の間に別の出来事が入るので、まとまりのIDで選択をたどる。
/// 手札からの選択にたどり着けなければ、手札に加えた札か能力を持つ札自身の変身とみなし、引いた札の需要は足さない。
fn turned_from<'a>(
    events: &'a [KnowledgeEvent],
    at: usize,
    seat: Seat,
    selector: &'a Selector,
) -> Option<(usize, usize, &'a Selector)> {
    match selector {
        Selector::Group(group) | Selector::Element { group, .. } => {
            let mut picks = (0..at).filter_map(|i| {
                hand_pick(events, i, seat)
                    .filter(|(out, _)| out == group)
                    .map(|(_, from)| (i, from))
            });
            let (first, from) = picks.next()?;
            let len = match (selector, from) {
                (Selector::Element { .. }, _) => 1,
                // 選択フェーズの選択は、1件で1枚。
                (_, Selector::Choice { .. }) => 1 + picks.count(),
                // 効果の選択は、何枚選んだかが分からない。
                _ => usize::MAX,
            };
            Some((first, len, from))
        }
        Selector::Zone { .. } | Selector::Choice { .. } | Selector::FuseTarget { .. } => {
            (selector_zone(selector) == Some((seat, ReserveZone::Hand))).then_some((
                at,
                usize::MAX,
                selector,
            ))
        }
    }
}

/// 直前の選択が【融合】なら、融合する札の種類。その札自身は素材にできない。
fn fusing_kind(events: &[KnowledgeEvent], at: usize, seat: Seat) -> Option<CardId> {
    events[..at]
        .iter()
        .rev()
        .map_while(|event| match event {
            KnowledgeEvent::Pick { from, .. } => Some(from),
            _ => None,
        })
        .find_map(|from| match from {
            Selector::FuseTarget {
                seat: owner, card, ..
            } if *owner == seat => Some(*card),
            Selector::Zone { .. }
            | Selector::Choice { .. }
            | Selector::Group(_)
            | Selector::Element { .. }
            | Selector::FuseTarget { .. } => None,
        })
}

/// 【融合】の素材にできるカードに制限が無いか。
fn any_material(event: &KnowledgeEvent) -> bool {
    matches!(
        event,
        KnowledgeEvent::Pick {
            from: Selector::Choice {
                filter: ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe,
                }),
                ..
            },
            ..
        } if *tribe == Tribes::default()
    )
}

/// 手札のどの札でも選べるか。
fn from_whole_hand(from: &Selector) -> bool {
    match from {
        Selector::Zone { filter, narrow, .. } => {
            **filter == CardFilter::ANY && *narrow == Narrow::All
        }
        Selector::Choice {
            filter: ChoiceFilter::AllyHandCard,
            exclude,
            ..
        } => exclude.is_empty(),
        Selector::Choice { .. }
        | Selector::Group(_)
        | Selector::Element { .. }
        | Selector::FuseTarget { .. } => false,
    }
}

/// 選択条件に合う種類。コストは印刷された値で判定する。条件が無い場合や、種類だけでは候補を絞れない場合は `None`。
fn matching_kinds(db: &CardDb, from: &Selector) -> Option<BTreeSet<CardId>> {
    let kinds = |fits: &dyn Fn(&CardDef) -> bool| {
        db.iter()
            .filter(|def| fits(def))
            .map(|def| def.id)
            .collect()
    };
    match from {
        Selector::Zone {
            filter,
            narrow: Narrow::All,
            ..
        } if **filter != CardFilter::ANY => Some(kinds(&|def| filter.matches_at(def, def.cost))),
        Selector::Choice { filter, .. } if *filter != ChoiceFilter::AllyHandCard => {
            Some(kinds(&|def| {
                filter.matches_reserve_card(db, &ReserveCard::new(InstanceId(0), def.id))
            }))
        }
        Selector::Zone { .. }
        | Selector::Choice { .. }
        | Selector::Group(_)
        | Selector::Element { .. }
        | Selector::FuseTarget { .. } => None,
    }
}

/// 選択の席と領域（`Selector` が持つとき）。
pub(super) fn selector_zone(selector: &Selector) -> Option<(Seat, ReserveZone)> {
    match selector {
        Selector::Zone { seat, zone, .. } | Selector::Choice { seat, zone, .. } => {
            Some((*seat, *zone))
        }
        Selector::Group(_) | Selector::Element { .. } | Selector::FuseTarget { .. } => None,
    }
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
        | KnowledgeEvent::DeckLacks { .. }
        | KnowledgeEvent::PutFromGroup { .. }
        | KnowledgeEvent::HandGroupResolved { .. }
        | KnowledgeEvent::HiddenOptions { .. }
        | KnowledgeEvent::Random { .. } => {}
    }
}

/// 記録の終わりに観測者の手札とデッキに居る札。
///
/// 選択の途中のプレイはまだ記録に無いので、手札から取り除いた札も数える。
fn own_cards(knowledge: &PlayerKnowledge) -> impl Iterator<Item = &ReserveCard> {
    let playing =
        knowledge
            .board()
            .pending
            .as_ref()
            .and_then(|pending| match &pending.activation {
                Activation::Play { card, .. } => Some(card),
                Activation::Evolve { .. } | Activation::Engage { .. } | Activation::Fuse { .. } => {
                    None
                }
            });
    let own = knowledge.own();
    own.hand.iter().chain(own.deck.iter()).chain(playing)
}

/// 観測者の個体ごとの、手札かデッキに居たと分かる最後の出来事。
///
/// 後で手札かデッキの個体として名指されるなら、それより前の見えない移動で出てはいない。
fn own_present(knowledge: &PlayerKnowledge) -> BTreeMap<InstanceId, usize> {
    let observer = knowledge.seat();
    let mut present: BTreeMap<InstanceId, usize> = BTreeMap::new();
    present.extend(own_cards(knowledge).map(|c| (c.id, usize::MAX)));
    let mut note = |ids: &[InstanceId], at: usize| {
        for &id in ids {
            let last = present.entry(id).or_default();
            *last = (*last).max(at);
        }
    };
    let ours = |selector: &Selector| selector_zone(selector).is_some_and(|(s, _)| s == observer);
    for (at, event) in knowledge.events().iter().enumerate() {
        match event {
            KnowledgeEvent::Leave {
                seat,
                cards: Reveal::Known(ids),
                ..
            } if *seat == observer => note(ids, at),
            KnowledgeEvent::Enter {
                seat,
                source: KnowledgeSource::Drawn { .. } | KnowledgeSource::Moved { .. },
                cards: Reveal::Known(ids),
                ..
            } if *seat == observer => note(ids, at),
            KnowledgeEvent::Enter {
                source:
                    KnowledgeSource::CopyOf {
                        from,
                        of: Reveal::Known(of),
                    },
                ..
            } if ours(from) => note(of, at),
            KnowledgeEvent::Burned {
                seat,
                card: Reveal::Known(id),
                ..
            } if *seat == observer => note(&[*id], at),
            KnowledgeEvent::Pick {
                from,
                picked: Reveal::Known(ids),
                ..
            } if ours(from) => note(ids, at),
            KnowledgeEvent::Transform {
                at: selector,
                from: Reveal::Known(ids),
                ..
            } if ours(selector) => note(ids, at),
            KnowledgeEvent::TransformKind {
                seat,
                ids: Reveal::Known(pairs),
                ..
            } if *seat == observer => {
                for &(old, _) in pairs {
                    note(&[old], at);
                }
            }
            _ => {}
        }
    }
    present
}

fn may_fire(
    db: &CardDb,
    origin: &HandOrigin,
    controller: Seat,
    actor: Option<InstanceId>,
    trigger: cardsim_core::Trigger,
) -> bool {
    origin.fires(db, InstanceId::NONE, controller, actor, Zone::HAND, trigger)
}

/// 観測者の手札かデッキにあったカードは、どの経路で加わったものも相手のコピー元に数える。
/// 【結晶】で場に出るアミュレットは本体とは別のカードなので、場に出た形も数える [rule:crystal.board-card]。
/// 【アクセラレート】でプレイしたスペルは場からコピーできないので、その形は数えない。
fn observer_cards(
    knowledge: &PlayerKnowledge,
    kinds: &BTreeMap<InstanceId, CardId>,
) -> BTreeSet<CardId> {
    let observer = knowledge.seat();
    let held = kinds
        .iter()
        .filter(|(id, _)| id.hidden_owner() != Some(observer.other()))
        .map(|(_, &kind)| kind);
    let forms = knowledge.events().iter().filter_map(|event| match event {
        KnowledgeEvent::Leave {
            seat,
            played:
                Some(PublicPlay {
                    played_as,
                    entry: Some(_),
                    ..
                }),
            ..
        } if *seat == observer => *played_as,
        _ => None,
    });
    held.chain(forms).collect()
}

/// 知識から分かる個体の種類。個体の種類は生まれてから終わるまで変わらない。
fn known_kinds(knowledge: &PlayerKnowledge) -> BTreeMap<InstanceId, CardId> {
    let mut kinds: BTreeMap<InstanceId, CardId> = BTreeMap::new();
    kinds.extend(own_cards(knowledge).map(|c| (c.id, c.card())));
    let mut copies: Vec<(InstanceId, InstanceId)> = Vec::new();
    for event in knowledge.events() {
        match event {
            KnowledgeEvent::Enter {
                source,
                cards: Reveal::Known(ids),
                ..
            } => match source {
                KnowledgeSource::Initial {
                    card: Reveal::Known(kind),
                }
                | KnowledgeSource::Generated {
                    card: Reveal::Known(kind),
                }
                | KnowledgeSource::Returned { card: kind } => {
                    kinds.extend(ids.iter().map(|&id| (id, *kind)));
                }
                KnowledgeSource::CopyOf {
                    of: Reveal::Known(of),
                    ..
                } => copies.extend(of.iter().copied().zip(ids.iter().copied())),
                _ => {}
            },
            KnowledgeEvent::Leave {
                cards: Reveal::Known(ids),
                kinds: Reveal::Known(published),
                ..
            } => kinds.extend(ids.iter().copied().zip(published.iter().copied())),
            KnowledgeEvent::Burned {
                card: Reveal::Known(id),
                kind: Reveal::Known(kind),
                ..
            } => {
                kinds.insert(*id, *kind);
            }
            KnowledgeEvent::TransformKind {
                from,
                into,
                ids: Reveal::Known(pairs),
                ..
            } => {
                for &(old, new) in pairs {
                    kinds.insert(old, *from);
                    kinds.insert(new, *into);
                }
            }
            KnowledgeEvent::Transform {
                into: Reveal::Known(into),
                ids: Reveal::Known(ids),
                ..
            } => kinds.extend(ids.iter().map(|&id| (id, *into))),
            KnowledgeEvent::HandGroupQueued {
                snapshot: Reveal::Known(list),
                ..
            } => kinds.extend(list.iter().copied()),
            KnowledgeEvent::Pick {
                from: Selector::FuseTarget { card, .. },
                picked: Reveal::Known(ids),
                ..
            } => kinds.extend(ids.iter().map(|&id| (id, *card))),
            _ => {}
        }
    }
    // コピーは元と同じ種類。後の出来事で分かった種類を、どちらの向きにも写す。
    for &(of, copy) in copies.iter().rev() {
        if let Some(&kind) = kinds.get(&copy) {
            kinds.insert(of, kind);
        }
    }
    for &(of, copy) in &copies {
        if let Some(&kind) = kinds.get(&of) {
            kinds.insert(copy, kind);
        }
    }
    kinds
}

/// 引いた直後の「その中の…すべてを場に出す」から分かる、引いた札のこと。
#[derive(Clone, Debug, Default)]
struct Puts {
    /// 手札に来た出来事ごとの、来た札について分かること。
    fates: BTreeMap<usize, Fate>,
    /// 場に出した退出の出来事ごとの、出した札のまとまり。
    from: BTreeMap<usize, GroupRef>,
    /// `fates` の `Put` で場に出た退出の出来事。
    at_once: BTreeSet<usize>,
}

#[derive(Clone, Debug)]
enum Fate {
    /// 1枚だけ来て、場に出た札の種類。
    Put(CardId),
    /// どれも場に出なかった札が合わない条件。
    Stayed(Vec<CardFilter>),
}

impl Puts {
    /// 何枚かのうち一部だけが場に出たときは、どの札が残ったか決まらないので `fates` に挙げない（その食い違いは検査が見つける）。
    fn read(events: &[KnowledgeEvent]) -> Self {
        let mut entered: BTreeMap<GroupRef, (usize, usize)> = BTreeMap::new();
        let mut gathered: BTreeMap<GroupRef, &[GroupRef]> = BTreeMap::new();
        let mut left: BTreeMap<InstanceId, (usize, Option<CardId>)> = BTreeMap::new();
        let mut out = Self::default();
        for (at, event) in events.iter().enumerate() {
            match event {
                KnowledgeEvent::Enter { group, len, .. } => {
                    entered.insert(*group, (at, *len));
                }
                KnowledgeEvent::Leave {
                    to: LeaveTo::Board(unit),
                    kinds,
                    ..
                } => {
                    let kind = kinds.known().and_then(|kinds| kinds.first().copied());
                    left.insert(*unit, (at, kind));
                }
                KnowledgeEvent::Gathered {
                    group,
                    from: Some(from),
                    ..
                } => {
                    gathered.insert(*group, from);
                }
                KnowledgeEvent::PutFromGroup {
                    group,
                    filter,
                    units,
                    all,
                } => {
                    let leaves: Vec<(usize, Option<CardId>)> = units
                        .iter()
                        .filter_map(|unit| left.get(unit))
                        .copied()
                        .collect();
                    out.from
                        .extend(leaves.iter().map(|&(leave, _)| (leave, *group)));
                    let arrived: Vec<(usize, usize)> = gathered
                        .get(group)
                        .into_iter()
                        .flat_map(|from| from.iter())
                        .filter_map(|group| entered.get(group))
                        .copied()
                        .collect();
                    match (arrived.as_slice(), leaves.as_slice()) {
                        (&[(draw, 1)], &[(leave, Some(kind))]) => {
                            out.fates.insert(draw, Fate::Put(kind));
                            out.at_once.insert(leave);
                        }
                        // 手札でのコストは後の変更で動くので、コストの条件は種類だけでは決められない。
                        (arrived, []) if *all && filter.cost.is_none() => {
                            for &(draw, _) in arrived {
                                if let Fate::Stayed(filters) = out
                                    .fates
                                    .entry(draw)
                                    .or_insert_with(|| Fate::Stayed(Vec::new()))
                                {
                                    filters.push(filter.clone());
                                }
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec;

    use cardsim_core::CardKind;

    use super::*;

    const CHEAP: CardId = CardId::new(1);
    const EXPENSIVE: CardId = CardId::new(2);

    fn db() -> CardDb {
        let mut db = CardDb::new();
        for (id, cost) in [(CHEAP, 1), (EXPENSIVE, 3)] {
            db.insert(CardDef {
                id,
                name: "demand test".into(),
                kind: CardKind::Follower,
                cost,
                ..Default::default()
            });
        }
        db
    }

    fn hand(filter: CardFilter, narrow: Narrow) -> Selector {
        Selector::Zone {
            seat: Seat::Second,
            zone: ReserveZone::Hand,
            filter: Box::new(filter),
            narrow,
        }
    }

    fn pick(by: Picker, count: Reveal<usize>, leaves: bool) -> KnowledgeEvent {
        KnowledgeEvent::Pick {
            from: hand(CardFilter::ANY, Narrow::All),
            by,
            out: GroupRef::public(0),
            picked: Reveal::Hidden,
            count,
            leaves,
            required: false,
        }
    }

    #[test]
    fn a_narrowed_pick_is_not_a_pick_from_the_whole_hand() {
        assert!(from_whole_hand(&hand(CardFilter::ANY, Narrow::All)));
        for narrow in [Narrow::LowestCost, Narrow::Leftmost(2)] {
            assert!(
                !from_whole_hand(&hand(CardFilter::ANY, narrow)),
                "{narrow:?}"
            );
        }
    }

    #[test]
    fn a_narrowed_pick_does_not_name_the_matching_kinds() {
        let db = db();
        let cheap = CardFilter {
            max_original_cost: Some(2),
            ..CardFilter::ANY
        };
        assert_eq!(
            matching_kinds(&db, &hand(cheap.clone(), Narrow::All)),
            Some(BTreeSet::from([CHEAP]))
        );
        for narrow in [Narrow::LowestCost, Narrow::Leftmost(2)] {
            assert_eq!(
                matching_kinds(&db, &hand(cheap.clone(), narrow)),
                None,
                "{narrow:?}"
            );
        }
    }

    #[test]
    fn only_a_pick_whose_cards_move_is_tied_to_the_next_leave() {
        let own = Picker::Effect(Seat::Second);
        let random = Picker::Random(Seat::Second);
        let cases = vec![
            (
                pick(Picker::Player(Seat::Second), Reveal::Known(1), false),
                true,
            ),
            (pick(own, Reveal::Known(2), true), true),
            (pick(random, Reveal::Known(1), true), true),
            (pick(own, Reveal::Known(2), false), false),
            (pick(random, Reveal::Hidden, false), false),
            (pick(own, Reveal::Known(0), true), false),
        ];
        for (event, moves) in cases {
            assert_eq!(moves_picked(&event), moves, "{event:?}");
        }
    }
}
