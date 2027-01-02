//! 1手の中の経過を、見える範囲を適用して画面へ渡す形にする。
//!
//! 見えるかどうかの判定はこのファイルだけに置く。
//! 付いた変化の一覧を作るときは、盤面に現れた差を示すために隠れた経過も読む。
//! ログの文は変換の後の [`MomentEvent`] から作るので、伏せた値を文に書く経路が無い。

use cardsim_core::state::DeckBottom;
use cardsim_core::{
    AttackTarget, CardDb, CardId, Game, InstanceId, KeywordChange, LeaderMarkChange, Moment, Seat,
    SeatSet, Stage, StatsChange, Unit, ViewEvent,
};
use cardsim_data::CardCatalog;

use crate::board::{BoardView, Visibility};
use crate::session::Step;

/// 見える範囲を適用した経過の出来事。
///
/// `ViewEvent` のケースごとに対応する。
/// 手札に入るカードの種類は、見せてよいときだけ `Some` [rule:visible.counts]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MomentEvent {
    TurnStarted {
        seat: Seat,
    },
    TurnEnded {
        seat: Seat,
    },
    /// 能力が働いた。
    /// `source` は働いた公開の個体。
    /// ユニットの【ラストワード】なら、もう盤面に無い。
    /// 手札から捨てたカードと失われたクレストの能力は `None`。
    /// クレストは `seat` と `card` で定まる。
    AbilityFired {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    /// 行動で直接働いた能力の始まり。スペルと手札のカードでは `source` は `None`。
    DirectAbilityStarted {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    /// 能力の終わり。始まりと1手の中で対になる。
    AbilityEnded {
        seat: Seat,
        card: CardId,
    },
    Played {
        seat: Seat,
        card: CardId,
    },
    Attacked {
        attacker: InstanceId,
        target: AttackTarget,
    },
    UnitDamaged {
        unit: InstanceId,
        amount: i32,
    },
    LeaderDamaged {
        seat: Seat,
        amount: i32,
    },
    LeaderHealed {
        seat: Seat,
        amount: i32,
    },
    /// リーダーの体力を直接変える効果の後の体力。
    LeaderLifeSet {
        seat: Seat,
        life: i32,
    },
    /// `seat` のリーダーが持つ印の変化。盤面の印は公開情報。
    LeaderMarksChanged {
        seat: Seat,
        change: LeaderMarkChange,
    },
    /// 破壊された。`seat` は離れる直前にいた側。
    Destroyed {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    /// 消滅した。`seat` は離れる直前にいた側。
    Banished {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    /// 手札に戻った。`seat` は離れる直前にいた側。
    ReturnedToHand {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    /// 手札が上限のために場から墓場へ行った。
    /// 破壊ではない [rule:zones.hand-limit]。
    /// `seat` は離れる直前にいた側。
    SentToCemetery {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    Entered {
        seat: Seat,
        unit: InstanceId,
        card: CardId,
    },
    Transformed {
        from: InstanceId,
        to: InstanceId,
        card: CardId,
    },
    Evolved {
        unit: InstanceId,
        super_evolve: bool,
    },
    StatsChanged {
        unit: InstanceId,
        change: StatsChange,
    },
    KeywordsChanged {
        unit: InstanceId,
        change: KeywordChange,
    },
    /// ユニットへの能力の付与。`card` は付与元、`ability` は与えた能力の番号。
    TextGranted {
        unit: InstanceId,
        card: CardId,
        ability: u8,
    },
    /// ユニットに【ラストワード】を失わせる効果が働いた。
    LastWordsLost {
        unit: InstanceId,
    },
    /// 場のユニットかクレストのカウントダウンが変わった。
    CountdownChanged {
        unit: InstanceId,
        countdown: u8,
    },
    /// 印の数が変わった（土の印・証拠）。
    SigilsChanged {
        unit: InstanceId,
    },
    CrestGained {
        seat: Seat,
        card: CardId,
    },
    CrestLost {
        seat: Seat,
        card: CardId,
    },
    /// 信仰値が変わった。`faith` は信仰を持つカード、`value` は変わった後の値。
    FaithChanged {
        seat: Seat,
        faith: CardId,
        value: u32,
    },
    Drawn {
        seat: Seat,
        card: Option<CardId>,
    },
    AddedToHand {
        seat: Seat,
        card: Option<CardId>,
    },
    /// 手札が上限であふれて燃えた [rule:zones.hand-limit]。
    /// `from_deck` はデッキから来たカードかどうか。
    Burned {
        seat: Seat,
        card: Option<CardId>,
        from_deck: bool,
    },
    /// デッキが0枚のときにカードを引いて決着した [rule:zones.deck-out]。`seat` は引いた側。
    DeckOut {
        seat: Seat,
        bottom: DeckBottom,
    },
    /// プレイしたスペルのカードが解決後に墓場へ行った。
    PutInCemetery {
        seat: Seat,
        card: CardId,
    },
    /// 墓場の数が変わった（カードを送った分を除く「墓場を+n」と【ネクロマンス】）。
    CemeteryChanged {
        seat: Seat,
        amount: i32,
    },
    /// 手札のカードを捨てた。どのカードかが見えないときは `None` [rule:discard.hand-clue]。
    Discarded {
        seat: Seat,
        card: Option<CardId>,
    },
    /// 手札のカードが消滅した。
    /// 消滅したことは見えるが、どのカードかは分からない [rule:leave.banish-hand-hidden]。
    BanishedFromHand {
        seat: Seat,
        count: usize,
    },
    /// 手札が減った。1枚ごとの出来事を積まない移動の枚数。
    HandReduced {
        seat: Seat,
        count: usize,
    },
}

/// 画面へ渡す経過の1つ。
/// 画面は `event` で何が起きたかを知り、`board` をそのまま描く。
/// ログに出す文は `TimelineView` が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentView {
    pub event: MomentEvent,
    /// 同時に起きたことのまとまり。段に入らない経過は `None`。
    pub stage: Option<Stage>,
    /// 出来事の直後の盤面。
    pub board: BoardView,
}

impl MomentView {
    /// `visibility` の見る側に出す経過。見る側が知らない経過は `None`。
    pub fn build(
        moment: &Moment,
        db: &CardDb,
        catalog: &CardCatalog,
        visibility: Visibility,
    ) -> Option<Self> {
        let event = visible_event(moment, visibility)?;
        Some(Self {
            event,
            stage: moment.stage,
            board: BoardView::build(&moment.game, db, catalog, visibility),
        })
    }
}

/// 全手の経過を読むログ用に、盤面を作らずに公開範囲を反映した出来事だけを返す。
pub(crate) fn visible_event(moment: &Moment, visibility: Visibility) -> Option<MomentEvent> {
    shows_moment(moment, visibility).then(|| MomentEvent::from_view_event(moment.event, visibility))
}

impl MomentEvent {
    /// 手札のカードの種類を伏せて写す。見る側に出してよい経過にだけ使う。
    pub(crate) fn from_view_event(event: ViewEvent, visibility: Visibility) -> Self {
        // 手札のカードの種類は `known_to` と手札の表裏で決める。
        let hand_card = |seat: Seat, known_to: SeatSet, truth: CardId| {
            shows_hand_card(known_to, seat, visibility).then_some(truth)
        };
        match event {
            ViewEvent::TurnStarted { seat } => Self::TurnStarted { seat },
            ViewEvent::TurnEnded { seat } => Self::TurnEnded { seat },
            ViewEvent::AbilityFired { seat, source, card } => {
                Self::AbilityFired { seat, source, card }
            }
            ViewEvent::DirectAbilityStarted { seat, source, card } => {
                Self::DirectAbilityStarted { seat, source, card }
            }
            ViewEvent::AbilityEnded { seat, card } => Self::AbilityEnded { seat, card },
            ViewEvent::Played { seat, card, .. } => Self::Played { seat, card },
            ViewEvent::Attacked { attacker, target } => Self::Attacked { attacker, target },
            ViewEvent::UnitDamaged { unit, amount } => Self::UnitDamaged { unit, amount },
            ViewEvent::LeaderDamaged { seat, amount } => Self::LeaderDamaged { seat, amount },
            ViewEvent::LeaderHealed { seat, amount } => Self::LeaderHealed { seat, amount },
            ViewEvent::LeaderLifeSet { seat, life } => Self::LeaderLifeSet { seat, life },
            ViewEvent::LeaderMarksChanged { seat, change } => {
                Self::LeaderMarksChanged { seat, change }
            }
            ViewEvent::Destroyed { seat, unit, card } => Self::Destroyed { seat, unit, card },
            ViewEvent::Banished { seat, unit, card } => Self::Banished { seat, unit, card },
            ViewEvent::ReturnedToHand { seat, unit, card } => {
                Self::ReturnedToHand { seat, unit, card }
            }
            ViewEvent::SentToCemetery { seat, unit, card } => {
                Self::SentToCemetery { seat, unit, card }
            }
            ViewEvent::Entered { seat, unit, card } => Self::Entered { seat, unit, card },
            ViewEvent::Transformed { from, to, card } => Self::Transformed { from, to, card },
            ViewEvent::Evolved { unit, super_evolve } => Self::Evolved { unit, super_evolve },
            ViewEvent::StatsChanged { unit, change } => Self::StatsChanged { unit, change },
            ViewEvent::KeywordsChanged { unit, change } => Self::KeywordsChanged { unit, change },
            ViewEvent::TextGranted {
                unit,
                card,
                ability,
            } => Self::TextGranted {
                unit,
                card,
                ability,
            },
            ViewEvent::LastWordsLost { unit } => Self::LastWordsLost { unit },
            ViewEvent::CountdownChanged { unit, countdown } => {
                Self::CountdownChanged { unit, countdown }
            }
            ViewEvent::SigilsChanged { unit } => Self::SigilsChanged { unit },
            ViewEvent::CrestGained { seat, card } => Self::CrestGained { seat, card },
            ViewEvent::CrestLost { seat, card } => Self::CrestLost { seat, card },
            ViewEvent::FaithChanged { seat, faith, value } => {
                Self::FaithChanged { seat, faith, value }
            }
            ViewEvent::Drawn { seat, card } => Self::Drawn {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
            },
            ViewEvent::AddedToHand { seat, card } => Self::AddedToHand {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
            },
            ViewEvent::Burned {
                seat,
                card,
                from_deck,
            } => Self::Burned {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
                from_deck,
            },
            ViewEvent::DeckOut { seat, bottom } => Self::DeckOut { seat, bottom },
            ViewEvent::PutInCemetery { seat, card } => Self::PutInCemetery { seat, card },
            ViewEvent::CemeteryChanged { seat, amount } => Self::CemeteryChanged { seat, amount },
            ViewEvent::Discarded { seat, card } => Self::Discarded {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
            },
            ViewEvent::BanishedFromHand { seat, count } => Self::BanishedFromHand { seat, count },
            ViewEvent::HandReduced { seat, count } => Self::HandReduced { seat, count },
            // 【融合】は素材の枚数だけ手札が減ったと表示する。
            ViewEvent::Fused {
                seat, materials, ..
            } => Self::HandReduced {
                seat,
                count: materials,
            },
            ViewEvent::FusedTransformed { .. }
            | ViewEvent::Vanished { .. }
            | ViewEvent::DeckCountChanged { .. } => {
                unreachable!("shows_moment drops {event:?}")
            }
        }
    }
}

/// 対局が終わった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// 死神のカードを引いた [rule:zones.deck-out]。
    Reaper,
    /// 勝利のカードを引いた [rule:zones.deck-out]。
    Victory,
    /// 両方のリーダーの体力が0以下。ターンプレイヤーでない側が勝つ [rule:zones.both-leaders-zero]。
    BothLeaders,
    /// 片方のリーダーの体力が0以下 [rule:zones.leader-zero]。
    Leader,
}

/// 対局が終わった理由。`last` は履歴の最後の手。終局していなければ `None`。
///
/// 能力の解決中に決着すると `DeckOut` の後にも `AbilityEnded` などが続くので、最後の手の経過をすべて調べる。
pub fn end_reason(last: &Step) -> Option<EndReason> {
    if !last.game.is_over() {
        return None;
    }
    let drawn_out = last.moments.iter().find_map(|moment| match moment.event {
        ViewEvent::DeckOut { bottom, .. } => Some(bottom),
        _ => None,
    });
    if let Some(bottom) = drawn_out {
        return Some(match bottom {
            DeckBottom::Reaper => EndReason::Reaper,
            DeckBottom::Victory => EndReason::Victory,
        });
    }
    let dead = |seat| last.game.player(seat).life <= 0;
    match (dead(Seat::First), dead(Seat::Second)) {
        (true, true) => Some(EndReason::BothLeaders),
        (true, false) | (false, true) => Some(EndReason::Leader),
        (false, false) => None,
    }
}

/// この経過を `visibility` の見る側に出してよいか。
///
/// 手札で働く能力を解決している間の経過は、その手札を見せてよいときだけ出す。
/// 画面に出さない出来事も、ここで落とす。
pub(crate) fn shows_moment(moment: &Moment, visibility: Visibility) -> bool {
    if matches!(
        moment.event,
        ViewEvent::FusedTransformed { .. }
            | ViewEvent::Vanished { .. }
            | ViewEvent::DeckCountChanged { .. }
    ) {
        return false;
    }
    if moment.known_to.contains(Seat::First) && moment.known_to.contains(Seat::Second) {
        return true;
    }
    [Seat::First, Seat::Second]
        .into_iter()
        .any(|seat| moment.known_to.contains(seat) && visibility.hand_face_up[seat.index()])
}

/// 手札のカードの種類を、`visibility` の見る側に出してよいか。
/// `known_to` が両方を含むか、その手札の持ち主が知っていて、その手札を表にしているときだけ出す。
pub(crate) fn shows_hand_card(known_to: SeatSet, seat: Seat, visibility: Visibility) -> bool {
    (known_to.contains(Seat::First) && known_to.contains(Seat::Second))
        || (known_to.contains(seat) && visibility.hand_face_up[seat.index()])
}

/// `seat` の場の個体が能力すべてを失ったことが見る側に分かるか。
pub(crate) fn shows_lost_all_abilities(
    unit: &Unit,
    db: &CardDb,
    seat: Seat,
    visibility: Visibility,
) -> bool {
    if visibility.hand_face_up[seat.index()] {
        unit.lost_all_abilities(db)
    } else {
        unit.lost_all_abilities_on_board(db)
    }
}

/// `seat` の場の個体が印刷の【ラストワード】を失ったことが見る側に分かるか。
pub(crate) fn shows_lost_last_words(
    unit: &Unit,
    db: &CardDb,
    seat: Seat,
    visibility: Visibility,
) -> bool {
    if visibility.hand_face_up[seat.index()] {
        unit.lost_last_words(db)
    } else {
        unit.lost_last_words_on_board(db)
    }
}

/// `id` が指す場のユニットかリーダーエリアのクレストのカードの種類。
pub(crate) fn board_card(game: &Game, id: InstanceId) -> Option<CardId> {
    [Seat::First, Seat::Second].into_iter().find_map(|seat| {
        let p = game.player(seat);
        p.board
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.card)
            .or_else(|| {
                p.leader_area
                    .crests
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.card)
            })
    })
}
