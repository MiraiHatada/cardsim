#![expect(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! テストのカードとデッキの入口。
//!
//! 振る舞いのテストは自作のカード（`test_cards`）か、カードIDテーブルから作った `Cards`（`table_cards`）を使う。
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cardsim_app::{
    Annotated, Annotations, CardEntry, Cards, Class, DeckBody, DeckFile, Environment, load_deck,
};
use cardsim_core::{Action, Game, Phase, Rng, Seat};
use cardsim_testcards::TestDeck;

/// 自作のカードの `Cards`。スクリプトは組み込まない。
pub(crate) fn test_cards() -> Cards {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

/// カードIDテーブルとスクリプトから作った `Cards`。名前は `card-<id>`、文面は空。
pub(crate) fn table_cards(environment: Option<Environment>) -> Cards {
    Cards::from_table(environment).unwrap_or_else(|error| panic!("{error}"))
}

fn deck_file(deck: &TestDeck) -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(class(deck.class)),
        deck: DeckBody {
            name: Some(Annotated::new(deck.name.to_string())),
            cards: deck
                .cards
                .iter()
                .map(|&(id, count)| {
                    Annotated::new(CardEntry {
                        id,
                        count: u32::try_from(count).expect("a test deck has at most 40 cards"),
                    })
                })
                .collect(),
        },
    }
}

/// 自作のデッキのクラスの語（`Sword`・`Dragon`）。
fn class(name: &str) -> Class {
    match name {
        "Sword" => Class::Sword,
        "Dragon" => Class::Dragon,
        other => panic!("the test cards have no class {other}"),
    }
}

/// 自作のカードのロイヤルのデッキ。
pub(crate) fn test_sword() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[0])
}

/// 自作のカードのドラゴンのデッキ。
pub(crate) fn test_dragon() -> DeckFile {
    deck_file(&cardsim_testcards::decks()[1])
}

/// `ArmExtraPp` を除くランダムな合法手で、`stop` を満たす盤面まで進める。
pub(crate) fn drive_to(
    session: &mut cardsim_app::Session,
    cards: &Cards,
    rng: &mut Rng,
    stop: impl Fn(&Game) -> bool,
) -> bool {
    for _ in 0..4_000 {
        if stop(session.game()) {
            return true;
        }
        if session.is_over() {
            return false;
        }
        let legal: Vec<Action> = session
            .game()
            .legal_actions(cards.db())
            .into_iter()
            .filter(|action| *action != Action::ArmExtraPp)
            .collect();
        if legal.is_empty() {
            return false;
        }
        let action = legal[rng.below(legal.len())];
        if !session.apply(cards, action) {
            return false;
        }
    }
    false
}

/// 後攻がエクストラPPを有効化でき、その後にエクストラPPを払うプレイがあるか。
pub(crate) fn can_arm_then_spend(game: &Game, cards: &Cards) -> bool {
    if !matches!(game.phase, Phase::Main(Seat::Second))
        || !game.legal_actions(cards.db()).contains(&Action::ArmExtraPp)
    {
        return false;
    }
    let mut armed = game.clone();
    if armed.step(cards.db(), Action::ArmExtraPp).is_err() {
        return false;
    }
    let second = armed.player(Seat::Second);
    armed
        .legal_actions(cards.db())
        .iter()
        .any(|action| match action {
            Action::Play { hand } => second
                .hand
                .get(*hand)
                .is_some_and(|card| card.cost(cards.db().get(card.card())) > second.pp),
            _ => false,
        })
}

/// リポジトリのルート（`crates/app` の2つ上）。
pub(crate) fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("crates/app is under the repository root")
            .to_path_buf()
    })
}

/// 最新の環境のデッキなら何でもよいテストが使う2つ（ロイヤルとドラゴン）。新しい弾では、ここを差し替える。
pub(crate) const SWORD_DECK: &str = "env10/r1/sword_rally";
pub(crate) const DRAGON_DECK: &str = "env10/r1/dragon_ramp";

/// リポジトリのデッキ `fixtures/decks/<name>.damo`。無ければ落ちる。
pub(crate) fn require_deck(name: &str) -> DeckFile {
    let path = root().join(format!("fixtures/decks/{name}.damo"));
    assert!(
        path.is_file(),
        "{} is missing: the deck files are tracked by git, so check the checkout",
        path.display()
    );
    load_deck(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}
