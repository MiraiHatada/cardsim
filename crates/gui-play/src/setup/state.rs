//! 対局を始める前の画面の状態と開始条件。描画はしない。
//!
//! デッキの判定と中身は [`Cards::deck_view`] が決めるので、ここでは並べて持つだけにする。

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use cardsim_app::{
    Cards, DeckId, DeckJudgment, DeckLastUse, DeckView, Environment, FormatWord, Labels,
    NewGame as NewGameSettings, StoredDeck, UserStore, deck_last_uses,
};
use gpui_kit::component::input::InputState;
use gpui_kit::{Bounds, Entity, Pixels, Subscription};

use crate::seed_from_time;

/// 初期表示と「再生成」で使う乱数を8桁以内に収めるための除数。
const SEED_LIMIT: u64 = 100_000_000;

/// 開いている一覧。番号は左右の枠（0が左）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picker {
    Deck(usize),
    Agent(usize),
}

/// 入力値をシードに使えない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SeedError {
    NeedsDigits,
    TooLarge,
}

/// 一覧に出すデッキ1つ。
pub(crate) struct SetupDeck {
    pub stored: StoredDeck,
    pub view: DeckView,
    pub used: Option<DeckLastUse>,
}

impl SetupDeck {
    /// 一覧で下の1行に畳むか。枚数不足は畳まない。
    pub(crate) fn folded(&self) -> bool {
        matches!(self.view.judgment, DeckJudgment::Unusable { .. })
    }
}

/// 一覧を枠の中に収めるために、描いたときの位置を覚える。
#[derive(Clone, Default)]
pub(crate) struct Anchors {
    /// 枠。
    pub frame: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// デッキの名前のボタン。
    pub name: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// 入力欄と変更通知の購読。
pub(crate) struct Field {
    pub input: Entity<InputState>,
    pub _changed: Subscription,
}

/// 始める前の画面の値。
pub(crate) struct Setup {
    pub new_game: NewGameSettings,
    pub environment: Environment,
    /// シードの欄の文字。
    pub seed: String,
    pub open: Option<Picker>,
    /// 使用不可のデッキの一覧を展開しているか。
    pub unusable_open: bool,
    /// 始められなかった理由や、読み込めなかった理由。
    pub notice: Option<String>,
    /// 選んだ形式と環境のカードデータ。
    pub cards: Arc<Cards>,
    /// 選べる環境。新しい順。
    pub environments: Vec<Environment>,
    /// 表示順に並べたデッキ。
    pub decks: Vec<SetupDeck>,
    pub seed_field: Option<Field>,
    pub search_field: Option<Field>,
    pub anchors: [Anchors; 2],
}

impl Setup {
    /// `latest` は最新の環境のカードデータ。`seed` が `None` なら乱数にする。
    /// デッキは `user_db` から読み、読めなければ `decks` を使う。
    pub(crate) fn new(
        latest: &Arc<Cards>,
        new_game: NewGameSettings,
        seed: Option<u64>,
        decks: Vec<StoredDeck>,
        user_db: &Path,
    ) -> Self {
        let environments = latest.environments();
        let environment = latest.data_environment();
        let cards = latest
            .in_format(new_game.format, environment)
            .unwrap_or_else(|_| latest.clone());
        let mut setup = Self {
            new_game,
            environment,
            seed: seed.unwrap_or_else(random_seed).to_string(),
            open: None,
            unusable_open: false,
            notice: None,
            cards,
            environments,
            decks: Vec::new(),
            seed_field: None,
            search_field: None,
            anchors: Default::default(),
        };
        // 古い一覧を先に入れると、DBにあるデッキの選択が外れ、使った順でない側を選んでしまう。
        if !setup.reload(user_db) {
            setup.load(decks, &BTreeMap::new());
        }
        setup
    }

    /// DBのデッキと最後に使った日時を読み直す。DBのファイルが無ければ、今の一覧のままにする。
    /// 読み直せたら `true`。
    pub(crate) fn reload(&mut self, user_db: &Path) -> bool {
        // 一覧を読むためだけにDBは作らない。
        if !user_db.is_file() {
            return false;
        }
        let read = UserStore::open(user_db)
            .and_then(|store| Ok((store.list_decks()?, deck_last_uses(&store)?)));
        match read {
            Ok((decks, uses)) => {
                self.load(decks, &uses);
                true
            }
            Err(error) => {
                self.notice = Some(error);
                false
            }
        }
    }

    /// デッキの一覧を入れ替える。消えたデッキは外し、空いた側を埋める。
    fn load(&mut self, decks: Vec<StoredDeck>, uses: &BTreeMap<DeckId, DeckLastUse>) {
        self.new_game.forget_missing_decks(&decks);
        self.decks = decks
            .into_iter()
            .map(|stored| SetupDeck {
                view: self.cards.deck_view(&stored),
                used: uses.get(&stored.id).copied(),
                stored,
            })
            .collect();
        self.sort();
        self.fill();
    }

    /// 最後に使った日時の新しい順に並べ、未使用のデッキは作成順の逆に続ける。使用不可のデッキは末尾にまとめる。
    fn sort(&mut self) {
        self.decks.sort_by_key(|deck| {
            let used = deck.used.map(|used| used.seconds);
            // IDは作った順に増える。
            (
                deck.folded(),
                std::cmp::Reverse(used),
                std::cmp::Reverse(deck.stored.id),
            )
        });
    }

    /// 選ばれていない側に、一覧の上から順にデッキを入れる。1つしか無ければ両側に同じものを入れる。
    fn fill(&mut self) {
        for side in 0..2 {
            if self.new_game.decks[side].is_some() {
                continue;
            }
            let other = self.new_game.decks[1 - side];
            let pick = self
                .decks
                .iter()
                .find(|deck| Some(deck.stored.id) != other)
                .or_else(|| self.decks.first());
            self.new_game.decks[side] = pick.map(|deck| deck.stored.id);
        }
    }

    /// 形式か環境を替えて、判定と中身を作り直す。作れなければ前のままにして理由を出す。
    pub(crate) fn set_cards(
        &mut self,
        latest: &Arc<Cards>,
        format: FormatWord,
        environment: Environment,
    ) {
        match latest.in_format(format, environment) {
            Ok(cards) => {
                self.cards = cards;
                self.new_game.format = format;
                self.environment = environment;
                self.notice = None;
                for deck in &mut self.decks {
                    deck.view = self.cards.deck_view(&deck.stored);
                }
                self.sort();
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    /// 枠 `side` のデッキ。
    pub(crate) fn deck(&self, side: usize) -> Option<&SetupDeck> {
        let id = self.new_game.decks[side]?;
        self.decks.iter().find(|deck| deck.stored.id == id)
    }

    /// 枠 `side` のデッキのままでは始められないか。
    pub(crate) fn bad(&self, side: usize) -> bool {
        self.deck(side)
            .is_none_or(|deck| !deck.view.judgment.is_usable())
    }

    pub(crate) fn seed_value(&self) -> Result<u64, SeedError> {
        if self.seed.is_empty() || !self.seed.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(SeedError::NeedsDigits);
        }
        self.seed.parse().map_err(|_| SeedError::TooLarge)
    }

    /// 始められない理由。始められるなら `None`。
    pub(crate) fn blocker(&self, labels: Labels) -> Option<String> {
        let bad = [self.bad(0), self.bad(1)];
        if bad != [false; 2] {
            // 使用不可のカードだけが開始を妨げているときに限り、環境の変更を案内する。
            let change_environment = (0..2).filter(|&side| bad[side]).all(|side| {
                self.deck(side)
                    .is_some_and(|deck| deck.view.judgment.only_unavailable())
            });
            return Some(labels.fix_decks_to_start(self.new_game.form, bad, change_environment));
        }
        match self.seed_value() {
            Ok(_) => None,
            Err(SeedError::NeedsDigits) => Some(labels.seed_needs_digits().to_string()),
            Err(SeedError::TooLarge) => Some(labels.seed_too_large().to_string()),
        }
    }

    /// 検索の欄の文字。
    pub(crate) fn search(&self, cx: &gpui_kit::App) -> String {
        self.search_field
            .as_ref()
            .map_or_else(String::new, |field| {
                field.input.read(cx).value().to_string()
            })
    }
}

/// 8桁までの乱数のシード。
pub(crate) fn random_seed() -> u64 {
    seed_from_time() % SEED_LIMIT
}

/// 名前・クラス・タグのどれかに `query` が含まれるか。大文字と小文字は区別しない。
pub(crate) fn matches(deck: &SetupDeck, labels: Labels, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let class = labels.class_name(deck.view.class);
    std::iter::once(deck.view.name.as_str())
        .chain(std::iter::once(class))
        .chain(deck.stored.tags.iter().map(String::as_str))
        .any(|text| text.to_lowercase().contains(&query))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 空文字列、半角数字以外を含む入力、`u64` の範囲を超える数はシードに使えない。
    #[test]
    fn a_seed_is_a_number_of_up_to_u64() {
        let latest = Arc::new(Cards::from_parts(
            cardsim_testcards::db(),
            cardsim_testcards::catalog_of(&cardsim_testcards::db()),
            cardsim_testcards::table_of(&cardsim_testcards::db()),
        ));
        let mut setup = Setup::new(
            &latest,
            NewGameSettings::default(),
            Some(7),
            Vec::new(),
            Path::new(""),
        );
        assert_eq!(setup.seed_value(), Ok(7));
        setup.seed = "18446744073709551615".to_string();
        assert_eq!(setup.seed_value(), Ok(u64::MAX));
        setup.seed = "18446744073709551616".to_string();
        assert_eq!(setup.seed_value(), Err(SeedError::TooLarge));
        for text in ["", "-1", "1a", " 1", "１"] {
            setup.seed = text.to_string();
            assert_eq!(setup.seed_value(), Err(SeedError::NeedsDigits), "{text:?}");
        }
    }

    /// 乱数のシードは8桁まで。
    #[test]
    fn a_random_seed_has_at_most_eight_digits() {
        for _ in 0..100 {
            assert!(random_seed().to_string().len() <= 8);
        }
    }
}
