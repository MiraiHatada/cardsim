//! 盤面の文字列と、その FNV-1a 64。

use cardsim_core::{
    Activation, BoardLoss, CardDb, CardDef, CardId, CardKind, ChoiceFilter, Crest, Deck,
    DeckBottom, Enactment, Evolution, Faith, Gained, Game, Held, InstanceId, Keywords, LeaderArea,
    LeaderMarks, Ledger, LedgerUnit, PendingDraft, Phase, PublicPlay, ReserveCard, ReserveState,
    Rewrite, Seat, Slot, Timed, Tribes, Unit,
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
        ReserveCard::with_state(
            id(5),
            CardId::new(2),
            ReserveState {
                cost: Timed::settled(-1),
                ..Default::default()
            },
        ),
    ]);
    first.hand = vec![
        card(1, 1),
        ReserveCard::with_state(
            id(3),
            CardId::new(2),
            ReserveState {
                atk_mod: 1,
                ..Default::default()
            },
        ),
    ];
    let mut atk_parts = Timed::settled(1);
    atk_parts.grant(Seat::First, 1, 0);
    let mut keyword_parts = Timed::settled(Keywords::WARD);
    keyword_parts.grant(Seat::First, Keywords::RUSH, Keywords::NONE);
    keyword_parts.grant(Seat::Second, Keywords::STORM, Keywords::NONE);
    first.board = vec![Unit {
        id: id(2),
        card: CardId::new(3),
        kind: CardKind::Follower,
        atk: 2,
        life: 1,
        max_life: 3,
        keywords: Keywords::WARD | Keywords::RUSH | Keywords::STORM,
        atk_parts,
        keyword_parts,
        evolution: Evolution::Evolved,
        entered_turn: 2,
        attacks: 1,
        destroyed: false,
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
        tribes: Tribes::DEPARTED,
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
    first.tally.attacked_leader_last_turn = true;
    first.leader_marks = Timed::settled(LeaderMarks::BARRIER);
    first
        .leader_marks
        .grant(Seat::Second, LeaderMarks::DAMAGE_CAP_0, LeaderMarks::NONE);
    first.leader_damage_taken_bonus = 1;
    first.tally.followers_entered = 5;
    first.tally.entered_by_card = vec![(CardId::new(3), 2), (CardId::new(1), 1)];
    first.tally.battle_evolves = 2;
    first.tally.played_original_costs = (1 << 1) | (1 << 4);
    first.deck_bottom = DeckBottom::Victory;
    first.combo = 3;
    first.tally.artifacts_entered = vec![CardId::new(3)];
    first.tally.destroyed_followers = vec![CardId::new(1), CardId::new(3)];
    first.tally.destroyed_followers_this_turn = vec![CardId::new(2)];
    first.tally.follower_attacked_this_turn = true;
    first.tally.leader_damaged_this_turn = true;
    first.tally.engaged_amulets_this_turn = Some(Tribes::EARTH_SIGIL);
    first.tally.destroyed_amulets = vec![CardId::new(3)];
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
life:17 max-life:20 max-pp:5 pp:3 ep:1 sep:2 deck-cost-halvings:0 cemetery:2 cards-sent-to-cemetery:3 turns-taken:4 leader-marks:barrier leader-marks-until-first:- leader-marks-until-second:damage-cap-0 leader-damage-taken-bonus:1 followers-entered:5 battle-evolves:2 played-original-costs:1/4 combo:3 cards-created:4
extra-pp:false extra-pp-armed:true evolved-this-turn:true attacked-leader-this-turn:false attacked-leader-last-turn:true deck-bottom:victory follower-attacked-this-turn:true leader-damaged-this-turn:true
hand first
hand:1 card:1
hand:2 card:2 state:{atk:+1}
board first
unit:1 card:3 kind:follower atk:1 atk-until-first:+1 atk-until-second:0 life:1 max-life:3 keywords:ward keywords-until-first:rush keywords-until-second:storm evolution:evolved entered-turn:2 attacks:1 destroyed:false countdown:2 sigils:0 fused-kinds:1 engage-used:true once-used:false seq-step:1 options-used:2 granted:1.1 held:1 hand-granted:1 board-loss:last-words copy-source:hand:first.1 fused-public:true tribes:6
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
engaged-amulets-this-turn:8
player second
life:20 max-life:20 max-pp:0 pp:0 ep:2 sep:2 deck-cost-halvings:0 cemetery:0 cards-sent-to-cemetery:0 turns-taken:0 leader-marks:- leader-marks-until-first:- leader-marks-until-second:- leader-damage-taken-bonus:0 followers-entered:0 battle-evolves:0 played-original-costs:- combo:0 cards-created:0
extra-pp:true extra-pp-armed:false evolved-this-turn:false attacked-leader-this-turn:false attacked-leader-last-turn:false deck-bottom:reaper follower-attacked-this-turn:false leader-damaged-this-turn:false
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
engaged-amulets-this-turn:none
"
    .to_string()
}

#[test]
fn the_text_writes_the_board_in_a_fixed_shape() {
    let game = board();
    assert_eq!(board_text(&game), expected());
    assert_eq!(board_hash(&game), Hash::of(expected().as_bytes()));
}

#[test]
fn the_engaged_amulets_word_distinguishes_not_acting_untyped_and_typed() {
    let line = |tribes: Option<Tribes>| {
        let mut game = board();
        game.players[Seat::First.index()]
            .tally
            .engaged_amulets_this_turn = tribes;
        board_text(&game)
            .lines()
            .find(|line| line.starts_with("engaged-amulets-this-turn:"))
            .expect("the word is written")
            .to_string()
    };
    assert_eq!(line(None), "engaged-amulets-this-turn:none");
    assert_eq!(line(Some(Tribes::NONE)), "engaged-amulets-this-turn:-");
    assert_eq!(
        line(Some(Tribes::EARTH_SIGIL)),
        "engaged-amulets-this-turn:8"
    );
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
        match &mut pending.draft.enactment {
            Enactment::Play { id, .. } => *id = rename(*id),
            Enactment::Evolve { unit, .. }
            | Enactment::Engage { unit, .. }
            | Enactment::Fuse { target: unit, .. } => *unit = rename(*unit),
            Enactment::Attack { attacker, .. } => *attacker = rename(*attacker),
            Enactment::ArmExtraPp { .. } | Enactment::EndTurn { .. } => {}
        }
        if let Some(unit) = &mut pending.draft.enactment.before_mut().unit {
            unit.id = rename(unit.id);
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
        .tally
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
    changed.players[1].deck[0].state_mut().spellboosts += 1;
    assert_ne!(board_text(&changed), text);
    assert_ne!(board_hash(&changed), hash);
}

#[test]
fn a_pending_choice_is_part_of_the_text() {
    let mut game = board();
    game.phase = Phase::Choosing(Seat::First);
    let card = ReserveCard::with_state(
        id(8),
        CardId::new(1),
        ReserveState {
            spellboosts: 2,
            ..Default::default()
        },
    );
    let ledger = Ledger {
        seat: Seat::First,
        pp: 3,
        extra_pp: false,
        extra_pp_armed: true,
        combo: 3,
        ep: 1,
        sep: 2,
        evolved_this_turn: true,
        hand_len: 2,
        unit: None,
    };
    game.pending = Some(cardsim_core::Pending {
        activation: Activation::Play {
            card: card.clone(),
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
        }],
        draft: Box::new(PendingDraft::new(
            Enactment::Play {
                before: ledger,
                seat: Seat::First,
                id: card.id,
                card: card.card(),
                played: PublicPlay {
                    paid: 1,
                    enhance: 0,
                    played_as: Some(CardId::new(2)),
                    entry: None,
                },
                original_cost: 1,
            },
            1,
        )),
    });
    let text = board_text(&game);
    assert!(
        text.contains(
            "pending\n\
             before first pp:3 extra-pp:false extra-pp-armed:true combo:3 ep:1 sep:2 \
             evolved-this-turn:true hand-len:2 target:none\n\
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

fn with_pending_before(pp: u8, extra_pp: bool, extra_pp_armed: bool) -> Game {
    let mut game = board();
    let card = ReserveCard::with_state(
        id(8),
        CardId::new(1),
        ReserveState {
            spellboosts: 2,
            ..Default::default()
        },
    );
    game.phase = Phase::Choosing(Seat::First);
    game.pending = Some(cardsim_core::Pending {
        activation: Activation::Play {
            card: card.clone(),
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
        }],
        draft: Box::new(PendingDraft::new(
            Enactment::Play {
                before: Ledger {
                    seat: Seat::First,
                    pp,
                    extra_pp,
                    extra_pp_armed,
                    combo: 3,
                    ep: 1,
                    sep: 2,
                    evolved_this_turn: true,
                    hand_len: 2,
                    unit: None,
                },
                seat: Seat::First,
                id: card.id,
                card: card.card(),
                played: PublicPlay {
                    paid: 1,
                    enhance: 0,
                    played_as: Some(CardId::new(2)),
                    entry: None,
                },
                original_cost: 1,
            },
            1,
        )),
    });
    game
}

#[test]
fn the_before_line_distinguishes_the_two_ways_to_pay() {
    let normal = with_pending_before(4, false, false);
    let extra = with_pending_before(3, true, true);
    let normal_text = board_text(&normal);
    let extra_text = board_text(&extra);
    let tail = |before: &str| {
        let base = expected().replacen("phase:main first", "phase:choosing first", 1);
        format!(
            "{base}pending\n\
             before first {before}\n\
             activation:play enhance:0 played-as:2\n\
             card:1 state:{{boost:2}}\n\
             slot:1 ability:2 filter:enemy-follower-life-at-most life:3 count:1 \
             picked:unit:first.1 picked-leader:false modes:1/2\n"
        )
    };
    let normal_before = "pp:4 extra-pp:false extra-pp-armed:false combo:3 ep:1 sep:2 \
                         evolved-this-turn:true hand-len:2 target:none";
    let extra_before = "pp:3 extra-pp:true extra-pp-armed:true combo:3 ep:1 sep:2 \
                        evolved-this-turn:true hand-len:2 target:none";
    assert_eq!(normal_text, tail(normal_before));
    assert_eq!(extra_text, tail(extra_before));
    assert_eq!(board_hash(&normal), Hash::of(normal_text.as_bytes()));
    assert_eq!(board_hash(&extra), Hash::of(extra_text.as_bytes()));
    assert_ne!(normal_text, extra_text);
    assert_ne!(board_hash(&normal), board_hash(&extra));
}

/// 宣言の前の攻撃力は、合計ではなく永続の分と期限の席ごとの分で書く。合計が同じでも内訳が違えば別の盤面。
#[test]
fn the_before_line_keeps_the_timed_attack_parts() {
    let with_atk = |atk: Timed<i32>| {
        let mut game = with_pending_before(4, false, false);
        let unit = game.players[0].board[0].id;
        game.pending
            .as_mut()
            .expect("the board is choosing")
            .draft
            .enactment
            .before_mut()
            .unit = Some(LedgerUnit {
            id: unit,
            evolution: Evolution::None,
            atk,
            life: 2,
            max_life: 2,
            engage_used: false,
        });
        board_text(&game)
    };
    let mut timed = Timed::settled(2);
    timed.grant(Seat::First, 1, 0);
    let settled = with_atk(Timed::settled(3));
    let boxed = with_atk(timed);
    assert!(
        settled.contains("atk:3 atk-until-first:0 atk-until-second:0 life:2"),
        "{settled}"
    );
    assert!(
        boxed.contains("atk:2 atk-until-first:+1 atk-until-second:0 life:2"),
        "{boxed}"
    );
}
