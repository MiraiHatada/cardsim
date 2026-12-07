//! すべてのスクリプトのカードを入れたデッキでランダムに対局し、合法手だけで最後まで止まらずに進むことを確かめる。

use cardsim_core::{CardDb, CardId, CardKind, Class, Game, Rng};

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
