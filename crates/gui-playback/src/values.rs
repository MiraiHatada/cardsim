//! 画面に返す値。画面の位置と色は持たず、対象は個体・リーダーの側・クレスト・デッキ・手札の位置で指す。

use std::time::Duration;

use cardsim_app::{
    BoardView, CardId, InstanceId, KeywordChange, LeaderMarkChange, Seat, StatsChange,
};

/// 動きや構えが指す場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// 場の個体。
    Unit(InstanceId),
    Leader(Seat),
    Crest(InstanceId),
    Deck(Seat),
    /// 手札の位置（画面の左から数える）。手札を見せていない席では仮の位置。
    Hand {
        seat: Seat,
        slot: usize,
    },
    /// 手札の列。
    HandRow(Seat),
    /// 場の列。
    Field(Seat),
    /// 進化の玉。
    Ep(Seat),
    /// 超進化の玉。
    Sep(Seat),
    /// 場に無いカードを置く、盤面の左の空き。
    Left,
    /// 盤面の中央（帯とスペルの札）。
    Screen,
}

/// 動きの見せ方。「控えめ」は動かさず、光と数字だけで見せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionStyle {
    Full,
    Low,
}

/// 動きの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionKind {
    /// 手番を示す帯。
    TurnBanner {
        seat: Seat,
    },
    /// 終局の帯。
    GameOver,
    /// プレイしたカードを中央で見せる。
    Cast {
        card: CardId,
    },
    /// 場に無いカードを左に置く。
    Source {
        card: CardId,
    },
    /// 手札から場へ出す。
    Summon {
        card: CardId,
    },
    Enter,
    Lunge,
    Burst,
    /// 場のフォロワー全体へのダメージを予告する横線。
    Sweep,
    Shake,
    /// ダメージは負、回復は正。
    Number {
        delta: i32,
    },
    /// 能力の発動や付与、リーダーの回復、デッキ切れなどを示す縁の光。
    Glow,
    /// 能力の対象の枠の光。
    Aim,
    /// 体力を直接変えたときの枠の光。
    LifeSet,
    Stats {
        change: StatsChange,
    },
    Keywords {
        change: KeywordChange,
    },
    Marks {
        change: LeaderMarkChange,
    },
    LastWordsLost,
    Countdown,
    Sigils,
    Destroy,
    Banish,
    ToCemetery,
    ReturnToHand,
    Transform,
    Evolve {
        super_evolve: bool,
    },
    CrestGain,
    CrestLose,
    Draw {
        card: Option<CardId>,
    },
    AddToHand {
        card: Option<CardId>,
    },
    Burn {
        card: Option<CardId>,
    },
    Discard {
        card: Option<CardId>,
    },
    BanishFromHand,
    /// 場か手札の残りの札が詰まる。
    Slide,
}

/// 表示中の動き。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub kind: MotionKind,
    pub target: Anchor,
    /// 動きの出どころ（手札から場、攻撃する側、変身の後の個体など）。
    pub source: Option<Anchor>,
    /// 0から1。
    pub progress: f32,
    /// 動きが始まるときの盤面の番号。
    pub from_board: usize,
    /// 動きの終わりの盤面の番号。
    pub to_board: usize,
    pub style: MotionStyle,
}

/// 予告と攻撃の構え。
#[derive(Clone, Debug, PartialEq)]
pub struct Stance {
    /// 持ち上げる札。
    pub lifted: Option<Anchor>,
    /// 弧の元と先。
    pub arc: Option<(Anchor, Anchor)>,
    /// 光らせる対象。
    pub glow: Vec<Anchor>,
    /// 構えが整うまでの進み具合（0から1）。
    pub progress: f32,
}

/// 1手の再生の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    /// 手の終わりの盤面に切り替わる前。
    Progress,
    /// 盤面は最新で、数字などが残っている。
    Afterglow,
    /// 動きが無い。
    Still,
}

/// 画面が次に起きる時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    EveryFrame,
    /// この時間の後。
    After(Duration),
    /// もう起こさなくてよい。
    Idle,
}

/// 今描くもの。
#[derive(Clone, Debug, PartialEq)]
pub struct Frame<'a> {
    pub board: &'a BoardView,
    /// 盤面が替わったかを見る印。同じなら描き直さなくてよい。
    pub board_key: (u64, usize),
    pub stance: Option<Stance>,
    pub motions: Vec<Motion>,
    pub state: PlayState,
    /// 手と手の間が残っているか。
    pub gap_left: bool,
}
