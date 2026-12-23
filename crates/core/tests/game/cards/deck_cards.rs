//! デッキのカードへの効果のテストのカード。

pub(crate) use crate::common::*;
use cardsim_core::deck::Deck;
use cardsim_core::effect::Event;
use cardsim_core::state::deck_card_cost;
use cardsim_core::{
    Ability, CardDb, CardDef, CardFilter, CardId, CardKind, CostChange, Effect, Game, Seat,
    Trigger, TurnSide, Value, Watch,
};

/// (card:10334120)：場に出ると、自分のデッキにいるフォロワーのコストをすべて3下げる。
pub(crate) const LEO: u32 = 800;

/// 半分にするカード（(card:10244120) と同じ効果だけを持つ。適用する順番の確かめ）。
pub(crate) const HALVER: u32 = 801;

/// (card:10303210)：場に出たとき、デッキで重複しているカードを1枚ずつ残して消滅させる。
pub(crate) const SLATE: u32 = 802;

/// (card:10162130)：破壊されたとき、このバトルで破壊された自分のアミュレットのうち元のコストが最大のものからランダムに1枚選び、その同名のカードを1枚自分の場に出す。
pub(crate) const MIEVE: u32 = 803;

/// (card:10363112)：自分のターン終了時、体力4のフォロワーをデッキから1枚引く。
pub(crate) const CREST_ALLY: u32 = 804;

/// (card:10111140)：場に出たとき、コストXのフォロワーをデッキから1枚引く。
/// Xの値は自分の【コンボ】。
pub(crate) const GRASSHOPPER: u32 = 805;

/// アミュレット。コスト2（破壊されたアミュレット）。
pub(crate) const AMULET_TWO: u32 = 810;

/// アミュレット。コスト3（破壊されたアミュレット）。
pub(crate) const AMULET_THREE: u32 = 811;

/// アミュレット。コスト5（破壊されたアミュレット。2種類）。
pub(crate) const AMULET_FIVE_A: u32 = 812;

pub(crate) const AMULET_FIVE_B: u32 = 813;

/// フォロワー。コスト1・体力1（デッキの体力・コストの絞り）。
pub(crate) const FOLLOWER_1: u32 = 820;

/// フォロワー。コスト2・体力2。
pub(crate) const FOLLOWER_2: u32 = 821;

/// フォロワー。コスト3・体力3。
pub(crate) const FOLLOWER_3: u32 = 822;

/// フォロワー。コスト4・体力4（体力の絞りに適合する）。
pub(crate) const FOLLOWER_4: u32 = 823;

/// フォロワー。コスト5・体力5（デッキでの現在のコスト）。
pub(crate) const FOLLOWER_5: u32 = 824;

/// スペル。コスト6（デッキのコストが変わらないことの確かめ）。
pub(crate) const SPELL_SIX: u32 = 825;

pub(crate) fn follower(id: u32, cost: u8, life: i32, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("deck test {id}"),
        kind: CardKind::Follower,
        cost,
        atk: life,
        life,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn spell(id: u32, cost: u8, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("deck test {id}"),
        kind: CardKind::Spell,
        cost,
        abilities,
        ..Default::default()
    }
}

pub(crate) fn amulet(id: u32, cost: u8) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("deck test {id}"),
        kind: CardKind::Amulet,
        cost,
        ..Default::default()
    }
}

pub(crate) fn deck_cards_db() -> CardDb {
    let mut db = db();
    db.insert(follower(
        LEO,
        9,
        9,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::ModifyDeckCosts {
                filter: CardFilter {
                    kind: Some(CardKind::Follower),
                    ..CardFilter::ANY
                },
                change: CostChange::Add(-3),
            },
        )],
    ));
    db.insert(spell(
        HALVER,
        1,
        vec![Ability::new(Trigger::Spell, Effect::HalveDeckCosts)],
    ));
    db.insert(CardDef {
        id: CardId::new(SLATE),
        name: format!("deck test {SLATE}"),
        kind: CardKind::Amulet,
        cost: 3,
        abilities: vec![Ability::new(Trigger::Fanfare, Effect::DedupeDeck)],
        ..Default::default()
    });
    db.insert(follower(
        MIEVE,
        7,
        7,
        vec![Ability::new(
            Trigger::last_words(),
            Effect::SummonDestroyedAmulets {
                // 「元のコスト最大」なので上限は決めない（`max_cost` は最大値）。
                max_cost: u8::MAX,
                last_words: false,
                count: 1,
                distinct: false,
                highest_cost: true,
            },
        )],
    ));
    db.insert(CardDef {
        id: CardId::new(CREST_ALLY),
        name: format!("deck test {CREST_ALLY}"),
        kind: CardKind::Crest,
        countdown: Some(4),
        abilities: vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)),
            Effect::DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    life: Some(4),
                    ..CardFilter::ANY
                },
                1,
            ),
        )],
        ..Default::default()
    });
    db.insert(follower(
        GRASSHOPPER,
        3,
        1,
        vec![Ability::new(
            Trigger::Fanfare,
            Effect::DrawFiltered(
                CardFilter {
                    kind: Some(CardKind::Follower),
                    cost: Some(Box::new(Value::Combo)),
                    ..CardFilter::ANY
                },
                1,
            ),
        )],
    ));
    db.insert(amulet(AMULET_TWO, 2));
    db.insert(amulet(AMULET_THREE, 3));
    db.insert(amulet(AMULET_FIVE_A, 5));
    db.insert(amulet(AMULET_FIVE_B, 5));
    db.insert(follower(FOLLOWER_1, 1, 1, Vec::new()));
    db.insert(follower(FOLLOWER_2, 2, 2, Vec::new()));
    db.insert(follower(FOLLOWER_3, 3, 3, Vec::new()));
    db.insert(follower(FOLLOWER_4, 4, 4, Vec::new()));
    db.insert(follower(FOLLOWER_5, 5, 5, Vec::new()));
    db.insert(spell(SPELL_SIX, 6, Vec::new()));
    db
}

/// `hand` とデッキを渡し、PPを10にした先攻のメインの段階。
pub(crate) fn start(db: &CardDb, hand: &[u32], deck_cards: &[u32]) -> Game {
    let mut g = build_game(db, [deck(1, 30), deck(1, 30)], 29);
    let deck = Deck::new(deck_cards.iter().map(|&c| deck_card(&mut g, c)).collect());
    let me = player_mut(&mut g, Seat::First);
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &c)| make_hand_card(100 + i as u32, c))
        .collect();
    me.deck = deck;
    me.pp = 10;
    me.max_pp = 10;
    g
}

pub(crate) fn deck_costs(g: &Game, db: &CardDb) -> Vec<u8> {
    g.player(Seat::First)
        .deck
        .iter()
        .map(|h| deck_card_cost(h, db.get(h.card())))
        .collect()
}

pub(crate) fn hand_cards(g: &Game, seat: Seat) -> Vec<u32> {
    g.player(seat).hand.iter().map(|h| h.card().raw()).collect()
}
