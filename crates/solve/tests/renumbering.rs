//! 番号を付け替える前後の盤面に同じ行動と乱数の値を与え、合法手や行動の成否、探索用のキーが毎手一致することを確かめる。
//!
//! 番号の付け替えにはキーを計算するコードを使わない。

mod common;

use std::collections::{BTreeMap, BTreeSet};

use cardsim_core::{
    Action, CardDb, CardId, CardKind, Game, GameParts, InstanceId, Phase, RandomValue, Rng, Seat,
    StepError, ValuesFailure,
};

/// コピー元の参照（`copy_source`）、持ち主だけが知る番号、対象の選択を試しやすいカード。
const FEATURED: &[u32] = &[
    10711110, // (card:10711110)
    10313110, // (card:10313110)
    10912120, // (card:10912120)
    10514110, // (card:10514110)
    10802310, // (card:10802310)
    common::ENCROACHED_WORLD,
    common::DRAGONEWT_CRUSH,
    common::FIRE_LIZARD,
];

/// 手札・山札・場に置けるカードの一覧。
fn pool(db: &CardDb) -> Vec<CardId> {
    let alt_forms: BTreeSet<CardId> = db
        .iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect();
    let pool: BTreeSet<CardId> = db
        .iter()
        .filter(|def| def.kind != CardKind::Crest && !alt_forms.contains(&def.id))
        .map(|def| def.id)
        .collect();
    pool.into_iter().collect()
}

/// 盤面を組み直すときに付け替える番号ごとに `f` を呼ぶ。
fn for_each_id(game: &mut Game, mut f: impl FnMut(&mut InstanceId)) {
    for player in &mut game.players {
        for card in &mut player.hand {
            f(&mut card.id);
        }
        for card in &mut player.deck {
            f(&mut card.id);
        }
        for unit in &mut player.board {
            f(&mut unit.id);
            f(&mut unit.copy_source);
        }
        for crest in &mut player.leader_area.crests {
            f(&mut crest.id);
        }
    }
}

/// 先攻だけが知る番号は1、後攻だけが知る番号は2、それ以外は0。
fn class(id: InstanceId) -> usize {
    match id.hidden_owner() {
        None => 0,
        Some(Seat::First) => 1,
        Some(Seat::Second) => 2,
    }
}

/// `game` を組み直す。`renumber` に乱数生成器を渡すと、同じ種類の番号どうしを1対1で付け替える。
fn rebuilt(game: &Game, renumber: Option<&mut Rng>) -> Game {
    assert!(matches!(game.phase, Phase::Main(_)) && game.pending.is_none());
    let mut copy = game.clone();
    let mut next_id = game.next_instance_id();
    let mut next_hidden_id = [Seat::First, Seat::Second].map(|seat| game.next_hidden_id(seat));
    if let Some(rng) = renumber {
        let mut old = BTreeSet::new();
        for_each_id(&mut copy, |id| {
            if *id != InstanceId::NONE && *id != InstanceId::HAND_COPY {
                old.insert(*id);
            }
        });
        let bases = [
            0,
            InstanceId::hidden_base(Seat::First),
            InstanceId::hidden_base(Seat::Second),
        ];
        let mut map = BTreeMap::new();
        let mut ends = bases;
        for (kind, base) in bases.into_iter().enumerate() {
            let members: Vec<InstanceId> = old
                .iter()
                .copied()
                .filter(|&id| class(id) == kind)
                .collect();
            // 間を空けた番号を作り、並べ替えて配る。
            let mut end = base;
            let mut new: Vec<InstanceId> = members
                .iter()
                .map(|_| {
                    end += 1 + rng.below(3) as u32;
                    InstanceId(end)
                })
                .collect();
            for i in (1..new.len()).rev() {
                new.swap(i, rng.below(i + 1));
            }
            ends[kind] = end + 1 + rng.below(100) as u32;
            map.extend(members.into_iter().zip(new));
        }
        for_each_id(&mut copy, |id| {
            if let Some(&new) = map.get(id) {
                *id = new;
            }
        });
        next_id = ends[0];
        next_hidden_id = [ends[1], ends[2]];
    }
    Game::from_parts(GameParts {
        players: copy.players,
        phase: copy.phase,
        turn: copy.turn,
        pending: None,
        next_id,
        next_hidden_id,
        // 組み直した後は値を与えて指すので、乱数は引かない。
        seed: 0,
    })
}

/// 1手の結果と、`Values` が手を止めた場合の理由。
type Done = (Result<(), StepError>, Option<ValuesFailure>);

/// 値が尽きるたびに候補から1つ選んで足し、`action` を流し直す。与えた値と、値を尋ねられるたびの候補も返す。
fn step_choosing_values(
    db: &CardDb,
    game: &mut Game,
    action: Action,
    rng: &mut Rng,
) -> (Done, Vec<RandomValue>, Vec<Vec<RandomValue>>) {
    let mut values = Vec::new();
    let mut asked = Vec::new();
    loop {
        let (answers, result) = game.step_with_values(db, action, values.clone());
        match (result, answers.into_failure()) {
            (Err(StepError::Stopped), Some(ValuesFailure::Exhausted(request))) => {
                values.push(request.candidates[rng.below(request.candidates.len())].clone());
                asked.push(request.candidates);
            }
            done => return (done, values, asked),
        }
    }
}

/// [`step_choosing_values`] と同じ値で `action` を流し、同じ候補を尋ねられることを確かめる。
/// 山札は順の無い集まりなので、候補の並びは比べない。
fn step_with_values(
    db: &CardDb,
    game: &mut Game,
    action: Action,
    values: &[RandomValue],
    asked: &[Vec<RandomValue>],
    at: &str,
) -> Done {
    for (given, expected) in asked.iter().enumerate() {
        let (answers, result) = game.step_with_values(db, action, values[..given].to_vec());
        let (Err(StepError::Stopped), Some(ValuesFailure::Exhausted(request))) =
            (result, answers.into_failure())
        else {
            panic!("{at}: no value was asked");
        };
        let count = |list: &[RandomValue], value: &RandomValue| {
            list.iter().filter(|&other| other == value).count()
        };
        let same = request.candidates.len() == expected.len()
            && expected
                .iter()
                .all(|value| count(&request.candidates, value) == count(expected, value));
        assert!(
            same,
            "{at}: candidates {:?} and {expected:?}",
            request.candidates
        );
    }
    let (answers, result) = game.step_with_values(db, action, values.to_vec());
    (result, answers.into_failure())
}

/// 検査対象の局面が一度も現れなければテストを失敗させるため、種類ごとに出現回数を数える。
#[derive(Default)]
struct Seen {
    renumbered: usize,
    choosing: usize,
    copy_source: usize,
    hidden_id: usize,
}

fn play(db: &CardDb, pool: &[CardId], seed: u64, seen: &mut Seen) {
    let mut rng = Rng::new(seed);
    let deck = |rng: &mut Rng| -> Vec<CardId> {
        (0..40)
            .map(|i| {
                if i % 2 == 0 {
                    CardId::new(FEATURED[rng.below(FEATURED.len())])
                } else {
                    pool[rng.below(pool.len())]
                }
            })
            .collect()
    };
    let decks = [deck(&mut rng), deck(&mut rng)];
    let mut game = Game::new(db, decks, seed).expect("a valid game");
    let mut twin: Option<Game> = None;
    for step in 0..300 {
        if game.deciding_seat().is_none() {
            break;
        }
        // ときどき番号を付け替え直し、途中で作られた番号も入れ替える。
        if matches!(game.phase, Phase::Main(_)) && (twin.is_none() || rng.below(8) == 0) {
            let renumbered = rebuilt(&game, Some(&mut rng));
            game = rebuilt(&game, None);
            assert_ne!(
                game.state_hash(),
                renumbered.state_hash(),
                "seed {seed}: the renumbering changed nothing"
            );
            assert_eq!(
                game.state_hash_up_to_ids(),
                renumbered.state_hash_up_to_ids(),
                "seed {seed} step {step}: renumbered at rest"
            );
            twin = Some(renumbered);
            seen.renumbered += 1;
        }
        let actions = game.legal_actions(db);
        if actions.is_empty() {
            break;
        }
        // ターン終了に偏らないように、ターン終了を引いたら半分の確率で選び直す。
        let mut action = actions[rng.below(actions.len())];
        if action == Action::EndTurn && rng.below(2) == 0 {
            action = actions[rng.below(actions.len())];
        }
        // 組み直す前（マリガン）は、対局の乱数で指す。
        let Some(twin) = &mut twin else {
            if game.step(db, action).is_err() {
                break;
            }
            continue;
        };
        let at = format!("seed {seed} step {step}: {action:?}");
        assert_eq!(actions, twin.legal_actions(db), "{at}: legal actions");
        let (done, values, asked) = step_choosing_values(db, &mut game, action, &mut rng);
        let twin_done = step_with_values(db, twin, action, &values, &asked, &at);
        assert_eq!(done, twin_done, "{at}");
        assert_eq!(
            game.state_hash_up_to_ids(),
            twin.state_hash_up_to_ids(),
            "{at}: keys"
        );
        seen.choosing += usize::from(matches!(game.phase, Phase::Choosing(_)));
        seen.copy_source += usize::from(
            game.players
                .iter()
                .flat_map(|player| &player.board)
                .any(|unit| unit.copy_source != InstanceId::NONE),
        );
        seen.hidden_id += usize::from(
            game.players
                .iter()
                .flat_map(|player| &player.hand)
                .any(|card| card.id.hidden_owner().is_some()),
        );
        if done.0.is_err() {
            break;
        }
    }
}

fn check(seeds: std::ops::Range<u64>) {
    let db = common::db();
    let pool = pool(&db);
    let mut seen = Seen::default();
    for seed in seeds {
        play(&db, &pool, seed, &mut seen);
    }
    assert!(seen.renumbered > 0, "no position was renumbered");
    assert!(seen.choosing > 0, "no choosing position was compared");
    assert!(seen.copy_source > 0, "no copy was on a board");
    assert!(seen.hidden_id > 0, "no hidden id was in a hand");
}

#[test]
fn renumbered_positions_play_out_the_same_and_keep_the_same_key() {
    check(0..100);
}

#[test]
#[ignore = "many games; run in release"]
fn renumbered_positions_keep_the_same_key_over_many_games() {
    check(100..5100);
}
