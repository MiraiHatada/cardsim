//! 中身の無い札を持つ盤面。[`Game::hide`] で作り、[`HiddenGame`] のAPIで手を進める。
//!
//! 中の [`Game`] は公開しない。中身の無い札をふつうの対局の盤面へ移せないようにするため。

use alloc::vec::Vec;

use crate::action::{Action, ActionError};
use crate::card::{CardDb, CardId};
use crate::moments::MomentLog;
use crate::random::{GivenValues, RandomValue};
use crate::state::{
    Activation, Game, InstanceId, LeaderArea, LeaderMarks, Phase, ReserveState, Seat, Unit,
};
use crate::timed::Timed;

/// 盤面から中身を抜けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HideError {
    /// 解決を待つ能力がある。
    Resolving,
    /// 手札にも山札にも無い個体。
    NotInHandOrDeck(InstanceId),
    /// 山札の一部だけを抜くと、見える札と中身の無い札が混ざる。
    PartialDeck(Seat),
    /// 選択中の能力の起点か、選択済みの札。
    Pending(InstanceId),
}

impl core::fmt::Display for HideError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Resolving => write!(f, "abilities are still waiting to resolve"),
            Self::NotInHandOrDeck(id) => write!(f, "{id:?} is in no hand or deck"),
            Self::PartialDeck(seat) => {
                write!(f, "only a part of the {seat:?} deck would be hidden")
            }
            Self::Pending(id) => write!(f, "{id:?} is in use by the choice being made"),
        }
    }
}

impl core::error::Error for HideError {}

/// プレイヤーごとの公開情報。
#[derive(Clone, Copy, Debug)]
pub struct HiddenSide<'a> {
    pub life: i32,
    pub max_life: i32,
    pub pp: u8,
    pub max_pp: u8,
    pub ep: u8,
    pub sep: u8,
    pub combo: u8,
    pub extra_pp: bool,
    pub extra_pp_armed: bool,
    pub cemetery: u32,
    pub turns_taken: u32,
    pub hand_len: usize,
    pub deck_len: usize,
    pub banished_len: usize,
    pub board: &'a [Unit],
    pub leader_area: &'a LeaderArea,
    pub leader_marks: &'a Timed<LeaderMarks>,
}

/// 中身の無い札を持つ盤面。手を指すたびに乱数の結果の並びを渡す。
#[derive(Clone, Debug)]
pub struct HiddenGame(Game);

impl Game {
    /// 盤面を複製し、`cards` で指定した手札・山札の個体から中身を抜く。
    /// 複製から経過の記録を外し、乱数の結果を外から渡す方式に切り替える。
    ///
    /// # Errors
    ///
    /// [`HideError`]。
    pub fn hide(&self, cards: &[InstanceId]) -> Result<HiddenGame, HideError> {
        if self.is_resolving() {
            return Err(HideError::Resolving);
        }
        if let Some(pending) = &self.pending {
            let origin = match &pending.activation {
                Activation::Play { card, .. } => Some(card.id),
                Activation::Fuse { card } => Some(*card),
                Activation::Evolve { .. } | Activation::Engage { .. } => None,
            };
            let picked = pending.slots.iter().flat_map(|slot| &slot.picked).copied();
            if let Some(id) = origin
                .into_iter()
                .chain(picked)
                .find(|id| cards.contains(id))
            {
                return Err(HideError::Pending(id));
            }
        }
        for &id in cards {
            let held = self
                .players
                .iter()
                .any(|p| p.hand.iter().chain(p.deck.iter()).any(|card| card.id == id));
            if !held {
                return Err(HideError::NotInHandOrDeck(id));
            }
        }
        for seat in [Seat::First, Seat::Second] {
            let deck = &self.player(seat).deck;
            let hidden = deck.iter().filter(|card| cards.contains(&card.id)).count();
            if hidden > 0 && hidden < deck.len() {
                return Err(HideError::PartialDeck(seat));
            }
        }
        let mut game = self.clone();
        for player in &mut game.players {
            for card in player
                .hand
                .iter_mut()
                .chain(player.deck.iter_mut())
                .filter(|card| cards.contains(&card.id))
            {
                card.blank();
            }
        }
        game.history.unseal();
        game.moments = MomentLog::default();
        game.given = GivenValues::new(Vec::new());
        Ok(HiddenGame(game))
    }
}

impl HiddenGame {
    pub fn phase(&self) -> Phase {
        self.0.phase
    }

    /// 通しのターン番号。
    pub fn turn(&self) -> u32 {
        self.0.turn
    }

    /// 手番のプレイヤー。
    pub fn active(&self) -> Option<Seat> {
        self.0.active()
    }

    pub fn is_over(&self) -> bool {
        self.0.is_over()
    }

    /// `seat` の公開情報。
    pub fn side(&self, seat: Seat) -> HiddenSide<'_> {
        let p = self.0.player(seat);
        HiddenSide {
            life: p.life,
            max_life: p.max_life,
            pp: p.pp,
            max_pp: p.max_pp,
            ep: p.ep,
            sep: p.sep,
            combo: p.combo,
            extra_pp: p.extra_pp,
            extra_pp_armed: p.extra_pp_armed,
            cemetery: p.cemetery,
            turns_taken: p.turns_taken,
            hand_len: p.hand.len(),
            deck_len: p.deck.len(),
            banished_len: p.banished.len(),
            board: &p.board,
            leader_area: &p.leader_area,
            leader_marks: &p.leader_marks,
        }
    }

    /// `seat` の手札を左から返す。中身の無い札は個体IDと `None` を返す。
    pub fn hand(
        &self,
        seat: Seat,
    ) -> impl Iterator<Item = (InstanceId, Option<(CardId, &ReserveState)>)> {
        self.0
            .player(seat)
            .hand
            .iter()
            .map(|card| (card.id, card.seen().ok()))
    }

    /// 盤面のハッシュ（[`Game::state_hash`]）。
    pub fn state_hash(&self) -> u64 {
        self.0.state_hash()
    }

    /// 番号の違いを消した盤面のハッシュ（[`Game::state_hash_up_to_ids`]）。
    pub fn state_hash_up_to_ids(&self) -> u64 {
        self.0.state_hash_up_to_ids()
    }

    pub fn legal_actions(&self, db: &CardDb) -> Vec<Action> {
        self.0.legal_actions(db)
    }

    /// 合法手の並びと、中身の無い札を参照したため除外した候補の有無。
    pub fn legal_actions_with_dropped(&self, db: &CardDb) -> (Vec<Action>, bool) {
        self.0.legal_actions_with_dropped(db)
    }

    /// `values` を乱数の結果として `action` を実行する。失敗しても盤面は変わらない。
    ///
    /// # Errors
    ///
    /// [`Game::step`] が返すエラー。
    ///
    /// # Panics
    ///
    /// 見える札と中身の無い札が混ざった山札が残ったとき。山札に入れる処理が `Game::settle_deck` を通っていない。
    /// 誤った答えを返さないよう、release のビルドでも確かめる。
    pub fn step(
        &mut self,
        db: &CardDb,
        action: Action,
        values: Vec<RandomValue>,
    ) -> Result<(), ActionError> {
        self.0.give_values(values);
        self.0.step(db, action)?;
        let mixed = self.0.players.iter().any(|p| {
            let cards = p.deck.cards();
            let unseen = cards.iter().filter(|card| card.is_unseen()).count();
            unseen > 0 && unseen < cards.len()
        });
        assert!(!mixed, "a deck mixes seen and unseen cards");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDef, CardKind};
    use crate::effect::{
        Ability, Actor, CardFilter, ChoiceFilter, Cond, CostChange, Effect, Event,
        Target as EffectTarget, Trigger, TurnSide, Value, Watch, Zone,
    };
    use crate::state::{Pick, ReserveCard};
    use alloc::boxed::Box;
    use alloc::string::ToString;
    use alloc::vec;

    const PLAIN: u32 = 1;
    const SPELL: u32 = 2;
    const MODIFY_DECK_COSTS: u32 = 3;
    const DRAW_HIGHEST_COST: u32 = 4;
    const AT_LEAST_THREE: u32 = 5;
    const AT_LEAST_ONE_SPELL: u32 = 6;
    const GIVE_OPPONENT: u32 = 7;
    const RETURN_ONE: u32 = 8;
    const RETURN_ALL: u32 = 9;
    const ADD_TO_DECK: u32 = 10;
    const ADD_DESTROYED: u32 = 11;
    /// 山札で働く【直接召喚】を持つフォロワー。
    const DIRECT_SUMMON: u32 = 12;
    const REPLACE_DECK: u32 = 13;
    /// 手札の枚数だけ相手のリーダーにダメージを与える。
    const DAMAGE_BY_HAND: u32 = 14;
    const TRANSFORM_HAND: u32 = 15;
    const TRANSFORM_HAND_FOLLOWERS: u32 = 16;
    const DRAW: u32 = 17;
    /// 自分がカードを引くと相手のリーダーにダメージを与えるフォロワー。絞りは無い。
    const DRAW_WATCHER: u32 = 18;
    /// 手札をランダムに1枚捨てる。絞りは無い。
    const DISCARD_RANDOM: u32 = 19;

    fn card(id: u32, kind: CardKind, abilities: Vec<Ability>) -> CardDef {
        CardDef {
            id: CardId::new(id),
            name: "test".to_string(),
            kind,
            cost: 1,
            atk: 1,
            life: 1,
            abilities,
            ..Default::default()
        }
    }

    fn db() -> CardDb {
        let spell = |id, effect| {
            card(
                id,
                CardKind::Spell,
                vec![Ability::new(Trigger::Spell, effect)],
            )
        };
        let ping = || Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1));
        let spells = CardFilter {
            kind: Some(CardKind::Spell),
            ..CardFilter::ANY
        };
        let followers = CardFilter {
            kind: Some(CardKind::Follower),
            ..CardFilter::ANY
        };
        let mut db = CardDb::new();
        for def in [
            card(PLAIN, CardKind::Follower, Vec::new()),
            card(SPELL, CardKind::Spell, Vec::new()),
            spell(
                MODIFY_DECK_COSTS,
                Effect::ModifyDeckCosts {
                    filter: followers,
                    change: CostChange::Add(-1),
                },
            ),
            spell(DRAW_HIGHEST_COST, Effect::DrawHighestCost(CardFilter::ANY)),
            spell(
                AT_LEAST_THREE,
                Effect::If(
                    Cond::HandAndDeckAtLeast(CardFilter::ANY, 3),
                    Box::new(ping()),
                ),
            ),
            spell(
                AT_LEAST_ONE_SPELL,
                Effect::If(Cond::HandAndDeckAtLeast(spells, 1), Box::new(ping())),
            ),
            spell(
                GIVE_OPPONENT,
                Effect::AddToOpponentHand(CardId::new(PLAIN), Value::Const(1)),
            ),
            card(
                RETURN_ONE,
                CardKind::Spell,
                vec![
                    Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                        .choose(ChoiceFilter::AllyHandCard, 1),
                ],
            ),
            spell(RETURN_ALL, Effect::HandAllToDeck),
            spell(ADD_TO_DECK, Effect::AddToDeck(CardId::new(PLAIN), 1)),
            spell(ADD_DESTROYED, Effect::AddDestroyedHighestCostToDeck),
            card(
                DIRECT_SUMMON,
                CardKind::Follower,
                vec![Ability::new(
                    Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::DECK),
                    Effect::If(Cond::OwnTurn, Box::new(Effect::DirectSummon)),
                )],
            ),
            spell(
                DAMAGE_BY_HAND,
                Effect::Damage(EffectTarget::EnemyLeader, Value::HandCount(CardFilter::ANY)),
            ),
            spell(
                TRANSFORM_HAND,
                Effect::Transform(EffectTarget::AllyHandCards, CardId::new(PLAIN)),
            ),
            spell(
                TRANSFORM_HAND_FOLLOWERS,
                Effect::Transform(EffectTarget::AllyHandFollowers, CardId::new(SPELL)),
            ),
            spell(DRAW, Effect::Draw(Value::Const(1))),
            spell(
                DISCARD_RANDOM,
                Effect::DiscardRandomHandMatching {
                    filter: CardFilter::ANY,
                    then: Box::new(ping()),
                },
            ),
            card(
                DRAW_WATCHER,
                CardKind::Follower,
                vec![Ability::new(
                    Watch::on(Event::Drawn).by(Actor::Ally),
                    Effect::Damage(EffectTarget::EnemyLeader, Value::Const(1)),
                )],
            ),
            spell(
                REPLACE_DECK,
                Effect::ReplaceDeck(vec![CardId::new(PLAIN); 3]),
            ),
        ] {
            db.insert(def);
        }
        db
    }

    /// 手番のプレイヤーが `hand` を持ち、PPが10の盤面。
    fn table(db: &CardDb, hand: &[u32]) -> (Game, Seat) {
        let deck = vec![CardId::new(PLAIN); 30];
        let mut game = Game::new(db, [deck.clone(), deck], 1).expect("a valid deck");
        for _ in 0..2 {
            game.step(db, Action::Mulligan { swap: 0 })
                .expect("a mulligan");
        }
        let seat = game.active().expect("a turn has started");
        let cards = hand
            .iter()
            .map(|&c| ReserveCard::new(game.alloc_id(), CardId::new(c)))
            .collect();
        let player = game.player_mut(seat);
        player.hand = cards;
        player.max_pp = 10;
        player.pp = 10;
        (game, seat)
    }

    fn deck_ids_of(game: &Game, seat: Seat) -> Vec<InstanceId> {
        game.player(seat).deck.iter().map(|c| c.id).collect()
    }

    fn hand_id(game: &Game, seat: Seat, position: usize) -> InstanceId {
        game.player(seat).hand[position].id
    }

    /// 山札の全部を抜いた盤面。
    fn with_hidden_deck(game: &Game, seat: Seat) -> HiddenGame {
        game.hide(&deck_ids_of(game, seat)).expect("a whole deck")
    }

    fn play_first(db: &CardDb, game: &mut HiddenGame) -> Result<(), ActionError> {
        game.step(db, Action::Play { hand: 0 }, Vec::new())
    }

    fn is_unseen_stop(result: &Result<(), ActionError>) -> bool {
        matches!(result, Err(ActionError::Unseen { .. }))
    }

    fn whole_deck_is_unseen(game: &HiddenGame, seat: Seat) -> bool {
        game.0.player(seat).deck.iter().all(ReserveCard::is_unseen)
    }

    #[test]
    fn a_cost_change_to_the_deck_skips_unseen_cards() {
        let db = db();
        let (game, seat) = table(&db, &[MODIFY_DECK_COSTS]);
        let mut hidden = with_hidden_deck(&game, seat);
        play_first(&db, &mut hidden).expect("nothing is asked of the unseen cards");
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn drawing_the_highest_cost_card_stops_at_an_unseen_deck() {
        let db = db();
        let (game, seat) = table(&db, &[DRAW_HIGHEST_COST]);
        let mut hidden = with_hidden_deck(&game, seat);
        assert!(is_unseen_stop(&play_first(&db, &mut hidden)));
    }

    #[test]
    fn the_unfiltered_hand_and_deck_count_includes_unseen_cards() {
        let db = db();
        let (game, seat) = table(&db, &[AT_LEAST_THREE]);
        let mut hidden = with_hidden_deck(&game, seat);
        let life = hidden.side(seat.other()).life;
        play_first(&db, &mut hidden).expect("only the count is asked");
        assert_eq!(hidden.side(seat.other()).life, life - 1);
    }

    #[test]
    fn the_unfiltered_hand_count_includes_unseen_cards() {
        let db = db();
        let (game, seat) = table(&db, &[DAMAGE_BY_HAND, PLAIN, SPELL]);
        let ids = [hand_id(&game, seat, 1), hand_id(&game, seat, 2)];
        let mut hidden = game.hide(&ids).expect("hand cards");
        let life = hidden.side(seat.other()).life;
        play_first(&db, &mut hidden).expect("only the count is asked");
        assert_eq!(hidden.side(seat.other()).life, life - 2);
    }

    #[test]
    fn an_unfiltered_draw_ability_works_on_an_unseen_card() {
        let db = db();
        let (mut game, seat) = table(&db, &[DRAW_WATCHER, DRAW]);
        game.step(&db, Action::Play { hand: 0 })
            .expect("the watcher enters");
        let mut hidden = with_hidden_deck(&game, seat);
        let life = hidden.side(seat.other()).life;
        let value = RandomValue::UnseenDeckCard { seat };
        hidden
            .step(&db, Action::Play { hand: 0 }, vec![value])
            .expect("nothing about the drawn card is asked");
        assert_eq!(hidden.side(seat.other()).life, life - 1);
    }

    #[test]
    fn a_random_discard_stops_only_when_the_unseen_card_is_picked() {
        let db = db();
        let (game, seat) = table(&db, &[DISCARD_RANDOM, PLAIN, SPELL]);
        let mut hidden = game.hide(&[hand_id(&game, seat, 2)]).expect("a hand card");
        let picked_unseen = RandomValue::UnseenHandCard { seat, position: 1 };
        assert!(is_unseen_stop(&hidden.step(
            &db,
            Action::Play { hand: 0 },
            vec![picked_unseen]
        )));
        let picked_seen = RandomValue::HandCard {
            seat,
            position: 0,
            card: CardId::new(PLAIN),
        };
        hidden
            .step(&db, Action::Play { hand: 0 }, vec![picked_seen])
            .expect("the unseen card is not asked about");
        let left: Vec<Option<CardId>> = hidden
            .hand(seat)
            .map(|(_, seen)| seen.map(|(card, _)| card))
            .collect();
        assert_eq!(left, [None]);
    }

    #[test]
    fn transforming_the_whole_hand_shows_the_new_cards() {
        let db = db();
        let (game, seat) = table(&db, &[TRANSFORM_HAND, SPELL, SPELL]);
        let ids = [hand_id(&game, seat, 1), hand_id(&game, seat, 2)];
        let mut hidden = game.hide(&ids).expect("hand cards");
        play_first(&db, &mut hidden).expect("the old cards are not asked about");
        let cards: Vec<Option<CardId>> = hidden
            .hand(seat)
            .map(|(_, seen)| seen.map(|(card, _)| card))
            .collect();
        assert_eq!(cards, [Some(CardId::new(PLAIN)); 2]);
    }

    #[test]
    fn transforming_filtered_hand_cards_stops_at_an_unseen_card() {
        let db = db();
        let (game, seat) = table(&db, &[TRANSFORM_HAND_FOLLOWERS, PLAIN]);
        let mut hidden = game.hide(&[hand_id(&game, seat, 1)]).expect("a hand card");
        assert!(is_unseen_stop(&play_first(&db, &mut hidden)));
    }

    #[test]
    fn a_filtered_hand_and_deck_count_stops_at_an_unseen_card() {
        let db = db();
        let (game, seat) = table(&db, &[AT_LEAST_ONE_SPELL]);
        let mut hidden = with_hidden_deck(&game, seat);
        assert!(is_unseen_stop(&play_first(&db, &mut hidden)));
    }

    #[test]
    fn a_card_added_to_the_opponents_hand_is_seen_among_unseen_cards() {
        let db = db();
        let (game, seat) = table(&db, &[GIVE_OPPONENT]);
        let other = seat.other();
        let theirs: Vec<InstanceId> = game.player(other).hand.iter().map(|c| c.id).collect();
        let mut hidden = game.hide(&theirs).expect("hand cards");
        play_first(&db, &mut hidden).expect("a named card is added");
        let cards: Vec<Option<CardId>> = hidden
            .hand(other)
            .map(|(_, seen)| seen.map(|(card, _)| card))
            .collect();
        assert_eq!(cards.len(), theirs.len() + 1);
        assert!(cards[..theirs.len()].iter().all(Option::is_none));
        assert_eq!(cards[theirs.len()], Some(CardId::new(PLAIN)));
    }

    #[test]
    fn returning_one_card_to_a_hidden_deck_hides_it() {
        let db = db();
        let (game, seat) = table(&db, &[RETURN_ONE, SPELL]);
        let mut hidden = with_hidden_deck(&game, seat);
        play_first(&db, &mut hidden).expect("the spell starts the choice");
        hidden
            .step(&db, Action::Choose(Pick::Hand(0)), Vec::new())
            .expect("a plain card returns");
        assert_eq!(hidden.side(seat).deck_len, game.player(seat).deck.len() + 1);
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn returning_all_cards_to_a_hidden_deck_hides_them() {
        let db = db();
        let (game, seat) = table(&db, &[RETURN_ALL, SPELL, PLAIN]);
        let mut hidden = with_hidden_deck(&game, seat);
        play_first(&db, &mut hidden).expect("the hand returns");
        assert_eq!(hidden.side(seat).deck_len, game.player(seat).deck.len() + 2);
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn adding_a_named_card_to_a_hidden_deck_hides_it() {
        let db = db();
        let (game, seat) = table(&db, &[ADD_TO_DECK]);
        let mut hidden = with_hidden_deck(&game, seat);
        play_first(&db, &mut hidden).expect("the card is added");
        assert_eq!(hidden.side(seat).deck_len, game.player(seat).deck.len() + 1);
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn adding_a_destroyed_card_to_a_hidden_deck_hides_it() {
        let db = db();
        let (mut game, seat) = table(&db, &[ADD_DESTROYED]);
        game.player_mut(seat)
            .tally
            .destroyed_followers
            .push(CardId::new(PLAIN));
        let mut hidden = with_hidden_deck(&game, seat);
        hidden
            .step(
                &db,
                Action::Play { hand: 0 },
                vec![RandomValue::Card(CardId::new(PLAIN))],
            )
            .expect("the card is added");
        assert_eq!(hidden.side(seat).deck_len, game.player(seat).deck.len() + 1);
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn mulligan_returns_are_hidden_in_a_hidden_deck() {
        let db = db();
        let deck = vec![CardId::new(PLAIN); 30];
        let game = Game::new(&db, [deck.clone(), deck], 1).expect("a valid deck");
        let Phase::Mulligan(seat) = game.phase else {
            panic!("the game starts with a mulligan")
        };
        let mut hidden = with_hidden_deck(&game, seat);
        let values = vec![RandomValue::UnseenDeckCard { seat }];
        hidden
            .step(&db, Action::Mulligan { swap: 1 }, values)
            .expect("one card is swapped");
        assert!(whole_deck_is_unseen(&hidden, seat));
    }

    #[test]
    fn returning_a_direct_summon_card_to_a_hidden_deck_stops() {
        let db = db();
        let (game, seat) = table(&db, &[RETURN_ONE, DIRECT_SUMMON, PLAIN]);
        let mut hidden = with_hidden_deck(&game, seat);
        play_first(&db, &mut hidden).expect("the spell starts the choice");
        let mut other = hidden.clone();
        assert!(is_unseen_stop(&hidden.step(
            &db,
            Action::Choose(Pick::Hand(0)),
            Vec::new()
        )));
        other
            .step(&db, Action::Choose(Pick::Hand(1)), Vec::new())
            .expect("a card without direct summon returns");
    }

    #[test]
    fn replacing_a_hidden_deck_stops() {
        let db = db();
        let (game, seat) = table(&db, &[REPLACE_DECK]);
        let mut hidden = with_hidden_deck(&game, seat);
        assert!(is_unseen_stop(&play_first(&db, &mut hidden)));
    }

    #[test]
    fn a_part_of_a_deck_cannot_be_hidden() {
        let db = db();
        let (game, seat) = table(&db, &[PLAIN]);
        let some = &deck_ids_of(&game, seat)[..2];
        assert_eq!(game.hide(some).err(), Some(HideError::PartialDeck(seat)));
    }

    #[test]
    fn a_choice_in_progress_keeps_its_origin_and_picks() {
        let db = db();
        let (mut game, _) = table(&db, &[RETURN_ONE, PLAIN]);
        let seat = game.active().expect("a turn has started");
        game.step(&db, Action::Play { hand: 0 })
            .expect("the spell starts the choice");
        assert_eq!(
            game.phase,
            Phase::Choosing(seat),
            "the spell waits for a pick"
        );
        let left = hand_id(&game, seat, 0);
        game.hide(&[left])
            .expect("a card that is not yet picked may be hidden");
        let Some(pending) = &game.pending else {
            panic!("a choice is pending")
        };
        let Activation::Play { card, .. } = &pending.activation else {
            panic!("a play is pending")
        };
        assert_eq!(
            game.hide(&[card.id]).err(),
            Some(HideError::Pending(card.id))
        );
    }

    #[test]
    fn a_card_outside_the_hand_and_deck_cannot_be_hidden() {
        let db = db();
        let (game, _) = table(&db, &[PLAIN]);
        let nobody = InstanceId(u32::MAX - 5);
        assert_eq!(
            game.hide(&[nobody]).err(),
            Some(HideError::NotInHandOrDeck(nobody))
        );
    }
}
