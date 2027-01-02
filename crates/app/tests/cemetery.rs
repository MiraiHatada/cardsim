//! 墓場の一覧の見え方。
//!
//! プレイしたスペル・破壊されたカード・捨てたカードは、見る側によらず持ち主の一覧に出る。
//! 引いてあふれたカードの種類は持ち主だけが知るので、持ち主の一覧には出て、相手の一覧には出ない。
//! [rule:zones.hand-limit]。

use cardsim_app::{
    Action, AgentRecord, Cards, DeckFile, GameSetup, PlayerRecord, Session, Visibility,
};
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Class, Effect, Game, Phase, Seat, Trigger,
    ViewEvent,
};
use cardsim_eumenides::Agent;

mod common;

/// 何もプレイせず、自分のターンを終えるだけの `Agent`。
/// 手札が9枚になってから引くと、引いたカードが燃える。
struct EndTurnAgent;

impl Agent for EndTurnAgent {
    fn name(&self) -> &'static str {
        "end-turn"
    }

    fn act(&mut self, _db: &CardDb, game: &Game) -> Action {
        match game.phase {
            Phase::Mulligan { .. } => Action::Mulligan { swap: 0 },
            _ => Action::EndTurn,
        }
    }
}

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

/// 両者が何もプレイせずにターンを終え、手札の上限でカードが燃えるまで進めた対局。
fn session(cards: &Cards) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = EndTurnAgent;
    for _ in 0..30 {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session
}

/// あふれて燃えたカード。手札の上限で引いたカードが1枚以上あることが前提。
fn burned(session: &Session) -> (Seat, CardId) {
    session
        .steps()
        .iter()
        .flat_map(|step| &step.moments)
        .find_map(|moment| match moment.event {
            ViewEvent::Burned { seat, card, .. } => Some((seat, card.truth)),
            _ => None,
        })
        .expect("a card burns at the hand limit")
}

/// 見る側の席だけ手札を表にした `Visibility`。
fn viewer(seat: Seat) -> Visibility {
    Visibility::for_seats([seat == Seat::First, seat == Seat::Second], false)
}

/// 場に2体出して破壊し、手札をすべて捨てるスペル。
const COMBO_SPELL: u32 = 405;
/// 捨てる手札。それぞれ違うカードにする。
const FILLERS: [u32; 4] = [101, 102, 103, 104];

/// コンボのスペルを足した `Cards`。
fn combo_cards() -> Cards {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(COMBO_SPELL),
        name: "combo spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Seq(vec![
                Effect::Summon(cardsim_testcards::TOKEN, 2.into()),
                Effect::Destroy(Target::AllyFollowers),
                Effect::DiscardHand,
            ]),
        )],
        ..Default::default()
    });
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

/// コンボのスペルを1回プレイする `Agent`。
struct ComboAgent {
    played: bool,
}

impl Agent for ComboAgent {
    fn name(&self) -> &'static str {
        "combo"
    }

    fn act(&mut self, _db: &CardDb, game: &Game) -> Action {
        match game.phase {
            Phase::Mulligan { .. } => Action::Mulligan { swap: 0 },
            Phase::Main(Seat::First) if !self.played => {
                let hand = game
                    .player(Seat::First)
                    .hand
                    .iter()
                    .position(|h| h.card() == CardId::new(COMBO_SPELL));
                match hand {
                    Some(hand) => {
                        self.played = true;
                        Action::Play { hand }
                    }
                    None => Action::EndTurn,
                }
            }
            _ => Action::EndTurn,
        }
    }
}

/// 先攻のデッキをコンボのスペルと4枚の手札にして、1回プレイした対局。
fn combo_session(cards: &Cards) -> Session {
    let first: Vec<CardId> = std::iter::once(CardId::new(COMBO_SPELL))
        .chain(FILLERS.iter().copied().map(CardId::new))
        .collect();
    let setup = GameSetup::new(
        7,
        [first, vec![CardId::new(FILLERS[0]); 5]],
        [
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = ComboAgent { played: false };
    for _ in 0..4 {
        if session.is_over() || !session.can_advance() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session
}

#[test]
fn a_burned_card_is_listed_only_for_its_owner() {
    let cards = common::test_cards();
    let session = session(&cards);
    let (seat, card) = burned(&session);

    let owner = viewer(seat);
    assert!(
        cards.cemetery(&session, owner)[seat.index()]
            .iter()
            .any(|listed| listed.id == card),
        "the owner's list has the burned card"
    );
    // 相手の見る側では、持ち主の手札が裏なので、燃えたカードの種類は出ない。
    let opponent = viewer(seat.other());
    assert!(
        !cards.cemetery(&session, opponent)[seat.index()]
            .iter()
            .any(|listed| listed.id == card),
        "the opponent's list does not have the burned card"
    );
}

#[test]
fn played_spells_destroyed_cards_and_discarded_cards_are_listed() {
    let cards = combo_cards();
    let session = combo_session(&cards);
    let lists = cards.cemetery(&session, viewer(Seat::First));
    let list = &lists[Seat::First.index()];

    // 墓場へカードを送る出来事1つにつき1枚。
    // プレイしたスペル・破壊されたトークン2枚・捨てた4枚。
    let events = session.steps()[..=session.current()]
        .iter()
        .flat_map(|step| &step.moments)
        .filter(|moment| {
            matches!(
                moment.event,
                ViewEvent::Destroyed { .. }
                    | ViewEvent::SentToCemetery { .. }
                    | ViewEvent::Discarded { .. }
                    | ViewEvent::PutInCemetery { .. }
            )
        })
        .count();
    assert_eq!(events, 7, "the game sent seven cards to the cemetery");
    assert_eq!(
        list.len(),
        events,
        "one entry per card sent to the cemetery"
    );
    assert!(
        list.iter().any(|card| card.id == CardId::new(COMBO_SPELL)),
        "the played spell is listed"
    );
    assert_eq!(
        list.iter()
            .filter(|card| card.id == cardsim_testcards::TOKEN)
            .count(),
        2,
        "the destroyed tokens are listed"
    );
    for filler in FILLERS {
        assert!(
            list.iter().any(|card| card.id == CardId::new(filler)),
            "the discarded card {filler} is listed"
        );
    }
    // 捨てたカードが何かは、相手には見えない [rule:discard.hidden]。
    let opponent = cards.cemetery(&session, viewer(Seat::Second));
    assert_eq!(
        opponent[Seat::First.index()].len(),
        events - FILLERS.len(),
        "the opponent's list does not have the discarded cards"
    );
}

/// 相手のフォロワーをすべて破壊するスペル。
const ENEMY_DESTROY_SPELL: u32 = 406;
/// 後攻が場に出す1コストのフォロワー。
const ENEMY_FOLLOWER: u32 = 301;

/// 相手のフォロワーを破壊するスペルを足した `Cards`。
fn enemy_destroy_cards() -> Cards {
    let mut db = cardsim_testcards::db();
    db.insert(CardDef {
        id: CardId::new(ENEMY_DESTROY_SPELL),
        name: "enemy destroy spell".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 1,
        abilities: vec![Ability::new(
            Trigger::Spell,
            Effect::Destroy(Target::EnemyFollowers),
        )],
        ..Default::default()
    });
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

/// 先攻は後攻がフォロワーを出し終えるまで待ってスペルをプレイし、後攻はフォロワーを1体だけ出す `Agent`。
struct EnemyDestroyAgent {
    summoned: bool,
    destroyed: bool,
}

impl Agent for EnemyDestroyAgent {
    fn name(&self) -> &'static str {
        "enemy-destroy"
    }

    fn act(&mut self, _db: &CardDb, game: &Game) -> Action {
        let hand = |seat: Seat, card: u32| {
            game.player(seat)
                .hand
                .iter()
                .position(|h| h.card() == CardId::new(card))
        };
        match game.phase {
            Phase::Mulligan { .. } => Action::Mulligan { swap: 0 },
            Phase::Main(Seat::Second) if !self.summoned => match hand(Seat::Second, ENEMY_FOLLOWER)
            {
                Some(hand) => {
                    self.summoned = true;
                    Action::Play { hand }
                }
                None => Action::EndTurn,
            },
            Phase::Main(Seat::First) if self.summoned && !self.destroyed => {
                match hand(Seat::First, ENEMY_DESTROY_SPELL) {
                    Some(hand) => {
                        self.destroyed = true;
                        Action::Play { hand }
                    }
                    None => Action::EndTurn,
                }
            }
            _ => Action::EndTurn,
        }
    }
}

/// 後攻がフォロワーを1体出した後に、先攻がそれを破壊するスペルをプレイした対局。
fn enemy_destroy_session(cards: &Cards) -> Session {
    let setup = GameSetup::new(
        11,
        [
            vec![CardId::new(ENEMY_DESTROY_SPELL); 20],
            vec![CardId::new(ENEMY_FOLLOWER); 20],
        ],
        [
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
        ],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut agent = EnemyDestroyAgent {
        summoned: false,
        destroyed: false,
    };
    for _ in 0..12 {
        if session.is_over() || !session.can_advance() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session
}

/// 後攻のフォロワーを破壊すると、そのカードは後攻の墓場の一覧に入る。
#[test]
fn a_destroyed_opponent_follower_is_listed_in_the_opponents_cemetery() {
    let cards = enemy_destroy_cards();
    let session = enemy_destroy_session(&cards);
    let destroyed = session
        .steps()
        .iter()
        .flat_map(|step| &step.moments)
        .any(|moment| {
            matches!(
                moment.event,
                ViewEvent::Destroyed { card, .. } if card == CardId::new(ENEMY_FOLLOWER)
            )
        });
    assert!(destroyed, "the opponent's follower is destroyed");
    let lists = cards.cemetery(&session, Visibility::hidden());
    assert!(
        lists[Seat::Second.index()]
            .iter()
            .any(|listed| listed.id == CardId::new(ENEMY_FOLLOWER)),
        "the destroyed follower is in the opponent's cemetery"
    );
    assert!(
        !lists[Seat::First.index()]
            .iter()
            .any(|listed| listed.id == CardId::new(ENEMY_FOLLOWER)),
        "the destroyed follower is not in the caster's cemetery"
    );
}
