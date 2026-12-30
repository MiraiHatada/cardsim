//! 【結晶】：残りPPに応じて結晶の形でプレイするアミュレット。

use super::*;

#[test]
fn crystal_forms_are_in_the_card_id_table() {
    let db = crate::common::card_db();
    let c = db.get(CardId::new(ANOINTER_CRYSTAL));
    assert_eq!(
        (c.kind, c.cost, c.countdown),
        (CardKind::Amulet, 1, Some(3))
    );
    assert_eq!(
        db.get(CardId::new(ANOINTER)).alt_forms,
        vec![CardId::new(ANOINTER_CRYSTAL)]
    );
    let colonel = db.get(CardId::new(COLONEL));
    let crystal = db.get(colonel.alt_forms[0]);
    assert_eq!((crystal.cost, crystal.countdown), (2, Some(4)));
}

// 残りPPが本体のコストに足りなければ、結晶の形で出す [rule:crystal.auto]。
#[test]
fn crystal_is_played_as_a_countdown_amulet_when_pp_is_short() {
    let db = common::card_db();
    let mut g = setup(&db, &[ANOINTER], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 2);
    assert_eq!(me.board.len(), 1);
    let u = &me.board[0];
    assert_eq!(
        (u.card, u.kind, u.countdown),
        (CardId::new(ANOINTER_CRYSTAL), CardKind::Amulet, Some(3))
    );
    assert_eq!(me.combo, 1);
    assert_eq!(me.cemetery, 0);
    // PPが足りればフォロワーとして出る。
    let mut g = setup(&db, &[ANOINTER], 4);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.pp, me.board[0].card), (0, CardId::new(ANOINTER)));
    // PP 0ではプレイできない。場が満杯なら結晶の形も出せない。
    assert!(
        !setup(&db, &[ANOINTER], 0)
            .legal_actions(&db)
            .contains(&Action::Play { hand: 0 })
    );
    let mut g = setup(&db, &[ANOINTER], 2);
    common::player_mut(&mut g, Seat::First).board = (0..5)
        .map(|i| {
            common::make_unit(
                600 + i,
                QUICKBLADER,
                CardKind::Follower,
                1,
                1,
                Keywords::NONE,
                0,
            )
        })
        .collect();
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
}

// 出したターンにも【アクト】できる [rule:amulet.act-same-turn]。破壊された結晶は、墓場を1増やす [rule:crystal.cost]。
#[test]
fn almiraj_crystal_engage_counts_down_and_its_last_words_put_out_the_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[ALMIRAJ], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].card,
        CardId::new(ALMIRAJ_CRYSTAL)
    );
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).board[0].countdown, Some(2));
    // カウント1でアクトすると破壊され、【ラストワード】で(card:10962120) が出る。
    let mut g = setup(&db, &[ALMIRAJ], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).board[0].countdown = Some(1);
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(ALMIRAJ));
    assert_eq!(
        me.tally.destroyed_amulets,
        vec![CardId::new(ALMIRAJ_CRYSTAL)]
    );
    assert_eq!(me.cemetery, 1);
}

// 手札のコスト変更は本体にだけかかり、結晶のコストは変わらない。下がった本体を残りPPで払えれば、本体の形で出す [rule:crystal.cost]。
#[test]
fn a_hand_discount_lowers_the_body_but_not_the_crystal() {
    let db = common::card_db();
    let discounted = |pp: u8| {
        let mut g = setup(&db, &[ANOINTER], pp);
        common::player_mut(&mut g, Seat::First).hand[0]
            .state_mut()
            .cost = cardsim_core::Timed::settled(-1);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g
    };
    // 本体は4から3へ下がるので、残りPP3で本体を出す。
    let g = discounted(3);
    let me = g.player(Seat::First);
    assert_eq!((me.pp, me.board[0].card), (0, CardId::new(ANOINTER)));
    // 残りPP2では本体に足りず、結晶はコスト1のまま払う。
    let g = discounted(2);
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].card, CardId::new(ANOINTER_CRYSTAL));
    assert_eq!(me.pp, 1, "the crystal still costs 1");
}

#[test]
fn the_largest_form_within_the_remaining_pp_is_played() {
    let mut db = common::card_db();
    // 【結晶】と【アクセラレート】を同じカードで確かめるため、(card:10662110) に(card:10671112) を足す。
    db.get_mut(CardId::new(ANOINTER))
        .unwrap()
        .alt_forms
        .push(CardId::new(TOY_ACCELERATE));
    let mut g = setup(&db, &[ANOINTER], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.pp, me.board[0].card), (0, CardId::new(INFERIOR_TOY)));
    let mut g = setup(&db, &[ANOINTER], 1);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].card,
        CardId::new(ANOINTER_CRYSTAL)
    );
}

// 場の結晶をコピーすると、残りPPが本体のコスト以上でも結晶の形でプレイする [rule:crystal.board-card]。
// 写すのは(card:10443310)。
#[test]
fn a_crystal_taken_from_the_board_is_still_the_crystal_card() {
    let db = common::card_db();
    let mut g = setup(&db, &[ANOINTER], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.hand = vec![common::make_hand_card(950, 10443310)];
    opp.max_pp = 10;
    opp.pp = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.hand[0].card(), CardId::new(ANOINTER_CRYSTAL));
    assert_eq!(opp.pp, 5, "enough for the body, which costs 4");
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.pp, 4, "the crystal costs 1");
    assert_eq!(
        (opp.board[0].card, opp.board[0].kind),
        (CardId::new(ANOINTER_CRYSTAL), CardKind::Amulet)
    );
}

// 場の結晶を手札に戻すと結晶のカードのまま戻る [rule:crystal.board-card] [rule:bounce.new-card]。
// 戻すのは(card:10112130)。
#[test]
fn a_bounced_crystal_returns_as_the_crystal_card() {
    let db = common::card_db();
    let mut g = setup(&db, &[ANOINTER, 10112130], 5);
    common::player_mut(&mut g, Seat::First).pp = 3;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).pp = 5;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(ANOINTER_CRYSTAL));
    // 残りPPが本体のコスト以上でも結晶の形で出る。
    common::player_mut(&mut g, Seat::First).pp = 5;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.pp, 4, "the crystal costs 1");
    assert_eq!(me.board[1].card, CardId::new(ANOINTER_CRYSTAL));
}
