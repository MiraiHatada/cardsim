//! 中身を抜いた盤面（[`Game::hide`]）と、同じ個体にランダムなカードを詰めた盤面を突き合わせる。
//!
//! 中身を抜いた盤面で手が通れば、同じ手の解決後に公開情報と見えている手札が両盤面で一致する。
//! 期待値にはふつうの対局の処理を使い、手を止める判定には頼らない。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cardsim_core::{
    Action, ActionError, CardDb, CardDef, CardId, CardKind, Effect, Game, HiddenGame, InstanceId,
    Phase, Pick, RandomValue, ReserveCard, Rng, Seat,
};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};

use crate::fuzz::{Failure, Setup};

/// 通った手と止まった手の数を行動の種類ごとに集計する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiddenCounts {
    pub passed: u32,
    pub stopped: u32,
}

/// 1局の突き合わせの集計。
#[derive(Clone, Debug, Default)]
pub struct HiddenSummary {
    /// 進めた手の数。
    pub steps: usize,
    /// 最後のターン番号。
    pub turns: u32,
    pub counts: BTreeMap<&'static str, HiddenCounts>,
}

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

/// 中身を抜く個体を選ぶ。山札はまとめて判定し、手札はまとめて判定するか1枚ずつ判定する。
/// 選択の起点と選択済みのカードは除く。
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

/// 中身を抜いた盤面で続けて指す手数の上限。数手後や次のターンに現れる食い違いも検出する。
const LINE_LEN: usize = 12;

/// 1局を進め、抽出した局面ごとに中身を抜いた盤面の合法手を全部突き合わせる。
/// 各合法手を初手として、中身の無いカードを参照するか対局が終わるまで最大 [`LINE_LEN`] 手指す。
pub fn compare_game(db: &CardDb, seed: u64, every: usize) -> Result<HiddenSummary, Failure> {
    let pool = filler_pool(db);
    let setup = Setup::from_seed(db, seed);
    let mut actions: Vec<Action> = Vec::new();
    let fail = |actions: &[Action], step: usize, message: String| Failure {
        seed,
        step,
        message,
        recent: actions[actions.len().saturating_sub(10)..].to_vec(),
    };
    let mut game = Game::new(db, setup.decks.clone(), seed)
        .map_err(|e| fail(&actions, 0, format!("setup: {e:?}")))?;
    let mut rng = Rng::new(seed ^ 0x51DE);
    let mut agents: [Box<dyn Agent>; 2] = [
        Box::new(GreedyAgent::new(seed)),
        Box::new(RandomAgent::new(seed + 1)),
    ];
    let mut counts: BTreeMap<&'static str, HiddenCounts> = BTreeMap::new();
    let mut step = 0;
    while !game.is_over() && step < 400 {
        if every > 0 && step % every == 0 {
            let ids = pick_hidden(&game, &mut rng);
            let hidden = game
                .hide(&ids)
                .map_err(|e| fail(&actions, step, format!("hide: {e}")))?;
            let full = stuffed(&game, &ids, &pool, &mut rng);
            for action in hidden.legal_actions(db) {
                let (mut full, mut hidden) = (full.clone(), hidden.clone());
                let mut line = vec![action];
                loop {
                    let action = line[line.len() - 1];
                    let passed = drive(db, &mut full, &mut hidden, action, &mut rng)
                        .and_then(|passed| {
                            if passed {
                                compare(&full, &hidden)?;
                            }
                            Ok(passed)
                        })
                        .map_err(|e| fail(&actions, step, format!("{line:?}: {e}")))?;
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
                    let legal = hidden.legal_actions(db);
                    if legal.is_empty() {
                        break;
                    }
                    line.push(legal[rng.below(legal.len())]);
                }
            }
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action)
            .map_err(|e| fail(&actions, step, format!("{action:?} rejected: {e:?}")))?;
        actions.push(action);
        step += 1;
    }
    Ok(HiddenSummary {
        steps: step,
        turns: game.turn,
        counts,
    })
}

/// [`compare_game`]。エンジン内の panic も失敗として返す。
pub fn compare_game_catching(
    db: &CardDb,
    seed: u64,
    every: usize,
) -> Result<HiddenSummary, Failure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compare_game(db, seed, every)
    }))
    .unwrap_or_else(|e| {
        let message = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                e.downcast_ref::<&str>()
                    .map(std::string::ToString::to_string)
            })
            .unwrap_or_default();
        Err(Failure {
            seed,
            step: 0,
            message: format!("panic: {message}"),
            recent: Vec::new(),
        })
    })
}
