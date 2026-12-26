//! 中身を抜いた盤面（[`Game::hide`]）と、同じ個体にランダムなカードを詰めた盤面を突き合わせる。
//!
//! 中身を抜いた盤面で手が通れば、同じ手の解決後に公開情報と見えている手札が両盤面で一致する。
//! 期待値にはふつうの対局の処理を使い、手を止める判定には頼らない。

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cardsim_core::{
    Action, ActionError, CardDb, CardDef, CardId, CardKind, Effect, Game, HiddenGame, InstanceId,
    Phase, Pick, RandomValue, ReserveCard, Rng, Seat,
};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};
use cardsim_probe::fuzz::Setup;

/// 詰めるカード：手札か山札に入りうる全部のカード（トークンも）から、【直接召喚】を持つカードを除く。
/// 詰めたカードの【直接召喚】が働くと、中身を抜いた盤面ではその能力を数えないため比較できない。
/// クレストと、親のカードからだけプレイする形（`alt_forms`）は、手札にも山札にも入らない。
fn filler_pool(db: &CardDb) -> Vec<CardId> {
    let alt_forms: BTreeSet<CardId> = db
        .iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect();
    let direct_summon = |def: &CardDef| {
        def.abilities.iter().any(
            |a| matches!(&a.effect, Effect::If(_, inner) if matches!(**inner, Effect::DirectSummon)),
        )
    };
    let pool: BTreeSet<CardId> = db
        .iter()
        .filter(|def| def.kind != CardKind::Crest && !alt_forms.contains(&def.id))
        .filter(|def| !direct_summon(def))
        .map(|def| def.id)
        .collect();
    assert!(
        pool.iter().any(|id| id.is_token_set()),
        "tokens can be in a hand or a deck"
    );
    pool.into_iter().collect()
}
/// 行動の種類。止まった割合を分けて数える。
fn kind(action: Action) -> &'static str {
    match action {
        Action::Mulligan { .. } => "mulligan",
        Action::Play { .. } => "play",
        Action::Attack { .. } => "attack",
        Action::Evolve { .. } => "evolve",
        Action::SuperEvolve { .. } => "super-evolve",
        Action::Engage { .. } => "engage",
        Action::Fuse { .. } => "fuse",
        Action::Choose(_) => "choose",
        Action::ArmExtraPp => "extra-pp",
        Action::EndTurn => "end-turn",
    }
}

#[derive(Default)]
struct Counts {
    passed: u32,
    stopped: u32,
}

/// 中身を抜く個体を選ぶ。山札は全体かそのまま、手札は全体か1枚ずつ判定する。選択中の起点と選択済みの札は除く。
fn pick_hidden(game: &Game, rng: &mut Rng) -> Vec<InstanceId> {
    let mut used = BTreeSet::new();
    if let Some(pending) = &game.pending {
        match &pending.activation {
            cardsim_core::Activation::Play { card, .. } => {
                used.insert(card.id);
            }
            cardsim_core::Activation::Fuse { card } => {
                used.insert(*card);
            }
            _ => {}
        }
        used.extend(pending.slots.iter().flat_map(|s| s.picked.iter().copied()));
    }
    let mut out = Vec::new();
    for player in &game.players {
        if rng.below(2) == 0 && !player.deck.iter().any(|c| used.contains(&c.id)) {
            out.extend(player.deck.iter().map(|c| c.id));
        }
        let all = rng.below(4) == 0;
        for card in &player.hand {
            if !used.contains(&card.id) && (all || rng.below(2) == 0) {
                out.push(card.id);
            }
        }
    }
    out
}

/// `hidden` の個体にランダムなカードを詰めた盤面。
fn stuffed(game: &Game, hidden: &[InstanceId], pool: &[CardId], rng: &mut Rng) -> Game {
    let mut game = game.clone();
    game.detach_with_seed(0);
    game.give_values(Vec::new());
    for player in &mut game.players {
        for card in player
            .hand
            .iter_mut()
            .chain(player.deck.iter_mut())
            .filter(|c| hidden.contains(&c.id))
        {
            *card = ReserveCard::new(card.id, pool[rng.below(pool.len())]);
        }
    }
    game
}

/// 詰めた盤面で `action` を指し、使った乱数の値を返す。
fn step_stuffed(db: &CardDb, game: &mut Game, action: Action, rng: &mut Rng) -> Vec<RandomValue> {
    let mut values: Vec<RandomValue> = Vec::new();
    loop {
        let mut trial = game.clone();
        trial.give_values(values.clone());
        match trial.step(db, action) {
            Ok(()) => {
                *game = trial;
                return values;
            }
            Err(ActionError::NeedsValue(request)) => {
                values.push(request.candidates[rng.below(request.candidates.len())].clone());
            }
            Err(error) => panic!("{action:?} failed on the stuffed board: {error:?}"),
        }
    }
}

/// 中身を抜いた盤面で `action` を実行する。乱数の候補を `queue` の実際の値と照合し、成功したら使った値を除く。
/// 成功なら `true`、中身の無い札を参照して止まったら `false`。
fn step_hidden(
    db: &CardDb,
    game: &mut HiddenGame,
    action: Action,
    queue: &mut VecDeque<RandomValue>,
) -> Result<bool, String> {
    let mut values: Vec<RandomValue> = Vec::new();
    loop {
        match game.step(db, action, values.clone()) {
            Ok(()) => {
                queue.drain(..values.len());
                return Ok(true);
            }
            Err(ActionError::Unseen { .. }) => return Ok(false),
            Err(ActionError::NeedsValue(request)) => {
                let Some(actual) = queue.get(values.len()) else {
                    return Err(format!(
                        "needs a value the stuffed board never drew: {request:?}"
                    ));
                };
                let Some(value) = request.candidates.iter().find(|c| c.matches(actual)) else {
                    return Err(format!(
                        "no candidate matches {actual:?}: {:?}",
                        request.candidates
                    ));
                };
                values.push(value.clone());
            }
            Err(error) => return Err(format!("failed on the hidden board: {error:?}")),
        }
    }
}

/// 同じ起動の解決が終わるまで両方の盤面を進める。
/// 詰めた盤面でだけ【融合】が自動で終わったら、中身を抜いた盤面では `Pick::Done` を選ぶ。
/// 最後まで解決できれば `true`、中身の無い札の参照で止まれば `false`。
fn drive(
    db: &CardDb,
    full: &mut Game,
    hidden: &mut HiddenGame,
    action: Action,
    rng: &mut Rng,
) -> Result<bool, String> {
    let mut queue = VecDeque::new();
    let (mut next_full, mut next_hidden) = (Some(action), Some(action));
    loop {
        if let Some(action) = next_full {
            if !full.legal_actions(db).contains(&action) {
                return Err(format!("{action:?} is not legal on the stuffed board"));
            }
            queue.extend(step_stuffed(db, full, action, rng));
        }
        if let Some(action) = next_hidden
            && !step_hidden(db, hidden, action, &mut queue)?
        {
            return Ok(false);
        }
        match (full.phase, hidden.phase()) {
            (Phase::Choosing(a), Phase::Choosing(b)) if a == b => {
                let full_legal = full.legal_actions(db);
                let shared: Vec<Action> = hidden
                    .legal_actions(db)
                    .into_iter()
                    .filter(|a| full_legal.contains(a))
                    .collect();
                if shared.is_empty() {
                    return Err("no choice is legal on both boards".into());
                }
                let choice = shared[rng.below(shared.len())];
                (next_full, next_hidden) = (Some(choice), Some(choice));
            }
            (_, Phase::Choosing(_)) => {
                let done = Action::Choose(Pick::Done);
                if !hidden.legal_actions(db).contains(&done) {
                    return Err("only the hidden board is still choosing".into());
                }
                (next_full, next_hidden) = (None, Some(done));
            }
            (Phase::Choosing(_), _) => {
                return Err("only the stuffed board is still choosing".into());
            }
            _ => break,
        }
    }
    if !queue.is_empty() {
        return Err(format!("the hidden board left values unused: {queue:?}"));
    }
    Ok(true)
}

/// 公開情報と、中身を抜いた盤面で見えている手札が一致するか。
fn compare(full: &Game, hidden: &HiddenGame) -> Result<(), String> {
    let check =
        |what: &str, same: bool| same.then_some(()).ok_or_else(|| format!("{what} differs"));
    check("phase", full.phase == hidden.phase())?;
    check("turn", full.turn == hidden.turn())?;
    for seat in [Seat::First, Seat::Second] {
        let (p, side) = (full.player(seat), hidden.side(seat));
        check("life", (p.life, p.max_life) == (side.life, side.max_life))?;
        check("pp", (p.pp, p.max_pp) == (side.pp, side.max_pp))?;
        check("evolution points", (p.ep, p.sep) == (side.ep, side.sep))?;
        check("combo", p.combo == side.combo)?;
        check(
            "extra pp",
            (p.extra_pp, p.extra_pp_armed) == (side.extra_pp, side.extra_pp_armed),
        )?;
        check("cemetery", p.cemetery == side.cemetery)?;
        check("turns taken", p.turns_taken == side.turns_taken)?;
        check("hand size", p.hand.len() == side.hand_len)?;
        check("deck size", p.deck.len() == side.deck_len)?;
        check("banished count", p.banished.len() == side.banished_len)?;
        check("board", p.board.as_slice() == side.board)?;
        check("leader area", p.leader_area == *side.leader_area)?;
        check("leader marks", p.leader_marks == *side.leader_marks)?;
        for (card, (_, seen)) in p.hand.iter().zip(hidden.hand(seat)) {
            if let Some((id, state)) = seen {
                check(
                    "a visible hand card",
                    (card.card(), card.state()) == (id, state),
                )?;
            }
        }
    }
    Ok(())
}

/// 中身を抜いた盤面を捨てずに続けて指す手の数。後の手やターンをまたいでから現れる食い違いも見つける。
const LINE_LEN: usize = 12;

/// `games` 局を進め、抽出した局面ごとに中身を抜いた盤面の合法手を全部突き合わせる。
/// 通った手の後は、止まるまで [`LINE_LEN`] 手まで続ける。
fn compare_games(games: u64, every: usize) -> BTreeMap<&'static str, Counts> {
    let db = common::card_db();
    let pool = filler_pool(&db);
    let mut counts: BTreeMap<&'static str, Counts> = BTreeMap::new();
    for seed in 0..games {
        let setup = Setup::from_seed(&db, seed);
        let mut game = Game::new(&db, setup.decks.clone(), seed).expect("a valid deck");
        let mut rng = Rng::new(seed ^ 0x51DE);
        let mut agents: [Box<dyn Agent>; 2] = [
            Box::new(GreedyAgent::new(seed)),
            Box::new(RandomAgent::new(seed + 1)),
        ];
        let mut step = 0;
        while !game.is_over() && step < 400 {
            if step % every == 0 {
                let ids = pick_hidden(&game, &mut rng);
                let hidden = game
                    .hide(&ids)
                    .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e}"));
                let full = stuffed(&game, &ids, &pool, &mut rng);
                for action in hidden.legal_actions(&db) {
                    let (mut full, mut hidden) = (full.clone(), hidden.clone());
                    let mut line = vec![action];
                    loop {
                        let action = line[line.len() - 1];
                        let passed = drive(&db, &mut full, &mut hidden, action, &mut rng)
                            .and_then(|passed| {
                                if passed {
                                    compare(&full, &hidden)?;
                                }
                                Ok(passed)
                            })
                            .unwrap_or_else(|e| panic!("seed {seed} step {step} {line:?}: {e}"));
                        // 止まった割合は、中身を抜いた直後の1手だけで数える。
                        if line.len() == 1 {
                            let count = counts.entry(kind(action)).or_default();
                            if passed {
                                count.passed += 1;
                            } else {
                                count.stopped += 1;
                            }
                        }
                        if !passed || hidden.is_over() || line.len() == LINE_LEN {
                            break;
                        }
                        let legal = hidden.legal_actions(&db);
                        if legal.is_empty() {
                            break;
                        }
                        line.push(legal[rng.below(legal.len())]);
                    }
                }
            }
            let seat = game.deciding_seat().expect("the game is not over");
            let action = agents[seat.index()].act(&db, &game);
            game.step(&db, action).expect("a legal action");
            step += 1;
        }
    }
    counts
}

#[expect(
    clippy::print_stdout,
    reason = "the stop rates are read from the test output"
)]
fn report(counts: &BTreeMap<&'static str, Counts>) {
    for (kind, c) in counts {
        let total = c.passed + c.stopped;
        println!(
            "{kind}: {} of {total} stopped ({:.1}%)",
            c.stopped,
            f64::from(c.stopped) * 100.0 / f64::from(total)
        );
    }
}

#[test]
fn an_action_that_passes_on_a_hidden_board_matches_the_board_with_the_hidden_cards_filled_in() {
    let counts = compare_games(400, 3);
    report(&counts);
    // 手が停止した場合は比較しないため、通った手が十分にあることを確かめる。
    for kind in ["play", "attack", "end-turn"] {
        assert!(
            counts.get(kind).is_some_and(|c| c.passed > 100),
            "too few {kind} actions were compared"
        );
    }
}

/// 中身の無い札があっても通る手と、参照して止まる手を実際のカードで確かめる。
mod stops {
    use cardsim_core::{
        Action, ActionError, CardId, Crest, Game, HiddenGame, InstanceId, Pick, RandomValue,
        ReserveCard, Seat, Target,
    };

    use cardsim_kamo::{UnseenValue, ValueRow};

    use super::common;

    /// (card:10021110)。【疾走】を持つ1/1。
    const QUICKBLADER: u32 = 10021110;
    /// (card:10001120)。進化すると山札から1枚引く。
    const LEAH: u32 = 10001120;
    /// (card:10101110)。手札1枚をデッキに戻して1枚引く。
    const RUBY: u32 = 10101110;
    /// (card:10904110)。デッキで働く【直接召喚】を持つ。
    const ZERAEL: u32 = 10904110;
    /// 【スペルブースト時】にコストが下がるフォロワー。
    const SPELLBOOSTED: u32 = 10032120;
    /// (card:10973310)。デッキの重複を調べるスペル。
    const HAKUGA: u32 = 10973310;
    /// (card:10563210)。【アクト】で手札を戻して引く。
    const AMULET: u32 = 10563210;
    /// (card:10564122)。引いた札のコストを読む。
    const CREST: u32 = 10564122;
    /// (card:10303210)。重複したデッキ内カードを消滅させる。
    const SLATE: u32 = 10303210;
    /// (card:10971110)。デッキに重複が無いかで選ぶ数が変わる。
    const RUSTY: u32 = 10971110;

    /// 先攻のメインフェーズ。両者のPPは10で、進化できるターン数に達している。
    fn game() -> (cardsim_core::CardDb, Game) {
        let db = common::card_db();
        let deck = vec![CardId::new(QUICKBLADER); 40];
        let mut game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        for _ in 0..2 {
            game.step(&db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
        }
        for player in &mut game.players {
            player.max_pp = 10;
            player.pp = 10;
            player.turns_taken = 10;
        }
        (db, game)
    }

    fn set_hand(game: &mut Game, seat: Seat, cards: &[u32]) {
        let hand = cards
            .iter()
            .map(|&c| ReserveCard::new(game.alloc_id(), CardId::new(c)))
            .collect();
        game.players[seat.index()].hand = hand;
    }

    fn set_deck(game: &mut Game, seat: Seat, cards: &[u32]) {
        let deck: Vec<ReserveCard> = cards
            .iter()
            .map(|&c| ReserveCard::new(game.alloc_id(), CardId::new(c)))
            .collect();
        game.players[seat.index()].deck = deck.into();
    }

    fn deck_of(game: &Game, seat: Seat) -> Vec<InstanceId> {
        game.players[seat.index()]
            .deck
            .iter()
            .map(|c| c.id)
            .collect()
    }

    /// 乱数の値が足りなければ候補の先頭を追加してやり直す。
    fn step(
        db: &cardsim_core::CardDb,
        game: &mut HiddenGame,
        action: Action,
    ) -> Result<(), ActionError> {
        let mut values: Vec<RandomValue> = Vec::new();
        loop {
            match game.step(db, action, values.clone()) {
                Err(ActionError::NeedsValue(request)) => {
                    values.push(request.candidates[0].clone());
                }
                other => return other,
            }
        }
    }

    fn pass(db: &cardsim_core::CardDb, game: &mut HiddenGame, action: Action) {
        step(db, game, action).unwrap_or_else(|e| panic!("{action:?} stopped: {e:?}"));
    }

    fn stops(db: &cardsim_core::CardDb, game: &mut HiddenGame, action: Action) {
        let before = game.state_hash();
        let turn = game.turn();
        let error = step(db, game, action).expect_err("the action stops");
        assert!(matches!(error, ActionError::Unseen { .. }), "{error:?}");
        assert_eq!(
            game.state_hash(),
            before,
            "a stopped action changes nothing"
        );
        assert_eq!(game.turn(), turn);
    }

    fn seen_hand(game: &HiddenGame, seat: Seat) -> Vec<Option<u32>> {
        game.hand(seat)
            .map(|(_, seen)| seen.map(|(card, _)| card.raw()))
            .collect()
    }

    fn hidden_hand_and_deck(
        game: &Game,
        seat: Seat,
        positions: &[usize],
        with_deck: bool,
    ) -> HiddenGame {
        let mut ids: Vec<InstanceId> = positions
            .iter()
            .map(|&i| game.players[seat.index()].hand[i].id)
            .collect();
        if with_deck {
            ids.extend(deck_of(game, seat));
        }
        game.hide(&ids).expect("a whole deck and hand cards")
    }

    #[test]
    fn an_unseen_card_in_the_hand_does_not_stop_play_evolve_draw_attack_or_end_turn() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[LEAH, QUICKBLADER, QUICKBLADER]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[2], true);
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        pass(
            &db,
            &mut hidden,
            Action::Attack {
                attacker: 1,
                target: Target::Leader,
            },
        );
        pass(&db, &mut hidden, Action::Evolve { unit: 0 });
        assert_eq!(
            seen_hand(&hidden, Seat::First),
            [None, None],
            "the evolve draw adds an unseen card"
        );
        pass(&db, &mut hidden, Action::EndTurn);
    }

    #[test]
    fn a_deck_checking_spell_in_the_hand_does_not_block_an_unrelated_attack() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[QUICKBLADER]);
        game.step(&db, Action::Play { hand: 0 }).expect("a unit");
        game.step(&db, Action::EndTurn).expect("end turn");
        set_hand(&mut game, Seat::Second, &[QUICKBLADER]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("an enemy unit");
        game.step(&db, Action::EndTurn).expect("end turn");
        set_hand(&mut game, Seat::First, &[HAKUGA]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        let attack = Action::Attack {
            attacker: 0,
            target: Target::Leader,
        };
        let (legal, dropped) = hidden.legal_actions_with_dropped(&db);
        assert!(legal.contains(&attack));
        assert!(
            !legal.contains(&Action::Play { hand: 0 }),
            "the spell asks the deck"
        );
        assert!(dropped);
        pass(&db, &mut hidden, attack);
    }

    #[test]
    fn returning_a_direct_summon_card_to_an_unseen_deck_stops_but_others_pass() {
        let (db, mut game) = game();
        set_hand(
            &mut game,
            Seat::First,
            &[RUBY, ZERAEL, QUICKBLADER, SPELLBOOSTED],
        );
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        pass(&db, &mut hidden, Action::Play { hand: 0 });
        stops(&db, &mut hidden.clone(), Action::Choose(Pick::Hand(0)));
        pass(&db, &mut hidden.clone(), Action::Choose(Pick::Hand(1)));
        pass(&db, &mut hidden, Action::Choose(Pick::Hand(2)));
    }

    #[test]
    fn seen_and_unseen_cards_returned_together_to_an_empty_deck_do_not_mix() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[AMULET]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("the amulet enters");
        set_hand(&mut game, Seat::First, &[QUICKBLADER, LEAH]);
        set_deck(&mut game, Seat::First, &[]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[1], false);
        pass(&db, &mut hidden, Action::Engage { unit: 0 });
        assert_eq!(
            seen_hand(&hidden, Seat::First),
            [None, None],
            "the whole deck was hidden before the draws"
        );
    }

    #[test]
    fn a_drawn_card_cost_ability_stops_at_an_unseen_draw() {
        let (db, mut game) = game();
        set_deck(&mut game, Seat::Second, &[QUICKBLADER; 5]);
        let plain = hidden_hand_and_deck(&game, Seat::Second, &[], true);
        let id = game.alloc_id();
        game.players[Seat::Second.index()]
            .leader_area
            .crests
            .push(Crest {
                id,
                card: CardId::new(CREST),
                countdown: None,
                once_used: false,
                options_used: 0,
                seq_step: 0,
            });
        let mut hidden = hidden_hand_and_deck(&game, Seat::Second, &[], true);
        let value = RandomValue::UnseenDeckCard { seat: Seat::Second };
        assert!(matches!(
            hidden.step(&db, Action::EndTurn, Vec::new()),
            Err(ActionError::NeedsValue(_))
        ));
        let turn = hidden.turn();
        let before = hidden.state_hash();
        assert_eq!(
            hidden.step(&db, Action::EndTurn, vec![value.clone()]),
            Err(ActionError::Unseen { turn: turn + 1 })
        );
        assert_eq!(hidden.state_hash(), before);
        let mut plain = plain;
        plain
            .step(&db, Action::EndTurn, vec![value])
            .expect("no ability asks about the drawn card");
    }

    #[test]
    fn a_value_of_an_unseen_card_cannot_be_written_to_a_record() {
        for value in [
            RandomValue::UnseenDeckCard { seat: Seat::First },
            RandomValue::UnseenHandCard {
                seat: Seat::Second,
                position: 0,
            },
        ] {
            assert_eq!(ValueRow::from_random(value, false), Err(UnseenValue));
        }
    }

    #[test]
    fn deck_duplicate_conditions_stop_instead_of_failing_to_match() {
        let (db, mut game) = game();
        set_hand(&mut game, Seat::First, &[SLATE, RUSTY]);
        let mut hidden = hidden_hand_and_deck(&game, Seat::First, &[], true);
        stops(&db, &mut hidden, Action::Play { hand: 0 });
        stops(&db, &mut hidden, Action::Play { hand: 1 });
    }
}

/// 手動で局数を増やす例：`CARDSIM_HIDDEN_GAMES=2000 cargo test -p cardsim-probe --release --test hidden_board -- --ignored --nocapture`
#[test]
#[ignore = "a long run for hand use"]
fn many_hidden_boards_match_the_filled_in_boards() {
    let games = std::env::var("CARDSIM_HIDDEN_GAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000);
    report(&compare_games(games, 1));
}
