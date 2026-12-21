//! 成立（`Enactment`）と成立直前の帳簿（`Ledger`）。
//!
//! 成立は行動そのものがルールの帳簿に及ぼす変化。
//! 選択中は仮の盤面に適用し、確定時に書き込む記録は `Pending` が保持する。
//! 選んでいる間は記録を書かない [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。

use alloc::vec;
use alloc::vec::Vec;

use crate::Timed;
use crate::card::{CardId, Tribes};
use crate::moments::AttackTarget;
use crate::state::{Evolution, Game, InstanceId, Phase, PickClose, ReserveCard, Seat, Unit};
use crate::trace::PublicPlay;

/// 成立が動かす帳簿の、宣言直前の写し。
///
/// 盤面の読み手を変えずに済むよう、実体は `Player`・`Unit`・手札に置いたまま、写しと復元の処理だけをこの型に持たせる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ledger {
    pub seat: Seat,
    pub pp: u8,
    pub extra_pp: bool,
    pub extra_pp_armed: bool,
    pub combo: u8,
    pub ep: u8,
    pub sep: u8,
    pub evolved_this_turn: bool,
    pub hand_len: usize,
    pub unit: Option<LedgerUnit>,
}

/// 帳簿のうち、行動するユニットの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LedgerUnit {
    pub id: InstanceId,
    pub evolution: Evolution,
    /// 宣言直前の攻撃力の正（永続の分と席ごとの箱）。
    pub atk: Timed<i32>,
    pub life: i32,
    pub max_life: i32,
    pub engage_used: bool,
}

impl Ledger {
    /// 行動するプレイヤーと、ユニットが行動する場合はそのユニットの帳簿を写す。
    pub fn capture(game: &Game, seat: Seat, unit: Option<InstanceId>) -> Self {
        let p = game.player(seat);
        let unit = unit.and_then(|id| {
            game.find_unit(id).map(|(s, i)| {
                let u: &Unit = &game.player(s).board[i];
                LedgerUnit {
                    id: u.id,
                    evolution: u.evolution,
                    atk: u.atk_parts,
                    life: u.life,
                    max_life: u.max_life,
                    engage_used: u.engage_used,
                }
            })
        });
        Self {
            seat,
            pp: p.pp,
            extra_pp: p.extra_pp,
            extra_pp_armed: p.extra_pp_armed,
            combo: p.combo,
            ep: p.ep,
            sep: p.sep,
            evolved_this_turn: p.evolved_this_turn,
            hand_len: p.hand.len(),
            unit,
        }
    }

    /// 写しを `game` に重ねる。盤面の公開の値を宣言の直前に戻す。
    ///
    /// 手札の中身は持たないので、枚数を戻すときは中身の無い `ReserveCard` を置く。
    /// 重ねた盤面の隠れた手札は読まない（相手の見え方を決める公開の値だけに使う）。
    pub fn apply(&self, game: &mut Game) {
        let p = &mut game.players[self.seat.index()];
        p.pp = self.pp;
        p.extra_pp = self.extra_pp;
        p.extra_pp_armed = self.extra_pp_armed;
        p.combo = self.combo;
        p.ep = self.ep;
        p.sep = self.sep;
        p.evolved_this_turn = self.evolved_this_turn;
        if p.hand.len() > self.hand_len {
            p.hand.truncate(self.hand_len);
        }
        while p.hand.len() < self.hand_len {
            p.hand
                .push(ReserveCard::new(InstanceId::NONE, CardId::new(0)));
        }
        if let Some(unit) = &self.unit
            && let Some((seat, i)) = game.find_unit(unit.id)
        {
            let u = &mut game.players[seat.index()].board[i];
            u.evolution = unit.evolution;
            u.atk_parts = unit.atk;
            u.refresh_atk();
            u.life = unit.life;
            u.max_life = unit.max_life;
            u.engage_used = unit.engage_used;
        }
    }
}

/// 成立。行動1つがルールの帳簿に及ぼす変化と、その直前の帳簿を持つ。
/// 選んでいる間は記録を書かない [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Enactment {
    /// 手札を離れ、PPを払い、【コンボ】を1増やした。
    Play {
        before: Ledger,
        seat: Seat,
        id: InstanceId,
        card: CardId,
        played: PublicPlay,
        original_cost: u8,
    },
    /// EP・SEPを払い、このターンに進化したことを立て、進化の状態とステータスを変えた。
    Evolve {
        before: Ledger,
        seat: Seat,
        unit: InstanceId,
        super_evolve: bool,
        manual: bool,
    },
    /// PPを払い、アクトした印を立てた。
    Engage {
        before: Ledger,
        seat: Seat,
        unit: InstanceId,
        card: CardId,
        tribes: Tribes,
    },
    /// 素材が手札を離れ、融合した。素材は最後の選択で決まるので確定の時に完成する。
    Fuse {
        before: Ledger,
        seat: Seat,
        target: InstanceId,
        materials: Vec<(InstanceId, CardId)>,
    },
    /// 攻撃の回数を増やし、【潜伏】を解き、攻撃した。
    Attack {
        before: Ledger,
        seat: Seat,
        attacker: InstanceId,
        target: AttackTarget,
        ambushed: bool,
    },
    /// エクストラPPのスイッチを入れた。
    ArmExtraPp { before: Ledger, seat: Seat },
    /// ターンを終了した。
    EndTurn { before: Ledger, seat: Seat },
}

impl Enactment {
    /// 成立の直前の帳簿。
    pub fn before(&self) -> &Ledger {
        match self {
            Self::Play { before, .. }
            | Self::Evolve { before, .. }
            | Self::Engage { before, .. }
            | Self::Fuse { before, .. }
            | Self::Attack { before, .. }
            | Self::ArmExtraPp { before, .. }
            | Self::EndTurn { before, .. } => before,
        }
    }

    /// 成立の直前の帳簿（書き換え用）。
    pub fn before_mut(&mut self) -> &mut Ledger {
        match self {
            Self::Play { before, .. }
            | Self::Evolve { before, .. }
            | Self::Engage { before, .. }
            | Self::Fuse { before, .. }
            | Self::Attack { before, .. }
            | Self::ArmExtraPp { before, .. }
            | Self::EndTurn { before, .. } => before,
        }
    }

    /// 行動したプレイヤーの席。
    pub fn seat(&self) -> Seat {
        self.before().seat
    }

    /// 確定した記録から復元した手札に、選択中の仮の成立を適用する。
    pub fn apply_to_hand(&self, hand: &mut Vec<ReserveCard>) {
        match self {
            Self::Play { id, .. } => {
                if let Some(i) = hand.iter().position(|card| card.id == *id) {
                    hand.remove(i);
                }
            }
            Self::Evolve { .. }
            | Self::Engage { .. }
            | Self::Fuse { .. }
            | Self::Attack { .. }
            | Self::ArmExtraPp { .. }
            | Self::EndTurn { .. } => {}
        }
    }
}

impl Game {
    /// 選んでいるプレイヤーの相手に見える盤面。
    /// 選択中は宣言直前の帳簿を重ね、`pending` を外して段階を選択者の `Phase::Main` に戻した複製を返す。
    /// 選んでいないときはそのままの複製を返す。
    ///
    /// プレイしたカードは手札に戻さず、手札の枚数だけを成立の前に戻す。
    /// プレイしたカードの元の位置は相手には分からない [fact:hand.position]。
    /// 選択しているプレイヤーの手札は枚数だけを参照すること。
    #[must_use]
    pub fn as_seen_by_opponent_during_choosing(&self) -> Game {
        let Phase::Choosing(seat) = self.phase else {
            return self.clone();
        };
        let mut view = self.clone();
        let pending = view.pending.take();
        if let Some(pending) = &pending {
            pending.before().apply(&mut view);
        }
        // 宣言前に戻した盤面でも写しと正が一致することを確かめる。
        debug_assert_eq!(view.check_timed_parts(), None);
        view.phase = Phase::Main(seat);
        view
    }
}

/// 確定の瞬間まで運ぶ、選択の途中の値。
/// 選んでいる間は記録を書かない [rule:choose.pending-hidden] [rule:fusion.target-while-choosing]。
#[derive(Clone, Debug)]
pub struct PendingDraft {
    pub enactment: Enactment,
    /// 確定の瞬間に積む `Pick`（融合先・素材・手札の選択・空の `Pick`）。
    pub(crate) picks: Vec<PendingPick>,
    /// 枠を閉じた理由。枠の番号がそのまま添え字。
    pub(crate) closes: Vec<Option<PickClose>>,
}

impl PendingDraft {
    /// 成立だけを持つ途中の値。選択の記録はまだ無い。
    pub fn new(enactment: Enactment, slots: usize) -> Self {
        Self {
            enactment,
            picks: Vec::new(),
            closes: vec![None; slots],
        }
    }
}

/// 確定時に書き込む選択の記録。
/// 融合先と素材の `Pick` は確定の瞬間まで記録しない [rule:fusion.target-while-choosing]。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PendingPick {
    FuseTarget {
        card: CardId,
        turn: u32,
        target: InstanceId,
    },
    Pick {
        slot: usize,
        id: InstanceId,
    },
    EmptyPick {
        slot: usize,
        reason: PickClose,
    },
}
