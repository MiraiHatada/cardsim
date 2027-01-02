#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary; the cards test uses all of them"
)]

//! 振る舞いのテストの入口。カードIDテーブルとスクリプトだけを読み、取得したデータは読まない。
//!
//! 取得したデータを読む入口は `common/fetched_data.rs` に分けてある。
//! 振る舞いのテストはこちらだけを取り込み、データの入口を呼べない。

use cardsim_core::effect;
use cardsim_core::{
    Ability, Action, BoardLoss, CardDb, CardDef, CardId, CardKind, Effect, Event, Evolution, Game,
    Held, InstanceId, KeywordChange, Keywords, LeaderMarkChange, Moment, Phase, Player,
    RandomClass, RandomValue, ReserveCard, Seat, Trigger, Unit, ViewEvent, Watch,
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

/// 場に出たときに自身を手札に戻すテスト用フォロワーのカードID。
pub(crate) const LEAVING_FOLLOWER: u32 = 999_999;
/// 進化したときに自身を手札に戻すテスト用フォロワーのカードID。
pub(crate) const SELF_LEAVING_EVOLVER: u32 = 999_998;
/// テスト用の0コストスペルのカードID。
pub(crate) const TEST_SPELL: u32 = 999_997;

/// `card_db` に `effect` を持つ0コストのテスト用スペルを加えたデータ。
pub(crate) fn db_with_spell(effect: Effect) -> CardDb {
    let mut db = card_db();
    db.insert(CardDef {
        id: CardId::new(TEST_SPELL),
        name: "test spell".to_string(),
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    });
    db
}

/// `card_db` に `SELF_LEAVING_EVOLVER` を加えたデータ。
/// 進化したフォロワーが手札の能力の解決前に場を離れる盤面を作るために使う。
pub(crate) fn db_with_self_leaving_evolver() -> CardDb {
    let mut db = card_db();
    db.insert(CardDef {
        id: CardId::new(SELF_LEAVING_EVOLVER),
        name: "self-leaving test evolver".to_string(),
        kind: CardKind::Follower,
        cost: 3,
        atk: 2,
        life: 2,
        abilities: vec![Ability::new(
            Watch::on(effect::Event::Evolved {
                kind: cardsim_core::EvolutionKind::Either,
                method: cardsim_core::EvolutionMethod::Either,
            }),
            Effect::ReturnToHand(cardsim_core::effect::Target::This),
        )],
        ..Default::default()
    });
    db
}

/// `card_db` に `LEAVING_FOLLOWER` を加えたデータ。
/// プレイしたフォロワーが場を離れた後の解決を実際のカードのスクリプトで確かめるために使う。
pub(crate) fn db_with_leaving_follower() -> CardDb {
    let mut db = card_db();
    db.insert(CardDef {
        id: CardId::new(LEAVING_FOLLOWER),
        name: "leaving test follower".to_string(),
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(effect::Event::Entered),
            Effect::ReturnToHand(cardsim_core::effect::Target::This),
        )],
        ..Default::default()
    });
    db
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
    deck.iter().map(|h| h.card().raw()).collect()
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

/// 乱数の代わりに `values` を与えて `action` を指す。
pub(crate) fn deal(game: &mut Game, db: &CardDb, action: Action, values: Vec<RandomValue>) {
    let (values, result) = game.step_with_values(db, action, values);
    result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {values:?}"));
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
    make_unit_with_tribes(
        id,
        card,
        kind,
        atk,
        life,
        keywords,
        entered_turn,
        cardsim_core::Tribes::NONE,
    )
}

/// タイプを明示して場の `Unit` を作る。IDはテストの番号を `test_id` に通す。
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
    Unit {
        id: test_id(id),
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
        tribes,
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

/// 場とリーダーエリアから個体IDに対応するカードIDを返す。どちらにもなければ `None`。
fn card_at(game: &Game, id: InstanceId) -> Option<u32> {
    for p in &game.players {
        if let Some(u) = p.board.iter().find(|u| u.id == id) {
            return Some(u.card.raw());
        }
        if let Some(c) = p.leader_area.crests.iter().find(|c| c.id == id) {
            return Some(c.card.raw());
        }
    }
    None
}

fn unit_name(game: &Game, id: InstanceId) -> String {
    card_at(game, id).map_or_else(|| format!("unit#{}", id.0), |c| c.to_string())
}

/// `step_recording` が返した出来事を、順序を保ったまま比較用の文字列に変換する。
/// 個体IDからカードIDを引くときだけ `Moment::game` を参照する。
/// 能力の段の区切り、テキストの付与、【ラストワード】の喪失、【バリア】の消費は順序の比較に含めない。
pub(crate) fn event_trace(moments: &[Moment]) -> Vec<String> {
    moments
        .iter()
        .filter(|m| {
            !matches!(
                m.event,
                ViewEvent::DirectAbilityStarted { .. }
                    | ViewEvent::AbilityEnded { .. }
                    | ViewEvent::TextGranted { .. }
                    | ViewEvent::LastWordsLost { .. }
                    | ViewEvent::KeywordsChanged {
                        change: KeywordChange::BarrierSpent,
                        ..
                    }
                    | ViewEvent::LeaderMarksChanged {
                        change: LeaderMarkChange::BarrierSpent,
                        ..
                    }
            )
        })
        .map(|m| match m.event {
            ViewEvent::TurnStarted { seat } => format!("turn started {seat:?}"),
            ViewEvent::TurnEnded { seat } => format!("turn ended {seat:?}"),
            ViewEvent::AbilityFired { seat, card, .. } => {
                format!("fired {seat:?} {}", card.raw())
            }
            ViewEvent::Played { seat, card, .. } => format!("played {seat:?} {}", card.raw()),
            ViewEvent::Attacked { attacker, .. } => {
                format!("attacked {}", unit_name(&m.game, attacker))
            }
            ViewEvent::UnitDamaged { unit, amount } => {
                format!("damaged {} {amount}", unit_name(&m.game, unit))
            }
            ViewEvent::LeaderDamaged { seat, amount } => {
                format!("leader damaged {seat:?} {amount}")
            }
            ViewEvent::LeaderHealed { seat, amount } => {
                format!("healed {seat:?} {amount}")
            }
            ViewEvent::LeaderLifeSet { seat, life } => {
                format!("leader life {seat:?} {life}")
            }
            ViewEvent::LeaderMarksChanged { seat, change } => {
                format!("leader marks {seat:?} {change:?}")
            }
            ViewEvent::Destroyed { seat, card, .. } => {
                format!("destroyed {seat:?} {}", card.raw())
            }
            ViewEvent::Banished { seat, card, .. } => {
                format!("banished {seat:?} {}", card.raw())
            }
            ViewEvent::ReturnedToHand { seat, card, .. } => {
                format!("returned {seat:?} {}", card.raw())
            }
            ViewEvent::SentToCemetery { seat, card, .. } => {
                format!("sent to cemetery {seat:?} {}", card.raw())
            }
            ViewEvent::Entered { seat, card, .. } => {
                format!("entered {seat:?} {}", card.raw())
            }
            ViewEvent::Transformed { card, .. } => format!("transformed {}", card.raw()),
            ViewEvent::Evolved { unit, super_evolve } => {
                format!("evolved {} super={super_evolve}", unit_name(&m.game, unit))
            }
            ViewEvent::StatsChanged { unit, .. } => {
                format!("stats changed {}", unit_name(&m.game, unit))
            }
            ViewEvent::KeywordsChanged { unit, .. } => {
                format!("keywords changed {}", unit_name(&m.game, unit))
            }
            ViewEvent::CountdownChanged { unit, .. } => {
                format!("countdown changed {}", unit_name(&m.game, unit))
            }
            ViewEvent::SigilsChanged { unit } => {
                format!("sigils changed {}", unit_name(&m.game, unit))
            }
            ViewEvent::CrestGained { seat, card } => {
                format!("crest gained {seat:?} {}", card.raw())
            }
            ViewEvent::CrestLost { seat, card } => {
                format!("crest lost {seat:?} {}", card.raw())
            }
            ViewEvent::FaithChanged { seat, faith, value } => {
                format!("faith {seat:?} {} {value}", faith.raw())
            }
            ViewEvent::Drawn { seat, card } => {
                format!("drawn {seat:?} {}", card.truth.raw())
            }
            ViewEvent::AddedToHand { seat, card } => {
                format!("added {seat:?} {}", card.truth.raw())
            }
            ViewEvent::Burned { seat, card, .. } => {
                format!("burned {seat:?} {}", card.truth.raw())
            }
            ViewEvent::DeckOut { seat, bottom } => {
                format!("deck out {seat:?} {bottom:?}")
            }
            ViewEvent::PutInCemetery { seat, card } => {
                format!("put in cemetery {seat:?} {}", card.raw())
            }
            ViewEvent::CemeteryChanged { seat, amount } => {
                format!("cemetery {seat:?} {amount}")
            }
            ViewEvent::Discarded { seat, card } => {
                format!("discarded {seat:?} {}", card.truth.raw())
            }
            ViewEvent::BanishedFromHand { seat, count } => {
                format!("banished from hand {seat:?} {count}")
            }
            ViewEvent::HandReduced { seat, count } => {
                format!("hand reduced {seat:?} {count}")
            }
            ViewEvent::Fused {
                seat,
                card,
                materials,
            } => {
                format!("fused {seat:?} {} {materials}", card.raw())
            }
            ViewEvent::FusedTransformed { seat, card } => {
                format!("fused into {seat:?} {}", card.raw())
            }
            ViewEvent::Vanished { seat, card, .. } => {
                format!("vanished {seat:?} {}", card.raw())
            }
            ViewEvent::DeckCountChanged { seat, amount } => {
                format!("deck {seat:?} {amount}")
            }
            ViewEvent::DirectAbilityStarted { .. }
            | ViewEvent::AbilityEnded { .. }
            | ViewEvent::TextGranted { .. }
            | ViewEvent::LastWordsLost { .. } => unreachable!("filtered out above"),
        })
        .collect()
}
