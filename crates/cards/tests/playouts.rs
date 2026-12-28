//! すべてのスクリプトのカードを入れたデッキでランダムに対局し、合法手だけで最後まで止まらずに進むことを確かめる。

use cardsim_core::{CardDb, CardId, CardKind, Class, Effect, Game, Rng};

mod common;

/// `class` とニュートラルのスクリプトのあるカードを巡回して40枚にする（トークンは除く）。
/// 開始位置を `offset` にするので、`offset` を変えるとすべてのカードが現れる。
fn deck_of(db: &CardDb, class: Class, offset: usize) -> Vec<CardId> {
    let mut pool: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| db.contains(id))
        .filter(|&id| !id.is_token_set() && db.get(id).kind != CardKind::Crest)
        .filter(|&id| matches!(db.get(id).class, c if c == class || c == Class::Neutral))
        .collect();
    pool.sort();
    pool.dedup();
    pool.iter()
        .cycle()
        .skip(offset % pool.len())
        .take(40)
        .copied()
        .collect()
}

#[test]
fn random_games_with_all_scripted_cards() {
    let db = common::card_db();
    let mut total_steps = 0usize;
    let mut rng = Rng::new(7);
    for seed in 0..600u64 {
        let offset = seed as usize * 13;
        let sword = deck_of(&db, Class::Sword, offset);
        let dragon = deck_of(&db, Class::Dragon, offset);
        let decks = if seed % 2 == 0 {
            [sword.clone(), dragon.clone()]
        } else {
            [dragon.clone(), sword.clone()]
        };
        let mut game = Game::new(&db, decks, seed).unwrap();
        let mut steps = 0;
        while !game.is_over() {
            let legal = game.legal_actions(&db);
            assert!(!legal.is_empty(), "no legal action (seed {seed})");
            let a = legal[rng.below(legal.len())];
            game.step(&db, a)
                .unwrap_or_else(|e| panic!("{a:?} rejected: {e:?} (seed {seed})"));
            steps += 1;
            assert!(steps < 5000, "game does not end (seed {seed})");
        }
        total_steps += steps;
    }
    println!("600 games, {total_steps} actions");
}

/// 能力の段に、このカードのXを増やすものがあるか。
fn raises_x(effect: &Effect) -> bool {
    matches!(effect, Effect::RaiseX(_)) || effect.nested().into_iter().any(raises_x)
}

/// 行動を選ぶ時点では、Xを持つ手札のカードでスペルブーストの回数とXの増加分が一致する。
/// この一致を前提に、数値化では回数だけを出す。
#[test]
fn hand_cards_with_x_have_raised_it_as_often_as_boosted_at_every_decision() {
    let db = common::card_db();
    let has_x = |card: CardId| db.get(card).abilities.iter().any(|a| raises_x(&a.effect));
    let pool = deck_of(&db, Class::Rune, 0);
    let x_cards: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| db.contains(id) && has_x(id))
        .collect();
    assert_eq!(x_cards.len(), 8, "the cards that raise their own X");
    let mut boosted = 0usize;
    let mut rng = Rng::new(11);
    for seed in 0..200u64 {
        let deck = |offset: usize| -> Vec<CardId> {
            let others = pool
                .iter()
                .cycle()
                .skip(offset)
                .filter(|&&id| !has_x(id))
                .take(16);
            x_cards
                .iter()
                .cycle()
                .take(24)
                .chain(others)
                .copied()
                .collect()
        };
        let offset = seed as usize * 7 % pool.len();
        let mut game = Game::new(&db, [deck(offset), deck(offset + 19)], seed).unwrap();
        let mut steps = 0;
        while !game.is_over() {
            for player in &game.players {
                for card in &player.hand {
                    let (id, state) = card.seen().expect("every card of a playout has contents");
                    if has_x(id) {
                        assert_eq!(state.x_raised, state.spellboosts, "{id} (seed {seed})");
                        boosted += usize::from(state.x_raised > 0);
                    }
                }
            }
            let legal = game.legal_actions(&db);
            game.step(&db, legal[rng.below(legal.len())])
                .unwrap_or_else(|e| panic!("rejected: {e:?} (seed {seed})"));
            steps += 1;
            assert!(steps < 5000, "game does not end (seed {seed})");
        }
    }
    assert!(
        boosted > 1000,
        "boosted X cards were rarely in a hand: {boosted}"
    );
}
