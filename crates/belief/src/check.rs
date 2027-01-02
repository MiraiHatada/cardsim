//! 仮説の検査器。
//!
//! 生成のモジュールを呼ばない。
//! 仮説（相手のデッキのリストと、隠れた値を埋めた記録）が、観測者の知識と矛盾しないかを、知識の出来事をたどりながら調べる。
//! `cardsim-core` の純粋な計算（たどり直し・コスト・フィルター）は共有する。
//! 計算できない項目は、落ちたことにも通ったことにもせず、未検査として種類と位置で返す。

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    CardDb, CardId, DrawFilter, DrawMethod, EnterSource, EntryView, Event, Game, GroupRef,
    InstanceId, LeaveTo, ReserveCard, ReserveMutation, ReserveZone, Seat, Selector, Trace,
    UnordMap,
};

use crate::hand::option_changes;
use crate::knowledge::{KnowledgeEvent, KnowledgeSource, PlayerKnowledge, Reveal, project};
use crate::{HandStep, Replay};

/// 観測者の知識に対する仮説。相手のデッキのリストと、知識の隠れた値をすべて埋めた記録。
#[derive(Clone, Debug)]
pub struct Hypothesis {
    /// 相手のデッキのリスト（初期の個体のカードの種類、昇順）。
    pub opponent_deck: Vec<CardId>,
    /// 知識の出来事と1対1に対応する、隠れた値を埋めた出来事（隠れた個体ごとの `CardId` を含む）。
    pub completed: Trace,
}

impl Hypothesis {
    /// 真の対局から作る真の仮説。観測者が結果を知らない乱数の出来事は、知識に無いので落とす。
    pub fn from_truth(game: &Game, observer: Seat) -> Option<Self> {
        let truth = game.trace()?;
        let mut completed = Trace::new();
        let mut opponent_deck = Vec::new();
        for event in truth.events() {
            if let Event::Random { value, .. } = event
                && !value.known_to.contains(observer)
            {
                continue;
            }
            // ターンの始まりは知識の出来事ではない。
            if matches!(event, Event::TurnStart { .. }) {
                continue;
            }
            if let Event::Enter {
                seat,
                source: EnterSource::Initial { card },
                ..
            } = event
                && *seat != observer
            {
                opponent_deck.push(card.truth);
            }
            completed.push(event.clone());
        }
        opponent_deck.sort_unstable();
        Some(Self {
            opponent_deck,
            completed,
        })
    }
}

/// 落ちた検査の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CheckKind {
    /// 仮説の記録を射影したものが、知識の出来事と違う。
    Projection,
    /// 初期の個体のカードの種類が、相手のデッキのリストと違う。
    DeckList,
    /// 公開された個体の種類が、仮説の個体の種類と違う。
    PublishedKind,
    /// 絞って引いた個体が、絞りの条件に適合しない。
    FilteredDraw,
    /// 引く直前の仮説のデッキに、引いたカードよりコストが高く条件にも適合するカードがある [rule:deck.draw-highest-cost]。
    NotHighestCost,
    /// 引けなかったときに、その時点の仮説のデッキに適合するカードが残っている。
    FilteredMiss,
    /// 「その中の…すべてを場に出す」で出た札がまとまりに無いか、合う札が手札に残っている [rule:draw.summon-drawn]。
    PutFromGroup,
    /// 隠れて捨てられた札が、捨てられたときに能力が働いて両者に分かるはずのカード [rule:discard.hidden]。
    SilentDiscard,
    /// 払ったPPが、仮説の種類とその個体に届いた操作から決まる値と違う。
    Payment,
    /// プレイした形（【エンハンス】・別の形）が、仮説の種類から合法でない。
    PlayForm,
    /// 場に出たユニットの画面に出る値が、仮説の個体の状態と違う。
    EntryValues,
    /// 観測者の手札のカードが、観測者が知る本人のカードと違う。
    OwnHand,
    /// 手札の枚数が公開の枚数と違う。
    HandSize,
    /// デッキの枚数が公開の枚数と違う。
    DeckSize,
    /// 起点グループの個体が、仮説のたどり直した状態から決まる個体と違う。
    HandGroup,
    /// 持ち主だけが知る出来事が仮説の手札で能力を働かせた結果と違う [rule:visible.hand-events]。
    /// または、手札・デッキで変身した個体が、仮説で当て先を評価した結果と一致しない。
    HandAbility,
    /// 結果を隠す選択肢の段の変化が、選択肢から選べるどの組とも、当て先を含めて一致しない [rule:visible.random-option-hidden]。
    HiddenOption,
    /// 手札で働く能力の段にも、結果を隠す選択肢の段にも当たらない相手の `Private` がある [rule:visible.hand-events] [rule:visible.random-option-hidden]。
    UnexpectedPrivate,
    /// 手札の選択が、仮説の手札の候補と矛盾する。候補があるのに選んでいない、候補に無い個体を選んだ、選べなければプレイできない選択が空。
    HandChoice,
    /// 効果で選んだ個体が選択条件に合わないか、枚数が記録と違うか、直後に退出した個体やコピー元と一致しない。
    /// 手札から選んだ場合は個体の順も手札の並びと照合する。
    /// 重複を消滅させる効果では、選んだ個体を除くと同名のカードが1枚ずつ残るかを確かめる。
    EffectPick,
    /// 「それ」のまとまりが、名指された出来事で加えた札と違う [rule:referent.same-sentence]。
    AddedGroup,
    /// 融合した種類や、融合で変身した・しなかったことが、仮説の素材と違う [rule:fusion.revealed]。
    FusedResult,
    /// 乱数で選んだ個体に候補外のものか重複があるか、直後に退出した個体と一致しない。
    /// 枚数が記録と違う場合や、候補があるのに1枚も選ばなかった場合も含む。
    RandomPick,
    /// 仮説の記録をたどり直せない。
    Replay,
}

/// 未検査の項目の種類。仮説が埋めた隠れた値のうち、検査器が確かめられないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UncheckedKind {
    /// 隠れた選択（選んだ個体）。
    HiddenPick,
    /// 絞って引けなかったことのうち、同名を除く条件や状況で決まるコストの式を含むもの。
    MissContext,
    /// 非公開のドローで、条件にコストの式を含むもの。
    DrawContext,
    /// 非公開で加えたカードの種類。
    GeneratedKind,
    /// コピー元の個体。
    CopySource,
    /// 手札・デッキで変身する個体と変身先。
    Transform,
    /// 個体も種類も見えずに手札・デッキから出たカード。
    HiddenLeave,
    /// 非公開で場から手札に戻った個体の対応など、隠れたまま置かれた個体のID。
    HiddenId,
}

/// 検査の結果1件。`at` は知識の出来事の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Finding<K> {
    pub kind: K,
    pub at: usize,
}

/// 結果を隠す選択肢の段で見た、手札の変化1つ。
struct HiddenStep {
    op: ReserveMutation,
    /// 当て先を今の状態で評価した個体。解決できなければ `None`。
    target: Option<Vec<InstanceId>>,
}

/// `HiddenOptions` から次の公開の出来事までの、持ち主だけが知る段。
struct PendingOptions {
    owner: Seat,
    n: u8,
    options: Vec<cardsim_core::Effect>,
    /// 選択肢の当て先（`HiddenOptions` が名指す `Gathered` がまとめた、手札に加えた・引いたカード）。
    target: Option<Vec<InstanceId>>,
    /// 知識の `Gathered` が、まとまりを空と見ているか。`None` は知識にまとまりが無い。
    target_known_empty: Option<bool>,
    /// その時点までに、加えた・引いた・コピーした出どころで手札に入った個体。当て先はこの中の個体に限る。
    added: Vec<InstanceId>,
    /// その時点で持ち主の手札かデッキにある個体。`mutate_reserve` が変化を当てるのはこの中の個体だけ。
    targetable: Vec<InstanceId>,
    steps: Vec<HiddenStep>,
    /// 選択肢が働いたときの手番の席。期限の席の判定に使う。
    active: Option<Seat>,
    /// 変化として扱えない `Private` があったか。
    unexpected: bool,
}

/// 検査の結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckReport {
    /// 落ちた検査。
    pub failures: Vec<Finding<CheckKind>>,
    /// 検査できなかった項目。
    pub unchecked: Vec<Finding<UncheckedKind>>,
}

impl CheckReport {
    /// 落ちた検査が1つも無い。
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// たどり直した観測者の手札。本人の知識と比べられる形にする。
///
/// 観測者が選んでいる間は、確定した記録から復元した手札に仮の成立を適用する。
/// 候補の生成では仮の `Game` を参照するので、適用し直さない。
pub(crate) fn own_hand(knowledge: &PlayerKnowledge, replay: &Replay<'_>) -> Vec<ReserveCard> {
    let mut hand = replay.reserves()[knowledge.seat().index()].hand.clone();
    if let Some(pending) = &knowledge.board().pending {
        pending.enactment().apply_to_hand(&mut hand);
    }
    hand
}

/// `hypothesis` が `knowledge` と矛盾しないかを調べる。
pub fn check(db: &CardDb, knowledge: &PlayerKnowledge, hypothesis: &Hypothesis) -> CheckReport {
    let mut report = CheckReport::default();
    let events = knowledge.events();
    let completed: Vec<&Event> = hypothesis.completed.events().collect();
    // 仮説は、観測者が知っている値すべてと一致していなければならない。
    let projected = project(&hypothesis.completed, knowledge.seat());
    if projected.len() != events.len() {
        report.failures.push(Finding {
            kind: CheckKind::Projection,
            at: projected.len().min(events.len()),
        });
        return report;
    }
    if let Some(at) = projected.iter().zip(events).position(|(p, k)| p != k) {
        report.failures.push(Finding {
            kind: CheckKind::Projection,
            at,
        });
        return report;
    }
    mark_unchecked(events, &mut report);
    let mut replay = Replay::new(db, &[]);
    let mut at = 0;
    let mut firing: VecDeque<HandStep> = VecDeque::new();
    // 手札で働く能力の解決の途中か。途中の相手の `Private` は、働かせ直した段と照らし合わせる。
    let mut in_hand_group = false;
    // 結果を隠す選択肢の段。`HiddenOptions` から次の公開の出来事まで集める。
    let mut pending_options: Option<PendingOptions> = None;
    // 「それ」のまとまり（`Gathered` の番号ごとの個体）と、知識がそのまとまりを空と見ているか。
    // 結果を隠す選択肢の段は、番号でまとまりを名指す。
    let mut gathered: UnordMap<GroupRef, Vec<InstanceId>> = UnordMap::new();
    let mut gathered_known_empty: UnordMap<GroupRef, bool> = UnordMap::new();
    // 加えた・引いた・コピーした出どころで手札に入った個体。結果を隠す選択肢の当て先にできるかを決める。
    let mut added_by_push: Vec<InstanceId> = Vec::new();
    // 直後に領域を出る個体と、退出の記録と食い違ったときに報告する検査の種類。
    let mut leaving: Option<(CheckKind, Vec<InstanceId>)> = None;
    let mut fusing: Option<Fusing> = None;
    // 場に出た個体の、手札やデッキでのID。
    let mut boarded: UnordMap<InstanceId, InstanceId> = UnordMap::new();
    for event in &completed {
        // まとまりは、手札に加えた・引いたカードの当て先 [rule:referent.same-sentence]。
        let unwrapped = match event {
            Event::Private { event, .. } => event.as_ref(),
            event => event,
        };
        if let Event::Gathered { group, cards, from } = unwrapped {
            gathered.insert(*group, cards.truth.clone());
            // まとまりの中身は、名指した `Enter` が加えた札と同じ。手札にもデッキにも無い札は、場に出て別のIDになっていることがある。
            if let Some(from) = from {
                let held = |ids: &[InstanceId]| -> Vec<InstanceId> {
                    ids.iter()
                        .copied()
                        .filter(|&id| find(&replay, id).is_some())
                        .collect()
                };
                if held(&cards.truth) != held(&replay.added_by(from)) {
                    report.failures.push(Finding {
                        kind: CheckKind::AddedGroup,
                        at,
                    });
                }
            }
            // 公開の `Gathered` には知識の同じ出来事がある。空のまとまりは値も公開なので、観測者が空と見たかを知れる。
            if !matches!(event, Event::Private { .. }) {
                let known_empty = matches!(
                    &events[at],
                    KnowledgeEvent::Gathered {
                        cards: Reveal::Known(ids),
                        ..
                    } if ids.is_empty()
                );
                gathered_known_empty.insert(*group, known_empty);
            }
        }
        if let Event::Enter {
            zone: ReserveZone::Hand,
            source,
            cards,
            ..
        } = unwrapped
        {
            // push_added を通る出どころ（作った・引いた・コピーした）で手札に入った個体だけが、結果を隠す選択肢の当て先になる。
            if matches!(
                source,
                EnterSource::Generated { .. }
                    | EnterSource::Drawn { .. }
                    | EnterSource::CopyOf { .. }
            ) {
                added_by_push.extend(cards.truth.iter().copied());
            }
        }
        // 相手だけが知る出来事は知識に無い。手札で働く能力や、結果を隠す選択肢の段なら、仮説と一致しなければならない。
        if let Event::Private {
            owner,
            event: inner,
        } = event
            && *owner != knowledge.seat()
        {
            if let Some(pending) = &mut pending_options
                && pending.owner == *owner
            {
                match &**inner {
                    Event::Mutate { at, op } => {
                        pending.steps.push(HiddenStep {
                            op: op.clone(),
                            target: resolved_ids(&replay, at),
                        });
                    }
                    // 当て先のまとまりを作る出来事。変化ではない。
                    Event::Gathered { .. } => {}
                    // 変化として扱えない隠れた出来事（選択・変身）。
                    _ => pending.unexpected = true,
                }
                if replay.apply(event).is_err() {
                    report.failures.push(Finding {
                        kind: CheckKind::Replay,
                        at,
                    });
                    return report;
                }
                continue;
            }
            if in_hand_group {
                if !firing
                    .pop_front()
                    .is_some_and(|step| step_matches(&step, inner))
                {
                    report.failures.push(Finding {
                        kind: CheckKind::HandAbility,
                        at,
                    });
                    firing.clear();
                    in_hand_group = false;
                }
            } else {
                // 手札で働く能力の段にも、結果を隠す選択肢の段にも当たらない `Private`。
                report.failures.push(Finding {
                    kind: CheckKind::UnexpectedPrivate,
                    at,
                });
            }
            if replay.apply(event).is_err() {
                report.failures.push(Finding {
                    kind: CheckKind::Replay,
                    at,
                });
                return report;
            }
            continue;
        }
        if let Some(pending) = pending_options.take()
            && !hidden_option_matches(&pending)
        {
            report.failures.push(Finding {
                kind: CheckKind::HiddenOption,
                at,
            });
        }
        if in_hand_group {
            if !firing.is_empty() {
                report.failures.push(Finding {
                    kind: CheckKind::HandAbility,
                    at,
                });
                firing.clear();
            }
            in_hand_group = false;
        }
        let known = &events[at];
        if let Event::HiddenOptions {
            owner,
            group,
            n,
            options,
            active,
        } = event
            && *owner != knowledge.seat()
        {
            // 同じ文の2つ目の選択肢も、前の段が作った同じまとまりを名指す（core は新しく加えていなければ積み直さない）。
            let target = gathered.get(group).cloned();
            let target_known_empty = gathered_known_empty.get(group).copied();
            let added = added_by_push.clone();
            let targetable = replay.reserves()[owner.index()]
                .hand
                .iter()
                .chain(&replay.reserves()[owner.index()].deck)
                .map(|card| card.id)
                .collect();
            pending_options = Some(PendingOptions {
                owner: *owner,
                n: *n,
                options: options.clone(),
                target,
                target_known_empty,
                added,
                targetable,
                steps: Vec::new(),
                active: *active,
                unexpected: false,
            });
        }
        if let Event::HandGroupQueued {
            controller,
            origin,
            snapshot,
            ..
        } = event
            && *controller != knowledge.seat()
            && replay.expected_snapshot(*controller, origin) != snapshot.truth
        {
            report.failures.push(Finding {
                kind: CheckKind::HandGroup,
                at,
            });
        }
        // 手札・デッキで変身する個体は、仮説の状態で当て先を評価して求める。
        if let Event::Transform {
            at: selector, from, ..
        } = event
            && !known_transform(known)
            && !resolves_to(&replay, selector, &from.truth)
        {
            report.failures.push(Finding {
                kind: CheckKind::HandAbility,
                at,
            });
        }
        if let Some((kind, picked)) = leaving.take()
            && !moves_out(event, &picked)
        {
            report.failures.push(Finding { kind, at });
        }
        // 観測者だけが知る `Private` 内の選択も検査する。
        if let Event::Pick {
            by,
            picked,
            leaves: true,
            ..
        } = unwrapped
            && !picked.truth.is_empty()
        {
            let kind = match by {
                cardsim_core::Picker::Effect(_) => Some(CheckKind::EffectPick),
                cardsim_core::Picker::Random(_) => Some(CheckKind::RandomPick),
                cardsim_core::Picker::Player(_) => None,
            };
            leaving = kind.map(|kind| (kind, picked.truth.clone()));
        }
        match unwrapped {
            Event::Leave {
                to: LeaveTo::Board(unit),
                cards,
                ..
            } => {
                if let Some(&id) = cards.truth.first() {
                    boarded.insert(*unit, id);
                }
            }
            Event::PutFromGroup {
                group,
                filter,
                units,
                all,
            } => {
                let cards = gathered.get(group).map_or(&[][..], Vec::as_slice);
                let put = units
                    .iter()
                    .all(|unit| boarded.get(unit).is_some_and(|id| cards.contains(id)));
                // 条件のコストの式は、記録だけでは計算できない。
                let stayed = *all
                    && filter.cost.is_none()
                    && cards
                        .iter()
                        .filter_map(|&id| find(&replay, id))
                        .any(|card| {
                            let def = db.get(card.card());
                            filter.matches_at(def, card.cost(def))
                        });
                if !put || stayed {
                    report.failures.push(Finding {
                        kind: CheckKind::PutFromGroup,
                        at,
                    });
                }
            }
            _ => {}
        }
        check_before(db, &replay, unwrapped, known, at, &mut report);
        fusing = match fusing.take() {
            Some(fusion) => match fusion.next(db, &replay, event) {
                Ok(fusion) => fusion,
                Err(()) => {
                    report.failures.push(Finding {
                        kind: CheckKind::FusedResult,
                        at,
                    });
                    None
                }
            },
            None => None,
        }
        .or_else(|| Fusing::begin(db, &replay, event));
        if replay.apply(event).is_err() {
            report.failures.push(Finding {
                kind: CheckKind::Replay,
                at,
            });
            return report;
        }
        if let Event::HandGroupResolved {
            group,
            controller,
            public,
            ..
        } = event
            && *controller != knowledge.seat()
        {
            match replay.hand_steps(*group, *public) {
                Ok(steps) => {
                    firing = steps.into();
                    in_hand_group = true;
                }
                Err(_) => {
                    report.failures.push(Finding {
                        kind: CheckKind::Replay,
                        at,
                    });
                    return report;
                }
            }
        }
        at += 1;
    }
    if !firing.is_empty() {
        report.failures.push(Finding {
            kind: CheckKind::HandAbility,
            at,
        });
    }
    if let Some(pending) = pending_options.take()
        && !hidden_option_matches(&pending)
    {
        report.failures.push(Finding {
            kind: CheckKind::HiddenOption,
            at,
        });
    }
    let end = events.len();
    let board = knowledge.board();
    let own = knowledge.own();
    let mut forward = replay.reserves().clone();
    forward[knowledge.seat().index()].hand = own_hand(knowledge, &replay);
    let reserve = &forward[knowledge.seat().index()];
    // 手札だけを比べる。候補の `Game` のデッキは本人の知識から作り、仮説のデッキは隠れて消滅したカードの分だけずれることがある。
    // 本人は自分の手札の状態（コスト・攻撃力と体力・キーワード）も知っているので、`ReserveCard` の等しさで比べる。
    let hand_matches = own.hand.len() == reserve.hand.len()
        && own
            .hand
            .iter()
            .zip(&reserve.hand)
            .all(|(known, replayed)| known == replayed);
    if !hand_matches {
        report.failures.push(Finding {
            kind: CheckKind::OwnHand,
            at: end,
        });
    }
    for seat in [Seat::First, Seat::Second] {
        let reserve = &forward[seat.index()];
        if reserve.hand.len() != board.players[seat.index()].hand_len {
            report.failures.push(Finding {
                kind: CheckKind::HandSize,
                at: end,
            });
        }
        if reserve.deck.len() != board.players[seat.index()].deck_len {
            report.failures.push(Finding {
                kind: CheckKind::DeckSize,
                at: end,
            });
        }
    }
    // 相手の初期の個体のカードの種類は、デッキのリストの多重集合と等しい。
    let mut initial: Vec<CardId> = completed
        .iter()
        .filter_map(|event| match event {
            Event::Enter {
                seat,
                source: EnterSource::Initial { card },
                ..
            } if *seat != knowledge.seat() => Some(card.truth),
            _ => None,
        })
        .collect();
    initial.sort_unstable();
    let mut list = hypothesis.opponent_deck.clone();
    list.sort_unstable();
    if initial != list {
        report.failures.push(Finding {
            kind: CheckKind::DeckList,
            at: 0,
        });
    }
    report
}

/// 観測者が変身した個体を知っているか。
fn known_transform(known: &KnowledgeEvent) -> bool {
    matches!(
        known,
        KnowledgeEvent::Transform {
            ids: Reveal::Known(_),
            ..
        }
    )
}

/// 当て先を今の状態で評価した個体。
fn resolved_ids(replay: &Replay<'_>, selector: &Selector) -> Option<Vec<InstanceId>> {
    let positions = replay.resolve(selector).ok()?;
    Some(
        positions
            .into_iter()
            .map(|(seat, zone, i)| {
                let reserve = &replay.reserves()[seat.index()];
                match zone {
                    cardsim_core::ReserveZone::Hand => reserve.hand[i].id,
                    cardsim_core::ReserveZone::Deck => reserve.deck[i].id,
                }
            })
            .collect(),
    )
}

/// 順序を問わず個体とその重複数が一致するか。
fn same_ids(left: &[InstanceId], right: &[InstanceId]) -> bool {
    let (mut left, mut right) = (left.to_vec(), right.to_vec());
    left.sort_unstable();
    right.sort_unstable();
    left == right
}

/// 仮説で変身させた個体や選んだ個体が、その時点の当て先と一致するか。
fn resolves_to(replay: &Replay<'_>, selector: &Selector, ids: &[InstanceId]) -> bool {
    resolved_ids(replay, selector).is_some_and(|resolved| same_ids(&resolved, ids))
}

/// `deck` から `picked` を除くと、同名のカードがちょうど1枚ずつ残るか [rule:deck.dedupe]。
fn leaves_one_of_each(deck: &[cardsim_core::ReserveCard], picked: &[InstanceId]) -> bool {
    let kept: Vec<&cardsim_core::ReserveCard> = deck
        .iter()
        .filter(|card| !picked.contains(&card.id))
        .collect();
    // 同じ個体を2度選んだ仮説や、デッキに無い個体を選んだ仮説は枚数が合わない。
    if kept.len() + picked.len() != deck.len() {
        return false;
    }
    let mut left: Vec<CardId> = kept.iter().map(|card| card.card()).collect();
    let mut kinds: Vec<CardId> = deck.iter().map(cardsim_core::ReserveCard::card).collect();
    left.sort_unstable();
    kinds.sort_unstable();
    kinds.dedup();
    left == kinds
}

/// 手札・デッキを出た個体が `picked` と一致するか。手札からデッキへの移動はデッキへの `Enter` で記録する。
fn moves_out(event: &Event, picked: &[InstanceId]) -> bool {
    match event {
        Event::Leave { cards, .. }
        | Event::Enter {
            source: EnterSource::Moved { .. },
            cards,
            ..
        } => same_ids(&cards.truth, picked),
        _ => false,
    }
}

/// 仮説で効果が選んだ個体がその時点の選択条件に合うか。
fn effect_pick_matches(replay: &Replay<'_>, selector: &Selector, picked: &[InstanceId]) -> bool {
    let Selector::Zone {
        seat, zone, narrow, ..
    } = selector
    else {
        return resolves_to(replay, selector, picked);
    };
    let reserve = &replay.reserves()[seat.index()];
    if narrow.keeps_one_of_each() {
        let cards = match zone {
            cardsim_core::ReserveZone::Hand => &reserve.hand,
            cardsim_core::ReserveZone::Deck => &reserve.deck,
        };
        return leaves_one_of_each(cards, picked);
    }
    match zone {
        // 手札は並びに意味があるので、選んだ順も手札の並びに合わせる。
        cardsim_core::ReserveZone::Hand => {
            resolved_ids(replay, selector).is_some_and(|resolved| resolved == picked)
        }
        cardsim_core::ReserveZone::Deck => resolves_to(replay, selector, picked),
    }
}

/// 乱数で選んだ個体がすべて候補に含まれ、重複が無いか。候補があれば1枚以上選ぶ。
fn random_pick_matches(replay: &Replay<'_>, selector: &Selector, picked: &[InstanceId]) -> bool {
    let Some(candidates) = resolved_ids(replay, selector) else {
        return false;
    };
    if picked.is_empty() {
        return candidates.is_empty();
    }
    picked
        .iter()
        .enumerate()
        .all(|(i, id)| candidates.contains(id) && !picked[..i].contains(id))
}

/// 仮説の手札の選択が、その時点の候補と矛盾しないか。
fn choice_matches(
    replay: &Replay<'_>,
    selector: &Selector,
    picked: &[InstanceId],
    required: bool,
) -> bool {
    let Some(candidates) = resolved_ids(replay, selector) else {
        return false;
    };
    if picked.is_empty() {
        return !required && candidates.is_empty();
    }
    picked.iter().all(|id| candidates.contains(id))
}
/// 持ち主だけが知る出来事が、能力を働かせた結果の段と同じか。
fn step_matches(step: &HandStep, event: &Event) -> bool {
    match (step, event) {
        (
            HandStep::Mutate { index, op },
            Event::Mutate {
                at: Selector::Element { index: at, .. },
                op: recorded,
            },
        ) => index == at && op == recorded,
        (HandStep::Transform { id, into, .. }, Event::Transform { from, into: to, .. }) => {
            from.truth == [*id] && *into == to.truth
        }
        _ => false,
    }
}

/// 出来事をたどる前の検査（個体がまだ元の領域にあるとき）。
fn check_before(
    db: &CardDb,
    replay: &Replay<'_>,
    event: &Event,
    known: &KnowledgeEvent,
    at: usize,
    report: &mut CheckReport,
) {
    let fail = |report: &mut CheckReport, kind| report.failures.push(Finding { kind, at });
    match (event, known) {
        (
            Event::Pick {
                from,
                by: cardsim_core::Picker::Player(_),
                picked,
                required,
                ..
            },
            KnowledgeEvent::Pick {
                picked: Reveal::Hidden,
                ..
            },
        ) => {
            if !choice_matches(replay, from, &picked.truth, *required) {
                fail(report, CheckKind::HandChoice);
            }
        }
        (
            Event::Pick {
                from,
                count,
                by: cardsim_core::Picker::Effect(_),
                picked,
                ..
            },
            _,
        ) => {
            if count.truth != picked.truth.len()
                || !effect_pick_matches(replay, from, &picked.truth)
            {
                fail(report, CheckKind::EffectPick);
            }
        }
        (
            Event::Pick {
                from,
                count,
                by: cardsim_core::Picker::Random(_),
                picked,
                ..
            },
            _,
        ) => {
            if count.truth != picked.truth.len()
                || !random_pick_matches(replay, from, &picked.truth)
            {
                fail(report, CheckKind::RandomPick);
            }
        }
        // コピー元が `Element` の指す個体と一致するかを確かめる。
        (
            Event::Enter {
                source:
                    EnterSource::CopyOf {
                        from: from @ Selector::Element { .. },
                        of,
                    },
                ..
            },
            _,
        ) => {
            if !resolves_to(replay, from, &of.truth) {
                fail(report, CheckKind::EffectPick);
            }
        }
        (
            Event::Leave {
                to,
                from,
                played,
                cards,
                kinds,
                ..
            },
            KnowledgeEvent::Leave {
                kinds: known_kinds, ..
            },
        ) => {
            for (i, &id) in cards.truth.iter().enumerate() {
                let Some(card) = find(replay, id) else {
                    continue;
                };
                // 捨てられたときの能力が働く札なら、両者に見えたはず [rule:discard.hidden]。
                if matches!(known_kinds, Reveal::Hidden)
                    && (*from, *to) == (ReserveZone::Hand, LeaveTo::Cemetery)
                    && db.get(card.card()).works_when_discarded(db, card)
                {
                    fail(report, CheckKind::SilentDiscard);
                }
                if let (Reveal::Known(published), Some(&kind)) = (known_kinds, kinds.truth.get(i))
                    && (published.get(i) != Some(&card.card()) || kind != card.card())
                {
                    fail(report, CheckKind::PublishedKind);
                }
                if *to == LeaveTo::Played
                    && let Some(played) = played
                {
                    check_play(db, card, played, at, report);
                }
            }
        }
        (
            Event::DeckLacks {
                seat,
                filter,
                distinct,
            },
            _,
        ) => {
            // 同名を除く条件や、状況で決まるコストの式は、仮説の記録だけでは計算できない。
            if *distinct || filter.reads_cost() {
                return;
            }
            let deck = &replay.reserves()[seat.index()].deck;
            // 条件が複数ありうるときは、どれか1つに合うカードが無ければ足りる。
            if filter.alternatives().all(|filter| {
                deck.iter().any(|card| {
                    let def = db.get(card.card());
                    filter.matches_at(def, cardsim_core::state::deck_card_cost(card, def))
                })
            }) {
                fail(report, CheckKind::FilteredMiss);
            }
        }
        (
            Event::Enter {
                seat,
                source: EnterSource::Drawn { method },
                cards,
                ..
            },
            _,
        ) => {
            let deck = &replay.reserves()[seat.index()].deck;
            for (i, &id) in cards.truth.iter().enumerate() {
                let Some(card) = find(replay, id) else {
                    continue;
                };
                // 同じ出来事で先に引いた個体は、もうデッキに無い。
                check_draw(db, deck, method, card, &cards.truth[..i], at, report);
            }
        }
        (
            Event::Burned {
                seat,
                method,
                card,
                kind,
            },
            KnowledgeEvent::Burned {
                kind: known_kind, ..
            },
        ) => {
            let Some(card) = find(replay, card.truth) else {
                return;
            };
            if let Reveal::Known(published) = known_kind
                && (*published != card.card() || kind.truth != card.card())
            {
                fail(report, CheckKind::PublishedKind);
            }
            let deck = &replay.reserves()[seat.index()].deck;
            check_draw(db, deck, method, card, &[], at, report);
        }
        _ => {}
    }
}

/// デッキから引いた個体 `card` が引き方に適合するか。手札に入った引きと燃えた引きに共通。
/// `deck` は出来事の直前のデッキ。同じ出来事で先に引いた個体 `drawn` は比較から除く。
fn check_draw(
    db: &CardDb,
    deck: &[cardsim_core::ReserveCard],
    method: &DrawMethod,
    card: &cardsim_core::ReserveCard,
    drawn: &[InstanceId],
    at: usize,
    report: &mut CheckReport,
) {
    let Some(filter) = method.filter() else {
        return;
    };
    let def = db.get(card.card());
    let cost = cardsim_core::state::deck_card_cost(card, def);
    if !filter.matches_at(def, cost) {
        report.failures.push(Finding {
            kind: CheckKind::FilteredDraw,
            at,
        });
        return;
    }
    // 条件にコストの式がある場合、仮説の記録だけではどのカードが適合するか判定できない。
    if !matches!(method, DrawMethod::HighestCost(_)) || filter.reads_cost() {
        return;
    }
    let higher = deck.iter().any(|other| {
        let def = db.get(other.card());
        let other_cost = cardsim_core::state::deck_card_cost(other, def);
        !drawn.contains(&other.id) && filter.matches_at(def, other_cost) && other_cost > cost
    });
    if higher {
        report.failures.push(Finding {
            kind: CheckKind::NotHighestCost,
            at,
        });
    }
}

fn find<'a>(replay: &'a Replay<'_>, id: InstanceId) -> Option<&'a cardsim_core::ReserveCard> {
    replay
        .reserves()
        .iter()
        .find_map(|r| r.get(id))
        .map(|(_, c)| c)
}

/// 結果を隠す選択肢の段が、`options` から `n` 個の異なる選択肢を選んだときの変化と、当て先も含めてちょうど一致するか。
/// 当て先は `HiddenOptions` が名指す `Gathered`（core が選ぶ前に積む「それ」のまとまり）が決める。
fn hidden_option_matches(pending: &PendingOptions) -> bool {
    if pending.unexpected {
        return false;
    }
    let target = match &pending.target {
        Some(ids) => ids.clone(),
        // まとまりが無い仮説は、段の変化の当て先から当て先を決める。
        None => pending
            .steps
            .first()
            .and_then(|step| step.target.clone())
            .unwrap_or_default(),
    };
    // 知識が空でないと見たまとまりを、仮説が空にして変化を落とすことはできない。
    if target.is_empty() && pending.target_known_empty == Some(false) {
        return false;
    }
    // まとまりの個体は、加えた・引いた・コピーした出どころで手札に入った個体に限る（初期の手札・場から戻った個体は当て先にしない）。
    if !target.iter().all(|id| pending.added.contains(id)) {
        return false;
    }
    // 変化が当たるのは、その時点で手札かデッキにある個体（`mutate_reserve` と同じ）。デッキへ戻った個体も当て先のまま。
    // 前の能力で加えたカードへの付け替えは、core の「Ctx ごと・最後に読んだ後」を写さないと落とせないので、落とさない（受け入れる限界）。
    let target: Vec<InstanceId> = target
        .into_iter()
        .filter(|id| pending.targetable.contains(id))
        .collect();
    // 当て先が空の段（加えたカードがすべて燃えた）では、選択肢の変化は誰にも付かない。
    // 当て先の個体が無い `Mutate` は残るが、どのカードも変えないので、変化の無い段として一致させる。
    if target.is_empty() {
        return pending
            .steps
            .iter()
            .all(|step| step.target.as_ref().is_some_and(Vec::is_empty));
    }
    // すべての変化が、まとまりのすべての個体に当たっている。
    let mut sorted_target = target;
    sorted_target.sort_unstable();
    for step in &pending.steps {
        let Some(ids) = &step.target else {
            return false;
        };
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        if sorted != sorted_target {
            return false;
        }
    }
    let changes = option_changes(
        &pending.options,
        &EffectTarget::Added,
        pending.owner,
        pending.active,
    );
    let observed: Vec<ReserveMutation> = pending.steps.iter().map(|step| step.op.clone()).collect();
    let picked = usize::from(pending.n).min(changes.len());
    any_option_choice(&changes, picked, &observed)
}

/// `changes` から `picked` 個の異なる選択肢を選んだときの変化が、`observed` と並びまで一致する組があるか。
/// 選択肢は文面の順に働くので、選んだ番号の昇順で並べた変化と比べる。
fn any_option_choice(
    changes: &[Vec<ReserveMutation>],
    picked: usize,
    observed: &[ReserveMutation],
) -> bool {
    fn walk(
        changes: &[Vec<ReserveMutation>],
        picked: usize,
        start: usize,
        selected: usize,
        out: &mut Vec<ReserveMutation>,
        observed: &[ReserveMutation],
    ) -> bool {
        if selected == picked {
            return out.as_slice() == observed;
        }
        for index in start..changes.len() {
            let old = out.len();
            out.extend(changes[index].iter().cloned());
            if walk(changes, picked, index + 1, selected + 1, out, observed) {
                return true;
            }
            out.truncate(old);
        }
        false
    }
    if picked > changes.len() {
        return false;
    }
    walk(changes, picked, 0, 0, &mut Vec::new(), observed)
}

/// 素材が手札を出てから、融合の結果が決まるまでの【融合】。
#[derive(Clone, Debug)]
struct Fusing {
    /// 素材の種類。手札の並びの順。
    materials: Vec<CardId>,
    /// 素材のコストの合計。
    cost: i32,
    /// 融合されたカード。素材を記録するまでは `None`。
    target: Option<InstanceId>,
}

impl Fusing {
    /// `event` を当てる前に呼ぶ。素材が手札を出るところなら始める。
    fn begin(db: &CardDb, replay: &Replay<'_>, event: &Event) -> Option<Self> {
        let Event::Leave {
            to: cardsim_core::LeaveTo::Banished,
            from: ReserveZone::Hand,
            cards,
            ..
        } = event
        else {
            return None;
        };
        let gone = || cards.truth.iter().filter_map(|&id| find(replay, id));
        Some(Self {
            materials: gone().map(cardsim_core::ReserveCard::card).collect(),
            cost: gone()
                .map(|card| i32::from(card.cost(db.get(card.card()))))
                .sum(),
            target: None,
        })
    }

    /// `event` を当てる前に呼ぶ。続きを待つなら `Some`、融合した種類か結果が素材と食い違えば `Err`。
    /// 変身先は両者に見えるので、素材のコストの合計と種類の数が、見えた変身先に合わなければならない [rule:fusion.revealed]。
    fn next(mut self, db: &CardDb, replay: &Replay<'_>, event: &Event) -> Result<Option<Self>, ()> {
        let Some(target) = self.target else {
            let Event::Mutate {
                at,
                op: cardsim_core::ReserveMutation::Fuse { materials, .. },
            } = event
            else {
                return Ok(None);
            };
            if *materials != self.materials {
                return Err(());
            }
            self.target = resolved_ids(replay, at).and_then(|ids| ids.first().copied());
            return Ok(self.target.is_some().then_some(self));
        };
        // 融合で積まれる手札の能力は、融合されたカード自身の能力より先に記録に出る。
        if matches!(event, Event::HandGroupQueued { .. }) {
            return Ok(Some(self));
        }
        let Some(card) = find(replay, target) else {
            return Ok(None);
        };
        let Some(expected) = db
            .get(card.card())
            .transformed_when_fused(self.cost, card.fused_kinds())
        else {
            return Ok(None);
        };
        let seen = match event {
            Event::Transform { from, into, .. } if from.truth == [target] => Some(into.truth),
            _ => None,
        };
        if seen == expected { Ok(None) } else { Err(()) }
    }
}

/// プレイした個体 `card` が、公開されたプレイの値と合うか。
pub(crate) fn check_play(
    db: &CardDb,
    card: &cardsim_core::ReserveCard,
    played: &cardsim_core::PublicPlay,
    at: usize,
    report: &mut CheckReport,
) {
    let def = db.get(card.card());
    let mut legal_form = true;
    let expected = match played.played_as {
        Some(form) => {
            legal_form &= def.alt_forms.contains(&form);
            db.get(form).cost
        }
        None if played.enhance > 0 => {
            legal_form &= def.enhance.contains(&played.enhance);
            played.enhance
        }
        None => card.cost(def),
    };
    if !legal_form {
        report.failures.push(Finding {
            kind: CheckKind::PlayForm,
            at,
        });
    }
    if expected != played.paid {
        report.failures.push(Finding {
            kind: CheckKind::Payment,
            at,
        });
    }
    if played
        .entry
        .as_ref()
        .is_some_and(|entry| *entry != EntryView::of_play(db, card, played.played_as))
    {
        report.failures.push(Finding {
            kind: CheckKind::EntryValues,
            at,
        });
    }
}

/// 知識の隠れた値のうち、検査器が確かめられない項目を数える。
fn mark_unchecked(events: &[KnowledgeEvent], report: &mut CheckReport) {
    let mut add = |kind, at| report.unchecked.push(Finding { kind, at });
    for (at, event) in events.iter().enumerate() {
        match event {
            KnowledgeEvent::Enter { source, cards, .. } => {
                match source {
                    KnowledgeSource::Generated {
                        card: Reveal::Hidden,
                    } => add(UncheckedKind::GeneratedKind, at),
                    // `Element` が指すコピー元は検査済み。
                    KnowledgeSource::CopyOf {
                        from,
                        of: Reveal::Hidden,
                    } if !matches!(from, Selector::Element { .. }) => {
                        add(UncheckedKind::CopySource, at);
                    }
                    KnowledgeSource::Drawn { method }
                        if matches!(cards, Reveal::Hidden)
                            && method.filter().is_some_and(DrawFilter::reads_cost) =>
                    {
                        add(UncheckedKind::DrawContext, at);
                    }
                    _ => {}
                }
                // 相手の初期デッキの個体IDは見えない。種類と枚数はデッキリストの多重集合で確かめる。
                // ここで未検査として数えるのは、非公開で作った個体のIDのみ。
                if matches!(
                    source,
                    KnowledgeSource::Generated { .. } | KnowledgeSource::CopyOf { .. }
                ) && matches!(cards, Reveal::Hidden)
                {
                    add(UncheckedKind::HiddenId, at);
                }
            }
            KnowledgeEvent::Leave {
                cards,
                kinds,
                to,
                len,
                ..
            } => {
                // 効果や乱数で選んだ個体と直後に退出した個体は照合済み。
                let picked_to_leave = at.checked_sub(1).is_some_and(|before| {
                    matches!(
                        &events[before],
                        KnowledgeEvent::Pick {
                            by: cardsim_core::Picker::Effect(_) | cardsim_core::Picker::Random(_),
                            count: Reveal::Known(count),
                            leaves: true,
                            ..
                        } if count == len
                    )
                });
                if matches!(cards, Reveal::Hidden)
                    && matches!(kinds, Reveal::Hidden)
                    && !matches!(to, LeaveTo::Played)
                    && !picked_to_leave
                {
                    add(UncheckedKind::HiddenLeave, at);
                }
            }
            // 持ち主の引きでも、コストの式を評価するための情報は仮説の記録だけでは足りない。
            KnowledgeEvent::Burned { method, kind, .. } => {
                if method.filter().is_some_and(DrawFilter::reads_cost) {
                    add(UncheckedKind::DrawContext, at);
                }
                if matches!(kind, Reveal::Hidden) {
                    add(UncheckedKind::HiddenLeave, at);
                }
            }
            KnowledgeEvent::DeckLacks {
                filter, distinct, ..
            } if *distinct || filter.reads_cost() => add(UncheckedKind::MissContext, at),
            // 効果や乱数で選んだ個体は検査済み。
            KnowledgeEvent::Pick {
                picked: Reveal::Hidden,
                by: cardsim_core::Picker::Player(_),
                ..
            } => add(UncheckedKind::HiddenPick, at),
            KnowledgeEvent::Transform {
                into: Reveal::Hidden,
                ..
            }
            | KnowledgeEvent::TransformKind {
                ids: Reveal::Hidden,
                ..
            } => add(UncheckedKind::Transform, at),
            _ => {}
        }
    }
}
