//! 画面に出す固定の文言と、その組み立て。
//!
//! 言語は [`Locale`]（`cardsim-locale` の型）。
//! 英語の欄はまだ無いので、[`Locale::En`] で引いても日本語を返す。
//! 英語を足すときは、このモジュールと `cardsim-locale` の `Locale::Ja | Locale::En` のケースを言語ごとに分け、値を書き足す。
//! 行動の説明文の文言と席の語は `cardsim-locale` が持ち、ここはそれを呼ぶ。app のほかのモジュールには文言を置かない。
//! カードの名前・文面・タイプ名はカードのデータから来るので、ここには置かない。

use cardsim_core::{CardKind, Class, Keywords, Seat, SigilKind};
use cardsim_locale::{Locale, SeatName};

use crate::RecordId;
use crate::board::{BoardCardView, CardInfo, ExtraPp, HandView, PhaseView, SeatView};
use crate::interaction::{Button, ModePrompt};
use crate::notice::{DeckRejection, Notice, RecordProblem};
use crate::timeline::{ThoughtCandidateView, TimelineEntry};
use cardsim_deckcheck::DeckProblem;

/// カードの裏に出す文字。
pub const CARD_BACK: &str = "SV:WB";

/// 場のカードが示すキーワードの札。並びは `Keywords::ALL` と同じビットの順で、画面はこの順に描く。
///
/// 画面に出さないキーワードは `None`。キーワードを足したらここにも並べる。
const KEYWORD_LABELS: [(Keywords, Option<&str>); Keywords::COUNT] = [
    (Keywords::WARD, Some("守護")),
    (Keywords::STORM, Some("疾走")),
    (Keywords::RUSH, Some("突進")),
    (Keywords::BANE, Some("必殺")),
    (Keywords::DRAIN, Some("ドレイン")),
    (Keywords::AMBUSH, Some("潜伏")),
    (Keywords::INTIMIDATE, Some("威圧")),
    (Keywords::AURA, Some("オーラ")),
    (Keywords::BARRIER, Some("バリア")),
    (Keywords::DOUBLE_ATTACK, Some("2回攻撃")),
    (Keywords::CANNOT_ATTACK, Some("攻撃不可")),
    (Keywords::INDESTRUCTIBLE, Some("破壊不可")),
    (Keywords::TRIPLE_ATTACK, Some("3回攻撃")),
    (Keywords::IGNORE_WARD, Some("守護無視")),
    (Keywords::BANISH_ON_LEAVE, None),
    (Keywords::DAMAGE_CAP_3, None),
    (Keywords::CHOICE_LOCK, None),
];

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

/// 画面に出す文言。言語を1つ持ち、文言を組み立てて返す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    lang: Locale,
}

/// 英語の文言はまだ無い。`Locale::En` のケースは日本語を返す。
impl Labels {
    /// `lang` の文言を返す。
    pub const fn new(lang: Locale) -> Self {
        Self { lang }
    }

    /// 印の種類の呼び名。
    /// 言語ごとに語が違うので、文言と同じく言語で分ける。
    /// 印を持たないカード（知らないカードを含む）は土の印として扱う。
    fn sigil_name(self, kind: Option<SigilKind>) -> &'static str {
        match (self.lang, kind) {
            (Locale::Ja | Locale::En, Some(SigilKind::Clue)) => "証拠",
            (Locale::Ja | Locale::En, Some(SigilKind::EarthSigil) | None) => "土の印",
        }
    }

    pub const JA: Self = Self::new(Locale::Ja);

    /// この文言の言語。
    pub fn lang(self) -> Locale {
        self.lang
    }

    /// 席の名前。
    pub fn seat(self, seat: Seat) -> &'static str {
        self.lang.seat(match seat {
            Seat::First => SeatName::First,
            Seat::Second => SeatName::Second,
        })
    }

    /// 手番か結果の行。`turn` は手番の席のターン数。
    pub fn phase(self, phase: &PhaseView, turn: u32) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match phase {
                PhaseView::Mulligan { seat } => format!("マリガン（{}）", self.seat(*seat)),
                PhaseView::Main { seat } => format!("ターン {turn}（{}）", self.seat(*seat)),
                PhaseView::Choosing { seat, choice } => format!(
                    "ターン {turn}（{}）：{} の選択中",
                    self.seat(*seat),
                    choice.card_name
                ),
                PhaseView::Over { outcome } => match outcome {
                    cardsim_core::Outcome::Win(seat) => {
                        format!("【対戦終了】{}の勝利", self.seat(*seat))
                    }
                    cardsim_core::Outcome::Draw => "【対戦終了】引き分け".to_string(),
                },
            },
        }
    }

    /// ログの1行。
    pub fn log_row(self, entry: &TimelineEntry) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match entry {
                TimelineEntry::Mulligan => "── マリガン ──".to_string(),
                TimelineEntry::Turn { turn, seat } => {
                    format!("── ターン {turn}（{}） ──", self.seat(*seat))
                }
                TimelineEntry::Step { index, description } => format!("{index}: {description}"),
                TimelineEntry::ExtraPpArmed { description } => description.clone(),
                TimelineEntry::Moment { description, .. } => format!("  {description}"),
            },
        }
    }

    /// リーダー情報を上から順に並べた行。
    pub fn leader(self, view: &SeatView, player: &str) -> Vec<String> {
        let mut lines = match self.lang {
            Locale::Ja | Locale::En => vec![
                format!(
                    "【{}】{}{}",
                    self.seat(view.seat),
                    player,
                    if view.active { "　手番" } else { "" }
                ),
                format!("体力 {}/{}", view.life, view.max_life),
                format!("PP {}/{}", view.pp, view.max_pp),
                format!(
                    "EP {}　SEP {}　エクストラPP {}",
                    view.ep,
                    view.sep,
                    self.extra_pp(view.extra_pp)
                ),
                format!(
                    "デッキ {}　墓場 {}　手札 {}　コンボ {}",
                    view.deck_len, view.cemetery_count, view.hand_len, view.combo
                ),
            ],
        };
        if !view.crests.is_empty() {
            let crests: Vec<String> = view
                .crests
                .iter()
                .map(|crest| match crest.countdown {
                    Some(count) => format!("{}({count})", crest.name),
                    None => crest.name.clone(),
                })
                .collect();
            lines.push(match self.lang {
                Locale::Ja | Locale::En => format!("クレスト {}", crests.join(" / ")),
            });
        }
        if !view.faiths.is_empty() {
            let faiths: Vec<String> = view
                .faiths
                .iter()
                .map(|faith| match self.lang {
                    Locale::Ja | Locale::En => {
                        if faith.granted > 0 {
                            format!(
                                "{} 信仰値 {}（能力 {}）",
                                faith.name, faith.value, faith.granted
                            )
                        } else {
                            format!("{} 信仰値 {}", faith.name, faith.value)
                        }
                    }
                })
                .collect();
            lines.push(match self.lang {
                Locale::Ja | Locale::En => format!("信仰 {}", faiths.join(" / ")),
            });
        }
        lines
    }

    /// 場のカードの名前と表示用の数値。
    pub fn board_card(self, card: &BoardCardView) -> Vec<String> {
        let mut lines = vec![card.name.clone()];
        if card.is_follower {
            lines.push(format!("{}/{}", card.stats.atk, card.stats.life));
        } else if let Some(count) = card.countdown {
            lines.push(match self.lang {
                Locale::Ja | Locale::En => format!("{} {count}", self.countdown()),
            });
        } else if card.has_sigils {
            lines.push(match self.lang {
                Locale::Ja | Locale::En => {
                    format!("{} {}", self.sigil_name(card.sigil_kind), card.sigils)
                }
            });
        }
        lines.extend(self.keywords(card.keywords).into_iter().map(str::to_string));
        lines
    }

    /// 手札のカード。名前と数、または裏。
    pub fn hand_card(self, card: &HandView) -> Vec<String> {
        match card {
            HandView::Hidden => vec![CARD_BACK.to_string()],
            HandView::FaceUp(card) => {
                let mut lines = vec![card.name.clone()];
                if let Some(stats) = card.stats {
                    lines.push(match self.lang {
                        Locale::Ja | Locale::En => format!("コスト {}", stats.cost),
                    });
                    if stats.is_follower {
                        lines.push(format!("{}/{}", stats.atk, stats.life));
                    }
                }
                lines
            }
        }
    }

    /// 場のカードが示すキーワードの札。画面が描く順。
    pub fn keywords(self, keywords: Keywords) -> Vec<&'static str> {
        match self.lang {
            Locale::Ja | Locale::En => KEYWORD_LABELS
                .iter()
                .filter(|(keyword, _)| keywords.contains(*keyword))
                .filter_map(|(_, label)| *label)
                .collect(),
        }
    }

    /// 盤面の操作ボタンのラベル。【モード】では選択肢の文面を使う。
    pub fn button(self, button: Button, mode: Option<&ModePrompt>) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match button {
                Button::EndTurn => self.end_turn().to_string(),
                Button::ArmExtraPp => self.arm_extra_pp().to_string(),
                Button::DisarmExtraPp => self.disarm().to_string(),
                Button::Mode(index) => mode
                    .and_then(|mode| mode.modes.iter().find(|option| option.index == index))
                    .map_or_else(
                        || format!("（{}）", index + 1),
                        |option| format!("（{}）{}", index + 1, option.text),
                    ),
                Button::FuseDone => "【融合】の素材を決める".to_string(),
                Button::Mulligan => "マリガンを決定".to_string(),
            },
        }
    }

    /// 対局の開始画面に表示する、人間が操作する席の名前。
    pub fn humans(self, humans: [bool; 2]) -> &'static str {
        match humans {
            [true, true] => "両方",
            [true, false] => self.seat(Seat::First),
            [false, true] => self.seat(Seat::Second),
            [false, false] => "なし",
        }
    }

    /// 対局の見出しのプレイヤー。誰が指すかの名前とデッキの名前。
    pub fn player(self, agent: &str, deck: Option<&str>) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match deck {
                Some(deck) => format!("{agent}（{deck}）"),
                None => agent.to_string(),
            },
        }
    }

    /// 対局の開始画面の席のラベル。
    pub fn seat_deck(self, seat: Seat) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{}のデッキ", self.seat(seat)),
        }
    }

    /// 開始画面の席の欄の名前。
    pub fn your_seat(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "あなたの席",
        }
    }

    /// 相手の欄の名前。
    pub fn opponent(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "相手",
        }
    }

    /// 開始画面の「相手の着手間隔」。
    pub fn agent_delay(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "相手の着手間隔",
        }
    }

    /// 開始画面の「対局を始める」。
    pub fn start_game(self) -> &'static str {
        match self.lang {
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
        match self.lang {
            Locale::Ja | Locale::En => {
                if over {
                    "対戦終了"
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

    /// エクストラPPの状態。
    pub fn extra_pp(self, extra: ExtraPp) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => match extra {
                ExtraPp::None => "なし",
                ExtraPp::Available => "権利あり",
                ExtraPp::Armed => "有効化中",
            },
        }
    }

    /// ツールチップに表示するカードの基本情報。
    pub fn card_tooltip(self, info: &CardInfo) -> String {
        match self.lang {
            Locale::Ja | Locale::En => {
                let mut text = format!("{}（コスト{}）", info.name, info.cost);
                if info.kind == CardKind::Follower {
                    text.push_str(&format!(" {}/{}", info.atk, info.life));
                }
                if !info.tribes.is_empty() {
                    text.push_str(&format!("\n{}", self.tribes(&info.tribes)));
                }
                if !info.text.is_empty() {
                    text.push_str(&format!("\n{}", info.text));
                }
                if let Some(evo) = &info.evo_text {
                    text.push_str(&format!("\n{}：{evo}", self.evolved_text()));
                }
                text
            }
        }
    }

    /// タイプの並び。
    pub fn tribes(self, tribes: &[String]) -> String {
        match self.lang {
            Locale::Ja | Locale::En => tribes.join("・"),
        }
    }

    /// 思考の見出し。`agent` は [`Agent`](cardsim_eumenides::Agent) の名前で、分からなければ `None`。`summary` は思考の記録の要約。
    pub fn thought_heading(self, agent: Option<&str>, summary: Option<&str>) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match (agent, summary) {
                (Some(agent), Some(summary)) => format!("思考の候補（{agent}）{summary}"),
                (Some(agent), None) => format!("思考の候補（{agent}）"),
                (None, _) => "思考の候補".to_string(),
            },
        }
    }

    /// 探索の候補の1行。
    pub fn candidate(self, candidate: &ThoughtCandidateView) -> String {
        match self.lang {
            Locale::Ja | Locale::En => {
                let mut numbers = Vec::new();
                if let Some(visits) = candidate.visits {
                    numbers.push(format!("訪問 {visits}"));
                }
                if let Some(value) = candidate.value {
                    numbers.push(format!("値 {value:.3}"));
                }
                let mark = if candidate.chosen { "▶ " } else { "" };
                if numbers.is_empty() {
                    format!("{mark}{}", candidate.description)
                } else {
                    format!("{mark}{}　{}", candidate.description, numbers.join("　"))
                }
            }
        }
    }

    /// 呼び出し側が渡した順に思考の候補の数値をつなぐ。
    pub fn candidate_numbers(self, numbers: &[String]) -> String {
        match self.lang {
            Locale::Ja | Locale::En => numbers.join("　"),
        }
    }

    /// ステータスバーの通知。組み立ては言語によらず、言語で分かれるのは下の句の関数だけ。
    pub fn notice(self, notice: &Notice) -> String {
        match notice {
            Notice::RecordOpened {
                problem,
                annotations,
                source,
            } => {
                let head = match problem {
                    Some(problem) => self.record_problem(problem),
                    None => self.record_opened(),
                };
                self.record_notice(&head, *annotations, source)
            }
            Notice::RecordResumed {
                step,
                problem,
                annotations,
                source,
            } => {
                let head = match problem {
                    Some(problem) => self.record_problem(problem),
                    None => self.record_resumed(*step),
                };
                self.record_notice(&head, *annotations, source)
            }
            Notice::Reseeded { step } => self.reseeded(*step),
            Notice::DeckRejected { problems } => {
                let found: Vec<String> = problems
                    .iter()
                    .map(|rejection| self.deck_rejection(rejection))
                    .collect();
                self.setup_failed(&self.joined_sentences(&found))
            }
            Notice::SetupFailed { error } => self.setup_failed(error),
            Notice::About { version } => self.about(version),
            Notice::RecordSaved { id } => self.record_saved(*id),
            Notice::RecordSaveFailed { error } => self.record_save_failed(error),
            Notice::NoDecks => self.no_decks(),
            Notice::SettingsSaveFailed { error } => self.settings_save_failed(error),
        }
    }

    fn record_saved(self, id: RecordId) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("記録を保存した（ID {id}）"),
        }
    }

    fn record_save_failed(self, error: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("記録を保存できない：{error}"),
        }
    }

    fn no_decks(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "デッキを2つ選ぶ".to_string(),
        }
    }

    fn settings_save_failed(self, error: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("設定を保存できない：{error}"),
        }
    }

    /// 記録を開いた・再開した通知に、注釈の食い違いの数と読んだ所を添える。
    fn record_notice(self, head: &str, annotations: usize, source: &str) -> String {
        let differs = (annotations > 0).then(|| self.annotations_differ(annotations));
        match self.lang {
            Locale::Ja | Locale::En => format!("{head}{}（{source}）", differs.unwrap_or_default()),
        }
    }

    fn record_opened(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "記録を開いた".to_string(),
        }
    }

    fn record_resumed(self, step: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("記録の{step}手目から再開した"),
        }
    }

    /// 新しい乱数で続けた通知。
    fn reseeded(self, step: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{step}手目の盤面から新しい乱数で続けた"),
        }
    }

    fn annotations_differ(self, count: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("（注釈が目録と違う所が{count}か所）"),
        }
    }

    fn setup_failed(self, reason: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("対局を始められない：{reason}"),
        }
    }

    fn deck_rejection(self, rejection: &DeckRejection) -> String {
        let problem = self.deck_problem(&rejection.problem, rejection.card_name.as_deref());
        match self.lang {
            Locale::Ja | Locale::En => format!("デッキ「{}」の{problem}", rejection.deck),
        }
    }

    /// 文をつなぐ（日本語は句点で区切る）。
    fn joined_sentences(self, sentences: &[String]) -> String {
        match self.lang {
            Locale::Ja | Locale::En => sentences.join("。"),
        }
    }

    /// デッキが使えない理由 [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
    /// `card_name` は同名の枚数の問題のカード名（目録から引いたもの）。
    pub fn deck_problem(self, problem: &DeckProblem, card_name: Option<&str>) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match problem {
                DeckProblem::Size { cards } => format!("枚数が{cards}枚（40枚）"),
                DeckProblem::TooManyCopies { count, limit, .. } => {
                    let name = card_name.map_or("?", |name| name);
                    if *limit == 0 {
                        format!("『{name}』は禁止されている（{count}枚）")
                    } else {
                        format!("『{name}』が{count}枚（{limit}枚まで）")
                    }
                }
                DeckProblem::WrongClass { class, cards } => {
                    let ids: Vec<String> =
                        cards.iter().map(std::string::ToString::to_string).collect();
                    format!(
                        "デッキのクラス（{}）でないカードがある（{}）",
                        self.class_name(*class),
                        ids.join("、")
                    )
                }
                DeckProblem::Unavailable { cards } => {
                    let ids: Vec<String> =
                        cards.iter().map(std::string::ToString::to_string).collect();
                    format!("この形式で使えないカードがある（{}）", ids.join("、"))
                }
                DeckProblem::UnknownLimits { serial, newest } => format!(
                    "禁止・制限の一覧の連番{serial}がこのビルドの一覧より新しい（最新は{newest}）"
                ),
            },
        }
    }

    /// クラスの名前（画面の文に使う。コードの識別子は英語版の語）。
    pub fn class_name(self, class: Class) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => match class {
                Class::Neutral => "ニュートラル",
                Class::Forest => "エルフ",
                Class::Sword => "ロイヤル",
                Class::Rune => "ウィッチ",
                Class::Dragon => "ドラゴン",
                Class::Abyss => "ナイトメア",
                Class::Haven => "ビショップ",
                Class::Portal => "ネメシス",
            },
        }
    }

    /// 記録の再生で見つかった不一致の説明。
    pub fn record_problem(self, problem: &RecordProblem) -> String {
        match self.lang {
            Locale::Ja | Locale::En => match problem {
                RecordProblem::StartDiffers => {
                    "記録の開始時の盤面がこのビルドと違う（カードデータかコードの版が違う）"
                        .to_string()
                }
                RecordProblem::ValueDiffers { step, steps } => {
                    format!(
                        "{step}手目の値の行がここでは合わないため、そこで再生を止めた（記録は{steps}手）"
                    )
                }
                RecordProblem::Illegal { step, steps } => {
                    format!(
                        "{step}手目の行動がここでは合法でないため、そこで再生を止めた（記録は{steps}手）"
                    )
                }
                RecordProblem::CardDiffers { step } => {
                    format!("{step}手目のカードが記録と違う（記録のカードIDが違う）")
                }
                RecordProblem::HashDiffers { step } => {
                    format!(
                        "{step}手目の盤面のハッシュが記録と違う（カードデータやシムの版の違い、記録の手直しなどで起きる。記録を今のシムで流し直せるなら --rehash-record で書き直せる）"
                    )
                }
                RecordProblem::MarkDiffers { step } => {
                    format!("{step}手目の席の印が記録と違う（印の席がその手を判断していない）")
                }
                RecordProblem::ResultDiffers => "再生した結果が記録の見出しと違う".to_string(),
            },
        }
    }

    /// 開始画面の seed の欄。
    pub fn seed(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "seed",
        }
    }

    /// ステータスバーの seed。
    pub fn seed_value(self, seed: u64) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("seed {seed}"),
        }
    }

    /// 相手の着手間隔の選択肢（ミリ秒）。
    pub fn delay_ms(self, ms: u64) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{ms} ms"),
        }
    }

    /// 履歴の一覧のターンの印。
    pub fn turn_tag(self, turn: u32) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("T{turn}"),
        }
    }

    /// メニューの見出しとアクセスキー。
    pub fn menu_title(self, name: &str, key: char) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}({key})"),
        }
    }

    // --- 対戦画面 ---

    /// メニューバーの見出しとAltキーで使うアクセスキー。
    pub fn menus(self) -> [(&'static str, char); 4] {
        match self.lang {
            Locale::Ja | Locale::En => [
                ("ファイル", 'F'),
                ("対局", 'G'),
                ("表示", 'V'),
                ("ヘルプ", 'H'),
            ],
        }
    }

    /// 左のタブの見出し（`ids::play_tab` の番号の順）。欄が狭いので2行。
    pub fn tabs(self) -> [&'static str; 4] {
        match self.lang {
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
        match self.lang {
            Locale::Ja | Locale::En => "新しい対局(N)".to_string(),
        }
    }

    /// メニューの「記録を保存」。
    pub fn menu_save_record(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "記録を保存(S)".to_string(),
        }
    }

    /// メニューの「終了」。
    pub fn menu_quit(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "終了(X)".to_string(),
        }
    }

    /// メニューの「ターン終了」。
    pub fn menu_end_turn(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "ターン終了(E)".to_string(),
        }
    }

    /// メニューの「選択を解除」。
    pub fn menu_cancel_selection(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "選択を解除(C)".to_string(),
        }
    }

    /// メニューの「この盤面から続ける」。
    pub fn menu_resume_from_here(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "この盤面から続ける".to_string(),
        }
    }

    /// メニューの「非公開情報を表示」。
    pub fn menu_show_hidden(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "非公開情報を表示(H)".to_string(),
        }
    }

    /// メニューの「バージョン情報」。
    pub fn menu_about(self) -> String {
        match self.lang {
            Locale::Ja | Locale::En => "バージョン情報(A)".to_string(),
        }
    }

    /// テーマの項目の「明」。
    pub fn theme_light(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "明",
        }
    }

    /// テーマの項目の「暗」。
    pub fn theme_dark(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "暗",
        }
    }

    /// バージョン情報の通知。
    pub fn about(self, version: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("cardsim 対戦 {version}"),
        }
    }

    /// 対戦画面の題名。
    pub fn play_title(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "cardsim 対戦",
        }
    }

    /// 記録から再開する対戦画面の題名。
    pub fn play_window_title(self, record: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{} — {record}", self.play_title()),
        }
    }

    /// 記録を開いた画面の題名。
    pub fn replay_title(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "cardsim 再生",
        }
    }

    /// 記録を開いた画面の題名（開いた記録の名前つき）。
    pub fn replay_window_title(self, record: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{} — {record}", self.replay_title()),
        }
    }

    /// ツールバーのボタンの説明。
    pub fn new_game(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "新しい対局",
        }
    }

    /// ツールバーの「記録を保存」。
    pub fn save_record(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "記録を保存",
        }
    }

    /// 「ターン終了」。
    pub fn end_turn(self) -> &'static str {
        self.lang.end_turn()
    }

    /// 「非公開情報を表示」。
    pub fn show_hidden(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "非公開情報を表示",
        }
    }

    /// 「非公開情報を隠す」。
    pub fn hide_hidden(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "非公開情報を隠す",
        }
    }

    /// ステータスバーの、記録の両方のプレイヤー。`players` は先攻、後攻の順。
    pub fn record_players(self, players: &[String; 2]) -> String {
        format!(
            "{}：{}　{}：{}",
            self.seat(Seat::First),
            players[0],
            self.seat(Seat::Second),
            players[1]
        )
    }

    /// ステータスバーの相手のCPU。
    pub fn opponent_agent(self, agent: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("相手：{agent}"),
        }
    }

    /// ステータスバーの手数。
    pub fn step_number(self, step: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("手 {step}"),
        }
    }

    /// ステータスバーの非公開情報の状態。
    pub fn hidden_state(self, shown: bool) -> &'static str {
        match (self.lang, shown) {
            (Locale::Ja | Locale::En, true) => "非公開情報：表示",
            (Locale::Ja | Locale::En, false) => "非公開情報：隠す",
        }
    }

    /// リーダーの欄の見出し。
    pub fn leader_title(self, own: bool) -> String {
        match self.lang {
            Locale::Ja | Locale::En => {
                if own {
                    "自分のリーダー".to_string()
                } else {
                    "相手のリーダー".to_string()
                }
            }
        }
    }

    /// 手札の欄の見出し。
    pub fn hand(self, own: bool) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => {
                if own {
                    "手札"
                } else {
                    "相手の手札"
                }
            }
        }
    }

    /// マリガンで戻す印。
    pub fn swap(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "交換",
        }
    }

    /// プレイヤーの表の行の名前。
    pub fn stat(self, row: StatRow) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => match row {
                StatRow::Pp => "PP",
                StatRow::Ep => "EP",
                StatRow::Sep => "SEP",
                StatRow::Deck => "デッキ",
                StatRow::Hand => "手札",
                StatRow::Cemetery => "墓場",
                StatRow::Combo => "コンボ",
                StatRow::ExtraPp => "エクストラPP",
                StatRow::Life => "体力",
            },
        }
    }

    /// プレイヤーの表の見出し。
    pub fn table_head(self, own: bool) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => {
                if own {
                    "あなた"
                } else {
                    "相手"
                }
            }
        }
    }

    /// 一覧が空のときの文。
    pub fn no_cards(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "まだありません。",
        }
    }

    /// プレイヤーの表の見出し。
    pub fn players_heading(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "プレイヤー",
        }
    }

    /// カード情報の欄の見出し。
    pub fn card_info_heading(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "カード情報",
        }
    }

    /// カード情報の欄が空のときの文。
    pub fn card_info_empty(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "カードをクリックすると詳細表示",
        }
    }

    /// カードの種類。
    pub fn card_kind(self, kind: CardKind) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => match kind {
                CardKind::Follower => "フォロワー",
                CardKind::Spell => "スペル",
                CardKind::Amulet => "アミュレット",
                CardKind::Crest => "クレスト",
            },
        }
    }

    /// アミュレットの数の段に出す「カウントダウン」。
    pub fn countdown(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "カウントダウン",
        }
    }

    /// カード情報の「種類とコスト」の行。
    pub fn card_kind_cost(self, kind: CardKind, cost: u8) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{}　コスト {cost}", self.card_kind(kind)),
        }
    }

    /// カード情報の攻撃力と体力（進化後の値つき）。
    pub fn stats_evolved(self, atk: i32, life: i32) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!(
                "{atk} / {life}（{} {} / {}）",
                self.evolved_text(),
                atk + 2,
                life + 2
            ),
        }
    }

    /// 「進化後」。
    pub fn evolved_text(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "進化後",
        }
    }

    /// 思考の記録が無いときの文。
    pub fn no_thought(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "この手には思考の記録がありません。",
        }
    }

    /// 読み筋の欄の見出し。
    pub fn reading_heading(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "読み筋",
        }
    }

    /// 読み筋の欄が空のときの文。
    pub fn reading_empty(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => {
                "読み筋はまだ記録されていません。候補ごとの先の手の並びを、ここに出します。"
            }
        }
    }

    /// 【モード】を選ぶときの見出し。
    pub fn mode_prompt(self, card: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{card}：【モード】を選ぶ"),
        }
    }

    /// マリガンの案内。
    pub fn mulligan_prompt(self, seat: Seat) -> String {
        match self.lang {
            Locale::Ja | Locale::En => {
                format!(
                    "マリガン（{}）：戻すカードをクリックして選ぶ",
                    self.seat(seat)
                )
            }
        }
    }

    /// 指せる手の見出し（数つき）。
    pub fn playable(self, count: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("指せる手（{count}）"),
        }
    }

    /// 選んだカードの行動の見出し。
    pub fn selected_actions(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => {
                "選んだカードの行動（強調された対象をクリックしても指せます）"
            }
        }
    }

    /// 対戦ログの欄の見出し。
    pub fn battle_log(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "対戦ログ",
        }
    }

    /// 手の位置（表示中の手 / 手数）。`total` は開始時の盤面を含まない手数。
    pub fn position(self, current: usize, total: usize) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{current} / {total}手"),
        }
    }

    /// 再生の操作の説明。
    pub fn replay_first(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "最初の盤面（Home）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_previous(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "1手戻る（←）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_next(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "1手進む（→）",
        }
    }

    /// 再生の操作の説明。
    pub fn replay_last(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "最後の盤面（End）",
        }
    }

    // --- 行動の説明 ---

    /// 行を1つの文にまとめる（観測の名前と値に使う）。
    pub fn summary(self, lines: &[String]) -> String {
        match self.lang {
            Locale::Ja | Locale::En => lines.join(" / "),
        }
    }

    /// 攻撃の行き先の「リーダー」。
    pub fn target_leader(self) -> &'static str {
        self.lang.target_leader()
    }

    /// エクストラPPの有効化（ボタンと説明で共有する）。
    pub fn arm_extra_pp(self) -> &'static str {
        self.lang.arm_extra_pp()
    }

    /// 対局の開始の手。
    pub fn battle_start(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "対戦開始",
        }
    }

    /// エクストラPPの有効化の解除（行動ではない）。
    pub fn disarm(self) -> &'static str {
        match self.lang {
            Locale::Ja | Locale::En => "エクストラPPの有効化を解除",
        }
    }

    // --- 経過の説明 ---

    /// 席の印を頭に付けた経過の文。
    pub fn moment_line(self, seat: Seat, description: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("[{}] {description}", self.seat(seat)),
        }
    }

    /// ターンの開始。
    pub fn moment_turn_started(self, seat: Seat) -> String {
        self.moment_line(seat, "ターン開始")
    }

    /// ターンの終了。
    pub fn moment_turn_ended(self, seat: Seat) -> String {
        self.moment_line(seat, "ターンを終えた")
    }

    /// 能力が働いた（カード名つき）。
    pub fn moment_ability(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}の能力が働いた"))
    }

    /// カードをプレイした。行動の行（`プレイ: 名前`）と重ならないよう、文で言う。
    pub fn moment_play(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}をプレイした"))
    }

    /// 攻撃（起点と行き先つき）。行動の行と重ならないよう、文で言う。
    pub fn moment_attack(self, attacker: &str, target: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{attacker}が{target}を攻撃した"),
        }
    }

    /// 場のユニットへのダメージ。
    pub fn moment_damage(self, name: &str, amount: i32) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}に{amount}ダメージ"),
        }
    }

    /// リーダーへのダメージ。
    pub fn moment_leader_damage(self, seat: Seat, amount: i32) -> String {
        self.moment_line(seat, &format!("リーダーに{amount}ダメージ"))
    }

    /// リーダーの回復。
    pub fn moment_leader_heal(self, seat: Seat, amount: i32) -> String {
        self.moment_line(seat, &format!("リーダーが{amount}回復"))
    }

    /// リーダーの体力を直接変えた後の値。
    pub fn moment_leader_life(self, seat: Seat, life: i32) -> String {
        self.moment_line(seat, &format!("リーダーの体力が{life}になった"))
    }

    /// 破壊された。
    pub fn moment_destroyed(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}が破壊された"),
        }
    }

    /// 消滅した。
    pub fn moment_banished(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}が消滅した"),
        }
    }

    /// 手札に戻った。
    pub fn moment_returned(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}が手札に戻った"),
        }
    }

    /// 手札の上限のために場から墓場へ行った（破壊ではない）。
    pub fn moment_sent_to_cemetery(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}が手札の上限のため墓場へ行った"),
        }
    }

    /// 場に出た。
    pub fn moment_entered(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}が場に出た"))
    }

    /// 変身した（変身後のカード名）。
    pub fn moment_transformed(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}に変身した"),
        }
    }

    /// 進化した。
    pub fn moment_evolved(self, name: &str, super_evolve: bool) -> String {
        match self.lang {
            Locale::Ja | Locale::En => {
                if super_evolve {
                    format!("{name}が超進化した")
                } else {
                    format!("{name}が進化した")
                }
            }
        }
    }

    /// 場のユニットのステータスが変わった。
    pub fn moment_stats(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}のステータスが変わった"),
        }
    }

    /// 場のユニットのキーワードが変わった。
    pub fn moment_keywords(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}のキーワードが変わった"),
        }
    }

    /// カウントダウンが変わった。
    pub fn moment_countdown(self, name: &str) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}のカウントダウンが変わった"),
        }
    }

    /// 印の数が変わった。
    pub fn moment_sigils(self, name: &str, kind: Option<SigilKind>) -> String {
        match self.lang {
            Locale::Ja | Locale::En => format!("{name}の{}が変わった", self.sigil_name(kind)),
        }
    }

    /// クレストを得た。
    pub fn moment_crest_gained(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}を得た"))
    }

    /// クレストを失った。
    pub fn moment_crest_lost(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}を失った"))
    }

    /// 信仰値が変わった。`name` は信仰を持つカード、`value` は変わった後の値。
    pub fn moment_faith_changed(self, seat: Seat, name: &str, value: u32) -> String {
        self.moment_line(seat, &format!("{name}の信仰値が{value}になった"))
    }

    /// 引いた（種類を伏せるときは `None`）。
    pub fn moment_draw(self, seat: Seat, name: Option<&str>) -> String {
        let text = match name {
            Some(name) => format!("1枚引いた: {name}"),
            None => "1枚引いた".to_string(),
        };
        self.moment_line(seat, &text)
    }

    /// 手札に加わった（種類を伏せるときは `None`）。
    pub fn moment_add_to_hand(self, seat: Seat, name: Option<&str>) -> String {
        let text = match name {
            Some(name) => format!("手札に加えた: {name}"),
            None => "手札に1枚加えた".to_string(),
        };
        self.moment_line(seat, &text)
    }

    /// あふれて燃えた（種類を伏せるときは `None`）。
    pub fn moment_burned(self, seat: Seat, name: Option<&str>) -> String {
        let text = match name {
            Some(name) => format!("1枚燃えた: {name}"),
            None => "1枚燃えた".to_string(),
        };
        self.moment_line(seat, &text)
    }

    /// 捨てた。どのカードかが見えないときは枚数だけ。
    pub fn moment_discarded(self, seat: Seat, name: Option<&str>) -> String {
        let text = match name {
            Some(name) => format!("捨てた: {name}"),
            None => "手札のカードを1枚捨てた".to_string(),
        };
        self.moment_line(seat, &text)
    }

    /// プレイしたスペルのカードが解決後に墓場へ行った。
    pub fn moment_put_in_cemetery(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &format!("{name}が墓場へ行った"))
    }

    /// 墓場の数が変わった（カードを送った分を除く増減）。
    pub fn moment_cemetery_changed(self, seat: Seat, amount: i32) -> String {
        let text = if amount >= 0 {
            format!("墓場が{amount}枚増えた")
        } else {
            format!("墓場を{}枚使った", -amount)
        };
        self.moment_line(seat, &text)
    }

    /// 手札のカードが消滅した（どのカードかは分からない）。
    pub fn moment_banished_from_hand(self, seat: Seat, count: usize) -> String {
        self.moment_line(seat, &format!("手札のカードが{count}枚消滅した"))
    }

    /// 手札が1枚ずつに出来事の無い移動で減った。
    pub fn moment_hand_reduced(self, seat: Seat, count: usize) -> String {
        self.moment_line(seat, &format!("手札が{count}枚減った"))
    }
}

#[cfg(test)]
mod tests {
    use super::{KEYWORD_LABELS, Keywords};

    /// 札の表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    #[test]
    fn every_keyword_has_its_label_in_bit_order() {
        for (index, (keyword, _)) in KEYWORD_LABELS.iter().enumerate() {
            assert_eq!(*keyword, Keywords::ALL[index], "the label at {index}");
        }
    }
}
