//! 盤面の操作から作れる行動が `legal_actions` と過不足なく一致することを確かめる。
//!
//! ランダムなデッキを作り、ランダム・greedy の行動で対局を進める。
//! runner に依存せず検査できるように対局の準備をこのテスト内に置く。

use cardsim_app::{ActionEntry, Button, Cards, Interaction, Zone};
use cardsim_core::{Action, CardDb, CardId, CardKind, Class, Game, Phase, Rng, Seat};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};
use std::collections::HashSet;

mod common;

const CLASSES: [Class; 7] = [
    Class::Sword,
    Class::Dragon,
    Class::Forest,
    Class::Portal,
    Class::Haven,
    Class::Abyss,
    Class::Rune,
];
const DECK_SIZE: usize = 40;
const MAX_COPIES: usize = 3;
/// 検査する対局数。
const GAMES: u64 = 200;

/// `class` とニュートラルの、スクリプトがありデッキに入れられるカード。カードID順。
///
/// 親から作る形（【結晶】のアミュレット・【アクセラレート】のスペル）は親の `alt_forms` に載る。
/// デッキには親だけを入れ、形は `Game::played_form` が親からプレイする。
fn card_pool(db: &CardDb, class: Class) -> Vec<CardId> {
    let alt_forms: HashSet<CardId> = db
        .iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect();
    let mut pool: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| db.contains(id))
        .filter(|&id| !id.is_token_set() && db.get(id).kind != CardKind::Crest)
        .filter(|&id| !alt_forms.contains(&id))
        .filter(|&id| matches!(db.get(id).class, c if c == class || c == Class::Neutral))
        .collect();
    pool.sort();
    pool.dedup();
    pool
}

fn random_deck(db: &CardDb, pool: &[CardId], rng: &mut Rng) -> Vec<CardId> {
    let mut copies: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut deck = Vec::with_capacity(DECK_SIZE);
    while deck.len() < DECK_SIZE {
        let id = pool[rng.below(pool.len())];
        let count = copies.entry(db.get(id).name.as_str()).or_default();
        if *count < MAX_COPIES {
            *count += 1;
            deck.push(id);
        }
    }
    deck
}

fn agent(greedy: bool, seed: u64) -> Box<dyn Agent> {
    if greedy {
        Box::new(GreedyAgent::new(seed))
    } else {
        Box::new(RandomAgent::new(seed))
    }
}

/// リーダー・場・手札の全操作位置。カードの無い枠も含む。
fn zones() -> Vec<Zone> {
    let mut zones = Vec::new();
    for seat in [Seat::First, Seat::Second] {
        zones.push(Zone::leader(seat));
        for slot in 0..5 {
            zones.push(Zone::board(seat, slot));
        }
        for slot in 0..9 {
            zones.push(Zone::hand(seat, slot));
        }
    }
    zones
}

/// `interaction` の場所とボタンをクリックして作れる行動。
/// `entries` は `actions` の結果（説明を作り直さない）。
fn reachable(
    interaction: &Interaction<'_>,
    legal: &[Action],
    entries: &[ActionEntry],
) -> HashSet<Action> {
    let mut reached: HashSet<Action> = entries.iter().map(|e| e.action).collect();
    for (button, action) in interaction.buttons() {
        if let Some(action) = action {
            assert!(
                legal.contains(&action),
                "{button:?} offers {action:?}, which is not legal"
            );
            reached.insert(action);
        }
    }
    for zone in zones() {
        for action in interaction.clicks(zone) {
            assert!(
                legal.contains(&action),
                "a press on {zone:?} offers {action:?}, which is not legal"
            );
            reached.insert(action);
        }
    }
    reached
}

fn check_position(cards: &Cards, game: &Game) {
    let db = cards.db();
    let catalog = cards.catalog();
    let legal = game.legal_actions(db);
    let legal_set: HashSet<Action> = legal.iter().copied().collect();
    let human = [true, true];
    let interaction = Interaction::new(game, db, catalog, human, true, [false; 4]);

    if let Phase::Mulligan(_) = game.phase {
        // マリガンの交換指定から作れる行動が合法手と過不足なく一致する。
        let mut made = HashSet::new();
        for mask in 0..16u8 {
            let mut swaps = [false; 4];
            for (i, swap) in swaps.iter_mut().enumerate() {
                *swap = mask & (1 << i) != 0;
            }
            let interaction = Interaction::new(game, db, catalog, human, true, swaps);
            let action = interaction.mulligan_action();
            assert_eq!(action, Action::Mulligan { swap: mask });
            assert!(legal.contains(&action), "{action:?} is not legal");
            assert!(
                interaction.buttons().iter().any(
                    |(button, offered)| *button == Button::Mulligan && *offered == Some(action)
                ),
                "the mulligan box's confirm does not offer {action:?}"
            );
            made.insert(action);
            assert!(interaction.clicks(Zone::leader(Seat::First)).is_empty());
        }
        assert_eq!(made, legal_set);
        return;
    }

    // 対局が終わった後は何もクリックできない。
    if game.is_over() {
        assert!(legal.is_empty());
        assert!(!interaction.operable());
        let entries = interaction.actions(cardsim_app::Labels::JA);
        assert!(reachable(&interaction, &legal, &entries).is_empty());
        assert!(interaction.buttons().is_empty());
        return;
    }

    // 行動の一覧は `legal_actions` そのもの。
    // 順も同じ。
    // 一覧は説明を作るので、作り直さずに場所とボタンの検査にも渡す。
    let entries = interaction.actions(cardsim_app::Labels::JA);
    assert_eq!(
        entries.iter().map(|e| e.action).collect::<Vec<_>>(),
        legal,
        "the action list differs from legal_actions at {:?}",
        game.phase
    );
    assert_eq!(reachable(&interaction, &legal, &entries), legal_set);
    assert!(interaction.operable());
    check_sources_and_drops(&interaction, game, &legal);
}

/// 古い手を見ている画面は行動できない。
/// `can_advance` が偽なら `actions`・`buttons`・`sources`・`clicks` はどれも空になる。
/// 空になる条件は段階ごとに違うので、マリガン・メイン・選択待ちの各段階で1度ずつ確かめる（同じ段階なら、どの位置でも結果は同じ）。
fn check_frozen(cards: &Cards, game: &Game) {
    let frozen = Interaction::new(
        game,
        cards.db(),
        cards.catalog(),
        [true, true],
        false,
        [false; 4],
    );
    assert!(!frozen.operable());
    assert!(frozen.actions(cardsim_app::Labels::JA).is_empty());
    assert!(frozen.buttons().is_empty());
    assert!(frozen.sources().is_empty());
    assert!(zones().iter().all(|&zone| frozen.clicks(zone).is_empty()));
}

/// `check_frozen` を確かめる段階の添え字。マリガン・メイン・選択待ち。
fn frozen_slot(phase: Phase) -> Option<usize> {
    match phase {
        Phase::Mulligan(_) => Some(0),
        Phase::Main(_) => Some(1),
        Phase::Choosing(_) => Some(2),
        Phase::Over(_) => None,
    }
}

/// カードを起点として取得した行動が、起点を持つ合法手と過不足なく一致する。
/// 落とし先を持つ行動は、起点から落とし先へのドラッグでその行動になる。
fn check_sources_and_drops(interaction: &Interaction<'_>, game: &Game, legal: &[Action]) {
    let all: Vec<Zone> = zones()
        .into_iter()
        .chain([Zone::field(Seat::First), Zone::field(Seat::Second)])
        .collect();
    if !matches!(game.phase, Phase::Main(_)) {
        assert!(interaction.sources().is_empty());
        assert!(all.iter().all(|&zone| {
            interaction
                .actions_from(zone, cardsim_app::Labels::JA)
                .is_empty()
        }));
        return;
    }
    let with_source: Vec<Action> = legal
        .iter()
        .copied()
        .filter(|&action| interaction.source(action).is_some())
        .collect();
    let mut from_sources: Vec<Action> = Vec::new();
    for zone in all.iter().copied() {
        let entries = interaction.actions_from(zone, cardsim_app::Labels::JA);
        assert_eq!(
            interaction.sources().contains(&zone),
            !entries.is_empty(),
            "{zone:?} is a source exactly when it starts an action"
        );
        from_sources.extend(entries.into_iter().map(|entry| entry.action));
    }
    from_sources.sort_by_key(|action| action.index());
    let mut expected = with_source.clone();
    expected.sort_by_key(|action| action.index());
    assert_eq!(from_sources, expected);
    for action in with_source {
        let from = interaction.source(action).expect("filtered");
        match interaction.destination(action) {
            Some(onto) => {
                assert!(interaction.drop_targets(from).contains(&onto));
                assert_eq!(interaction.drop_action(from, onto), Some(action));
            }
            None => assert!(matches!(
                action,
                Action::Evolve { .. }
                    | Action::SuperEvolve { .. }
                    | Action::Engage { .. }
                    | Action::Fuse { .. }
            )),
        }
    }
    // 落とし先でない場所に落としても行動にならない。
    for &from in &interaction.sources() {
        let targets = interaction.drop_targets(from);
        for &onto in &all {
            assert_eq!(
                interaction.drop_action(from, onto).is_some(),
                targets.contains(&onto)
            );
        }
    }
}

/// 1局の全局面を検査し、局面数と `check_frozen` で検査した段階を返す。
fn check_seed(cards: &Cards, db: &CardDb, seed: u64) -> (usize, [bool; 3]) {
    let mut positions = 0usize;
    let mut frozen_checked = [false; 3];
    let mut rng = Rng::new(seed ^ 0xF022_F022);
    let classes = [0, 1].map(|_| CLASSES[rng.below(CLASSES.len())]);
    let decks = classes.map(|class| random_deck(db, &card_pool(db, class), &mut rng));
    let policies = [0, 1].map(|_| rng.below(2) == 1);
    let mut agents = [
        agent(policies[0], seed * 2),
        agent(policies[1], seed * 2 + 1),
    ];
    let mut game = Game::new(db, decks, seed).expect("a random deck is a valid deck");
    while !game.is_over() {
        if let Some(slot) = frozen_slot(game.phase)
            && !frozen_checked[slot]
        {
            check_frozen(cards, &game);
            frozen_checked[slot] = true;
        }
        check_position(cards, &game);
        positions += 1;
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action)
            .expect("an agent picks a legal action");
    }
    check_position(cards, &game);
    positions += 1;
    (positions, frozen_checked)
}

type SeedFailure = (u64, String);
type WorkerResult = (usize, [bool; 3], Vec<SeedFailure>);

/// 捕捉したパニックのメッセージ。
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_string())
        })
        .unwrap_or_else(|| "unknown panic".to_string())
}

#[test]
fn interaction_matches_legal_actions() {
    let cards = common::table_cards(None);
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results: Vec<WorkerResult> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let cards = &cards;
                s.spawn(move || {
                    let mut positions = 0usize;
                    let mut frozen_checked = [false; 3];
                    let mut failures = Vec::new();
                    for seed in (w as u64..GAMES).step_by(workers) {
                        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            check_seed(cards, cards.db(), seed)
                        }));
                        match run {
                            Ok((count, frozen)) => {
                                positions += count;
                                for (checked, found) in frozen_checked.iter_mut().zip(frozen) {
                                    *checked |= found;
                                }
                            }
                            Err(payload) => {
                                failures.push((seed, panic_text(payload.as_ref())));
                            }
                        }
                    }
                    (positions, frozen_checked, failures)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker"))
            .collect()
    });
    let positions: usize = results.iter().map(|result| result.0).sum();
    let mut frozen_checked = [false; 3];
    let mut failures: Vec<SeedFailure> = Vec::new();
    for result in results {
        for (checked, found) in frozen_checked.iter_mut().zip(result.1) {
            *checked |= found;
        }
        failures.extend(result.2);
    }
    failures.sort_by_key(|failure| failure.0);
    if let Some((seed, first)) = failures.first() {
        panic!(
            "{} failing seeds, the first: seed {seed}: {first}",
            failures.len()
        );
    }
    assert_eq!(
        frozen_checked, [true; 3],
        "the frozen screen was checked at the mulligan, main and choosing phases"
    );
    println!("{positions} positions in {GAMES} games");
    assert!(positions > 5_000, "only {positions} positions were checked");
}
