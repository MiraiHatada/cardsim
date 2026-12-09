//! 画面に出す文言。
//!
//! 文言は名前（メソッド）と、言語ごとの文と、文が受ける引数（数・文字列・語）だけを持つ。
//! 画面の型（`PhaseView` など）を読むのは app で、その値をこの crate の語に写してから文を引く。
//! 閉じた集合の語は語の enum にし、core・app の値を写す所は呼び手の網羅の `match` にする。

use alloc::format;
use alloc::string::{String, ToString};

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
}

/// プレイヤーの表の行。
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
            (
                Locale::Ja | Locale::En,
                KeywordName::BanishOnLeave | KeywordName::DamageCap3 | KeywordName::ChoiceLock,
            ) => None,
        }
    }

    /// プレイヤーの表の行の名前。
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

    /// 相手の呼び名。
    pub fn opponent(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手",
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

    /// ターンの開始。
    pub fn turn_started(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ターン開始",
        }
    }

    /// ターンの終了。
    pub fn turn_ended(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "ターンを終えた",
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

    fn game_over(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対戦終了",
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

    fn drew_one(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "1枚引いた",
        }
    }

    fn burned_one(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "1枚燃えた",
        }
    }

    fn damage(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{amount}ダメージ"),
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

    // --- 対局の開始 ---

    /// 人間が操作する席。
    pub fn humans(self, humans: [bool; 2]) -> &'static str {
        match humans {
            [true, true] => self.both_humans(),
            [true, false] => self.seat(SeatName::First),
            [false, true] => self.seat(SeatName::Second),
            [false, false] => self.none(),
        }
    }

    fn both_humans(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "両方",
        }
    }

    /// 対局の見出しのプレイヤー。誰が指すかの名前とデッキの名前。
    pub fn player(self, agent: &str, deck: Option<&str>) -> String {
        match (self, deck) {
            (Locale::Ja | Locale::En, Some(deck)) => format!("{agent}（{deck}）"),
            (Locale::Ja | Locale::En, None) => agent.to_string(),
        }
    }

    /// 開始画面の席のラベル。
    pub fn seat_deck(self, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}の{}", self.seat(seat), self.stat(StatRow::Deck))
            }
        }
    }

    /// 開始画面の席の欄の名前。
    pub fn your_seat(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "あなたの席",
        }
    }

    /// 開始画面の「相手の着手間隔」。
    pub fn agent_delay(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "相手の着手間隔",
        }
    }

    /// 開始画面の「対局を始める」。
    pub fn start_game(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "対局を始める",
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

    /// 思考の見出し。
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
            Locale::Ja | Locale::En => format!("記録の{step}手目から再開した"),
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
                format!("途中（枚数が{cards}枚、40枚に足りない）")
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
                    "この形式で使えないカードがある（{}）",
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

    /// 相手の着手間隔の選択肢（ミリ秒）。
    pub fn delay_ms(self, ms: u64) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{ms} ms"),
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
    pub fn menus(self) -> [(&'static str, char); 4] {
        match self {
            Locale::Ja | Locale::En => [
                ("ファイル", 'F'),
                ("対局", 'G'),
                ("表示", 'V'),
                ("ヘルプ", 'H'),
            ],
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

    /// メニューの「新しい対局」。
    pub fn menu_new_game(self) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}(N)", self.new_game()),
        }
    }

    /// メニューの「記録を保存」。
    pub fn menu_save_record(self) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}(S)", self.save_record()),
        }
    }

    /// メニューの「終了」。
    pub fn menu_quit(self) -> String {
        match self {
            Locale::Ja | Locale::En => "終了(X)".to_string(),
        }
    }

    /// メニューの「ターン終了」。
    pub fn menu_end_turn(self) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}(E)", self.end_turn()),
        }
    }

    /// メニューの「選択を解除」。
    pub fn menu_cancel_selection(self) -> String {
        match self {
            Locale::Ja | Locale::En => "選択を解除(C)".to_string(),
        }
    }

    /// メニューの「この盤面から続ける」。
    pub fn menu_resume_from_here(self) -> String {
        match self {
            Locale::Ja | Locale::En => "この盤面から続ける".to_string(),
        }
    }

    /// メニューの「非公開情報を表示」。
    pub fn menu_show_hidden(self) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}(H)", self.show_hidden()),
        }
    }

    /// メニューの「バージョン情報」。
    pub fn menu_about(self) -> String {
        match self {
            Locale::Ja | Locale::En => "バージョン情報(A)".to_string(),
        }
    }

    /// テーマの項目の「明」。
    pub fn theme_light(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "明",
        }
    }

    /// テーマの項目の「暗」。
    pub fn theme_dark(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "暗",
        }
    }

    /// バージョン情報の通知。
    pub fn about(self, version: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{} {version}", self.play_title()),
        }
    }

    /// 対戦画面の題名。
    pub fn play_title(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "cardsim 対戦",
        }
    }

    /// 記録から再開する対戦画面の題名。
    pub fn play_window_title(self, record: &str) -> String {
        self.window_title(self.play_title(), record)
    }

    /// 記録を開いた画面の題名。
    pub fn replay_title(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "cardsim 再生",
        }
    }

    /// 記録を開いた画面の題名（開いた記録の名前つき）。
    pub fn replay_window_title(self, record: &str) -> String {
        self.window_title(self.replay_title(), record)
    }

    /// 題名に記録の名前を添える。
    fn window_title(self, title: &str, record: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{title} — {record}"),
        }
    }

    /// ツールバーの「新しい対局」。
    pub fn new_game(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "新しい対局",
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

    /// ステータスバーの相手のCPU。
    pub fn opponent_agent(self, agent: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}：{agent}", self.opponent()),
        }
    }

    /// ステータスバーの手数。
    pub fn step_number(self, step: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("手 {step}"),
        }
    }

    /// ステータスバーの非公開情報の状態。
    pub fn hidden_state(self, shown: bool) -> &'static str {
        match (self, shown) {
            (Locale::Ja | Locale::En, true) => "非公開情報：表示",
            (Locale::Ja | Locale::En, false) => "非公開情報：隠す",
        }
    }

    /// リーダーの欄の見出し。
    pub fn leader_title(self, own: bool) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let seat = if own { self.own() } else { self.opponent() };
                format!("{seat}の{}", self.target_leader())
            }
        }
    }

    /// 手札の欄の見出し。
    pub fn hand(self, own: bool) -> &'static str {
        match (self, own) {
            (Locale::Ja | Locale::En, true) => self.hand_word(),
            (Locale::Ja | Locale::En, false) => "相手の手札",
        }
    }

    /// マリガンで戻す印。
    pub fn swap(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "交換",
        }
    }

    /// プレイヤーの表の見出し。
    pub fn table_head(self, own: bool) -> &'static str {
        match (self, own) {
            (Locale::Ja | Locale::En, true) => "あなた",
            (Locale::Ja | Locale::En, false) => self.opponent(),
        }
    }

    /// 一覧が空のときの文。
    pub fn no_cards(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "まだありません。",
        }
    }

    /// プレイヤーの表の見出し。
    pub fn players_heading(self) -> &'static str {
        match self {
            Locale::Ja | Locale::En => "プレイヤー",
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

    /// カード情報の「種類とコスト」の行。
    pub fn card_kind_cost(self, kind: CardKindName, cost: u8) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    "{}　{}",
                    self.card_kind(kind),
                    self.cost_line(i32::from(cost))
                )
            }
        }
    }

    /// カード情報の攻撃力と体力（進化後の値つき）。
    pub fn stats_evolved(self, atk: i32, life: i32, evolved_atk: i32, evolved_life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{atk} / {life}（{} {evolved_atk} / {evolved_life}）",
                self.evolved_text()
            ),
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

    /// マリガンの案内。
    pub fn mulligan_prompt(self, seat: SeatName) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!(
                    "{}：戻すカードをクリックして選ぶ",
                    self.mulligan_phase(seat)
                )
            }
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
            Locale::Ja | Locale::En => {
                "選んだカードの行動（強調された対象をクリックしても指せます）"
            }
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

    /// 席の印を頭に付けた経過の文。
    pub fn moment_line(self, seat: SeatName, description: &str) -> String {
        self.step_line(seat, description)
    }

    /// 能力が働いた（カード名つき）。
    pub fn ability_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の能力が働いた"),
        }
    }

    /// カードをプレイした。
    pub fn play_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}をプレイした"),
        }
    }

    /// 攻撃（起点と行き先つき）。
    pub fn attack_text(self, attacker: &str, target: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{attacker}が{target}を攻撃した"),
        }
    }

    /// 場のユニットへのダメージ。
    pub fn damage_text(self, name: &str, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}に{}", self.damage(amount)),
        }
    }

    /// リーダーへのダメージ。
    pub fn leader_damage_text(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}に{}", self.target_leader(), self.damage(amount))
            }
        }
    }

    /// リーダーの回復。
    pub fn leader_heal_text(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}が{amount}回復", self.target_leader()),
        }
    }

    /// リーダーの体力を直接変えた後の値。
    pub fn leader_life_text(self, life: i32) -> String {
        match self {
            Locale::Ja | Locale::En => format!(
                "{}の{}が{life}になった",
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
    pub fn entered_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}が場に出た"),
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

    /// 場のユニットのステータスが変わった。
    pub fn stats_changed_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}のステータスが変わった"),
        }
    }

    /// 場のユニットのキーワードが変わった。
    pub fn keywords_changed_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}のキーワードが変わった"),
        }
    }

    /// カウントダウンが変わった。
    pub fn countdown_changed_text(self, name: &str) -> String {
        self.changed(name, self.countdown())
    }

    /// 印の数が変わった。
    pub fn sigils_changed_text(self, name: &str, sigil: SigilName) -> String {
        self.changed(name, self.sigil(sigil))
    }

    /// `name` の `what` が変わった。
    fn changed(self, name: &str, what: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}の{what}が変わった"),
        }
    }

    /// クレストを得た。
    pub fn crest_gained_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}を得た"),
        }
    }

    /// クレストを失った。
    pub fn crest_lost_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{name}を失った"),
        }
    }

    /// 信仰値が変わった。`value` は変わった後の値。
    pub fn faith_changed_text(self, name: &str, value: u32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{name}の{}が{value}になった", self.faith_value())
            }
        }
    }

    /// 引いた（種類を伏せるときは `None`）。
    pub fn draw_text(self, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => self.named(self.drew_one(), name),
            (Locale::Ja | Locale::En, None) => self.drew_one().to_string(),
        }
    }

    /// 手札に加わった（種類を伏せるときは `None`）。
    pub fn add_to_hand_text(self, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => {
                format!("{}に加えた: {name}", self.hand_word())
            }
            (Locale::Ja | Locale::En, None) => {
                format!("{}に1枚加えた", self.hand_word())
            }
        }
    }

    /// あふれて燃えた（種類を伏せるときは `None`）。
    pub fn burned_text(self, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => self.named(self.burned_one(), name),
            (Locale::Ja | Locale::En, None) => self.burned_one().to_string(),
        }
    }

    /// 頭の語にカード名を添える。
    fn named(self, head: &str, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{head}: {name}"),
        }
    }

    /// 捨てた。どのカードかが見えないときは枚数だけ。
    pub fn discarded_text(self, name: Option<&str>) -> String {
        match (self, name) {
            (Locale::Ja | Locale::En, Some(name)) => format!("捨てた: {name}"),
            (Locale::Ja | Locale::En, None) => {
                format!("{}のカードを1枚捨てた", self.hand_word())
            }
        }
    }

    /// プレイしたスペルのカードが解決後に墓場へ行った。
    pub fn put_in_cemetery_text(self, name: &str) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{name}が{}へ行った", self.stat(StatRow::Cemetery))
            }
        }
    }

    /// 墓場の数が変わった（カードを送った分を除く増減）。
    pub fn cemetery_changed_text(self, amount: i32) -> String {
        match self {
            Locale::Ja | Locale::En => {
                let cemetery = self.stat(StatRow::Cemetery);
                if amount >= 0 {
                    format!("{cemetery}が{amount}枚増えた")
                } else {
                    format!("{cemetery}を{}枚使った", -amount)
                }
            }
        }
    }

    /// 手札のカードが消滅した（どのカードかは分からない）。
    pub fn banished_from_hand_text(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => {
                format!("{}のカードが{count}枚消滅した", self.hand_word())
            }
        }
    }

    /// 1枚ごとの出来事が無い移動で手札が減った。
    pub fn hand_reduced_text(self, count: usize) -> String {
        match self {
            Locale::Ja | Locale::En => format!("{}が{count}枚減った", self.hand_word()),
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
