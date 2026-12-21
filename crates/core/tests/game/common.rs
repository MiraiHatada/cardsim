use cardsim_core::{
    Action, BoardLoss, CardDb, CardDef, CardId, CardKind, Class, Evolution, Game, Held, InstanceId,
    Keywords, Phase, Player, ReserveCard, Seat, Unit,
};

/// 標準のテスト用カードを入れたカードDB。
pub(crate) fn db() -> CardDb {
    let mut db = CardDb::new();
    let cards = [
        CardDef {
            id: CardId::new(1),
            name: "follower cost 1, 1/1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(2),
            name: "follower cost 2, 2/2".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 2,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(3),
            name: "follower cost 3, 3/3 Ward".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 3,
            atk: 3,
            life: 3,
            keywords: Keywords::WARD,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(4),
            name: "follower cost 2, 2/1 Storm".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 2,
            life: 1,
            keywords: Keywords::STORM,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(5),
            name: "follower cost 2, 1/3 Rush".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 3,
            keywords: Keywords::RUSH,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(6),
            name: "follower cost 2, 1/1 Bane".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 2,
            atk: 1,
            life: 1,
            keywords: Keywords::BANE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(7),
            name: "follower cost 3, 2/3 Drain".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 3,
            atk: 2,
            life: 3,
            keywords: Keywords::DRAIN,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(8),
            name: "spell cost 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 1,
            atk: 0,
            life: 0,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(9),
            name: "amulet cost 1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Amulet,
            cost: 1,
            atk: 0,
            life: 0,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(10),
            name: "follower cost 11, 1/1".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 11,
            atk: 1,
            life: 1,
            keywords: Keywords::NONE,
            ..Default::default()
        },
        CardDef {
            id: CardId::new(11),
            name: "follower cost 4, 4/4".to_string(),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 4,
            atk: 4,
            life: 4,
            keywords: Keywords::NONE,
            ..Default::default()
        },
    ];

    for card in cards {
        db.insert(card);
    }
    db
}

/// カード `card` を `n` 枚並べたデッキを作る。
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

/// 与えたデッキと seed でゲームを作り、両方のマリガンを飛ばし（swap 0）、`Phase::Main(Seat::First)` のゲームを返す。
pub(crate) fn build_game(db: &CardDb, decks: [Vec<CardId>; 2], seed: u64) -> Game {
    let mut game = Game::new(db, decks, seed).expect("valid decks for build_game");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("first player mulligan");
    game.step(db, Action::Mulligan { swap: 0 })
        .expect("second player mulligan");
    assert_eq!(game.phase, Phase::Main(Seat::First));
    game
}

/// `Action::EndTurn` を `n` 回行う。
pub(crate) fn end_turns(game: &mut Game, db: &CardDb, n: usize) {
    for _ in 0..n {
        game.step(db, Action::EndTurn)
            .expect("EndTurn should succeed");
    }
}

/// 書き換え用に席のプレイヤーを取る。
pub(crate) fn player_mut(game: &mut Game, seat: Seat) -> &mut Player {
    &mut game.players[seat.index()]
}

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
pub(crate) fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

/// テストの番号 `id` の `ReserveCard` を作る。
pub(crate) fn make_hand_card(id: u32, card: u32) -> ReserveCard {
    ReserveCard::new(test_id(id), CardId::new(card))
}

/// 欄を明示して場の `Unit` を作る。IDはテストの番号を `test_id` に通す。
pub(crate) fn make_unit(
    id: u32,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
) -> Unit {
    make_unit_with_id(test_id(id), card, kind, atk, life, keywords, entered_turn)
}

/// タイプを明示して場の `Unit` を作る。
pub(crate) fn make_unit_with_tribes(
    id: u32,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
    tribes: cardsim_core::Tribes,
) -> Unit {
    let mut unit = make_unit(id, card, kind, atk, life, keywords, entered_turn);
    unit.tribes = tribes;
    unit
}

/// `Game::alloc_id` が振ったIDの場の `Unit`。
pub(crate) fn make_unit_with_id(
    id: InstanceId,
    card: u32,
    kind: CardKind,
    atk: i32,
    life: i32,
    keywords: Keywords,
    entered_turn: u32,
) -> Unit {
    Unit {
        id,
        card: CardId::new(card),
        kind,
        atk,
        life,
        max_life: life,
        keywords,
        atk_parts: cardsim_core::Timed::settled(atk),
        keyword_parts: cardsim_core::Timed::settled(keywords),
        evolution: Evolution::None,
        entered_turn,
        destroyed: false,
        attacks: 0,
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
        tribes: cardsim_core::Tribes::NONE,
    }
}
