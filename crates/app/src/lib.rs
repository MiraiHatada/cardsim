//! 画面に渡す盤面・履歴・操作の情報。
//!
//! ビューアは渡されたデータを描画して操作された場所やボタンを返す。
//! このクレートが提供する型は次のとおり。
//!
//! | 型                | 役割                                         |
//! | ----------------- | -------------------------------------------- |
//! | [`Session`]       | 対局の履歴・再生位置・記録の作成             |
//! | [`Match`]         | 対局の進行（開始・再開・CPUの手番）          |
//! | [`BoardView`]     | 盤面に表示するカード・数値・画像のキー       |
//! | [`Interaction`]   | 操作に対応する合法手と強調箇所               |
//! | [`TimelineView`]  | 履歴のログと選択した手の `think` 候補        |
//! | [`MomentView`]    | 1手の中の経過の出来事と直後の盤面            |
//! | [`GrantView`]     | 場の個体に付いた変化の1件                    |
//! | [`RecordLibrary`] | 保存した対局記録の見出し一覧                 |
//! | [`Cards`]         | カードデータの保持と表示・操作用の情報の構築 |
//! | [`Labels`]        | 画面に出す固定の文言とその言語               |
//! | [`Settings`]      | 画面の設定（[`Theme`]・[`Locale`]・記録の一覧の列の幅）とデータのルートの読み書き |
//! | [`NewGame`]       | 対局の始め方（次の対局に引き継ぐ設定）       |
//! | [`DeckView`]      | デッキを画面に出す形と、対局に使えるかの判定 |
//! | [`DeckDraft`]     | 編集中のデッキ（増減・元に戻す・判定・保存） |
//! | [`DeckCardFilter`] | 編集のページのカードを探す条件              |
//! | [`DeckSummary`]   | デッキ一覧の1行と絞り込み                    |
//! | [`MulliganView`]  | 公開範囲に応じたマリガンの表示内容           |
//! | [`DataDirs`]      | 利用者のデータディレクトリ（`fetched/`・`cache/`・`user/`） |
//! | [`UserStore`]     | 利用者のDB（`cardsim-store` の型を出し直す。デッキと記録の表） |
//! | [`EyePort`]       | 目を起こし、握手を確かめ、読んだ1件を渡し、止める |
//! | [`Job`]           | 子のプロセスを、閉じたら止まる箱に入れる |
//! | [`SolveJob`]      | 別のスレッドで局面を解く仕事                 |
//! | [`SolveHandle`]   | 解く仕事を止め、進み具合を読む取っ手         |
//!
//! `cardsim-app` はGUIフレームワークに依存しない。
//! 画像のキャッシュ・ズーム・ホバーなどの表示状態はGUIが管理する。

mod archetype;
mod board;
mod cards;
mod counts;
mod cue;
mod deck;
mod deck_draft;
mod deck_edit;
mod deck_list;
mod deck_search;
mod deck_view;
mod evolved;
mod eye_config;
mod grants;
mod interaction;
pub mod labels;
mod library;
mod r#match;
mod moments;
mod mulligan;
mod new_game;
mod notice;
mod opponent;
mod record_choices;
mod record_edit;
mod record_filter;
mod rehash;
mod replay;
mod rows;
mod session;
mod settings;
mod solving;
mod theme;
mod timeline;
mod win_rate;

pub use archetype::{
    ArchetypeAttribute, ArchetypeChoice, ArchetypeInfo, ArchetypeRef, ArchetypeTag,
    ArchetypeVariant, BuiltinArchetype, BuiltinArchetypes, DeckArchetypeCandidate,
    DeckArchetypeEdit, DeckArchetypeScope, SeatArchetypeEdit, SeatArchetypeSource,
    SeatArchetypeView, VariantChoice, builtin_archetypes, builtin_core_slots,
    deck_archetype_candidates, delete_archetype, delete_archetype_variant, insert_archetype,
    insert_archetype_variant, list_archetypes, merge_archetype_variants, merge_archetypes,
    rename_archetype_variant, set_archetype_attributes, set_archetype_name, set_deck_archetype,
};
pub use board::{
    AltForm, AltFormInfo, BoardCardView, BoardStats, BoardView, CardInfo, ChoiceView, CrestKey,
    CrestView, ExtraPp, FaceView, FaithView, HandCardView, HandStats, HandView, ListedCardView,
    PhaseView, PlayedCardView, PlayingCard, SeatView, Visibility,
};
pub use cards::{Cards, CardsError, CatalogOpening, OpenedRecord, RecordDataError};
pub use cardsim_describe::{describe_action, describe_candidate, describe_step};
pub use counts::{CountKind, CountRow, NamedEntered, SeatDetail, XForm, seat_details};
pub use cue::{ActionCue, action_cues};
pub use deck::{
    deck_created_card_set, deck_created_environment, deck_player, export_deck, import_deck,
    save_deck,
};
pub use deck_draft::{AddRefusal, DeckDraft, DeckSaveError};
pub use deck_edit::{
    add_deck_tag, duplicate_deck, remove_deck_tag, rename_deck, restore_decks, set_deck_memo,
    trash_decks,
};
pub use deck_list::{DeckFilter, DeckSummary, DeckTagCount, deck_summaries, deck_tag_choices};
pub use deck_search::{CostStep, DeckCardFilter, FoundCard};
pub use deck_view::{
    COST_BUCKETS, DECK_FACES, DeckJudgment, DeckLastUse, DeckReason, DeckUsed, DeckView,
    DeckViewRow, deck_last_uses, deck_used,
};
pub use evolved::{EvolvedLine, evolved_lines};
pub use eye_config::eye_config;
pub use grants::{GrantEffect, GrantSource, GrantView, unit_grants};
pub use interaction::{
    ActionEntry, Button, CardAction, FusionMaterial, FusionPrompt, Interaction, ModeOption,
    ModePrompt, Place, Zone,
};
pub use labels::{CARD_BACK, DiscName, Labels, MenuName, RecordCell, ScreenName, StatRow};
pub use library::{
    ExportFailure, ExportReport, ImportError, ImportFailure, ImportReport, Imported, PlayerName,
    RecordLibrary, RecordOutcome, RecordPlayer, RecordSummary, export_file_name, export_record,
    export_record_replacing, export_records, import_kamo, import_kamo_files, open_record,
};
pub use r#match::{AgentJob, AgentOutcome, DeckTitle, Match, RenameOutcome};
pub use moments::{EndReason, MomentEvent, MomentView, end_reason};
pub use mulligan::{
    DeckRow, MulliganChoice, MulliganExchange, MulliganSeat, MulliganState, MulliganView,
};
pub use new_game::{GameForm, NewGame, Seating, TurnOrder};
pub use notice::{DeckRejection, Notice, RecordProblem};
pub use opponent::AgentKind;
pub use record_choices::{
    ArchetypeCandidate, DeckChoice, DeckVersionChoice, PlayerChoice, RecordChoices, SeatChoices,
    bulk_deck_choices, bulk_opponent_archetype_choices, record_choices,
};
pub use record_edit::{
    BulkEdit, BulkSummary, BulkTag, RecordEdit, SeatPlayer, bulk_summary, delete_record,
    edit_record, edit_records, empty_trash, restore_records,
};
pub use record_filter::{
    FilterArchetype, FilterAttribute, FilterCardSet, FilterDeck, FilterPeriod, FilterPlayer,
    FilterSeatArchetypes, FilterTag, FilterVariant, PlayerFilter, RecordFilter,
    RecordFilterChoices, SelfOutcome, TagFilter,
};
pub use rehash::{RehashError, RehashStop, RehashedRecord, rehash_record, rehash_record_file};
pub use replay::{Chosen, Declaration, MoveList, MoveOrigin, MoveSpan, ReplayMove};
pub use rows::LogPart;
pub use session::{
    CandidateRecord, GameSetup, RecordError, Resume, Session, Step, ThinkRecord, think_record,
};
pub use settings::Settings;
pub use solving::{
    Shortness, SolveAnswer, SolveHandle, SolveJob, SolveOutcome, SolveRefusal, Standpoint,
};
pub use theme::Theme;
pub use timeline::{
    LogSection, LogView, MomentAt, ThoughtCandidateView, ThoughtView, TimelineEntry, TimelineView,
};
pub use win_rate::{
    WinRateAxis, WinRateAxisValue, WinRateCondition, WinRateCounts, WinRateExcluded, WinRateReport,
    WinRateRow, WinRateValue, count_win_rates, deck_win_rate_condition,
};

// 記録とデッキのファイルの読み書きと、記録のファイル名に使う時刻（`cardsim-files`）。
// 画面はこの crate だけを読み、定義の crate を直に読まない。
pub use cardsim_files::{
    RecordFileError, deck_display_name, file_stamp, list_decks, load_deck, read_file, replace_file,
    write_file,
};

// 画面が `cardsim-eye-port` に直接依存せずに済むよう、目のプロセスを起こして見張るAPIを出し直す。
pub use cardsim_eye_port::{Eye, EyeConfig, EyeError, EyePort, EyeUpdate, Job, StopReason};

// 目とappの1行の契約（`cardsim-nerve`）。画面はこの crate だけを読み、契約の crate を直に読まない。
// `EyePort`・`Eye`・`EyeUpdate` の公開の型に現れるものを含め、契約の型と版の定数を出し直す。
pub use cardsim_nerve::{
    AbilityBadge, Artifact, Board, BoardCard, BoardKind, Colour, Command, CommandLine, Envelope,
    ErrorMessage, Event, ExtraPpState, EyeLine, Hand, HandCard, HandLayout, Handshake, Heartbeat,
    Hud, LineError, Overlay, PROTOCOL_VERSION, Reading, Scene, SceneState, SessionMode, Side,
    Status, Tone, TurnButton, TurnClue, Unidentified,
};

// 利用者のデータディレクトリのAPI（`cardsim-files`）と、画面の言語（`cardsim-locale`）・取得物の言語（`cardsim-data`）。
// 画面はこの crate だけを読み、定義の crate を直に読まない。
pub use cardsim_data::{CardQuery, DataLang};
pub use cardsim_files::DataDirs;
pub use cardsim_locale::{Locale, SeatName};

// 利用者のDB（SQLite）。定義は `cardsim-store` にあり、画面はこの crate を通して使う。
pub use cardsim_store::{
    ArchetypeId, ArchetypeSource, DeckArchetype, DeckId, DeckSave, DeckVersion, DeckVersionId,
    DeckVersionLink, DeckVersionNumber, GuessId, LocalTime, MatchKind, NewDeck, Player, PlayerId,
    RecordEntry, RecordId, RecordSeat, SeatArchetype, StoreRead, StoreWrite, StoredArchetype,
    StoredArchetypeVariant, StoredDeck, StoredGuess, StoredRecord, UserStore, VariantId,
};

// 画面が対局を始めるのに要る記録の見出しの型（席を誰がプレイするか、デッキ名とクラス）。
// 画面が `cardsim-record` に依存せずに始められるように。
pub use cardsim_record::{AgentRecord, DeckRecord, PlayerRecord};

// 対局の前に持ち込む値（弾・環境・形式・禁止と制限の一覧の連番・組んだデッキ）。
// 画面はこの crate だけを読み、定義の crate を直に読まない。
pub use cardsim_core::CardSet;
pub use cardsim_loadout::{
    CoreSlot, CoreSlotCard, CoreSlotSection, CoreSlots, DeckList, Environment, Format, FormatKind,
    FormatWord, LimitId,
};

// デッキの検査と、デッキから決まる遊ぶ形式（`cardsim-deckcheck`）。
// 画面はこの crate だけを読み、定義の crate を直に読まない。
pub use cardsim_deckcheck::{
    CardDefinitionError, DECK_SIZE, DeckProblem, FormatWordMismatch, MAX_COPIES,
    card_definition_ids, check_deck, check_deck_in, choose_format, is_only_incomplete,
    play_format_of, unscripted_cards,
};

// 取得したデータとカードIDテーブルの食い違い（`cardsim-drift`）。
// 画面はこの crate だけを読み、定義の crate を直に読まない。
pub use cardsim_drift::{
    CardDrift, CardField, DataDrift, DriftAnswer, DriftDirection, FieldDrift, FieldValue,
    PrintingDifference, PrintingDrift, TextDrift, data_drift,
};

// 画面が `cardsim-solve` に直接依存せずに済むよう、`SolveJob` の公開APIで使う型を再公開する。
pub use cardsim_solve::{Branch, Goal, Next, Node, NodeId, Plan, STACK_BYTES, SolveError};

// 画面が使う最新の形式だけを出し直す。ほかの版の問いは `cardsim-cards` を直に読む。
pub use cardsim_cards::newest_format;
// 編集中のデッキが返す、組んだときからの差。
pub use cardsim_cards::ChangedCard;

// デッキのファイルの型と、その書き手・読み手。記録の区画と同じ型を使う。
pub use cardsim_kamo::{
    Annotated, Annotations, CardEntry, DeckBody, DeckFile, Generated, Hash, SeatClass, class_name,
    parse_deck, write_deck,
};

// 上のビューが持つ core の型。画面はこのクレートだけに依存し、`Game` に触れない。
pub use cardsim_core::{
    Action, AttackTarget, CardId, CardKind, Class, Evolution, InstanceId, KeywordChange, Keywords,
    LeaderMarkChange, Outcome, RandomValue, Rarity, Seat, Stage, StageKind, StatsChange, Tribes,
};

// 記録の種類（再現できる記録と観測の記録）。記録の文法の型なので、記録の側から再エクスポートする。
pub use cardsim_kamo::RecordKind;

// マリガンの交換の欄の長さ。画面が `cardsim-core` に依存せずに欄の型を書けるように。
pub use cardsim_core::state::OPENING_HAND;

// `DeckOut` で引いたカードの型。
pub use cardsim_core::state::DeckBottom;
