//! 画面に出す文言の組み立て。
//!
//! 言語は `cardsim-locale` の [`Locale`] で、文はすべて同じ crate に置く。
//! このモジュールはビューの型を読み、core・app の値を locale の語に写して文を組み立てる。
//! 英語を足すときは `cardsim-locale` の `Locale::Ja | Locale::En` のケースを言語ごとに分け、値を書き足す。
//! カードの名前・文面・タイプ名はカードのデータから来るので、ここには置かない。

use cardsim_core::{CardFilter, CardKind, Class, Keywords, LeaderMarks, Outcome, Seat, SigilKind};
use cardsim_locale::{
    AltFormName, CardKindName, ClassName, CountName, ExtraPpName, KeywordName, Locale,
    MatchKindName, SeatName, SideName, SigilName,
};
pub use cardsim_locale::{CARD_BACK, DiscName, MenuName, ScreenName, StatRow};

use crate::board::{AltForm, BoardCardView, CardInfo, ExtraPp, HandView, PhaseView, SeatView};
use crate::counts::{CountKind, CountRow, XForm};
use crate::interaction::{Button, CardAction, ModePrompt};
use crate::moments::EndReason;
use crate::notice::{DeckRejection, Notice, RecordProblem};
use crate::rows::LogPart;
use crate::timeline::{ThoughtCandidateView, ThoughtView, TimelineEntry};
use crate::{
    AgentKind, DeckJudgment, DeckReason, DeckTitle, DeckUsed, Environment, FilterPeriod,
    FormatWord, GameForm, ImportError, MatchKind, PlayerName, RecordId, RecordOutcome,
    RecordPlayer, RecordSummary, SelfOutcome, TurnOrder,
};
use cardsim_deckcheck::DeckProblem;

/// 一覧の欄の文と、薄い色で出すか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordCell {
    pub text: String,
    pub muted: bool,
}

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
    (
        Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
        KeywordName::CannotAttackWithoutOverflow,
    ),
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
    pub(crate) fn sigil_name(self, kind: Option<SigilKind>) -> SigilName {
        match kind {
            Some(SigilKind::Clue) => SigilName::Clue,
            Some(SigilKind::EarthSigil) | None => SigilName::Earth,
        }
    }

    /// カード情報の行の名前。
    pub fn count_row_name(self, row: &CountRow) -> String {
        match row.x {
            None | Some(XForm::Unlettered) => self.count_name(&row.kind),
            Some(XForm::Named) => self.lang.x_of(&self.count_name(&row.kind)),
            Some(XForm::PlayNow) => self.lang.x_if_played().to_string(),
            Some(XForm::Bare) => self.lang.x().to_string(),
        }
    }

    /// カード情報の行の値。条件の数があれば「今の値/条件の数」。
    pub fn count_row_value(self, row: &CountRow) -> String {
        match (row.goal, &row.kind) {
            (Some(goal), _) => format!("{}/{goal}", row.value),
            (None, CountKind::Spellboost) => self.lang.times(row.value),
            (None, _) => row.value.to_string(),
        }
    }

    fn count_name(self, kind: &CountKind) -> String {
        let tribes;
        let name = match kind {
            CountKind::Ougi => CountName::Ougi,
            CountKind::KaihouOugi => CountName::KaihouOugi,
            CountKind::Rally => CountName::Rally,
            CountKind::BattleEvolves => CountName::BattleEvolves,
            CountKind::PlayedOriginalCosts { .. } => CountName::PlayedOriginalCosts,
            CountKind::EnteredNamed { name: None, .. } => CountName::SameNameEntered,
            CountKind::EnteredNamed {
                name: Some(name), ..
            } => CountName::NamedEntered(name),
            CountKind::ArtifactKinds => CountName::ArtifactKinds,
            CountKind::FusedKinds => CountName::FusedKinds,
            CountKind::Spellboost => CountName::Spellboost,
            CountKind::SpellboostX => CountName::SpellboostX,
            CountKind::ThisCost => CountName::ThisCost,
            CountKind::AllyFollowers => CountName::AllyFollowers,
            CountKind::AllFollowers => CountName::AllFollowers,
            CountKind::Combo => CountName::Combo,
            CountKind::ThisAtk => CountName::ThisAtk,
            CountKind::ThisLife => CountName::ThisLife,
            CountKind::OtherAllyFollowers => CountName::OtherAllyFollowers,
            CountKind::AllyWardFollowers => CountName::AllyWardFollowers,
            CountKind::HandAmulets => CountName::HandAmulets,
            CountKind::Sigils(sigil) => CountName::Sigils(self.sigil_name(Some(*sigil))),
            CountKind::FollowerDifference => CountName::FollowerDifference,
            CountKind::OriginalCostFollowers(cost) => CountName::OriginalCostFollowers(*cost),
            CountKind::HandCards(filter) if *filter == CardFilter::ANY => CountName::HandCards,
            CountKind::HandCards(_) => CountName::MatchingHandCards,
            CountKind::TribeFollowers { names, .. } => {
                tribes = names.join("／");
                CountName::TribeFollowers(&tribes)
            }
            CountKind::OtherAllyCards => CountName::OtherAllyCards,
            CountKind::Crests => CountName::Crests,
            CountKind::EnemyMissingLife => CountName::EnemyMissingLife,
            CountKind::Countdown => CountName::Countdown,
        };
        self.lang.count_name(name)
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
            TimelineEntry::Turn { turn, seat, .. } => {
                self.lang.turn_log(*turn, self.seat_name(*seat))
            }
            TimelineEntry::Step {
                number,
                description,
                ..
            } => match number {
                Some(number) => self.lang.step_row(*number, description),
                None => description.clone(),
            },
            TimelineEntry::ExtraPpArmed { description } => description.clone(),
            TimelineEntry::Effect { description, .. } => self.lang.moment_row(description),
            TimelineEntry::Moment { parts, .. } => {
                let text: String = parts.iter().map(LogPart::text).collect();
                self.lang.moment_row(&text)
            }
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

    /// 対局の見出しのプレイヤー。誰が指すかの呼び名とデッキの名前。
    pub fn player(self, name: &str, deck: Option<&str>) -> String {
        self.lang.player(name, deck)
    }

    /// 開始画面の「対局を始める」。
    pub fn start_game(self) -> &'static str {
        self.lang.start_game()
    }

    // --- 始める前の画面 ---

    /// 枠の見出しに使う席の呼び名。`side` は枠の番号（0が左）。
    /// CPUと対戦するときは自分と相手、ほかは先攻と後攻。
    pub fn setup_seat_name(self, form: GameForm, side: usize) -> &'static str {
        match form {
            GameForm::AgainstAgent => self.lang.side_name(side == 0),
            GameForm::Manual | GameForm::Agents => self.lang.seat(if side == 0 {
                SeatName::First
            } else {
                SeatName::Second
            }),
        }
    }

    pub fn driver_heading(self) -> &'static str {
        self.lang.driver_heading()
    }

    pub fn driver_manual(self) -> &'static str {
        self.lang.driver_manual()
    }

    pub fn driver_cpu(self, agent: AgentKind) -> String {
        self.lang
            .driver_cpu(self.lang.agent_kind_name(agent.name()))
    }

    pub fn agent_kind_note(self, agent: AgentKind) -> &'static str {
        self.lang.agent_kind_note(agent.name())
    }

    pub fn deck_judgment(self, judgment: &DeckJudgment) -> &'static str {
        match judgment {
            DeckJudgment::Usable => self.lang.deck_usable(),
            DeckJudgment::Short { .. } => self.lang.deck_short(),
            DeckJudgment::Unusable { .. } => self.lang.deck_unusable(),
        }
    }

    /// 使えないカードの行に付ける印。
    pub fn unusable_mark(self) -> &'static str {
        self.lang.deck_unusable()
    }

    pub fn deck_card_count(self, cards: usize) -> String {
        self.lang.deck_card_count(cards)
    }

    /// 使えないデッキの帯に出す文。使えるなら空。
    pub fn deck_trouble(self, judgment: &DeckJudgment, format: FormatWord) -> Vec<String> {
        match judgment {
            DeckJudgment::Usable => Vec::new(),
            DeckJudgment::Short { .. } => vec![self.lang.deck_lacks_cards().to_string()],
            DeckJudgment::Unusable { reasons, .. } => reasons
                .iter()
                .map(|reason| match reason {
                    DeckReason::Unavailable { copies } => self
                        .lang
                        .deck_has_unusable_cards(self.format_name(format), *copies),
                    DeckReason::Other { problem, card_name } => {
                        self.deck_problem(problem, card_name.as_deref())
                    }
                })
                .collect(),
        }
    }

    pub fn game_form_heading(self) -> &'static str {
        self.lang.game_form_heading()
    }

    pub fn game_form(self, form: GameForm) -> &'static str {
        match form {
            GameForm::AgainstAgent => self.lang.form_against_agent(),
            GameForm::Manual => self.lang.form_manual(),
            GameForm::Agents => self.lang.form_agents(),
        }
    }

    pub fn own_turn_heading(self) -> &'static str {
        self.lang.own_turn_heading()
    }

    pub fn turn_order(self, order: TurnOrder) -> &'static str {
        match order {
            TurnOrder::Random => self.lang.turn_random(),
            TurnOrder::First => self.lang.seat(SeatName::First),
            TurnOrder::Second => self.lang.seat(SeatName::Second),
        }
    }

    pub fn setup_seed_heading(self) -> &'static str {
        self.lang.setup_seed_heading()
    }

    pub fn reroll_seed(self) -> &'static str {
        self.lang.reroll_seed()
    }

    pub fn format_heading(self) -> &'static str {
        self.lang.format_heading()
    }

    pub fn format_name(self, format: FormatWord) -> &'static str {
        match format {
            FormatWord::Rotation => self.lang.format_rotation(),
            FormatWord::Unlimited => self.lang.format_unlimited(),
            FormatWord::Infinity => self.lang.format_infinity(),
        }
    }

    pub fn environment_heading(self) -> &'static str {
        self.lang.environment_heading()
    }

    /// 環境の一覧の行。一番新しい環境に「最新」を付ける。
    pub fn environment_choice(self, environment: Environment, latest: bool) -> String {
        let text = self.environment(environment);
        if latest {
            self.lang.latest_environment(&text)
        } else {
            text
        }
    }

    /// デッキが原因で始められないときの案内。`bad` は左右のデッキをそれぞれ直す必要があるかを表す。
    pub fn fix_decks_to_start(
        self,
        form: GameForm,
        bad: [bool; 2],
        change_environment: bool,
    ) -> String {
        let sides: Vec<&str> = (0..2)
            .filter(|&side| bad[side])
            .map(|side| self.setup_seat_name(form, side))
            .collect();
        self.lang.fix_decks_to_start(&sides, change_environment)
    }

    pub fn seed_needs_digits(self) -> &'static str {
        self.lang.seed_needs_digits()
    }

    pub fn seed_too_large(self) -> &'static str {
        self.lang.seed_too_large()
    }

    pub fn no_deck_yet(self) -> &'static str {
        self.lang.no_deck_yet()
    }

    pub fn no_deck_yet_note(self) -> &'static str {
        self.lang.no_deck_yet_note()
    }

    pub fn import_damo(self) -> &'static str {
        self.lang.import_damo()
    }

    pub fn deck_import_failed(self, file_name: &str, detail: &str) -> String {
        self.lang.deck_import_failed(file_name, detail)
    }

    pub fn deck_search_placeholder(self) -> &'static str {
        self.lang.deck_search_placeholder()
    }

    pub fn unusable_decks(self, count: usize) -> String {
        self.lang.unusable_decks(count)
    }

    pub fn deck_used(self, used: DeckUsed) -> String {
        match used {
            DeckUsed::Today { hour, minute } => self.lang.today_at(hour, minute),
            DeckUsed::Yesterday { hour, minute } => self.lang.yesterday_at(hour, minute),
            DeckUsed::Earlier { year, month, day } => self.lang.earlier_date(year, month, day),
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
        let evolved = info.evolved.as_ref().map(|sections| {
            let sections: Vec<String> = sections
                .iter()
                .map(|lines| {
                    let lines: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
                    lines.join("\n")
                })
                .collect();
            sections.join("\n\n")
        });
        self.lang.card_tooltip(
            &info.name,
            info.cost,
            stats,
            tribes.as_deref(),
            text,
            evolved.as_deref(),
        )
    }

    /// タイプの並び。
    pub fn tribes(self, tribes: &[String]) -> String {
        self.lang.joined_tribes(tribes)
    }

    /// 思考の見出し。`thought` の `agent` の語をCPUの種類だけの呼び名にし、要約を添える。
    pub fn thought_heading(self, thought: Option<&ThoughtView>) -> String {
        self.lang.thought_heading(
            thought.map(|thought| self.agent_kind_name(&thought.agent)),
            thought.and_then(|thought| thought.summary.as_deref()),
        )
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
        self.lang.class_name(self.class_key(class))
    }

    /// クラスを locale の語に写す。
    fn class_key(self, class: Class) -> ClassName {
        match class {
            Class::Neutral => ClassName::Neutral,
            Class::Forest => ClassName::Forest,
            Class::Sword => ClassName::Sword,
            Class::Rune => ClassName::Rune,
            Class::Dragon => ClassName::Dragon,
            Class::Abyss => ClassName::Abyss,
            Class::Haven => ClassName::Haven,
            Class::Portal => ClassName::Portal,
        }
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

    // --- 記録の画面 ---

    /// 一覧の列の見出し。
    pub fn column_time(self) -> &'static str {
        self.lang.column_time()
    }

    pub fn column_kind(self) -> &'static str {
        self.lang.column_kind()
    }

    /// 一覧の「名前」の列の見出し。
    pub fn column_name(self) -> &'static str {
        self.lang.column_name()
    }

    /// 一覧の名前の欄。名前の無い記録は「無題」を薄い色で出す。
    pub fn record_name_cell(self, summary: &RecordSummary) -> RecordCell {
        match &summary.name {
            Some(name) => RecordCell {
                text: name.clone(),
                muted: false,
            },
            None => RecordCell {
                text: self.lang.untitled().to_string(),
                muted: true,
            },
        }
    }

    pub fn column_self(self) -> &'static str {
        self.lang.record_self()
    }

    pub fn column_class(self) -> &'static str {
        self.lang.record_class()
    }

    pub fn column_deck(self) -> &'static str {
        self.lang.record_deck()
    }
    pub fn column_result(self) -> &'static str {
        self.lang.column_result()
    }

    pub fn column_tags(self) -> &'static str {
        self.lang.column_tags()
    }

    /// 「記録を開く」。
    pub fn open_record(self) -> &'static str {
        self.lang.open_record()
    }

    /// 「.kamo を取り込む」。
    pub fn import_kamo(self) -> &'static str {
        self.lang.import_kamo()
    }

    /// ツールバーの「書き出す」。
    pub fn export_selected(self) -> &'static str {
        self.lang.export_selected()
    }

    /// メニューの「.kamo に書き出す…」。
    pub fn export_kamo(self) -> &'static str {
        self.lang.export_kamo()
    }

    /// まとめて直す欄の、選んだ記録を書き出すボタン。
    pub fn export_bulk(self, count: usize) -> String {
        self.lang.export_bulk(count)
    }

    /// 書き出した結果。
    pub fn export_status(self, count: usize) -> String {
        self.lang.export_status(count)
    }

    /// 書き出せなかったファイルについて、何に失敗したかを言う文。
    pub fn export_file_failed(self, name: &str) -> String {
        self.lang.export_file_failed(name)
    }

    /// 書き出しを始められなかったときに、何に失敗したかを言う文。
    pub fn export_unavailable(self) -> &'static str {
        self.lang.export_unavailable()
    }

    /// 「列の幅を元に戻す」。
    pub fn reset_column_widths(self) -> &'static str {
        self.lang.reset_column_widths()
    }

    /// ツールバーとメニューの「ごみ箱へ」。
    pub fn trash_records(self) -> &'static str {
        self.lang.trash_records()
    }

    /// まとめて直す欄の「n件をごみ箱へ」。
    pub fn trash_bulk(self, count: usize) -> String {
        self.lang.trash_bulk(count)
    }

    /// ごみ箱へ入れた直後に、ステータスバーの左へ出す文。
    pub fn trash_status(self, count: usize) -> String {
        self.lang.trash_status(count)
    }

    /// メニューの「元に戻す」。
    pub fn trash_undo(self) -> &'static str {
        self.lang.trash_undo()
    }

    /// 「記録(R)」メニューの「ごみ箱…」。
    pub fn trash_open(self) -> &'static str {
        self.lang.trash_open()
    }

    /// ごみ箱のダイアログの題。
    pub fn trash_title(self, count: usize) -> String {
        self.lang.trash_title(count)
    }

    /// ごみ箱のダイアログの「元に戻す」。
    pub fn trash_restore(self) -> &'static str {
        self.lang.trash_restore()
    }

    /// ごみ箱のダイアログの「完全に削除…」。
    pub fn trash_delete(self) -> &'static str {
        self.lang.trash_delete()
    }

    /// ごみ箱のダイアログの「ごみ箱を空にする…」。
    pub fn trash_empty(self) -> &'static str {
        self.lang.trash_empty()
    }

    /// ごみ箱のダイアログの「閉じる」。
    pub fn trash_close(self) -> &'static str {
        self.lang.trash_close()
    }

    /// 完全に削除する前に聞く文。
    pub fn trash_confirm_delete(self, count: usize) -> String {
        self.lang.trash_confirm_delete(count)
    }

    /// 完全に削除する前の問いの補足。
    pub fn trash_confirm_delete_forever(self) -> &'static str {
        self.lang.trash_confirm_delete_forever()
    }

    /// 確認ダイアログの「完全に削除」ボタン。
    pub fn trash_confirm_delete_button(self) -> &'static str {
        self.lang.trash_confirm_delete_button()
    }

    /// ごみ箱を空にする前の問い。
    pub fn trash_confirm_empty(self) -> &'static str {
        self.lang.trash_confirm_empty()
    }

    /// ごみ箱を空にする前の問いの補足。`count` はごみ箱の件数。
    pub fn trash_confirm_empty_forever(self, count: usize) -> String {
        self.lang.trash_confirm_empty_forever(count)
    }

    /// 確認ダイアログの「空にする」ボタン。
    pub fn trash_confirm_empty_button(self) -> &'static str {
        self.lang.trash_confirm_empty_button()
    }

    /// 記録をごみ箱へ入れられなかったときに出す文。
    pub fn record_trash_failed(self, count: usize) -> String {
        self.lang.record_trash_failed(count)
    }

    /// 記録をごみ箱から戻せなかったときに出す文。
    pub fn trash_restore_failed(self, count: usize) -> String {
        self.lang.trash_restore_failed(count)
    }

    /// ごみ箱の記録を完全に削除できなかったときに出す文。
    pub fn trash_delete_failed(self) -> &'static str {
        self.lang.trash_delete_failed()
    }

    /// ごみ箱を空にできなかったときに出す文。
    pub fn trash_empty_failed(self) -> &'static str {
        self.lang.trash_empty_failed()
    }

    /// ごみ箱を読めなかったときに出す文。
    pub fn trash_unreadable(self) -> &'static str {
        self.lang.trash_unreadable()
    }

    /// ごみ箱が空のときに一覧の代わりに出す文。
    pub fn trash_empty_list(self) -> &'static str {
        self.lang.trash_empty_list()
    }

    /// 詳細のデッキの欄に出す、ごみ箱に入れたデッキの名前。
    pub fn record_deck_in_trash(self, name: &str) -> String {
        self.lang.record_deck_in_trash(name)
    }

    /// ウィンドウの題名に足す、開いた記録の名前。
    pub fn record_title(self, id: &str) -> String {
        self.lang.record_title(id)
    }

    /// 対戦の種類を locale の語に写す。
    fn match_kind_name(self, kind: MatchKind) -> MatchKindName {
        match kind {
            MatchKind::Ranked => MatchKindName::Ranked,
            MatchKind::Room => MatchKindName::Room,
            MatchKind::Tournament => MatchKindName::Tournament,
            MatchKind::Cpu => MatchKindName::Cpu,
            MatchKind::Unknown => MatchKindName::Unknown,
        }
    }

    /// 対戦の種類の呼び名。
    pub fn match_kind(self, kind: MatchKind) -> &'static str {
        self.lang.match_kind(self.match_kind_name(kind))
    }

    /// 勝敗の呼び名。
    pub fn outcome(self, outcome: RecordOutcome) -> &'static str {
        match outcome {
            RecordOutcome::FirstWins => self.lang.result_first_wins(),
            RecordOutcome::SecondWins => self.lang.result_second_wins(),
            RecordOutcome::Draw => self.lang.result_draw(),
            RecordOutcome::Unfinished => self.lang.result_unfinished(),
            RecordOutcome::Unknown => self.lang.unknown(),
        }
    }

    /// 年月日時分。
    pub fn time_text(self, time: &crate::LocalTime) -> String {
        self.lang
            .date_time(time.year, time.month, time.day, time.hour, time.minute)
    }

    /// 一覧の日時の欄。対戦した時刻が無ければ、入れた時刻を薄い色で出す。
    pub fn record_time_cell(self, summary: &RecordSummary) -> RecordCell {
        match &summary.played_at {
            Some(time) => RecordCell {
                text: self.time_text(time),
                muted: false,
            },
            None => RecordCell {
                text: self.time_text(&summary.added_at),
                muted: true,
            },
        }
    }

    /// 一覧の種類の欄。
    pub fn record_kind_cell(self, summary: &RecordSummary) -> String {
        self.match_kind(summary.match_kind).to_string()
    }

    /// 「自分」。
    pub fn record_self(self) -> &'static str {
        self.lang.record_self()
    }

    /// 一覧の「自分」の欄。自分の席が決まらなければ「×」を薄い色で出す。
    pub fn record_self_cell(self, summary: &RecordSummary) -> RecordCell {
        RecordCell {
            text: summary
                .self_seat
                .map_or(self.lang.record_no_self(), |seat| {
                    self.lang.record_self_seat(self.seat_name(seat))
                })
                .to_string(),
            muted: summary.self_seat.is_none(),
        }
    }

    /// 席のプレイヤーの欄。名前の無い席は薄い色で出す。
    pub fn record_player_cell(self, player: &RecordPlayer) -> RecordCell {
        let (text, muted) = match &player.name {
            PlayerName::Own => (self.lang.record_self(), false),
            PlayerName::Unknown => (self.lang.record_player_unknown(), false),
            PlayerName::Named(name) => (name.as_str(), false),
            PlayerName::Computer => (self.lang.record_computer(), true),
            PlayerName::Blank => (self.lang.record_blank(), true),
        };
        RecordCell {
            text: text.to_string(),
            muted,
        }
    }

    /// 分かれば普通の色で、分からなければ横線を薄い色で出す欄。
    fn known_cell(self, text: Option<&str>) -> RecordCell {
        RecordCell {
            text: text.unwrap_or(self.lang.record_blank()).to_string(),
            muted: text.is_none(),
        }
    }

    /// 詳細で、分からない値の代わりに出す横線。
    pub fn record_blank(self) -> &'static str {
        self.lang.record_blank()
    }

    /// 一覧の席のクラスの欄。
    pub fn record_class_cell(self, player: &RecordPlayer) -> RecordCell {
        self.known_cell(player.deck_class.map(|class| self.class_name(class)))
    }

    /// 一覧の席のデッキの欄。版を結んであれば、今のデッキ名と版の番号を出す。
    pub fn record_deck_cell(self, player: &RecordPlayer) -> RecordCell {
        match &player.deck_version {
            Some(version) => RecordCell {
                text: self
                    .lang
                    .record_deck_version(&version.deck_name, version.number),
                muted: false,
            },
            None => self.known_cell(player.deck_name.as_deref()),
        }
    }
    /// 一覧の勝敗の欄。
    pub fn record_outcome_cell(self, summary: &RecordSummary) -> String {
        self.outcome(summary.outcome).to_string()
    }

    /// 一覧のタグの欄。`#大会前` の形で空白で並べる。
    pub fn record_tags_cell(self, summary: &RecordSummary) -> String {
        let tags: Vec<String> = summary
            .tags
            .iter()
            .map(|tag| self.lang.record_tag(tag))
            .collect();
        self.lang.record_tags(&tags)
    }

    /// 詳細の「デッキ」の見出し。
    pub fn record_deck(self) -> &'static str {
        self.lang.record_deck()
    }

    /// 詳細の「クラス」の見出し。
    pub fn record_class(self) -> &'static str {
        self.lang.record_class()
    }

    /// 詳細の「操作」の見出し。
    pub fn record_agent(self) -> &'static str {
        self.lang.record_agent()
    }

    /// アーキタイプが「分からない」とされたときの語。
    pub fn archetype_unknown(self) -> &'static str {
        self.lang.archetype_unknown()
    }

    /// アーキタイプがまだ確認されていないときの語。
    pub fn archetype_unconfirmed(self) -> &'static str {
        self.lang.archetype_unconfirmed()
    }

    /// 自分から見た勝敗の語。
    pub fn self_outcome(self, outcome: SelfOutcome) -> &'static str {
        match outcome {
            SelfOutcome::Win => self.lang.record_self_win(),
            SelfOutcome::Loss => self.lang.record_self_loss(),
            SelfOutcome::Draw => self.lang.record_self_draw(),
        }
    }

    /// 「自分の型」の欄。
    pub fn record_filter_self_archetype(self) -> &'static str {
        self.lang.records_filter_self_archetype()
    }

    /// 「相手の型」の欄。
    pub fn record_filter_opponent_archetype(self) -> &'static str {
        self.lang.records_filter_opponent_archetype()
    }

    /// 「相手の型が未確認」の1行。
    pub fn record_filter_opponent_unconfirmed(self) -> &'static str {
        self.lang.records_filter_opponent_unconfirmed()
    }

    /// 「自分の勝敗」の欄。
    pub fn record_filter_self_outcome(self) -> &'static str {
        self.lang.records_filter_self_outcome()
    }

    /// 「弾」の欄。
    pub fn record_filter_card_set(self) -> &'static str {
        self.lang.records_filter_card_set()
    }

    /// CPUの種類だけの呼び名。開始画面の選択肢と思考の欄の見出しに出す。
    pub fn agent_kind_name(self, agent: &str) -> &str {
        self.lang.agent_kind_name(agent)
    }

    /// `agent` の語の呼び名。人間とCPUの種類を日本語にし、知らない語は括弧に入れて残す。
    pub fn agent_name(self, agent: &str) -> String {
        self.lang.agent_name(agent)
    }

    /// 詳細の「メモ」の見出し。
    pub fn record_memo_heading(self) -> &'static str {
        self.lang.record_memo_heading()
    }

    /// タグの印。
    pub fn record_tag(self, tag: &str) -> String {
        self.lang.record_tag(tag)
    }

    /// 「不明」。
    pub fn record_player_unknown(self) -> &'static str {
        self.lang.record_player_unknown()
    }

    // --- 絞り込みの欄 ---

    /// 絞り込みの欄の見出し。
    pub fn record_filter_heading(self) -> &'static str {
        self.lang.records_filter_heading()
    }

    /// 絞り込みの欄を畳むボタンの記号。
    pub fn record_filter_fold(self) -> &'static str {
        self.lang.records_filter_fold()
    }

    /// 畳んだ絞り込みの帯を開くボタンの記号。
    pub fn record_filter_unfold(self) -> &'static str {
        self.lang.records_filter_unfold()
    }

    /// 畳んだ絞り込みの帯の読み上げ。`count` は効いている条件の数。
    pub fn record_filter_strip(self, count: usize) -> String {
        self.lang.records_filter_strip(count)
    }

    /// 欄で条件を選んでいないときの「すべて」。
    pub fn record_filter_all(self) -> &'static str {
        self.lang.records_filter_all()
    }

    /// 「プレイヤー」の欄。
    pub fn record_filter_player(self) -> &'static str {
        self.lang.records_filter_player()
    }

    /// 「対戦の種類」の欄。
    pub fn record_filter_kind(self) -> &'static str {
        self.lang.records_filter_kind()
    }

    /// 「自分のデッキ」の欄。
    pub fn record_filter_deck(self) -> &'static str {
        self.lang.records_filter_deck()
    }

    /// 「環境」の欄。
    pub fn record_filter_environment(self) -> &'static str {
        self.lang.records_filter_environment()
    }

    /// 「期間」の欄。
    pub fn record_filter_period(self) -> &'static str {
        self.lang.records_filter_period()
    }

    /// 期間の選択肢。
    pub fn record_filter_period_choice(self, period: FilterPeriod) -> String {
        self.lang.records_filter_days(period.days())
    }

    /// 「相手のクラス」の欄。
    pub fn record_filter_opponent_class(self) -> &'static str {
        self.lang.records_filter_opponent_class()
    }

    /// 「タグ」の欄。
    pub fn record_filter_tag(self) -> &'static str {
        self.lang.records_filter_tag()
    }

    /// タグの一覧の1行。`count` はそのタグを持つ記録の数。
    pub fn record_filter_tag_row(self, tag: &str, count: usize) -> String {
        self.lang.records_filter_tag_row(tag, count)
    }

    /// タグの一覧の「タグなし」の1行。
    pub fn record_filter_untagged(self, count: usize) -> String {
        self.lang.records_filter_untagged(count)
    }

    /// 「自分が未設定」の1行。
    pub fn record_filter_needs_self(self, count: usize) -> String {
        self.lang.records_filter_needs_self(count)
    }

    /// 効いている条件をすべて外す。
    pub fn record_filter_clear(self) -> &'static str {
        self.lang.records_filter_clear()
    }

    /// 条件に適合する記録が無いときに一覧に出す文。
    pub fn record_filter_no_matches(self) -> &'static str {
        self.lang.records_filter_no_matches()
    }

    /// ステータスバーの、絞り込んだ後の件数。
    pub fn record_filtered_count(self, count: usize) -> String {
        self.lang.records_filtered_count(count)
    }

    /// メニューの「絞り込みの欄」。
    pub fn record_filter_toggle(self) -> &'static str {
        self.lang.records_filter_toggle()
    }

    /// 一覧の記録の件数。
    pub fn record_count(self, count: usize) -> String {
        self.lang.record_count(count)
    }

    /// ステータスバーの、選んでいる記録の数。
    pub fn record_selection_count(self, count: usize) -> String {
        self.lang.record_selection_count(count)
    }

    /// まとめて直す欄の見出し。`count` は選んだ記録の数。
    pub fn record_bulk_heading(self, count: usize) -> String {
        self.lang.record_bulk_heading(count)
    }

    /// まとめて直す欄で、選んだ記録の値が揃わないときの見出し。
    pub fn record_bulk_mixed(self) -> &'static str {
        self.lang.record_bulk_mixed()
    }

    /// まとめて直す欄に並べる記録のID。`more` は並べなかった記録の数。
    pub fn record_bulk_ids(self, ids: &[String], more: usize) -> String {
        self.lang.record_bulk_ids(ids, more)
    }

    /// まとめて直す欄の、日付の範囲。
    pub fn record_date_range(self, from: &crate::LocalTime, to: &crate::LocalTime) -> String {
        self.lang
            .date_range(from.year, from.month, from.day, to.year, to.month, to.day)
    }

    /// まとめて直す欄の、自分の席がある記録の数。
    pub fn record_bulk_self_seats(self, count: usize) -> String {
        self.lang.record_bulk_self_seats(count)
    }

    /// まとめて直す欄の「自分のデッキ」の見出し。
    pub fn record_bulk_self_deck(self) -> &'static str {
        self.lang.record_bulk_self_deck()
    }

    /// まとめて直す欄の、タグを足す入力欄が空のときに出す文。
    pub fn record_bulk_tag_placeholder(self) -> &'static str {
        self.lang.record_bulk_tag_placeholder()
    }

    /// まとめて直す欄の「タグを足す」の見出し。
    pub fn record_bulk_tag_add(self) -> &'static str {
        self.lang.record_bulk_tag_add()
    }

    /// まとめて直す欄の、タグとそのタグが付いている記録の数。
    pub fn record_bulk_tag_count(self, tag: &str, count: usize) -> String {
        self.lang.record_bulk_tag_count(tag, count)
    }

    /// まとめて直す欄の、1件ずつ直すものの注記。
    pub fn record_bulk_note(self) -> &'static str {
        self.lang.record_bulk_note()
    }

    /// まとめて直せなかった帯で、何に失敗したかを言う文。
    pub fn record_bulk_save_failed(self, count: usize) -> String {
        self.lang.record_bulk_save_failed(count)
    }

    /// 自分の席がある記録が1件も無いときに、自分のデッキの欄に出す文。
    pub fn record_bulk_no_self_seat(self) -> &'static str {
        self.lang.record_bulk_no_self_seat()
    }

    /// 記録が1件も無いときの、一覧の所の文。
    pub fn records_empty(self) -> &'static str {
        self.lang.records_empty()
    }

    /// 記録を選んでいないときの、詳細の所の文。
    pub fn record_choose(self) -> &'static str {
        self.lang.record_choose()
    }

    /// 詳細の見出し。
    pub fn record_summary_heading(self) -> &'static str {
        self.lang.record_summary_heading()
    }

    /// 詳細の「記録」の欄の見出し。
    pub fn record_number_heading(self) -> &'static str {
        self.lang.record_number_heading()
    }

    /// 詳細とまとめて直す欄の「対戦日時」の見出し。
    pub fn record_played_heading(self) -> &'static str {
        self.lang.record_played_heading()
    }

    /// 詳細の記録の番号。
    pub fn record_number(self, id: &str) -> String {
        self.lang.record_number(id)
    }

    /// 名前の入力欄が空のときに出す文。
    pub fn record_name_placeholder(self) -> &'static str {
        self.lang.record_name_placeholder()
    }

    /// 席のプレイヤーを決めない選択肢。
    pub fn record_player_none(self) -> &'static str {
        self.lang.record_player_none()
    }

    /// 席のプレイヤーの、新しく名前を書く選択肢。
    pub fn record_player_new(self) -> &'static str {
        self.lang.record_player_new()
    }

    /// 新しく名前を書く入力欄が空のときに出す文。
    pub fn record_new_player_placeholder(self) -> &'static str {
        self.lang.record_new_player_placeholder()
    }

    /// 席のクラスに合うデッキが無いときに出す文。
    pub fn record_deck_none(self) -> &'static str {
        self.lang.record_deck_none()
    }

    /// デッキの版の欄の見出し。
    pub fn record_version(self) -> &'static str {
        self.lang.record_version()
    }

    /// デッキの版の選択肢の文。
    pub fn record_version_choice(self, number: u32) -> String {
        self.lang.record_version_choice(number)
    }

    /// 原文の名前を出すときに付ける印。
    pub fn record_unbound_hint(self, name: &str) -> String {
        self.lang.record_unbound_hint(name)
    }

    /// タグを足す入力欄が空のときに出す文。
    pub fn record_tag_add_placeholder(self) -> &'static str {
        self.lang.record_tag_add_placeholder()
    }

    /// タグを外すボタンの読み上げ。
    pub fn record_tag_remove(self, tag: &str) -> String {
        self.lang.record_tag_remove(tag)
    }

    /// 詳細の欄を保存できなかった帯で、何に失敗したかを言う文。
    pub fn record_detail_save_failed(self, title: &str) -> String {
        self.lang.record_detail_save_failed(title)
    }

    /// 詳細の選択肢を読めなかった帯で、何に失敗したかを言う文。
    pub fn record_choices_unreadable(self) -> &'static str {
        self.lang.record_choices_unreadable()
    }

    /// 詳細の上に出す、読むだけの事実（記録の番号・取り込んだ日時・対戦した日時・環境・結果・ターン数と手数・分岐）。
    pub fn record_facts(self, summary: &RecordSummary) -> Vec<(String, String)> {
        let unknown = || self.lang.unknown().to_string();
        vec![
            (
                self.lang.record_number_heading().to_string(),
                self.lang.record_number(&summary.id.to_string()),
            ),
            // 取り込んだ日時はどの記録にもあるので上に置く。
            (
                self.lang.record_added_heading().to_string(),
                self.time_text(&summary.added_at),
            ),
            (
                self.lang.record_played_heading().to_string(),
                summary
                    .played_at
                    .as_ref()
                    .map_or_else(unknown, |time| self.time_text(time)),
            ),
            (
                self.lang.record_environment().to_string(),
                summary
                    .environment()
                    .map_or_else(unknown, |environment| self.environment(environment)),
            ),
            (
                self.lang.record_result().to_string(),
                self.outcome(summary.outcome).to_string(),
            ),
            (
                self.lang.record_length_heading().to_string(),
                self.lang.record_length(summary.turns, summary.steps),
            ),
            (
                self.lang.record_branch_heading().to_string(),
                self.lang.record_branch(summary.branch).to_string(),
            ),
        ]
    }

    /// 一覧を読めなかった帯で、何に失敗したかを言う文。
    pub fn records_unreadable(self) -> &'static str {
        self.lang.records_unreadable()
    }

    /// 一覧をもう一度読むボタン。
    pub fn records_reload(self) -> &'static str {
        self.lang.records_reload()
    }

    /// 記録を開けなかった帯で、何に失敗したかを言う文。
    pub fn record_open_failed(self, title: &str) -> String {
        self.lang.record_open_failed(title)
    }

    /// 取り込めなかったファイルについて、何に失敗したかを言う文。
    pub fn import_file_failed(self, file_name: &str) -> String {
        self.lang.import_file_failed(file_name)
    }

    /// 利用者のDBを開けず、`.kamo` の取り込みを始められなかったときに、何に失敗したかを言う文。
    pub fn import_unavailable(self) -> &'static str {
        self.lang.import_unavailable()
    }

    /// 取り込めなかった理由。
    pub fn import_reason(self, error: &ImportError) -> String {
        match error {
            ImportError::NotFound => self.lang.import_not_found().to_string(),
            ImportError::NotKamo => self.lang.import_not_kamo().to_string(),
            ImportError::Unreadable(detail) => self.lang.import_unreadable(detail),
            ImportError::Invalid(detail) => self.lang.import_invalid(detail),
            ImportError::Save(detail) => self.lang.import_save_failed(detail),
        }
    }

    /// 取り込みの失敗が多すぎるときに、帯に並べきれなかった数を言う行。
    pub fn import_more(self, count: usize) -> String {
        self.lang.import_more(count)
    }

    /// 帯の1行の読み上げ。
    pub fn band_line(self, what: &str, why: &str) -> String {
        self.lang.band_line(what, why)
    }

    /// 帯の読み上げ。
    pub fn band_text(self, lines: &[String]) -> String {
        self.lang.band_text(lines)
    }

    /// 取り込みの結果。0の項目は出さない。
    pub fn import_status(self, records: usize, guesses: usize, existing: usize) -> String {
        self.lang.import_status(records, guesses, existing)
    }

    /// 帯の閉じるボタン。
    pub fn band_close(self) -> &'static str {
        self.lang.band_close()
    }

    /// 開始画面の seed の欄。
    pub fn seed(self) -> &'static str {
        self.lang.seed()
    }

    /// ステータスバーの seed。
    pub fn seed_value(self, seed: u64) -> String {
        self.lang.seed_value(seed)
    }

    /// 履歴の一覧のターンの印。
    pub fn turn_tag(self, turn: u32) -> String {
        self.lang.turn_tag(turn)
    }

    /// メニューの見出しとアクセスキー。
    pub fn menu_title(self, name: &str, key: char) -> String {
        self.lang.menu_title(name, key)
    }

    // --- 画面の枠 ---

    /// メニューバーの見出しとAltキーで使うアクセスキー。
    pub fn menu(self, menu: MenuName) -> (&'static str, char) {
        self.lang.menu(menu)
    }

    /// 画面の名前。
    pub fn screen_name(self, screen: ScreenName) -> &'static str {
        self.lang.screen_name(screen)
    }

    /// まだ作っていない画面の中身の代わりに出す文。
    pub fn screen_unavailable(self) -> &'static str {
        self.lang.screen_unavailable()
    }

    /// ウィンドウの題名。`detail` は画面が足す語（開いている記録の名前など）。
    pub fn window_title(self, screen: ScreenName, detail: Option<&str>) -> String {
        self.lang.window_title(screen, detail)
    }

    /// カードデータの環境。
    pub fn environment(self, environment: Environment) -> String {
        self.lang
            .environment(environment.card_set.number(), environment.revision)
    }

    // --- 対戦画面 ---

    /// 左のタブの見出し（`ids::play_tab` の番号の順）。欄が狭いので2行。
    pub fn tabs(self) -> [&'static str; 4] {
        self.lang.tabs()
    }

    /// メニューの「終了」。
    pub fn menu_quit(self) -> String {
        self.lang.menu_quit()
    }

    /// タブの閉じるボタンのラベル。
    pub fn tab_close(self) -> &'static str {
        self.lang.tab_close()
    }

    /// メニューの「選択を解除」。
    pub fn menu_cancel_selection(self) -> String {
        self.lang.menu_cancel_selection()
    }

    /// メニューの「この盤面から続ける」。
    pub fn menu_resume_from_here(self) -> String {
        self.lang.menu_resume_from_here()
    }

    /// メニューの「名前を変更」。キーの印は画面が描く。
    pub fn menu_rename(self) -> String {
        self.lang.menu_rename()
    }

    /// メニューの「バージョン情報」。
    pub fn menu_about(self) -> String {
        self.lang.menu_about()
    }

    /// 最小化ボタンの読み上げ名。
    pub fn window_minimize(self) -> &'static str {
        self.lang.window_minimize()
    }

    /// 最大化ボタンの読み上げ名。
    pub fn window_maximize(self) -> &'static str {
        self.lang.window_maximize()
    }

    /// 最大化したウィンドウを元の大きさに戻すボタンの読み上げ名。
    pub fn window_restore(self) -> &'static str {
        self.lang.window_restore()
    }

    /// ウィンドウを閉じるボタンの読み上げ名。
    pub fn window_close(self) -> &'static str {
        self.lang.window_close()
    }

    /// バージョン情報の通知。
    pub fn about(self, version: &str) -> String {
        self.lang.about(version)
    }

    /// ツールバーのボタンの説明。
    pub fn new_game(self) -> &'static str {
        self.lang.new_game()
    }

    /// 新しい対局のタブの名前。`number` はタブに付けた番号。
    pub fn new_game_tab_name(self, number: usize) -> String {
        self.lang.new_game_tab_name(number)
    }

    /// 名前の無い記録の呼び名。
    pub fn untitled(self) -> &'static str {
        self.lang.untitled()
    }

    /// 対局のタブのツールチップに出すデッキの組み合わせ。先攻と後攻のデッキ名、無ければクラス名。
    pub fn deck_matchup(self, [first, second]: &[DeckTitle; 2]) -> String {
        let name = |title: &DeckTitle| {
            title
                .name
                .clone()
                .or_else(|| title.class.map(|class| self.class_name(class).to_string()))
                .unwrap_or_else(|| self.lang.unknown().to_string())
        };
        self.lang.deck_versus(&name(first), &name(second))
    }

    /// タブを閉じる前の問い。`name` はタブの名前。
    pub fn prompt_close_tab(self, name: &str) -> String {
        self.lang.prompt_close_tab(name)
    }

    /// タブを閉じる前の問いの補足。
    pub fn prompt_close_tab_unsaved(self) -> &'static str {
        self.lang.prompt_close_tab_unsaved()
    }

    /// タブを閉じる前の確認の、保存して閉じるボタン。
    pub fn prompt_save_and_close(self) -> &'static str {
        self.lang.prompt_save_and_close()
    }

    /// タブを閉じる前の確認の、保存せずに閉じるボタン。
    pub fn prompt_close_without_saving(self) -> &'static str {
        self.lang.prompt_close_without_saving()
    }

    /// 確認のダイアログの、取り消すボタン。
    pub fn prompt_cancel(self) -> &'static str {
        self.lang.prompt_cancel()
    }

    /// ウィンドウを閉じる前の問い。
    pub fn prompt_quit(self) -> &'static str {
        self.lang.prompt_quit()
    }

    /// ウィンドウを閉じる前の問いの補足。`count` は保存していない対局の数。
    pub fn prompt_quit_unsaved(self, count: usize) -> String {
        self.lang.prompt_quit_unsaved(count)
    }

    /// ウィンドウを閉じる前の確認の、保存せずに終了するボタン。
    pub fn prompt_quit_without_saving(self) -> &'static str {
        self.lang.prompt_quit_without_saving()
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

    /// ステータスバーの相手のCPU。`name` は [`Self::agent_name`] の呼び名。
    pub fn opponent_agent(self, name: &str) -> String {
        self.lang.opponent_agent(name)
    }

    /// ステータスバーの手数。
    pub fn step_number(self, step: usize) -> String {
        self.lang.step_number(step)
    }

    /// 非公開情報を表示している間、ステータスバーに出す文。
    pub fn hidden_shown(self) -> &'static str {
        self.lang.hidden_shown()
    }

    /// 盤面の右の丸の文字。2行なら改行で分ける。
    pub fn disc(self, disc: DiscName) -> &'static str {
        self.lang.disc(disc)
    }

    /// エクストラPPのボタン。
    pub fn extra_pp_button(self) -> &'static str {
        self.lang.extra_pp_button()
    }

    /// 使ったエクストラPPがまた使えるまでのターン数。
    pub fn extra_pp_wait(self, turns: u32) -> String {
        self.lang.extra_pp_wait(turns)
    }

    /// リーダーの札：受けるダメージを0にする能力。
    pub fn leader_zero_shield(self) -> &'static str {
        self.lang.leader_zero_shield()
    }

    /// リーダーの札：受けるダメージの増加。重なった分は合計する。
    pub fn leader_damage_taken(self, amount: u8) -> String {
        self.lang.leader_damage_taken(amount)
    }

    /// デッキが0枚のとき、山の場所に出す最後のカードの名前。
    pub fn deck_bottom(self, victory: bool) -> &'static str {
        self.lang.deck_bottom(victory)
    }

    /// 印の種類の名前（土の印・証拠）。
    pub fn sigil(self, kind: Option<SigilKind>) -> &'static str {
        self.lang.sigil(self.sigil_name(kind))
    }

    /// `own` の席から見た勝敗。
    pub fn result(self, outcome: Outcome, own: Seat) -> &'static str {
        match outcome {
            Outcome::Win(seat) if seat == own => self.lang.record_self_win(),
            Outcome::Win(_) => self.lang.record_self_loss(),
            Outcome::Draw => self.lang.record_self_draw(),
        }
    }

    /// `own` の席から見た終局の理由。
    pub fn end_reason(self, reason: EndReason, outcome: Outcome, own: Seat) -> &'static str {
        let own_lost = outcome == Outcome::Win(own.other());
        match reason {
            EndReason::Leader => self.lang.leader_down(own_lost),
            EndReason::BothLeaders => self.lang.both_leaders_down(),
            EndReason::Reaper => self.lang.decked_out(own_lost),
            EndReason::Victory => self.lang.victory_card(),
        }
    }

    /// 盤面に出す数の名前。
    pub fn stat(self, row: StatRow) -> &'static str {
        self.lang.stat(row)
    }

    /// 一覧が空のときの文。
    pub fn no_cards(self) -> &'static str {
        self.lang.no_cards()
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

    /// カード名の右に表示する文字列。
    pub fn card_numbers(self, info: &CardInfo) -> String {
        self.lang.card_numbers(
            self.card_kind_name(info.kind),
            info.cost,
            info.atk,
            info.life,
        )
    }

    /// 別の形を表示する枠の見出し。
    pub fn alt_form_heading(self, form: AltForm, cost: u8) -> String {
        let form = match form {
            AltForm::Accelerate => AltFormName::Accelerate,
            AltForm::Crystallize => AltFormName::Crystallize,
        };
        self.lang.alt_form_heading(form, cost)
    }

    /// 進化後の文面で本体と共通の行に付ける読み上げ用の補足。
    pub fn line_also_in_body(self) -> &'static str {
        self.lang.line_also_in_body()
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

    /// 盤面で【モード】を選ぶときの見出し。
    pub fn mode_heading(self, count: usize, picked: usize) -> String {
        self.lang.mode_heading(count, picked)
    }

    /// 盤面の【アクト】と【融合】に共通のボタン。`action` は選んだカードで実行できる行動。
    pub fn card_action(self, action: Option<&CardAction>) -> String {
        action.map_or_else(
            || self.lang.card_action_idle().to_string(),
            |action| self.lang.card_action(action.cost),
        )
    }

    /// 盤面で【融合】の素材を選ぶときの見出し。
    pub fn fuse_heading(self) -> &'static str {
        self.lang.fuse_heading()
    }

    /// 盤面で選んだ素材を確定するボタン。
    pub fn fuse_decide(self) -> &'static str {
        self.lang.fuse_decide()
    }

    /// マリガンの枠に表示する席の名前。人が1人なら「自分」「相手」と呼ぶ。
    pub fn mulligan_own(self, own: bool) -> &'static str {
        self.lang.mulligan_own(own)
    }

    /// マリガンの枠のクラスと手番。`seat` が `None` ならクラスだけ。クラスが分からなければ手番だけ。
    pub fn mulligan_class_line(self, class: Option<Class>, seat: Option<Seat>) -> String {
        match class {
            Some(class) => self
                .lang
                .mulligan_class_line(self.class_key(class), seat.map(|seat| self.seat_name(seat))),
            None => seat.map_or_else(String::new, |seat| self.seat(seat).to_string()),
        }
    }

    pub fn mulligan_decided(self) -> &'static str {
        self.lang.mulligan_decided()
    }

    pub fn mulligan_please_choose(self) -> &'static str {
        self.lang.mulligan_please_choose()
    }

    pub fn mulligan_choosing(self) -> &'static str {
        self.lang.mulligan_choosing()
    }

    pub fn mulligan_next(self) -> &'static str {
        self.lang.mulligan_next()
    }

    pub fn mulligan_return_lane(self) -> &'static str {
        self.lang.mulligan_return_lane()
    }

    pub fn mulligan_keep_lane(self, decided: bool) -> &'static str {
        self.lang.mulligan_keep_lane(decided)
    }

    pub fn mulligan_hint(self) -> &'static str {
        self.lang.mulligan_hint()
    }

    /// 決めた席が戻した枚数。
    pub fn mulligan_returned(self, count: usize) -> String {
        self.lang.mulligan_returned(count)
    }

    /// マリガンを決めるボタン。
    pub fn mulligan_decide(self, count: usize) -> String {
        self.lang.mulligan_decide(count)
    }

    /// マリガン中のステータスバーの状態。
    pub fn mulligan_status(self) -> &'static str {
        self.lang.mulligan_status()
    }

    /// マリガン中のステータスバーの手番の行。
    pub fn mulligan_phase(self, seat: Seat) -> String {
        self.lang.mulligan_phase(self.seat_name(seat))
    }

    /// マリガン中に表示するデッキの一覧の見出し。
    pub fn mulligan_deck(self, title: &str) -> String {
        self.lang.mulligan_deck(title)
    }

    pub fn mulligan_deck_count(self, count: usize) -> String {
        self.lang.mulligan_deck_count(count)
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

    /// 見ている席 `viewer` から見て `seat` が自分か相手か。
    pub(crate) fn side(self, seat: Seat, viewer: Seat) -> SideName {
        if seat == viewer {
            SideName::Own
        } else {
            SideName::Opponent
        }
    }

    /// 文中でのキーワードの表記をつなげる。画面に札を出さないキーワードは除く。
    pub(crate) fn keyword_phrases(self, keywords: Keywords) -> String {
        KEYWORD_NAMES
            .iter()
            .filter(|(keyword, _)| keywords.contains(*keyword))
            .filter_map(|(_, name)| self.lang.keyword_phrase(*name))
            .collect()
    }

    /// 文中でのリーダーの印の表記。
    pub(crate) fn leader_marks_phrase(self, marks: LeaderMarks) -> String {
        let barrier = marks
            .contains(LeaderMarks::BARRIER)
            .then(|| self.keyword_phrases(Keywords::BARRIER));
        self.lang.leader_marks_phrase(
            barrier.as_deref(),
            marks.contains(LeaderMarks::DAMAGE_CAP_0),
        )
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
