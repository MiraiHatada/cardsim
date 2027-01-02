//! fuzz で終えた対局を、同じ乱数の種で引く進行役で打ち直す。
//!
//! 打ち直しの途中で次の3点を確かめる。
//! - 進行役が引いても、[`Game::step`] と同じ盤面に着く。
//! - 片方だけが知る能力の処理中に公開の抽選が無い。抽選の結果が見えると、隠れた能力が働いたことが分かる。
//! - 知らせで始まった能力は、その手の中で終わる。

use cardsim_core::moments::Notice;
use cardsim_core::{
    Action, CardDb, CardId, Dealer, Game, Question, RandomClass, Rng, SeatSet, ViewEvent,
};

/// 抽選と出来事の通知から、隠れた情報が漏れていないか調べる。
#[derive(Default)]
struct Watch {
    /// 処理中の能力を開始順に積む。片方だけが知る能力なら真。
    open: Vec<bool>,
    /// 片方の席だけが知る能力の途中で引いた、公開の抽選の数。
    public_draws_in_private: usize,
    /// 始まりの無い終わりの数。
    unopened: usize,
}

impl Watch {
    fn notice(&mut self, event: ViewEvent, known_to: SeatSet) {
        match event {
            ViewEvent::AbilityFired { .. } | ViewEvent::DirectAbilityStarted { .. } => {
                self.open.push(known_to != SeatSet::ALL);
            }
            ViewEvent::AbilityEnded { .. } if self.open.pop().is_none() => self.unopened += 1,
            _ => {}
        }
    }

    fn deal(&mut self, class: RandomClass) {
        if class == RandomClass::Public && self.open.contains(&true) {
            self.public_draws_in_private += 1;
        }
    }

    /// 1手が終わったときに見る。
    fn check(&self) -> Result<(), String> {
        if self.public_draws_in_private > 0 {
            return Err(format!(
                "{} public draws inside an ability known to one seat",
                self.public_draws_in_private
            ));
        }
        if !self.open.is_empty() || self.unopened > 0 {
            return Err(format!(
                "{} abilities never ended and {} ended without a start",
                self.open.len(),
                self.unopened
            ));
        }
        Ok(())
    }
}

/// [`Game::step`] と同じ乱数で引く進行役。
struct Seeded {
    rng: Rng,
    watch: Watch,
}

impl Dealer for Seeded {
    fn deal(&mut self, question: &Question<'_>) -> Option<usize> {
        self.watch.deal(question.class());
        Some(self.rng.below(question.count()))
    }

    fn listens(&self) -> bool {
        true
    }

    fn notice(&mut self, notice: &Notice<'_>) {
        self.watch.notice(notice.event, notice.known_to);
    }
}

/// `seed` の対局 `game`（`actions` を打って着いた盤面）を、進行役に引かせて打ち直す。
pub(crate) fn check_dealt(
    db: &CardDb,
    decks: &[Vec<CardId>; 2],
    seed: u64,
    actions: &[Action],
    game: &Game,
) -> Result<(), String> {
    let dealer = Seeded {
        rng: Rng::new(seed),
        watch: Watch::default(),
    };
    let (mut dealer, started) = Game::new_with(db, decks.clone(), dealer);
    let mut replayed =
        started.map_err(|error| format!("the replay with a dealer: setup: {error:?}"))?;
    for (step, &action) in actions.iter().enumerate() {
        let at = |message: String| {
            format!("the replay with a dealer: step {step} {action:?}: {message}")
        };
        let (next, result) = replayed.step_with(db, action, dealer);
        dealer = next;
        replayed = result.map_err(|error| at(format!("{error:?}")))?;
        dealer.watch.check().map_err(at)?;
    }
    if replayed.state_hash() != game.state_hash() {
        return Err("the replay with a dealer ends on a different board".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::Seat;

    const CARD: CardId = CardId::new(1);

    fn started() -> ViewEvent {
        ViewEvent::AbilityFired {
            seat: Seat::First,
            source: None,
            card: CARD,
        }
    }

    fn ended() -> ViewEvent {
        ViewEvent::AbilityEnded {
            seat: Seat::First,
            card: CARD,
        }
    }

    #[test]
    fn a_public_draw_inside_an_ability_known_to_one_seat_is_reported() {
        let hidden = SeatSet::of(Seat::First);
        let mut watch = Watch::default();
        watch.notice(started(), hidden);
        watch.deal(RandomClass::Private);
        watch.deal(RandomClass::Constrained);
        watch.notice(ended(), hidden);
        watch.deal(RandomClass::Public);
        assert_eq!(watch.check(), Ok(()), "no public draw inside");

        watch.notice(started(), hidden);
        watch.deal(RandomClass::Public);
        watch.notice(ended(), hidden);
        assert!(watch.check().unwrap_err().starts_with("1 public draws"));
    }

    #[test]
    fn an_ability_without_its_start_or_end_is_reported() {
        let mut open = Watch::default();
        open.notice(started(), SeatSet::ALL);
        assert!(open.check().unwrap_err().starts_with("1 abilities"));

        let mut unopened = Watch::default();
        unopened.notice(ended(), SeatSet::ALL);
        assert!(unopened.check().is_err());
    }
}
