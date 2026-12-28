//! 出来事ごとの演出時間と、再生の方針に応じた時間の計算。演出時間の定数はここにまとめる。
//!
//! 時間は整数で、単位は「倍速を掛けた後の¼ナノ秒」。倍速は¼・1・2・4倍なので、割り切れない分が出ない。
//! 表の値は10ミリ秒の倍数なので、「控えめ」の0.6倍・0.8倍と、間の0.5倍・1.7倍も割り切れる。

use std::time::Duration;

/// 演出の量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    /// あり。
    Full,
    /// 控えめ。
    Low,
    /// なし。
    None,
}

/// 手と手の間。予告の長さもこれに従う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    None,
    Short,
    Normal,
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Quarter,
    One,
    Double,
    Quadruple,
}

impl Speed {
    /// ¼倍を1とした倍率。
    fn quarters(self) -> u64 {
        match self {
            Speed::Quarter => 1,
            Speed::One => 4,
            Speed::Double => 8,
            Speed::Quadruple => 16,
        }
    }
}

/// 再生の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub amount: Amount,
    pub gap: Gap,
    pub speed: Speed,
    /// ダブルクリックで演出を飛ばす。
    pub skip: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            amount: Amount::Full,
            gap: Gap::Normal,
            speed: Speed::One,
            skip: true,
        }
    }
}

/// 1ミリ秒あたりのティック数。
const TICKS_PER_MS: u64 = 4_000_000;

pub(crate) const fn ms(value: u64) -> u64 {
    value * TICKS_PER_MS
}

/// 経過時間に再生速度を掛け、ティック数に換算する。
pub(crate) fn ticks_of(elapsed: Duration, speed: Speed) -> u64 {
    u64::try_from(elapsed.as_nanos())
        .unwrap_or(u64::MAX)
        .saturating_mul(speed.quarters())
}

/// ティック数と再生速度から実時間を求める。1ナノ秒未満の端数は切り上げる。
pub(crate) fn real_time(ticks: u64, speed: Speed) -> Duration {
    Duration::from_nanos(ticks.div_ceil(speed.quarters()))
}

/// 出来事の見せ方の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tempo {
    TurnBanner,
    /// 行動で直接働いた能力。
    DirectAbility {
        targets: bool,
    },
    /// 場のカードの能力の光。
    AbilityGlow,
    /// 場に無いカードの能力の札。
    AbilityCard,
    /// 場に残らないカードのプレイ。`input` は人が今出した手。
    Cast {
        input: bool,
    },
    /// 手札から場へ出すプレイ。
    FieldPlay,
    Lunge,
    Damage,
    LifeSet,
    Destroy,
    Banish,
    ReturnToHand,
    ToCemetery,
    Enter,
    Transform,
    Evolve,
    Stats,
    Keywords,
    TextGranted,
    LastWordsLost,
    Countdown {
        crest: bool,
    },
    Sigils,
    CrestGain,
    CrestLose,
    Draw {
        hidden: bool,
    },
    Add,
    Burn,
    Discard,
    BanishHand,
    DeckOut,
    /// 動きを付けない。
    Instant,
}

/// 演出が「あり」のときの長さ（ティック数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Length {
    /// 動きが消えるまで。
    pub total: u64,
    /// 次の動きを始めてよくなるまで。
    pub next: u64,
    /// 盤面を替える時。
    pub commit: u64,
}

const fn length(total: u64, next: u64, commit: u64) -> Length {
    Length {
        total: ms(total),
        next: ms(next),
        commit: ms(commit),
    }
}

/// 出来事ごとの長さの表（ミリ秒）。
pub(crate) fn table(tempo: Tempo) -> Length {
    match tempo {
        Tempo::TurnBanner => length(1000, 880, 420),
        Tempo::DirectAbility { targets: false } => length(360, 260, 0),
        Tempo::DirectAbility { targets: true } => length(360, 400, 0),
        Tempo::AbilityGlow => length(360, 340, 0),
        Tempo::AbilityCard => length(450, 340, 0),
        Tempo::Cast { input: false } => length(800, 800, 0),
        Tempo::Cast { input: true } => length(700, 700, 0),
        Tempo::FieldPlay => length(380, 440, 0),
        Tempo::Lunge => length(430, 200, 0),
        Tempo::Damage => length(650, 420, 0),
        Tempo::LifeSet => length(340, 420, 0),
        Tempo::Destroy => length(340, 500, 340),
        Tempo::Banish => length(560, 720, 560),
        Tempo::ReturnToHand => length(420, 440, 0),
        Tempo::ToCemetery => length(340, 500, 340),
        Tempo::Enter => length(280, 320, 0),
        Tempo::Transform => length(560, 560, 260),
        Tempo::Evolve => length(560, 280, 280),
        Tempo::Stats | Tempo::Keywords | Tempo::LastWordsLost => length(650, 420, 0),
        Tempo::TextGranted => length(340, 260, 0),
        Tempo::Countdown { crest: false } | Tempo::Sigils => length(340, 160, 0),
        Tempo::Countdown { crest: true } => length(340, 260, 0),
        Tempo::CrestGain => length(460, 420, 0),
        Tempo::CrestLose => length(240, 400, 240),
        Tempo::Draw { hidden: false } => length(380, 140, 0),
        Tempo::Draw { hidden: true } => length(460, 140, 0),
        Tempo::Add => length(300, 140, 0),
        Tempo::Burn => length(800, 620, 0),
        Tempo::Discard => length(380, 540, 380),
        Tempo::BanishHand => length(560, 720, 560),
        Tempo::DeckOut => length(420, 420, 0),
        Tempo::Instant => length(0, 0, 0),
    }
}

/// 表に無い演出時間（ミリ秒からティック数に換算）。
pub(crate) const SHAKE: u64 = ms(220);
pub(crate) const BURST: u64 = ms(260);
pub(crate) const HEAL_GLOW: u64 = ms(340);
pub(crate) const SWEEP: u64 = ms(300);
/// 横の線が走り始めてから、盤面を替えるまで。
pub(crate) const SWEEP_LEAD: u64 = ms(90);
/// ぶつかってから、ダメージを重ねるまで。
pub(crate) const HIT: u64 = ms(200);
/// 続けて引いた後と、加わった後に足す時間。
pub(crate) const DRAW_TAIL: u64 = ms(260);
pub(crate) const ADD_TAIL: u64 = ms(180);
pub(crate) const SLIDE: u64 = ms(140);
/// 能力の対象の光。
pub(crate) const AIM: u64 = ms(360);
/// プレイしたカードの札を、最後の結果の後に残す時間。
pub(crate) const AFTER_RESULT: u64 = ms(170);

/// 数字と名前の札が残る長さ。連鎖では短くしない。
pub(crate) fn label(amount: Amount) -> u64 {
    amount.scale_label(ms(650))
}

/// 終局の帯の長さ。
pub(crate) fn game_over(amount: Amount) -> u64 {
    amount.scale_label(ms(1100))
}

impl Amount {
    /// 数字・名前の札・帯の長さ。「控えめ」は0.8倍。
    fn scale_label(self, ticks: u64) -> u64 {
        match self {
            Amount::Full => ticks,
            Amount::Low => ticks * 4 / 5,
            Amount::None => 0,
        }
    }

    /// それ以外の長さ。「控えめ」は0.6倍。
    fn scale(self, ticks: u64) -> u64 {
        match self {
            Amount::Full => ticks,
            Amount::Low => ticks * 3 / 5,
            Amount::None => 0,
        }
    }
}

/// 1手の中でn個目の能力が働くと、以降の演出時間を0.82の(n−1)乗倍にする。倍率の下限は0.6。
fn chained(ticks: u64, fired: u32) -> u64 {
    match fired {
        0 | 1 => ticks,
        2 => ticks * 41 / 50,
        3 => ticks * 1681 / 2500,
        _ => ticks * 3 / 5,
    }
}

/// 演出の量と能力の連鎖に応じて調整した長さ。
pub(crate) fn scaled(ticks: u64, amount: Amount, fired: u32) -> u64 {
    chained(amount.scale(ticks), fired)
}

fn times_gap(ticks: u64, gap: Gap) -> u64 {
    match gap {
        Gap::None => 0,
        Gap::Short => ticks / 2,
        Gap::Normal => ticks,
        Gap::Long => ticks * 17 / 10,
    }
}

/// 手と手の間。
pub(crate) fn gap(gap: Gap) -> u64 {
    times_gap(ms(420), gap)
}

/// 予告の長さ。先があるもの（攻撃、進化）は長い。「なし」では出さず、「控えめ」でも縮めない。
pub(crate) fn preview(has_destination: bool, policy: Policy) -> u64 {
    if policy.amount == Amount::None {
        return 0;
    }
    times_gap(ms(if has_destination { 820 } else { 450 }), policy.gap)
}
