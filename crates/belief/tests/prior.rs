//! デッキの事前分布 [arch:belief.deck-prior]。

use std::collections::BTreeMap;

use cardsim_belief::{CountRanges, DeckPrior, KnownList, count_cards};
use cardsim_core::{CardId, Rng};

fn ids(cards: &[u32]) -> Vec<CardId> {
    cards.iter().map(|&c| CardId::new(c)).collect()
}

#[test]
fn a_known_list_is_returned_when_it_holds_the_seen_cards() {
    let prior = KnownList::new(ids(&[3, 1, 1, 2]));
    let mut rng = Rng::new(1);
    let seen = count_cards(ids(&[1, 1]));
    assert_eq!(prior.sample(&seen, &mut rng), Some(ids(&[1, 1, 2, 3])));
}

#[test]
fn a_known_list_cannot_hold_more_than_it_has() {
    let prior = KnownList::new(ids(&[1, 2]));
    let mut rng = Rng::new(1);
    assert_eq!(prior.sample(&count_cards(ids(&[1, 1])), &mut rng), None);
    assert_eq!(prior.sample(&count_cards(ids(&[9])), &mut rng), None);
}

/// 条件を満たす枚数の組を総当たりで数え上げる。
fn all_decks(
    ranges: &[(u32, usize, usize)],
    size: usize,
    seen: &[(u32, usize)],
) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut counts = vec![0usize; ranges.len()];
    fn go(
        i: usize,
        left: usize,
        ranges: &[(u32, usize, usize)],
        seen: &[(u32, usize)],
        counts: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        if i == ranges.len() {
            if left == 0 {
                out.push(counts.clone());
            }
            return;
        }
        let (card, lo, hi) = ranges[i];
        let need = seen.iter().find(|s| s.0 == card).map_or(0, |s| s.1);
        for k in lo.max(need)..=hi.min(left) {
            counts[i] = k;
            go(i + 1, left - k, ranges, seen, counts, out);
        }
    }
    go(0, size, ranges, seen, &mut counts, &mut out);
    out
}

#[test]
fn count_ranges_draw_every_deck_with_equal_frequency() {
    // 許す差：標本数が20000のとき、各デッキの頻度と一様な頻度の差の絶対値が0.02未満。
    let ranges = [(1u32, 0usize, 2usize), (2, 1, 3), (3, 0, 2), (4, 0, 1)];
    let size = 4;
    for seen in [vec![], vec![(1u32, 1usize)], vec![(2, 2)]] {
        let decks = all_decks(&ranges, size, &seen);
        assert!(decks.len() > 3, "enough decks to tell a bias");
        let prior = CountRanges::new(
            ranges.iter().map(|&(c, lo, hi)| (CardId::new(c), lo, hi)),
            size,
        )
        .expect("a prior");
        let seen_counts = count_cards(
            seen.iter()
                .flat_map(|&(c, n)| std::iter::repeat_n(CardId::new(c), n)),
        );
        let mut rng = Rng::new(7);
        let mut freq: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
        let n = 20000;
        for _ in 0..n {
            let deck = prior.sample(&seen_counts, &mut rng).expect("a deck");
            assert_eq!(deck.len(), size);
            let counts: Vec<usize> = ranges
                .iter()
                .map(|&(c, _, _)| deck.iter().filter(|&&d| d == CardId::new(c)).count())
                .collect();
            *freq.entry(counts).or_default() += 1;
        }
        assert_eq!(freq.len(), decks.len(), "every deck appears: {seen:?}");
        let expected = 1.0 / decks.len() as f64;
        for deck in &decks {
            let got = freq[deck] as f64 / f64::from(n);
            assert!(
                (got - expected).abs() < 0.02,
                "{seen:?} {deck:?}: {got} vs {expected}"
            );
        }
    }
}

#[test]
fn count_ranges_cannot_hold_cards_outside_the_ranges() {
    let prior =
        CountRanges::new([(CardId::new(1), 0, 2), (CardId::new(2), 0, 2)], 3).expect("a prior");
    let mut rng = Rng::new(1);
    assert_eq!(prior.sample(&count_cards(ids(&[9])), &mut rng), None);
    assert_eq!(prior.sample(&count_cards(ids(&[1, 1, 1])), &mut rng), None);
    // 幅の合計が枚数に届かない。
    let small = CountRanges::new([(CardId::new(1), 0, 1)], 3).expect("a prior");
    assert_eq!(small.sample(&count_cards(ids(&[])), &mut rng), None);
}

#[test]
fn a_forty_card_deck_from_a_forty_eight_card_pool_is_drawn_exactly() {
    // 48枚のプール（24種類を2枚ずつ）から40枚。大きな数え上げでも溢れない。
    let ranges: Vec<_> = (1..=24u32).map(|c| (CardId::new(c), 0, 2)).collect();
    let prior = CountRanges::new(ranges, 40).expect("a prior");
    let mut rng = Rng::new(3);
    let deck = prior
        .sample(&count_cards(ids(&[1, 1, 5])), &mut rng)
        .expect("a deck");
    assert_eq!(deck.len(), 40);
    let counts = count_cards(deck);
    assert_eq!(counts[&CardId::new(1)], 2);
    assert!(counts[&CardId::new(5)] >= 1);
    assert!(counts.values().all(|&n| n <= 2));
}
#[test]
fn a_prior_whose_deck_count_overflows_cannot_be_made() {
    // 140種類を各0〜1枚、合計70枚：組の数は140種類から70枚を選ぶ数で `u128` を超える。
    let ranges: Vec<_> = (1..=140u32).map(|c| (CardId::new(c), 0, 1)).collect();
    assert_eq!(
        CountRanges::new(ranges, 70).err(),
        Some(cardsim_belief::PriorError::TooManyDecks)
    );
    // 130種類のうち65枚（130種類から65枚を選ぶ数は `u128` に収まる）は作れて、見えたカードを含む。
    let ranges: Vec<_> = (1..=130u32).map(|c| (CardId::new(c), 0, 1)).collect();
    let prior = CountRanges::new(ranges, 65).expect("fits");
    let mut rng = Rng::new(5);
    let deck = prior
        .sample(&count_cards(ids(&[1, 130])), &mut rng)
        .expect("a deck");
    assert_eq!(deck.len(), 65);
    assert!(deck.contains(&CardId::new(1)) && deck.contains(&CardId::new(130)));
}
