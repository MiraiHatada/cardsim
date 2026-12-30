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
    Annotated, Annotations, CardEntry, CardId, Cards, Class, DeckBody, DeckFile, Environment,
    Session, load_deck,
};
use cardsim_cards::{CardIdTable, TableCard, TablePrinting};
use cardsim_core::{Action, Game, Phase, Pick, Rng, Seat};
use cardsim_eumenides::{GreedyAgent, GreedyConfig};
use cardsim_testcards::TestDeck;

/// 自作のカードの `Cards`。スクリプトは組み込まない。
pub(crate) fn test_cards() -> Cards {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

/// 古い弾でしか印刷されず、最新のローテーションでは使えないカード。
pub(crate) const OLD_CARD: CardId = CardId::new(304);
/// `FIRST_SWORD` の別の印刷。
pub(crate) const FIRST_SWORD_PRINTING: CardId = CardId::new(9101);
/// 自作のロイヤルの1枚目。
pub(crate) const FIRST_SWORD: CardId = CardId::new(101);

/// [`test_cards`] の [`OLD_CARD`] を第1弾の印刷にし、[`FIRST_SWORD_PRINTING`] を足した `Cards`。
pub(crate) fn cards_with_an_old_card() -> Cards {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    let original = cardsim_testcards::table_of(&db);
    let cards: Vec<TableCard> = original.iter().cloned().collect();
    let printings: Vec<TablePrinting> = original
        .printings()
        .copied()
        .map(|printing| TablePrinting {
            card_set_id: if printing.card == OLD_CARD {
                10001
            } else {
                printing.card_set_id
            },
            ..printing
        })
        .chain([TablePrinting {
            id: FIRST_SWORD_PRINTING.raw(),
            card: FIRST_SWORD,
            card_set_id: 10010,
        }])
        .collect();
    let table = CardIdTable::from_parts(cards, printings).expect("the test table is valid");
    Cards::from_parts(db, catalog, table)
}

/// テスト用に `name` ごとに一時ディレクトリを作り、作成前の利用者のDBのパスを返す。
pub(crate) fn temp_db(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user.db")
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

/// テスト用の対局を指すエージェント。見えない情報の候補を1つに絞る。
pub(crate) fn greedy_agent(seed: u64) -> GreedyAgent {
    GreedyAgent::with_config(
        seed,
        GreedyConfig {
            candidates: 1,
            ..GreedyConfig::default()
        },
    )
}

/// 貪欲法で `session` を最大 `limit` 手進める。
/// 終局せずに `limit` 手を指し終えたら `true`。
pub(crate) fn play_greedy(cards: &Cards, session: &mut Session, seed: u64, limit: usize) -> bool {
    let mut agent = greedy_agent(seed);
    for _ in 0..limit {
        if session.is_over() || session.step_agent(cards, &mut agent).is_none() {
            return false;
        }
    }
    !session.is_over()
}

/// 記録に両方の選択を書いて読み戻せるよう、手札と相手の場からそれぞれ1回以上選んだことを確かめる。
pub(crate) fn assert_both_choices(session: &Session) {
    let chose = |want: fn(&Pick) -> bool| {
        session
            .steps()
            .iter()
            .any(|step| matches!(&step.action, Some(Action::Choose(pick)) if want(pick)))
    };
    assert!(chose(|pick| matches!(pick, Pick::Hand(_))), "a hand choice");
    assert!(
        chose(|pick| matches!(pick, Pick::Enemy(_))),
        "a choice on the enemy field"
    );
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

/// デッキを問わないテスト用の見本。第10弾環境で組んだロイヤルとドラゴン。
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
