//! 1手の中の経過：出来事と、その直後の盤面の組。
//!
//! 画面は行動と行動の間の盤面しか読めないので、ターン開始の処理や能力の連鎖の途中を、この記録で順に見せる。
//! 記録するのは実際に値を変える関数で、前後の盤面の差から出来事を推測しない。
//! 出来事の列は正ではない。能力の解決は一括で行い、その中の節目を写すだけ。
//!
//! 記録は既定で切ってある。`Game::step_recording` の間だけ入る。学習・探索・候補の複製は記録しない。

use alloc::boxed::Box;
use alloc::vec::Vec;

use core::hash::{Hash, Hasher};

use crate::action::{Action, ActionError};
use crate::card::{CardDb, CardId, Keywords};
use crate::state::{Game, InstanceId, Seat};
use crate::trace::{Latent, SeatSet};

/// 攻撃の対象。`Target` の場の番号ではなく、個体で持つ（画面の盤面が入れ替わっても同じものを指す）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackTarget {
    Leader,
    Unit(InstanceId),
}

/// 場のユニットの攻撃力・体力の変化。進化による増加は [`ViewEvent::Evolved`] が表す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatsChange {
    /// 攻撃力・体力の増減。`until` は期限の席で、永続なら `None` [rule:grant.expiry-seat]。
    /// 2倍にする効果は足した量で持つ [rule:stats.double]。
    Added {
        atk: i32,
        life: i32,
        until: Option<Seat>,
    },
    /// 攻撃力・体力の指定 [rule:stats.set-overrides]。指定しない方は `None`。
    Set { atk: Option<i32>, life: Option<i32> },
    /// 回復で実際に戻った体力。
    Healed { amount: i32 },
    /// `seat` のターン終了で切れた攻撃力の増減。`atk` は期限切れ前の攻撃力から期限切れ後の攻撃力を引いた値。
    Expired { seat: Seat, atk: i32 },
}

/// 場のユニットのキーワードの変化。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeywordChange {
    /// 効果が与えたキーワード。付与前から持っていたものも含む。`until` は期限の席で、永続なら `None`。
    Gained {
        keywords: Keywords,
        until: Option<Seat>,
    },
    /// 効果で失ったキーワード。攻撃やダメージによる【潜伏】の解除も含む。
    Lost { keywords: Keywords },
    /// ダメージを防いで【バリア】を消費した。
    BarrierSpent,
    /// すべての能力を失った。キーワードも付与されたテキストも外れる。
    AllAbilitiesLost,
    /// `seat` のターン終了で `keywords` が外れた。
    Expired { seat: Seat, keywords: Keywords },
}

/// 1手の中の経過の出来事。
///
/// 隠れた値（手札・デッキのカードの種類）は [`Latent`] に包み、知るプレイヤーを一緒に持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewEvent {
    TurnStarted {
        seat: Seat,
    },
    TurnEnded {
        seat: Seat,
    },
    /// 能力が働いた。手札かデッキのカードの能力は、その経過を持ち主だけが知る（`Moment::known_to`） [rule:visible.hand-events]。
    /// `source` は働いた公開の個体で、同じカードが複数あっても区別できる。
    /// 手札から捨てたカードと失われたクレストの能力は `None`。クレストは `seat` と `card` で定まる。
    /// 隠れた個体のIDを出さない。
    AbilityFired {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    /// 行動で直接働いた能力の始まり。スペル・【ファンファーレ】・【進化時】・【アクト】・【融合】の能力が対象。
    /// 能力がいくつ働いても行動ごとに1回だけ記録する。働く能力がなければ記録しない。
    /// `source` は能力が働いた公開の個体ID。スペルや手札のカード（融合先）では `None`。
    DirectAbilityStarted {
        seat: Seat,
        source: Option<InstanceId>,
        card: CardId,
    },
    /// [`ViewEvent::AbilityFired`] か [`ViewEvent::DirectAbilityStarted`] で始まった能力の終わり。
    /// 1手の中で始まりと対になる。`seat`・`card`・`Moment::known_to` は始まりと同じ。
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
    /// リーダーの体力を直接変える効果（`Effect::SetOwnLeaderMaxLife` など）の後の体力。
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
    /// 手札が上限のために場から墓場へ行った。破壊ではない [rule:zones.hand-limit]。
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
    /// ユニットへの能力の付与。`card` と `ability` は `Unit::granted` に追加した付与元のカードIDと能力番号。
    TextGranted {
        unit: InstanceId,
        card: CardId,
        ability: u8,
    },
    /// ユニットに【ラストワード】を失わせる効果が働いた。失う能力がなくても記録する。
    LastWordsLost {
        unit: InstanceId,
    },
    /// 場のユニットかクレストのカウントダウンが変わった。`countdown` は変わった後の数。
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
    /// 【信仰】の信仰値が変わった（+1と「信仰値を-N」の支払い）。`faith` は信仰を持つカード、`value` は変わった後の値。
    /// 信仰値は公開の情報なので、手札で働く能力の解決中でも両方の席が知る。
    FaithChanged {
        seat: Seat,
        faith: CardId,
        value: u32,
    },
    Drawn {
        seat: Seat,
        card: Latent<CardId>,
    },
    AddedToHand {
        seat: Seat,
        card: Latent<CardId>,
    },
    /// 手札が上限であふれて燃えた [rule:zones.hand-limit]。
    Burned {
        seat: Seat,
        card: Latent<CardId>,
    },
    /// プレイしたスペルのカードが解決後に墓場へ行った [rule:graveyard.count]。
    /// 破壊・捨てる・あふれは、それぞれの出来事が表す。
    PutInCemetery {
        seat: Seat,
        card: CardId,
    },
    /// 墓場の数が変わった。カードを送った分はそれぞれの出来事が表すので、ここに入るのは「墓場を+n」の分（正）と【ネクロマンス】で使った分（負）。
    CemeteryChanged {
        seat: Seat,
        amount: i32,
    },
    /// 手札のカードを捨てた。
    /// どのカードかを知る席を持つ：ふつうは両者に見え、手札の証拠のアミュレットを捨てる効果では持ち主だけが知る [rule:discard.hand-clue]。
    Discarded {
        seat: Seat,
        card: Latent<CardId>,
    },
    /// 手札のカードが消滅した（(card:90061140) など）。
    /// 消滅したことは両者に見えるが、どのカードかは持ち主だけが知るので、枚数だけを持つ [rule:leave.banish-hand-hidden]。
    BanishedFromHand {
        seat: Seat,
        count: usize,
    },
    /// 手札が減った。1枚ごとの出来事を積まない移動（デッキへ戻す、【融合】の素材など）の枚数。
    HandReduced {
        seat: Seat,
        count: usize,
    },
}

/// 1手の中の経過の1つ：出来事と、その直後の盤面の組。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    pub event: ViewEvent,
    /// この経過を知るプレイヤー。手札・デッキで働く能力を解決している間の経過は、持ち主だけが知る [rule:visible.hand-events]。
    pub known_to: SeatSet,
    /// 出来事の直後の盤面。記録を持たない（`history` と経過の記録を外す）。
    /// 盤面を変える出来事どうしが同じ盤面を持ってよいのは、ルールの上で同時に起きるときだけ。
    pub game: Game,
}

/// 積んだ経過と、手札で働く能力を解決している間の持ち主。
#[derive(Debug, Default)]
struct Log {
    moments: Vec<Moment>,
    private_to: Option<Seat>,
}

/// 経過の記録。ゲームの状態ではないので、等値比較とハッシュに入れない。
///
/// 記録を持っている間の `Game::clone` は、記録を写さない（`Moment::game` が記録を持たないため）。
/// `Vec` を直接持たないのは、`Game` の大きさを1ワードに保つため。
#[derive(Debug, Default)]
pub struct MomentLog(
    // `Vec` を直接持つと `Game` が2ワード増える（`sizes.rs` が見る）。
    Option<Box<Log>>,
);

impl Clone for MomentLog {
    /// 記録は盤面の状態ではない。複製した盤面は記録を持たない。
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for MomentLog {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for MomentLog {}

impl Hash for MomentLog {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

impl MomentLog {
    /// 記録を始める。前の記録は捨てる。
    pub(crate) fn start(&mut self) {
        self.0 = Some(Box::default());
    }

    /// 記録を終え、積んだ経過を返す。盤面に記録は残らない。
    pub(crate) fn finish(&mut self) -> Vec<Moment> {
        self.0.take().map(|log| log.moments).unwrap_or_default()
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.0.is_some()
    }

    /// 解決中の経過を知るプレイヤー。手札で働く能力を解決していなければ `None`。
    fn private_to(&self) -> Option<Seat> {
        self.0.as_deref()?.private_to
    }

    /// 積む経過を知るプレイヤー。
    fn known_to(&self) -> SeatSet {
        match self.private_to() {
            Some(seat) => SeatSet::of(seat),
            None => SeatSet::ALL,
        }
    }

    /// 手札で働く能力を解決している間の持ち主を設定し、前の値を返す。
    pub(crate) fn set_private_to(&mut self, owner: Option<Seat>) -> Option<Seat> {
        let Some(log) = &mut self.0 else {
            return None;
        };
        core::mem::replace(&mut log.private_to, owner)
    }

    pub(crate) fn push(&mut self, moment: Moment) {
        if let Some(log) = &mut self.0 {
            log.moments.push(moment);
        }
    }
}

impl Game {
    /// `step` と同じ。1手の経過を出来事の順に返す。呼んだ後の盤面に記録は残らない。
    pub fn step_recording(
        &mut self,
        db: &CardDb,
        action: Action,
    ) -> Result<Vec<Moment>, ActionError> {
        self.moments.start();
        let result = self.step(db, action);
        let moments = self.moments.finish();
        result.map(|()| moments)
    }

    /// 経過を記録しているか。記録していなければ `record` は何もしない。
    pub fn is_recording_moments(&self) -> bool {
        self.moments.is_recording()
    }

    /// 出来事と、その直後の盤面を1つ積む。
    ///
    /// 記録していなければ、出来事も作らずに何もしない。盤面を積む処理は別の関数に分ける。
    #[inline]
    pub(crate) fn record(&mut self, event: impl FnOnce() -> ViewEvent) {
        if self.moments.is_recording() {
            self.push_moment(event());
        }
    }

    #[cold]
    fn push_moment(&mut self, event: ViewEvent) {
        let known_to = match event {
            ViewEvent::FaithChanged { .. } => SeatSet::ALL,
            _ => self.moments.known_to(),
        };
        let game = self.snapshot();
        self.moments.push(Moment {
            event,
            known_to,
            game,
        });
    }

    /// 記録を持たない盤面の写し。`history` を外し、経過の記録も写さない。
    fn snapshot(&self) -> Self {
        let mut game = self.clone();
        game.history.unseal();
        game
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDef, CardId, CardKind};

    /// 1種類のフォロワーだけのデッキの対局。
    fn game() -> (CardDb, Game) {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(1),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let deck = alloc::vec![CardId::new(1); 40];
        let game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        (db, game)
    }

    /// 記録は既定で切ってあり、手を進めても入らない。
    #[test]
    fn moments_are_off_by_default() {
        let (db, mut game) = game();
        assert!(!game.is_recording_moments());
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("the mulligan is legal");
        assert!(!game.is_recording_moments());
    }

    /// 複製した盤面は記録を写さず、記録を持っていても等値比較とハッシュは変わらない。
    #[test]
    fn a_recording_game_equals_its_clone_and_hashes_the_same() {
        let (_, mut game) = game();
        game.moments.start();
        game.record(|| ViewEvent::TurnStarted { seat: Seat::First });
        let clone = game.clone();
        assert!(!clone.is_recording_moments(), "the clone has no record");
        assert_eq!(game, clone, "the record is not part of the state");
        assert_eq!(game.state_hash(), clone.state_hash());
    }

    /// 切っているときは、出来事を作るクロージャさえ呼ばない。
    #[test]
    fn when_off_record_builds_no_event() {
        let (_, mut game) = game();
        let mut built = false;
        game.record(|| {
            built = true;
            ViewEvent::TurnStarted { seat: Seat::First }
        });
        assert!(!built, "the event is not built while off");
        game.moments.start();
        game.record(|| {
            built = true;
            ViewEvent::TurnStarted { seat: Seat::First }
        });
        assert!(built, "the event is built while recording");
    }
}
