//! 再生の1手の区切りと、再生に渡す値。
//!
//! 宣言から確定の `Choose` までを1手とする。非公開のエクストラPPの有効化・解除は続く手に含める。
//! 末尾で隠した手は直前の手に含める。先攻のマリガンだけを隠すときは、その直後の盤面を始点にする。
//! 手の数と並びから、隠した手があることが分からないようにするため。
//! 見せてよいかの判断は全部ここで済ませ、再生する側には見える範囲を適用した後の値だけを渡す。

use cardsim_core::{
    Action, AttackTarget, CardDb, Game, InstanceId, Moment, Phase, Pick, Seat, Target, Unit,
    ViewEvent,
};

use crate::board::{BoardCardView, BoardView, PhaseView, Visibility, concealed_mulligan};
use crate::cards::Cards;
use crate::interaction::Zone;
use crate::moments::{MomentView, shows_moment};
use crate::session::{Session, Step};

/// 見る側にとっての1手。添字は履歴の盤面の添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveSpan {
    /// 始まりの盤面。ふだんは宣言の前で、前の区切りの終わり。
    pub start: usize,
    /// 宣言の手。
    pub declared: usize,
    /// 確定の手。選択が無ければ `declared` と同じ。
    pub confirmed: usize,
    /// 終わりの盤面。末尾に隠した手があれば、最後の区切りはそこまで含む。
    pub end: usize,
}

/// 履歴を、見る側にとっての1手に分けたもの。‹・›・連続再生・ターンからの分岐が使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveList {
    first: usize,
    moves: Vec<MoveSpan>,
    waiting: Option<usize>,
}

impl MoveList {
    /// `visibility` で指定した公開範囲に従って `session` の履歴を1手ずつに分ける。表示位置にはよらない。
    pub fn of(session: &Session, visibility: Visibility) -> Self {
        Self::of_steps(session.steps(), visibility)
    }

    fn of_steps(steps: &[Step], visibility: Visibility) -> Self {
        let concealed = concealed_mulligan(steps, visibility);
        let mut moves = Vec::new();
        let mut start = 0;
        let mut declared = None;
        for index in 1..steps.len() {
            if declared.is_none() {
                if Some(index) == concealed || hidden_extra_pp(steps, index, visibility) {
                    continue;
                }
                declared = Some(index);
            }
            if matches!(steps[index].game.phase, Phase::Choosing(_)) {
                continue;
            }
            if let Some(declared) = declared.take() {
                moves.push(MoveSpan {
                    start,
                    declared,
                    confirmed: index,
                    end: index,
                });
                start = index;
            }
        }
        let latest = steps.len().saturating_sub(1);
        // 選択中のプレイヤーの手札が見えていれば、未確定の手は区切りにせず「入力待ち」とする。
        let choosing_in_sight = declared.is_some()
            && matches!(
                steps[latest].game.phase,
                Phase::Choosing(seat) if visibility.hand_face_up[seat.index()]
            );
        let mut first = 0;
        let mut waiting = None;
        if choosing_in_sight {
            waiting = Some(latest);
        } else if latest > start {
            match moves.last_mut() {
                Some(last) => last.end = latest,
                None => first = latest,
            }
        }
        Self {
            first,
            moves,
            waiting,
        }
    }

    /// 最初の盤面。
    pub fn first(&self) -> usize {
        self.first
    }

    /// 1手の区切り。古い順。
    pub fn moves(&self) -> &[MoveSpan] {
        &self.moves
    }

    /// 人が選んでいる途中の最新の盤面。無ければ `None`。
    pub fn waiting(&self) -> Option<usize> {
        self.waiting
    }

    /// 移動で止まる盤面の中で、いちばん後ろのもの。
    pub fn latest(&self) -> usize {
        self.waiting
            .or_else(|| self.moves.last().map(|last| last.end))
            .unwrap_or(self.first)
    }

    /// `at` より前で止まる盤面。
    pub fn previous_stop(&self, at: usize) -> Option<usize> {
        self.stops().filter(|&stop| stop < at).last()
    }

    /// `at` より後で止まる盤面。
    pub fn next_stop(&self, at: usize) -> Option<usize> {
        self.stops().find(|&stop| stop > at)
    }

    /// 盤面 `step` を見せる区切りの番号。どの区切りにも入らなければ `None`。
    pub fn move_at(&self, step: usize) -> Option<usize> {
        self.moves
            .iter()
            .position(|span| span.start < step && step <= span.end)
    }

    fn stops(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.first)
            .chain(self.moves.iter().map(|span| span.end))
            .chain(self.waiting)
    }
}

/// `index` の手が非公開のエクストラPPの有効化または解除か [rule:extra-pp.arm-hidden]。
fn hidden_extra_pp(steps: &[Step], index: usize, visibility: Visibility) -> bool {
    let Phase::Main(seat) = steps[index - 1].game.phase else {
        return false;
    };
    matches!(steps[index].action, None | Some(Action::ArmExtraPp))
        && !visibility.shows_extra_pp_arm(seat)
}

/// 1手で最初にしたこと。手札の位置は、手札を見せている席だけが持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declaration {
    Mulligan {
        seat: Seat,
    },
    Play {
        seat: Seat,
        hand: Option<usize>,
    },
    Attack {
        seat: Seat,
        attacker: InstanceId,
        target: AttackTarget,
    },
    Evolve {
        seat: Seat,
        unit: InstanceId,
    },
    SuperEvolve {
        seat: Seat,
        unit: InstanceId,
    },
    /// 【アクト】。
    Act {
        seat: Seat,
        unit: InstanceId,
    },
    /// 【融合】。
    Fuse {
        seat: Seat,
        hand: Option<usize>,
    },
    EndTurn {
        seat: Seat,
    },
    ArmExtraPp {
        seat: Seat,
    },
    DisarmExtraPp {
        seat: Seat,
    },
}

/// 選択した対象または【モード】。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// 場の個体。
    Unit(InstanceId),
    Leader(Seat),
    /// 手札を見せている席の手札。`slot` は選んだときの位置。
    Hand {
        seat: Seat,
        slot: usize,
    },
    /// 【モード】の選択肢（0 =（1））。
    Mode(usize),
}

/// 手の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveOrigin {
    /// 人が今入力した手。
    Input,
    /// それ以外（CPUの手、過去の手の再生）。
    Other,
}

/// 再生に渡す1手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayMove {
    /// 始まりの盤面。ふだんは宣言の前。人が今入力した手は、確定の直前の盤面。
    pub start: BoardView,
    /// 何をしたか。区切りが選択の途中から始まる記録では `None`。
    pub declaration: Option<Declaration>,
    /// 選んだ順。見せていない手札から選んだことは入れない [rule:choose.hand-hidden]。
    pub chosen: Vec<Chosen>,
    /// 経過。生成を省いたときは空。
    pub moments: Vec<MomentView>,
    /// 公開範囲に含まれる経過があるか。経過の生成を省いても判定する。
    pub has_moments: bool,
    /// 終わりの盤面。最後の経過の盤面とは限らない。
    pub end: BoardView,
    pub origin: MoveOrigin,
    /// この手に適用した公開範囲。
    pub visibility: Visibility,
}

impl Cards {
    /// 履歴の `step` 番目の盤面。範囲外なら `None`。
    ///
    /// 対象や【モード】を選ぶ間は宣言を取り消せるので、宣言直前の盤面を表示する [rule:choose.pending-hidden]。
    /// 宣言後の【コンボ】などで候補が変わるため、`Game` は宣言を反映した盤面を持つ。
    /// その盤面からは選択の状態だけを取り、プレイしたカードは表示する手札から抜く。
    pub fn board_at(
        &self,
        session: &Session,
        step: usize,
        visibility: Visibility,
    ) -> Option<BoardView> {
        let build =
            |step: &Step| BoardView::build(&step.game, self.db(), self.catalog(), visibility);
        let shown = build(session.step(step)?);
        let Some(before) = session.before_choice_at(step) else {
            return Some(shown);
        };
        let mut board = build(session.step(before)?);
        board.phase = shown.phase;
        // 手札を見せない席の選択は、段階も宣言する前のまま。
        if let (PhaseView::Choosing { seat, .. }, Some(Action::Play { hand })) =
            (&board.phase, session.step(before + 1)?.action)
        {
            let seat = &mut board.seats[seat.index()];
            seat.hand.remove(hand);
            seat.hand_len -= 1;
        }
        Some(board)
    }

    /// 【進化時】や【アクト】の選択中に拡大表示する場のカード。
    /// 絵は選び終えた後のもの（進化なら進化後）で、攻撃力と体力は実機と同じく宣言する直前のまま。
    pub fn acting_card(&self, session: &Session, visibility: Visibility) -> Option<BoardCardView> {
        let step = session.current();
        let game = &session.step(step)?.game;
        let settled = BoardView::build(game, self.db(), self.catalog(), visibility);
        let PhaseView::Choosing { choice, .. } = &settled.phase else {
            return None;
        };
        let zone = choice.source?;
        let find = |board: &BoardView| {
            let mut cards = board.seat(zone.seat).board.iter();
            cards
                .find(|card| Zone::board(zone.seat, card.slot) == zone)
                .cloned()
        };
        let declared = find(&self.board_at(session, step, visibility)?)?;
        Some(BoardCardView {
            stats: declared.stats,
            ..find(&settled)?
        })
    }

    /// 区切り `span` を再生に渡す1手にする。`with_moments` が偽なら、経過とその盤面を作らない。
    /// `span` が今の履歴の範囲に無ければ `None`。
    pub fn replay_move(
        &self,
        session: &Session,
        span: MoveSpan,
        visibility: Visibility,
        origin: MoveOrigin,
        with_moments: bool,
    ) -> Option<ReplayMove> {
        let steps = session.steps();
        if span.declared == 0
            || span.declared > span.confirmed
            || span.confirmed > span.end
            || span.start >= span.declared
            || span.end >= steps.len()
        {
            return None;
        }
        let start = match origin {
            MoveOrigin::Input => span.confirmed - 1,
            MoveOrigin::Other => span.start,
        };
        let moments = if with_moments {
            self.shown_moments(steps, span, visibility)
                .filter_map(|moment| {
                    MomentView::build(moment, self.db(), self.catalog(), visibility)
                })
                .collect()
        } else {
            Vec::new()
        };
        Some(ReplayMove {
            start: self.board_at(session, start, visibility)?,
            declaration: declaration(steps, span.declared, visibility),
            chosen: chosen(steps, span, visibility),
            has_moments: self.shown_moments(steps, span, visibility).next().is_some(),
            moments,
            end: self.board_at(session, span.end, visibility)?,
            origin,
            visibility,
        })
    }

    /// 区切りのうち公開範囲に含まれる経過。元から【ラストワード】が無ければ喪失を表示しない。
    fn shown_moments<'a>(
        &'a self,
        steps: &'a [Step],
        span: MoveSpan,
        visibility: Visibility,
    ) -> impl Iterator<Item = &'a Moment> + 'a {
        (span.start + 1..=span.end)
            .flat_map(move |index| {
                let previous = &steps[index - 1].game;
                let moments = &steps[index].moments;
                moments.iter().enumerate().filter(move |&(at, moment)| {
                    let before = at
                        .checked_sub(1)
                        .map_or(previous, |before| &moments[before].game);
                    shows_moment(moment, visibility)
                        && match moment.event {
                            ViewEvent::LastWordsLost { unit } => {
                                had_last_words(before, unit, self.db(), visibility)
                            }
                            _ => true,
                        }
                })
            })
            .map(|(_, moment)| moment)
    }
}

/// `game` の場の `unit` が、見る側に分かる【ラストワード】を持っていたか。
fn had_last_words(game: &Game, unit: InstanceId, db: &CardDb, visibility: Visibility) -> bool {
    let found = [Seat::First, Seat::Second].into_iter().find_map(|seat| {
        let unit = game.player(seat).board.iter().find(|u| u.id == unit)?;
        Some((seat, unit))
    });
    let Some((seat, unit)) = found else {
        return false;
    };
    if visibility.hand_face_up[seat.index()] {
        unit.has_last_words(db)
    } else {
        shows_last_words_on_board(unit, db)
    }
}

/// 手札で受けた喪失と付与を除いて、【ラストワード】を持つか。相手に見える値。
fn shows_last_words_on_board(unit: &Unit, db: &CardDb) -> bool {
    let printed = db
        .get(unit.card)
        .card_abilities()
        .any(|(_, ability)| ability.trigger.is_last_words())
        && !unit.lost_last_words_on_board(db);
    printed
        || unit.board_granted().iter().any(|&(card, ability)| {
            db.get(card).abilities[usize::from(ability)]
                .trigger
                .is_last_words()
        })
}

fn declaration(steps: &[Step], declared: usize, visibility: Visibility) -> Option<Declaration> {
    let before = &steps[declared - 1].game;
    let seat = before.deciding_seat()?;
    let shown = |hand: usize| visibility.hand_face_up[seat.index()].then_some(hand);
    let unit = |index: usize| before.player(seat).board.get(index).map(|u| u.id);
    let Some(action) = steps[declared].action else {
        return Some(Declaration::DisarmExtraPp { seat });
    };
    Some(match action {
        Action::Mulligan { .. } => Declaration::Mulligan { seat },
        Action::Play { hand } => Declaration::Play {
            seat,
            hand: shown(hand),
        },
        Action::Attack { attacker, target } => Declaration::Attack {
            seat,
            attacker: unit(attacker)?,
            target: match target {
                Target::Leader => AttackTarget::Leader,
                Target::Follower(index) => {
                    AttackTarget::Unit(before.player(seat.other()).board.get(index)?.id)
                }
            },
        },
        Action::Evolve { unit: index } => Declaration::Evolve {
            seat,
            unit: unit(index)?,
        },
        Action::SuperEvolve { unit: index } => Declaration::SuperEvolve {
            seat,
            unit: unit(index)?,
        },
        Action::Engage { unit: index } => Declaration::Act {
            seat,
            unit: unit(index)?,
        },
        Action::Fuse { hand } => Declaration::Fuse {
            seat,
            hand: shown(hand),
        },
        Action::EndTurn => Declaration::EndTurn { seat },
        Action::ArmExtraPp => Declaration::ArmExtraPp { seat },
        Action::Choose(_) => return None,
    })
}

fn chosen(steps: &[Step], span: MoveSpan, visibility: Visibility) -> Vec<Chosen> {
    (span.declared + 1..=span.confirmed)
        .filter_map(|index| {
            let Some(Action::Choose(pick)) = steps[index].action else {
                return None;
            };
            let before = &steps[index - 1].game;
            let Phase::Choosing(seat) = before.phase else {
                return None;
            };
            let unit = |owner: Seat, index: usize| {
                before
                    .player(owner)
                    .board
                    .get(index)
                    .map(|u| Chosen::Unit(u.id))
            };
            match pick {
                Pick::Enemy(index) => unit(seat.other(), index),
                Pick::Ally(index) => unit(seat, index),
                Pick::EnemyLeader => Some(Chosen::Leader(seat.other())),
                Pick::Hand(slot) => {
                    visibility.hand_face_up[seat.index()].then_some(Chosen::Hand { seat, slot })
                }
                Pick::Mode(mode) => Some(Chosen::Mode(mode)),
                Pick::Done => None,
            }
        })
        .collect()
}
