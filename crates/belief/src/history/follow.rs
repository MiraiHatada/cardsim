//! 渡された経歴のとおりに選んで進め直し、どの選択でも本当の値が選べるかを調べる。
//!
//! 抽選と異なるのは選び手だけ。進め直しと渡された経歴では個体IDが異なるので、出来事を積むたびに両者を突き合わせて対応表を作る。

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{
    CardDb, CardId, EnterSource, Event, HandOrigin, InstanceId, ReserveMutation, ReserveZone, Rng,
    Seat, Selector, Trace,
};

use super::Generator;
use super::choose::{ChoiceKind, Chooser, Site};
use super::demand::{Analysis, Demand};
use super::origin::{self, Origin, Plan};
use super::select::{Dead, Estimate, Memory, Trail, pickable};
use super::walk::Walk;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal};
use crate::prior::{KnownList, count_cards};
use crate::{ApproxKind, Approximation, Hypothesis, Replay, check};

/// 出どころの選び方を、本当の経歴に合うものが出るまで替える回数の上限。
const ORIGINS: usize = 256;

/// 候補の生成手順に沿って渡された経歴をたどった結果。
#[derive(Clone, Debug, Default)]
pub struct Followed {
    /// 本当の値を選べなかった箇所。記録に無い条件を推測で補った箇所は `approximated` に分ける。
    pub shut_out: Option<ShutOut>,
    /// 記録に無い条件を芯が推測で埋めた所のうち、本当の値と違った所。
    pub approximated: Vec<Approximation>,
    /// 本当の選択に下限の重みを使った所。出どころについては、試した範囲で経歴に合う組があり、そのすべてに行き先の無い需要がある場合。
    pub floored: Vec<(ChoiceKind, usize)>,
    /// 本当の経歴をたどる途中で、どの選択肢でも条件を満たせなかった箇所。推測だけを外せば満たせた箇所は含まない。
    /// 候補作りの条件が本当の経歴と食い違う印で、失敗ではない。
    pub unplaceable: Vec<(ChoiceKind, usize)>,
}

/// 本当の値が選べなかった所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShutOut {
    /// 知識の出来事の番号。
    pub at: usize,
    /// 選択の種類。進め直しが選ぶ前後で行き止まりになったときは `None`。
    pub choice: Option<ChoiceKind>,
    /// 本当の値と選択肢。
    pub detail: String,
}

impl core::fmt::Display for ShutOut {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "event {}", self.at)?;
        if let Some(choice) = self.choice {
            write!(f, " choice {choice:?}")?;
        }
        write!(f, ": {}", self.detail)
    }
}

impl Generator<'_> {
    /// 候補を作る手順で `truth` の経歴をたどれるかを調べる。候補は作らない。
    /// `truth` には観測者の知識を取り出した対局の [`Hypothesis::from_truth`] の結果を渡す。
    pub fn follow(&self, truth: &Hypothesis) -> Followed {
        let refused = |detail: String| Followed {
            shut_out: Some(ShutOut {
                at: 0,
                choice: None,
                detail,
            }),
            ..Followed::default()
        };
        let deck = truth.opponent_deck.clone();
        if let Err(error) = self.sample_deck(&KnownList::new(deck.clone()), &mut Rng::new(0)) {
            return refused(format!("the true deck is refused: {error}"));
        }
        let record = Record::new(&self.knowledge, &self.analysis, truth);
        if record.public.len() != self.knowledge.events().len() {
            return refused(format!(
                "the history has {} observed events, the knowledge {}",
                record.public.len(),
                self.knowledge.events().len()
            ));
        }
        let memory = Memory::default();
        let mut trail = Trail::default();
        let counts = count_cards(deck.iter().copied());
        let needed = record.needed_kinds(&deck);
        // 出どころを決める前に、作る種類が経歴と合う選び方を深さ優先で探す。
        let mut script: Vec<usize> = Vec::new();
        let mut tries = 0;
        // 経歴に合うが、行き先の無い需要を持つ最初の組。
        let mut stranded = None;
        let (plan, mut chooser) = loop {
            let mut chooser = Truth::new(self.db, &self.analysis, &record, &needed, script);
            let plan = origin::choose(
                &self.analysis,
                &self.transforms,
                &counts,
                &memory,
                &mut chooser,
                &mut trail,
            );
            tries += 1;
            let fits = !chooser.violated && covers(&plan, &needed);
            if fits && plan.unplaced.is_none() {
                break (plan, chooser);
            }
            let next = (tries < ORIGINS).then(|| chooser.next_script()).flatten();
            // 経歴に合う組にすべて印が付いていれば、最初に合った組で進める。
            // どの組も合わなければ、最後の組で進めてどこで締め出したかを調べる。
            let Some(next) = next else {
                break stranded.unwrap_or((plan, chooser));
            };
            if fits && stranded.is_none() {
                stranded = Some((plan, chooser));
            }
            script = next;
        };
        // 抽選ではこの組も下限の確率でそのまま採用する。
        if let Some(at) = plan.unplaced
            && !chooser.violated
            && covers(&plan, &needed)
        {
            chooser.floored.push((ChoiceKind::Origin, at));
        }
        let walked = Walk::new(
            self.db,
            &self.knowledge,
            &self.analysis,
            &deck,
            plan,
            &memory,
            &mut chooser,
            &mut trail,
        )
        .and_then(Walk::run);
        let walked = match walked {
            Ok(walked) => walked,
            Err(dead) => {
                let at = chooser.at;
                let shut_out = chooser.shut_out.take().unwrap_or_else(|| ShutOut {
                    at,
                    choice: None,
                    detail: format!(
                        "the walk stopped ({dead:?}); the true event is {:?}",
                        record.public.get(at)
                    ),
                });
                return chooser.finished(Some(shut_out));
            }
        };
        if chooser.drain().is_err() {
            let shut_out = chooser.shut_out.take();
            return chooser.finished(shut_out);
        }
        if let Some(&(_, kind, at)) = chooser
            .substituted
            .iter()
            .find(|(id, ..)| record.published.contains(id))
        {
            let shut_out = ShutOut {
                at,
                choice: Some(ChoiceKind::HiddenKind),
                detail: format!("a kind that is published later was only guessed ({kind:?})"),
            };
            return chooser.finished(Some(shut_out));
        }
        let mut completed = Trace::new();
        for event in walked.completed {
            completed.push(event);
        }
        let report = check(
            self.db,
            &self.knowledge,
            &Hypothesis {
                opponent_deck: deck,
                completed,
            },
        );
        let shut_out = (!report.passed()).then(|| ShutOut {
            at: report.failures[0].at,
            choice: None,
            detail: format!(
                "the followed history fails the check: {:?}",
                report.failures
            ),
        });
        chooser.finished(shut_out)
    }
}

/// 必要な種類をすべて、該当する出来事で作る計画になっているか。
fn covers(plan: &Plan, needed: &[(usize, CardId)]) -> bool {
    needed.iter().all(|(at, kind)| {
        plan.created
            .get(at)
            .is_some_and(|kinds| kinds.contains(kind))
    })
}

/// 経歴を、知識の出来事と持ち主だけが知る段に分けたもの。
struct Record<'t> {
    observer: Seat,
    /// 知識の出来事と1対1の出来事。観測者の `Private` は包みを外す。
    public: Vec<&'t Event>,
    /// `public` の同じ番号の出来事の後に続く、相手だけが知る出来事。
    private: Vec<Vec<&'t Event>>,
    /// 知識の中の名前から経歴の個体IDへの対応表。
    names: BTreeMap<InstanceId, InstanceId>,
    /// 経歴の個体の種類。
    kinds: BTreeMap<InstanceId, CardId>,
    /// 観測者が種類を知ることになる経歴の個体。
    published: BTreeSet<InstanceId>,
    /// 生成・コピー・変身で作った経歴の個体と、作った出来事の番号。
    made: BTreeMap<InstanceId, usize>,
    /// 見えずに配られた相手の初期の手札とデッキの種類。出来事の順。
    initial_hand: Vec<CardId>,
    initial_deck: Vec<CardId>,
}

impl<'t> Record<'t> {
    fn new(knowledge: &PlayerKnowledge, analysis: &Analysis, truth: &'t Hypothesis) -> Self {
        let observer = knowledge.seat();
        let mut record = Self {
            observer,
            public: Vec::new(),
            private: Vec::new(),
            names: BTreeMap::new(),
            kinds: BTreeMap::new(),
            published: BTreeSet::new(),
            made: BTreeMap::new(),
            initial_hand: Vec::new(),
            initial_deck: Vec::new(),
        };
        for event in truth.completed.events() {
            match event {
                Event::Private { owner, .. } if *owner != observer => {
                    record.note_kinds(event);
                    if let Some(after) = record.private.last_mut() {
                        after.push(event);
                    }
                }
                Event::Private { event, .. } => {
                    record.note_kinds(event);
                    record.public.push(event);
                    record.private.push(Vec::new());
                }
                _ => {
                    record.note_kinds(event);
                    record.public.push(event);
                    record.private.push(Vec::new());
                }
            }
        }
        for (at, (known, &event)) in knowledge
            .events()
            .iter()
            .zip(&record.public.clone())
            .enumerate()
        {
            record.note_names(known, event);
            record.note_made(at, event);
        }
        for (name, id) in &record.names {
            if analysis.kinds.contains_key(name) {
                record.published.insert(*id);
            }
        }
        record
    }

    fn note_kinds(&mut self, event: &Event) {
        match event {
            Event::Private { event, .. } => self.note_kinds(event),
            Event::Enter {
                seat,
                zone,
                source,
                cards,
                ..
            } => {
                for (i, &id) in cards.truth.iter().enumerate() {
                    let kind = match source {
                        EnterSource::Initial { card } => Some(card.truth),
                        EnterSource::Generated { card } | EnterSource::Returned { card } => {
                            Some(*card)
                        }
                        EnterSource::CopyOf { of, .. } => {
                            of.truth.get(i).and_then(|of| self.kinds.get(of)).copied()
                        }
                        EnterSource::Drawn { .. } | EnterSource::Moved { .. } => None,
                    };
                    if let Some(kind) = kind {
                        self.kinds.insert(id, kind);
                    }
                }
                // 観測者がコピーした札は、元の個体が分からなくても種類が分かる。
                if let EnterSource::CopyOf { of, .. } = source
                    && *seat == self.observer
                    && cards.known_to.contains(self.observer)
                {
                    self.published.extend(of.truth.iter().copied());
                }
                if let EnterSource::Initial { card } = source
                    && *seat != self.observer
                    && !card.known_to.contains(self.observer)
                {
                    let pile = match zone {
                        ReserveZone::Hand => &mut self.initial_hand,
                        ReserveZone::Deck => &mut self.initial_deck,
                    };
                    pile.extend(cards.truth.iter().map(|_| card.truth));
                }
            }
            Event::Leave { cards, kinds, .. } => {
                if kinds.known_to.contains(self.observer) || cards.known_to.contains(self.observer)
                {
                    self.published.extend(cards.truth.iter().copied());
                }
            }
            Event::Burned { card, kind, .. } => {
                if kind.known_to.contains(self.observer) {
                    self.published.insert(card.truth);
                }
            }
            Event::Transform { into, ids, .. } => {
                for &id in &ids.truth {
                    self.kinds.insert(id, into.truth);
                }
            }
            Event::TransformKind { into, ids, .. } => {
                for &(_, new) in &ids.truth {
                    self.kinds.insert(new, *into);
                }
            }
            _ => {}
        }
    }

    fn note_made(&mut self, at: usize, event: &Event) {
        let ids: Vec<InstanceId> = match event {
            Event::Enter {
                source: EnterSource::Generated { .. } | EnterSource::CopyOf { .. },
                cards,
                ..
            } => cards.truth.clone(),
            Event::Transform { ids, .. } => ids.truth.clone(),
            Event::TransformKind { ids, .. } => ids.truth.iter().map(|&(_, new)| new).collect(),
            _ => return,
        };
        self.made.extend(ids.into_iter().map(|id| (id, at)));
    }

    fn note_names(&mut self, known: &KnowledgeEvent, truth: &Event) {
        let mut all = |names: &Reveal<Vec<InstanceId>>, ids: &[InstanceId]| {
            if let Reveal::Known(names) = names {
                self.names
                    .extend(names.iter().copied().zip(ids.iter().copied()));
            }
        };
        match (known, truth) {
            (
                KnowledgeEvent::Enter { cards, source, .. },
                Event::Enter {
                    source: true_source,
                    cards: ids,
                    ..
                },
            ) => {
                all(cards, &ids.truth);
                if let (KnowledgeSource::CopyOf { of, .. }, EnterSource::CopyOf { of: ids, .. }) =
                    (source, true_source)
                {
                    all(of, &ids.truth);
                }
            }
            (KnowledgeEvent::Leave { cards, .. }, Event::Leave { cards: ids, .. })
            | (KnowledgeEvent::Gathered { cards, .. }, Event::Gathered { cards: ids, .. }) => {
                all(cards, &ids.truth);
            }
            (KnowledgeEvent::Pick { picked, .. }, Event::Pick { picked: ids, .. }) => {
                all(picked, &ids.truth);
            }
            (KnowledgeEvent::Burned { card, .. }, Event::Burned { card: id, .. }) => {
                if let Reveal::Known(name) = card {
                    self.names.insert(*name, id.truth);
                }
            }
            (KnowledgeEvent::Rekey { from, .. }, Event::Rekey { from: id, .. }) => {
                if let Reveal::Known(name) = from {
                    self.names.insert(*name, id.truth);
                }
            }
            (
                KnowledgeEvent::Transform { from, ids, .. },
                Event::Transform {
                    from: true_from,
                    ids: true_ids,
                    ..
                },
            ) => {
                all(from, &true_from.truth);
                all(ids, &true_ids.truth);
            }
            (
                KnowledgeEvent::TransformKind { ids, .. },
                Event::TransformKind { ids: true_ids, .. },
            ) => {
                if let Reveal::Known(pairs) = ids {
                    for (&(old, new), &(true_old, true_new)) in pairs.iter().zip(&true_ids.truth) {
                        self.names.insert(old, true_old);
                        self.names.insert(new, true_new);
                    }
                }
            }
            (
                KnowledgeEvent::HandGroupQueued {
                    snapshot, subject, ..
                },
                Event::HandGroupQueued {
                    snapshot: true_snapshot,
                    subject: true_subject,
                    ..
                },
            ) => {
                if let Reveal::Known(list) = snapshot {
                    for (&(name, _), &(id, _)) in list.iter().zip(&true_snapshot.truth) {
                        self.names.insert(name, id);
                    }
                }
                if let (Some(name), Some(id)) = (subject, true_subject) {
                    self.names.insert(*name, *id);
                }
            }
            _ => {}
        }
    }

    /// 非公開で作られ、後で種類が判明した札のうち、デッキリストに無いものを作った出来事と種類。
    /// デッキリストからの抽選では選べないため、出どころを決める段階でその出来事に種類を割り当てる必要がある。
    fn needed_kinds(&self, deck: &[CardId]) -> Vec<(usize, CardId)> {
        self.public
            .iter()
            .enumerate()
            .filter_map(|(at, event)| {
                let (kind, ids) = match event {
                    Event::Enter {
                        source: EnterSource::Generated { card },
                        cards,
                        ..
                    } if !cards.known_to.contains(self.observer) => (*card, &cards.truth),
                    Event::Transform { into, ids, .. }
                        if !into.known_to.contains(self.observer) =>
                    {
                        (into.truth, &ids.truth)
                    }
                    _ => return None,
                };
                (!deck.contains(&kind) && ids.iter().any(|id| self.published.contains(id)))
                    .then_some((at, kind))
            })
            .collect()
    }

    /// `at` 番の出来事で作る札の種類。
    fn created(&self, at: usize) -> Vec<CardId> {
        match self.public.get(at) {
            Some(Event::Enter {
                source: EnterSource::Generated { card },
                ..
            }) => [*card].into(),
            Some(Event::Enter {
                source: EnterSource::CopyOf { of, .. },
                ..
            }) => of
                .truth
                .iter()
                .filter_map(|id| self.kinds.get(id).copied())
                .collect(),
            Some(Event::Transform { into, .. }) => [into.truth].into(),
            _ => Vec::new(),
        }
    }
}

/// 経歴のとおりに選ぶ。
struct Truth<'r, 't, 'a> {
    analysis: &'r Analysis,
    record: &'r Record<'t>,
    /// 出どころを決める段階で割り当てる必要がある出来事と種類。
    needed: &'r [(usize, CardId)],
    at: usize,
    /// 進め直しの個体IDから経歴の個体IDへの対応表。
    to_truth: BTreeMap<InstanceId, InstanceId>,
    to_core: BTreeMap<InstanceId, InstanceId>,
    /// 経歴の側の手札と山札。
    replay: Replay<'a>,
    /// 積んだ知識の出来事の数。
    next: usize,
    /// 直前の出来事に続く、相手だけが知る出来事のうち、まだ照合していないもの。
    hidden: VecDeque<&'t Event>,
    shut_out: Option<ShutOut>,
    approximated: Vec<Approximation>,
    floored: Vec<(ChoiceKind, usize)>,
    unplaceable: Vec<(ChoiceKind, usize)>,
    /// 推測で差し替えた種類の、次に積む出来事。
    pending: Option<ApproxKind>,
    /// 推測で差し替えた種類の個体。
    substituted: Vec<(InstanceId, ApproxKind, usize)>,
    /// 出どころの選び方。何番目の選択で何番目を選ぶか。
    script: Vec<usize>,
    /// 出どころの選択ごとの選択肢の数。
    widths: Vec<usize>,
    /// 作る所ごとに当てた種類。
    planned: BTreeMap<usize, Vec<CardId>>,
    /// どの出どころも経歴に合わない需要があった。
    violated: bool,
}

impl<'r, 't, 'a> Truth<'r, 't, 'a> {
    fn new(
        db: &'a CardDb,
        analysis: &'r Analysis,
        record: &'r Record<'t>,
        needed: &'r [(usize, CardId)],
        script: Vec<usize>,
    ) -> Self {
        Self {
            analysis,
            record,
            needed,
            at: 0,
            to_truth: BTreeMap::new(),
            to_core: BTreeMap::new(),
            replay: Replay::new(db, &[]),
            next: 0,
            hidden: VecDeque::new(),
            shut_out: None,
            approximated: Vec::new(),
            floored: Vec::new(),
            unplaceable: Vec::new(),
            pending: None,
            substituted: Vec::new(),
            script,
            widths: Vec::new(),
            planned: BTreeMap::new(),
            violated: false,
        }
    }

    /// 次に試す出どころの選び方。
    fn next_script(&self) -> Option<Vec<usize>> {
        let mut script = self.script.clone();
        script.resize(self.widths.len(), 0);
        while let Some(last) = script.pop() {
            if last + 1 < self.widths[script.len()] {
                script.push(last + 1);
                return Some(script);
            }
        }
        None
    }

    fn finished(self, shut_out: Option<ShutOut>) -> Followed {
        Followed {
            shut_out,
            approximated: self.approximated,
            floored: self.floored,
            unplaceable: self.unplaceable,
        }
    }

    /// 締め出しを記録して、進め直しを止める。最初の1つだけを残す。
    fn fail(&mut self, choice: Option<ChoiceKind>, detail: String) -> Dead {
        let at = self.at;
        self.shut_out.get_or_insert(ShutOut { at, choice, detail });
        Dead::Other
    }

    fn truth_event(&self) -> Option<&'t Event> {
        self.record.public.get(self.at).copied()
    }

    /// この箇所で選ぶべき経歴上の個体ID。
    fn wanted(&self, site: Site) -> Option<InstanceId> {
        if let Site::Name(name) = site {
            return self.record.names.get(&name).copied();
        }
        match (site, self.truth_event()?) {
            (Site::Draw(i) | Site::Leave(i), Event::Enter { cards, .. })
            | (Site::Leave(i), Event::Leave { cards, .. }) => cards.truth.get(i).copied(),
            (
                Site::CopySource(i),
                Event::Enter {
                    source: EnterSource::CopyOf { of, .. },
                    ..
                },
            ) => of.truth.get(i).copied(),
            (Site::Pick(i), Event::Pick { picked, .. }) => picked.truth.get(i).copied(),
            (Site::Burned, Event::Burned { card, .. }) => Some(card.truth),
            _ => None,
        }
    }

    fn describe(&self, id: InstanceId) -> String {
        match self.record.kinds.get(&id) {
            Some(&kind) => format!("{}:{:?}", id.0, kind),
            None => format!("{}", id.0),
        }
    }

    /// 重みから選びうることを確かめ、下限まで上げた選択を数える。
    fn weigh(
        &mut self,
        choice: ChoiceKind,
        index: usize,
        odds: &Estimate,
        what: impl FnOnce() -> String,
    ) -> Result<usize, Dead> {
        if !pickable(&odds.weights, index) {
            let detail = format!("{} has weight zero in {:?}", what(), odds.weights);
            return Err(self.fail(Some(choice), detail));
        }
        if odds.raised[index] {
            self.floored.push((choice, self.at));
        }
        if odds.unplaceable {
            self.unplaceable.push((choice, self.at));
        }
        Ok(index)
    }

    fn bind(&mut self, core: InstanceId, truth: InstanceId) -> bool {
        match (self.to_truth.get(&core), self.to_core.get(&truth)) {
            (Some(&bound), _) => bound == truth,
            (None, Some(_)) => false,
            (None, None) => {
                self.to_truth.insert(core, truth);
                self.to_core.insert(truth, core);
                true
            }
        }
    }

    fn bind_all(&mut self, core: &[InstanceId], truth: &[InstanceId]) -> bool {
        core.len() == truth.len() && core.iter().zip(truth).all(|(&c, &t)| self.bind(c, t))
    }

    /// 変身の組は、並びが山札の位置で変わりうるので、元の個体で合わせる。
    fn bind_pairs(
        &mut self,
        core: &[(InstanceId, InstanceId)],
        truth: &[(InstanceId, InstanceId)],
    ) -> bool {
        core.len() == truth.len()
            && core.iter().all(|&(old, new)| {
                let Some(&old) = self.to_truth.get(&old) else {
                    return false;
                };
                truth
                    .iter()
                    .find(|&&(o, _)| o == old)
                    .is_some_and(|&(_, t)| self.bind(new, t))
            })
    }

    /// 進め直しの出来事が、経歴の出来事と同じか。個体は対応表で付け替えて比べる。
    fn same(&mut self, core: &Event, truth: &Event, replay: &Replay<'_>) -> bool {
        match (core, truth) {
            (
                Event::Enter {
                    seat,
                    zone,
                    at,
                    source,
                    cards,
                    ..
                },
                Event::Enter {
                    seat: true_seat,
                    zone: true_zone,
                    at: true_at,
                    source: true_source,
                    cards: true_cards,
                    ..
                },
            ) => {
                let source = match (source, true_source) {
                    (EnterSource::Initial { card }, EnterSource::Initial { card: t }) => {
                        card.truth == t.truth
                    }
                    (EnterSource::Generated { card }, EnterSource::Generated { card: t })
                    | (EnterSource::Returned { card }, EnterSource::Returned { card: t }) => {
                        card == t
                    }
                    (EnterSource::Drawn { method }, EnterSource::Drawn { method: t }) => {
                        method == t
                    }
                    (EnterSource::CopyOf { of, .. }, EnterSource::CopyOf { of: t, .. }) => {
                        self.bind_all(&of.truth, &t.truth)
                    }
                    (EnterSource::Moved { from }, EnterSource::Moved { from: t }) => from == t,
                    _ => false,
                };
                // 山札には順序が無いので位置は比べない。
                seat == true_seat
                    && zone == true_zone
                    && (*zone == ReserveZone::Deck || at == true_at)
                    && source
                    && self.bind_all(&cards.truth, &true_cards.truth)
            }
            (
                Event::Leave {
                    seat,
                    to,
                    from,
                    played,
                    cards,
                    kinds,
                },
                Event::Leave {
                    seat: true_seat,
                    to: true_to,
                    from: true_from,
                    played: true_played,
                    cards: true_cards,
                    kinds: true_kinds,
                },
            ) => {
                seat == true_seat
                    && to == true_to
                    && from == true_from
                    && played == true_played
                    && self.bind_all(&cards.truth, &true_cards.truth)
                    && kinds.truth == true_kinds.truth
            }
            (
                Event::Burned {
                    seat,
                    method,
                    card,
                    kind,
                },
                Event::Burned {
                    seat: true_seat,
                    method: true_method,
                    card: true_card,
                    kind: true_kind,
                },
            ) => {
                seat == true_seat
                    && method == true_method
                    && self.bind(card.truth, true_card.truth)
                    && kind.truth == true_kind.truth
            }
            (Event::Gathered { cards, .. }, Event::Gathered { cards: t, .. }) => {
                self.bind_all(&cards.truth, &t.truth)
            }
            (
                Event::Pick {
                    count,
                    by,
                    picked,
                    leaves,
                    required,
                    ..
                },
                Event::Pick {
                    count: true_count,
                    by: true_by,
                    picked: true_picked,
                    leaves: true_leaves,
                    required: true_required,
                    ..
                },
            ) => {
                count.truth == true_count.truth
                    && by == true_by
                    && leaves == true_leaves
                    && required == true_required
                    && self.bind_all(&picked.truth, &true_picked.truth)
            }
            (
                Event::Mutate { at, op },
                Event::Mutate {
                    at: true_at,
                    op: true_op,
                },
            ) => op == true_op && self.same_targets(at, true_at, replay),
            (
                Event::Rekey { from, to },
                Event::Rekey {
                    from: t,
                    to: true_to,
                },
            ) => to == true_to && self.bind(from.truth, t.truth),
            (
                Event::Transform {
                    from, into, ids, ..
                },
                Event::Transform {
                    from: true_from,
                    into: true_into,
                    ids: true_ids,
                    ..
                },
            ) => {
                let pairs: Vec<_> = from
                    .truth
                    .iter()
                    .copied()
                    .zip(ids.truth.iter().copied())
                    .collect();
                let true_pairs: Vec<_> = true_from
                    .truth
                    .iter()
                    .copied()
                    .zip(true_ids.truth.iter().copied())
                    .collect();
                into.truth == true_into.truth && self.bind_pairs(&pairs, &true_pairs)
            }
            (
                Event::TransformKind {
                    seat,
                    from,
                    into,
                    ids,
                },
                Event::TransformKind {
                    seat: true_seat,
                    from: true_from,
                    into: true_into,
                    ids: true_ids,
                },
            ) => {
                seat == true_seat
                    && from == true_from
                    && into == true_into
                    && self.bind_pairs(&ids.truth, &true_ids.truth)
            }
            (
                Event::HandGroupQueued {
                    controller,
                    origin,
                    snapshot,
                    subject,
                    public,
                    ..
                },
                Event::HandGroupQueued {
                    controller: true_controller,
                    origin: true_origin,
                    snapshot: true_snapshot,
                    subject: true_subject,
                    public: true_public,
                    ..
                },
            ) => {
                controller == true_controller
                    && self.same_origin(*controller, origin, true_origin)
                    && public == true_public
                    && snapshot.truth.len() == true_snapshot.truth.len()
                    && snapshot
                        .truth
                        .iter()
                        .zip(&true_snapshot.truth)
                        .all(|(&(id, card), &(t, true_card))| card == true_card && self.bind(id, t))
                    && match (subject, true_subject) {
                        (Some(id), Some(t)) => self.bind(*id, *t),
                        (id, t) => id == t,
                    }
            }
            (
                Event::HandGroupResolved {
                    controller,
                    origin,
                    public,
                    ..
                },
                Event::HandGroupResolved {
                    controller: true_controller,
                    origin: true_origin,
                    public: true_public,
                    ..
                },
            ) => {
                controller == true_controller
                    && self.same_origin(*controller, origin, true_origin)
                    && public == true_public
            }
            (
                Event::HiddenOptions {
                    owner,
                    n,
                    options,
                    active,
                    ..
                },
                Event::HiddenOptions {
                    owner: true_owner,
                    n: true_n,
                    options: true_options,
                    active: true_active,
                    ..
                },
            ) => {
                owner == true_owner
                    && n == true_n
                    && options == true_options
                    && active == true_active
            }
            (
                Event::Random {
                    class,
                    seat,
                    n,
                    value,
                    drew,
                },
                Event::Random {
                    class: true_class,
                    seat: true_seat,
                    n: true_n,
                    value: true_value,
                    drew: true_drew,
                },
            ) => {
                class == true_class
                    && seat == true_seat
                    && n.truth == true_n.truth
                    && value.truth == true_value.truth
                    && drew == true_drew
            }
            (Event::DrawMissed { .. }, Event::DrawMissed { .. }) => core == truth,
            _ => false,
        }
    }

    /// 起点が同じか。相手のターン終了時の条件の判定結果（`settled`）は比べない。
    /// 進め直しで選ぶ値ではなく、公開の値から判定し直すため。
    fn same_origin(&self, controller: Seat, core: &HandOrigin, truth: &HandOrigin) -> bool {
        match (core, truth) {
            (HandOrigin::OwnTurnEnd { .. }, HandOrigin::OwnTurnEnd { .. })
                if controller != self.record.observer =>
            {
                true
            }
            _ => core == truth,
        }
    }

    fn same_targets(&self, core: &Selector, truth: &Selector, replay: &Replay<'_>) -> bool {
        let (Some(core), Some(truth)) = (targets(replay, core), targets(&self.replay, truth))
        else {
            return false;
        };
        let mut core: Vec<Option<InstanceId>> = core
            .iter()
            .map(|id| self.to_truth.get(id).copied())
            .collect();
        let mut truth: Vec<Option<InstanceId>> = truth.into_iter().map(Some).collect();
        core.sort_unstable();
        truth.sort_unstable();
        core == truth
    }

    fn apply_truth(&mut self, event: &Event) -> Result<(), Dead> {
        match self.replay.apply(event) {
            Ok(()) => Ok(()),
            Err(error) => {
                let detail = format!("the history does not replay: {error}");
                Err(self.fail(None, detail))
            }
        }
    }

    fn compare(&mut self, core: &Event, truth: &Event, replay: &Replay<'_>) -> Result<(), Dead> {
        if !self.same(core, truth, replay) {
            let detail = format!("the walk recorded {core:?}, the history {truth:?}");
            return Err(self.fail(None, detail));
        }
        if let Some(kind) = self.pending.take() {
            let new: &[InstanceId] = match truth {
                Event::Enter { cards, .. } => &cards.truth,
                Event::Transform { ids, .. } => &ids.truth,
                _ => &[],
            };
            let at = self.at;
            self.substituted
                .extend(new.iter().map(|&id| (id, kind, at)));
        }
        self.apply_truth(truth)
    }

    /// 相手だけが知る出来事のうち、次に札を変えるものを返す。どの札も変えない段は記録に積んで読み飛ばす。
    fn next_hidden(&mut self) -> Result<Option<&'t Event>, Dead> {
        while let Some(event) = self.hidden.pop_front() {
            let inner = match event {
                Event::Private { event, .. } => event,
                _ => event,
            };
            if !changes_nothing(inner, &self.replay) {
                return Ok(Some(event));
            }
            self.apply_truth(event)?;
        }
        Ok(None)
    }

    /// 相手だけが知る出来事のうち、進め直しで再現しなかったものが残っていないか確かめる。
    fn drain(&mut self) -> Result<(), Dead> {
        match self.next_hidden()? {
            Some(left) => {
                let detail = format!("the walk missed the hidden step {left:?}");
                Err(self.fail(None, detail))
            }
            None => Ok(()),
        }
    }
}

fn targets(replay: &Replay<'_>, selector: &Selector) -> Option<Vec<InstanceId>> {
    let positions = replay.resolve(selector).ok()?;
    Some(
        positions
            .into_iter()
            .map(|(seat, zone, i)| {
                let reserve = &replay.reserves()[seat.index()];
                match zone {
                    ReserveZone::Hand => reserve.hand[i].id,
                    ReserveZone::Deck => reserve.deck[i].id,
                }
            })
            .collect(),
    )
}

/// 相手だけが知る段のうち、どの札も変えないもの。
fn changes_nothing(event: &Event, replay: &Replay<'_>) -> bool {
    match event {
        Event::Gathered { .. } => true,
        Event::Mutate { at, .. } => targets(replay, at).is_some_and(|ids| ids.is_empty()),
        _ => false,
    }
}

impl Chooser for Truth<'_, '_, '_> {
    fn begin(&mut self, at: usize) {
        self.at = at;
    }

    fn individual(
        &mut self,
        site: Site,
        candidates: &[InstanceId],
        odds: Option<&Estimate>,
    ) -> Result<usize, Dead> {
        let choice = site.kind();
        let Some(wanted) = self.wanted(site) else {
            let detail = format!("the true event has no value: {:?}", self.truth_event());
            return Err(self.fail(Some(choice), detail));
        };
        let found = candidates
            .iter()
            .position(|c| self.to_truth.get(c) == Some(&wanted));
        let Some(index) = found else {
            let options: Vec<String> = candidates
                .iter()
                .map(|c| {
                    self.to_truth
                        .get(c)
                        .map_or_else(|| format!("unbound {}", c.0), |&t| self.describe(t))
                })
                .collect();
            let detail = format!(
                "{} is not among the options {options:?}; the true event is {:?}",
                self.describe(wanted),
                self.truth_event()
            );
            return Err(self.fail(Some(choice), detail));
        };
        match odds {
            Some(odds) => {
                let what = self.describe(wanted);
                self.weigh(choice, index, odds, || what)
            }
            None => Ok(index),
        }
    }

    fn initial_card(
        &mut self,
        index: usize,
        rest: &[CardId],
        odds: &Estimate,
    ) -> Result<usize, Dead> {
        let wanted = self.record.initial_hand.get(index).copied();
        let Some(found) = wanted.and_then(|kind| rest.iter().position(|&c| c == kind)) else {
            let detail = format!("{wanted:?} is not among the undealt cards {rest:?}");
            return Err(self.fail(Some(ChoiceKind::InitialHand), detail));
        };
        self.weigh(ChoiceKind::InitialHand, found, odds, || {
            format!("{wanted:?}")
        })
    }

    fn initial_deck(&mut self, rest: &mut [CardId]) {
        let mut have = rest.to_vec();
        let mut want = self.record.initial_deck.clone();
        have.sort_unstable();
        want.sort_unstable();
        // 集まりが違うときは並べ替えない。積むときの突き合わせで締め出しになる。
        if have == want {
            for (slot, &kind) in rest.iter_mut().rev().zip(&self.record.initial_deck) {
                *slot = kind;
            }
        }
    }

    fn origin(&mut self, demand: &Demand, options: &[(usize, Origin)], weights: &[f64]) -> usize {
        let kind = demand.kind;
        let fits = |origin: Origin| match origin {
            Origin::Created(i) => {
                let creation = &self.analysis.creations[i];
                let created = self.record.created(creation.at);
                if creation.kind.is_some() || created.is_empty() {
                    return true;
                }
                let count = |kinds: &[CardId]| kinds.iter().filter(|&&k| k == kind).count();
                if creation.one_kind {
                    created.contains(&kind)
                } else {
                    let planned = self.planned.get(&creation.at).map_or(0, |p| count(p));
                    planned < count(&created)
                }
            }
            Origin::Deck | Origin::HandTransform { .. } | Origin::Unplanned { .. } => true,
        };
        let mut allowed: Vec<usize> = (0..options.len())
            .filter(|&i| pickable(weights, i) && fits(options[i].1))
            .collect();
        let unmet = |at: usize| {
            self.needed.contains(&(at, kind))
                && !self.planned.get(&at).is_some_and(|p| p.contains(&kind))
        };
        // 個体を名指す需要は、経歴上の出どころを先に試す。ほかは札を作る出来事を優先する。
        let individual = demand.name.and_then(|name| self.record.names.get(&name));
        allowed.sort_by_key(|&i| {
            let origin = options[i].1;
            let true_source = individual.is_some_and(|id| match origin {
                Origin::Created(c) => {
                    self.record.made.get(id) == Some(&self.analysis.creations[c].at)
                }
                Origin::Deck => !self.record.made.contains_key(id),
                _ => false,
            });
            let rank = match origin {
                // 後の需要で総当たりになる前に、種類の割り当てが必須で未確定の出来事を優先する。
                Origin::Created(c) if unmet(self.analysis.creations[c].at) => 0,
                Origin::Created(_) => 1,
                Origin::Unplanned { born: Some(_) } => 2,
                Origin::Deck => 3,
                Origin::HandTransform { .. } => 4,
                Origin::Unplanned { born: None } => 5,
            };
            (!true_source, rank)
        });
        if allowed.is_empty() {
            self.violated = true;
            return 0;
        }
        let step = self.widths.len();
        self.widths.push(allowed.len());
        let index = allowed[self
            .script
            .get(step)
            .copied()
            .unwrap_or(0)
            .min(allowed.len() - 1)];
        if let Origin::Created(i) = options[index].1 {
            let creation = &self.analysis.creations[i];
            if creation.kind.is_none() {
                self.planned.entry(creation.at).or_default().push(kind);
            }
        }
        index
    }

    fn unplanned_kind(
        &mut self,
        approx: ApproxKind,
        deck_kinds: &[CardId],
    ) -> Result<CardId, Dead> {
        let Some(&kind) = self.record.created(self.at).first() else {
            let detail = format!("the true event creates no card: {:?}", self.truth_event());
            return Err(self.fail(Some(ChoiceKind::HiddenKind), detail));
        };
        // デッキのリストに無い種類は抽選では作れない。最後まで見えなければ、推測で違ってよい。
        if !deck_kinds.contains(&kind) {
            self.approximated.push(Approximation {
                kind: approx,
                at: self.at,
            });
            self.pending = Some(approx);
        }
        Ok(kind)
    }

    fn hidden_options(
        &mut self,
        changes: &[Vec<ReserveMutation>],
        n: usize,
        unaffected: bool,
    ) -> Result<Vec<usize>, Dead> {
        let observed: Vec<ReserveMutation> = self
            .hidden
            .iter()
            .filter_map(|event| match event {
                Event::Private { event, .. } => match &**event {
                    Event::Mutate { op, .. } if !changes_nothing(event, &self.replay) => {
                        Some(op.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let count = n.min(changes.len());
        let found = combinations(changes.len(), count)
            .into_iter()
            .find(|picked| {
                (unaffected && observed.is_empty())
                    || picked
                        .iter()
                        .flat_map(|&i| changes[i].iter())
                        .eq(observed.iter())
            });
        match found {
            Some(picked) => Ok(picked),
            None => {
                let detail = format!("no choice of options makes {observed:?} out of {changes:?}");
                Err(self.fail(Some(ChoiceKind::HiddenOption), detail))
            }
        }
    }

    fn gathered(&mut self, guess: Vec<InstanceId>) -> Vec<InstanceId> {
        let Some(Event::Gathered { cards, .. }) = self.truth_event() else {
            return guess;
        };
        let ids: Option<Vec<InstanceId>> = cards
            .truth
            .iter()
            .map(|id| self.to_core.get(id).copied())
            .collect();
        // 進め直しに居ない個体は、積むときの突き合わせで締め出しになる。
        let Some(ids) = ids else { return guess };
        if ids != guess {
            self.approximated.push(Approximation {
                kind: ApproxKind::GatheredGuess,
                at: self.at,
            });
        }
        ids
    }

    fn materials(&mut self, guess: Vec<CardId>) -> Vec<CardId> {
        let Some(Event::Mutate {
            op: ReserveMutation::Fuse { materials, .. },
            ..
        }) = self.truth_event()
        else {
            return guess;
        };
        // 推測で埋めてよいのは種類だけ。順だけの違いは差し替えず、突き合わせで締め出しにする。
        let sorted = |kinds: &[CardId]| {
            let mut kinds = kinds.to_vec();
            kinds.sort_unstable();
            kinds
        };
        if sorted(materials) == sorted(&guess) {
            return guess;
        }
        self.approximated.push(Approximation {
            kind: ApproxKind::FuseMaterials,
            at: self.at,
        });
        materials.clone()
    }

    fn count(&mut self, guess: usize) -> usize {
        let Some(Event::Pick { count, .. }) = self.truth_event() else {
            return guess;
        };
        let count = count.truth;
        if count != guess {
            self.approximated.push(Approximation {
                kind: ApproxKind::PickCount,
                at: self.at,
            });
        }
        count
    }

    fn observe(&mut self, event: &Event, replay: &Replay<'_>) -> Result<(), Dead> {
        match event {
            Event::Private { owner, event } if *owner != self.record.observer => {
                if changes_nothing(event, replay) {
                    return Ok(());
                }
                let Some(Event::Private { event: truth, .. }) = self.next_hidden()? else {
                    let detail = format!("the history has no hidden step for {event:?}");
                    return Err(self.fail(None, detail));
                };
                self.compare(event, truth, replay)
            }
            _ => {
                self.drain()?;
                let Some(&truth) = self.record.public.get(self.next) else {
                    let detail = format!("the history ends before {event:?}");
                    return Err(self.fail(None, detail));
                };
                self.hidden = self.record.private[self.next].iter().copied().collect();
                self.next += 1;
                self.compare(event, truth, replay)
            }
        }
    }
}

/// `len` 個から `count` 個を選ぶ番号の組。番号は昇順。
fn combinations(len: usize, count: usize) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = [Vec::new()].into();
    for _ in 0..count {
        all = all
            .into_iter()
            .flat_map(|picked| {
                let start = picked.last().map_or(0, |&i| i + 1);
                (start..len).map(move |i| {
                    let mut next = picked.clone();
                    next.push(i);
                    next
                })
            })
            .collect();
    }
    all
}
