#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary; the cards test uses all of them"
)]

//! 振る舞いのテストの入口。カードIDテーブルとスクリプトだけを読み、取得したデータは読まない。
//!
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。
//! 振る舞いのテストはこちらだけを取り込み、データの入口を呼べない。

use cardsim_core::{
    Action, BoardLoss, CardDb, CardId, CardKind, Event, Evolution, Game, Held, InstanceId,
    Keywords, Phase, Player, RandomClass, RandomValue, ReserveCard, Seat, Unit,
};

/// (card:10021110)。【疾走】を持つ1/1のロイヤル・フォロワー。
pub(crate) const QUICKBLADER: u32 = 10021110;
/// (card:90011110)。1/1のエルフ・フォロワーのトークン。
pub(crate) const FAIRY: u32 = 90011110;
/// (card:90021110)。1/1のロイヤル・フォロワーのトークン。
pub(crate) const KNIGHT: u32 = 90021110;
/// (card:90021120)。2/2のロイヤル・フォロワーのトークン。
pub(crate) const STEEL_KNIGHT: u32 = 90021120;
/// (card:10031310)。1コストのウィッチ・スペル。
pub(crate) const WISDOM: u32 = 10031310;
/// (card:90011310)。0コストのエルフ・スペル。
pub(crate) const FOREST_MYSTERY: u32 = 90011310;
/// (card:90021310)。ロイヤルのトークン・スペル。
pub(crate) const GOLDEN_SWORD: u32 = 90021310;
/// (card:90021320)。ロイヤルのトークン・スペル。
pub(crate) const GOLDEN_CUP: u32 = 90021320;
/// (card:90021330)。ロイヤルのトークン・スペル。
pub(crate) const GOLDEN_SHOES: u32 = 90021330;
/// (card:90021340)。ロイヤルのトークン・スペル。
pub(crate) const GOLDEN_NECKLACE: u32 = 90021340;
/// (card:90021350)。ロイヤルのトークン・スペル。
pub(crate) const GOLD_COIN: u32 = 90021350;

/// ビルドのカードIDテーブルとスクリプトから作った `CardDb`。名前は `card-<id>`。
pub(crate) fn card_db() -> CardDb {
    cardsim_cards::card_db()
}

/// `card` を `n` 枚入れたデッキ。
pub(crate) fn deck(card: u32, n: usize) -> Vec<CardId> {
    vec![CardId::new(card); n]
}

/// デッキにあるカード。IDは `Game::alloc_id` で振る。
pub(crate) fn deck_card(game: &mut Game, card: u32) -> ReserveCard {
    ReserveCard::new(game.alloc_id(), CardId::new(card))
}

/// `card` を `n` 枚並べたデッキ。IDは1枚ずつ `Game::alloc_id` で振る。
pub(crate) fn deck_cards(game: &mut Game, card: u32, n: usize) -> Vec<ReserveCard> {
    (0..n).map(|_| deck_card(game, card)).collect()
}

/// `game` の `seat` のデッキを `cards` に置き換える。IDは `Game::alloc_id` で振る。
pub(crate) fn set_deck(game: &mut Game, seat: Seat, cards: &[u32]) {
    let deck: Vec<ReserveCard> = cards.iter().map(|&c| deck_card(game, c)).collect();
    player_mut(game, seat).deck = deck.into();
}

/// デッキの中身を比べるためのカードIDの並び。
pub(crate) fn deck_ids(deck: &[ReserveCard]) -> Vec<u32> {
    deck.iter().map(|h| h.card.raw()).collect()
}

/// 与えられたデッキと seed でゲームを作り、両者のマリガンを飛ばす（swap 0）。
/// 返るゲームは `Phase::Main(Seat::First)`。
pub(crate) fn build_game(db: &CardDb, decks: [Vec<CardId>; 2], seed: u64) -> Game {
    let mut game = Game::new(db, decks, seed).expect("valid decks for build_game");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("first player mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("second player mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    game
}

/// (card:10021110) 40枚どうしでゲームを作る。
pub(crate) fn init_game(db: &CardDb) -> Game {
    build_game(db, [deck(10021110, 40), deck(10021110, 40)], 42)
}

/// 席のプレイヤーを可変参照で借りる。
pub(crate) fn player_mut(game: &mut Game, seat: Seat) -> &mut Player {
    &mut game.players[seat.index()]
}

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
pub(crate) fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

/// テストの番号 `id` の手札のカード。
pub(crate) fn make_hand_card(id: u32, card: u32) -> ReserveCard {
    ReserveCard::new(test_id(id), CardId::new(card))
}

/// 場の `Unit` を作り、引数で指定した欄だけを書き込む。IDはテストの番号を `test_id` に通す。
pub(crate) fn make_unit(
    id: u32,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
) -> Unit {
    Unit {
        id: test_id(id),
        card: CardId::new(card),
        kind,
        atk,
        life,
        max_life: life,
        keywords,
        evolution: Evolution::None,
        entered_turn,
        destroyed: false,
        attacks: 0,
        temp_atk: 0,
        temp_keywords: cardsim_core::Keywords::NONE,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        options_used: 0,
        seq_step: 0,
        granted: Vec::new(),
        held: Held::ALL,
        hand_granted: 0,
        fused_public: false,
        copy_source: cardsim_core::InstanceId::NONE,
        board_loss: BoardLoss::None,
        extra_tribes: cardsim_core::Tribes::NONE,
        opp_turn_keywords: Keywords::NONE,
        opp_turn_until: 0,
    }
}

/// `start` 以降の記録にある、選択肢の乱数の出来事の区分。
fn option_random_classes(game: &Game, start: usize) -> Vec<RandomClass> {
    game.trace()
        .expect("the test game is sealed")
        .events()
        .skip(start)
        .filter_map(|event| match event {
            Event::Random { class, value, .. } if matches!(value.truth, RandomValue::Choice(_)) => {
                Some(*class)
            }
            _ => None,
        })
        .collect()
}

/// `start` 以降の選択肢の乱数の出来事が、どれも両者が知る区分であることを確かめる [rule:visible.random-option]。
pub(crate) fn assert_options_revealed_to_both(game: &Game, start: usize) {
    let classes = option_random_classes(game, start);
    assert!(!classes.is_empty(), "the card picks an option");
    assert!(
        classes.iter().all(|class| *class == RandomClass::Public),
        "the picked options are visible to both: {classes:?}"
    );
}

/// `start` 以降の選択肢の乱数の出来事が、どれも持ち主だけが知る区分であることを確かめる [rule:visible.random-option-hidden]。
pub(crate) fn assert_options_hidden_from_opponent(game: &Game, start: usize) {
    let classes = option_random_classes(game, start);
    assert!(!classes.is_empty(), "the card picks an option");
    assert!(
        classes.iter().all(|class| *class == RandomClass::Private),
        "the picked options are hidden from the opponent: {classes:?}"
    );
}
