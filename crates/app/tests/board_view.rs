//! 盤面ビューに含める公開情報と非公開情報の境界。
//!
//! 非公開の手札・デッキのカードIDや名前を盤面ビューに含めない。
//! 公開する手札と場の数値は `CardDb`、名前・文面は目録から取る。

use cardsim_app::{
    AgentRecord, BoardView, Cards, DeckFile, EvolvedLine, ExtraPp, FaceView, GameSetup, HandView,
    PlayerRecord, Session, Visibility,
};
use cardsim_core::Timed;
use cardsim_core::effect::{Rewrite, Target as EffectTarget, Until};
use cardsim_core::{
    Ability, Action, CardDef, CardId, CardKind, Class, DeckBottom, Effect, Evolution, Game,
    InstanceId, Keywords, Phase, ReserveCard, Seat, Tribes, Trigger, Value,
};
use cardsim_data::CardCatalog;
use cardsim_eumenides::RandomAgent;

mod common;

/// テストが手で書くIDの下限。
const TEST_ID_BASE: u32 = 1 << 31;

/// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
fn test_id(n: u32) -> InstanceId {
    InstanceId(TEST_ID_BASE + n)
}

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

fn session(cards: &Cards, seed: u64, actions: usize) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = RandomAgent::new(seed ^ 0x5151);
    for _ in 0..actions {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session
}

/// 両方の手札とデッキにあるカードID（隠れた情報）。
fn hidden_cards(game: &Game) -> Vec<CardId> {
    let mut ids = Vec::new();
    for seat in [Seat::First, Seat::Second] {
        let player = game.player(seat);
        for hand_card in player.hand.iter().chain(&player.deck) {
            ids.push(hand_card.card());
        }
    }
    ids
}

/// 目録に無いがカードIDテーブルにあるカードは、盤面の情報とタイプを `CardDb` から出す。
#[test]
fn a_card_missing_from_the_catalog_keeps_its_table_info() {
    /// カードIDテーブルにだけあるカード。セッションの最初の手札に入るID。
    const TABLE_ONLY: u32 = 510;
    let id = CardId::new(TABLE_ONLY);
    // タイプ名は目録から引くので、同じタイプを持つ別のカードだけを目録に残す。
    let helper = {
        let mut meta = cardsim_testcards::meta(cardsim_testcards::db().get(CardId::new(102)));
        meta.def.tribes = Tribes::from_id(21);
        meta.tribes = vec!["証拠".to_string()];
        meta
    };
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id,
        name: format!("card-{TABLE_ONLY}"),
        class: Class::Neutral,
        kind: CardKind::Amulet,
        cost: 1,
        tribes: Tribes::from_id(21),
        ..Default::default()
    });
    let catalog = CardCatalog::from_metas(10010, [helper]).expect("one card");
    let table = cardsim_testcards::table_of(&db);
    let cards = Cards::from_parts(db, catalog, table);
    let player = || {
        PlayerRecord::new(
            None,
            cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
            AgentRecord::new("human"),
        )
    };
    let setup = GameSetup::new(7, [vec![id; 40], vec![id; 40]], [player(), player()]);
    let mut session = Session::start(&cards, setup).expect("the deck is in the card ID table");
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, Action::Mulligan { swap: 0 }));
    let hand = session
        .game()
        .player(Seat::First)
        .hand
        .iter()
        .position(|card| card.card() == id)
        .expect("the card is in the opening hand");
    assert!(session.apply(&cards, Action::Play { hand }));

    let board = BoardView::build(
        session.game(),
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true; 2], false),
    );
    let card = board
        .seat(Seat::First)
        .board_card(0)
        .expect("the card is on the board");
    assert_eq!(card.name, format!("card-{TABLE_ONLY}"));
    assert_eq!(
        card.image_key, None,
        "the card has no picture in the catalog"
    );
    let info = card.info.as_ref().expect("the info comes from the CardDb");
    assert_eq!(info.name, format!("card-{TABLE_ONLY}"));
    assert_eq!((info.atk, info.life), (0, 0));
    assert_eq!(
        info.tribes,
        vec!["証拠".to_string()],
        "the type comes from the CardDb, not from the catalog entry of the card"
    );
    assert!(info.text.is_empty(), "the card has no text in the catalog");
}

#[test]
fn a_hidden_hand_has_no_card_in_it() {
    let cards = common::test_cards();
    let session = session(&cards, 42, 20);
    let game = session.game();
    let board = BoardView::build(game, cards.db(), cards.catalog(), Visibility::hidden());

    // 場とクレストは公開。非公開の手札・デッキにしか無いカードの情報をビューに含めない。
    let mut public = std::collections::HashSet::new();
    for seat in [Seat::First, Seat::Second] {
        for slot in 0..5 {
            if let Some(card) = board.seat(seat).board_card(slot) {
                public.insert(card.id);
            }
        }
        for crest in &board.seat(seat).crests {
            public.insert(crest.card);
        }
    }
    let hidden_ids = hidden_cards(game);
    let only_hidden: Vec<CardId> = hidden_ids
        .into_iter()
        .filter(|id| !public.contains(id))
        .collect();
    assert!(
        only_hidden.len() > 5,
        "the game has cards only in hands and decks"
    );

    for seat in [Seat::First, Seat::Second] {
        let seat_view = board.seat(seat);
        assert_eq!(seat_view.hand_len, game.player(seat).hand.len());
        assert_eq!(seat_view.hand.len(), seat_view.hand_len);
        for slot in 0..seat_view.hand_len {
            assert!(
                matches!(seat_view.hand[slot], HandView::Hidden),
                "{seat:?}'s hand is face down"
            );
            assert!(
                seat_view.hand_card(slot).is_none(),
                "{seat:?}'s face-down hand has no card to read"
            );
        }
        let text = format!("{seat_view:?}");
        for id in &only_hidden {
            assert!(
                !text.contains(&format!("CardId({id})")),
                "{seat:?}'s hidden view carries card id {}",
                id.raw()
            );
            if let Some(meta) = cards.catalog().get(*id) {
                assert!(
                    !text.contains(meta.def.name.as_str()),
                    "{seat:?}'s hidden view mentions {:?}",
                    meta.def.name
                );
            }
        }
    }
    assert_eq!(
        board.seat(Seat::First).deck_len,
        game.player(Seat::First).deck.len()
    );
}

#[test]
fn a_face_up_hand_and_the_field_carry_what_the_viewer_draws() {
    let cards = common::test_cards();
    let session = session(&cards, 42, 30);
    let game = session.game();
    let catalog = cards.catalog();
    let board = BoardView::build(
        game,
        cards.db(),
        catalog,
        Visibility {
            hand_face_up: [true; 2],
        },
    );

    for seat in [Seat::First, Seat::Second] {
        let player = game.player(seat);
        let view = board.seat(seat);
        assert_eq!(view.life, player.life);
        assert_eq!(view.max_life, player.max_life);
        assert_eq!(view.pp, player.pp);
        assert_eq!(view.max_pp, player.max_pp);
        assert_eq!(view.ep, player.ep);
        assert_eq!(view.sep, player.sep);
        assert_eq!(view.cemetery_count, player.cemetery);
        assert_eq!(view.combo, player.combo);
        assert_eq!(view.hand_len, player.hand.len());
        assert_eq!(view.deck_len, player.deck.len());
        assert_eq!(view.active, game.active() == Some(seat));

        for (slot, hand_card) in player.hand.iter().enumerate() {
            let card = view.hand_card(slot).expect("the hand is face up");
            let meta = catalog
                .get(hand_card.card())
                .expect("the card is in the data");
            assert_eq!(card.id, hand_card.card());
            assert_eq!(card.name, meta.def.name);
            assert_eq!(card.image_key.as_deref(), Some(meta.image_hash.as_str()));
            assert_eq!(card.class, Some(meta.def.class));
            let stats = card.stats.expect("the card is in the data");
            assert_eq!(stats.cost, i32::from(hand_card.cost(&meta.def)));
            assert_eq!(stats.printed_cost, i32::from(meta.def.cost));
            assert_eq!(stats.atk, meta.def.atk + hand_card.state().atk_mod);
            assert_eq!(stats.life, meta.def.life + hand_card.state().life_mod);
            assert_eq!(stats.printed_atk, meta.def.atk);
            assert_eq!(stats.printed_life, meta.def.life);
            assert_eq!(stats.is_follower, meta.def.kind == CardKind::Follower);
            let info = card.info.as_ref().expect("the card is in the data");
            assert_eq!(info.name, meta.def.name);
            assert_eq!(info.cost, meta.def.cost);
            assert_eq!(info.text, meta.text.display());
            // テスト用のフォロワーは進化後の文面が本体と違う。
            let evolved = (meta.def.kind == CardKind::Follower).then(|| {
                vec![vec![EvolvedLine {
                    text: format!("試験の進化後の文面{}", meta.def.id.raw()),
                    in_body: false,
                }]]
            });
            assert_eq!(info.evolved, evolved);
            assert_eq!(info.tribes, meta.tribes);
        }

        for (slot, unit) in player.board.iter().enumerate() {
            let card = view.board_card(slot).expect("a card on the field");
            let meta = catalog.get(unit.card).expect("the card is in the data");
            assert_eq!(card.id, unit.card);
            assert_eq!(card.name, meta.def.name);
            assert_eq!(card.evolution, unit.evolution);
            assert_eq!(card.keywords, unit.keywords);
            assert_eq!(card.class, Some(meta.def.class));
            assert_eq!(card.is_follower, unit.is_follower());
            assert_eq!(card.stats.atk, unit.atk);
            assert_eq!(card.stats.life, unit.life);
            assert_eq!(card.stats.max_life, unit.max_life);
            // 印刷の値は進化前のカードの値。進化で増えた分も「変わった」として色を付ける。
            assert_eq!(card.stats.printed_atk, meta.def.atk);
            assert_eq!(card.stats.printed_life, meta.def.life);
            assert_eq!(card.stats.printed_cost, i32::from(meta.def.cost));
            assert_eq!(card.stats.cost, i32::from(meta.def.cost));
            assert_eq!(card.kind, meta.def.kind);
            assert_eq!(card.countdown, unit.countdown);
            assert_eq!(card.has_sigils, unit.has_sigils());
            assert_eq!(card.sigils, unit.sigils);
            assert_eq!(card.sigil_kind, meta.def.sigil_kind());
            let art = if unit.evolution == Evolution::None {
                meta.image_hash.clone()
            } else {
                meta.evo_image_hash
                    .clone()
                    .unwrap_or_else(|| meta.image_hash.clone())
            };
            assert_eq!(card.image_key.as_deref(), Some(art.as_str()));
        }
    }
}

#[test]
fn an_evolved_card_keeps_the_printed_values_of_its_unevolved_card() {
    let cards = common::test_cards();
    let session = session(&cards, 42, 0);
    let mut game = session.game().clone();
    // 場にフォロワーを1枚置き、進化と超進化それぞれで印刷の値が変わらないことを見る。
    let meta = cards
        .catalog()
        .iter()
        .find(|meta| meta.def.kind == CardKind::Follower)
        .expect("the data has followers");
    let unit = cardsim_core::Unit {
        id: test_id(9_001),
        card: meta.def.id,
        kind: CardKind::Follower,
        atk: meta.def.atk,
        life: meta.def.life,
        max_life: meta.def.life,
        keywords: cardsim_core::Keywords::NONE,
        atk_parts: Timed::settled(meta.def.atk),
        keyword_parts: Timed::settled(cardsim_core::Keywords::NONE),
        evolution: Evolution::None,
        entered_turn: 0,
        attacks: 0,
        destroyed: false,
        countdown: None,
        sigils: 0,
        fused_kinds: 0,
        engage_used: false,
        once_used: false,
        seq_step: 0,
        options_used: 0,
        granted: Vec::new(),
        held: cardsim_core::Held::ALL,
        hand_granted: 0,
        board_loss: cardsim_core::BoardLoss::None,
        copy_source: InstanceId::NONE,
        fused_public: false,
        tribes: cardsim_core::Tribes::NONE,
    };
    for (evolution, bonus) in [(Evolution::Evolved, 2), (Evolution::SuperEvolved, 3)] {
        let mut unit = unit.clone();
        unit.evolution = evolution;
        unit.atk = meta.def.atk + bonus;
        unit.life = meta.def.life + bonus;
        unit.max_life = meta.def.life + bonus;
        let player = &mut game.players[Seat::First.index()];
        player.board.clear();
        player.board.push(unit);
        let board = BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
        let card = board
            .seat(Seat::First)
            .board_card(0)
            .expect("the follower is on the field");
        assert_eq!(card.evolution, evolution);
        assert_eq!(card.stats.atk, meta.def.atk + bonus);
        assert_eq!(card.stats.life, meta.def.life + bonus);
        // 進化で増えた分も「変わった」として色を付けるので、比べる値は進化前の印刷の値。
        assert_eq!(card.stats.printed_atk, meta.def.atk, "{evolution:?}");
        assert_eq!(card.stats.printed_life, meta.def.life, "{evolution:?}");
    }
}

#[test]
fn a_crest_drops_its_prefix_and_keeps_its_countdown() {
    let cards = common::test_cards();
    let session = session(&cards, 42, 0);
    let crest = cards
        .catalog()
        .iter()
        .find(|meta| meta.def.name.starts_with("クレスト："))
        .expect("the data has crests");
    let mut game = session.game().clone();
    game.players[Seat::First.index()]
        .leader_area
        .crests
        .push(cardsim_core::Crest {
            id: test_id(9_999),
            card: crest.def.id,
            countdown: Some(3),
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    let board = BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
    let view = &board.seat(Seat::First).crests[0];
    assert_eq!(
        view.name,
        crest.def.name.trim_start_matches("クレスト："),
        "the crest prefix is dropped"
    );
    assert_eq!(view.countdown, Some(3));
}

/// 丸の絵は付与元のカードから取り、切り方は表の行に従う。表に無いクレストは進化前の絵を既定の位置で切る。
#[test]
fn a_crest_and_a_faith_show_the_circle_cut_from_their_parent_card() {
    let parent = |id: u32| {
        let mut meta = cardsim_testcards::meta(cardsim_testcards::db().get(CardId::new(102)));
        meta.def.id = CardId::new(id);
        meta.image_hash = format!("front-{id}");
        meta.evo_image_hash = Some(format!("evolved-{id}"));
        meta
    };
    let catalog = CardCatalog::from_metas(1, [10_133_110, 10_153_140, 99_999_990].map(parent))
        .expect("3 cards");
    let db = cardsim_testcards::db();
    let decks = [vec![CardId::new(102); 40], vec![CardId::new(102); 40]];
    let mut game = Game::new(&db, decks, 7).expect("the decks are valid");
    let area = &mut game.players[Seat::First.index()].leader_area;
    for (n, card) in [(1, 10_133_112), (2, 99_999_992)] {
        area.crests.push(cardsim_core::Crest {
            id: test_id(n),
            card: CardId::new(card),
            countdown: None,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        });
    }
    area.faiths.push(cardsim_core::Faith {
        source: CardId::new(10_153_140),
        value: 4,
        granted: Vec::new(),
    });
    let board = BoardView::build(&game, &db, &catalog, Visibility::hidden());
    let seat = board.seat(Seat::First);
    let face = |key: &str, x, y, diameter| FaceView {
        image_key: Some(key.to_string()),
        x,
        y,
        diameter,
    };
    assert_eq!(seat.crests[0].face, face("evolved-10133110", 500, 360, 205));
    assert_eq!(seat.crests[1].face, face("front-99999990", 500, 350, 195));
    assert_eq!(seat.faiths[0].face, face("front-10153140", 500, 327, 162));
}

/// デッキの下が勝利のカードに変わったことは、手札を伏せていても両方の席に見える。
#[test]
fn the_victory_card_under_a_deck_is_public() {
    let cards = common::test_cards();
    let mut game = session(&cards, 42, 0).game().clone();
    game.players[Seat::Second.index()].deck_bottom = DeckBottom::Victory;
    let board = BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
    assert!(!board.seat(Seat::First).deck_victory);
    assert!(board.seat(Seat::Second).deck_victory);
}

/// 使ったエクストラPPは後攻の6ターン目に戻る [rule:extra-pp.rights]。4ターン目に使えば2ターン後。
#[test]
fn a_used_extra_pp_counts_the_turns_until_it_returns() {
    let cards = common::test_cards();
    let mut game = session(&cards, 42, 0).game().clone();
    let mut returns = |turns: u32, extra: bool| {
        let second = &mut game.players[Seat::Second.index()];
        second.turns_taken = turns;
        second.extra_pp = extra;
        let board = BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
        [Seat::First, Seat::Second].map(|seat| board.seat(seat).extra_pp_returns_in)
    };
    assert_eq!(returns(4, true), [None, None]);
    assert_eq!(returns(4, false), [None, Some(2)]);
    assert_eq!(returns(6, false), [None, None]);
}

#[test]
fn the_classes_of_the_seats_come_from_the_players() {
    let cards = common::test_cards();
    assert_eq!(
        session(&cards, 42, 0).seat_classes(),
        [Some(Class::Sword), Some(Class::Dragon)]
    );
}

#[test]
fn visibility_follows_the_human_seats_and_the_show_hidden_switch() {
    assert_eq!(
        Visibility::for_seats([true, false], false).hand_face_up,
        [true, false]
    );
    assert_eq!(
        Visibility::for_seats([true, false], true).hand_face_up,
        [true, true]
    );
    assert_eq!(
        Visibility::for_seats([false, false], false).hand_face_up,
        [false, false]
    );
    assert_eq!(Visibility::hidden().hand_face_up, [false, false]);
}

/// エクストラPPの有効化は持ち主の席にだけ見え、相手の席には権利だけが見える。
#[test]
fn the_owner_sees_the_extra_pp_arm_but_the_opponent_does_not() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let mut game = Game::new(
        cards.db(),
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        11,
    )
    .expect("the decks are valid");
    game.phase = Phase::Main(Seat::Second);
    game.turn = 2;
    let second = &mut game.players[Seat::Second.index()];
    second.turns_taken = 1;
    second.max_pp = 2;
    second.pp = 1;
    second.extra_pp = true;
    game.step(cards.db(), Action::ArmExtraPp)
        .expect("the second player arms");

    let opponent = BoardView::build(
        &game,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([true, false], false),
    );
    assert_eq!(opponent.seat(Seat::Second).extra_pp, ExtraPp::Available);
    let owner = BoardView::build(
        &game,
        cards.db(),
        cards.catalog(),
        Visibility::for_seats([false, true], false),
    );
    assert_eq!(owner.seat(Seat::Second).extra_pp, ExtraPp::Armed);
    let hidden = BoardView::build(&game, cards.db(), cards.catalog(), Visibility::hidden());
    assert_eq!(hidden.seat(Seat::Second).extra_pp, ExtraPp::Available);
}

/// リーダーの印を得た後、失った後、期限が切れた後で表示が盤面と一致する。手札を伏せても印は見える。
#[test]
fn the_leader_marks_follow_the_board() {
    const BARRIER: u32 = 900;
    const SHIELD: u32 = 901;
    const PLUS: u32 = 902;
    const HURT_SELF: u32 = 903;
    let mut db = cardsim_testcards::db();
    for (id, effect) in [
        (
            BARRIER,
            Effect::Grant(EffectTarget::OwnLeader, Keywords::BARRIER.into()),
        ),
        (
            SHIELD,
            Effect::Grant(
                EffectTarget::OwnLeader,
                Rewrite::DamageCap { at_least: 1, to: 0 }.until(Until::OpponentTurnEnd),
            ),
        ),
        (
            PLUS,
            Effect::Grant(
                EffectTarget::EnemyLeader,
                Rewrite::DamageTakenPlus(2).into(),
            ),
        ),
        (
            HURT_SELF,
            Effect::Damage(EffectTarget::OwnLeader, Value::Const(1)),
        ),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("card-{id}"),
            class: Class::Neutral,
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        });
    }
    let catalog = CardCatalog::from_metas(1, db.iter().map(cardsim_testcards::meta))
        .expect("the card ids are distinct");
    let decks = [vec![CardId::new(102); 40], vec![CardId::new(102); 40]];
    let mut game = Game::new(&db, decks, 7).expect("the decks are valid");
    for _ in 0..2 {
        game.step(&db, Action::Mulligan { swap: 0 })
            .expect("the mulligan is legal");
    }
    game.players[Seat::First.index()].hand = [BARRIER, SHIELD, PLUS, HURT_SELF]
        .into_iter()
        .zip(1..)
        .map(|(card, n)| ReserveCard::new(test_id(n), CardId::new(card)))
        .collect();
    let leader = |game: &Game, seat: Seat, visibility: Visibility| {
        let board = BoardView::build(game, &db, &catalog, visibility);
        let view = board.seat(seat);
        (
            view.leader_barrier,
            view.leader_zero_shield,
            view.leader_damage_taken_bonus,
        )
    };
    let both = |game: &Game, seat: Seat| {
        let shown = leader(game, seat, Visibility::for_seats([true; 2], false));
        assert_eq!(
            leader(game, seat, Visibility::hidden()),
            shown,
            "the marks are public"
        );
        shown
    };
    let play = |game: &mut Game| {
        game.step(&db, Action::Play { hand: 0 })
            .expect("the play is legal");
    };

    assert_eq!(both(&game, Seat::First), (false, false, 0));
    play(&mut game);
    assert_eq!(both(&game, Seat::First), (true, false, 0));
    play(&mut game);
    assert_eq!(both(&game, Seat::First), (true, true, 0));
    play(&mut game);
    assert_eq!(both(&game, Seat::Second), (false, false, 2));
    assert_eq!(both(&game, Seat::First), (true, true, 0));
    // 自分のスペルのダメージで【バリア】を失う。
    play(&mut game);
    assert_eq!(both(&game, Seat::First), (false, true, 0));
    // 相手のターン終了で能力が切れる。
    game.step(&db, Action::EndTurn).expect("the turn ends");
    assert_eq!(both(&game, Seat::First), (false, true, 0));
    game.step(&db, Action::EndTurn).expect("the turn ends");
    assert_eq!(both(&game, Seat::First), (false, false, 0));
    assert_eq!(both(&game, Seat::Second), (false, false, 2));
}
