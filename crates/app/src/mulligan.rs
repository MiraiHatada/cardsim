//! マリガンの場面に描くもの。
//!
//! 自分の手札だけが見えるときは、自分が決めるまで相手が先に決めたことを隠す [fact:screen.mulligan]。
//! 両者の手札が見えるときは、進み具合と戻したカードをそのまま表示する [fact:screen.mulligan-spectate]。
//! 画面側で公開範囲を判定せずに済むように、ここで表示する情報を絞る。

use std::collections::BTreeMap;

use cardsim_core::state::OPENING_HAND;
use cardsim_core::{Action, CardDb, CardId, Class, Phase, Seat};
use cardsim_data::CardCatalog;

use crate::board::{BoardView, HandView, Visibility, card_name};
use crate::session::Session;

/// マリガンの場面に描くもの。席ごとに、見せてよいものだけを持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganView {
    /// 先攻・後攻の順。
    pub seats: [MulliganSeat; 2],
}

/// マリガン中のプレイヤーごとの表示内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganSeat {
    pub seat: Seat,
    pub class: Option<Class>,
    pub state: MulliganState,
    /// 初期手札4枚。マリガンを決めた後は引き直し直後の4枚。
    pub cards: Vec<HandView>,
    /// 戻したカードとその位置。決める前や決定を隠している間は `None`。
    pub exchange: Option<MulliganExchange>,
    /// 人が選んだ戻し方。最新の盤面を表示しているときだけ、CPUの決定を待つ間も含めて保持する。
    pub choice: Option<MulliganChoice>,
}

/// 人が選んだ戻し方と決定の有無。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MulliganChoice {
    /// 戻す印（列の順）。
    pub swaps: [bool; OPENING_HAND],
    /// 相手のCPUが決めるのを待っているか。待っている間は戻す印も決定も変えられない。
    pub queued: bool,
}

/// マリガン中に表示するデッキの一覧の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckRow {
    pub id: CardId,
    pub cost: u8,
    pub name: String,
    /// デッキに残る枚数。手札の分は引いてある。0もある。
    pub remaining: usize,
}

/// `seat` のデッキから表示中の盤面の手札を除いた中身を、コストの順に並べる。
/// 手札が見えないか、デッキの中身が分からなければ `None`。
pub(crate) fn remaining_deck(
    session: &Session,
    db: &CardDb,
    catalog: &CardCatalog,
    seat: Seat,
    visibility: Visibility,
) -> Option<Vec<DeckRow>> {
    if !visibility.hand_face_up[seat.index()] {
        return None;
    }
    let deck = &session.setup()?.decks[seat.index()];
    if deck.len() < OPENING_HAND {
        return None;
    }
    let mut counts: BTreeMap<CardId, usize> = BTreeMap::new();
    for &id in deck {
        *counts.entry(id).or_default() += 1;
    }
    for card in &session.game().player(seat).hand {
        if let Some(count) = counts.get_mut(&card.card()) {
            *count = count.saturating_sub(1);
        }
    }
    let mut rows: Vec<DeckRow> = counts
        .into_iter()
        .map(|(id, remaining)| DeckRow {
            id,
            cost: if db.contains(id) { db.get(id).cost } else { 0 },
            name: card_name(db, catalog.get(id), id),
            remaining,
        })
        .collect();
    rows.sort_by_key(|row| (row.cost, row.id));
    Some(rows)
}

/// プレイヤーごとに表示するマリガンの進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MulliganState {
    /// 自分の番を待っている。
    Waiting,
    /// 選んでいる。
    Choosing,
    /// 決め終えた。
    Decided,
}

/// 戻したカード。何も戻さなければ空。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganExchange {
    /// 手札が見える場合は戻したカードの列。`cards` の同じ列に引き直したカードが入る。
    pub columns: Vec<usize>,
    /// 戻したカード。`columns` と同じ順。
    pub returned: Vec<HandView>,
}

/// 履歴の位置 `step` がマリガン中か後攻が決めた直後なら、その場面を返す。
pub(crate) fn mulligan_view(
    session: &Session,
    db: &CardDb,
    catalog: &CardCatalog,
    step: usize,
    visibility: Visibility,
) -> Option<MulliganView> {
    let steps = session.steps();
    let shown = steps.get(step)?;
    // 途中の盤面から始まる記録には先攻のマリガンがない。
    if steps[0].game.phase != Phase::Mulligan(Seat::First) {
        return None;
    }
    let just_decided = step
        .checked_sub(1)
        .is_some_and(|before| steps[before].game.phase == Phase::Mulligan(Seat::Second));
    if !matches!(shown.game.phase, Phase::Mulligan(_)) && !just_decided {
        return None;
    }
    // 各プレイヤーがマリガンを決めた手の添え字と、戻したカードの列を示すビット集合。
    let decisions = [Seat::First, Seat::Second].map(|seat| {
        steps[..=step]
            .windows(2)
            .enumerate()
            .find_map(|(index, pair)| match pair[1].action {
                Some(Action::Mulligan { swap }) if pair[0].game.phase == Phase::Mulligan(seat) => {
                    Some((index + 1, swap))
                }
                _ => None,
            })
    });
    let face_up = visibility.hand_face_up;
    let hand = |at: usize, seat: Seat| {
        BoardView::build(&steps[at].game, db, catalog, visibility).seats[seat.index()]
            .hand
            .clone()
    };
    let classes = session.seat_classes();
    let seats = [Seat::First, Seat::Second].map(|seat| {
        let own = seat.index();
        let other = seat.other().index();
        // 自分が決めるまでは、手札を伏せた相手が先に決めても選択中と表示する。
        let concealed = !face_up[own] && face_up[other] && decisions[other].is_none();
        let state = if concealed {
            MulliganState::Choosing
        } else if decisions[own].is_some() {
            MulliganState::Decided
        // 片方だけが見えるときに `Waiting` から変わると、相手が決めたことが分かる。
        } else if face_up[0] != face_up[1] || shown.game.phase == Phase::Mulligan(seat) {
            MulliganState::Choosing
        } else {
            MulliganState::Waiting
        };
        // 先攻がターン開始時に引くカードを含めないように、各プレイヤーが決めた直後の手札を使う。
        let cards = if face_up[own] {
            hand(decisions[own].map_or(step, |(at, _)| at), seat)
        } else {
            vec![HandView::Hidden; OPENING_HAND]
        };
        let exchange = decisions[own].filter(|_| !concealed).map(|(at, swap)| {
            let swapped: Vec<usize> = (0..OPENING_HAND)
                .filter(|column| swap & (1 << column) != 0)
                .collect();
            if face_up[own] {
                let before = hand(at - 1, seat);
                MulliganExchange {
                    returned: swapped
                        .iter()
                        .map(|&column| before[column].clone())
                        .collect(),
                    columns: swapped,
                }
            } else {
                // 実際の位置は相手の手札を推測する手がかりになるので、戻した枚数分の列を左から割り当てる。
                MulliganExchange {
                    columns: (0..swapped.len()).collect(),
                    returned: vec![HandView::Hidden; swapped.len()],
                }
            }
        });
        // 進めない盤面では選ばせない。
        // 伏せた相手の決定の前後で変わらないように、盤面の手番ではなく進み具合で決める。
        let selectable = step == session.current()
            && session.can_advance()
            && session.human_seats()[own]
            && state == MulliganState::Choosing
            && decisions[own].is_none();
        let choice = selectable.then(|| MulliganChoice {
            swaps: session.mulligan_swaps(),
            queued: false,
        });
        MulliganSeat {
            seat,
            class: classes[own],
            state,
            cards,
            exchange,
            choice,
        }
    });
    Some(MulliganView { seats })
}
