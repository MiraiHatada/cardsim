//! 期限つきのコスト変更を、真の履歴の再生と相手の知識から候補を作る処理で確かめる。

use cardsim_belief::{Hypothesis, KnownList, PlayerKnowledge, check, generate, replay_truth};
use cardsim_core::effect::{Event as EffectEvent, Target as EffectTarget};
use cardsim_core::{
    Ability, Action, Actor, CardDb, CardDef, CardId, CardKind, Effect, EvolutionKind,
    EvolutionMethod, Game, Seat, Trigger, Value, Watch, Zone,
};

mod common;

// 《文面:10522110》
const SWIFT: u32 = 10522110;
/// (card:10832110)。
const HAPPY: u32 = 10832110;
/// (card:90044310) の（2）。
const FROST_BREATH: u32 = 90044310;
/// (card:10441120)。
const MARIPPE: u32 = 10441120;
/// 元のコスト3のフォロワー（(card:10721110) の代わり）。
const COST_THREE_FOLLOWER: u32 = 201;
/// 期限つきのコスト変化を受けるカード。
const CARD: u32 = 202;
/// 手札すべてのコストをターン終了まで-1するスペル。
const CHEAPEN_HAND: u32 = 203;
/// 手札をすべてデッキに戻し、戻した枚数だけ引くスペル。
const SHUFFLE_DRAW: u32 = 204;
/// 手札の左端のコピーを手札に加えるスペル。
const COPY_LEFT: u32 = 205;
/// 相手の手札にあるフォロワーのコストを、相手のターン終了まで1ずつ上げるスペル。
const RAISE_ENEMY_FOLLOWERS: u32 = 206;
/// 期限つきのコスト変化を受けないスペル。
const SPELL: u32 = 207;
/// 何もしないフォロワー。
const PLAIN: u32 = 1;

fn db() -> CardDb {
    let mut db = common::db();
    let follower = |id: u32, cost: u8| CardDef {
        id: CardId::new(id),
        name: format!("timed cost follower {id}"),
        kind: CardKind::Follower,
        cost,
        atk: 1,
        life: 1,
        ..Default::default()
    };
    let spell = |id: u32, cost: u8, effect: Effect| CardDef {
        id: CardId::new(id),
        name: format!("timed cost spell {id}"),
        kind: CardKind::Spell,
        cost,
        abilities: vec![Ability::new(Trigger::Spell, effect)],
        ..Default::default()
    };
    db.insert(CardDef {
        id: CardId::new(SWIFT),
        name: "timed cost swift".to_string(),
        kind: CardKind::Follower,
        cost: 6,
        atk: 3,
        life: 3,
        abilities: vec![Ability::new(
            Watch::on(EffectEvent::Drawn).at(Zone::HAND),
            Effect::SetCostUntilEndOfTurn(EffectTarget::This, 3),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(HAPPY),
        name: "timed cost happy".to_string(),
        kind: CardKind::Follower,
        cost: 5,
        atk: 1,
        life: 2,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::Seq(vec![
                Effect::Draw(Value::Const(2)),
                Effect::DrawForOpponent(1),
            ]),
        )],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(MARIPPE),
        name: "timed cost timed set".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        abilities: vec![Ability::new(
            Watch::on(EffectEvent::Evolved {
                kind: EvolutionKind::SuperEvolved,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .at(Zone::HAND)
            .kind(CardKind::Follower)
            .original_cost(3),
            Effect::SetCostUntilEndOfTurn(EffectTarget::This, 0),
        )],
        ..Default::default()
    });
    db.insert(follower(COST_THREE_FOLLOWER, 3));
    db.insert(follower(CARD, 4));
    db.insert(follower(PLAIN, 1));
    db.insert(spell(
        FROST_BREATH,
        3,
        Effect::ModifyCostUntilOpponentTurnEnd(EffectTarget::EnemyHandCards, 1),
    ));
    db.insert(spell(
        CHEAPEN_HAND,
        0,
        Effect::ModifyCostUntilEndOfTurn(EffectTarget::AllyHandCards, -1),
    ));
    db.insert(spell(
        SHUFFLE_DRAW,
        0,
        Effect::Seq(vec![
            Effect::HandAllToDeck,
            Effect::Draw(Value::ReturnedCount),
        ]),
    ));
    db.insert(spell(COPY_LEFT, 0, Effect::CopyHandLeft(1)));
    db.insert(spell(
        RAISE_ENEMY_FOLLOWERS,
        0,
        Effect::ModifyCostUntilOpponentTurnEnd(EffectTarget::EnemyHandFollowers, 1),
    ));
    db.insert(spell(SPELL, 2, Effect::Seq(Vec::new())));
    db
}

/// 真の履歴を再生し、手札とデッキの内容を実際の盤面と比べる。
fn assert_replay_matches(db: &CardDb, game: &Game) {
    let reserves = replay_truth(db, game.trace().expect("sealed")).expect("replays");
    for seat in [Seat::First, Seat::Second] {
        let actual = game.player(seat);
        assert_eq!(
            reserves[seat.index()].hand,
            actual.hand,
            "{seat:?}: the replayed hand matches"
        );
        let mut replayed = reserves[seat.index()].deck.clone();
        replayed.sort_by_key(|h| h.id.0);
        let mut wanted = actual.deck.cards().to_vec();
        wanted.sort_by_key(|h| h.id.0);
        assert_eq!(replayed, wanted, "{seat:?}: the replayed deck matches");
    }
}

/// 観測者の知識から作った候補が検査を通る。
fn checked_candidate(
    db: &CardDb,
    game: &Game,
    observer: Seat,
    prior: &KnownList,
) -> cardsim_belief::Candidate {
    let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
    let candidate = generate(db, &knowledge, prior, 1).expect("candidate");
    let report = check(db, &knowledge, &candidate.hypothesis);
    assert!(report.passed(), "{report:?}");
    candidate
}

fn truth_prior(game: &Game, observer: Seat) -> KnownList {
    let truth = Hypothesis::from_truth(game, observer).expect("sealed");
    KnownList::new(truth.opponent_deck)
}

/// 先攻が自分のターンに(card:10522110) を引く。
/// 後攻の知識から作った候補でも期限の席は先攻。
#[test]
fn a_drawn_self_cost_set_uses_the_current_turn_seat_in_the_candidate() {
    let db = db();
    let mut game = common::world(
        &db,
        &[common::DRAW_SPELL],
        &[SWIFT, SWIFT, SWIFT],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    let values = common::next_draw_value(&game, Seat::First, SWIFT);
    common::play_with(&mut game, &db, Seat::First, common::DRAW_SPELL, values);
    let actual = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(SWIFT))
        .expect("the drawn card is in hand");
    assert_eq!(actual.state().cost.permanent(), 0);
    assert_eq!(actual.state().cost.until(Seat::First), -3);
    assert_eq!(actual.state().cost.until(Seat::Second), 0);
    assert_eq!(actual.cost(db.get(actual.card())), 3);
    assert_replay_matches(&db, &game);

    let prior = truth_prior(&game, Seat::Second);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(SWIFT))
        .expect("the candidate drew the same card");
    assert_eq!(copy.state().cost, actual.state().cost);
}

/// 後攻のターンに(card:10832110) の効果で先攻が(card:10522110) を引く。
/// 後攻の知識から作った候補でも、コストの変更は後攻のターン終了時に切れる [rule:draw.when-drawn-by-opponent]。
#[test]
fn a_drawn_self_cost_set_on_the_opponent_turn_uses_the_opponent_seat_in_the_candidate() {
    let db = db();
    let mut game = common::world(&db, &[], &[SWIFT, SWIFT, SWIFT], &[HAPPY], &[PLAIN; 10], 1);
    common::end_turn(&mut game, &db);
    common::play(&mut game, &db, Seat::Second, HAPPY);
    let drawn_id = {
        let drawn = game
            .player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(SWIFT))
            .expect("the opponent's draw put the card in hand");
        assert_eq!(drawn.state().cost.permanent(), 0);
        assert_eq!(drawn.state().cost.until(Seat::First), 0);
        assert_eq!(drawn.state().cost.until(Seat::Second), -3);
        assert_eq!(drawn.cost(db.get(drawn.card())), 3);
        drawn.id
    };
    assert_replay_matches(&db, &game);

    let prior = truth_prior(&game, Seat::Second);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(SWIFT))
        .expect("the candidate drew the same card");
    assert_eq!(copy.state().cost.until(Seat::First), 0);
    assert_eq!(copy.state().cost.until(Seat::Second), -3);

    // 後攻のターンが終わるとコストは6に戻る。
    common::end_turn(&mut game, &db);
    let restored = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.id == drawn_id)
        .expect("the drawn card stays in hand");
    assert_eq!(restored.state().cost.until(Seat::Second), 0);
    assert_eq!(restored.cost(db.get(restored.card())), 6);
    assert_replay_matches(&db, &game);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(SWIFT))
        .filter(|h| h.state().cost.until(Seat::Second) == 0)
        .expect("a candidate copy has the expired box");
    assert_eq!(copy.state().cost.until(Seat::First), 0);
}

/// (card:90044310) の（2）で上がったコストを(card:10441120) の能力で0にする。
/// 相手の知識から作った候補でも+1は消え、指定の期限が切れるとコストは2に戻る [rule:stats.set-overrides]。
#[test]
fn a_timed_set_clears_the_opponent_turn_rise_in_the_candidate() {
    let db = db();
    let mut game = common::world(
        &db,
        &[COST_THREE_FOLLOWER, MARIPPE],
        &[CARD],
        &[FROST_BREATH],
        &[PLAIN; 10],
        1,
    );
    {
        let me = &mut game.players[Seat::First.index()];
        me.turns_taken = 8;
        me.sep = 2;
        me.max_pp = 10;
        me.pp = 10;
    }
    common::play(&mut game, &db, Seat::First, COST_THREE_FOLLOWER);
    common::end_turn(&mut game, &db);
    common::play(&mut game, &db, Seat::Second, FROST_BREATH);
    assert_eq!(
        game.player(Seat::First)
            .hand
            .iter()
            .find(|h| h.card() == CardId::new(MARIPPE))
            .expect("Marippe is in hand")
            .state()
            .cost
            .until(Seat::First),
        1
    );
    common::end_turn(&mut game, &db);
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let timed = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(MARIPPE))
        .expect("Marippe is in hand");
    assert_eq!(timed.state().cost.permanent(), 0);
    assert_eq!(timed.state().cost.until(Seat::First), -2);
    assert_eq!(timed.state().cost.until(Seat::Second), 0);
    assert_eq!(timed.cost(db.get(timed.card())), 0);
    assert_replay_matches(&db, &game);

    let prior = truth_prior(&game, Seat::Second);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(MARIPPE))
        .expect("the candidate has Marippe");
    assert_eq!(copy.state().cost, timed.state().cost);

    common::end_turn(&mut game, &db);
    let restored = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(MARIPPE))
        .expect("Marippe stays in hand");
    assert_eq!(restored.state().cost.until(Seat::First), 0);
    assert_eq!(restored.cost(db.get(restored.card())), 2);
    assert_replay_matches(&db, &game);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(MARIPPE))
        .expect("the candidate has Marippe");
    assert_eq!(copy.state().cost.until(Seat::First), 0);
    assert_eq!(copy.cost(db.get(copy.card())), 2);
}

/// 手札からデッキを経由して手札に戻ったカードは、期限の席を含めてコストの状態を保つ。
#[test]
fn a_card_moved_through_the_deck_keeps_its_timed_cost_in_the_candidate() {
    let db = db();
    let mut game = common::world(
        &db,
        &[CHEAPEN_HAND, SHUFFLE_DRAW, CARD],
        &[],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    common::play(&mut game, &db, Seat::First, CHEAPEN_HAND);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let actual = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(CARD))
        .expect("the card returned from the deck");
    assert_eq!(actual.state().cost.permanent(), 0);
    assert_eq!(actual.state().cost.until(Seat::First), -1);
    assert_eq!(actual.cost(db.get(actual.card())), 3);
    assert_replay_matches(&db, &game);

    let prior = truth_prior(&game, Seat::Second);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card() == CardId::new(CARD))
        .expect("the candidate has the returned card");
    assert_eq!(copy.state().cost, actual.state().cost);
}

/// コピーは期限の席を含めて元のカードのコストの状態を引き継ぐ。
#[test]
fn a_copied_card_keeps_its_timed_cost_in_the_candidate() {
    let db = db();
    let mut game = common::world(
        &db,
        &[CHEAPEN_HAND, COPY_LEFT, CARD],
        &[],
        &[PLAIN],
        &[PLAIN; 10],
        1,
    );
    common::play(&mut game, &db, Seat::First, CHEAPEN_HAND);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let actual: Vec<_> = game
        .player(Seat::First)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(CARD))
        .collect();
    assert_eq!(actual.len(), 2, "the original and its copy");
    for card in &actual {
        assert_eq!(card.state().cost.until(Seat::First), -1);
        assert_eq!(card.cost(db.get(card.card())), 3);
    }
    assert_replay_matches(&db, &game);

    let prior = truth_prior(&game, Seat::Second);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copies: Vec<_> = candidate
        .game
        .player(Seat::First)
        .hand
        .iter()
        .filter(|h| h.card() == CardId::new(CARD))
        .collect();
    assert_eq!(copies.len(), 2, "the candidate has the original and copy");
    for card in copies {
        assert_eq!(card.state().cost.until(Seat::First), -1);
        assert_eq!(card.cost(db.get(card.card())), 3);
    }
}

/// 期限つきのコスト変更は、実際の盤面に当て先がなくても候補の盤面に当て先があれば働く。
#[test]
fn a_timed_cost_change_with_only_a_candidate_target_applies_in_the_candidate() {
    let db = db();
    let mut game = common::world(
        &db,
        &[SPELL],
        &[],
        &[RAISE_ENEMY_FOLLOWERS],
        &[PLAIN; 10],
        1,
    );
    common::end_turn(&mut game, &db);
    common::play(&mut game, &db, Seat::Second, RAISE_ENEMY_FOLLOWERS);
    let actual = &game.player(Seat::First).hand[0];
    assert_eq!(actual.card(), CardId::new(SPELL));
    assert_eq!(actual.state().cost.until(Seat::First), 0);
    assert_eq!(actual.state().cost.until(Seat::Second), 0);
    assert_replay_matches(&db, &game);

    // 相手の手札の種類は観測者に見えない。候補のデッキを指定し、候補の手札をフォロワーにする。
    let prior = KnownList::new(vec![CardId::new(PLAIN)]);
    let candidate = checked_candidate(&db, &game, Seat::Second, &prior);
    let copy = &candidate.game.player(Seat::First).hand[0];
    assert_eq!(copy.card(), CardId::new(PLAIN));
    assert_eq!(
        copy.state().cost.until(Seat::First),
        1,
        "the effect on the hidden hand follower applies only in the candidate"
    );
    assert_eq!(copy.state().cost.until(Seat::Second), 0);
}
