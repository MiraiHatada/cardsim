//! 1手の中の経過を、見える範囲を適用して画面へ渡す形にする [arch:moments.view]。
//!
//! 隠す判定はこのファイルの変換だけにある。
//! 説明文は変換の後の [`MomentEvent`] から作るので、伏せた値を説明文に書く経路が無い。

use cardsim_core::{
    AttackTarget, CardDb, CardDef, CardId, Game, InstanceId, Moment, Seat, SeatSet, ViewEvent,
};
use cardsim_data::CardCatalog;
use cardsim_describe::card_name;

use crate::board::{BoardView, Visibility};
use crate::labels::Labels;

/// 見える範囲を適用した経過の出来事。
///
/// `ViewEvent` のケースごとに対応する。
/// 手札に入るカードの種類は、見せてよいときだけ `Some` [rule:visible.counts] [arch:moments.private]。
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
    /// 破壊ではない [rule:bounce.overflow-not-destroyed]。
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
    },
    KeywordsChanged {
        unit: InstanceId,
    },
    /// 場のユニットかクレストのカウントダウンが変わった。
    CountdownChanged {
        unit: InstanceId,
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
    /// 手札が上限であふれて燃えた [rule:zones.hand-overflow-graveyard]。
    Burned {
        seat: Seat,
        card: Option<CardId>,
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
/// `description` はログに出す文で、処理の分岐に使わない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentView {
    pub event: MomentEvent,
    pub description: String,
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
        labels: Labels,
    ) -> Option<Self> {
        let (event, description) = visible_event(moment, db, catalog, visibility, labels)?;
        Some(Self {
            event,
            description,
            board: BoardView::build(&moment.game, db, catalog, visibility),
        })
    }
}

/// 盤面を作らずに、見る側に出す出来事と説明文を作る。ログは全部の手の経過を読むので盤面まで作らない。
pub(crate) fn visible_event(
    moment: &Moment,
    db: &CardDb,
    catalog: &CardCatalog,
    visibility: Visibility,
    labels: Labels,
) -> Option<(MomentEvent, String)> {
    if !shows_moment(moment, visibility) {
        return None;
    }
    let event = MomentEvent::from_view_event(moment.event, visibility);
    Some((event, event.describe(&moment.game, db, catalog, labels)))
}

impl MomentEvent {
    fn from_view_event(event: ViewEvent, visibility: Visibility) -> Self {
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
            ViewEvent::Played { seat, card } => Self::Played { seat, card },
            ViewEvent::Attacked { attacker, target } => Self::Attacked { attacker, target },
            ViewEvent::UnitDamaged { unit, amount } => Self::UnitDamaged { unit, amount },
            ViewEvent::LeaderDamaged { seat, amount } => Self::LeaderDamaged { seat, amount },
            ViewEvent::LeaderHealed { seat, amount } => Self::LeaderHealed { seat, amount },
            ViewEvent::LeaderLifeSet { seat, life } => Self::LeaderLifeSet { seat, life },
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
            ViewEvent::StatsChanged { unit } => Self::StatsChanged { unit },
            ViewEvent::KeywordsChanged { unit } => Self::KeywordsChanged { unit },
            ViewEvent::CountdownChanged { unit } => Self::CountdownChanged { unit },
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
            ViewEvent::Burned { seat, card } => Self::Burned {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
            },
            ViewEvent::PutInCemetery { seat, card } => Self::PutInCemetery { seat, card },
            ViewEvent::CemeteryChanged { seat, amount } => Self::CemeteryChanged { seat, amount },
            ViewEvent::Discarded { seat, card } => Self::Discarded {
                seat,
                card: hand_card(seat, card.known_to, card.truth),
            },
            ViewEvent::BanishedFromHand { seat, count } => Self::BanishedFromHand { seat, count },
            ViewEvent::HandReduced { seat, count } => Self::HandReduced { seat, count },
        }
    }

    /// ログに出す文。ユニットの名前は出来事の直後の盤面 `game` から引く。
    fn describe(self, game: &Game, db: &CardDb, catalog: &CardCatalog, labels: Labels) -> String {
        let card = |id: CardId| card_name(catalog, id);
        let unit = |id: InstanceId| board_card(game, id).map_or("?", card);
        match self {
            Self::TurnStarted { seat } => labels.moment_turn_started(seat),
            Self::TurnEnded { seat } => labels.moment_turn_ended(seat),
            Self::AbilityFired { seat, card: id, .. } => labels.moment_ability(seat, card(id)),
            Self::Played { seat, card: id } => labels.moment_play(seat, card(id)),
            Self::Attacked { attacker, target } => {
                let target = match target {
                    AttackTarget::Leader => labels.target_leader(),
                    AttackTarget::Unit(id) => unit(id),
                };
                labels.moment_attack(unit(attacker), target)
            }
            Self::UnitDamaged { unit: id, amount } => labels.moment_damage(unit(id), amount),
            Self::LeaderDamaged { seat, amount } => labels.moment_leader_damage(seat, amount),
            Self::LeaderHealed { seat, amount } => labels.moment_leader_heal(seat, amount),
            Self::LeaderLifeSet { seat, life } => labels.moment_leader_life(seat, life),
            Self::Destroyed { card: id, .. } => labels.moment_destroyed(card(id)),
            Self::Banished { card: id, .. } => labels.moment_banished(card(id)),
            Self::ReturnedToHand { card: id, .. } => labels.moment_returned(card(id)),
            Self::SentToCemetery { card: id, .. } => labels.moment_sent_to_cemetery(card(id)),
            Self::Entered { seat, card: id, .. } => labels.moment_entered(seat, card(id)),
            Self::Transformed { card: id, .. } => labels.moment_transformed(card(id)),
            Self::Evolved {
                unit: id,
                super_evolve,
            } => labels.moment_evolved(unit(id), super_evolve),
            Self::StatsChanged { unit: id } => labels.moment_stats(unit(id)),
            Self::KeywordsChanged { unit: id } => labels.moment_keywords(unit(id)),
            Self::CountdownChanged { unit: id } => labels.moment_countdown(unit(id)),
            Self::SigilsChanged { unit: id } => {
                let kind = board_card(game, id)
                    .and_then(|card| db.contains(card).then(|| db.get(card)))
                    .and_then(CardDef::sigil_kind);
                labels.moment_sigils(unit(id), kind)
            }
            Self::CrestGained { seat, card: id } => labels.moment_crest_gained(seat, card(id)),
            Self::CrestLost { seat, card: id } => labels.moment_crest_lost(seat, card(id)),
            Self::FaithChanged { seat, faith, value } => {
                labels.moment_faith_changed(seat, card(faith), value)
            }
            Self::Drawn { seat, card: id } => labels.moment_draw(seat, id.map(card)),
            Self::AddedToHand { seat, card: id } => labels.moment_add_to_hand(seat, id.map(card)),
            Self::Burned { seat, card: id } => labels.moment_burned(seat, id.map(card)),
            Self::PutInCemetery { seat, card: id } => labels.moment_put_in_cemetery(seat, card(id)),
            Self::CemeteryChanged { seat, amount } => labels.moment_cemetery_changed(seat, amount),
            Self::Discarded { seat, card: id } => labels.moment_discarded(seat, id.map(card)),
            Self::BanishedFromHand { seat, count } => labels.moment_banished_from_hand(seat, count),
            Self::HandReduced { seat, count } => labels.moment_hand_reduced(seat, count),
        }
    }
}

/// この経過を `visibility` の見る側に出してよいか。
///
/// 手札で働く能力を解決している間の経過は、その手札を見せてよいときだけ出す。
fn shows_moment(moment: &Moment, visibility: Visibility) -> bool {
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

/// `id` が指す場のユニットかリーダーエリアのクレストのカードの種類。
fn board_card(game: &Game, id: InstanceId) -> Option<CardId> {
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
