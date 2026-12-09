//! 画面に出す文言の組み立て。
//!
//! 言語は `cardsim-locale` の [`Locale`] で、文はすべて同じ crate に置く。
//! このモジュールはビューの型を読み、core・app の値を locale の語に写して文を組み立てる。
//! 英語を足すときは `cardsim-locale` の `Locale::Ja | Locale::En` のケースを言語ごとに分け、値を書き足す。
//! カードの名前・文面・タイプ名はカードのデータから来るので、ここには置かない。

use cardsim_core::{CardKind, Class, Keywords, Outcome, Seat, SigilKind};
pub use cardsim_locale::{CARD_BACK, StatRow};
use cardsim_locale::{
    CardKindName, ClassName, ExtraPpName, KeywordName, Locale, SeatName, SigilName,
};

use crate::RecordId;
use crate::board::{BoardCardView, CardInfo, ExtraPp, HandView, PhaseView, SeatView};
use crate::interaction::{Button, ModePrompt};
use crate::notice::{DeckRejection, Notice, RecordProblem};
use crate::timeline::{ThoughtCandidateView, TimelineEntry};
use cardsim_deckcheck::DeckProblem;

/// 場のカードが示すキーワードの語。並びは `Keywords::ALL` と同じビットの順で、画面はこの順に描く。
///
/// キーワードを足したらここにも並べる。
const KEYWORD_NAMES: [(Keywords, KeywordName); Keywords::COUNT] = [
    (Keywords::WARD, KeywordName::Ward),
    (Keywords::STORM, KeywordName::Storm),
    (Keywords::RUSH, KeywordName::Rush),
    (Keywords::BANE, KeywordName::Bane),
    (Keywords::DRAIN, KeywordName::Drain),
    (Keywords::AMBUSH, KeywordName::Ambush),
    (Keywords::INTIMIDATE, KeywordName::Intimidate),
    (Keywords::AURA, KeywordName::Aura),
    (Keywords::BARRIER, KeywordName::Barrier),
    (Keywords::DOUBLE_ATTACK, KeywordName::DoubleAttack),
    (Keywords::CANNOT_ATTACK, KeywordName::CannotAttack),
    (Keywords::INDESTRUCTIBLE, KeywordName::Indestructible),
    (Keywords::TRIPLE_ATTACK, KeywordName::TripleAttack),
    (Keywords::IGNORE_WARD, KeywordName::IgnoreWard),
    (Keywords::BANISH_ON_LEAVE, KeywordName::BanishOnLeave),
    (Keywords::DAMAGE_CAP_3, KeywordName::DamageCap3),
    (Keywords::CHOICE_LOCK, KeywordName::ChoiceLock),
];

/// 画面に出す文言。言語を1つ持ち、文言を組み立てて返す。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    lang: Locale,
}

/// 英語の文言はまだ無い。`Locale::En` でも日本語を返す。
impl Labels {
    /// `lang` の文言を返す。
    pub const fn new(lang: Locale) -> Self {
        Self { lang }
    }

    pub const JA: Self = Self::new(Locale::Ja);

    /// この文言の言語。
    pub fn lang(self) -> Locale {
        self.lang
    }

    /// core の席を locale の語に写す。
    fn seat_name(self, seat: Seat) -> SeatName {
        match seat {
            Seat::First => SeatName::First,
            Seat::Second => SeatName::Second,
        }
    }

    /// 印の種類を locale の語に写す。印を持たないカードは土の印として扱う。
    fn sigil_name(self, kind: Option<SigilKind>) -> SigilName {
        match kind {
            Some(SigilKind::Clue) => SigilName::Clue,
            Some(SigilKind::EarthSigil) | None => SigilName::Earth,
        }
    }

    /// 席の名前。
    pub fn seat(self, seat: Seat) -> &'static str {
        self.lang.seat(self.seat_name(seat))
    }

    /// 手番か結果の行。`turn` は手番の席のターン数。
    pub fn phase(self, phase: &PhaseView, turn: u32) -> String {
        match phase {
            PhaseView::Mulligan { seat } => self.lang.mulligan_phase(self.seat_name(*seat)),
            PhaseView::Main { seat } => self.lang.turn_phase(turn, self.seat_name(*seat)),
            PhaseView::Choosing { seat, choice } => {
                self.lang
                    .choosing_phase(turn, self.seat_name(*seat), &choice.card_name)
            }
            PhaseView::Over { outcome } => match outcome {
                Outcome::Win(seat) => self.lang.win(self.seat_name(*seat)),
                Outcome::Draw => self.lang.draw(),
            },
        }
    }

    /// ログの1行。
    pub fn log_row(self, entry: &TimelineEntry) -> String {
        match entry {
            TimelineEntry::Mulligan => self.lang.mulligan_log(),
            TimelineEntry::Turn { turn, seat } => self.lang.turn_log(*turn, self.seat_name(*seat)),
            TimelineEntry::Step { index, description } => self.lang.step_row(*index, description),
            TimelineEntry::ExtraPpArmed { description } => description.clone(),
            TimelineEntry::Moment { description, .. } => self.lang.moment_row(description),
        }
    }

    /// リーダー情報を上から順に並べた行。
    pub fn leader(self, view: &SeatView, player: &str) -> Vec<String> {
        let mut lines = vec![
            self.lang
                .leader_heading(self.seat_name(view.seat), player, view.active),
            self.lang.life_line(view.life, view.max_life),
            self.lang.pp_line(view.pp, view.max_pp),
            self.lang
                .resource_line(view.ep, view.sep, self.extra_pp(view.extra_pp)),
            self.lang.cards_line(
                view.deck_len,
                view.cemetery_count,
                view.hand_len,
                view.combo,
            ),
        ];
        if !view.crests.is_empty() {
            let crests: Vec<String> = view
                .crests
                .iter()
                .map(|crest| match crest.countdown {
                    Some(count) => self.lang.crest_with_countdown(&crest.name, count),
                    None => crest.name.clone(),
                })
                .collect();
            lines.push(self.lang.crest_line(&crests));
        }
        if !view.faiths.is_empty() {
            let faiths: Vec<String> = view
                .faiths
                .iter()
                .map(|faith| {
                    if faith.granted > 0 {
                        self.lang
                            .faith_with_grant(&faith.name, faith.value, faith.granted)
                    } else {
                        self.lang.faith(&faith.name, faith.value)
                    }
                })
                .collect();
            lines.push(self.lang.faiths_line(&faiths));
        }
        lines
    }

    /// 場のカードの名前と表示用の数値。
    pub fn board_card(self, card: &BoardCardView) -> Vec<String> {
        let mut lines = vec![card.name.clone()];
        if card.is_follower {
            lines.push(self.lang.stats(card.stats.atk, card.stats.life));
        } else if let Some(count) = card.countdown {
            lines.push(self.lang.countdown_value(count));
        } else if card.has_sigils {
            lines.push(
                self.lang
                    .sigils(self.sigil_name(card.sigil_kind), card.sigils),
            );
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
                    lines.push(self.lang.cost_line(stats.cost));
                    if stats.is_follower {
                        lines.push(self.lang.stats(stats.atk, stats.life));
                    }
                }
                lines
            }
        }
    }

    /// 場のカードが示すキーワードの札。画面が描く順。
    pub fn keywords(self, keywords: Keywords) -> Vec<&'static str> {
        KEYWORD_NAMES
            .iter()
            .filter(|(keyword, _)| keywords.contains(*keyword))
            .filter_map(|(_, name)| self.lang.keyword(*name))
            .collect()
    }

    /// 盤面の操作ボタンのラベル。【モード】では選択肢の文面を使う。
    pub fn button(self, button: Button, mode: Option<&ModePrompt>) -> String {
        match button {
            Button::EndTurn => self.end_turn().to_string(),
            Button::ArmExtraPp => self.arm_extra_pp().to_string(),
            Button::DisarmExtraPp => self.disarm().to_string(),
            Button::Mode(index) => {
                let text = mode
                    .and_then(|mode| mode.modes.iter().find(|option| option.index == index))
                    .map(|option| option.text.as_str());
                self.lang.mode_button(index, text)
            }
            Button::FuseDone => self.lang.fuse_done().to_string(),
            Button::Mulligan => self.lang.mulligan_button().to_string(),
        }
    }

    /// 対局の開始画面に表示する、人間が操作する席の名前。
    pub fn humans(self, humans: [bool; 2]) -> &'static str {
        self.lang.humans(humans)
    }

    /// 対局の見出しのプレイヤー。誰が指すかの名前とデッキの名前。
    pub fn player(self, agent: &str, deck: Option<&str>) -> String {
        self.lang.player(agent, deck)
    }

    /// 対局の開始画面の席のラベル。
    pub fn seat_deck(self, seat: Seat) -> String {
        self.lang.seat_deck(self.seat_name(seat))
    }

    /// 開始画面の席の欄の名前。
    pub fn your_seat(self) -> &'static str {
        self.lang.your_seat()
    }

    /// 相手の欄の名前。
    pub fn opponent(self) -> &'static str {
        self.lang.opponent()
    }

    /// 開始画面の「相手の着手間隔」。
    pub fn agent_delay(self) -> &'static str {
        self.lang.agent_delay()
    }

    /// 開始画面の「対局を始める」。
    pub fn start_game(self) -> &'static str {
        self.lang.start_game()
    }

    /// 対戦の終了・思考中・操作可能かどうかに応じた状態の文言。
    pub fn status(
        self,
        thinking: bool,
        over: bool,
        operable: bool,
        read_only: bool,
    ) -> &'static str {
        self.lang.status(thinking, over, operable, read_only)
    }

    /// エクストラPPの状態。
    pub fn extra_pp(self, extra: ExtraPp) -> &'static str {
        self.lang.extra_pp(match extra {
            ExtraPp::None => ExtraPpName::None,
            ExtraPp::Available => ExtraPpName::Available,
            ExtraPp::Armed => ExtraPpName::Armed,
        })
    }

    /// ツールチップに表示するカードの基本情報。
    pub fn card_tooltip(self, info: &CardInfo) -> String {
        let stats = (info.kind == CardKind::Follower).then_some((info.atk, info.life));
        let tribes = (!info.tribes.is_empty()).then(|| self.tribes(&info.tribes));
        let text = (!info.text.is_empty()).then_some(info.text.as_str());
        self.lang.card_tooltip(
            &info.name,
            info.cost,
            stats,
            tribes.as_deref(),
            text,
            info.evo_text.as_deref(),
        )
    }

    /// タイプの並び。
    pub fn tribes(self, tribes: &[String]) -> String {
        self.lang.joined_tribes(tribes)
    }

    /// 思考の見出し。`agent` は [`Agent`](cardsim_eumenides::Agent) の名前で、分からなければ `None`。`summary` は思考の記録の要約。
    pub fn thought_heading(self, agent: Option<&str>, summary: Option<&str>) -> String {
        self.lang.thought_heading(agent, summary)
    }

    /// 探索の候補の1行。
    pub fn candidate(self, candidate: &ThoughtCandidateView) -> String {
        let mut numbers = Vec::new();
        if let Some(visits) = candidate.visits {
            numbers.push(self.lang.visits(visits));
        }
        if let Some(value) = candidate.value {
            numbers.push(self.lang.value(value));
        }
        self.lang
            .candidate(&candidate.description, candidate.chosen, &numbers)
    }

    /// 呼び出し側が渡した順に思考の候補の数値をつなぐ。
    pub fn candidate_numbers(self, numbers: &[String]) -> String {
        self.lang.candidate_numbers(numbers)
    }

    /// ステータスバーの通知。ここの組み立ては言語によらず、言語で分かれる句は `cardsim-locale` が持つ。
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
                self.lang.deck_rejected(&found)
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
        self.lang.record_saved(&id.to_string())
    }

    fn record_save_failed(self, error: &str) -> String {
        self.lang.record_save_failed(error)
    }

    fn no_decks(self) -> String {
        self.lang.no_decks()
    }

    fn settings_save_failed(self, error: &str) -> String {
        self.lang.settings_save_failed(error)
    }

    /// 記録を開いた・再開した通知に、注釈の食い違いの数と読んだ所を添える。
    fn record_notice(self, head: &str, annotations: usize, source: &str) -> String {
        let differs = (annotations > 0).then(|| self.lang.annotations_differ(annotations));
        self.lang.record_notice(head, differs.as_deref(), source)
    }

    fn record_opened(self) -> String {
        self.lang.record_opened()
    }

    fn record_resumed(self, step: usize) -> String {
        self.lang.record_resumed(step)
    }

    /// 新しい乱数で続けた通知。
    fn reseeded(self, step: usize) -> String {
        self.lang.reseeded(step)
    }

    fn setup_failed(self, reason: &str) -> String {
        self.lang.setup_failed(reason)
    }

    fn deck_rejection(self, rejection: &DeckRejection) -> String {
        let problem = self.deck_problem(&rejection.problem, rejection.card_name.as_deref());
        self.lang.deck_rejection(&rejection.deck, &problem)
    }

    /// デッキが使えない理由 [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
    /// `card_name` は同名の枚数の問題のカード名（目録から引いたもの）。
    pub fn deck_problem(self, problem: &DeckProblem, card_name: Option<&str>) -> String {
        match problem {
            DeckProblem::Incomplete { cards } => self.lang.deck_incomplete(*cards),
            DeckProblem::TooManyCards { cards } => self.lang.deck_size(*cards),
            DeckProblem::TooManyCopies { count, limit, .. } => {
                if *limit == 0 {
                    self.lang.card_banned(card_name, *count)
                } else {
                    self.lang.card_copies(card_name, *count, *limit)
                }
            }
            DeckProblem::WrongClass { class, cards } => {
                let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
                self.lang.wrong_class(self.class_name(*class), &ids)
            }
            DeckProblem::Unavailable { cards } => {
                let ids: Vec<String> = cards.iter().map(std::string::ToString::to_string).collect();
                self.lang.unavailable_cards(&ids)
            }
            DeckProblem::UnknownLimits { serial, newest } => {
                self.lang.unknown_limits(serial.serial, newest.serial)
            }
        }
    }

    /// クラスの名前（画面の文に使う。コードの識別子は英語版の語）。
    pub fn class_name(self, class: Class) -> &'static str {
        self.lang.class_name(match class {
            Class::Neutral => ClassName::Neutral,
            Class::Forest => ClassName::Forest,
            Class::Sword => ClassName::Sword,
            Class::Rune => ClassName::Rune,
            Class::Dragon => ClassName::Dragon,
            Class::Abyss => ClassName::Abyss,
            Class::Haven => ClassName::Haven,
            Class::Portal => ClassName::Portal,
        })
    }

    /// 記録の再生で見つかった不一致の説明。
    pub fn record_problem(self, problem: &RecordProblem) -> String {
        match problem {
            RecordProblem::StartDiffers => self.lang.record_start_differs(),
            RecordProblem::ValueDiffers { step, steps } => {
                self.lang.record_value_differs(*step, *steps)
            }
            RecordProblem::Illegal { step, steps } => self.lang.record_illegal(*step, *steps),
            RecordProblem::CardDiffers { step } => self.lang.record_card_differs(*step),
            RecordProblem::HashDiffers { step } => self.lang.record_hash_differs(*step),
            RecordProblem::MarkDiffers { step } => self.lang.record_mark_differs(*step),
            RecordProblem::ResultDiffers => self.lang.record_result_differs(),
        }
    }

    /// 開始画面の seed の欄。
    pub fn seed(self) -> &'static str {
        self.lang.seed()
    }

    /// ステータスバーの seed。
    pub fn seed_value(self, seed: u64) -> String {
        self.lang.seed_value(seed)
    }

    /// 相手の着手間隔の選択肢（ミリ秒）。
    pub fn delay_ms(self, ms: u64) -> String {
        self.lang.delay_ms(ms)
    }

    /// 履歴の一覧のターンの印。
    pub fn turn_tag(self, turn: u32) -> String {
        self.lang.turn_tag(turn)
    }

    /// メニューの見出しとアクセスキー。
    pub fn menu_title(self, name: &str, key: char) -> String {
        self.lang.menu_title(name, key)
    }

    // --- 対戦画面 ---

    /// メニューバーの見出しとAltキーで使うアクセスキー。
    pub fn menus(self) -> [(&'static str, char); 4] {
        self.lang.menus()
    }

    /// 左のタブの見出し（`ids::play_tab` の番号の順）。欄が狭いので2行。
    pub fn tabs(self) -> [&'static str; 4] {
        self.lang.tabs()
    }

    /// メニューの「新しい対局」。
    pub fn menu_new_game(self) -> String {
        self.lang.menu_new_game()
    }

    /// メニューの「記録を保存」。
    pub fn menu_save_record(self) -> String {
        self.lang.menu_save_record()
    }

    /// メニューの「終了」。
    pub fn menu_quit(self) -> String {
        self.lang.menu_quit()
    }

    /// メニューの「ターン終了」。
    pub fn menu_end_turn(self) -> String {
        self.lang.menu_end_turn()
    }

    /// メニューの「選択を解除」。
    pub fn menu_cancel_selection(self) -> String {
        self.lang.menu_cancel_selection()
    }

    /// メニューの「この盤面から続ける」。
    pub fn menu_resume_from_here(self) -> String {
        self.lang.menu_resume_from_here()
    }

    /// メニューの「非公開情報を表示」。
    pub fn menu_show_hidden(self) -> String {
        self.lang.menu_show_hidden()
    }

    /// メニューの「バージョン情報」。
    pub fn menu_about(self) -> String {
        self.lang.menu_about()
    }

    /// テーマの項目の「明」。
    pub fn theme_light(self) -> &'static str {
        self.lang.theme_light()
    }

    /// テーマの項目の「暗」。
    pub fn theme_dark(self) -> &'static str {
        self.lang.theme_dark()
    }

    /// バージョン情報の通知。
    pub fn about(self, version: &str) -> String {
        self.lang.about(version)
    }

    /// 対戦画面の題名。
    pub fn play_title(self) -> &'static str {
        self.lang.play_title()
    }

    /// 記録から再開する対戦画面の題名。
    pub fn play_window_title(self, record: &str) -> String {
        self.lang.play_window_title(record)
    }

    /// 記録を開いた画面の題名。
    pub fn replay_title(self) -> &'static str {
        self.lang.replay_title()
    }

    /// 記録を開いた画面の題名（開いた記録の名前つき）。
    pub fn replay_window_title(self, record: &str) -> String {
        self.lang.replay_window_title(record)
    }

    /// ツールバーのボタンの説明。
    pub fn new_game(self) -> &'static str {
        self.lang.new_game()
    }

    /// ツールバーの「記録を保存」。
    pub fn save_record(self) -> &'static str {
        self.lang.save_record()
    }

    /// 「ターン終了」。
    pub fn end_turn(self) -> &'static str {
        self.lang.end_turn()
    }

    /// 「非公開情報を表示」。
    pub fn show_hidden(self) -> &'static str {
        self.lang.show_hidden()
    }

    /// 「非公開情報を隠す」。
    pub fn hide_hidden(self) -> &'static str {
        self.lang.hide_hidden()
    }

    /// ステータスバーの、記録の両方のプレイヤー。`players` は先攻、後攻の順。
    pub fn record_players(self, players: &[String; 2]) -> String {
        self.lang.record_players(players)
    }

    /// ステータスバーの相手のCPU。
    pub fn opponent_agent(self, agent: &str) -> String {
        self.lang.opponent_agent(agent)
    }

    /// ステータスバーの手数。
    pub fn step_number(self, step: usize) -> String {
        self.lang.step_number(step)
    }

    /// ステータスバーの非公開情報の状態。
    pub fn hidden_state(self, shown: bool) -> &'static str {
        self.lang.hidden_state(shown)
    }

    /// リーダーの欄の見出し。
    pub fn leader_title(self, own: bool) -> String {
        self.lang.leader_title(own)
    }

    /// 手札の欄の見出し。
    pub fn hand(self, own: bool) -> &'static str {
        self.lang.hand(own)
    }

    /// マリガンで戻す印。
    pub fn swap(self) -> &'static str {
        self.lang.swap()
    }

    /// プレイヤーの表の行の名前。
    pub fn stat(self, row: StatRow) -> &'static str {
        self.lang.stat(row)
    }

    /// プレイヤーの表の見出し。
    pub fn table_head(self, own: bool) -> &'static str {
        self.lang.table_head(own)
    }

    /// 一覧が空のときの文。
    pub fn no_cards(self) -> &'static str {
        self.lang.no_cards()
    }

    /// プレイヤーの表の見出し。
    pub fn players_heading(self) -> &'static str {
        self.lang.players_heading()
    }

    /// カード情報の欄の見出し。
    pub fn card_info_heading(self) -> &'static str {
        self.lang.card_info_heading()
    }

    /// カード情報の欄が空のときの文。
    pub fn card_info_empty(self) -> &'static str {
        self.lang.card_info_empty()
    }

    /// カードの種類を locale の語に写す。
    fn card_kind_name(self, kind: CardKind) -> CardKindName {
        match kind {
            CardKind::Follower => CardKindName::Follower,
            CardKind::Spell => CardKindName::Spell,
            CardKind::Amulet => CardKindName::Amulet,
            CardKind::Crest => CardKindName::Crest,
        }
    }

    /// カードの種類。
    pub fn card_kind(self, kind: CardKind) -> &'static str {
        self.lang.card_kind(self.card_kind_name(kind))
    }

    /// アミュレットの数の段に出す「カウントダウン」。
    pub fn countdown(self) -> &'static str {
        self.lang.countdown()
    }

    /// カード情報の「種類とコスト」の行。
    pub fn card_kind_cost(self, kind: CardKind, cost: u8) -> String {
        self.lang.card_kind_cost(self.card_kind_name(kind), cost)
    }

    /// カード情報の攻撃力と体力（進化後の値つき）。
    pub fn stats_evolved(self, atk: i32, life: i32) -> String {
        self.lang.stats_evolved(atk, life, atk + 2, life + 2)
    }

    /// 「進化後」。
    pub fn evolved_text(self) -> &'static str {
        self.lang.evolved_text()
    }

    /// 思考の記録が無いときの文。
    pub fn no_thought(self) -> &'static str {
        self.lang.no_thought()
    }

    /// 読み筋の欄の見出し。
    pub fn reading_heading(self) -> &'static str {
        self.lang.reading_heading()
    }

    /// 読み筋の欄が空のときの文。
    pub fn reading_empty(self) -> &'static str {
        self.lang.reading_empty()
    }

    /// 【モード】を選ぶときの見出し。
    pub fn mode_prompt(self, card: &str) -> String {
        self.lang.mode_prompt(card)
    }

    /// マリガンの案内。
    pub fn mulligan_prompt(self, seat: Seat) -> String {
        self.lang.mulligan_prompt(self.seat_name(seat))
    }

    /// 指せる手の見出し（数つき）。
    pub fn playable(self, count: usize) -> String {
        self.lang.playable(count)
    }

    /// 選んだカードの行動の見出し。
    pub fn selected_actions(self) -> &'static str {
        self.lang.selected_actions()
    }

    /// 対戦ログの欄の見出し。
    pub fn battle_log(self) -> &'static str {
        self.lang.battle_log()
    }

    /// 手の位置（表示中の手 / 手数）。`total` は開始時の盤面を含まない手数。
    pub fn position(self, current: usize, total: usize) -> String {
        self.lang.position(current, total)
    }

    /// 再生の操作の説明。
    pub fn replay_first(self) -> &'static str {
        self.lang.replay_first()
    }

    /// 再生の操作の説明。
    pub fn replay_previous(self) -> &'static str {
        self.lang.replay_previous()
    }

    /// 再生の操作の説明。
    pub fn replay_next(self) -> &'static str {
        self.lang.replay_next()
    }

    /// 再生の操作の説明。
    pub fn replay_last(self) -> &'static str {
        self.lang.replay_last()
    }

    // --- 行動の説明 ---

    /// 行を1つの文にまとめる（観測の名前と値に使う）。
    pub fn summary(self, lines: &[String]) -> String {
        self.lang.summary(lines)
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
        self.lang.battle_start()
    }

    /// エクストラPPの有効化の解除（行動ではない）。
    pub fn disarm(self) -> &'static str {
        self.lang.disarm()
    }

    // --- 経過の説明 ---

    /// 席の印を頭に付けた経過の文。
    pub fn moment_line(self, seat: Seat, description: &str) -> String {
        self.lang.moment_line(self.seat_name(seat), description)
    }

    /// ターンの開始。
    pub fn moment_turn_started(self, seat: Seat) -> String {
        self.moment_line(seat, self.lang.turn_started())
    }

    /// ターンの終了。
    pub fn moment_turn_ended(self, seat: Seat) -> String {
        self.moment_line(seat, self.lang.turn_ended())
    }

    /// 能力が働いた（カード名つき）。
    pub fn moment_ability(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.ability_text(name))
    }

    /// カードをプレイした。行動の行（`プレイ: 名前`）と重ならないよう、文で言う。
    pub fn moment_play(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.play_text(name))
    }

    /// 攻撃（起点と行き先つき）。行動の行と重ならないよう、文で言う。
    pub fn moment_attack(self, attacker: &str, target: &str) -> String {
        self.lang.attack_text(attacker, target)
    }

    /// 場のユニットへのダメージ。
    pub fn moment_damage(self, name: &str, amount: i32) -> String {
        self.lang.damage_text(name, amount)
    }

    /// リーダーへのダメージ。
    pub fn moment_leader_damage(self, seat: Seat, amount: i32) -> String {
        self.moment_line(seat, &self.lang.leader_damage_text(amount))
    }

    /// リーダーの回復。
    pub fn moment_leader_heal(self, seat: Seat, amount: i32) -> String {
        self.moment_line(seat, &self.lang.leader_heal_text(amount))
    }

    /// リーダーの体力を直接変えた後の値。
    pub fn moment_leader_life(self, seat: Seat, life: i32) -> String {
        self.moment_line(seat, &self.lang.leader_life_text(life))
    }

    /// 破壊された。
    pub fn moment_destroyed(self, name: &str) -> String {
        self.lang.destroyed_text(name)
    }

    /// 消滅した。
    pub fn moment_banished(self, name: &str) -> String {
        self.lang.banished_text(name)
    }

    /// 手札に戻った。
    pub fn moment_returned(self, name: &str) -> String {
        self.lang.returned_text(name)
    }

    /// 手札の上限のために場から墓場へ行った（破壊ではない）。
    pub fn moment_sent_to_cemetery(self, name: &str) -> String {
        self.lang.sent_to_cemetery_text(name)
    }

    /// 場に出た。
    pub fn moment_entered(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.entered_text(name))
    }

    /// 変身した（変身後のカード名）。
    pub fn moment_transformed(self, name: &str) -> String {
        self.lang.transformed_text(name)
    }

    /// 進化した。
    pub fn moment_evolved(self, name: &str, super_evolve: bool) -> String {
        if super_evolve {
            self.lang.super_evolved_moment(name)
        } else {
            self.lang.evolved_moment(name)
        }
    }

    /// 場のユニットのステータスが変わった。
    pub fn moment_stats(self, name: &str) -> String {
        self.lang.stats_changed_text(name)
    }

    /// 場のユニットのキーワードが変わった。
    pub fn moment_keywords(self, name: &str) -> String {
        self.lang.keywords_changed_text(name)
    }

    /// カウントダウンが変わった。
    pub fn moment_countdown(self, name: &str) -> String {
        self.lang.countdown_changed_text(name)
    }

    /// 印の数が変わった。
    pub fn moment_sigils(self, name: &str, kind: Option<SigilKind>) -> String {
        self.lang.sigils_changed_text(name, self.sigil_name(kind))
    }

    /// クレストを得た。
    pub fn moment_crest_gained(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.crest_gained_text(name))
    }

    /// クレストを失った。
    pub fn moment_crest_lost(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.crest_lost_text(name))
    }

    /// 信仰値が変わった。`name` は信仰を持つカード、`value` は変わった後の値。
    pub fn moment_faith_changed(self, seat: Seat, name: &str, value: u32) -> String {
        self.moment_line(seat, &self.lang.faith_changed_text(name, value))
    }

    /// 引いた（種類を伏せるときは `None`）。
    pub fn moment_draw(self, seat: Seat, name: Option<&str>) -> String {
        self.moment_line(seat, &self.lang.draw_text(name))
    }

    /// 手札に加わった（種類を伏せるときは `None`）。
    pub fn moment_add_to_hand(self, seat: Seat, name: Option<&str>) -> String {
        self.moment_line(seat, &self.lang.add_to_hand_text(name))
    }

    /// あふれて燃えた（種類を伏せるときは `None`）。
    pub fn moment_burned(self, seat: Seat, name: Option<&str>) -> String {
        self.moment_line(seat, &self.lang.burned_text(name))
    }

    /// 捨てた。どのカードかが見えないときは枚数だけ。
    pub fn moment_discarded(self, seat: Seat, name: Option<&str>) -> String {
        self.moment_line(seat, &self.lang.discarded_text(name))
    }

    /// プレイしたスペルのカードが解決後に墓場へ行った。
    pub fn moment_put_in_cemetery(self, seat: Seat, name: &str) -> String {
        self.moment_line(seat, &self.lang.put_in_cemetery_text(name))
    }

    /// 墓場の数が変わった（カードを送った分を除く増減）。
    pub fn moment_cemetery_changed(self, seat: Seat, amount: i32) -> String {
        self.moment_line(seat, &self.lang.cemetery_changed_text(amount))
    }

    /// 手札のカードが消滅した（どのカードかは分からない）。
    pub fn moment_banished_from_hand(self, seat: Seat, count: usize) -> String {
        self.moment_line(seat, &self.lang.banished_from_hand_text(count))
    }

    /// 1枚ごとの出来事が無い移動で手札が減った。
    pub fn moment_hand_reduced(self, seat: Seat, count: usize) -> String {
        self.moment_line(seat, &self.lang.hand_reduced_text(count))
    }
}

#[cfg(test)]
mod tests {
    use super::{KEYWORD_NAMES, Keywords};

    /// 表が `Keywords::ALL` の各キーワードを1回ずつ、ビットの順に持つ。
    #[test]
    fn every_keyword_has_its_label_in_bit_order() {
        for (index, (keyword, _)) in KEYWORD_NAMES.iter().enumerate() {
            assert_eq!(*keyword, Keywords::ALL[index], "the label at {index}");
        }
    }
}
