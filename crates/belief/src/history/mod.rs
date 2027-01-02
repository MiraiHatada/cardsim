//! 対局の出来事を順にたどって候補を作る。
//!
//! 隠れた引き・選択・変身は、その時点の手札とデッキから選ぶ。知識と食い違えば最初からやり直す。
//! 返すのは [`check`] を通った候補だけで、上限まで作れなければエラーにする。

mod assign;
mod cards;
mod choose;
mod demand;
mod follow;
mod origin;
mod range;
mod select;
mod walk;

use alloc::borrow::Cow;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardId, Rng, Trace};

pub use self::choose::ChoiceKind;
use self::choose::Sampling;
use self::demand::Analysis;
pub use self::follow::{Followed, ShutOut};
use self::origin::HandTransforms;
use self::select::{Memory, Trail};
use self::walk::{Walk, Walked};
use crate::assemble::{OpponentZones, assemble_game};
use crate::knowledge::PlayerKnowledge;
use crate::prior::{DeckPrior, count_cards};
use crate::{Candidate, Hypothesis, check};

/// [`Generator::generate`] が経歴を最初からたどる回数の上限。
/// 複数の呼び出しで分け合う場合は、この値を [`Generator::generate_within`] に渡す残り回数の初期値にする。
pub const ATTEMPT_LIMIT: usize = 200;
/// 同じデッキでこの回数進め直して作れなければ、覚えた食い違いを捨て、デッキを引き直す。
///
/// 引き直すのは、観測が起きないデッキを捨てるため。毎回引き直すと、作りやすいデッキが多く出る。
/// 覚えた重みには下限が無いので、積み続けると本当の選び方がほとんど出なくなる。
const RESTARTS_PER_DECK: usize = 25;
/// 同じデッキでこの回数続けて食い違うまでは、食い違いを覚えない。
///
/// 覚えると早く作れるが、当たり外れのある隠れた選択では、出る経歴の割合が偏る。
const RESTARTS_BEFORE_LEARNING: usize = 10;
/// 手に入らないカードがあるデッキを、続けて引き直す回数の上限。
const DECKS: usize = 8;

/// 進め直しで候補を作れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateError {
    /// 事前分布が、見えたカードを含むデッキを返せない。
    PriorExhausted,
    /// このデッキの経歴は無い。枚数を数えて言えるときだけ。
    NoHistory,
    /// 経歴をたどる回数か、最初のデッキを引き直す回数が上限に達した。経歴が無いとは限らない。
    LimitReached,
}

impl core::fmt::Display for GenerateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            GenerateError::PriorExhausted => "the prior has no deck that contains the seen cards",
            GenerateError::NoHistory => "no history exists for the sampled deck",
            GenerateError::LimitReached => "no history was found within the limit",
        })
    }
}

impl core::error::Error for GenerateError {}

/// 同じ知識から候補を繰り返し作る。使い回すのは乱数シードに依存しない計算結果だけ。
pub struct Generator<'a> {
    db: &'a CardDb,
    knowledge: Cow<'a, PlayerKnowledge>,
    analysis: Analysis,
    transforms: HandTransforms,
}

/// 知識・事前分布・乱数シードから候補を1つ作る。候補ごとに準備が必要。
pub fn generate(
    db: &CardDb,
    knowledge: &PlayerKnowledge,
    prior: &dyn DeckPrior,
    seed: u64,
) -> Result<Candidate, GenerateError> {
    Generator::new(db, knowledge).generate(prior, seed)
}

impl<'a> Generator<'a> {
    /// 観測者の知識を借りて候補を作る準備をする。
    pub fn new(db: &'a CardDb, knowledge: &'a PlayerKnowledge) -> Self {
        Self::build(db, Cow::Borrowed(knowledge))
    }

    /// 観測者の知識を受け取り、持ったまま候補を作る。
    pub fn new_owned(db: &'a CardDb, knowledge: PlayerKnowledge) -> Self {
        Self::build(db, Cow::Owned(knowledge))
    }

    fn build(db: &'a CardDb, knowledge: Cow<'a, PlayerKnowledge>) -> Self {
        let analysis = Analysis::new(db, &knowledge);
        let transforms = HandTransforms::new(db, &knowledge, &analysis);
        Self {
            db,
            knowledge,
            analysis,
            transforms,
        }
    }

    /// 同じ `prior` と `seed` からは同じ候補を作る。
    pub fn generate(&self, prior: &dyn DeckPrior, seed: u64) -> Result<Candidate, GenerateError> {
        let mut attempts = ATTEMPT_LIMIT;
        self.generate_within(prior, seed, &mut attempts)
    }

    /// 経歴を頭からたどる回数を残り `attempts` までにして候補を作り、使った回数を引く。
    /// デッキの抽選は数えない。最初のデッキを引けなければ残り回数は減らない。残りが0なら抽選もしない。
    /// 残りが足りる限り、[`Self::generate`] と同じ候補を作る。
    pub fn generate_within(
        &self,
        prior: &dyn DeckPrior,
        seed: u64,
        attempts: &mut usize,
    ) -> Result<Candidate, GenerateError> {
        if *attempts == 0 {
            return Err(GenerateError::LimitReached);
        }
        let mut rng = Rng::new(seed);
        let mut deck = self.sample_deck(prior, &mut rng)?;
        let mut counts = count_cards(deck.iter().copied());
        // 覚えた食い違いはこの呼び出しの中だけで使う。
        let mut memory = Memory::default();
        for restarts in 0..*attempts {
            // 引き直しに失敗しても、今のデッキに経歴が無いとは言えないので続ける。
            if restarts > 0 && restarts % RESTARTS_PER_DECK == 0 {
                memory = Memory::default();
                if let Ok(next) = self.sample_deck(prior, &mut rng)
                    && next != deck
                {
                    deck = next;
                    counts = count_cards(deck.iter().copied());
                }
            }
            let mut trail = Trail::default();
            let mut sampling = Sampling(&mut rng);
            let plan = origin::choose_placeable(
                &self.analysis,
                &self.transforms,
                &counts,
                &memory,
                &mut sampling,
                &mut trail,
            );
            let walked = Walk::new(
                self.db,
                &self.knowledge,
                &self.analysis,
                &deck,
                plan,
                &memory,
                &mut sampling,
                &mut trail,
            )
            .and_then(Walk::run);
            match walked {
                Ok(walked) => {
                    if let Some(candidate) =
                        self.candidate(walked, deck.clone(), seed, restarts, &mut rng)
                        && check(self.db, &self.knowledge, &candidate.hypothesis).passed()
                    {
                        *attempts -= restarts + 1;
                        return Ok(candidate);
                    }
                }
                Err(dead) if restarts % RESTARTS_PER_DECK >= RESTARTS_BEFORE_LEARNING => {
                    memory.learn(&dead, &trail);
                }
                Err(_) => {}
            }
        }
        *attempts = 0;
        Err(GenerateError::LimitReached)
    }

    /// 需要の種類が手に入りうるデッキを引く。
    fn sample_deck(
        &self,
        prior: &dyn DeckPrior,
        rng: &mut Rng,
    ) -> Result<Vec<CardId>, GenerateError> {
        let analysis = &self.analysis;
        let size = analysis.hidden_initial_hand.len()
            + analysis.hidden_initial_deck
            + analysis.known_initial.len();
        // 公開で生まれた個体がある種類は、名前の無い需要も満たしうる。
        let born: Vec<CardId> = analysis
            .births
            .keys()
            .filter_map(|id| analysis.kinds.get(id).copied())
            .collect();
        let mut first: Option<Vec<CardId>> = None;
        let mut varied = false;
        for _ in 0..DECKS {
            let deck = prior
                .sample(&analysis.seen, rng)
                .ok_or(GenerateError::PriorExhausted)?;
            let counts = count_cards(deck.iter().copied());
            if deck.len() == size
                && analysis.demands.iter().all(|d| {
                    analysis.is_born(d)
                        || born.contains(&d.kind)
                        || analysis.obtainable(d.kind, &counts)
                })
            {
                return Ok(deck);
            }
            match &first {
                Some(first) => varied |= *first != deck,
                None => first = Some(deck),
            }
        }
        // 引いたデッキがすべて同じなら、そのデッキについて経歴が無いと返す。
        Err(if varied {
            GenerateError::LimitReached
        } else {
            GenerateError::NoHistory
        })
    }

    fn candidate(
        &self,
        walked: Walked,
        mut deck: Vec<CardId>,
        seed: u64,
        restarts: usize,
        rng: &mut Rng,
    ) -> Option<Candidate> {
        let Walked {
            completed,
            hand,
            deck: cards,
            banished,
            unit_private,
            next_synth,
            mut approximations,
        } = walked;
        let game = assemble_game(
            self.db,
            &self.knowledge,
            OpponentZones {
                hand,
                deck: cards,
                banished: &banished,
                unit_private: &unit_private,
                next_synth,
                next_hidden: self.analysis.next_hidden,
                deck_kinds: &deck,
            },
            seed,
            rng,
            &mut approximations,
        )?;
        let mut trace = Trace::new();
        for event in completed {
            trace.push(event);
        }
        deck.sort_unstable();
        Some(Candidate {
            game,
            hypothesis: Hypothesis {
                opponent_deck: deck,
                completed: trace,
            },
            approximations,
            restarts,
        })
    }
}

#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec;
    use alloc::vec::Vec;

    use cardsim_core::effect::Target;
    use cardsim_core::{
        Ability, Action, CardDef, CardFilter, CardKind, ChoiceFilter, DrawMethod, Effect, Game,
        InstanceId, Phase, Pick, RandomValue, ReserveCard, ReserveZone, Seat, Trigger, Value,
    };

    use super::assign::Slots;
    use super::demand::{Creation, CreationSource, Demand, DrawSlot, Loss, SlotKind};
    use super::origin::{self, Plan};
    use super::select::Dead;
    use super::*;

    const FIRST: CardId = CardId::new(1);
    const SECOND: CardId = CardId::new(2);

    /// 後攻の手札が `FIRST` 1枚、山札が `SECOND` 3枚の盤面を、先攻が見る。
    fn opening() -> (CardDb, PlayerKnowledge) {
        let mut db = CardDb::new();
        for id in [FIRST, SECOND] {
            db.insert(CardDef {
                id,
                kind: CardKind::Follower,
                cost: 1,
                atk: 1,
                life: 1,
                ..Default::default()
            });
        }
        let mut game = Game::new(&db, [vec![FIRST; 10], vec![FIRST; 10]], 1).expect("setup");
        game.phase = Phase::Main(Seat::First);
        game.turn = 1;
        game.detach_with_seed(1);
        let card = |n: u32, id: CardId| ReserveCard::new(InstanceId(1000 + n), id);
        game.players[0].hand = vec![card(1, FIRST)];
        game.players[0].deck = vec![card(2, FIRST)].into();
        game.players[1].hand = vec![card(3, FIRST)];
        game.players[1].deck = vec![card(4, SECOND), card(5, SECOND), card(6, SECOND)].into();
        game.seal_setup(&db).expect("seal");
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        (db, knowledge)
    }

    #[test]
    fn a_mismatch_of_the_initial_hand_is_remembered_in_the_next_deal() {
        let (db, knowledge) = opening();
        let analysis = Analysis::new(&db, &knowledge);
        let arrival = analysis.hidden_initial_hand[0];
        // 0番の出来事だと、覚えた時期の番号が違っていても同じ鍵になる。
        assert!(arrival > 0);
        let deck = [FIRST, FIRST, FIRST, SECOND];
        let first_dealt = |memory: &Memory| {
            (0..200)
                .filter(|&seed| {
                    let mut rng = Rng::new(seed);
                    let mut trail = Trail::default();
                    let mut sampling = Sampling(&mut rng);
                    let walk = Walk::new(
                        &db,
                        &knowledge,
                        &analysis,
                        &deck,
                        Plan::default(),
                        memory,
                        &mut sampling,
                        &mut trail,
                    )
                    .expect("the hand is dealt");
                    walk.initial_hand.last() == Some(&FIRST)
                })
                .count()
        };
        let mut memory = Memory::default();
        assert!(first_dealt(&memory) > 100);
        let dead = Dead::Mismatch {
            cards: vec![(FIRST, arrival)],
        };
        for _ in 0..1000 {
            memory.learn(&dead, &Trail::default());
        }
        assert!(first_dealt(&memory) < 10);
    }

    /// `one_kind` の出来事が2枚を作り、2つの需要の種類が違うとき、作るカードに当てる種類。
    fn created_kinds(one_kind: bool) -> Vec<Vec<CardId>> {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        analysis.demands = [FIRST, SECOND]
            .map(|kind| Demand {
                kind,
                deadline: 100,
                present_by: 100,
                presence: false,
                name: None,
                fit: None,
            })
            .into();
        analysis.creations = vec![Creation {
            at: 0,
            capacity: 2,
            kind: None,
            one_kind,
            zone: ReserveZone::Hand,
            source: CreationSource::None,
            of_observer: false,
        }];
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        (0..32)
            .map(|seed| {
                let plan = origin::choose(
                    &analysis,
                    &transforms,
                    &crate::prior::CardCounts::new(),
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                );
                plan.created.get(&0).cloned().unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn one_hidden_creation_event_is_given_one_kind() {
        assert!(created_kinds(true).iter().all(|kinds| kinds.len() == 1));
        // コピーは1枚ごとに種類が違ってよい。
        assert!(created_kinds(false).iter().all(|kinds| kinds.len() == 2));
    }

    /// 先攻の手札が `hand`、山札が `deck`、後攻の手札が `second` の盤面。
    fn table(db: &CardDb, hand: &[CardId], deck: &[CardId], second: &[CardId]) -> Game {
        let list = vec![FIRST; 10];
        let mut game = Game::new(db, [list.clone(), list], 1).expect("setup");
        game.phase = Phase::Main(Seat::First);
        game.turn = 1;
        game.players[0].max_pp = 10;
        game.players[0].pp = 10;
        game.players[1].max_pp = 9;
        game.detach_with_seed(1);
        let mut next = 1000;
        let mut make = |cards: &[CardId]| -> Vec<ReserveCard> {
            cards
                .iter()
                .map(|&id| {
                    next += 1;
                    ReserveCard::new(InstanceId(next), id)
                })
                .collect()
        };
        game.players[0].hand = make(hand);
        game.players[0].deck = make(deck).into();
        game.players[1].hand = make(second);
        game.players[1].deck = make(&[FIRST, FIRST, FIRST]).into();
        game.seal_setup(db).expect("seal");
        game
    }

    const COPY: CardId = CardId::new(3);
    const DRAW: CardId = CardId::new(4);
    const BOOST: CardId = CardId::new(5);
    /// スペルブーストでコストが下がる3コストのフォロワー。
    const DISCOUNTED: CardId = CardId::new(6);

    fn spells() -> CardDb {
        let (mut db, _) = opening();
        let spell = |id: CardId, effect: Effect| CardDef {
            id,
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        db.insert(spell(COPY, Effect::CopyEnemyHand(1)));
        db.insert(spell(DRAW, Effect::Draw(Value::Const(1))));
        db.insert(spell(
            BOOST,
            Effect::Spellboost(Target::AllyHandCards, Value::Const(1)),
        ));
        db.insert(CardDef {
            id: DISCOUNTED,
            kind: CardKind::Follower,
            cost: 3,
            atk: 1,
            life: 1,
            has_spellboost: true,
            abilities: vec![Ability::new(
                Trigger::spellboosted(),
                Effect::ModifyCost(Target::This, -1),
            )],
            ..Default::default()
        });
        db
    }

    /// 手番のプレイヤーが手札の `card` をプレイする指し手。
    fn playing(game: &Game, card: CardId) -> Action {
        let seat = game.deciding_seat().expect("a seat to move");
        let hand = game
            .player(seat)
            .hand
            .iter()
            .position(|c| c.card() == card)
            .expect("the card is in the hand");
        Action::Play { hand }
    }

    fn play(game: &mut Game, db: &CardDb, card: CardId) {
        let action = playing(game, card);
        game.step(db, action).expect("play");
    }

    /// 乱数の代わりに `value` を与えて `action` を指す。
    fn dealt(game: &mut Game, db: &CardDb, action: Action, value: RandomValue) {
        let (values, result) = game.step_with_values(db, action, vec![value]);
        result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {values:?}"));
    }

    /// `seat` が山札の `card` を引く値。
    fn drawn(seat: Seat, card: CardId) -> RandomValue {
        RandomValue::DeckCard {
            seat,
            card,
            state: None,
        }
    }

    /// 後攻の手札の `position` 番目の `card` を選ぶ値。
    fn second_hand(position: u8, card: CardId) -> RandomValue {
        RandomValue::HandCard {
            seat: Seat::Second,
            position,
            card,
        }
    }

    #[test]
    fn a_card_with_another_source_leaves_the_only_slot_of_the_next_one() {
        let db = spells();
        // 先攻は `FIRST` と `SECOND` を1枚ずつ引き、後攻の手札の `SECOND` をコピーする。
        // その後 `FIRST` を1回、`SECOND` を2回使う。
        let mut game = table(&db, &[DRAW, DRAW, COPY], &[FIRST, SECOND], &[SECOND]);
        for card in [FIRST, SECOND] {
            let action = playing(&game, DRAW);
            dealt(&mut game, &db, action, drawn(Seat::First, card));
        }
        let action = playing(&game, COPY);
        dealt(&mut game, &db, action, second_hand(0, SECOND));
        for card in [FIRST, SECOND, SECOND] {
            play(&mut game, &db, card);
        }
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let analysis = Analysis::new(&db, &knowledge);
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        let deck = count_cards([DRAW, DRAW, COPY, FIRST, SECOND]);
        let stranded = (0..20_000)
            .filter(|&seed| {
                origin::choose(
                    &analysis,
                    &transforms,
                    &deck,
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                )
                .unplaced
                .is_some()
            })
            .count();
        // `FIRST` がコピーの枠を取ると `SECOND` の片方が余る。数え漏れに備えて下限の重みで残すので、まれに起きる。
        assert!((1..80).contains(&stranded), "{stranded}");
    }

    #[test]
    fn a_set_of_origins_that_strands_a_demand_is_redrawn() {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        // 1種類を2枚まで作る所と、1枚作る所。枚数は足りるが、`FIRST` が前者を取ると `SECOND` の片方が余る。
        analysis.demands = [FIRST, SECOND, SECOND]
            .map(|kind| Demand::new(kind, 100, None))
            .into();
        analysis.creations = [2, 1]
            .into_iter()
            .enumerate()
            .map(|(at, capacity)| Creation {
                at,
                capacity,
                kind: None,
                one_kind: true,
                zone: ReserveZone::Hand,
                source: CreationSource::None,
                of_observer: false,
            })
            .collect();
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        let deck = crate::prior::CardCounts::new();
        let stranded = |redraw: bool| {
            (0..200)
                .filter(|&seed| {
                    let mut rng = Rng::new(seed);
                    let mut sampling = Sampling(&mut rng);
                    let memory = Memory::default();
                    let mut trail = Trail::default();
                    let plan = if redraw {
                        origin::choose_placeable(
                            &analysis,
                            &transforms,
                            &deck,
                            &memory,
                            &mut sampling,
                            &mut trail,
                        )
                    } else {
                        origin::choose(
                            &analysis,
                            &transforms,
                            &deck,
                            &memory,
                            &mut sampling,
                            &mut trail,
                        )
                    };
                    plan.unplaced.is_some()
                })
                .count()
        };
        let once = stranded(false);
        assert!(once > 50, "{once}");
        let redrawn = stranded(true);
        assert!(redrawn < 5, "{redrawn}");
    }

    /// デッキの `SECOND` 1枚を、プレイした札と山札に要る別の札の2件が求める盤面の出どころ。
    /// ほかに種類の見えない札を1枚作る。手札の1枚は見えないまま失う。
    fn plans_with_one_of_two_in_the_deck() -> Vec<Plan> {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        let name = |n: u32| Some(InstanceId(InstanceId::hidden_base(Seat::Second) + n));
        analysis.demands = vec![Demand::new(SECOND, 100, name(0))];
        analysis.unheld = vec![Demand::new(SECOND, 100, name(1))];
        analysis.creations = vec![Creation {
            at: 0,
            capacity: 1,
            kind: None,
            one_kind: true,
            zone: ReserveZone::Deck,
            source: CreationSource::None,
            of_observer: false,
        }];
        analysis.losses = vec![Loss {
            at: 50,
            len: 1,
            kinds: None,
            held: 1,
            made: 0,
            turned: 0,
            known: 0,
            creation: None,
        }];
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        (0..200)
            .map(|seed| {
                origin::choose(
                    &analysis,
                    &transforms,
                    &crate::prior::CardCounts::from([(SECOND, 1)]),
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                )
            })
            .collect()
    }

    #[test]
    fn a_card_the_deck_list_lacks_for_the_deck_is_made() {
        let plans = plans_with_one_of_two_in_the_deck();
        let made = plans.iter().filter(|plan| !plan.created.is_empty()).count();
        assert!(made >= 195, "{made}");
    }

    #[test]
    fn a_card_kept_for_the_deck_is_not_guessed_to_be_lost() {
        let plans = plans_with_one_of_two_in_the_deck();
        let lost = plans
            .iter()
            .filter(|plan| plan.targets.iter().any(|t| t.guess))
            .count();
        assert!(lost < 5, "{lost}");
    }

    /// `FIRST` を `SECOND` に変える種類ごとの変身の後に `SECOND` を使い、間の手札の入れ替わりを `exits` とする盤面の需要。
    fn targets_after_a_kind_transform(exits: Vec<(usize, Option<CardId>)>) -> Vec<origin::Target> {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        analysis.demands = vec![Demand::new(SECOND, 100, None)];
        analysis.creations = vec![Creation {
            at: 10,
            capacity: usize::MAX,
            kind: Some(SECOND),
            one_kind: true,
            zone: ReserveZone::Hand,
            source: CreationSource::Kind(FIRST),
            of_observer: false,
        }];
        analysis.whole_exits = exits;
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        origin::choose(
            &analysis,
            &transforms,
            &crate::prior::CardCounts::from([(FIRST, 1)]),
            &Memory::default(),
            &mut Sampling(&mut Rng::new(1)),
            &mut Trail::default(),
        )
        .targets
    }

    #[test]
    fn a_card_used_after_the_hand_emptied_was_transformed_in_the_deck() {
        let found = |exits| {
            targets_after_a_kind_transform(exits)
                .iter()
                .map(|t| (t.kind, t.deadline, t.after))
                .collect::<Vec<_>>()
        };
        // 変身する前に引き、使うまで手札に残す。
        let held = [
            (FIRST, 10, None),
            (SECOND, 100, Some((10, ReserveZone::Hand))),
        ];
        let in_deck = [(SECOND, 100, Some((10, ReserveZone::Deck)))];
        assert_eq!(found(vec![]), held);
        assert_eq!(found(vec![(50, None)]), in_deck);
        // 変身する前に空になった手札と、`SECOND` を残した手札は関係しない。
        assert_eq!(found(vec![(5, None), (50, Some(SECOND))]), held);
    }

    /// `game` の候補を `seeds` 個作り、やり直した回数を平均する。
    fn mean_restarts(db: &CardDb, game: &Game, observer: Seat, deck: &[CardId]) -> f64 {
        let knowledge = PlayerKnowledge::observe(game, observer).expect("knowledge");
        let generator = Generator::new(db, &knowledge);
        let prior = crate::prior::KnownList::new(deck.to_vec());
        let seeds = 200;
        let total: usize = (0..seeds)
            .map(|seed| {
                let candidate = generator.generate(&prior, seed).expect("a candidate");
                candidate.restarts
            })
            .sum();
        total as f64 / seeds as f64
    }

    const COPY_LEFT: CardId = CardId::new(20);

    /// 先攻が手札の左から2枚をコピーし、元とコピーを全部使った盤面。
    fn copied_left() -> (CardDb, Game) {
        let mut db = spells();
        db.insert(CardDef {
            id: COPY_LEFT,
            kind: CardKind::Spell,
            abilities: vec![Ability::new(Trigger::Spell, Effect::CopyHandLeft(2))],
            ..Default::default()
        });
        let mut game = table(&db, &[COPY_LEFT, FIRST, SECOND], &[DRAW], &[FIRST]);
        for card in [COPY_LEFT, FIRST, SECOND, FIRST, SECOND] {
            play(&mut game, &db, card);
        }
        (db, game)
    }

    #[test]
    fn a_copy_of_picked_cards_is_a_copy_from_the_zone_of_the_pick() {
        let (db, game) = copied_left();
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let analysis = Analysis::new(&db, &knowledge);
        let found: Vec<(CreationSource, bool)> = analysis
            .creations
            .iter()
            .map(|c| (c.source, c.of_observer))
            .collect();
        assert_eq!(found, [(CreationSource::SameKind, false); 2]);
    }

    #[test]
    fn the_kinds_given_to_copies_of_one_group_follow_the_order_of_the_group() {
        let (db, game) = copied_left();
        // どちらの番目に `FIRST` を割り当てても、手札の並びに合わせて入れ替えられる。
        let mean = mean_restarts(&db, &game, Seat::Second, &[COPY_LEFT, FIRST, SECOND, DRAW]);
        assert!(mean < 0.1, "{mean}");
    }

    #[test]
    fn a_copy_with_another_value_blames_the_arrival_of_its_original() {
        let db = spells();
        // 先攻の `DISCOUNTED` は1回目の引きで来てスペルブーストされ、後攻がそれをコピーする。
        let mut game = table(&db, &[DRAW, BOOST, DRAW], &[DISCOUNTED, FIRST], &[COPY]);
        let action = playing(&game, DRAW);
        dealt(&mut game, &db, action, drawn(Seat::First, DISCOUNTED));
        play(&mut game, &db, BOOST);
        let action = playing(&game, DRAW);
        dealt(&mut game, &db, action, drawn(Seat::First, FIRST));
        dealt(&mut game, &db, Action::EndTurn, drawn(Seat::Second, FIRST));
        let action = playing(&game, COPY);
        let value = RandomValue::HandCard {
            seat: Seat::First,
            position: 0,
            card: DISCOUNTED,
        };
        dealt(&mut game, &db, action, value);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let analysis = Analysis::new(&db, &knowledge);
        let late = analysis.slots[1].at;
        let deck = [DRAW, BOOST, DRAW, DISCOUNTED, FIRST];
        let blamed = (0..200)
            .filter_map(|seed| {
                let memory = Memory::default();
                Walk::new(
                    &db,
                    &knowledge,
                    &analysis,
                    &deck,
                    Plan::default(),
                    &memory,
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                )
                .and_then(Walk::run)
                .err()
            })
            .filter(|dead| {
                *dead
                    == Dead::Mismatch {
                        cards: vec![(DISCOUNTED, late)],
                    }
            })
            .count();
        assert!(blamed > 20, "{blamed}");
    }
    #[test]
    fn a_card_that_can_come_by_an_unlisted_route_does_not_strand_the_origins() {
        let (db, knowledge) = opening();
        // `SECOND` の出どころの候補は無い。
        let stranded = |edit: fn(&mut Analysis)| {
            let mut analysis = Analysis::new(&db, &knowledge);
            analysis.demands = vec![Demand::new(SECOND, 100, None)];
            analysis.creations = Vec::new();
            edit(&mut analysis);
            let transforms = HandTransforms::new(&db, &knowledge, &analysis);
            origin::choose(
                &analysis,
                &transforms,
                &crate::prior::CardCounts::new(),
                &Memory::default(),
                &mut Sampling(&mut Rng::new(1)),
                &mut Trail::default(),
            )
            .unplaced
            .is_some()
        };
        assert!(stranded(|_| {}));
        // 公開で生まれた個体。
        assert!(!stranded(|analysis| {
            let born = InstanceId(InstanceId::hidden_base(Seat::Second));
            analysis.births.insert(born, (0, ReserveZone::Hand));
            analysis.kinds.insert(born, SECOND);
        }));
        // 作った札が種類ごとに変身する場合。
        assert!(!stranded(|analysis| {
            analysis.creations.push(Creation {
                at: 0,
                capacity: usize::MAX,
                kind: Some(SECOND),
                one_kind: true,
                zone: ReserveZone::Hand,
                source: CreationSource::Kind(FIRST),
                of_observer: false,
            });
        }));
    }

    /// コピー1枚の枠がある盤面に `edit` で需要を足したとき、`SECOND` の需要の行き先が無くなる抽選の数。
    fn stranded_with(deck: &[CardId], edit: fn(&mut Analysis)) -> usize {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        analysis.demands = vec![Demand::new(SECOND, 100, None)];
        analysis.creations = vec![Creation {
            at: 0,
            capacity: 1,
            kind: None,
            one_kind: false,
            zone: ReserveZone::Hand,
            source: CreationSource::None,
            of_observer: false,
        }];
        edit(&mut analysis);
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        let deck = count_cards(deck.iter().copied());
        (0..64)
            .filter(|&seed| {
                origin::choose(
                    &analysis,
                    &transforms,
                    &deck,
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                )
                .unplaced
                .is_some()
            })
            .count()
    }

    #[test]
    fn a_slot_taken_by_a_card_that_may_come_elsewhere_does_not_strand_the_next_one() {
        // 先の需要が枠を取ると、`SECOND` の行き先が無くなる。
        let taken = |analysis: &mut Analysis| {
            analysis.demands.insert(0, Demand::new(FIRST, 50, None));
        };
        assert!(stranded_with(&[], taken) > 0);
        // 公開で生まれた個体でも先の需要を満たせるなら、枠を使ったとは限らない。
        assert_eq!(
            stranded_with(&[], |analysis| {
                analysis.demands.insert(0, Demand::new(FIRST, 50, None));
                let born = InstanceId(InstanceId::hidden_base(Seat::Second));
                analysis.births.insert(born, (0, ReserveZone::Hand));
                analysis.kinds.insert(born, FIRST);
            }),
            0
        );
        // デッキに無い `unheld` は山札の `SECOND` を使う需要より先に枠を取る。
        // ほかの需要と同じ札かもしれないので、この枠も使ったとは限らない。
        assert_eq!(
            stranded_with(&[SECOND], |analysis| {
                analysis.demands.push(Demand::new(SECOND, 100, None));
                analysis.unheld = vec![Demand::new(FIRST, 50, None)];
            }),
            0
        );
        // コピー元の札は作った札かもしれないので、山札の1枚を使ったと言えない。
        assert_eq!(
            stranded_with(&[SECOND], |analysis| {
                analysis.demands.insert(0, Demand::new(SECOND, 50, None));
                analysis.creations[0].source = CreationSource::SameKind;
            }),
            0
        );
    }

    #[test]
    fn a_followed_history_reports_origins_that_leave_a_card_without_a_source() {
        let db = opening().0;
        let mut game = Game::new(&db, [vec![FIRST; 10], vec![FIRST; 10]], 1).expect("setup");
        game.phase = Phase::Main(Seat::First);
        game.turn = 1;
        game.detach_with_seed(1);
        let card = |n: u32, id: CardId| ReserveCard::new(InstanceId(1000 + n), id);
        game.players[0].hand = vec![card(1, FIRST)];
        game.players[0].deck = vec![card(2, FIRST)].into();
        game.players[1].hand = vec![card(3, FIRST)];
        game.players[1].deck = vec![card(4, SECOND), card(5, SECOND), card(6, SECOND)].into();
        game.seal_setup(&db).expect("seal");
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let truth = Hypothesis::from_truth(&game, Seat::First).expect("traced");
        let mut generator = Generator::new(&db, &knowledge);
        let origins = |generator: &Generator<'_>| {
            let followed = generator.follow(&truth);
            assert_eq!(followed.shut_out, None);
            followed
                .floored
                .iter()
                .filter(|(choice, _)| *choice == ChoiceKind::Origin)
                .copied()
                .collect::<Vec<_>>()
        };
        assert_eq!(origins(&generator), []);
        // 山札の `FIRST` は1枚なので、2件目の需要はどの組でも行き先が無い。
        generator.analysis.demands = [100, 100]
            .map(|deadline| Demand::new(FIRST, deadline, None))
            .into();
        assert_eq!(origins(&generator), [(ChoiceKind::Origin, 100)]);
    }

    #[test]
    fn the_last_origins_are_walked_when_every_redraw_strands_a_demand() {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        // `SECOND` は山札にも作る所にも無い。
        analysis.demands = [FIRST, SECOND]
            .map(|kind| Demand::new(kind, 100, None))
            .into();
        analysis.creations = Vec::new();
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        let deck = crate::prior::CardCounts::from([(FIRST, 1)]);
        let mut trail = Trail::default();
        let plan = origin::choose_placeable(
            &analysis,
            &transforms,
            &deck,
            &Memory::default(),
            &mut Sampling(&mut Rng::new(1)),
            &mut trail,
        );
        assert_eq!(plan.unplaced, Some(100));
        assert_eq!(plan.targets.len(), 2);
        // 引き直した組の分は残らない。
        assert_eq!(trail.origins.len(), 1);
    }

    #[test]
    fn candidates_are_made_when_every_redraw_strands_a_demand() {
        let (db, knowledge) = opening();
        let mut generator = Generator::new(&db, &knowledge);
        // 山札の `FIRST` は1枚なので、2件目の需要はどの組でも行き先が無い。需要は重みにだけ使うので、経歴はある。
        generator.analysis.demands = [100, 100]
            .map(|deadline| Demand::new(FIRST, deadline, None))
            .into();
        let prior = crate::prior::KnownList::new(vec![FIRST, SECOND, SECOND, SECOND]);
        assert!(generator.generate(&prior, 1).is_ok());
    }

    #[test]
    fn a_card_returned_to_the_deck_unseen_is_not_counted_as_lost() {
        const TO_DECK: CardId = CardId::new(7);
        const BANISH: CardId = CardId::new(8);
        let mut db = spells();
        for (id, effect) in [
            (TO_DECK, Effect::RandomHandToDeck(1)),
            (BANISH, Effect::BanishCheapestHandCard),
        ] {
            db.insert(CardDef {
                id,
                kind: CardKind::Spell,
                abilities: vec![Ability::new(Trigger::Spell, effect)],
                ..Default::default()
            });
        }
        // 後攻が手札の1枚を見せずに山札へ戻すか消滅させる。
        let losses = |spell: CardId| {
            let mut game = table(&db, &[], &[FIRST], &[spell, FIRST]);
            game.step(&db, Action::EndTurn).expect("end the turn");
            play(&mut game, &db, spell);
            let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
            Analysis::new(&db, &knowledge).losses.len()
        };
        assert_eq!(losses(TO_DECK), 0);
        assert_eq!(losses(BANISH), 1);
    }

    const MAKE: CardId = CardId::new(9);
    const DISCARD: CardId = CardId::new(10);
    const TURN_FOLLOWERS: CardId = CardId::new(11);
    const TURN_SPELLS: CardId = CardId::new(12);

    /// 失う札のテストで使うスペル。`MAKE` は `SECOND` を1枚手札に加え、`DISCARD` は手札を1枚ランダムに捨てる。
    /// `TURN_FOLLOWERS` は手札のフォロワーすべてを、`TURN_SPELLS` は手札のスペルすべてを `SECOND` に変身させる。
    fn losing() -> CardDb {
        let mut db = spells();
        let turn = |kind: CardKind| {
            let filter = CardFilter {
                kind: Some(kind),
                ..CardFilter::ANY
            };
            Effect::Transform(Target::AllyHandCardsMatching(filter), SECOND)
        };
        for (id, effect) in [
            (MAKE, Effect::AddToHand(SECOND, Value::Const(1))),
            (
                DISCARD,
                Effect::DiscardRandomHandMatching {
                    filter: CardFilter::ANY,
                    then: Box::new(Effect::Seq(Vec::new())),
                },
            ),
            (TURN_FOLLOWERS, turn(CardKind::Follower)),
            (TURN_SPELLS, turn(CardKind::Spell)),
        ] {
            db.insert(CardDef {
                id,
                kind: CardKind::Spell,
                abilities: vec![Ability::new(Trigger::Spell, effect)],
                ..Default::default()
            });
        }
        db
    }

    /// 後攻のデッキを `deck` として出どころを `seeds` 回抽選し、失う札の推測を何件足したかを抽選ごとに返す。
    fn guesses(db: &CardDb, game: &Game, deck: &[CardId], seeds: u64) -> Vec<usize> {
        let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("knowledge");
        let analysis = Analysis::new(db, &knowledge);
        let transforms = HandTransforms::new(db, &knowledge, &analysis);
        let deck = count_cards(deck.iter().copied());
        (0..seeds)
            .map(|seed| {
                let plan = origin::choose(
                    &analysis,
                    &transforms,
                    &deck,
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                );
                plan.targets.iter().filter(|t| t.guess).count()
            })
            .collect()
    }

    /// 後攻が引いてから `before` を順に使い、手札の1枚目を捨てる盤面で、推測が置かれる割合。
    fn guessed_at_a_discard(second: &[CardId], before: &[CardId], discarded: CardId) -> f64 {
        let db = losing();
        let mut game = table(&db, &[], &[FIRST], second);
        dealt(&mut game, &db, Action::EndTurn, drawn(Seat::Second, FIRST));
        for &card in before {
            play(&mut game, &db, card);
        }
        let action = playing(&game, DISCARD);
        dealt(&mut game, &db, action, second_hand(0, discarded));
        let deck: Vec<CardId> = second.iter().copied().chain([FIRST; 3]).collect();
        let found = guesses(&db, &game, &deck, 1000);
        found.iter().sum::<usize>() as f64 / found.len() as f64
    }

    #[test]
    fn a_discarded_card_may_be_a_made_card() {
        // 手札は引いた札と作った札の2枚なので、引いた札を失うのは半分。
        let share = guessed_at_a_discard(&[MAKE, DISCARD], &[MAKE], FIRST);
        assert!((0.4..0.6).contains(&share), "{share}");
    }

    #[test]
    fn a_discarded_card_may_be_a_card_that_a_transform_left() {
        // 捨てる直前の手札2枚のうち何枚が変身したかは観測者には分からない。変身した場合と引いたままの場合を同じ重みにする。
        let share =
            guessed_at_a_discard(&[FIRST, TURN_FOLLOWERS, DISCARD], &[TURN_FOLLOWERS], SECOND);
        assert!((0.4..0.6).contains(&share), "{share}");
    }

    #[test]
    fn a_discarded_card_may_be_the_card_that_was_copied_from_the_hand() {
        let db = losing();
        let mut game = table(&db, &[COPY], &[FIRST], &[SECOND, DISCARD]);
        let action = playing(&game, COPY);
        dealt(&mut game, &db, action, second_hand(0, SECOND));
        dealt(&mut game, &db, Action::EndTurn, drawn(Seat::Second, FIRST));
        let action = playing(&game, DISCARD);
        dealt(&mut game, &db, action, second_hand(0, SECOND));
        // 手札はコピー元の札と引いた札の2枚。コピー元は既に需要に数えたので、需要を足す確率は半分。
        let deck = [SECOND, DISCARD, FIRST, FIRST, FIRST];
        let found = guesses(&db, &game, &deck, 1000);
        let share = found.iter().sum::<usize>() as f64 / found.len() as f64;
        assert!((0.4..0.6).contains(&share), "{share}");
    }

    #[test]
    fn a_copied_card_that_is_played_later_is_not_the_discarded_card() {
        let db = losing();
        let mut game = table(&db, &[COPY], &[FIRST], &[SECOND, BOOST, DISCARD]);
        let action = playing(&game, COPY);
        dealt(&mut game, &db, action, second_hand(0, SECOND));
        dealt(&mut game, &db, Action::EndTurn, drawn(Seat::Second, FIRST));
        let action = playing(&game, DISCARD);
        dealt(&mut game, &db, action, second_hand(1, BOOST));
        play(&mut game, &db, SECOND);
        // コピー元の札は後で使うまで手札に残るので、捨てたのは別の札。
        let deck = [SECOND, BOOST, DISCARD, FIRST, FIRST, FIRST];
        let found = guesses(&db, &game, &deck, 1000);
        let share = found.iter().sum::<usize>() as f64 / found.len() as f64;
        assert!(share > 0.95, "{share}");
    }

    #[test]
    fn a_transform_of_a_whole_hand_loses_as_many_cards_as_are_used_later() {
        let db = losing();
        for used in 0..=2 {
            let mut game = table(&db, &[], &[FIRST], &[TURN_SPELLS, BOOST, DRAW]);
            game.step(&db, Action::EndTurn).expect("end the turn");
            play(&mut game, &db, TURN_SPELLS);
            for _ in 0..used {
                play(&mut game, &db, SECOND);
            }
            let deck = [TURN_SPELLS, BOOST, DRAW, FIRST, FIRST, FIRST];
            assert_eq!(guesses(&db, &game, &deck, 16), [used; 16], "used {used}");
        }
    }

    #[test]
    fn a_transform_of_chosen_cards_loses_the_cards_that_were_chosen() {
        const CHOOSE: CardId = CardId::new(13);
        const COPY_OVER: CardId = CardId::new(14);
        let mut db = spells();
        for (id, effect, filter, count) in [
            (
                CHOOSE,
                Effect::Transform(Target::Chosen(0), SECOND),
                ChoiceFilter::AllyHandSpell,
                2,
            ),
            (
                COPY_OVER,
                Effect::TransformChosenToEnemyDeckCopy(0),
                ChoiceFilter::AllyHandCard,
                1,
            ),
        ] {
            db.insert(CardDef {
                id,
                kind: CardKind::Spell,
                abilities: vec![Ability::new(Trigger::Spell, effect).choose(filter, count)],
                ..Default::default()
            });
        }
        // 選択と変身の間にプレイの出来事が入る。
        for (spell, chosen) in [(CHOOSE, 2), (COPY_OVER, 1)] {
            let mut game = table(&db, &[], &[FIRST], &[spell, DRAW, BOOST]);
            game.step(&db, Action::EndTurn).expect("end the turn");
            play(&mut game, &db, spell);
            for hand in 0..chosen {
                game.step(&db, Action::Choose(Pick::Hand(hand)))
                    .expect("choose a hand card");
            }
            let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
            let lost: Vec<usize> = Analysis::new(&db, &knowledge)
                .losses
                .iter()
                .map(|loss| loss.len)
                .collect();
            assert_eq!(lost, [chosen], "{spell:?}");
        }
    }

    #[test]
    fn a_card_copied_from_the_hand_and_played_later_is_one_demand() {
        let db = spells();
        // 先攻が、後攻の手札のカードをコピーする。後攻は、その後そのカードをプレイする。
        let mut game = table(&db, &[COPY], &[FIRST], &[SECOND]);
        let action = playing(&game, COPY);
        dealt(&mut game, &db, action, second_hand(0, SECOND));
        dealt(&mut game, &db, Action::EndTurn, drawn(Seat::Second, FIRST));
        play(&mut game, &db, SECOND);
        let knowledge = PlayerKnowledge::observe(&game, Seat::First).expect("knowledge");
        let analysis = Analysis::new(&db, &knowledge);
        let demands: Vec<&Demand> = analysis
            .demands
            .iter()
            .filter(|d| d.kind == SECOND)
            .collect();
        assert_eq!(demands.len(), 1, "{demands:?}");
        assert!(demands[0].present_by < demands[0].deadline, "{demands:?}");
    }

    #[test]
    fn a_card_needed_in_hand_is_not_merged_into_a_demand_for_a_card_born_publicly() {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        let token = InstanceId(InstanceId::hidden_base(Seat::Second));
        analysis.demands = vec![Demand::new(FIRST, 100, Some(token))];
        analysis.merge_presence(vec![(50, FIRST)], &[token].into());
        let found: Vec<(usize, usize, bool)> = analysis
            .demands
            .iter()
            .map(|d| (d.deadline, d.present_by, d.presence))
            .collect();
        assert_eq!(found, [(50, 50, true), (100, 100, false)]);
    }

    #[test]
    fn a_burned_draw_serves_a_missed_draw_but_not_a_later_use() {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        let at = analysis.hidden_initial_hand[0] + 1;
        analysis.slots = [SlotKind::Draw, SlotKind::Burned, SlotKind::Draw]
            .map(|kind| DrawSlot {
                at,
                method: DrawMethod::Any,
                kind,
            })
            .into();
        // 0番は初期の手札の枠。
        let def = db.get(FIRST);
        let slots = |found: Slots| found.iter().collect::<Vec<_>>();
        assert_eq!(
            slots(analysis.use_window(&db, def, 0, 1, usize::MAX)),
            vec![1, 3]
        );
        assert_eq!(
            slots(analysis.miss_window(&db, def, 1, usize::MAX)),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn a_kind_the_observer_cannot_hold_is_hardly_copied_from_the_observer() {
        let (db, knowledge) = opening();
        let mut analysis = Analysis::new(&db, &knowledge);
        analysis.demands = vec![Demand::new(SECOND, 100, None)];
        analysis.creations = vec![Creation {
            at: 0,
            capacity: 1,
            kind: None,
            one_kind: false,
            zone: ReserveZone::Hand,
            source: CreationSource::None,
            of_observer: true,
        }];
        let transforms = HandTransforms::new(&db, &knowledge, &analysis);
        let deck = crate::prior::CardCounts::from([(SECOND, 1)]);
        let copied = (0..200)
            .filter(|&seed| {
                let plan = origin::choose(
                    &analysis,
                    &transforms,
                    &deck,
                    &Memory::default(),
                    &mut Sampling(&mut Rng::new(seed)),
                    &mut Trail::default(),
                );
                !plan.created.is_empty()
            })
            .count();
        // 観測者の札は `FIRST` だけ。
        assert!(copied < 5, "{copied} of 200");
    }

    #[test]
    fn a_slot_outside_the_range_is_still_possible() {
        let db = spells();
        // 安くなるカードは1回目の引きで来て、2コストで使われる。2回目の引きで来たら3コストになる。
        let mut game = table(&db, &[DRAW, BOOST, DRAW], &[DISCOUNTED, SECOND], &[]);
        let action = playing(&game, DRAW);
        dealt(&mut game, &db, action, drawn(Seat::First, DISCOUNTED));
        play(&mut game, &db, BOOST);
        let action = playing(&game, DRAW);
        dealt(&mut game, &db, action, drawn(Seat::First, SECOND));
        play(&mut game, &db, DISCOUNTED);
        let knowledge = PlayerKnowledge::observe(&game, Seat::Second).expect("knowledge");
        let mut generator = Generator::new(&db, &knowledge);
        let second_draw = generator.analysis.hidden_initial_hand.len() + 1;
        for demand in &mut generator.analysis.demands {
            if demand.kind == DISCOUNTED {
                demand.fit = Some([second_draw].into_iter().collect());
            }
        }
        let prior = crate::prior::KnownList::new(vec![DRAW, BOOST, DRAW, DISCOUNTED, SECOND]);
        // 範囲の外の枠は下限の重みなので、上限に届く種もある。重みが0なら、どの種でも作れない。
        let made = (0..16)
            .filter(|&seed| generator.generate(&prior, seed).is_ok())
            .count();
        assert!(made > 0);
    }
}
