//! 隠れた領域の記録：封の仕方、積む所、乱数の公開性。

use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardFilter, CardId, CardKind, ChoiceFilter, Deck,
    Effect, EnterSource, Event, Game, GroupRef, HandOrigin, InstanceId, Keywords, Latent, LeaveTo,
    Narrow, Picker, RandomClass, ReserveMutation, ReserveZone, Seat, SeatSet, Selector, SetupError,
    Trigger, Value, Watch, Zone,
};

use crate::common::{build_game, deck, player_mut};
use cardsim_core::effect;

const FOLLOWER: u32 = 1;
const DRAW_ONE: u32 = 2;
/// 自分の手札1枚を選び、コストを-1するスペル。
const PICK_AND_COST_DOWN: u32 = 3;
/// 自分の手札からランダムに1枚を覚え、コストを-1するスペル。
const RANDOM_AND_COST_DOWN: u32 = 4;
/// 手札で働き、何もしない能力を持つフォロワー。
const HAND_TRIGGER: u32 = 5;
/// 手札で働き、自身のコストを-1するフォロワー。
const HAND_COST: u32 = 6;
/// 自分の手札のフォロワーすべてにキーワードを与えるスペル。
const GRANT_HAND: u32 = 7;
/// 自分の手札のフォロワーすべてを変身させるスペル。
const TRANSFORM_HAND: u32 = 8;
/// 自分の手札の左端1枚のコピーを手札に加えるスペル。
const COPY_HAND_LEFT: u32 = 9;
/// コスト3のフォロワー。
const HEAVY: u32 = 10;
/// 自分のデッキから元のコストが2以下のカードをすべて消滅させるスペル。
const BANISH_CHEAP: u32 = 11;
/// 自分のデッキに同名のカードを1枚ずつ残し、残りを消滅させるスペル。
const DEDUPE: u32 = 12;
/// 自分の手札のコストが最小のカードから1枚を乱数で消滅させるスペル。
const BANISH_CHEAPEST_HAND: u32 = 13;
/// 自分の手札の左から3枚のコピーを手札に加えるスペル。
const COPY_HAND_THREE: u32 = 14;
/// 自分の手札の元のコストが2以下のカードをすべて捨てるスペル。
const DISCARD_CHEAP: u32 = 15;
/// 自分の手札の元のコストが2以下のカードから1枚を乱数で捨て、捨てたら1枚引くスペル。
const DISCARD_RANDOM_CHEAP: u32 = 16;

fn def(id: u32, kind: CardKind, abilities: Vec<Ability>) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("trace test {id}"),
        kind,
        cost: 1,
        atk: 1,
        life: 1,
        abilities,
        ..Default::default()
    }
}

fn trace_db() -> CardDb {
    let mut db = CardDb::new();
    for card in [
        def(FOLLOWER, CardKind::Follower, Vec::new()),
        def(
            DRAW_ONE,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::Draw(Value::Const(1)))],
        ),
        def(
            PICK_AND_COST_DOWN,
            CardKind::Spell,
            vec![
                Ability::new(
                    Trigger::Spell,
                    Effect::ModifyCost(EffectTarget::Chosen(0), -1),
                )
                .choose(ChoiceFilter::AllyHandCard, 1),
            ],
        ),
        def(
            RANDOM_AND_COST_DOWN,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Seq(vec![
                    Effect::Remember(EffectTarget::RandomAllyHandCardsMatching(
                        CardFilter::ANY,
                        1,
                    )),
                    Effect::ModifyCost(EffectTarget::Remembered, -1),
                ]),
            )],
        ),
        def(
            GRANT_HAND,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Grant(EffectTarget::AllyHandFollowers, Keywords::BANE.into()),
            )],
        ),
        def(
            TRANSFORM_HAND,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::Transform(EffectTarget::AllyHandFollowers, CardId::new(FOLLOWER)),
            )],
        ),
        def(
            COPY_HAND_LEFT,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::CopyHandLeft(1))],
        ),
        CardDef {
            cost: 3,
            ..def(HEAVY, CardKind::Follower, Vec::new())
        },
        def(
            BANISH_CHEAP,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::BanishDeck(banish_cheap_filter()),
            )],
        ),
        def(
            DEDUPE,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::DedupeDeck)],
        ),
        def(
            BANISH_CHEAPEST_HAND,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::BanishCheapestHandCard)],
        ),
        def(
            COPY_HAND_THREE,
            CardKind::Spell,
            vec![Ability::new(Trigger::Spell, Effect::CopyHandLeft(3))],
        ),
        def(
            DISCARD_CHEAP,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::DiscardHandMatching(banish_cheap_filter()),
            )],
        ),
        def(
            DISCARD_RANDOM_CHEAP,
            CardKind::Spell,
            vec![Ability::new(
                Trigger::Spell,
                Effect::DiscardRandomHandMatching {
                    filter: banish_cheap_filter(),
                    then: Box::new(Effect::Draw(Value::Const(1))),
                },
            )],
        ),
    ] {
        db.insert(card);
    }
    db
}

fn banish_cheap_filter() -> CardFilter {
    CardFilter {
        max_original_cost: Some(2),
        ..CardFilter::ANY
    }
}

/// 自分のデッキを `deck` にして `spell` を使う。使用後のゲーム、使用前のデッキの個体ID、選択とデッキからの退出の記録を返す。
fn deck_banish_events(deck: &[u32], spell: u32) -> (Game, Vec<InstanceId>, Vec<Event>) {
    let db = trace_db();
    let mut g = game(&db, &[spell]);
    player_mut(&mut g, Seat::First).deck = deck
        .iter()
        .enumerate()
        .map(|(i, &card)| crate::common::make_hand_card(800 + i as u32, card))
        .collect();
    let ids = g
        .player(Seat::First)
        .deck
        .iter()
        .map(|card| card.id)
        .collect();
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let recorded = events(&g)[before..]
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Pick { .. }
                    | Event::Leave {
                        from: ReserveZone::Deck,
                        ..
                    }
            )
        })
        .map(|&event| event.clone())
        .collect();
    (g, ids, recorded)
}

/// `Pick` で `from` から選んだ個体は非公開。1枚以上なら直後の `Leave` に同じ個体の消滅をまとめて記録する。
fn assert_banished_by_one_pick(recorded: &[Event], from: &Selector, picked: &[InstanceId]) {
    let [pick, rest @ ..] = recorded else {
        panic!("no pick: {recorded:?}");
    };
    let Event::Pick {
        from: selector,
        count,
        by,
        picked: chosen,
        leaves,
        ..
    } = pick
    else {
        panic!("the first event is not a pick: {pick:?}");
    };
    assert_eq!(selector, from);
    // 消滅した枚数はデッキの枚数の変化から両者に分かる。
    assert_eq!(*count, Latent::public(picked.len()));
    assert!(leaves);
    assert_eq!(*by, Picker::Effect(Seat::First));
    assert_eq!(chosen.truth, picked);
    assert_eq!(chosen.known_to, SeatSet::NONE);
    if picked.is_empty() {
        assert_eq!(rest, [], "nothing leaves the deck");
        return;
    }
    let [
        Event::Leave {
            to: LeaveTo::Banished,
            cards,
            kinds,
            ..
        },
    ] = rest
    else {
        panic!("one leave after the pick: {rest:?}");
    };
    assert_eq!(cards.truth, picked);
    assert_eq!(cards.known_to, SeatSet::NONE);
    assert_eq!(kinds.known_to, SeatSet::NONE);
}

/// 自分のデッキからカードを選ぶ条件。
fn deck_selector(filter: CardFilter, narrow: Narrow) -> Selector {
    Selector::Zone {
        seat: Seat::First,
        zone: ReserveZone::Deck,
        filter: Box::new(filter),
        narrow,
    }
}

/// 自分の手札からカードを選ぶ条件。
fn hand_selector(filter: CardFilter, narrow: Narrow) -> Selector {
    Selector::Zone {
        seat: Seat::First,
        zone: ReserveZone::Hand,
        filter: Box::new(filter),
        narrow,
    }
}

/// 手札を `hand` にして左端のスペルを使う。
/// 使用後のゲーム、使用前の手札のうちスペルを除く個体ID、選択・手札からの退出・手札へのコピーの記録を返す。
fn hand_spell_events(hand: &[u32]) -> (Game, Vec<InstanceId>, Vec<Event>) {
    let db = trace_db();
    let mut g = game(&db, hand);
    let ids = g.player(Seat::First).hand[1..]
        .iter()
        .map(|card| card.id)
        .collect();
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let recorded = events(&g)[before..]
        .iter()
        .filter(|event| match event {
            Event::Pick { .. } => true,
            Event::Leave { to, from, .. } => *from == ReserveZone::Hand && *to != LeaveTo::Played,
            Event::Enter { source, .. } => matches!(source, EnterSource::CopyOf { .. }),
            _ => false,
        })
        .map(|&event| event.clone())
        .collect();
    (g, ids, recorded)
}

/// 手札から選んだ個体は持ち主だけが知り、枚数は両者が知ることを確かめる。選んだ個体とまとまりを返す。
fn assert_hand_pick(
    event: &Event,
    from: &Selector,
    by: Picker,
    count: usize,
    leaves: bool,
) -> (Vec<InstanceId>, GroupRef) {
    let Event::Pick {
        from: selector,
        count: recorded_count,
        by: picker,
        out,
        picked,
        leaves: recorded_leaves,
        ..
    } = event
    else {
        panic!("not a pick: {event:?}");
    };
    assert_eq!(selector, from);
    assert_eq!(*picker, by);
    assert_eq!(*recorded_count, Latent::public(count));
    assert_eq!(picked.truth.len(), count);
    assert_eq!(picked.known_to, SeatSet::of(Seat::First));
    assert_eq!(*recorded_leaves, leaves);
    (picked.truth.clone(), *out)
}

/// 手札から出た個体が `ids` と一致し、個体と種類を知るのが持ち主だけであることを確かめる。
fn assert_hand_leave(event: &Event, to: LeaveTo, ids: &[InstanceId]) {
    let Event::Leave {
        to: destination,
        from: ReserveZone::Hand,
        cards,
        kinds,
        ..
    } = event
    else {
        panic!("not a leave from the hand: {event:?}");
    };
    assert_eq!(*destination, to);
    assert_eq!(cards.truth, ids);
    assert_eq!(cards.known_to, SeatSet::of(Seat::First));
    assert_eq!(kinds.known_to, SeatSet::of(Seat::First));
}

#[test]
fn a_banish_of_the_cheapest_hand_card_picks_at_random_among_the_cheapest_and_leaves() {
    let (g, ids, recorded) = hand_spell_events(&[BANISH_CHEAPEST_HAND, HEAVY, FOLLOWER, FOLLOWER]);
    let [pick, leave] = &recorded[..] else {
        panic!("a pick and a leave: {recorded:?}");
    };
    let from = hand_selector(CardFilter::ANY, Narrow::LowestCost);
    let (picked, _) = assert_hand_pick(pick, &from, Picker::Random(Seat::First), 1, true);
    assert!(ids[1..].contains(&picked[0]), "a card of the lowest cost");
    assert_hand_leave(leave, LeaveTo::Banished, &picked);
    assert_eq!(g.player(Seat::First).hand.len(), 2);
}

#[test]
fn a_banish_of_the_cheapest_card_of_an_empty_hand_records_an_empty_pick() {
    let (_, _, recorded) = hand_spell_events(&[BANISH_CHEAPEST_HAND]);
    let [pick] = &recorded[..] else {
        panic!("only a pick: {recorded:?}");
    };
    let from = hand_selector(CardFilter::ANY, Narrow::LowestCost);
    assert_hand_pick(pick, &from, Picker::Random(Seat::First), 0, true);
}

#[test]
fn a_copy_of_the_leftmost_hand_cards_is_picked_once_before_copying() {
    // 左から3枚を写すが手札は2枚。コピーが右に加わっても、写すのは元の2枚だけ。
    let (g, ids, recorded) = hand_spell_events(&[COPY_HAND_THREE, HEAVY, FOLLOWER]);
    let [pick, first, second] = &recorded[..] else {
        panic!("a pick and two copies: {recorded:?}");
    };
    let from = hand_selector(CardFilter::ANY, Narrow::Leftmost(3));
    let (picked, group) = assert_hand_pick(pick, &from, Picker::Effect(Seat::First), 2, false);
    assert_eq!(picked, ids);
    for (index, copy) in [first, second].into_iter().enumerate() {
        let Event::Enter {
            source: EnterSource::CopyOf { from, of },
            ..
        } = copy
        else {
            panic!("not a copy: {copy:?}");
        };
        assert_eq!(*from, Selector::Element { group, index });
        assert_eq!(of.truth, [ids[index]]);
        assert_eq!(of.known_to, SeatSet::of(Seat::First));
    }
    assert_eq!(g.player(Seat::First).hand.len(), 4);
}

#[test]
fn a_copy_of_the_leftmost_cards_of_an_empty_hand_records_an_empty_pick() {
    let (_, _, recorded) = hand_spell_events(&[COPY_HAND_THREE]);
    let [pick] = &recorded[..] else {
        panic!("only a pick: {recorded:?}");
    };
    let from = hand_selector(CardFilter::ANY, Narrow::Leftmost(3));
    assert_hand_pick(pick, &from, Picker::Effect(Seat::First), 0, false);
}

#[test]
fn a_discard_of_matching_hand_cards_picks_them_all_and_leaves() {
    let (_, ids, recorded) = hand_spell_events(&[DISCARD_CHEAP, FOLLOWER, HEAVY, FOLLOWER]);
    let [pick, leave] = &recorded[..] else {
        panic!("a pick and a leave: {recorded:?}");
    };
    let from = hand_selector(banish_cheap_filter(), Narrow::All);
    let (picked, _) = assert_hand_pick(pick, &from, Picker::Effect(Seat::First), 2, true);
    assert_eq!(picked, [ids[0], ids[2]]);
    assert_hand_leave(leave, LeaveTo::Cemetery, &picked);
}

#[test]
fn a_discard_that_matches_nothing_records_an_empty_pick() {
    let (_, _, recorded) = hand_spell_events(&[DISCARD_CHEAP, HEAVY]);
    let [pick] = &recorded[..] else {
        panic!("only a pick: {recorded:?}");
    };
    let from = hand_selector(banish_cheap_filter(), Narrow::All);
    assert_hand_pick(pick, &from, Picker::Effect(Seat::First), 0, true);
}

#[test]
fn a_random_discard_of_a_matching_card_picks_one_and_leaves() {
    let (g, ids, recorded) = hand_spell_events(&[DISCARD_RANDOM_CHEAP, HEAVY, FOLLOWER]);
    let [pick, leave] = &recorded[..] else {
        panic!("a pick and a leave: {recorded:?}");
    };
    let from = hand_selector(banish_cheap_filter(), Narrow::All);
    let (picked, _) = assert_hand_pick(pick, &from, Picker::Random(Seat::First), 1, true);
    assert_eq!(picked, [ids[1]]);
    assert_hand_leave(leave, LeaveTo::Cemetery, &picked);
    // 捨てたので1枚引く。
    assert_eq!(g.player(Seat::First).hand.len(), 2);
}

#[test]
fn a_random_discard_that_matches_nothing_records_an_empty_pick_and_draws_nothing() {
    let (g, _, recorded) = hand_spell_events(&[DISCARD_RANDOM_CHEAP, HEAVY]);
    let [pick] = &recorded[..] else {
        panic!("only a pick: {recorded:?}");
    };
    let from = hand_selector(banish_cheap_filter(), Narrow::All);
    assert_hand_pick(pick, &from, Picker::Random(Seat::First), 0, true);
    assert_eq!(g.player(Seat::First).hand.len(), 1);
}

#[test]
fn a_deck_banish_is_one_pick_of_every_matching_card_and_one_leave() {
    let (g, ids, recorded) = deck_banish_events(&[FOLLOWER, HEAVY, FOLLOWER], BANISH_CHEAP);
    let from = deck_selector(banish_cheap_filter(), Narrow::All);
    assert_banished_by_one_pick(&recorded, &from, &[ids[0], ids[2]]);
    assert_eq!(g.player(Seat::First).deck.len(), 1);
}

#[test]
fn a_deck_banish_that_matches_nothing_records_an_empty_pick() {
    let (g, _, recorded) = deck_banish_events(&[HEAVY, HEAVY], BANISH_CHEAP);
    let from = deck_selector(banish_cheap_filter(), Narrow::All);
    assert_banished_by_one_pick(&recorded, &from, &[]);
    assert_eq!(g.player(Seat::First).deck.len(), 2);
}

#[test]
fn a_dedupe_is_one_pick_of_the_extra_copies_and_one_leave() {
    let deck = [FOLLOWER, HEAVY, FOLLOWER, FOLLOWER, HEAVY];
    let (g, ids, recorded) = deck_banish_events(&deck, DEDUPE);
    // カードIDと状態が同じなら個体IDが最小の個体を残すので、`FOLLOWER` と `HEAVY` がそれぞれ先頭の1枚だけ残る。
    let from = deck_selector(CardFilter::ANY, Narrow::Duplicates);
    assert_banished_by_one_pick(&recorded, &from, &[ids[2], ids[3], ids[4]]);
    assert_eq!(g.player(Seat::First).deck.len(), 2);
}

#[test]
fn a_dedupe_without_duplicates_records_an_empty_pick() {
    let (g, _, recorded) = deck_banish_events(&[FOLLOWER, HEAVY], DEDUPE);
    let from = deck_selector(CardFilter::ANY, Narrow::Duplicates);
    assert_banished_by_one_pick(&recorded, &from, &[]);
    assert_eq!(g.player(Seat::First).deck.len(), 2);
}

/// 合法手で選ばずに枠に直接書き込むと `Pick` が記録されない。封をした対局では札を動かすときに `debug_assert!` で検出する。
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a sealed game moves only recorded picks")]
fn a_sealed_game_refuses_to_discard_a_slot_without_a_recorded_pick() {
    const DISCARD_CHOSEN: u32 = 44;
    let mut db = trace_db();
    db.insert(def(
        DISCARD_CHOSEN,
        CardKind::Spell,
        vec![
            Ability::new(Trigger::Spell, Effect::Discard(0)).choose(ChoiceFilter::AllyHandCard, 1),
            // 2つ目の枠を合法手で埋めて選択を終える。
            Ability::new(
                Trigger::Spell,
                Effect::ModifyCost(EffectTarget::Chosen(0), -1),
            )
            .choose(ChoiceFilter::AllyHandCard, 1),
        ],
    ));
    let mut g = game(&db, &[DISCARD_CHOSEN, FOLLOWER, FOLLOWER]);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let id = g.player(Seat::First).hand[0].id;
    g.pending.as_mut().expect("choosing").slots[0].picked = vec![id];
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("the second slot");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a sealed game moves only recorded picks")]
fn a_sealed_game_refuses_to_fuse_materials_without_a_recorded_pick() {
    use cardsim_core::{FusionFilter, Tribes};
    const FUSE_CARD: u32 = 45;
    let mut db = trace_db();
    db.insert(def(
        FUSE_CARD,
        CardKind::Follower,
        vec![
            Ability::new(Trigger::Fused, Effect::Seq(Vec::new())).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                9,
            ),
        ],
    ));
    let mut g = game(&db, &[FUSE_CARD, FOLLOWER]);
    g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
    let material = g.player(Seat::First).hand[1].id;
    g.pending.as_mut().expect("choosing").slots[0].picked = vec![material];
    g.step(&db, Action::Choose(cardsim_core::Pick::Done))
        .expect("done");
}

/// 手札を `hand` にして `Phase::Main(Seat::First)` の、封をしたゲーム。
fn game(db: &CardDb, hand: &[u32]) -> Game {
    let decks = [deck(FOLLOWER, 30), deck(FOLLOWER, 30)];
    let mut g = build_game(db, decks, 7);
    let me = player_mut(&mut g, Seat::First);
    me.max_pp = 10;
    me.pp = 10;
    me.hand = hand
        .iter()
        .enumerate()
        .map(|(i, &card)| crate::common::make_hand_card(900 + i as u32, card))
        .collect();
    g
}

fn events(game: &Game) -> Vec<&Event> {
    game.trace().expect("sealed").events().collect()
}

fn trace_len(game: &Game) -> usize {
    game.trace().expect("sealed").len()
}

#[test]
fn new_seals_the_trace_with_the_initial_lists() {
    let db = trace_db();
    let g = build_game(&db, [deck(FOLLOWER, 10), deck(DRAW_ONE, 10)], 1);
    let events = events(&g);
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::Enter {
                source: cardsim_core::EnterSource::Initial { .. },
                ..
            }
        )),
        "the initial lists are recorded"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            Event::Random {
                class: cardsim_core::RandomClass::Constrained,
                ..
            }
        )),
        "the opening draws record the values they chose"
    );
    assert!(
        events.iter().any(|event| matches!(event, Event::Enter { zone, .. } if *zone == cardsim_core::ReserveZone::Hand)),
        "the opening hand is recorded"
    );
}

#[test]
fn seal_setup_declares_the_current_hand_and_deck() {
    let db = trace_db();
    let g = build_game(&db, [deck(FOLLOWER, 10), deck(FOLLOWER, 10)], 1);
    // 封をしていない盤面（`detach_with_seed` の結果）から始める。
    let mut g = g;
    g.detach_with_seed(3);
    assert!(!g.is_sealed());
    assert!(g.trace().is_none());
    g.seal_setup(&db).expect("initial states seal");
    assert!(g.is_sealed());
    assert_eq!(g.seal_setup(&db), Err(SetupError::AlreadySealed));
}

#[test]
fn seal_setup_refuses_a_changed_reserve_state() {
    let db = trace_db();
    let mut g = build_game(&db, [deck(FOLLOWER, 10), deck(FOLLOWER, 10)], 1);
    g.detach_with_seed(5);
    g.players[Seat::Second.index()].hand[0].state_mut().atk_mod = 1;
    assert_eq!(
        g.seal_setup(&db),
        Err(SetupError::ChangedSetup {
            seat: Seat::Second,
            zone: cardsim_core::ReserveZone::Hand,
        })
    );
    assert!(!g.is_sealed(), "a refused setup does not seal");
}

#[test]
fn an_unsealed_board_records_nothing() {
    let db = trace_db();
    let mut g = build_game(&db, [deck(FOLLOWER, 30), deck(FOLLOWER, 30)], 1);
    g.detach_with_seed(11);
    g.step(&db, Action::EndTurn).expect("end the turn");
    assert!(g.trace().is_none());
    assert!(!g.is_sealed());
}

#[test]
fn drawing_is_recorded_as_a_drawn_enter() {
    let db = trace_db();
    let mut g = game(&db, &[DRAW_ONE, FOLLOWER]);
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 })
        .expect("play the draw");
    let after = events(&g);
    let drawn: Vec<_> = after[before..]
        .iter()
        .filter(|event| {
            matches!(
                event,
                Event::Enter {
                    source: cardsim_core::EnterSource::Drawn { .. },
                    zone: cardsim_core::ReserveZone::Hand,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(drawn.len(), 1, "the drawn card is one enter");
    let Event::Enter { cards, .. } = drawn[0] else {
        unreachable!()
    };
    assert_eq!(
        cards.known_to,
        SeatSet::of(Seat::First),
        "only the owner knows"
    );
}

#[test]
fn a_hand_pick_is_recorded_as_a_pick_and_the_mutation_points_into_it() {
    let db = trace_db();
    let mut g = game(&db, &[PICK_AND_COST_DOWN, FOLLOWER, DRAW_ONE]);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert_eq!(g.phase, cardsim_core::Phase::Choosing(Seat::First));
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose a hand card");
    let events = events(&g);
    let pick = events
        .iter()
        .find_map(|event| match event {
            Event::Pick {
                by,
                picked,
                out,
                required,
                ..
            } => Some((by, picked, out, required)),
            _ => None,
        })
        .expect("a hand pick is recorded");
    assert_eq!(*pick.0, Picker::Player(Seat::First));
    assert_eq!(pick.1.known_to, SeatSet::of(Seat::First));
    assert!(*pick.3, "the spell needs the choice to be made");
    let group = *pick.2;
    let mutation = events
        .iter()
        .find_map(|event| match event {
            Event::Mutate { at, op, .. } if *op == cardsim_core::ReserveMutation::AddCost(-1) => {
                Some(at)
            }
            _ => None,
        })
        .expect("the cost change is recorded");
    assert_eq!(
        *mutation,
        Selector::Group(group),
        "the mutation points into the pick"
    );
}

#[test]
fn a_random_hand_pick_is_recorded_as_a_pick_by_the_random() {
    let db = trace_db();
    let mut g = game(&db, &[RANDOM_AND_COST_DOWN, FOLLOWER, DRAW_ONE]);
    let start = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let events = events(&g);
    let pick = events
        .iter()
        .find_map(|event| match event {
            Event::Pick { by, from, .. } => Some((by, from)),
            _ => None,
        })
        .expect("the random hand pick is recorded");
    assert_eq!(*pick.0, Picker::Random(Seat::First));
    assert!(matches!(
        pick.1,
        Selector::Zone { zone, .. } if *zone == cardsim_core::ReserveZone::Hand
    ));
    let class = events
        .iter()
        .skip(start)
        .find_map(|event| match event {
            Event::Random { class, .. } => Some(*class),
            _ => None,
        })
        .expect("the hand pick is a random event");
    assert_eq!(
        class,
        RandomClass::Private,
        "a hand pick is known to its owner only"
    );
    let mutation = events
        .iter()
        .find_map(|event| match event {
            Event::Mutate { at, op, .. } if *op == cardsim_core::ReserveMutation::AddCost(-1) => {
                Some(at)
            }
            _ => None,
        })
        .expect("the cost change is recorded");
    assert!(
        matches!(mutation, Selector::Group(_)),
        "the mutation points into the pick: {mutation:?}"
    );
}

#[test]
fn a_detached_board_is_not_sealed_even_after_playing() {
    let db = trace_db();
    let mut g = game(&db, &[DRAW_ONE, FOLLOWER]);
    let mut candidate = g.clone();
    candidate.detach_with_seed(1);
    candidate.step(&db, Action::Play { hand: 0 }).expect("play");
    assert!(candidate.trace().is_none());
    // 元の対局の記録はそのまま。
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    assert!(trace_len(&g) > before);
}

#[test]
fn every_selector_points_into_a_group_recorded_before_it() {
    // 積まれた当て先は、それより前の出来事が作ったまとまりだけを指す（記録の走査）。
    let db = trace_db();
    let mut g = game(
        &db,
        &[PICK_AND_COST_DOWN, RANDOM_AND_COST_DOWN, FOLLOWER, DRAW_ONE],
    );
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose");
    for _ in 0..4 {
        if g.is_over() {
            break;
        }
        let actions = g.legal_actions(&db);
        g.step(&db, actions[0]).expect("a legal action");
    }
    let mut groups: Vec<cardsim_core::GroupRef> = Vec::new();
    let mut checked = 0usize;
    for event in events(&g) {
        let selectors: Vec<&Selector> = match event {
            Event::Enter { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Pick { from, out, .. } => {
                let from = vec![from];
                groups.push(*out);
                from
            }
            Event::Gathered { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Transform { out, .. } => {
                groups.push(*out);
                Vec::new()
            }
            Event::HandGroupQueued { group, .. } => {
                groups.push(*group);
                Vec::new()
            }
            Event::Mutate { at, .. } => vec![at],
            _ => Vec::new(),
        };
        for selector in selectors {
            checked += 1;
            match selector {
                Selector::Zone { .. } | Selector::Choice { .. } | Selector::FuseTarget { .. } => {}
                Selector::Group(group) => assert!(
                    groups.contains(group),
                    "the selector points into a later group: {group:?}"
                ),
                Selector::Element { group, .. } => assert!(
                    groups.contains(group),
                    "the selector points into a later group: {group:?}"
                ),
            }
        }
    }
    assert!(checked > 0, "the game must record selectors");
}

#[test]
fn a_fusion_target_is_not_its_own_material_candidate() {
    // 【融合】の対象が素材の条件にも適合する盤面。
    // 実際の候補からは対象自身が除かれ、記録の `Pick.from` も同じ集合になる（検証が食い違いを報告しない）。
    use cardsim_core::{FusionFilter, Tribes};
    const FUSE_CARD: u32 = 40;
    const MATERIAL: u32 = 41;
    let mut db = trace_db();
    db.insert(CardDef {
        id: CardId::new(FUSE_CARD),
        name: "fusing follower".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![
            cardsim_core::Ability::new(Trigger::Fused, Effect::Draw(Value::Const(1))).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                9,
            ),
        ],
        ..Default::default()
    });
    db.insert(def(MATERIAL, CardKind::Follower, Vec::new()));
    let mut g = game(&db, &[FUSE_CARD, MATERIAL, FOLLOWER]);
    let fusing = g.player(Seat::First).hand[0].id;
    g.set_trace_verification(true);
    g.step(&db, Action::Fuse { hand: 0 }).expect("fuse");
    let candidates = g.legal_actions(&db);
    // 対象自身（手札の0番）は素材の候補にならない。
    assert!(!candidates.contains(&Action::Choose(cardsim_core::Pick::Hand(0))));
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(1)))
        .expect("choose the material");
    let material = g.player(Seat::First).hand[1].id;
    // 選んでいる間はまだ記録しない。
    assert!(
        !events(&g).iter().any(|event| matches!(
            event,
            Event::Pick { from, .. } if matches!(from, Selector::Choice { .. } | Selector::FuseTarget { .. })
        )),
        "the picks wait for confirmation"
    );
    g.step(&db, Action::Choose(cardsim_core::Pick::Done))
        .expect("done");
    // 検証用の記録の真の候補に、融合するカード自身は入らない。
    let pick_index = events(&g)
        .iter()
        .position(|event| {
            matches!(event, Event::Pick { from, .. } if matches!(from, Selector::Choice { .. }))
        })
        .expect("the material pick is recorded");
    let material_required = events(&g)
        .iter()
        .find_map(|event| match event {
            Event::Pick {
                from: Selector::Choice { .. },
                required,
                ..
            } => Some(*required),
            _ => None,
        })
        .expect("the material pick is recorded");
    assert!(
        !material_required,
        "fusing can be closed without choosing a material"
    );
    let truth = g
        .trace_verification()
        .iter()
        .find(|(index, _)| *index == pick_index)
        .map(|(_, truth)| truth.clone())
        .expect("the pick's true candidates are recorded");
    assert!(
        !truth.contains(&fusing),
        "the fusing card is not a candidate: {truth:?}"
    );
    assert!(
        truth.contains(&material),
        "the material is a candidate: {truth:?}"
    );
    // 融合するカード自身は、種類だけが公開の `Pick` のまとまりとして除く [rule:fusion.revealed]。
    let (target_group, exclude) =
        events(&g)
            .into_iter()
            .fold((None, Vec::new()), |(target, exclude), event| match event {
                Event::Pick {
                    from: Selector::FuseTarget { card, .. },
                    out,
                    ..
                } => {
                    assert_eq!(*card, CardId::new(FUSE_CARD));
                    (Some(*out), exclude)
                }
                Event::Pick {
                    from: Selector::Choice { exclude, .. },
                    ..
                } => (target, exclude.clone()),
                _ => (target, exclude),
            });
    let target_group = target_group.expect("the fusing card is recorded as a pick");
    assert!(
        exclude.contains(&Selector::Group(target_group)),
        "the fusing card itself is excluded: {exclude:?}"
    );
    let fuse_mutation = events(&g)
        .into_iter()
        .find_map(|event| match event {
            Event::Mutate {
                at,
                op: cardsim_core::ReserveMutation::Fuse { .. },
            } => Some(at.clone()),
            _ => None,
        })
        .expect("the fusion is recorded");
    assert_eq!(fuse_mutation, Selector::Group(target_group));
}

/// 【融合】の素材を2枚以上選ぶとき、2枚目以降の `Pick` の真の候補は、融合するカード自身と先に選んだ素材を除いた集合になる。
#[test]
fn later_fusion_material_picks_exclude_the_fusing_card_and_earlier_materials() {
    use cardsim_core::{FusionFilter, Tribes};
    const FUSE_CARD: u32 = 42;
    const MATERIAL: u32 = 43;
    let mut db = trace_db();
    db.insert(CardDef {
        id: CardId::new(FUSE_CARD),
        name: "fusing follower".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        abilities: vec![
            cardsim_core::Ability::new(Trigger::Fused, Effect::Draw(Value::Const(1))).choose(
                ChoiceFilter::FusionMaterial(FusionFilter::Kind {
                    kind: None,
                    class: None,
                    tribe: Tribes::NONE,
                }),
                9,
            ),
        ],
        ..Default::default()
    });
    db.insert(def(MATERIAL, CardKind::Follower, Vec::new()));
    // 手札：[素材0, 融合するカード1, 素材2, 素材3, 素材4]。
    let mut g = game(&db, &[MATERIAL, FUSE_CARD, MATERIAL, MATERIAL, MATERIAL]);
    let ids: Vec<cardsim_core::InstanceId> = g
        .player(Seat::First)
        .hand
        .iter()
        .map(|card| card.id)
        .collect();
    g.set_trace_verification(true);
    g.step(&db, Action::Fuse { hand: 1 }).expect("fuse");
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(2)))
        .expect("first material");
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(3)))
        .expect("second material");
    g.step(&db, Action::Choose(cardsim_core::Pick::Hand(4)))
        .expect("third material");
    assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::First));
    let pick_indices: Vec<usize> = events(&g)
        .iter()
        .enumerate()
        .filter_map(|(index, event)| match event {
            Event::Pick {
                from:
                    Selector::Choice {
                        filter: ChoiceFilter::FusionMaterial(_),
                        ..
                    },
                ..
            } => Some(index),
            _ => None,
        })
        .collect();
    assert_eq!(pick_indices.len(), 3, "three material picks are recorded");
    let truth: Vec<Vec<cardsim_core::InstanceId>> = pick_indices
        .iter()
        .map(|&index| {
            g.trace_verification()
                .iter()
                .find(|(at, _)| *at == index)
                .map(|(_, candidates)| candidates.clone())
                .expect("the pick's true candidates are recorded")
        })
        .collect();
    assert_eq!(
        truth,
        vec![
            vec![ids[0], ids[2], ids[3], ids[4]],
            vec![ids[0], ids[3], ids[4]],
            vec![ids[0], ids[4]],
        ],
        "later picks exclude the fusing card and the materials already chosen"
    );
}

/// 同じ出来事に2枚が反応しても、手札の能力は1つの起点グループとして積まれ、展開した点も記録に残る。
#[test]
fn a_hand_group_is_recorded_when_queued_and_when_expanded() {
    let mut db = trace_db();
    db.insert(def(
        HAND_TRIGGER,
        CardKind::Follower,
        vec![Ability::new(
            Watch::on(effect::Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND),
            Effect::Seq(Vec::new()),
        )],
    ));
    let mut g = game(&db, &[DRAW_ONE, HAND_TRIGGER, HAND_TRIGGER]);
    // プレイしたカードを除いた、積んだ時点の手札の並び（IDとカード）。
    let remaining: Vec<_> = g.player(Seat::First).hand[1..]
        .iter()
        .map(|card| (card.id, card.card()))
        .collect();
    let start = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 })
        .expect("the spell is playable");
    let added: Vec<&Event> = events(&g).into_iter().skip(start).collect();
    let queued: Vec<_> = added
        .iter()
        .filter_map(|event| match event {
            Event::HandGroupQueued {
                group,
                controller,
                origin,
                snapshot,
                ..
            } if matches!(origin, HandOrigin::CardPlayed { .. }) => {
                Some((*group, *controller, origin.clone(), snapshot))
            }
            _ => None,
        })
        .collect();
    assert_eq!(queued.len(), 1, "one group for the card-played event");
    let (group, controller, origin, snapshot) = &queued[0];
    assert_eq!(*controller, Seat::First);
    assert!(matches!(origin, HandOrigin::CardPlayed { .. }));
    assert_eq!(
        snapshot.truth.len(),
        2,
        "both hand abilities are in the snapshot"
    );
    assert_eq!(snapshot.known_to, SeatSet::of(Seat::First));
    assert_eq!(
        snapshot.truth, remaining,
        "the snapshot keeps the hand order and the ids"
    );
    assert!(
        snapshot
            .truth
            .iter()
            .all(|(_, card)| *card == CardId::new(HAND_TRIGGER)),
        "the snapshot holds the cards at the queued time: {:?}",
        snapshot.truth
    );
    let resolved = added
        .iter()
        .filter_map(|event| match event {
            Event::HandGroupResolved {
                group: resolved,
                controller,
                ..
            } if resolved == group => Some((*resolved, *controller)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        resolved,
        vec![(*group, Seat::First)],
        "the same group is expanded once"
    );
}

/// 手札で働く能力の結果は、持ち主だけが知る出来事に包まれ、公開の出来事には出ない。
#[test]
fn a_hand_ability_result_is_private() {
    let mut db = trace_db();
    db.insert(def(
        HAND_COST,
        CardKind::Follower,
        vec![Ability::new(
            Watch::on(effect::Event::Played)
                .by(Actor::Ally)
                .at(Zone::HAND),
            Effect::ModifyCost(EffectTarget::This, -1),
        )],
    ));
    let mut g = game(&db, &[DRAW_ONE, HAND_COST]);
    g.step(&db, Action::Play { hand: 0 })
        .expect("the spell is playable");
    let events = events(&g);
    let private = events
        .iter()
        .find_map(|event| match event {
            Event::Private { owner, event } => Some((*owner, event)),
            _ => None,
        })
        .expect("the hand ability's result is private");
    assert_eq!(private.0, Seat::First);
    assert!(
        matches!(
            private.1.as_ref(),
            Event::Mutate {
                op: ReserveMutation::AddCost(-1),
                ..
            }
        ),
        "the cost change is the private event: {:?}",
        private.1
    );
    assert!(
        !events.iter().any(|event| matches!(
            event,
            Event::Mutate {
                op: ReserveMutation::AddCost(-1),
                ..
            }
        )),
        "the cost change is not a public event"
    );
}

/// 初期リストの `Enter` は、入った位置と、個体・種類を知るプレイヤーを持つ。
/// デッキの個体は両者が知り、種類は持ち主だけが知る。手札は個体も種類も持ち主だけが知る。
#[test]
fn an_initial_enter_records_the_position_and_who_knows() {
    let db = trace_db();
    let mut g = game(&db, &[FOLLOWER, DRAW_ONE]);
    g.detach_with_seed(3);
    g.seal_setup(&db).expect("the hand and deck seal");
    let (mut hand_index, mut deck_index) = (0usize, 0usize);
    let mut seen = 0usize;
    for event in events(&g) {
        let Event::Enter {
            seat,
            zone,
            at,
            source: EnterSource::Initial { card },
            cards,
            ..
        } = event
        else {
            continue;
        };
        if *seat != Seat::First {
            continue;
        }
        seen += 1;
        match zone {
            ReserveZone::Hand => {
                assert_eq!(*at, hand_index, "the hand's position");
                hand_index += 1;
                assert_eq!(
                    cards.known_to,
                    SeatSet::of(Seat::First),
                    "the hand's individuals are the owner's"
                );
                assert_eq!(
                    card.known_to,
                    SeatSet::of(Seat::First),
                    "the hand's kinds are the owner's"
                );
            }
            ReserveZone::Deck => {
                assert_eq!(*at, deck_index, "the deck's position");
                deck_index += 1;
                assert_eq!(
                    cards.known_to,
                    SeatSet::ALL,
                    "the initial deck's individuals are public"
                );
                assert_eq!(
                    card.known_to,
                    SeatSet::of(Seat::First),
                    "the deck's kinds are the owner's"
                );
            }
        }
    }
    assert!(hand_index > 0 && deck_index > 0, "both lists are recorded");
    assert_eq!(seen, hand_index + deck_index);
}

/// プレイして場に出たフォロワーは、手札の個体と場の新しいIDの対応を積む。プレイは公開なので両者が知る。
#[test]
fn playing_a_follower_records_the_new_id() {
    let db = trace_db();
    let mut g = game(&db, &[FOLLOWER, DRAW_ONE]);
    let hand_id = g.player(Seat::First).hand[0].id;
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let board_id = g.player(Seat::First).board[0].id;
    let (from, to) = events(&g)
        .into_iter()
        .find_map(|event| match event {
            Event::Rekey { from, to } => Some((*from, *to)),
            _ => None,
        })
        .expect("the new id is recorded");
    assert_eq!(from.truth, hand_id);
    assert_eq!(from.known_to, SeatSet::ALL, "the play is public");
    assert_eq!(to, board_id);
}

/// 自分の領域からコピーしたときは、コピー元の個体をコピーした側だけが知る。
#[test]
fn copying_an_own_hand_card_records_the_source_for_the_copier() {
    let db = trace_db();
    // 左端のフォロワーをコピーする。コピーのスペルはその右に置く。
    let mut g = game(&db, &[FOLLOWER, COPY_HAND_LEFT]);
    let source = g.player(Seat::First).hand[0].id;
    g.step(&db, Action::Play { hand: 1 }).expect("play");
    let (from, of) = events(&g)
        .into_iter()
        .find_map(|event| match event {
            Event::Enter {
                source: EnterSource::CopyOf { from, of },
                ..
            } => Some((from.clone(), of.clone())),
            _ => None,
        })
        .expect("the copy is recorded");
    assert_eq!(of.truth, vec![source]);
    assert_eq!(
        of.known_to,
        SeatSet::of(Seat::First),
        "the copier knows its own source: {from:?}"
    );
}

/// ターン終了時には先攻の手札、先攻のデッキ、後攻の手札、後攻のデッキの順に `Expire` を記録する。
/// 各 `Expire` はターンを終えた席を持ち、領域が空でも記録する。
#[test]
fn turn_end_records_one_expire_mutation_for_each_zone() {
    let db = trace_db();
    let expires = |g: &Game, before: usize| -> Vec<(Seat, ReserveZone, Seat)> {
        events(g)[before..]
            .iter()
            .filter_map(|event| match event {
                Event::Mutate {
                    at: Selector::Zone { seat, zone, .. },
                    op: ReserveMutation::Expire { seat: expiring },
                } => Some((*seat, *zone, *expiring)),
                _ => None,
            })
            .collect()
    };
    let mut g = game(&db, &[FOLLOWER]);
    let before = trace_len(&g);
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        expires(&g, before),
        vec![
            (Seat::First, ReserveZone::Hand, Seat::First),
            (Seat::First, ReserveZone::Deck, Seat::First),
            (Seat::Second, ReserveZone::Hand, Seat::First),
            (Seat::Second, ReserveZone::Deck, Seat::First),
        ],
        "the first player's turn end expires the first seat's boxes"
    );
    let before = trace_len(&g);
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        expires(&g, before),
        vec![
            (Seat::First, ReserveZone::Hand, Seat::Second),
            (Seat::First, ReserveZone::Deck, Seat::Second),
            (Seat::Second, ReserveZone::Hand, Seat::Second),
            (Seat::Second, ReserveZone::Deck, Seat::Second),
        ],
        "the second player's turn end expires the second seat's boxes"
    );

    let mut empty = game(&db, &[]);
    for seat in [Seat::First, Seat::Second] {
        let p = player_mut(&mut empty, seat);
        p.hand.clear();
        p.deck = Deck::default();
    }
    let before = trace_len(&empty);
    empty.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        expires(&empty, before).len(),
        4,
        "the expire mutations are recorded even when no card is in the zones"
    );
}

/// 手札の可変状態への1回の操作は、当たった枚数によらず `Mutate` を1つだけ積む。
/// 当たったカードが無くても積む（候補の世界では同じ当て先が別のカードに当たりうる）。
#[test]
fn one_mutation_is_one_event_even_with_several_cards_or_none() {
    let db = trace_db();
    let hands: [&[u32]; 2] = [&[GRANT_HAND, FOLLOWER, FOLLOWER], &[GRANT_HAND, DRAW_ONE]];
    for hand in hands {
        let mut g = game(&db, hand);
        let before = trace_len(&g);
        g.step(&db, Action::Play { hand: 0 }).expect("play");
        let recorded = events(&g);
        let mutations: Vec<_> = recorded[before..]
            .iter()
            .filter_map(|event| match event {
                Event::Mutate { at, op } => Some((at, op)),
                _ => None,
            })
            .filter(|(_, op)| matches!(op, ReserveMutation::GrantKeywords(_)))
            .collect();
        assert_eq!(
            mutations.len(),
            1,
            "{hand:?}: one operation is one event: {mutations:?}"
        );
        assert!(
            matches!(
                mutations[0].1,
                ReserveMutation::GrantKeywords(Keywords::BANE)
            ),
            "{hand:?}"
        );
    }
}

/// 手札の変身は、適合するカードが無くても出来事を1つ積む（枚数を出来事の数に出さない）。
#[test]
fn a_transform_without_a_match_is_still_recorded() {
    let db = trace_db();
    let mut g = game(&db, &[TRANSFORM_HAND, DRAW_ONE]);
    let before = trace_len(&g);
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let recorded = events(&g);
    let transforms: Vec<_> = recorded[before..]
        .iter()
        .filter(|event| matches!(event, Event::Transform { .. }))
        .collect();
    assert_eq!(transforms.len(), 1, "one effect, one event");
    let Event::Transform {
        from, into, ids, ..
    } = transforms[0]
    else {
        unreachable!()
    };
    assert!(from.truth.is_empty(), "no card matched");
    assert!(ids.truth.is_empty(), "no new individual was made");
    assert_eq!(into.truth, CardId::new(FOLLOWER));
    assert_eq!(
        into.known_to,
        SeatSet::ALL,
        "the ability's target is public"
    );
}
