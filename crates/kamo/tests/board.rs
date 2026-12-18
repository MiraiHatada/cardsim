//! 盤面の文字列と、その FNV-1a 64。

use cardsim_core::{
    Activation, BoardLoss, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Crest, Deck, Evolution,
    Faith, Gained, Game, Held, InstanceId, Keywords, LeaderArea, Phase, ReserveCard, ReserveState,
    Rewrite, Seat, Slot, Tribes, Unit,
};
use cardsim_kamo::{Hash, board_hash, board_text};

/// 盤面の文字列に書く個体のID。個体の番号は文字列に現れない。
fn id(n: u32) -> InstanceId {
    InstanceId(1000 + n)
}

fn db() -> CardDb {
    let mut db = CardDb::new();
    for card in 1..=3u32 {
        db.insert(CardDef {
            id: CardId::new(card),
            name: format!("test card {card}"),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    db
}

fn card(n: u32, id: u32) -> ReserveCard {
    ReserveCard::new(self::id(n), CardId::new(id))
}

/// 数と並びの欄をひととおり持つ小さな盤面。
fn board() -> Game {
    let mut game = Game::new(&db(), [vec![CardId::new(1); 8], vec![CardId::new(2); 8]], 3)
        .expect("a small deck");
    game.turn = 3;
    game.phase = Phase::Main(Seat::First);

    let first = &mut game.players[Seat::First.index()];
    first.life = 17;
    first.max_pp = 5;
    first.pp = 3;
    first.ep = 1;
    // 山札は順を持たないので、並びを逆にしても文字列は同じになる。
    first.deck = Deck::new(vec![
        card(6, 3),
        ReserveCard {
            state: ReserveState {
                cost_mod: -1,
                ..Default::default()
            },
            ..card(5, 2)
        },
    ]);
    first.hand = vec![
        card(1, 1),
        ReserveCard {
            state: ReserveState {
                atk_mod: 1,
                ..Default::default()
            },
            ..card(3, 2)
        },
    ];
    first.board = vec![Unit {
        id: id(2),
        card: CardId::new(3),
        kind: CardKind::Follower,
        atk: 2,
        life: 1,
        max_life: 3,
        keywords: Keywords::WARD,
        evolution: Evolution::Evolved,
        entered_turn: 2,
        attacks: 1,
        destroyed: false,
        temp_atk: 1,
        temp_keywords: Keywords::RUSH,
        opp_turn_keywords: Keywords::STORM,
        opp_turn_until: 4,
        countdown: Some(2),
        sigils: 0,
        fused_kinds: 1,
        engage_used: true,
        once_used: false,
        seq_step: 1,
        options_used: 2,
        granted: vec![(CardId::new(1), 0)],
        held: Held::bit(0),
        hand_granted: 1,
        board_loss: BoardLoss::LastWords,
        copy_source: id(1),
        fused_public: true,
        extra_tribes: Tribes::DEPARTED,
    }];
    first.leader_area = LeaderArea {
        faiths: vec![Faith {
            source: CardId::new(2),
            value: 3,
            granted: vec![
                Gained::Rewrite(Rewrite::ModeCountPlus(1)),
                Gained::Text(CardId::new(1), 1),
                Gained::Rewrite(Rewrite::ModeCountPlus(1)),
            ],
        }],
        crests: vec![Crest {
            id: id(4),
            card: CardId::new(3),
            countdown: Some(1),
            once_used: true,
            options_used: 2,
        }],
    };
    first.cemetery = 2;
    first.cards_sent_to_cemetery = 3;
    first.banished = vec![CardId::new(3)];
    first.turns_taken = 4;
    first.extra_pp_armed = true;
    first.evolved_this_turn = true;
    first.attacked_leader_last_turn = true;
    first.leader_shielded_until = 6;
    first.leader_barrier = true;
    first.leader_damage_taken_bonus = 1;
    first.followers_entered = 5;
    first.entered_by_card = vec![(CardId::new(3), 2), (CardId::new(1), 1)];
    first.battle_evolves = 2;
    first.played_original_costs = (1 << 1) | (1 << 4);
    first.deck_out_wins = true;
    first.combo = 3;
    first.artifacts_entered = vec![CardId::new(3)];
    first.destroyed_followers = vec![CardId::new(1), CardId::new(3)];
    first.destroyed_followers_this_turn = vec![CardId::new(2)];
    first.follower_attacked_this_turn = true;
    first.engaged_amulets_this_turn = Tribes::EARTH_SIGIL;
    first.engaged_amulet_this_turn = true;
    first.destroyed_amulets = vec![CardId::new(3)];
    first.cards_created = 4;

    let second = &mut game.players[Seat::Second.index()];
    second.hand.clear();
    second.deck = Deck::new(vec![card(7, 1)]);
    game
}

/// 盤面の文字列を、実装を通さずに書いた全文。
fn expected() -> String {
    "\
board-text
turn:3 phase:main first
player first
life:17 max-life:20 max-pp:5 pp:3 ep:1 sep:2 deck-cost-halvings:0 cemetery:2 cards-sent-to-cemetery:3 turns-taken:4 leader-shielded-until:6 leader-damage-taken-bonus:1 followers-entered:5 battle-evolves:2 played-original-costs:1/4 combo:3 cards-created:4
extra-pp:false extra-pp-armed:true evolved-this-turn:true attacked-leader-this-turn:false attacked-leader-last-turn:true leader-barrier:true deck-out-wins:true follower-attacked-this-turn:true engaged-amulet-this-turn:true
hand first
hand:1 card:1
hand:2 card:2 state:{atk:+1}
board first
unit:1 card:3 kind:follower atk:2 life:1 max-life:3 keywords:ward evolution:evolved entered-turn:2 attacks:1 destroyed:false temp-atk:1 temp-keywords:rush opp-turn-keywords:storm opp-turn-until:4 countdown:2 sigils:0 fused-kinds:1 engage-used:true once-used:false seq-step:1 options-used:2 granted:1.1 held:1 hand-granted:1 board-loss:last-words copy-source:hand:first.1 fused-public:true extra-tribes:6
deck first
card:2 state:{cost:-1}
card:3
leader-area first
faith:1 card:2 value:3 granted:mode-count-plus.1/1.2/mode-count-plus.1
crest:1 card:3 countdown:1 once-used:true options-used:2
banished:3
entered-by-card:3.2/1.1
artifacts-entered:3
destroyed-followers:1/3
destroyed-followers-this-turn:2
destroyed-amulets:3
engaged-amulets:8
player second
life:20 max-life:20 max-pp:0 pp:0 ep:2 sep:2 deck-cost-halvings:0 cemetery:0 cards-sent-to-cemetery:0 turns-taken:0 leader-shielded-until:0 leader-damage-taken-bonus:0 followers-entered:0 battle-evolves:0 played-original-costs:- combo:0 cards-created:0
extra-pp:true extra-pp-armed:false evolved-this-turn:false attacked-leader-this-turn:false attacked-leader-last-turn:false leader-barrier:false deck-out-wins:false follower-attacked-this-turn:false engaged-amulet-this-turn:false
hand second
board second
deck second
card:1
leader-area second
banished:-
entered-by-card:-
artifacts-entered:-
destroyed-followers:-
destroyed-followers-this-turn:-
destroyed-amulets:-
engaged-amulets:-
"
    .to_string()
}

#[test]
fn the_text_writes_the_board_in_a_fixed_shape() {
    let game = board();
    assert_eq!(board_text(&game), expected());
    assert_eq!(board_hash(&game), Hash::of(expected().as_bytes()));
}

/// 盤面の個体と、個体を指す欄のIDを振り直す。
fn renumber(game: &mut Game) {
    let rename = |id: InstanceId| match id {
        InstanceId::NONE | InstanceId::HAND_COPY => id,
        InstanceId(n) => InstanceId(n + 500),
    };
    for player in &mut game.players {
        for card in &mut player.hand {
            card.id = rename(card.id);
        }
        for card in &mut player.deck {
            card.id = rename(card.id);
        }
        for unit in &mut player.board {
            unit.id = rename(unit.id);
            unit.copy_source = rename(unit.copy_source);
        }
        for crest in &mut player.leader_area.crests {
            crest.id = rename(crest.id);
        }
    }
    if let Some(pending) = &mut game.pending {
        match &mut pending.activation {
            Activation::Play { card, .. } => card.id = rename(card.id),
            Activation::Evolve { unit, .. } | Activation::Engage { unit } => *unit = rename(*unit),
            Activation::Fuse { card } => *card = rename(*card),
        }
        for slot in &mut pending.slots {
            for picked in &mut slot.picked {
                *picked = rename(*picked);
            }
        }
    }
}

#[test]
fn instance_ids_do_not_change_the_text() {
    let mut game = board();
    let text = board_text(&game);
    renumber(&mut game);
    assert_ne!(game.players[0].hand[0].id, id(1), "the ids are renumbered");
    assert_eq!(
        game.players[0].board[0].copy_source, game.players[0].hand[0].id,
        "the reference moved with the hand card"
    );
    assert_eq!(board_text(&game), text);
}

#[test]
fn the_deck_order_does_not_change_the_text() {
    let mut game = board();
    let text = board_text(&game);
    let mut cards: Vec<ReserveCard> = game.players[0].deck.cards().to_vec();
    cards.reverse();
    game.players[0].deck = Deck::new(cards);
    assert_eq!(board_text(&game), text);
}

#[test]
fn a_counted_value_changes_the_text_and_the_hash() {
    let game = board();
    let text = board_text(&game);
    let hash = board_hash(&game);

    let mut created = game.clone();
    created.players[0].cards_created += 1;
    assert_ne!(board_text(&created), text);
    assert_ne!(board_hash(&created), hash);

    let mut destroyed = game.clone();
    destroyed.players[0]
        .destroyed_followers
        .push(CardId::new(2));
    assert_ne!(board_text(&destroyed), text);
    assert_ne!(board_hash(&destroyed), hash);
}

#[test]
fn a_deck_card_state_changes_the_text_and_the_hash() {
    let game = board();
    let text = board_text(&game);
    let hash = board_hash(&game);
    let mut changed = game.clone();
    changed.players[1].deck[0].state.spellboosts += 1;
    assert_ne!(board_text(&changed), text);
    assert_ne!(board_hash(&changed), hash);
}

#[test]
fn a_pending_choice_is_part_of_the_text() {
    let mut game = board();
    game.phase = Phase::Choosing(Seat::First);
    game.pending = Some(cardsim_core::Pending {
        activation: Activation::Play {
            card: ReserveCard {
                state: ReserveState {
                    spellboosts: 2,
                    ..Default::default()
                },
                ..card(8, 1)
            },
            enhance: 0,
            played_as: Some(CardId::new(2)),
        },
        slots: vec![Slot {
            ability: 1,
            filter: ChoiceFilter::EnemyFollowerLifeAtMost(3),
            count: 1,
            picked: vec![id(2)],
            picked_leader: false,
            modes: vec![1, 2],
            group: None,
        }],
        fuse_group: None,
    });
    let text = board_text(&game);
    assert!(
        text.contains(
            "pending\n\
             activation:play enhance:0 played-as:2\n\
             card:1 state:{boost:2}\n\
             slot:1 ability:2 filter:enemy-follower-life-at-most life:3 count:1 \
             picked:unit:first.1 picked-leader:false modes:1/2\n"
        ),
        "{text}"
    );
    // 選んだ個体を指す所も、番号ではなく場所で書く。
    renumber(&mut game);
    assert_eq!(board_text(&game), text);
}
