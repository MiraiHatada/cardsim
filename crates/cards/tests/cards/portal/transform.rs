//! 変身。

use super::*;
use crate::common;

/// 《文面:10573310》
///
/// 変身したカードは場の同じ位置に残り、【ラストワード】は働かない [rule:transform.not-leave] [rule:text.lost-with-abilities]。
/// ダメージは引き継がず、自分のカードも選べる。
#[test]
fn sincere_blossom_transforms_in_place_without_last_words() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[SINCERE_BLOSSOM], 1));
    let mut isaac = unit(700, ISAAC, 2, 2, 0);
    isaac.life = 1;
    common::player_mut(&mut g, Seat::Second).board =
        vec![isaac, unit(701, common::QUICKBLADER, 1, 1, 0)];
    let opp_hand = g.player(Seat::Second).hand.len();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.hand.len(), opp_hand, "no last words");
    assert_eq!(
        opp.board[0].card,
        CardId::new(IMARI_GOBLIN),
        "same position"
    );
    assert_eq!(
        (opp.board[0].atk, opp.board[0].life),
        (3, 3),
        "damage is not kept"
    );
    assert!(opp.board[0].keywords.contains(Keywords::RUSH));
    assert_eq!(opp.board[1].card, CardId::new(common::QUICKBLADER));
    // 自分のカードも選べる。
    let mut g = setup(&db, &Setup::new(&[SINCERE_BLOSSOM], 1));
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, common::QUICKBLADER, 1, 1, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.legal_actions(&db),
        vec![Action::Choose(Pick::Ally(0))],
        "the only card on the board"
    );
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let goblin = &g.player(Seat::First).board[0];
    assert_eq!(goblin.card, CardId::new(IMARI_GOBLIN));
    assert_eq!(
        goblin.entered_turn, g.turn,
        "attacks from the next turn (rush aside)"
    );
}

/// 《文面:10272110》
///
/// 手札の1枚が変身し、位置はそのまま。
#[test]
fn fia_transforms_a_hand_puppet() {
    let db = common::card_db();
    let mut g = setup(
        &db,
        &Setup::evolvable(&[FIA, common::QUICKBLADER, PUPPET], 2),
    );
    assert!(db.get(CardId::new(FIA)).keywords.contains(Keywords::BANE));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![common::QUICKBLADER, DOLL_SLAUGHTER],
        "only the puppet is transformed in place"
    );
}
