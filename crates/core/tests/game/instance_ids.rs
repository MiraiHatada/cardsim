//! 個体のID：生成時の割り当てと、領域をまたぐときの振り直し [arch:reserve-state.instance-id]。

use std::collections::BTreeSet;

use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDef, CardId, CardKind, ChoiceFilter, Effect, Game, Keywords, Pick,
    ReserveCard, Seat, Trigger,
};

/// その席の手札・デッキ・場・クレストにある個体のID。
fn ids_of(game: &Game, seat: Seat) -> Vec<u32> {
    let p = game.player(seat);
    p.hand
        .iter()
        .map(|h| h.id.0)
        .chain(p.deck.iter().map(|h| h.id.0))
        .chain(p.board.iter().map(|u| u.id.0))
        .chain(p.leader_area.crests.iter().map(|c| c.id.0))
        .collect()
}

/// その席の手札とデッキにある `(InstanceId, CardId)` の集合。
fn numbered(game: &Game, seat: Seat) -> BTreeSet<(u32, u32)> {
    let p = game.player(seat);
    p.hand
        .iter()
        .chain(p.deck.iter())
        .map(|h| (h.id.0, h.card.raw()))
        .collect()
}

/// 40枚ずつの初期リスト。番号は0から、プレイヤー1・プレイヤー2の順。
#[test]
fn initial_numbers_do_not_depend_on_the_order_of_the_list() {
    let db = db();
    let mut cards = Vec::new();
    for &id in &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
        for _ in 0..4 {
            cards.push(CardId::new(id));
        }
    }
    let mut reversed = cards.clone();
    reversed.reverse();
    let a = Game::new(&db, [cards.clone(), cards], 5).unwrap();
    let b = Game::new(&db, [reversed.clone(), reversed], 5).unwrap();
    for seat in [Seat::First, Seat::Second] {
        assert_eq!(
            numbered(&a, seat),
            numbered(&b, seat),
            "the same list in a different order numbers the same cards ({seat:?})"
        );
    }
    let first: BTreeSet<u32> = ids_of(&a, Seat::First).into_iter().collect();
    assert_eq!(first, (0..44).collect(), "player 1 gets 0..44");
    let second: BTreeSet<u32> = ids_of(&a, Seat::Second).into_iter().collect();
    assert_eq!(second, (44..88).collect(), "player 2 gets 44..88");
}

/// 手札とデッキの間を移ってもIDは変わらない [rule:hand-to-deck.keeps]。
#[test]
fn mulligan_and_draw_keep_the_identity() {
    let db = db();
    let mut g = Game::new(&db, [deck(1, 40), deck(2, 40)], 3).unwrap();
    g.step(&db, Action::Mulligan { swap: 0b0101 }).unwrap();
    g.step(&db, Action::Mulligan { swap: 0b1010 }).unwrap();
    // 先攻の1ターン目のドロー。初期リストの番号だけで足りる。
    let ids: Vec<u32> = ids_of(&g, Seat::First)
        .into_iter()
        .chain(ids_of(&g, Seat::Second))
        .collect();
    assert!(
        ids.iter().all(|&id| id < 80),
        "no id is given by a mulligan or a draw"
    );
    let unique: BTreeSet<u32> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique.len(), "every card has its own id");
}

/// 手札からのプレイで、場に出るユニットは新しいIDを持つ。
#[test]
fn a_play_from_hand_gets_a_new_identity() {
    let db = db();
    let mut g = build_game(&db, [deck(1, 40), deck(2, 40)], 4);
    let hand_id = g.player(Seat::First).hand[0].id;
    let initial: BTreeSet<u32> = ids_of(&g, Seat::First).into_iter().collect();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let unit = &g.player(Seat::First).board[0];
    assert_eq!(unit.card, CardId::new(1));
    assert_ne!(unit.id, hand_id, "the unit is a new individual");
    assert!(
        !initial.contains(&unit.id.0),
        "the unit's id is not one of the hand's"
    );
}

/// 場のユニットが手札に戻ると、新しいIDのカードになる。
#[test]
fn a_card_returned_to_hand_gets_a_new_identity() {
    let db = crate::cards::zone_moves::mech_db();
    let mut g = crate::cards::zone_moves::setup(&db, &[crate::cards::zone_moves::BOUNCE_OWN]);
    let id = g.alloc_id();
    let unit = make_unit_with_id(id, 1, CardKind::Follower, 1, 1, Keywords::NONE, 0);
    player_mut(&mut g, Seat::First).board.push(unit);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let returned = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(1))
        .expect("the follower is back in the hand");
    assert_ne!(returned.id, id, "the card in the hand is a new individual");
}

/// 手札から場に出した後も、解決中の「これ」は新しいIDを指す（【ファンファーレ】が働く）。
#[test]
fn this_points_at_the_played_card_after_its_identity_changes() {
    let db = crate::cards::counted_values::counted_values_db();
    let mut g =
        crate::cards::counted_values::start(&db, &[crate::cards::counted_values::DESTROYER]);
    // 他のカード2枚（フォロワー1・アミュレット1）。
    let id = g.alloc_id();
    player_mut(&mut g, Seat::First).board.push(make_unit(
        id.0,
        1,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        0,
    ));
    let id = g.alloc_id();
    player_mut(&mut g, Seat::First).board.push(make_unit(
        id.0,
        9,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
    ));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let played = g.player(Seat::First).board.last().expect("the played card");
    assert_eq!(
        played.card,
        CardId::new(crate::cards::counted_values::DESTROYER)
    );
    assert_eq!(
        (played.atk, played.life),
        (6, 6),
        "X counts the two other cards"
    );
}

/// 手札から場に出した後も、選んだカードの「それ」は新しいIDを指す。
#[test]
fn put_from_hand_reassigns_the_chosen_card_for_later_steps() {
    const PUT_AND_BUFF: u32 = 20;
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(PUT_AND_BUFF),
        name: "put from hand and buff the chosen card".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![
            Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::PutFromHand(0),
                    Effect::Buff(Target::Chosen(0), 1, 1),
                ]),
            )
            .choose(ChoiceFilter::AllyHandFollower, 1),
        ],
        ..Default::default()
    });
    let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 6);
    let spell = ReserveCard::new(g.alloc_id(), CardId::new(PUT_AND_BUFF));
    let follower = ReserveCard::new(g.alloc_id(), CardId::new(1));
    let follower_id = follower.id;
    let me = player_mut(&mut g, Seat::First);
    me.pp = 10;
    me.hand = vec![spell, follower];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let unit = g.player(Seat::First).board.last().expect("the put unit");
    assert_eq!(unit.card, CardId::new(1));
    assert_ne!(unit.id, follower_id, "the unit is a new individual");
    assert_eq!(
        (unit.atk, unit.life),
        (2, 2),
        "the buff still points at the put card"
    );
}

/// 生成・コピー・デッキへの追加で作った個体も、作った時点でIDを持つ。
#[test]
fn created_cards_get_new_identities() {
    const CREATE: u32 = 21;
    const COPY: u32 = 22;
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(CREATE),
        name: "summon and add to the deck".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(CardId::new(1), 1.into()),
                Effect::AddToDeck(CardId::new(2), 2),
            ]),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(COPY),
        name: "copy the hand".to_string(),
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Spell, Effect::CopyHandLeft(1))],
        ..Default::default()
    });
    let mut g = build_game(&db, [deck(1, 30), deck(1, 30)], 7);
    let create = ReserveCard::new(g.alloc_id(), CardId::new(CREATE));
    let copy = ReserveCard::new(g.alloc_id(), CardId::new(COPY));
    let copied = ReserveCard::new(g.alloc_id(), CardId::new(1));
    let copied_id = copied.id;
    let me = player_mut(&mut g, Seat::First);
    me.pp = 10;
    me.hand = vec![create, copy, copied];
    let initial: BTreeSet<u32> = ids_of(&g, Seat::First).into_iter().collect();

    // 召喚とデッキへの追加。
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let unit = g
        .player(Seat::First)
        .board
        .last()
        .expect("the summoned unit");
    assert!(
        !initial.contains(&unit.id.0),
        "the summoned unit has a new id"
    );
    let added: Vec<u32> = g
        .player(Seat::First)
        .deck
        .iter()
        .filter(|h| h.card == CardId::new(2))
        .map(|h| h.id.0)
        .collect();
    assert_eq!(added.len(), 2, "two cards are added to the deck");
    assert!(
        added.iter().all(|id| !initial.contains(id)),
        "the added cards have new ids"
    );
    assert_ne!(added[0], added[1], "each added card has its own id");

    // 手札のコピー。
    let copy_index = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card == CardId::new(COPY))
        .expect("the copy spell is still in the hand");
    g.step(&db, Action::Play { hand: copy_index }).unwrap();
    let made = g
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(1) && h.id != copied_id)
        .expect("the copy is in the hand");
    assert!(!initial.contains(&made.id.0), "the copy has a new id");
}
