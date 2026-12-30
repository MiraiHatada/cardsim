//! 画面に渡すカードデータと、そこから作るビュー。
//!
//! 画面は [`Cards`] と [`Session`](crate::Session) を持つ。
//! [`Cards::board`]・[`Cards::interaction`]・[`Cards::timeline`]・[`Cards::moments`] から表示や操作の情報を得る。
//! カードデータや `Game` の中身を画面から直接読み取ることはない。

use std::collections::BTreeSet;
use std::path::Path;

use cardsim_cards::{
    CardIdTable, DbError, Limit, TextFingerprints, card_db_at, check_environment, last_serial,
    legal_cards, newest_environment, newest_format,
};
use cardsim_core::{Action, CardDb, CardId, CardSet, InstanceId, Pick, Seat};
use cardsim_data::{CardCatalog, CardQuery};
use cardsim_deckcheck::{CardRules, DeckProblem, card_definition_ids, check_deck_in, limit_caps};
use cardsim_drift::{DataDrift, data_drift};
use cardsim_kamo::{DeckFile, Record};
use cardsim_loadout::{Environment, Format, FormatWord, LimitId};
use cardsim_record::PlayerRecord;

use crate::board::{
    BoardView, ListedCardView, PlayedCardView, PlayingCard, Visibility, played_cards, playing_card,
};
use crate::counts::{SeatDetail, seat_details};
use crate::cue::{ActionCue, action_cues};
use crate::deck::deck_player;
use crate::grants::{GrantView, unit_grants};
use crate::interaction::{CardAction, FusionMaterial, FusionPrompt, Interaction, Zone};
use crate::labels::Labels;
use crate::moments::MomentView;
use crate::mulligan::{DeckRow, MulliganView, mulligan_view, remaining_deck};
use crate::notice::DeckRejection;
use crate::session::{GameSetup, Session};
use crate::timeline::{LogView, TimelineView};

/// スクリプトを組み込んだゲーム用データベースとカードのカタログ。
/// ゲームの数値・クラス・種類・タイプと環境はビルドのカードIDテーブルから、名前・文面・画像はカタログから読む。
#[derive(Clone, Debug)]
pub struct Cards {
    db: CardDb,
    catalog: CardCatalog,
    /// ビルドのカードIDテーブル。環境・合法カード・印刷の対応を決める。
    table: CardIdTable,
    /// ビルドが埋め込んだ文面のフィンガープリントの表。`data_drift` が文面を比べる。
    texts: TextFingerprints,
    /// 遊ぶ形式。このデータで対局・検査に使う形式。
    format: Format,
    /// このデータでデッキに入れられるカード。`format` から求める。
    legal: BTreeSet<CardId>,
    /// 禁止・制限の一覧 [rule:deck.unlimited]。製品ではビルドに含まれる一覧を使う。
    limits: &'static [Limit],
}

impl Default for Cards {
    /// カードデータを読み込んでいない `Cards`。
    fn default() -> Self {
        Self {
            db: CardDb::default(),
            catalog: CardCatalog::default(),
            table: CardIdTable::default(),
            texts: TextFingerprints::default(),
            format: Format::rotation(Environment::new(0, 0)),
            legal: BTreeSet::new(),
            limits: &[],
        }
    }
}

/// 目録をどう開いたか。画面が作り直しと警告を出すために使う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogOpening {
    /// 目録の `.bin` を使わずに取得物から作り直したなら、その理由。
    pub rebuilt: Option<String>,
    /// 作り直した目録を `.bin` に書けなかったときの警告。
    pub cache_warning: Option<String>,
}

/// カードデータの版を選べない理由。目録に名前があれば、その名前を添える。
#[derive(Debug)]
pub struct CardsError {
    /// 版を選べない理由。
    error: DbError,
    /// 目録から引いたカード名。
    name: Option<String>,
}

impl CardsError {
    /// `error` に、目録から引いたカード名を添える。
    fn new(error: DbError, catalog: &CardCatalog) -> Self {
        let name = match &error {
            DbError::Environment(error) => error
                .card()
                .and_then(|id| catalog.get(id))
                .map(|meta| meta.def.name.clone()),
            DbError::NoSuchEnvironment(_) | DbError::UnknownLimits { .. } => None,
        };
        Self { error, name }
    }
}

impl std::fmt::Display for CardsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error)?;
        if let Some(name) = &self.name {
            write!(f, " ({name})")?;
        }
        Ok(())
    }
}

impl std::error::Error for CardsError {}

/// 記録を開くために選んだカードデータと、その記録。
#[derive(Debug)]
pub struct OpenedRecord {
    /// 記録の環境に合わせたカードデータ。
    pub cards: Cards,
    /// 読み込んだ記録。
    pub record: Record,
    /// カードIDテーブルの最新より古い環境まで巻き戻したとき、その環境。
    pub rolled_back: Option<Environment>,
}

/// 記録の環境に合うカードデータを選べない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordDataError {
    /// 記録の環境がカードIDテーブルの最新より新しい。
    Newer { recorded: Format, data: Environment },
    /// 記録の環境がカードIDテーブルに無い。
    UnknownEnvironment { recorded: Format, data: Environment },
    /// 記録のリビジョンがカードIDテーブルに無い。
    UnknownRevision { recorded: Format, data: Environment },
    /// 記録のアンリミテッドの一覧の連番がビルドより新しい。
    UnknownLimits { recorded: Format, newest: LimitId },
    /// 記録のリビジョンまで巻き戻せない。
    Rollback {
        recorded: Environment,
        reason: String,
    },
}

impl std::fmt::Display for RecordDataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Newer { recorded, data } => write!(
                f,
                "the record was played in environment {}.{}, newer than the card data (environment {}.{})",
                recorded.environment.card_set.number(),
                recorded.environment.revision,
                data.card_set.number(),
                data.revision
            ),
            Self::UnknownEnvironment { recorded, data } => write!(
                f,
                "the record was played in environment {}.{} but the card data has card sets 1..={}",
                recorded.environment.card_set.number(),
                recorded.environment.revision,
                data.card_set.number()
            ),
            // 上限は記録の弾の最大のリビジョン。カードIDテーブルの最新の弾のリビジョンではない。
            Self::UnknownRevision { recorded, .. } => write!(
                f,
                "the record was played in environment {}.{} but card set {} of the card data has revisions 0..={}",
                recorded.environment.card_set.number(),
                recorded.environment.revision,
                recorded.environment.card_set.number(),
                last_serial(recorded.environment.card_set)
            ),
            Self::UnknownLimits { recorded, newest } => write!(
                f,
                "the record was played with limits list {} but this build has lists 0..={newest}",
                recorded.limits().map_or(0, |limits| limits.serial)
            ),
            Self::Rollback { recorded, reason } => write!(
                f,
                "the card data cannot be rolled back to environment {}.{}: {reason}",
                recorded.card_set.number(),
                recorded.revision
            ),
        }
    }
}

impl std::error::Error for RecordDataError {}

impl Cards {
    /// 取得物 `cards_json` の目録を `cache_dir` の `.bin` から開き（無いか古ければ作り直す）、登録済みスクリプトを組み込む。
    /// `environment` は [`Cards::from_catalog`] と同じ。
    pub fn open(
        cards_json: &Path,
        cache_dir: &Path,
        environment: Option<Environment>,
    ) -> Result<(Self, CatalogOpening), String> {
        let opened = cardsim_files::open_catalog(cards_json, cache_dir)
            .map_err(|error| format!("failed to load the card data: {cards_json:?}\n{error}"))?;
        let cards = Self::from_catalog(opened.catalog, environment).map_err(|error| {
            format!("failed to build the card database: {cards_json:?}\n{error}")
        })?;
        let opening = CatalogOpening {
            rebuilt: opened.rebuilt.map(|reason| reason.to_string()),
            cache_warning: opened.cache_warning,
        };
        Ok((cards, opening))
    }

    /// カタログからゲーム用データベースを作り、登録済みスクリプトを組み込む。
    /// 数値・クラス・種類・タイプはビルドのカードIDテーブルから、名前はカタログから入れる。
    ///
    /// `Some(environment)` はゲーム用データベースを指定した環境まで巻き戻し、その環境のローテーションを遊ぶ形式にする。
    /// `None` は登録済みスクリプトをそのまま使い、カードIDテーブルの最新のローテーションを遊ぶ形式にする。
    /// 存在しない環境や旧版のスクリプトが無い場合はエラーにする。
    pub fn from_catalog(
        catalog: CardCatalog,
        environment: Option<Environment>,
    ) -> Result<Self, CardsError> {
        Self::from_catalog_and_tables(
            catalog,
            environment,
            cardsim_cards::card_id_table(),
            cardsim_cards::text_fingerprints(),
        )
    }

    /// 読み込んだカードIDテーブルと文面のフィンガープリントの表から作る。
    fn from_catalog_and_tables(
        catalog: CardCatalog,
        environment: Option<Environment>,
        table: CardIdTable,
        texts: TextFingerprints,
    ) -> Result<Self, CardsError> {
        let newest = newest_environment(&table);
        let environment = environment.unwrap_or(newest);
        let mut db = card_db_at((environment != newest).then_some(environment), &table)
            .map_err(|error| CardsError::new(error, &catalog))?;
        catalog.overlay(&mut db);
        let format = Format::rotation(environment);
        let legal = legal_cards(format, &table);
        Ok(Self {
            db,
            catalog,
            table,
            texts,
            format,
            legal,
            limits: cardsim_cards::LIMITS,
        })
    }

    /// このデータの遊ぶ形式を `format` に選び直す。
    ///
    /// 環境が今のデータと同じなら `CardDb` を作り直さず、形式と合法の集合だけを替える。
    /// 違えば [`cardsim_cards::undo`] のパッチを戻して作り直す。
    /// カタログは読み直さない。
    /// カードIDテーブルに無い環境、`PATCHES` に無いリビジョン、`LIMITS` に無い一覧の連番、戻すのに要る古いスクリプトが無いときはエラーにする。
    /// 近い版に丸めない。
    pub fn for_format(self, format: Format) -> Result<Self, CardsError> {
        let (db, legal) = self
            .data_for(format)
            .map_err(|error| CardsError::new(error, &self.catalog))?;
        Ok(self.with_data(format, db, legal))
    }

    /// 形式と合法カードを差し替えた `Cards`。
    /// `db` があれば `CardDb` も差し替える。
    fn with_data(self, format: Format, db: Option<CardDb>, legal: BTreeSet<CardId>) -> Self {
        let mut cards = self;
        if let Some(db) = db {
            cards.db = db;
        }
        cards.format = format;
        cards.legal = legal;
        cards
    }

    /// `format` の版の `CardDb` と合法カード。
    /// 環境が今のデータと同じなら `CardDb` は作らない。
    pub(crate) fn data_for(
        &self,
        format: Format,
    ) -> Result<(Option<CardDb>, BTreeSet<CardId>), DbError> {
        let environment = format.environment;
        check_environment(environment, &self.table).map_err(DbError::NoSuchEnvironment)?;
        if let Some(serial) = format.limits()
            && cardsim_cards::caps(self.limits, serial).is_none()
        {
            return Err(DbError::UnknownLimits {
                serial,
                newest: cardsim_cards::newest_serial(self.limits),
            });
        }
        let legal = legal_cards(format, &self.table);
        if self.data_environment() == environment {
            return Ok((None, legal));
        }
        let newest = newest_environment(&self.table);
        let at = (environment != newest).then_some(environment);
        let mut db = card_db_at(at, &self.table)?;
        self.catalog.overlay(&mut db);
        Ok((Some(db), legal))
    }

    /// このデータを記録の形式に合わせて選び直す。
    ///
    /// 記録の形式（語・環境・一覧の連番）を、[`Cards::for_format`] と同じ手順で遊ぶ形式に選ぶ。
    /// 環境がカードIDテーブルの最新と同じなら巻き戻さない。
    /// カタログは読み直さない。
    /// カードIDテーブルの最新より新しい記録、カードIDテーブルに無い環境、`PATCHES` に無いリビジョン、`LIMITS` に無い一覧の連番はエラーにする。
    /// 戻すのに要る古いスクリプトが無い記録もエラーにする。
    pub fn for_record(self, record: &Record) -> Result<Self, RecordDataError> {
        let recorded = record.format.value;
        let recorded_environment = recorded.environment;
        let newest = newest_environment(&self.table);
        if recorded_environment.card_set.number() > newest.card_set.number() {
            return Err(RecordDataError::Newer {
                recorded,
                data: newest,
            });
        }
        if recorded_environment.card_set.number() == 0
            || self
                .table
                .card_set(recorded_environment.card_set.number())
                .is_empty()
        {
            return Err(RecordDataError::UnknownEnvironment {
                recorded,
                data: newest,
            });
        }
        if recorded_environment.revision > last_serial(recorded_environment.card_set) {
            return Err(RecordDataError::UnknownRevision {
                recorded,
                data: newest,
            });
        }
        match self.data_for(recorded) {
            Ok((db, legal)) => Ok(self.with_data(recorded, db, legal)),
            Err(DbError::UnknownLimits { newest, .. }) => {
                Err(RecordDataError::UnknownLimits { recorded, newest })
            }
            Err(error) => Err(RecordDataError::Rollback {
                recorded: recorded_environment,
                reason: CardsError::new(error, &self.catalog).to_string(),
            }),
        }
    }

    /// `.kamo` の記録を `path` から読み、その記録の環境に合うデータを選ぶ。
    ///
    /// 記録の環境に合うデータを選べないときは、再生しない。
    pub fn for_record_file(self, path: &Path) -> Result<OpenedRecord, String> {
        let record = cardsim_files::read_file(path).map_err(|error| error.to_string())?;
        self.opened(record)
    }

    /// `.kamo` の原文を読み、その記録の環境に合うデータを選ぶ。
    ///
    /// 記録の環境に合うデータを選べないときは、再生しない。
    pub fn for_record_text(self, text: &str) -> Result<OpenedRecord, String> {
        let record = cardsim_kamo::parse_record(text).map_err(|error| error.to_string())?;
        self.opened(record)
    }

    /// 読んだ記録に合わせてカードデータを選ぶ。
    fn opened(self, record: Record) -> Result<OpenedRecord, String> {
        let cards = self
            .for_record(&record)
            .map_err(|error| error.to_string())?;
        let newest = newest_environment(&cards.table);
        let current = cards.data_environment();
        let rolled_back = (current != newest).then_some(current);
        Ok(OpenedRecord {
            cards,
            record,
            rolled_back,
        })
    }

    /// カードIDテーブルとスクリプトから作る `Cards`。取得したデータを読まない。
    ///
    /// 名前は `card-<id>`、文面は空。
    /// `Some(environment)` はカードIDテーブルの最新からその環境まで巻き戻し、その環境のローテーションを遊ぶ形式にする。
    /// `None` はカードIDテーブルの最新のローテーションを遊ぶ形式にする。
    pub fn from_table(environment: Option<Environment>) -> Result<Self, CardsError> {
        Self::from_catalog_and_tables(
            CardCatalog::default(),
            environment,
            cardsim_cards::card_id_table(),
            cardsim_cards::text_fingerprints(),
        )
    }

    /// 組み立て済みの `db` と `catalog`、その `table` から作る。
    /// スクリプトは組み込まない。
    /// 遊ぶ形式はカードIDテーブルの最新のローテーションで、合法カードはそこから求める。
    /// 文面のフィンガープリントの表は受け取らないので、ここで一度だけ読む。
    pub fn from_parts(db: CardDb, catalog: CardCatalog, table: CardIdTable) -> Self {
        let format = newest_format(FormatWord::Rotation, &table);
        let legal = legal_cards(format, &table);
        Self {
            db,
            catalog,
            table,
            texts: cardsim_cards::text_fingerprints(),
            format,
            legal,
            limits: cardsim_cards::LIMITS,
        }
    }

    /// 禁止・制限の一覧を差し替える。アンリミテッドの形式を選ぶときは、差し替えた一覧の連番を指定する。
    ///
    /// 今の形式の連番が `limits` に無ければパニックする。
    #[must_use]
    pub fn with_limits(mut self, limits: &'static [Limit]) -> Self {
        assert!(
            limit_caps(self.format, limits).is_ok(),
            "the limits list must hold the serial of the chosen format"
        );
        self.limits = limits;
        self
    }

    /// このデータの禁止・制限の一覧。
    pub fn limits(&self) -> &'static [Limit] {
        self.limits
    }

    /// この形式でカードを使えるか、何枚まで入れられるかの判定に使うデータ [rule:deck.size] [rule:deck.unlimited]。
    pub(crate) fn card_rules(&self) -> CardRules<'_> {
        CardRules {
            db: &self.db,
            table: &self.table,
            legal: &self.legal,
            caps: limit_caps(self.format, self.limits)
                .expect("the limits list holds the serial of the chosen format"),
        }
    }

    pub fn db(&self) -> &CardDb {
        &self.db
    }

    pub fn catalog(&self) -> &CardCatalog {
        &self.catalog
    }

    /// 取得した目録とカードIDテーブルの食い違いを、カードごとに返す。
    /// ゲームの振る舞いは変えない。
    /// 文面は、作るときに一度だけ読んだ文面のフィンガープリントの表と比べる。
    /// 比べた結果は置かない。
    pub fn data_drift(&self) -> DataDrift {
        data_drift(&self.catalog, &self.table, &self.texts)
    }

    /// ビルドのカードIDテーブル。環境・合法カード・印刷の対応を決める。
    pub fn table(&self) -> &CardIdTable {
        &self.table
    }

    /// 読み込んだデータの遊ぶ形式。対局する形式でもある。
    pub fn format(&self) -> Format {
        self.format
    }

    /// このカードデータの弾。遊ぶ形式の環境の弾。
    pub fn card_set(&self) -> CardSet {
        self.format.environment.card_set
    }

    /// このカードデータの環境。遊ぶ形式の環境。
    pub fn data_environment(&self) -> Environment {
        self.format.environment
    }

    /// このデータでデッキに入れられるカード。
    /// `Cards::default()` のようにデータを読み込んでいない場合は空。
    pub fn legal_cards(&self) -> &BTreeSet<CardId> {
        &self.legal
    }

    /// このデータの目録から、`query` に適合するカードを検索する。
    /// 遊ぶ環境で使えるかの条件は、このデータの [`Cards::legal_cards`] で上書きする（`query.legal` は使わない）。
    /// 並びは [`CardCatalog::search`] と同じ。
    pub fn search_cards(&self, mut query: CardQuery) -> Vec<CardId> {
        query.legal = Some(self.legal.clone());
        self.catalog.search(&self.db, &query)
    }

    /// このデータで新しい対局の設定を作る。
    pub fn setup(
        &self,
        seed: u64,
        decks: [Vec<CardId>; 2],
        players: [PlayerRecord; 2],
    ) -> GameSetup {
        GameSetup::new(seed, decks, players)
    }

    /// 先攻・後攻のデッキと各プレイヤーの `AgentRecord::kind`（`"human"` など）から対局の設定を作る。
    /// デッキにはカード定義IDを使う。
    /// 印刷IDが含まれていればエラーにする。
    /// 組の2つ目は表示に使うデッキ名（取り込みで確定した名前か [`crate::deck_display_name`]）。
    pub fn deck_setup(
        &self,
        seed: u64,
        decks: [(&DeckFile, &str); 2],
        agents: [&str; 2],
    ) -> Result<GameSetup, String> {
        let names = [decks[0].1, decks[1].1];
        let first = decks[0].0.deck_list();
        let second = decks[1].0.deck_list();
        let ids = [
            card_definition_ids(&first, &self.table)
                .map_err(|error| format!("deck \"{}\": {error}", names[0]))?,
            card_definition_ids(&second, &self.table)
                .map_err(|error| format!("deck \"{}\": {error}", names[1]))?,
        ];
        let players = [
            deck_player(decks[0].0, agents[0]),
            deck_player(decks[1].0, agents[1]),
        ];
        Ok(self.setup(seed, ids, players))
    }

    /// 選んだデッキがこのデータの遊ぶ形式で使えるかを確かめ、問題をすべて返す [rule:deck.size] [rule:deck.rotation]。
    /// 検査は対局の形式（[`Cards::game_format`]）で行う。
    /// デッキの `format` の行が別の環境を指していても、`format` は検査に使わない。
    /// 組の2つ目は表示に使うデッキ名（取り込みで確定した名前か [`crate::deck_display_name`]）。
    pub fn deck_rejections(&self, decks: [(&DeckFile, &str); 2]) -> Vec<DeckRejection> {
        let mut problems = Vec::new();
        let format = self.game_format();
        for (file, name) in decks {
            let deck = file.deck_list();
            let Err(found) = check_deck_in(&deck, &self.db, &self.table, format, self.limits)
            else {
                continue;
            };
            problems.extend(found.into_iter().map(|problem| DeckRejection {
                deck: name.to_string(),
                card_name: match &problem {
                    DeckProblem::TooManyCopies { card, .. } => {
                        self.catalog.get(*card).map(|meta| meta.def.name.clone())
                    }
                    _ => None,
                },
                problem,
            }));
        }
        problems
    }

    /// このデータで対局する形式。選んだ遊ぶ形式。
    pub fn game_format(&self) -> Format {
        self.format
    }

    /// `visibility` に従って公開範囲を制限した盤面。
    ///
    /// 選んでいる途中のPPやEPの扱いは [`Cards::board_at`] と同じ。
    ///
    /// 画面の数値は、このデータの `CardDb`（環境を指定したなら巻き戻した定義）から作る。
    /// 名前・文面・画像のキーは目録から取る。
    ///
    /// `session` に対局があることが前提。
    /// 空ならパニックする。
    /// 対局の有無は [`Session::is_empty`] で確認できる。
    pub fn board(&self, session: &Session, visibility: Visibility) -> BoardView {
        self.board_at(session, session.current(), visibility)
            .expect("the session has a game")
    }

    /// 表示中の盤面で対象や【モード】を選んでいるなら、プレイしたカードと手札での元の位置。
    /// プレイの途中でなければ `None`。手札を見せない席の分も出さない。
    pub fn playing(&self, session: &Session, visibility: Visibility) -> Option<PlayingCard> {
        let before = session.before_choice()?;
        let Some(Action::Play { hand }) = session.step(before + 1)?.action else {
            return None;
        };
        let game = &session.step(before)?.game;
        let seat = game.deciding_seat()?;
        playing_card(game, &self.db, &self.catalog, seat, hand, visibility)
    }

    /// `zone` のカードで実行できる【アクト】か【融合】。人が操作できない盤面では `None`。
    pub fn card_action(&self, session: &Session, zone: Zone) -> Option<CardAction> {
        let action = self.interaction(session).engage_or_fuse(zone)?;
        let cost = match action {
            Action::Engage { unit } => {
                let unit = session.game().player(zone.seat).board.get(unit)?;
                self.db.get(unit.card).engage_cost()
            }
            _ => None,
        };
        Some(CardAction {
            action,
            seat: zone.seat,
            cost,
        })
    }

    /// 人が【融合】の素材を選んでいる間の候補と選択状況。
    pub fn fusion_prompt(&self, session: &Session) -> Option<FusionPrompt> {
        let start = session.fusion_start()?;
        let step = session.step(start)?;
        let Some(Action::Fuse { hand }) = step.action else {
            return None;
        };
        let taken = &session.steps()[start + 1..=session.current()];
        let materials = step.game.legal_actions(&self.db).into_iter();
        Some(FusionPrompt {
            card: Zone::hand(step.game.deciding_seat()?, hand),
            materials: materials
                .filter_map(|action| match action {
                    Action::Choose(Pick::Hand(slot)) => Some(FusionMaterial {
                        slot,
                        picked: taken.iter().any(|step| step.action == Some(action)),
                    }),
                    _ => None,
                })
                .collect(),
        })
    }

    /// 両方の席の対局中の集計（先攻・後攻の順）。
    ///
    /// `session` に対局がなければパニックする。
    pub fn details(&self, session: &Session) -> [SeatDetail; 2] {
        seat_details(session.game(), &self.db, &self.catalog)
    }

    /// 盤面の操作と合法手の対応を構築する。
    /// 人間が操作する席は [`Session::human_seats`] から取得する。
    ///
    /// `session` に対局があることが前提。
    /// 空ならパニックする。
    /// 対局の有無は [`Session::is_empty`] で確認できる。
    pub fn interaction<'a>(&'a self, session: &'a Session) -> Interaction<'a> {
        Interaction::new(
            session.game(),
            &self.db,
            &self.catalog,
            session.human_seats(),
            session.can_advance(),
            session.mulligan_swaps(),
        )
    }

    /// 表示中の盤面で手番プレイヤーのカードが取れる行動を示す印。人間が操作できない盤面でも返す。
    pub fn action_cues(&self, session: &Session, visibility: Visibility) -> Vec<(Zone, ActionCue)> {
        action_cues(session.game(), &self.db, visibility)
    }

    /// `visibility` に従って公開範囲を制限した履歴のログ。
    /// [`Cards::board`] と同じ [`Visibility`] を [`Session::visibility`] から取得して渡す。
    pub fn timeline(
        &self,
        session: &Session,
        visibility: Visibility,
        viewer: Seat,
        labels: Labels,
    ) -> TimelineView {
        TimelineView::build(session, &self.db, &self.catalog, visibility, viewer, labels)
    }

    /// 履歴の位置 `step` に対応するマリガンの場面を返す。
    /// マリガン中と後攻が決めた直後以外は `None`。
    /// 途中の盤面から始まる記録や対局がない場合も `None`。
    pub fn mulligan(
        &self,
        session: &Session,
        step: usize,
        visibility: Visibility,
    ) -> Option<MulliganView> {
        mulligan_view(session, &self.db, &self.catalog, step, visibility)
    }

    /// `seat` のデッキに残るカードをコストの順に返す。
    /// `visibility` で手札を見せない席と、デッキの分からない対局では `None`。
    pub fn remaining_deck(
        &self,
        session: &Session,
        seat: Seat,
        visibility: Visibility,
    ) -> Option<Vec<DeckRow>> {
        remaining_deck(session, &self.db, &self.catalog, seat, visibility)
    }

    /// 手 `step` の経過を起きた順に、見る側に出すものだけ返す。
    /// 経過ごとの盤面をここで作る。
    /// 手が無ければ空。
    pub fn moments(
        &self,
        session: &Session,
        step: usize,
        visibility: Visibility,
    ) -> Vec<MomentView> {
        session.step(step).map_or_else(Vec::new, |step| {
            step.moments
                .iter()
                .filter_map(|moment| MomentView::build(moment, &self.db, &self.catalog, visibility))
                .collect()
        })
    }

    /// 手 `step` の経過 `moment`（省けば手の終わり）の時点で、場の個体 `unit` に付いている変化。
    /// `moment` は [`Self::moments`] が返す並びの添え字。`viewer` は見ている席。
    pub fn unit_grants(
        &self,
        session: &Session,
        step: usize,
        moment: Option<usize>,
        unit: InstanceId,
        visibility: Visibility,
        viewer: Seat,
        labels: Labels,
    ) -> Vec<GrantView> {
        let view = LogView {
            db: &self.db,
            catalog: &self.catalog,
            visibility,
            viewer,
            labels,
        };
        unit_grants(session.steps(), step, moment, unit, view)
    }

    /// 表示位置までに各席が手札からプレイしたカード（先攻・後攻の順）。
    /// 手札を非公開にする席の選択を伴うプレイは、確定した手で一覧に加える。
    pub fn plays(&self, session: &Session, visibility: Visibility) -> [Vec<PlayedCardView>; 2] {
        played_cards(session, &self.db, &self.catalog, visibility)
    }

    /// 表示位置までに各席の墓場へ行ったカード（先攻・後攻の順）。
    /// 古い順。
    /// 引いてあふれたカードは、`visibility` の見る側が知らないときは出さない。
    pub fn cemetery(&self, session: &Session, visibility: Visibility) -> [Vec<ListedCardView>; 2] {
        crate::board::cemetery_cards(session, &self.db, &self.catalog, visibility)
    }

    /// セッションの両デッキのカード画像のキー。
    /// 進化後の絵があればそれも含め、重複を除く。
    /// 対局を始めた記録が無ければ空。
    pub fn deck_art_keys(&self, session: &Session) -> Vec<String> {
        let Some(setup) = session.setup() else {
            return Vec::new();
        };
        let mut keys = Vec::new();
        let mut seen = BTreeSet::new();
        for deck in &setup.decks {
            for &id in deck {
                let Some(meta) = self.catalog.get(id) else {
                    continue;
                };
                for key in [Some(&meta.image_hash), meta.evo_image_hash.as_ref()] {
                    let Some(key) = key.filter(|key| !key.is_empty()) else {
                        continue;
                    };
                    if seen.insert(key.clone()) {
                        keys.push(key.clone());
                    }
                }
            }
        }
        keys
    }

    /// `unscripted` のカードを列挙した警告メッセージ。空なら `None`。
    pub fn unscripted_warning(&self, file_name: &str, unscripted: &[u32]) -> Option<String> {
        if unscripted.is_empty() {
            return None;
        }
        let names: Vec<String> = unscripted
            .iter()
            .map(|&id| {
                let id = CardId::new(id);
                let name = if self.db.contains(id) {
                    self.db.get(id).name.as_str()
                } else {
                    "?"
                };
                format!("{id} ({name})")
            })
            .collect();
        Some(format!(
            "deck \"{file_name}\" has cards without a script (they play with their stats and keywords only, and their other abilities do nothing): {}",
            names.join(", ")
        ))
    }
}
