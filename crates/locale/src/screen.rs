//! 画面に出す文言。
//!
//! 文言は名前（メソッド）と、言語ごとの文と、文が受ける引数（数・文字列・語）だけを持つ。
//! 画面の型（`PhaseView` など）を読むのは app で、その値をこの crate の語に写してから文を引く。
//! 閉じた集合の語は語の enum にし、core・app の値を写す所は呼び手の網羅の `match` にする。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::{Locale, SeatName};

/// カードの裏に出す文字。
pub const CARD_BACK: &str = "SV:WB";

/// 名前が分からないカードの代わりに出す文字。
const UNKNOWN_NAME: &str = "?";

/// 印の呼び名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigilName {
    Earth,
    Clue,
}

/// カード情報に表示する数の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountName<'a> {
    Ougi,
    KaihouOugi,
    Rally,
    BattleEvolves,
    PlayedOriginalCosts,
    /// 能力を持つカードと同名で、場に出たカードの数。
    SameNameEntered,
    /// 場に出た別名のカードの数。引数は数えるカードの名前。
    NamedEntered(&'a str),
    ArtifactKinds,
    FusedKinds,
    Spellboost,
    SpellboostX,
    ThisCost,
    AllyFollowers,
    AllFollowers,
    Combo,
    ThisAtk,
    ThisLife,
    OtherAllyFollowers,
    AllyWardFollowers,
    HandAmulets,
    Sigils(SigilName),
    FollowerDifference,
    OriginalCostFollowers(u8),
    HandCards,
    MatchingHandCards,
    /// 中身はタイプの名前。
    TribeFollowers(&'a str),
    OtherAllyCards,
    Crests,
    EnemyMissingLife,
    Countdown,
}

/// クラスの呼び名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassName {
    Neutral,
    Forest,
    Sword,
    Rune,
    Dragon,
    Abyss,
    Haven,
    Portal,
}

/// カードの種類の呼び名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKindName {
    Follower,
    Spell,
    Amulet,
    Crest,
}

/// 【アクセラレート】と【結晶】の形の呼び名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltFormName {
    Accelerate,
    Crystallize,
}

/// 対戦の種類の呼び名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKindName {
    Ranked,
    Room,
    Tournament,
    Cpu,
    Unknown,
}

/// 見ている席を基準にした自分と相手の区別。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideName {
    /// 見る側。
    Own,
    Opponent,
}

/// キーワードの呼び名。
///
/// 画面に札を出さないキーワードもこの enum に置き、`Locale::keyword` が `None` を返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordName {
    Ward,
    Storm,
    Rush,
    Bane,
    Drain,
    Ambush,
    Intimidate,
    Aura,
    Barrier,
    DoubleAttack,
    CannotAttack,
    Indestructible,
    TripleAttack,
    IgnoreWard,
    BanishOnLeave,
    DamageCap3,
    ChoiceLock,
    CannotAttackWithoutOverflow,
}

/// 左の一覧に並ぶ画面。並びは一覧の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScreenName {
    Home,
    Play,
    Deck,
    Records,
    Stats,
    Import,
    Arena,
    Data,
    Download,
    Settings,
}

impl ScreenName {
    pub const ALL: [ScreenName; 10] = [
        ScreenName::Home,
        ScreenName::Play,
        ScreenName::Deck,
        ScreenName::Records,
        ScreenName::Stats,
        ScreenName::Import,
        ScreenName::Arena,
        ScreenName::Data,
        ScreenName::Download,
        ScreenName::Settings,
    ];
}

/// メニューバーの見出し。並びはバーの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuName {
    File,
    Edit,
    Screen,
    Game,
    Records,
    View,
    Help,
}

impl MenuName {
    pub const ALL: [MenuName; 7] = [
        MenuName::File,
        MenuName::Edit,
        MenuName::Screen,
        MenuName::Game,
        MenuName::Records,
        MenuName::View,
        MenuName::Help,
    ];
}

/// 盤面の右の丸に表示する操作や対局の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscName {
    EndTurn,
    /// CPUの番。
    Waiting,
    /// 過去の手。押すと最新の手へ戻る。
    Latest,
    /// 開いた記録。
    Record,
    Over,
    Mulligan,
}

/// 盤面に出す数の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatRow {
    Pp,
    Ep,
    Sep,
    Deck,
    Hand,
    Cemetery,
    Combo,
    ExtraPp,
    Life,
}

/// エクストラPPの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraPpName {
    None,
    Available,
    Armed,
}

impl Locale {
    // --- 語 ---

    /// 印の呼び名。
    pub fn sigil(self, sigil: SigilName) -> &'static str {
        match (self, sigil) {
            (Locale::Ja | Locale::En, SigilName::Earth) => "土の印",
            (Locale::Ja | Locale::En, SigilName::Clue) => "証拠",
        }
    }

    /// カードが読む数の名前。
    pub fn count_name(self, count: CountName<'_>) -> String {
        match self {
            Locale::Ja | Locale::En => match count {
                CountName::Ougi => "奥義".to_string(),
                CountName::KaihouOugi => "解放奥義".to_string(),
                CountName::Rally => "連携".to_string(),
                CountName::BattleEvolves => "進化した回数".to_string(),
                CountName::PlayedOriginalCosts => "プレイした元のコスト".to_string(),
                CountName::SameNameEntered => "場に出た同名カードの数".to_string(),
                CountName::NamedEntered(name) => format!("場に出た{name}の数"),
                CountName::ArtifactKinds => "アーティファクトの種類".to_string(),
                CountName::FusedKinds => "融合".to_string(),
                CountName::Spellboost => "スペルブースト".to_string(),
                CountName::SpellboostX => "スペルブーストで増える数".to_string(),
                CountName::ThisCost => "これのコスト".to_string(),
                CountName::AllyFollowers => "自分の場のフォロワーの数".to_string(),
                CountName::AllFollowers => "場のフォロワーの数".to_string(),
                CountName::Combo => "コンボ".to_string(),
                CountName::ThisAtk => "これの攻撃力".to_string(),
                CountName::ThisLife => "これの体力".to_string(),
                CountName::OtherAllyFollowers => "自分の場の他のフォロワーの数".to_string(),
                CountName::AllyWardFollowers => "自分の場の【守護】フォロワーの数".to_string(),
                CountName::HandAmulets => "手札のアミュレットの枚数".to_string(),
                CountName::Sigils(sigil) => format!("{}の数", self.sigil(sigil)),
                CountName::FollowerDifference => "場のフォロワーの数の差".to_string(),
                CountName::OriginalCostFollowers(cost) => {
                    format!("自分の場の元のコスト{cost}以上のフォロワーの数")
                }
                CountName::HandCards => "手札の枚数".to_string(),
                CountName::MatchingHandCards => "手札のうち条件に合うカードの枚数".to_string(),
                CountName::TribeFollowers(tribe) => format!("自分の場の{tribe}フォロワーの数"),
                CountName::OtherAllyCards => "自分の場の他のカードの数".to_string(),
                CountName::Crests => "クレストの数".to_string(),
                CountName::EnemyMissingLife => "相手のリーダーの減った体力".to_string(),
                CountName::Countdown => "これのカウント".to_string(),
            },
        }
    }

    /// 文面のXを、数の名前を添えて表示する。
    pub fn x_of(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("X（{name}）"),
        }
    }

    /// 今プレイしたときの値を示すXのラベル。
    pub fn x_if_played(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "X（今プレイすると）",
        }
    }

    /// 数の名前を添えないXのラベル。
    pub fn x(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "X",
        }
    }

    /// 回数。
    pub fn times(self, count: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{count}回"),
        }
    }

    /// クラスの呼び名。
    pub fn class_name(self, class: ClassName) -> &'static str {
        match (self, class) {
            (Locale::Ja | Locale::En, ClassName::Neutral) => "ニュートラル",
            (Locale::Ja | Locale::En, ClassName::Forest) => "エルフ",
            (Locale::Ja | Locale::En, ClassName::Sword) => "ロイヤル",
            (Locale::Ja | Locale::En, ClassName::Rune) => "ウィッチ",
            (Locale::Ja | Locale::En, ClassName::Dragon) => "ドラゴン",
            (Locale::Ja | Locale::En, ClassName::Abyss) => "ナイトメア",
            (Locale::Ja | Locale::En, ClassName::Haven) => "ビショップ",
            (Locale::Ja | Locale::En, ClassName::Portal) => "ネメシス",
        }
    }

    /// カードの種類の呼び名。
    pub fn card_kind(self, kind: CardKindName) -> &'static str {
        match (self, kind) {
            (Locale::Ja | Locale::En, CardKindName::Follower) => "フォロワー",
            (Locale::Ja | Locale::En, CardKindName::Spell) => "スペル",
            (Locale::Ja | Locale::En, CardKindName::Amulet) => "アミュレット",
            (Locale::Ja | Locale::En, CardKindName::Crest) => "クレスト",
        }
    }

    /// 画面に出すキーワードの札。出さないキーワードは `None`。
    pub fn keyword(self, keyword: KeywordName) -> Option<&'static str> {
        match (self, keyword) {
            (Locale::Ja | Locale::En, KeywordName::Ward) => Some("守護"),
            (Locale::Ja | Locale::En, KeywordName::Storm) => Some("疾走"),
            (Locale::Ja | Locale::En, KeywordName::Rush) => Some("突進"),
            (Locale::Ja | Locale::En, KeywordName::Bane) => Some("必殺"),
            (Locale::Ja | Locale::En, KeywordName::Drain) => Some("ドレイン"),
            (Locale::Ja | Locale::En, KeywordName::Ambush) => Some("潜伏"),
            (Locale::Ja | Locale::En, KeywordName::Intimidate) => Some("威圧"),
            (Locale::Ja | Locale::En, KeywordName::Aura) => Some("オーラ"),
            (Locale::Ja | Locale::En, KeywordName::Barrier) => Some("バリア"),
            (Locale::Ja | Locale::En, KeywordName::DoubleAttack) => Some("2回攻撃"),
            (Locale::Ja | Locale::En, KeywordName::CannotAttack) => Some("攻撃不可"),
            (Locale::Ja | Locale::En, KeywordName::Indestructible) => Some("破壊不可"),
            (Locale::Ja | Locale::En, KeywordName::TripleAttack) => Some("3回攻撃"),
            (Locale::Ja | Locale::En, KeywordName::IgnoreWard) => Some("守護無視"),
            (Locale::Ja | Locale::En, KeywordName::CannotAttackWithoutOverflow) => {
                Some("覚醒でなければ攻撃不可")
            }
            (
                Locale::Ja | Locale::En,
                KeywordName::BanishOnLeave | KeywordName::DamageCap3 | KeywordName::ChoiceLock,
            ) => None,
        }
    }

    /// 盤面に出す数の名前。
    pub fn stat(self, row: StatRow) -> &'static str {
        match (self, row) {
            (Locale::Ja | Locale::En, StatRow::Pp) => "PP",
            (Locale::Ja | Locale::En, StatRow::Ep) => "EP",
            (Locale::Ja | Locale::En, StatRow::Sep) => "SEP",
            (Locale::Ja | Locale::En, StatRow::Deck) => "デッキ",
            (Locale::Ja | Locale::En, StatRow::Hand) => self.hand_word(),
            (Locale::Ja | Locale::En, StatRow::Cemetery) => "墓場",
            (Locale::Ja | Locale::En, StatRow::Combo) => "コンボ",
            (Locale::Ja | Locale::En, StatRow::ExtraPp) => "エクストラPP",
            (Locale::Ja | Locale::En, StatRow::Life) => "体力",
        }
    }

    /// エクストラPPの状態。
    pub fn extra_pp(self, state: ExtraPpName) -> &'static str {
        match (self, state) {
            (Locale::Ja | Locale::En, ExtraPpName::None) => self.none(),
            (Locale::Ja | Locale::En, ExtraPpName::Available) => "権利あり",
            (Locale::Ja | Locale::En, ExtraPpName::Armed) => "有効化中",
        }
    }

    /// カウントダウンの呼び名。
    pub fn countdown(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "カウントダウン",
        }
    }

    /// 「進化後」。
    pub fn evolved_text(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "進化後",
        }
    }

    /// エクストラPPの有効化の解除（行動ではない）。
    pub fn disarm(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "エクストラPPの有効化を解除",
        }
    }

    /// 対局の開始の手。
    pub fn battle_start(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦開始",
        }
    }

    fn none(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "なし",
        }
    }

    fn hand_word(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "手札",
        }
    }

    fn own(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分",
        }
    }

    fn other(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手",
        }
    }

    fn game_over(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦終了",
        }
    }

    fn attack_word(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "攻撃力",
        }
    }

    fn faith_value(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "信仰値",
        }
    }

    fn thought_heading_word(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "思考の候補",
        }
    }

    fn damage(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{amount}ダメージ"),
        }
    }

    fn healing(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{amount}回復"),
        }
    }

    // --- 手番とログ ---

    /// マリガンの行。
    pub fn mulligan_phase(self, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("マリガン（{}）", self.seat(seat)),
        }
    }

    /// 手番の行。`turn` は手番の席のターン数。
    pub fn turn_phase(self, turn: u32, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("ターン {turn}（{}）", self.seat(seat)),
        }
    }

    /// 選択中の行。
    pub fn choosing_phase(self, turn: u32, seat: SeatName, card_name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}：{card_name} の選択中", self.turn_phase(turn, seat))
            }
        }
    }

    /// 勝ちの行。
    pub fn win(self, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("【{}】{}の勝利", self.game_over(), self.seat(seat)),
        }
    }

    /// 引き分けの行。
    pub fn draw(self) -> String {
        match self {
            Locale::Ja | Locale::En => format!("【{}】引き分け", self.game_over()),
        }
    }

    /// マリガンの見出し。
    pub fn mulligan_log(self) -> String {
        match self {
            Locale::Ja | Locale::En => "── マリガン ──".to_string(),
        }
    }

    /// ターンの見出し。
    pub fn turn_log(self, turn: u32, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("── {} ──", self.turn_phase(turn, seat)),
        }
    }

    /// 行動の行。
    pub fn step_row(self, index: usize, description: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{index}: {description}"),
        }
    }

    /// 経過の行。
    pub fn moment_row(self, description: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("  {description}"),
        }
    }

    // --- リーダー ---

    /// リーダーの見出し。`active` は手番か。
    pub fn leader_heading(self, seat: SeatName, player: &str, active: bool) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "【{}】{player}{}",
                self.seat(seat),
                if active { "　手番" } else { "" }
            ),
        }
    }

    /// 体力の行。
    pub fn life_line(self, life: i32, max_life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{} {life}/{max_life}", self.stat(StatRow::Life))
            }
        }
    }

    /// PPの行。
    pub fn pp_line(self, pp: u8, max_pp: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{} {pp}/{max_pp}", self.stat(StatRow::Pp)),
        }
    }

    /// EP・SEP・エクストラPPの行。
    pub fn resource_line(self, ep: u8, sep: u8, extra_pp: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{} {ep}　{} {sep}　{} {extra_pp}",
                self.stat(StatRow::Ep),
                self.stat(StatRow::Sep),
                self.stat(StatRow::ExtraPp)
            ),
        }
    }

    /// デッキ・墓場・手札・コンボの行。
    pub fn cards_line(self, deck: usize, cemetery: u32, hand: usize, combo: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{} {deck}　{} {cemetery}　{} {hand}　{} {combo}",
                self.stat(StatRow::Deck),
                self.stat(StatRow::Cemetery),
                self.stat(StatRow::Hand),
                self.stat(StatRow::Combo)
            ),
        }
    }

    /// カウントダウンつきのクレスト。
    pub fn crest_with_countdown(self, name: &str, count: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}({count})"),
        }
    }

    /// クレストの行。
    pub fn crest_line(self, crests: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    "{} {}",
                    self.card_kind(CardKindName::Crest),
                    self.joined_list(crests)
                )
            }
        }
    }

    /// 能力の数つきの信仰。
    pub fn faith_with_grant(self, name: &str, value: u32, granted: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{name} {} {value}（能力 {granted}）", self.faith_value())
            }
        }
    }

    /// 能力の数を添えない信仰。
    pub fn faith(self, name: &str, value: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name} {} {value}", self.faith_value()),
        }
    }

    /// 信仰の行。
    pub fn faiths_line(self, faiths: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => format!("信仰 {}", self.joined_list(faiths)),
        }
    }

    // --- 場と手札 ---

    /// 攻撃力と体力。
    pub fn stats(self, atk: i32, life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{atk}/{life}"),
        }
    }

    /// カウントダウンの数。
    pub fn countdown_value(self, count: u8) -> String {
        self.numbered(self.countdown(), count)
    }

    /// 印の数。
    pub fn sigils(self, sigil: SigilName, count: u8) -> String {
        self.numbered(self.sigil(sigil), count)
    }

    /// 語と数を並べる。
    fn numbered(self, word: &str, count: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{word} {count}"),
        }
    }

    /// コストの行。
    pub fn cost_line(self, cost: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("コスト {cost}"),
        }
    }

    // --- ボタン ---

    /// 【モード】の選択肢のボタン。`text` は選択肢の文面。
    pub fn mode_button(self, index: usize, text: Option<&str>) -> String {
        match (self, text) {
            (Locale::Ja | Locale::En, Some(text)) => format!("（{}）{text}", index + 1),
            (Locale::Ja | Locale::En, None) => format!("（{}）", index + 1),
        }
    }

    /// 【融合】の素材を決めるボタン。
    pub fn fuse_done(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "【融合】の素材を決める",
        }
    }

    /// マリガンを決定するボタン。
    pub fn mulligan_button(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "マリガンを決定",
        }
    }

    // --- マリガンの場面 ---

    /// 枠に表示する席の名前。人が1人なら「自分」「相手」と呼ぶ。
    pub fn mulligan_own(self, own: bool) -> &'static str {
        match (self, own) {
            (Locale::Ja | Locale::En, true) => "自分",
            (Locale::Ja | Locale::En, false) => "相手",
        }
    }

    /// 枠のクラスと手番。`seat` が `None` ならクラスだけ。
    pub fn mulligan_class_line(self, class: ClassName, seat: Option<SeatName>) -> String {
        match (self, seat) {
            (Locale::Ja | Locale::En, Some(seat)) => {
                format!("{}・{}", self.class_name(class), self.seat(seat))
            }
            (Locale::Ja | Locale::En, None) => self.class_name(class).to_string(),
        }
    }

    pub fn mulligan_decided(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "決定済み",
        }
    }

    pub fn mulligan_please_choose(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選んでください",
        }
    }

    pub fn mulligan_choosing(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選んでいます",
        }
    }

    pub fn mulligan_next(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "次に選びます",
        }
    }

    /// 上の段の名前。
    pub fn mulligan_return_lane(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "戻す",
        }
    }

    /// 下の段の名前。決めた後は手札。
    pub fn mulligan_keep_lane(self, decided: bool) -> &'static str {
        match (self, decided) {
            (Locale::Ja | Locale::En, false) => "残す",
            (Locale::Ja | Locale::En, true) => "手札",
        }
    }

    pub fn mulligan_hint(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "戻すカードを、ここへ上げてください",
        }
    }

    /// 決めた席が戻した枚数。
    pub fn mulligan_returned(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En if count == 0 => "何も戻しませんでした".to_string(),
            Locale::Ja | Locale::En => format!("{count}枚を戻しました"),
        }
    }

    /// 決めるボタン。
    pub fn mulligan_decide(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En if count == 0 => "何も戻さない".to_string(),
            Locale::Ja | Locale::En => format!("{count}枚を戻す"),
        }
    }

    /// ステータスバーの状態。
    pub fn mulligan_status(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "戻すカードを選んでいます",
        }
    }

    /// デッキの一覧の見出し。
    pub fn mulligan_deck(self, title: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{title}の{}", self.stat(StatRow::Deck)),
        }
    }

    /// デッキに残る枚数の合計。
    pub fn mulligan_deck_count(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{count}枚"),
        }
    }

    // --- 対局の開始 ---

    /// 対局の見出しのプレイヤー。`name` は誰が指すかの呼び名（[`Self::agent_name`]）で、デッキの名前をスラッシュでつなぐ。
    pub fn player(self, name: &str, deck: Option<&str>) -> String {
        match (self, deck) {
            (Locale::Ja | Locale::En, Some(deck)) => {
                // 全角の閉じ括弧は字の右半分が空白なので、空白を足すとスラッシュの左だけが広く空く。
                let gap = if name.ends_with('）') { "" } else { " " };
                format!("{name}{gap}/ {deck}")
            }
            (Locale::Ja | Locale::En, None) => name.to_string(),
        }
    }

    /// 開始画面の「対局を始める」。
    pub fn start_game(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対局を始める",
        }
    }

    /// 始める前の画面の席の呼び名（CPUと対戦するとき）。
    pub fn side_name(self, own: bool) -> &'static str {
        if own { self.own() } else { self.other() }
    }

    /// 各席の操作方法を示す欄の見出し。
    pub fn driver_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "操作",
        }
    }

    /// 人間が操作する席。
    pub fn driver_manual(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "手動",
        }
    }

    /// CPUが操作する席。
    pub fn driver_cpu(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("CPU：{name}"),
        }
    }

    /// CPUの種類を1文で説明する。`agent` は記録に書く名前。未知の名前には空文字列を返す。
    pub fn agent_kind_note(self, agent: &str) -> &'static str {
        match (self, agent) {
            (Locale::Ja | Locale::En, "greedy") => {
                "1手ごとに、指した直後の盤面がいちばん良い手を選ぶ"
            }
            (Locale::Ja | Locale::En, "random") => "指せる手から、でたらめに選ぶ",
            _ => "",
        }
    }

    /// デッキの判定：対局に使える。
    pub fn deck_usable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "使用可能",
        }
    }

    /// デッキの判定：枚数が足りない。
    pub fn deck_short(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "枚数不足",
        }
    }

    /// デッキの判定：使えない。
    pub fn deck_unusable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "使用不可",
        }
    }

    /// デッキの枚数。
    pub fn deck_card_count(self, cards: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{cards}／40枚"),
        }
    }

    /// 選んだ形式で使えないカードがあるときの帯。`copies` はその枚数。
    pub fn deck_has_unusable_cards(self, format_name: &str, copies: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{format_name}で使用できないカードが{copies}枚あります")
            }
        }
    }

    /// デッキの枚数不足を知らせる帯。枚数は判定の横に表示するので、ここでは繰り返さない。
    pub fn deck_lacks_cards(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "枚数が足りません",
        }
    }

    /// 始める前の画面の「対戦の形」。
    pub fn game_form_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦の形",
        }
    }

    /// 対戦の形：人間とCPU。
    pub fn form_against_agent(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "CPUと対戦",
        }
    }

    /// 対戦の形：両方の席を人間が操作する。
    pub fn form_manual(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "全て手動",
        }
    }

    /// 対戦の形：両方の席をCPUが操作する。
    pub fn form_agents(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "CPU同士",
        }
    }

    /// 始める前の画面の「自分の手番」。
    pub fn own_turn_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分の手番",
        }
    }

    /// 手番を乱数で決める。
    pub fn turn_random(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ランダム",
        }
    }

    /// 対局を始める前にシードを指定する欄。
    pub fn setup_seed_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "シード",
        }
    }

    /// シードを振り直すボタン。
    pub fn reroll_seed(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "再生成",
        }
    }

    /// 始める前の画面の「形式」。
    pub fn format_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "形式",
        }
    }

    /// ローテーション。
    pub fn format_rotation(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ローテーション",
        }
    }

    /// アンリミテッド。
    pub fn format_unlimited(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "アンリミテッド",
        }
    }

    /// インフィニティ。
    pub fn format_infinity(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "インフィニティ",
        }
    }

    /// 始める前の画面の「環境」。
    pub fn environment_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "環境",
        }
    }

    /// 一番新しい環境の呼び名。
    pub fn latest_environment(self, environment: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("最新（{environment}）"),
        }
    }

    /// デッキが原因で始められないときの案内。`sides` はデッキを直す必要がある席の呼び名。
    /// `change_environment` が真なら環境の変更も案内する。
    pub fn fix_decks_to_start(self, sides: &[&str], change_environment: bool) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let sides = sides.join("と");
                let other = if change_environment {
                    "か、環境を変える"
                } else {
                    ""
                };
                format!("{sides}のデッキを直す{other}と始められます")
            }
        }
    }

    /// シードの欄が空か、数字以外を含むときの案内。
    pub fn seed_needs_digits(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "シードに数字を入れると始められます",
        }
    }

    /// シードが大きすぎるときの案内。
    pub fn seed_too_large(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "シードの数が大きすぎます",
        }
    }

    /// デッキが1つも無いときの見出し。
    pub fn no_deck_yet(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "デッキがまだありません",
        }
    }

    /// デッキが1つも無いときの説明。
    pub fn no_deck_yet_note(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => {
                "対局を始めるにはデッキが要ります。1つあれば、自分と相手の両方に使えます。"
            }
        }
    }

    /// デッキのファイルを読み込むボタン。
    pub fn import_damo(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => ".damo を読み込む…",
        }
    }

    /// デッキの読み込みに失敗したときの通知。`detail` は下位層が返した英語のエラーメッセージ。
    pub fn deck_import_failed(self, file_name: &str, detail: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{file_name} を読み込めませんでした（{detail}）"),
        }
    }

    /// デッキ一覧の検索欄に出す案内。
    pub fn deck_search_placeholder(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "名前・クラス・タグで探す",
        }
    }

    /// 使えないデッキを畳んだ行。
    pub fn unusable_decks(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("使用不可のデッキ {count}件"),
        }
    }

    /// 今日の時刻。
    pub fn today_at(self, hour: u32, minute: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("今日 {hour:02}:{minute:02}"),
        }
    }

    /// 昨日の時刻。
    pub fn yesterday_at(self, hour: u32, minute: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("昨日 {hour:02}:{minute:02}"),
        }
    }

    /// 昨日より前の日付。`year` は今年でないときだけ指定する。
    pub fn earlier_date(self, year: Option<i32>, month: u32, day: u32) -> String {
        match (self, year) {
            (Locale::Ja | Locale::En, Some(year)) => format!("{year:04}/{month:02}/{day:02}"),
            (Locale::Ja | Locale::En, None) => format!("{month:02}/{day:02}"),
        }
    }

    /// 対戦の終了・思考中・操作可能かどうかに応じた状態の文言。
    pub fn status(
        self,
        thinking: bool,
        over: bool,
        operable: bool,
        read_only: bool,
    ) -> &'static str {
        match self {
            Locale::Ja | Locale::En => {
                if over {
                    self.game_over()
                } else if read_only {
                    "記録の再生"
                } else if thinking {
                    "相手が考えています…"
                } else if operable {
                    "あなたの番です"
                } else {
                    "待機中"
                }
            }
        }
    }

    // --- ツールチップと思考 ---

    /// ツールチップに表示するカードの基本情報。
    pub fn card_tooltip(
        self,
        name: &str,
        cost: u8,
        stats: Option<(i32, i32)>,
        tribes: Option<&str>,
        text: Option<&str>,
        evo_text: Option<&str>,
    ) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let mut line = format!("{name}（コスト{cost}）");
                if let Some((atk, life)) = stats {
                    line.push_str(&format!(" {}", self.stats(atk, life)));
                }
                if let Some(tribes) = tribes {
                    line.push_str(&format!("\n{tribes}"));
                }
                if let Some(text) = text {
                    line.push_str(&format!("\n{text}"));
                }
                if let Some(evo) = evo_text {
                    line.push_str(&format!("\n{}：{evo}", self.evolved_text()));
                }
                line
            }
        }
    }

    /// タイプの並び。
    pub fn joined_tribes(self, tribes: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => tribes.join("・"),
        }
    }

    /// 思考の見出し。`agent` はCPUの種類だけの呼び名（[`Self::agent_kind_name`]）。
    pub fn thought_heading(self, agent: Option<&str>, summary: Option<&str>) -> String {
        match (self, agent, summary) {
            (Locale::Ja | Locale::En, Some(agent), Some(summary)) => {
                format!("{}（{agent}）{summary}", self.thought_heading_word())
            }
            (Locale::Ja | Locale::En, Some(agent), None) => {
                format!("{}（{agent}）", self.thought_heading_word())
            }
            (Locale::Ja | Locale::En, None, _) => self.thought_heading_word().to_string(),
        }
    }

    /// 探索の訪問回数。
    pub fn visits(self, visits: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("訪問 {visits}"),
        }
    }

    /// 探索の評価値。
    pub fn value(self, value: f32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("値 {value:.3}"),
        }
    }

    /// 探索の候補の1行。
    pub fn candidate(self, description: &str, chosen: bool, numbers: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let mark = if chosen { "▶ " } else { "" };
                if numbers.is_empty() {
                    format!("{mark}{description}")
                } else {
                    format!("{mark}{description}　{}", self.joined_wide(numbers))
                }
            }
        }
    }

    /// 呼び出し側が渡した順に思考の候補の数値をつなぐ。
    pub fn candidate_numbers(self, numbers: &[String]) -> String {
        self.joined_wide(numbers)
    }

    // --- 通知 ---

    /// 記録を保存した通知。
    pub fn record_saved(self, id: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("記録を保存した（ID {id}）"),
        }
    }

    /// 記録を保存できなかった通知。
    pub fn record_save_failed(self, error: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("記録を保存できない：{error}"),
        }
    }

    /// デッキが足りない通知。
    pub fn no_decks(self) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}を2つ選ぶ", self.stat(StatRow::Deck))
            }
        }
    }

    /// 設定を保存できなかった通知。
    pub fn settings_save_failed(self, error: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("設定を保存できない：{error}"),
        }
    }

    /// 記録を開いた・再開した通知に、注釈の食い違いの数と読んだ所を添える。
    pub fn record_notice(self, head: &str, differs: Option<&str>, source: &str) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{head}{}（{source}）", differs.unwrap_or_default())
            }
        }
    }

    /// 記録を開いた通知。
    pub fn record_opened(self) -> String {
        match self {
            Locale::Ja | Locale::En => "記録を開いた".to_string(),
        }
    }

    /// 記録を再開した通知。
    pub fn record_resumed(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("記録の{step}手目から再開"),
        }
    }

    /// 新しい乱数で続けた通知。
    pub fn reseeded(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{step}手目の盤面から新しい乱数で続けた"),
        }
    }

    /// 注釈の食い違いの数。
    pub fn annotations_differ(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("（注釈が目録と違う所が{count}か所）"),
        }
    }

    /// 対局を始められない通知。
    pub fn setup_failed(self, reason: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("対局を始められない：{reason}"),
        }
    }

    /// 却下の理由にデッキの名前を添える。
    pub fn deck_rejection(self, deck: &str, problem: &str) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}「{deck}」の{problem}", self.stat(StatRow::Deck))
            }
        }
    }

    /// デッキの却下の通知。理由をつなぎ、対局を始められない文にする。
    pub fn deck_rejected(self, reasons: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => self.setup_failed(&self.joined_sentences(reasons)),
        }
    }

    /// 文をつなぐ（日本語は句点で区切る）。
    fn joined_sentences(self, sentences: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => sentences.join("。"),
        }
    }

    // --- デッキの理由 ---

    /// 40枚に足りないデッキの理由 [rule:deck.size]。途中のデッキとして扱う。
    pub fn deck_incomplete(self, cards: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("枚数不足（枚数が{cards}枚、40枚に足りない）")
            }
        }
    }

    /// 40枚を超えるデッキの理由 [rule:deck.size]。
    pub fn deck_size(self, cards: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("枚数が{cards}枚（40枚）"),
        }
    }

    /// 同名の枚数の理由 [rule:deck.size] [rule:deck.unlimited]。
    pub fn card_copies(self, name: Option<&str>, count: usize, limit: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    // 二重かぎ括弧はカード名にだけ使い、書き出しが残りを数えるので、エスケープで書く。
                    "\u{300E}{}\u{300F}が{count}枚（{limit}枚まで）",
                    name.unwrap_or(UNKNOWN_NAME)
                )
            }
        }
    }

    /// 禁止されたカードの理由 [rule:deck.unlimited]。
    pub fn card_banned(self, name: Option<&str>, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    "\u{300E}{}\u{300F}は禁止されている（{count}枚）",
                    name.unwrap_or(UNKNOWN_NAME)
                )
            }
        }
    }

    /// クラスの理由 [rule:deck.size]。
    pub fn wrong_class(self, class: &str, ids: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{}のクラス（{class}）でないカードがある（{}）",
                self.stat(StatRow::Deck),
                self.joined_cards(ids)
            ),
        }
    }

    /// この形式で使えないカードの理由 [rule:deck.rotation] [rule:deck.unlimited]。
    pub fn unavailable_cards(self, ids: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    "この形式で使用できないカードがある（{}）",
                    self.joined_cards(ids)
                )
            }
        }
    }

    /// 禁止・制限の一覧の連番が新しい理由 [rule:deck.unlimited]。
    pub fn unknown_limits(self, serial: u8, newest: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "禁止・制限の一覧の連番{serial}がこのビルドの一覧より新しい（最新は{newest}）"
            ),
        }
    }

    // --- 記録の再生 ---

    /// 記録の開始時の盤面が違う。
    pub fn record_start_differs(self) -> String {
        match self {
            Locale::Ja | Locale::En => {
                "記録の開始時の盤面がこのビルドと違う（カードデータかコードの版が違う）".to_string()
            }
        }
    }

    /// 値の行が合わない。
    pub fn record_value_differs(self, step: usize, steps: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{step}手目の値の行がここでは合わないため、そこで再生を止めた（記録は{steps}手）"
            ),
        }
    }

    /// 行動が合法でない。
    pub fn record_illegal(self, step: usize, steps: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{step}手目の行動がここでは合法でないため、そこで再生を止めた（記録は{steps}手）"
            ),
        }
    }

    /// カードが違う。
    pub fn record_card_differs(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{step}手目のカードが記録と違う（記録のカードIDが違う）")
            }
        }
    }

    /// 盤面のハッシュが違う。
    pub fn record_hash_differs(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{step}手目の盤面のハッシュが記録と違う（カードデータやシムの版の違い、記録の手直しなどで起きる。記録を今のシムで流し直せるなら --rehash-record で書き直せる）"
            ),
        }
    }

    /// 席の印が違う。
    pub fn record_mark_differs(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{step}手目の席の印が記録と違う（印の席がその手を判断していない）")
            }
        }
    }

    /// 再生した結果が違う。
    pub fn record_result_differs(self) -> String {
        match self {
            Locale::Ja | Locale::En => "再生した結果が記録の見出しと違う".to_string(),
        }
    }

    // --- メニュー・題・対戦画面 ---

    /// 開始画面の seed の欄。
    pub fn seed(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "seed",
        }
    }

    /// ステータスバーの seed。
    pub fn seed_value(self, seed: u64) -> String {
        match self {
            Locale::Ja | Locale::En => format!("seed {seed}"),
        }
    }

    /// 履歴の一覧のターンの印。
    pub fn turn_tag(self, turn: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("T{turn}"),
        }
    }

    /// メニューの見出しとアクセスキー。
    pub fn menu_title(self, name: &str, key: char) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}({key})"),
        }
    }

    /// メニューバーの見出しとAltキーで使うアクセスキー。
    pub fn menu(self, menu: MenuName) -> (&'static str, char) {
        match (self, menu) {
            (Locale::Ja | Locale::En, MenuName::File) => ("ファイル", 'F'),
            (Locale::Ja | Locale::En, MenuName::Edit) => ("編集", 'E'),
            (Locale::Ja | Locale::En, MenuName::Screen) => ("画面", 'W'),
            (Locale::Ja | Locale::En, MenuName::Game) => ("対局", 'G'),
            (Locale::Ja | Locale::En, MenuName::Records) => ("記録", 'R'),
            (Locale::Ja | Locale::En, MenuName::View) => ("表示", 'V'),
            (Locale::Ja | Locale::En, MenuName::Help) => ("ヘルプ", 'H'),
        }
    }

    /// 画面の名前。
    pub fn screen_name(self, screen: ScreenName) -> &'static str {
        match (self, screen) {
            (Locale::Ja | Locale::En, ScreenName::Home) => "ホーム",
            (Locale::Ja | Locale::En, ScreenName::Play) => "対局検証",
            (Locale::Ja | Locale::En, ScreenName::Deck) => "デッキ編集",
            (Locale::Ja | Locale::En, ScreenName::Records) => "記録",
            (Locale::Ja | Locale::En, ScreenName::Stats) => "戦績",
            (Locale::Ja | Locale::En, ScreenName::Import) => "取り込み",
            (Locale::Ja | Locale::En, ScreenName::Arena) => "自動対戦",
            (Locale::Ja | Locale::En, ScreenName::Data) => "データ管理",
            (Locale::Ja | Locale::En, ScreenName::Download) => "ダウンロード",
            (Locale::Ja | Locale::En, ScreenName::Settings) => "設定",
        }
    }

    /// まだ作っていない画面の中身の代わりに出す文。
    pub fn screen_unavailable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "この画面はまだ使えません",
        }
    }

    /// ウィンドウの題名。`detail` は画面が足す語（開いている記録の名前など）。
    pub fn window_title(self, screen: ScreenName, detail: Option<&str>) -> String {
        let screen = self.screen_name(screen);
        match (self, detail) {
            (Locale::Ja | Locale::En, None) => format!("cardsim {screen}"),
            (Locale::Ja | Locale::En, Some(detail)) => format!("cardsim {screen} — {detail}"),
        }
    }

    /// 弾と、弾の中の調整のリビジョン。
    pub fn environment(self, card_set: u8, revision: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("第{card_set}弾 Rev{revision}"),
        }
    }

    /// 左のタブの見出し。欄が狭いので2行。
    pub fn tabs(self) -> [&'static str; 4] {
        match self {
            Locale::Ja | Locale::En => [
                "自分の\nプレイ",
                "自分の\n墓場",
                "相手の\nプレイ",
                "相手の\n墓場",
            ],
        }
    }

    /// メニューの「終了」。
    pub fn menu_quit(self) -> String {
        match self {
            Locale::Ja | Locale::En => "終了".to_string(),
        }
    }

    /// タブの閉じるボタンのラベル。
    pub fn tab_close(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "タブを閉じる",
        }
    }

    /// メニューの「選択を解除」。
    pub fn menu_cancel_selection(self) -> String {
        match self {
            Locale::Ja | Locale::En => "選択を解除".to_string(),
        }
    }

    /// メニューの「この盤面から続ける」。
    pub fn menu_resume_from_here(self) -> String {
        match self {
            Locale::Ja | Locale::En => "この盤面から続ける".to_string(),
        }
    }

    /// メニューの「名前を変更」。キーの印は画面が描く。
    pub fn menu_rename(self) -> String {
        match self {
            Locale::Ja | Locale::En => "名前を変更".to_string(),
        }
    }

    /// メニューの「バージョン情報」。
    pub fn menu_about(self) -> String {
        match self {
            Locale::Ja | Locale::En => "バージョン情報".to_string(),
        }
    }

    /// 最小化ボタンの読み上げ名。
    pub fn window_minimize(self) -> &'static str {
        match self {
            Locale::Ja => "最小化",
            Locale::En => "Minimize",
        }
    }

    /// 最大化ボタンの読み上げ名。
    pub fn window_maximize(self) -> &'static str {
        match self {
            Locale::Ja => "最大化",
            Locale::En => "Maximize",
        }
    }

    /// 最大化したウィンドウを元の大きさに戻すボタンの読み上げ名。
    pub fn window_restore(self) -> &'static str {
        match self {
            Locale::Ja => "元に戻す",
            Locale::En => "Restore",
        }
    }

    /// ウィンドウを閉じるボタンの読み上げ名。
    pub fn window_close(self) -> &'static str {
        match self {
            Locale::Ja => "閉じる",
            Locale::En => "Close",
        }
    }

    /// バージョン情報の通知。
    pub fn about(self, version: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("cardsim {version}"),
        }
    }

    /// ツールバーの「新しい対局」。
    pub fn new_game(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "新しい対局",
        }
    }

    /// 新しい対局のタブの名前。`number` はタブに付けた番号。
    pub fn new_game_tab_name(self, number: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{} ({number})", self.new_game()),
        }
    }

    /// 名前の無い記録の呼び名。
    pub fn untitled(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "無題",
        }
    }

    /// デッキの組み合わせ。先攻と後攻のデッキ名を並べる。
    pub fn deck_versus(self, first: &str, second: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{first} 対 {second}"),
        }
    }

    /// タブを閉じる前の問い。`name` はタブの名前。
    pub fn prompt_close_tab(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("「{name}」を保存しますか？"),
        }
    }

    /// タブを閉じる前の問いの補足。
    pub fn prompt_close_tab_unsaved(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "保存せずに閉じると、この対局は失われます。",
        }
    }

    /// タブを閉じる前の確認の、保存して閉じるボタン。
    pub fn prompt_save_and_close(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "保存して閉じる",
        }
    }

    /// タブを閉じる前の確認の、保存せずに閉じるボタン。
    pub fn prompt_close_without_saving(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "保存せずに閉じる",
        }
    }

    /// 確認のダイアログの、取り消すボタン。
    pub fn prompt_cancel(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "キャンセル",
        }
    }

    /// ウィンドウを閉じる前の問い。
    pub fn prompt_quit(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "保存せずに終了しますか？",
        }
    }

    /// ウィンドウを閉じる前の問いの補足。`count` は保存していない対局の数。
    pub fn prompt_quit_unsaved(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En if count <= 1 => {
                "保存していない対局があります。終了すると失われます。".to_string()
            }
            Locale::Ja | Locale::En => {
                format!("保存していない対局が{count}件あります。終了すると失われます。")
            }
        }
    }

    /// ウィンドウを閉じる前の確認の、保存せずに終了するボタン。
    pub fn prompt_quit_without_saving(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "保存せずに終了する",
        }
    }

    /// ツールバーの「記録を保存」。
    pub fn save_record(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "記録を保存",
        }
    }

    /// 「非公開情報を表示」。
    pub fn show_hidden(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "非公開情報を表示",
        }
    }

    /// 「非公開情報を隠す」。
    pub fn hide_hidden(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "非公開情報を隠す",
        }
    }

    /// ステータスバーの、記録の両方のプレイヤー。`players` は先攻、後攻の順。
    pub fn record_players(self, players: &[String; 2]) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{}：{}　{}：{}",
                self.seat(SeatName::First),
                players[0],
                self.seat(SeatName::Second),
                players[1]
            ),
        }
    }

    /// ステータスバーの相手のCPU。`name` は [`Self::agent_name`] の呼び名。
    pub fn opponent_agent(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("相手：{name}"),
        }
    }

    /// ステータスバーの手数。
    pub fn step_number(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("手 {step}"),
        }
    }

    /// 非公開情報を表示している間、ステータスバーに出す文。
    pub fn hidden_shown(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "非公開情報を表示中",
        }
    }

    /// 盤面の右の丸の文字。2行なら改行で分ける。
    pub fn disc(self, disc: DiscName) -> &'static str {
        match (self, disc) {
            (Locale::Ja | Locale::En, DiscName::EndTurn) => "ターン\n終了",
            (Locale::Ja | Locale::En, DiscName::Waiting) => "相手の番",
            (Locale::Ja | Locale::En, DiscName::Latest) => "最新の手へ\n戻る",
            (Locale::Ja | Locale::En, DiscName::Record) => "記録",
            (Locale::Ja | Locale::En, DiscName::Over) => "終局",
            (Locale::Ja | Locale::En, DiscName::Mulligan) => "マリガン",
        }
    }

    /// エクストラPPのボタン。
    pub fn extra_pp_button(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "PP+1",
        }
    }

    /// 使ったエクストラPPがまた使えるまでのターン数。
    pub fn extra_pp_wait(self, turns: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{turns}ターン後に再使用可"),
        }
    }

    /// リーダーの札：受けるダメージを0にする能力。
    pub fn leader_zero_shield(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ダメージ0",
        }
    }

    /// リーダーの札：受けるダメージの増加。重なった分は合計する。
    pub fn leader_damage_taken(self, amount: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("受けるダメージ+{amount}"),
        }
    }

    /// デッキが0枚のとき、山の場所に出す最後のカードの名前。
    pub fn deck_bottom(self, victory: bool) -> &'static str {
        match (self, victory) {
            (Locale::Ja | Locale::En, false) => "死神のカード",
            (Locale::Ja | Locale::En, true) => "勝利のカード",
        }
    }

    /// 終局の理由：片方のリーダーの体力が0以下になった。
    pub fn leader_down(self, own: bool) -> &'static str {
        match (self, own) {
            (Locale::Ja | Locale::En, true) => "自分の体力が0",
            (Locale::Ja | Locale::En, false) => "相手の体力が0",
        }
    }

    /// 終局の理由：両方のリーダーの体力が0以下になった。
    pub fn both_leaders_down(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "両方の体力が0",
        }
    }

    /// 終局の理由：死神のカードを引いた。
    pub fn decked_out(self, own: bool) -> &'static str {
        match (self, own) {
            (Locale::Ja | Locale::En, true) => "自分のデッキ切れ",
            (Locale::Ja | Locale::En, false) => "相手のデッキ切れ",
        }
    }

    /// 終局の理由：勝利のカードを引いた。
    pub fn victory_card(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "勝利のカード",
        }
    }

    /// 一覧が空のときの文。
    pub fn no_cards(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "まだありません。",
        }
    }

    /// カード情報の欄の見出し。
    pub fn card_info_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "カード情報",
        }
    }

    /// カード情報の欄が空のときの文。
    pub fn card_info_empty(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "カードをクリックすると詳細表示",
        }
    }

    /// カード名の右に表示する文字列。フォロワーはコスト・攻撃力・体力の数値だけを並べ、ほかはコストと種類を表示する。
    pub fn card_numbers(self, kind: CardKindName, cost: u8, atk: i32, life: i32) -> String {
        match (self, kind) {
            (Locale::Ja | Locale::En, CardKindName::Follower) => format!("{cost}/{atk}/{life}"),
            (Locale::Ja | Locale::En, _) => format!("コスト{cost} {}", self.card_kind(kind)),
        }
    }

    /// 別の形を表示する枠の見出し。
    pub fn alt_form_heading(self, form: AltFormName, cost: u8) -> String {
        let (name, kind) = match (self, form) {
            (Locale::Ja | Locale::En, AltFormName::Accelerate) => {
                ("アクセラレート", CardKindName::Spell)
            }
            (Locale::Ja | Locale::En, AltFormName::Crystallize) => ("結晶", CardKindName::Amulet),
        };
        format!("{name}　コスト{cost}・{}", self.card_kind(kind))
    }

    /// 進化後の文面で本体と共通の行に付ける読み上げ用の補足。
    pub fn line_also_in_body(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "本体にもある行",
        }
    }

    /// 思考の記録が無いときの文。
    pub fn no_thought(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "この手には思考の記録がありません。",
        }
    }

    /// 読み筋の欄の見出し。
    pub fn reading_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "読み筋",
        }
    }

    /// 読み筋の欄が空のときの文。
    pub fn reading_empty(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => {
                "読み筋はまだ記録されていません。候補ごとの先の手の並びを、ここに出します。"
            }
        }
    }

    /// 【モード】を選ぶときの見出し。
    pub fn mode_prompt(self, card: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{card}：【モード】を選ぶ"),
        }
    }

    /// 盤面で【モード】を選ぶときの見出し。`count` は選ぶ数、`picked` はもう選んだ数。
    pub fn mode_heading(self, count: usize, picked: usize) -> String {
        match (self, count) {
            (Locale::Ja | Locale::En, 1) => "モードを1つ選択してください。".to_string(),
            (Locale::Ja | Locale::En, _) => {
                format!("モードを{count}つ選択してください。（{picked}/{count}）")
            }
        }
    }

    /// 【アクト】も【融合】もできないときの共通ボタンのラベル。
    pub fn card_action_idle(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "アクト・融合",
        }
    }

    /// 選んだカードの【アクト】のボタン。`cost` は払うPP。`None` なら【融合】のボタン。
    pub fn card_action(self, cost: Option<u8>) -> String {
        match (self, cost) {
            (Locale::Ja | Locale::En, Some(cost)) => format!("アクト（{cost}）"),
            (Locale::Ja | Locale::En, None) => "融合".to_string(),
        }
    }

    /// 盤面で【融合】の素材を選ぶときの見出し。
    pub fn fuse_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "【融合】するカードを選択してください。",
        }
    }

    /// 盤面で選んだ素材を確定するボタン。
    pub fn fuse_decide(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "決定",
        }
    }

    /// 指せる手の見出し（数つき）。
    pub fn playable(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("指せる手（{count}）"),
        }
    }

    /// 選んだカードの行動の見出し。
    pub fn selected_actions(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選んだカードの行動",
        }
    }

    /// 対戦ログの欄の見出し。
    pub fn battle_log(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦ログ",
        }
    }

    /// 手の位置（表示中の手 / 手数）。`total` は開始時の盤面を含まない手数。
    pub fn position(self, current: usize, total: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{current} / {total}手"),
        }
    }

    /// 再生の操作の説明。
    pub fn replay_first(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "最初の盤面（Home）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_previous(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "1手戻る（←）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_next(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "1手進む（→）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_last(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "最後の盤面（End）",
        }
    }

    /// 行を1文にまとめる（観測の名前と値に使う）。
    pub fn summary(self, lines: &[String]) -> String {
        self.joined_list(lines)
    }

    // --- 経過 ---

    /// 文中での「自分」「相手」の呼び名。
    pub fn side(self, side: SideName) -> &'static str {
        match (self, side) {
            (Locale::Ja | Locale::En, SideName::Own) => self.own(),
            (Locale::Ja | Locale::En, SideName::Opponent) => self.other(),
        }
    }

    /// 効果の段の頭。
    pub fn effect_heading(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の効果"),
        }
    }

    /// 側を書くときだけ、主語を頭に付ける。
    fn with_subject(self, side: Option<SideName>, predicate: String) -> String {
        match (self, side) {
            (Locale::Ja | Locale::En, Some(side)) => format!("{}が{predicate}", self.side(side)),
            (Locale::Ja | Locale::En, None) => predicate,
        }
    }

    /// 側を書くときだけ、持ち主を頭に付ける。
    fn with_owner(self, side: Option<SideName>, rest: String) -> String {
        match (self, side) {
            (Locale::Ja | Locale::En, Some(side)) => format!("{}の{rest}", self.side(side)),
            (Locale::Ja | Locale::En, None) => rest,
        }
    }

    /// カードをプレイした。
    pub fn play_text(self, side: Option<SideName>, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => self.with_subject(side, format!("{name}をプレイした")),
        }
    }

    /// 攻撃（起点と行き先つき）。
    pub fn attack_text(self, attacker: &str, target: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{attacker}が{target}を攻撃した"),
        }
    }

    /// 場のユニットへのダメージ。文の前半と、色を付ける後半を返す。
    pub fn damage_text(self, name: &str, amount: i32) -> (String, String) {
        match self {
            Locale::Ja | Locale::En => (format!("{name}に"), self.damage(amount)),
        }
    }

    /// 文中での「自分のリーダー」「相手のリーダー」。
    pub fn leader_name(self, side: SideName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}の{}", self.side(side), self.target_leader()),
        }
    }

    /// 文中でのリーダーの印の表記。`barrier` は【バリア】の表記で、持たなければ `None`。両方の印を持つときは「と」でつなぐ。
    pub fn leader_marks_phrase(self, barrier: Option<&str>, zero_shield: bool) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let shield = zero_shield.then_some("ダメージを0にする能力");
                barrier
                    .into_iter()
                    .chain(shield)
                    .collect::<Vec<_>>()
                    .join("と")
            }
        }
    }

    /// リーダーが受けるダメージの増加。
    pub fn damage_taken_plus_text(self, name: &str, amount: u8) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の受けるダメージが+{amount}された"),
        }
    }

    /// リーダーへのダメージ。文の前半と、色を付ける後半を返す。
    pub fn leader_damage_text(self, side: SideName, amount: i32) -> (String, String) {
        match self {
            Locale::Ja | Locale::En => (
                format!("{}の{}に", self.side(side), self.target_leader()),
                self.damage(amount),
            ),
        }
    }

    /// 場のユニットの回復。文の前半と、色を付ける後半を返す。
    pub fn heal_text(self, name: &str, amount: i32) -> (String, String) {
        match self {
            Locale::Ja | Locale::En => (format!("{name}が"), self.healing(amount)),
        }
    }

    /// リーダーの回復。文の前半と、色を付ける後半を返す。
    pub fn leader_heal_text(self, side: SideName, amount: i32) -> (String, String) {
        match self {
            Locale::Ja | Locale::En => (
                format!("{}の{}が", self.side(side), self.target_leader()),
                self.healing(amount),
            ),
        }
    }

    /// リーダーの体力を直接変えた後の値。
    pub fn leader_life_text(self, side: SideName, life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{}の{}の{}が{life}になった",
                self.side(side),
                self.target_leader(),
                self.stat(StatRow::Life)
            ),
        }
    }

    /// 破壊された。
    pub fn destroyed_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が破壊された"),
        }
    }

    /// 消滅した。
    pub fn banished_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が消滅した"),
        }
    }

    /// 手札に戻った。
    pub fn returned_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{}に戻った", self.hand_word()),
        }
    }

    /// 手札の上限のために場から墓場へ行った（破壊ではない）。
    pub fn sent_to_cemetery_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{name}が{}の上限のため{}へ行った",
                self.hand_word(),
                self.stat(StatRow::Cemetery)
            ),
        }
    }

    /// 場に出た。
    pub fn entered_text(self, side: Option<SideName>, name: &str) -> String {
        match (self, side) {
            (Locale::Ja | Locale::En, Some(side)) => {
                format!("{name}が{}の場に出た", self.side(side))
            }
            (Locale::Ja | Locale::En, None) => format!("{name}が場に出た"),
        }
    }

    /// 変身した（変身後のカード名）。
    pub fn transformed_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}に変身した"),
        }
    }

    /// 進化した。
    pub fn evolved_moment(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が進化した"),
        }
    }

    /// 超進化した。
    pub fn super_evolved_moment(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が超進化した"),
        }
    }

    /// 攻撃力と体力の増減。`+1/+0` の形で、下がるだけなら両方に `-` を付ける。
    pub fn stats_delta(self, atk: i32, life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let signed = |value: i32, other: i32| {
                    let sign = if value < 0 || (value == 0 && other < 0) {
                        "-"
                    } else {
                        "+"
                    };
                    format!("{sign}{}", value.unsigned_abs())
                };
                format!("{}/{}", signed(atk, life), signed(life, atk))
            }
        }
    }

    /// 攻撃力・体力の指定。指定しない方は `None`。
    pub fn stats_set(self, atk: Option<i32>, life: Option<i32>) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let parts: Vec<String> =
                    [(self.attack_word(), atk), (self.stat(StatRow::Life), life)]
                        .into_iter()
                        .filter_map(|(word, value)| value.map(|value| format!("{word}が{value}")))
                        .collect();
                format!("{}になった", parts.join("、"))
            }
        }
    }

    /// 攻撃力・体力の増減を受けた。
    pub fn stats_added_text(self, name: &str, atk: i32, life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{}された", self.stats_delta(atk, life)),
        }
    }

    /// 攻撃力・体力を指定された。
    pub fn stats_set_text(self, name: &str, atk: Option<i32>, life: Option<i32>) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の{}", self.stats_set(atk, life)),
        }
    }

    /// 期限つきの攻撃力の増減が切れた。
    pub fn stats_expired_text(self, name: &str, atk: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の{}が切れた", self.stats_delta(atk, 0)),
        }
    }

    /// 文中でのキーワードの表記。正式な名前は【】で囲み、名前が無いものは画面の札の語を「」で囲む。
    pub fn keyword_phrase(self, keyword: KeywordName) -> Option<String> {
        let label = self.keyword(keyword)?;
        Some(match (self, keyword) {
            (
                Locale::Ja | Locale::En,
                KeywordName::Ward
                | KeywordName::Storm
                | KeywordName::Rush
                | KeywordName::Bane
                | KeywordName::Drain
                | KeywordName::Ambush
                | KeywordName::Intimidate
                | KeywordName::Aura
                | KeywordName::Barrier,
            ) => format!("【{label}】"),
            (Locale::Ja | Locale::En, _) => format!("「{label}」"),
        })
    }

    /// 文面の「」の中身が、キーワードを持たせる言い回しか。与える文章の候補から除く。
    pub fn is_keyword_sentence(self, text: &str) -> bool {
        match self {
            Locale::Ja | Locale::En => {
                matches!(
                    text,
                    "1ターンに2回攻撃できる。"
                        | "1ターンに3回攻撃できる。"
                        | "【守護】を無視して攻撃できる。"
                        | "能力によって破壊できない。"
                ) || text.ends_with("フォロワーやリーダーを攻撃できない。")
            }
        }
    }

    /// 【ラストワード】の表記。
    pub fn last_words_phrase(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "【ラストワード】",
        }
    }

    /// キーワードや能力を持った。`what` は [`Self::keyword_phrase`] か [`Self::quoted`] の語。
    pub fn gained_text(self, name: &str, what: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{what}を持った"),
        }
    }

    /// キーワードや能力を失った。
    pub fn lost_text(self, name: &str, what: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{}", self.lost_content(what)),
        }
    }

    /// 付いた変化の一覧で、失った能力を示す文。
    pub fn lost_content(self, what: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{what}を失った"),
        }
    }

    /// 期限つきのキーワードが切れた。
    pub fn keywords_expired_text(self, name: &str, what: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の{what}が切れた"),
        }
    }

    /// 能力すべてを失った（一覧の中身）。
    pub fn all_abilities_lost(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "能力すべてを失った",
        }
    }

    /// 能力すべてを失った。
    pub fn all_abilities_lost_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{}", self.all_abilities_lost()),
        }
    }

    /// 与えられた文章の引用。
    pub fn quoted(self, text: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("「{text}」"),
        }
    }

    /// 与えられた文章が分からないときの一覧の中身。
    pub fn unknown_ability(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "能力を持った",
        }
    }

    /// 与えられた文章が分からないときの行。
    pub fn unknown_ability_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が{}", self.unknown_ability()),
        }
    }

    /// カウントダウンが変わった後の値。
    pub fn countdown_changed_text(self, name: &str, countdown: u8) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{name}の{}が{countdown}になった", self.countdown())
            }
        }
    }

    /// 印の数が変わった後の値。場に無くて数が分からなければ `None`。
    pub fn sigils_changed_text(self, name: &str, sigil: SigilName, count: Option<u8>) -> String {
        match (self, count) {
            (Locale::Ja | Locale::En, Some(count)) => {
                format!("{name}の{}が{count}になった", self.sigil(sigil))
            }
            (Locale::Ja | Locale::En, None) => format!("{name}の{}が変わった", self.sigil(sigil)),
        }
    }

    /// クレストを得た。
    pub fn crest_gained_text(self, side: Option<SideName>, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => self.with_subject(side, format!("{name}を得た")),
        }
    }

    /// クレストを失った。
    pub fn crest_lost_text(self, side: Option<SideName>, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => self.with_subject(side, format!("{name}を失った")),
        }
    }

    /// 信仰値が変わった。`value` は変わった後の値。
    pub fn faith_changed_text(self, side: Option<SideName>, name: &str, value: u32) -> String {
        match self {
            Locale::Ja | Locale::En => self.with_owner(
                side,
                format!("{name}の{}が{value}になった", self.faith_value()),
            ),
        }
    }

    /// 引いた（種類を伏せるときは `None`）。
    pub fn draw_text(self, side: Option<SideName>, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => {
                self.with_subject(side, format!("引いた：{name}"))
            }
            (Locale::Ja | Locale::En, None) => self.with_subject(side, "1枚引いた".to_string()),
        }
    }

    /// 手札に加わった（種類を伏せるときは `None`）。
    pub fn add_to_hand_text(self, side: Option<SideName>, name: Option<&str>) -> String {
        let hand = self.hand_word();
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => {
                self.with_owner(side, format!("{hand}に加えた：{name}"))
            }
            (Locale::Ja | Locale::En, None) => self.with_owner(side, format!("{hand}に1枚加えた")),
        }
    }

    /// あふれて燃えた（種類を伏せるときは `None`）。
    pub fn burned_text(self, side: Option<SideName>, name: Option<&str>) -> String {
        match (self, side, name) {
            (Locale::Ja | Locale::En, Some(side), Some(name)) => {
                format!("{}のカードが燃えた：{name}", self.side(side))
            }
            (Locale::Ja | Locale::En, Some(side), None) => {
                format!("{}のカードが1枚燃えた", self.side(side))
            }
            (Locale::Ja | Locale::En, None, Some(name)) => format!("燃えた：{name}"),
            (Locale::Ja | Locale::En, None, None) => "1枚燃えた".to_string(),
        }
    }

    /// 捨てた。どのカードかが見えないときは枚数だけ。
    pub fn discarded_text(self, side: Option<SideName>, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => {
                self.with_subject(side, format!("捨てた：{name}"))
            }
            (Locale::Ja | Locale::En, None) => self.with_subject(side, "1枚捨てた".to_string()),
        }
    }

    /// 墓場の数が変わった（カードを送った分を除く増減）。
    pub fn cemetery_changed_text(self, side: Option<SideName>, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let cemetery = self.stat(StatRow::Cemetery);
                if amount >= 0 {
                    self.with_owner(side, format!("{cemetery}が{amount}枚増えた"))
                } else {
                    self.with_subject(side, format!("{cemetery}を{}枚使った", -amount))
                }
            }
        }
    }

    /// 手札のカードが消滅した（どのカードかは分からない）。
    pub fn banished_from_hand_text(self, side: Option<SideName>, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => self.with_owner(
                side,
                format!("{}のカードが{count}枚消滅した", self.hand_word()),
            ),
        }
    }

    /// 1枚ごとの出来事が無い移動で手札が減った。
    pub fn hand_reduced_text(self, side: Option<SideName>, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                self.with_owner(side, format!("{}が{count}枚減った", self.hand_word()))
            }
        }
    }

    /// 付いた変化の期限。`side` のターン終了時に切れる。
    pub fn expiry_text(self, side: SideName) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}のターン終了まで", self.side(side)),
        }
    }

    // --- 記録の画面 ---

    /// 記録の一覧の「記録を開く」。
    pub fn open_record(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "記録を開く",
        }
    }

    /// 「.kamo を取り込む」。
    pub fn import_kamo(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => ".kamo を取り込む",
        }
    }

    /// ツールバーの「書き出す」。
    pub fn export_selected(self) -> &'static str {
        match self {
            Locale::Ja => "書き出す",
            Locale::En => "Export",
        }
    }

    /// メニューの「.kamo に書き出す…」。
    pub fn export_kamo(self) -> &'static str {
        match self {
            Locale::Ja => ".kamo に書き出す…",
            Locale::En => "Export as .kamo…",
        }
    }

    /// まとめて直す欄の、選んだ記録を書き出すボタン。記号を先頭に付ける。
    pub fn export_bulk(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("⇩ {count}件を書き出す…"),
            Locale::En => format!("⇩ Export {count} records…"),
        }
    }

    /// 書き出した結果。
    pub fn export_status(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件を書き出しました"),
            Locale::En => format!("Exported {count} records"),
        }
    }

    /// 書き出せなかったファイルについて、何に失敗したかを言う文。
    pub fn export_file_failed(self, name: &str) -> String {
        match self {
            Locale::Ja => format!("{name} を書き出せませんでした"),
            Locale::En => format!("Could not export {name}"),
        }
    }

    /// 書き出しを始められなかったときに、何に失敗したかを言う文。
    pub fn export_unavailable(self) -> &'static str {
        match self {
            Locale::Ja => "書き出せませんでした",
            Locale::En => "Could not export",
        }
    }

    /// 記録の一覧の「列の幅を元に戻す」。
    pub fn reset_column_widths(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "列の幅を元に戻す",
        }
    }

    /// ウィンドウの題名に足す、開いた記録の名前。
    pub fn record_title(self, id: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("記録 #{id}"),
        }
    }

    /// 一覧の「日時」の列の見出し。
    pub fn column_time(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "日時",
        }
    }

    /// 一覧の「種類」の列の見出し。
    pub fn column_kind(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "種類",
        }
    }

    /// 一覧の「名前」の列の見出し。
    pub fn column_name(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "名前",
        }
    }

    /// 一覧の「自分」の列の欄。自分の席。
    pub fn record_self_seat(self, seat: SeatName) -> &'static str {
        match (self, seat) {
            (Locale::Ja | Locale::En, SeatName::First) => "先",
            (Locale::Ja | Locale::En, SeatName::Second) => "後",
        }
    }

    /// 一覧の「自分」の列の欄。どの席が自分か決まっていない。
    pub fn record_no_self(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "×",
        }
    }
    /// 一覧の「勝敗」の列の見出し。
    pub fn column_result(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "勝敗",
        }
    }

    /// 一覧の「タグ」の列の見出し。
    pub fn column_tags(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "タグ",
        }
    }

    /// 対戦の種類の呼び名。
    pub fn match_kind(self, kind: MatchKindName) -> &'static str {
        match (self, kind) {
            (Locale::Ja | Locale::En, MatchKindName::Ranked) => "ランクマッチ",
            (Locale::Ja | Locale::En, MatchKindName::Room) => "ルームマッチ",
            (Locale::Ja | Locale::En, MatchKindName::Tournament) => "大会",
            (Locale::Ja | Locale::En, MatchKindName::Cpu) => "CPU",
            (Locale::Ja | Locale::En, MatchKindName::Unknown) => "不明",
        }
    }

    /// 先攻が勝った。
    pub fn result_first_wins(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "先攻の勝ち",
        }
    }

    /// 後攻が勝った。
    pub fn result_second_wins(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "後攻の勝ち",
        }
    }

    /// 引き分け。
    pub fn result_draw(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "引き分け",
        }
    }

    /// 途中。
    pub fn result_unfinished(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "途中",
        }
    }

    /// 分からない。
    pub fn unknown(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "不明",
        }
    }

    /// 「自分」。
    pub fn record_self(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分",
        }
    }

    /// 名前の無い、コンピュータの席。
    pub fn record_computer(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "CPU",
        }
    }

    /// 席の名前・クラス・デッキ名の分からない欄。
    pub fn record_blank(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "—",
        }
    }
    /// 年月日時分。`year` は西暦。
    pub fn date_time(self, year: i32, month: u32, day: u32, hour: u32, minute: u32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{year:04}/{month:02}/{day:02} {hour:02}:{minute:02}")
            }
        }
    }

    /// 詳細の、対戦した日時の欄の見出し。
    pub fn record_played_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦日時",
        }
    }

    /// 詳細の、取り込んだ日時の欄の見出し。
    pub fn record_added_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "取り込み日時",
        }
    }

    /// タグに付ける印。
    pub fn record_tag(self, tag: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("#{tag}"),
        }
    }

    /// タグを空白で並べる。
    pub fn record_tags(self, tags: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => tags.join(" "),
        }
    }

    /// 「不明」の呼び名。
    pub fn record_player_unknown(self) -> &'static str {
        match self {
            Locale::Ja => "不明",
            Locale::En => "Unknown",
        }
    }

    /// 席のアーキタイプが「分からない」とされたときの語。
    pub fn archetype_unknown(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "分からない",
        }
    }

    /// 席のアーキタイプがまだ確認されていないときの語。
    pub fn archetype_unconfirmed(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "未確認",
        }
    }

    /// 自分から見た勝ち。
    pub fn record_self_win(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "勝ち",
        }
    }

    /// 自分から見た負け。
    pub fn record_self_loss(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "負け",
        }
    }

    /// 自分から見た引き分け。
    pub fn record_self_draw(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "引き分け",
        }
    }

    /// 「自分の型」の欄。
    pub fn records_filter_self_archetype(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分の型",
        }
    }

    /// 「相手の型」の欄。
    pub fn records_filter_opponent_archetype(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手の型",
        }
    }

    /// 「相手の型が未確認」の1行。
    pub fn records_filter_opponent_unconfirmed(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手の型が未確認",
        }
    }

    /// 「自分の勝敗」の欄。
    pub fn records_filter_self_outcome(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分の勝敗",
        }
    }

    /// 「弾」の欄。
    pub fn records_filter_card_set(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "弾",
        }
    }

    /// 絞り込みの欄の見出し。
    pub fn records_filter_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "絞り込み",
        }
    }

    /// 絞り込みの欄を畳むボタンの記号。
    pub fn records_filter_fold(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "«",
        }
    }

    /// 畳んだ絞り込みの帯を開くボタンの記号。
    pub fn records_filter_unfold(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "»",
        }
    }

    /// 畳んだ絞り込みの帯の読み上げ。`count` は効いている条件の数。
    pub fn records_filter_strip(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{} {count}", self.records_filter_heading()),
        }
    }

    /// 絞り込みの「すべて」。その欄で条件を選んでいない状態。
    pub fn records_filter_all(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "すべて",
        }
    }

    /// 絞り込みの「プレイヤー」の欄。
    pub fn records_filter_player(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "プレイヤー",
        }
    }

    /// 絞り込みの「対戦の種類」の欄。
    pub fn records_filter_kind(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦の種類",
        }
    }

    /// 絞り込みの「自分のデッキ」の欄。
    pub fn records_filter_deck(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "自分のデッキ",
        }
    }

    /// 絞り込みの「環境」の欄。
    pub fn records_filter_environment(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "環境",
        }
    }

    /// 絞り込みの「期間」の欄。
    pub fn records_filter_period(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "期間",
        }
    }

    /// 絞り込みの期間の選択肢。`days` は日数（7・30・90）。
    pub fn records_filter_days(self, days: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("この{days}日"),
        }
    }

    /// 絞り込みの「相手のクラス」の欄。
    pub fn records_filter_opponent_class(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手のクラス",
        }
    }

    /// 絞り込みの「タグ」の欄。
    pub fn records_filter_tag(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "タグ",
        }
    }

    /// 絞り込みのタグの一覧の1行。`count` はそのタグを持つ記録の数。
    pub fn records_filter_tag_row(self, tag: &str, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{} {count}", self.record_tag(tag)),
        }
    }

    /// 絞り込みのタグの一覧の「タグなし」の1行。`count` はタグを持たない記録の数。
    pub fn records_filter_untagged(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("タグなし {count}件"),
        }
    }

    /// 絞り込みの「自分が未設定」の1行。`count` はその記録の数。
    pub fn records_filter_needs_self(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("自分が未設定 {count}件"),
        }
    }

    /// 効いている条件をすべて外す。
    pub fn records_filter_clear(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "すべて外す",
        }
    }

    /// 条件に適合する記録が無いときに一覧に出す文。
    pub fn records_filter_no_matches(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "条件に合う記録はありません",
        }
    }

    /// ステータスバーの、絞り込んだ後の件数。条件が効いているときだけ出す。
    pub fn records_filtered_count(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("絞り込み：{count}件"),
        }
    }

    /// メニューの、絞り込みの欄を開くか畳む項目。
    pub fn records_filter_toggle(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "絞り込みの欄",
        }
    }

    /// 一覧の記録の件数。
    pub fn record_count(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("記録 {count}件"),
        }
    }

    /// ステータスバーの、選んでいる記録の数。
    pub fn record_selection_count(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件を選択中"),
            Locale::En => format!("{count} selected"),
        }
    }

    /// まとめて直す欄の見出し。`count` は選んだ記録の数。
    pub fn record_bulk_heading(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件をまとめて直す"),
            Locale::En => format!("Edit {count} records"),
        }
    }

    /// まとめて直す欄で、選んだ記録の値が揃わないときの見出し。
    pub fn record_bulk_mixed(self) -> &'static str {
        match self {
            Locale::Ja => "複数の値",
            Locale::En => "Multiple values",
        }
    }

    /// まとめて直す欄に並べる記録のID。`more` は並べなかった記録の数。
    pub fn record_bulk_ids(self, ids: &[String], more: usize) -> String {
        match self {
            Locale::Ja => {
                let mut text = ids.join("・");
                if more > 0 {
                    text.push_str(&format!(" ほか {more}件"));
                }
                text
            }
            Locale::En => {
                let mut text = ids.join(", ");
                if more > 0 {
                    text.push_str(&format!(" and {more} more"));
                }
                text
            }
        }
    }

    /// 日付。時刻は出さない。
    pub fn date(self, year: i32, month: u32, day: u32) -> String {
        match self {
            Locale::Ja => format!("{year:04}/{month:02}/{day:02}"),
            Locale::En => format!("{year:04}-{month:02}-{day:02}"),
        }
    }

    /// 日付の範囲。
    pub fn date_range(
        self,
        from_year: i32,
        from_month: u32,
        from_day: u32,
        to_year: i32,
        to_month: u32,
        to_day: u32,
    ) -> String {
        let from = self.date(from_year, from_month, from_day);
        let to = self.date(to_year, to_month, to_day);
        match self {
            Locale::Ja => format!("{from} 〜 {to}"),
            Locale::En => format!("{from} – {to}"),
        }
    }

    /// まとめて直す欄の、自分の席がある記録の数。
    pub fn record_bulk_self_seats(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("自分の席がある{count}件だけに書く"),
            Locale::En => format!("Only records with you in a seat ({count})"),
        }
    }

    /// まとめて直す欄の「自分のデッキ」の見出し。どちらの席かは記録ごとに違うので、席の名前でなく「自分」で呼ぶ。
    pub fn record_bulk_self_deck(self) -> &'static str {
        match self {
            Locale::Ja => "自分のデッキ",
            Locale::En => "Your deck",
        }
    }

    /// まとめて直す欄の、タグを足す入力欄が空のときに出す文。
    pub fn record_bulk_tag_placeholder(self) -> &'static str {
        match self {
            Locale::Ja => "タグ (Enter)",
            Locale::En => "Tag (Enter)",
        }
    }

    /// まとめて直す欄の「タグを足す」の見出し。
    pub fn record_bulk_tag_add(self) -> &'static str {
        match self {
            Locale::Ja => "タグを足す",
            Locale::En => "Add a tag",
        }
    }

    /// まとめて直す欄の、タグとそのタグが付いている記録の数。
    pub fn record_bulk_tag_count(self, tag: &str, count: usize) -> String {
        match self {
            Locale::Ja => format!("{} {count}件", self.record_tag(tag)),
            Locale::En => format!("{} · {count}", self.record_tag(tag)),
        }
    }

    /// まとめて直す欄の、1件ずつ直すものの注記。
    pub fn record_bulk_note(self) -> &'static str {
        match self {
            Locale::Ja => "名前・席・メモは1件ずつ直す。",
            Locale::En => "Names, seats and memos are edited one record at a time.",
        }
    }

    /// まとめて直せなかった帯で、何に失敗したかを言う文。
    pub fn record_bulk_save_failed(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件をまとめて直せませんでした"),
            Locale::En => format!("Could not edit {count} records"),
        }
    }

    /// 自分の席がある記録が1件も無いときに、自分のデッキの欄に出す文。
    pub fn record_bulk_no_self_seat(self) -> &'static str {
        match self {
            Locale::Ja => "自分の席がある記録はありません",
            Locale::En => "No record has you in a seat",
        }
    }

    /// ツールバーとメニューの「ごみ箱へ」。
    pub fn trash_records(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱へ",
            Locale::En => "Move to trash",
        }
    }

    /// まとめて直す欄の「n件をごみ箱へ」。記号を先頭に付ける。
    pub fn trash_bulk(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("🗑 {count}件をごみ箱へ"),
            Locale::En => format!("🗑 Move {count} to the trash"),
        }
    }

    /// ごみ箱へ入れた直後に、ステータスバーの左へ出す文。
    pub fn trash_status(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件をごみ箱へ入れました（Ctrl＋Z で元に戻す）"),
            Locale::En => format!("Moved {count} records to the trash (Ctrl+Z to undo)"),
        }
    }

    /// 「編集(E)」の「元に戻す」（直前にごみ箱へ入れたひとまとまりを戻す）。
    pub fn trash_undo(self) -> &'static str {
        match self {
            Locale::Ja => "元に戻す",
            Locale::En => "Undo",
        }
    }

    /// 「記録(R)」メニューの「ごみ箱…」。
    pub fn trash_open(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱…",
            Locale::En => "Trash…",
        }
    }

    /// ごみ箱のダイアログの題。`count` はごみ箱の記録の数。
    pub fn trash_title(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("ごみ箱（記録 {count}件）"),
            Locale::En => format!("Trash ({count} records)"),
        }
    }

    /// ごみ箱のダイアログの「元に戻す」。
    pub fn trash_restore(self) -> &'static str {
        match self {
            Locale::Ja => "元に戻す",
            Locale::En => "Restore",
        }
    }

    /// ごみ箱のダイアログの「完全に削除…」。
    pub fn trash_delete(self) -> &'static str {
        match self {
            Locale::Ja => "完全に削除…",
            Locale::En => "Delete permanently…",
        }
    }

    /// ごみ箱のダイアログの「ごみ箱を空にする…」。
    pub fn trash_empty(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱を空にする…",
            Locale::En => "Empty the trash…",
        }
    }

    /// ごみ箱のダイアログの「閉じる」。
    pub fn trash_close(self) -> &'static str {
        match self {
            Locale::Ja => "閉じる",
            Locale::En => "Close",
        }
    }

    /// 完全に削除する前の問い。
    pub fn trash_confirm_delete(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件の記録を完全に削除しますか？"),
            Locale::En if count == 1 => "Permanently delete 1 record?".to_string(),
            Locale::En => format!("Permanently delete {count} records?"),
        }
    }

    /// 完全に削除する前の問いの補足。
    pub fn trash_confirm_delete_forever(self) -> &'static str {
        match self {
            Locale::Ja => "元に戻せません。",
            Locale::En => "This cannot be undone.",
        }
    }

    /// 確認ダイアログの「完全に削除」ボタン。
    pub fn trash_confirm_delete_button(self) -> &'static str {
        match self {
            Locale::Ja => "完全に削除",
            Locale::En => "Delete permanently",
        }
    }

    /// ごみ箱を空にする前の問い。
    pub fn trash_confirm_empty(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱を空にしますか？",
            Locale::En => "Empty the trash?",
        }
    }

    /// ごみ箱を空にする前の問いの補足。`count` はごみ箱の件数。
    pub fn trash_confirm_empty_forever(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件の記録を完全に削除します。元に戻せません。"),
            Locale::En if count == 1 => {
                "This permanently deletes 1 record. This cannot be undone.".to_string()
            }
            Locale::En => {
                format!("This permanently deletes {count} records. This cannot be undone.")
            }
        }
    }

    /// 確認ダイアログの「空にする」ボタン。
    pub fn trash_confirm_empty_button(self) -> &'static str {
        match self {
            Locale::Ja => "空にする",
            Locale::En => "Empty the trash",
        }
    }

    /// 記録をごみ箱へ入れられなかったときに出す文。
    pub fn record_trash_failed(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件をごみ箱へ入れられませんでした"),
            Locale::En => format!("Could not move {count} records to the trash"),
        }
    }

    /// 記録をごみ箱から戻せなかったときに出す文。
    pub fn trash_restore_failed(self, count: usize) -> String {
        match self {
            Locale::Ja => format!("{count}件をごみ箱から戻せませんでした"),
            Locale::En => format!("Could not restore {count} records"),
        }
    }

    /// ごみ箱の記録を完全に削除できなかったときに出す文。
    pub fn trash_delete_failed(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱の記録を完全に削除できませんでした",
            Locale::En => "Could not delete the records permanently",
        }
    }

    /// ごみ箱を空にできなかったときに出す文。
    pub fn trash_empty_failed(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱を空にできませんでした",
            Locale::En => "Could not empty the trash",
        }
    }

    /// ごみ箱を読めなかったときに出す文。
    pub fn trash_unreadable(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱を読めませんでした",
            Locale::En => "Could not read the trash",
        }
    }

    /// ごみ箱が空のときに一覧の代わりに出す文。
    pub fn trash_empty_list(self) -> &'static str {
        match self {
            Locale::Ja => "ごみ箱は空です",
            Locale::En => "The trash is empty",
        }
    }

    /// 詳細のデッキの欄に出す、ごみ箱に入れたデッキの名前。
    pub fn record_deck_in_trash(self, name: &str) -> String {
        match self {
            Locale::Ja => format!("{name}（ごみ箱）"),
            Locale::En => format!("{name} (trash)"),
        }
    }

    /// 記録が1件も無いときの、一覧の所の文。
    pub fn records_empty(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => {
                "記録はまだありません。対局を保存するか、.kamo を取り込むと、ここに並びます"
            }
        }
    }

    /// 記録を選んでいないときの、詳細の所の文。
    pub fn record_choose(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "記録を選ぶと、ここに詳細が出ます",
        }
    }

    /// 詳細の見出し。
    pub fn record_summary_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選んだ記録の詳細",
        }
    }

    /// 詳細の「記録」の欄の見出し。
    pub fn record_number_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "記録",
        }
    }

    /// 詳細の記録の番号。
    pub fn record_number(self, id: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("#{id}"),
        }
    }

    /// 名前の入力欄が空のときに出す文。
    pub fn record_name_placeholder(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "名前を付ける",
        }
    }

    /// 席のプレイヤーを決めない選択肢。
    pub fn record_player_none(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "未設定",
        }
    }

    /// 席のプレイヤーの、新しく名前を書く選択肢。
    pub fn record_player_new(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "新しい名前…",
        }
    }

    /// 新しく名前を書く入力欄が空のときに出す文。
    pub fn record_new_player_placeholder(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "新しい名前",
        }
    }

    /// 席のクラスに合うデッキが無いときに出す文。
    pub fn record_deck_none(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "このクラスのデッキがありません",
        }
    }

    /// デッキの版の欄の見出し。
    pub fn record_version(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "版",
        }
    }

    /// デッキの版の選択肢の文。
    pub fn record_version_choice(self, number: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("v{number}"),
        }
    }

    /// 一覧のデッキの欄に出す、結んだ版のデッキ名と番号。
    pub fn record_deck_version(self, name: &str, number: u32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name} v{number}"),
        }
    }

    /// 原文の名前を出すときに付ける印。
    pub fn record_unbound_hint(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}（記録の名前）"),
        }
    }

    /// タグを足す入力欄が空のときに出す文。
    pub fn record_tag_add_placeholder(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "タグを追加 (Enter)",
        }
    }

    /// タグを外すボタンの読み上げ。
    pub fn record_tag_remove(self, tag: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("#{tag} を外す"),
        }
    }

    /// 詳細の欄を保存できなかった帯で、何に失敗したかを言う文。
    pub fn record_detail_save_failed(self, title: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{title} を保存できませんでした"),
        }
    }

    /// 詳細の選択肢を読めなかった帯で、何に失敗したかを言う文。
    pub fn record_choices_unreadable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "選択肢を読めませんでした",
        }
    }

    /// 詳細の「環境」。
    pub fn record_environment(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "環境",
        }
    }

    /// 詳細の「結果」。
    pub fn record_result(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "結果",
        }
    }

    /// 詳細の「ターン数と手数」。
    pub fn record_length_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ターン数と手数",
        }
    }

    /// 詳細の「分岐」。
    pub fn record_branch_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "分岐",
        }
    }

    /// 詳細の「デッキ」。相手の席にも出すので、一覧の列の見出しとは別の語。
    pub fn record_deck(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "デッキ",
        }
    }

    /// 詳細の「クラス」。
    pub fn record_class(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "クラス",
        }
    }

    /// 詳細の「操作」。
    pub fn record_agent(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "操作",
        }
    }

    /// CPUの種類だけの呼び名。
    ///
    /// `--agent` の語を、開始画面の選択肢と思考の欄の見出しに出す形にする。
    /// 知らない語は捨てずにその語のまま出し、[`Self::agent_name`] が「CPU（…）」で包む。
    pub fn agent_kind_name(self, agent: &str) -> &str {
        match (self, agent) {
            (Locale::Ja | Locale::En, "greedy") => "貪欲",
            (Locale::Ja | Locale::En, "random") => "ランダム",
            (Locale::Ja | Locale::En, other) => other,
        }
    }

    /// `agent` の語の呼び名。
    ///
    /// 人間と、画面から選べるCPUの種類（`--agent` の語）を日本語にする。
    /// 記録の詳細の「操作」と、対局のステータスバー・プレイヤーの見出しに出す。
    /// 知らない語は捨てずに、その語を括弧に入れてCPUの種類として出す。
    pub fn agent_name(self, agent: &str) -> String {
        match (self, agent) {
            (Locale::Ja | Locale::En, "human") => "人間".to_string(),
            (Locale::Ja | Locale::En, kind) => format!("CPU（{}）", self.agent_kind_name(kind)),
        }
    }

    /// 詳細の「メモ」。
    pub fn record_memo_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "メモ",
        }
    }

    /// 詳細のターン数と手数。
    pub fn record_length(self, turns: u32, steps: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{turns}ターン・{steps}手"),
        }
    }

    /// 分岐した記録か。
    pub fn record_branch(self, branch: bool) -> &'static str {
        match (self, branch) {
            (Locale::Ja | Locale::En, true) => "あり",
            (Locale::Ja | Locale::En, false) => "なし",
        }
    }

    /// 一覧を読めなかった帯で、何に失敗したかを言う文。
    pub fn records_unreadable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "一覧を読めませんでした",
        }
    }

    /// 一覧をもう一度読むボタン。
    pub fn records_reload(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "もう一度読む",
        }
    }

    /// 記録を開けなかった帯で、何に失敗したかを言う文。
    pub fn record_open_failed(self, title: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{title} を開けませんでした"),
        }
    }

    /// 取り込めなかったファイルについて、何に失敗したかを言う文。
    pub fn import_file_failed(self, file_name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{file_name} を取り込めませんでした"),
        }
    }

    /// 利用者のDBを開けず、`.kamo` の取り込みを始められなかったときに、何に失敗したかを言う文。
    pub fn import_unavailable(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => ".kamo を取り込めませんでした",
        }
    }

    /// 取り込めなかった理由：ファイルが無い。
    pub fn import_not_found(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ファイルが見つかりません",
        }
    }

    /// 取り込めなかった理由：拡張子が違う。
    pub fn import_not_kamo(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => ".kamo のファイルではありません",
        }
    }

    /// 取り込めなかった理由：ファイルを読めない。`detail` は下の層の英語の文。
    pub fn import_unreadable(self, detail: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("ファイルを読めません（{detail}）"),
        }
    }

    /// 取り込めなかった理由：原文が `.kamo` として正しくない。`detail` は下の層の英語の文。
    pub fn import_invalid(self, detail: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("ファイルの中身を読み取れません（{detail}）"),
        }
    }

    /// 取り込めなかった理由：DBに入れられない。`detail` は下の層の英語の文。
    pub fn import_save_failed(self, detail: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("保存できませんでした（{detail}）"),
        }
    }

    /// 取り込みの失敗が多すぎるときに、帯に並べきれなかった数を言う行。
    pub fn import_more(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("ほか {count}件"),
        }
    }

    /// 帯の1行の読み上げ。何に失敗したかと理由を「：」でつなぐ。理由が空なら何に失敗したかだけ。
    pub fn band_line(self, what: &str, why: &str) -> String {
        match self {
            Locale::Ja | Locale::En if why.is_empty() => what.to_string(),
            Locale::Ja | Locale::En => format!("{what}：{why}"),
        }
    }

    /// 帯の読み上げ。行を「 / 」でつなぐ。
    pub fn band_text(self, lines: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => lines.join(" / "),
        }
    }

    /// 取り込みの結果。0の項目は出さない。
    pub fn import_status(self, records: usize, guesses: usize, existing: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let mut parts = Vec::new();
                if records > 0 {
                    parts.push(format!("{records}件を取り込みました"));
                }
                if guesses > 0 {
                    parts.push(format!("仮定のシートを{guesses}件取り込みました"));
                }
                if existing > 0 {
                    parts.push(format!("{existing}件はもうありました"));
                }
                parts.join("、")
            }
        }
    }

    /// 帯の閉じるボタン。
    pub fn band_close(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "閉じる",
        }
    }

    // --- つなぎ ---

    fn joined_list(self, values: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => values.join(" / "),
        }
    }

    fn joined_wide(self, values: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => values.join("　"),
        }
    }

    fn joined_cards(self, values: &[String]) -> String {
        match self {
            Locale::Ja | Locale::En => values.join("、"),
        }
    }
}
