//! エクストラPP [rule:extra-pp.rights] ほか。

use crate::common::*;
use cardsim_core::effect::Target;
use cardsim_core::{
    Ability, Action, CardDef, CardId, CardKind, Cond, Effect, Keywords, Phase, Seat, Trigger,
};

// 後攻のエクストラPP：PP1の後攻は自分の1ターン目にコスト2のカードをプレイできる。
// プレイすると extra_pp は偽、pp == 0。先攻は extra_pp を決して持たない。
#[test]
fn second_player_extra_pp() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);

    assert!(!game.player(Seat::First).extra_pp);
    player_mut(&mut game, Seat::First)
        .hand
        .push(make_hand_card(1001, 2));
    let p1_card_idx = game.player(Seat::First).hand.len() - 1;
    assert!(
        !game
            .legal_actions(&db)
            .contains(&Action::Play { hand: p1_card_idx })
    );

    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::Second));
    assert_eq!(game.player(Seat::Second).turns_taken, 1);
    assert_eq!(game.player(Seat::Second).pp, 1);
    assert!(game.player(Seat::Second).extra_pp);

    player_mut(&mut game, Seat::Second)
        .hand
        .push(make_hand_card(1002, 2));
    let p2_card_idx = game.player(Seat::Second).hand.len() - 1;

    // エクストラPPのスイッチを入れるまでプレイできない。
    assert!(
        !game
            .legal_actions(&db)
            .contains(&Action::Play { hand: p2_card_idx })
    );
    game.step(&db, Action::ArmExtraPp).unwrap();
    assert!(
        game.legal_actions(&db)
            .contains(&Action::Play { hand: p2_card_idx })
    );
    game.step(&db, Action::Play { hand: p2_card_idx }).unwrap();

    let p2 = game.player(Seat::Second);
    assert!(!p2.extra_pp);
    assert_eq!(p2.pp, 0);

    assert!(!game.player(Seat::First).extra_pp);
}

// エクストラPPは通常のPPが足りないときだけ使う [rule:extra-pp.commit]。
// 残り3PPから2コストのカードを2枚プレイすると、1枚目では温存し、2枚目で消費する。
#[test]
fn extra_pp_consumed_only_when_needed() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目

    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 3;
    p2.max_pp = 3;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 2)); // コスト2
    p2.hand.push(make_hand_card(1002, 2)); // コスト2

    game.step(&db, Action::ArmExtraPp).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::Second).extra_pp);
    assert_eq!(game.player(Seat::Second).pp, 1);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(!game.player(Seat::Second).extra_pp);
    assert_eq!(game.player(Seat::Second).pp, 0);
}

// 前半に使ったかどうかにかかわらず、後攻は自身の6ターン目にエクストラPPの権利を1回分持つ [rule:extra-pp.turn-count]。
// 前半の権利を使っても5ターン目には補充されない。未使用なら5ターン目の終了まで残り、6ターン目の開始時に後半の権利と入れ替わる。
// 残り10PPで有効化すると11コストを支払え、使い切るとエクストラPPの権利も残らない。
#[test]
fn extra_pp_refresh_and_reach_eleven_pp() {
    let db = db();

    // 前半の権利を1ターン目に使う。5ターン目は権利がなく、6ターン目に後半の権利を得る。
    {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目
        let p2 = player_mut(&mut game, Seat::Second);
        p2.hand.push(make_hand_card(1001, 2)); // コスト2
        let hand_idx = p2.hand.len() - 1;
        game.step(&db, Action::ArmExtraPp).unwrap();
        game.step(&db, Action::Play { hand: hand_idx }).unwrap();
        assert!(
            !game.player(Seat::Second).extra_pp,
            "the first-half right was spent"
        );

        for _ in 1..5 {
            game.step(&db, Action::EndTurn).unwrap();
            game.step(&db, Action::EndTurn).unwrap();
        }
        assert_eq!(game.player(Seat::Second).turns_taken, 5);
        assert!(
            !game.player(Seat::Second).extra_pp,
            "the spent first-half right is not given again on turn 5"
        );
        assert!(!game.legal_actions(&db).contains(&Action::ArmExtraPp));

        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).turns_taken, 6);
        assert!(
            game.player(Seat::Second).extra_pp,
            "the second-half right starts on turn 6"
        );
    }

    // 前半の権利を使わずに進める。6ターン目には権利が1回分だけあり、10PPと合わせてコスト11を払える。
    {
        let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
        game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目

        for _ in 1..5 {
            game.step(&db, Action::EndTurn).unwrap();
            game.step(&db, Action::EndTurn).unwrap();
        }
        assert_eq!(game.player(Seat::Second).turns_taken, 5);
        assert!(
            game.player(Seat::Second).extra_pp,
            "the unused first-half right remains on turn 5"
        );
        assert!(game.legal_actions(&db).contains(&Action::ArmExtraPp));

        game.step(&db, Action::EndTurn).unwrap();
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::Second).turns_taken, 6);
        assert!(game.player(Seat::Second).extra_pp);

        let p2 = player_mut(&mut game, Seat::Second);
        p2.max_pp = 10;
        p2.pp = 10;
        p2.hand.push(make_hand_card(1010, 10)); // カード10はコスト11
        let hand_idx = p2.hand.len() - 1;

        game.step(&db, Action::ArmExtraPp).unwrap();
        assert!(
            game.legal_actions(&db)
                .contains(&Action::Play { hand: hand_idx })
        );
        game.step(&db, Action::Play { hand: hand_idx }).unwrap();

        assert!(!game.player(Seat::Second).extra_pp);
        assert_eq!(game.player(Seat::Second).pp, 0);
    }
}

// エクストラPPでPPが7になっても【覚醒】にはならない（覚醒はPP最大値で見る） [rule:extra-pp.awakening]。
#[test]
fn extra_pp_does_not_make_max_pp_seven() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(20),
        name: "awakening check".to_string(),
        kind: CardKind::Follower,
        cost: 0,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::If(
                Cond::Overflow,
                Box::new(Effect::Damage(Target::EnemyLeader, 2.into())),
            ),
        )],
        ..Default::default()
    });

    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    let p = player_mut(&mut game, Seat::First);
    p.max_pp = 6;
    p.pp = 6;
    p.extra_pp = true;
    p.hand = vec![make_hand_card(100, 20)];
    game.step(&db, Action::ArmExtraPp).unwrap();
    assert_eq!(game.player(Seat::First).available_pp(), 7);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).max_pp, 6);
    assert_eq!(
        game.player(Seat::Second).life,
        20,
        "max PP 6 is not awakening even when extra PP shows 7"
    );

    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    let p = player_mut(&mut game, Seat::First);
    p.max_pp = 7;
    p.pp = 7;
    p.hand = vec![make_hand_card(100, 20)];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).life, 18, "max PP 7 is awakening");
}

// 2PPで有効化してコスト2のカードをプレイした後も、エクストラPPが1残る。
// 残りPPは1なので、有効化を取り消せる条件を満たす [rule:extra-pp.awakening]。
#[test]
fn armed_extra_pp_is_available_after_pp_pays_the_play() {
    let db = db();
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap(); // 後攻の1ターン目

    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 2;
    p2.max_pp = 2;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 2)); // コスト2

    game.step(&db, Action::ArmExtraPp).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p2 = game.player(Seat::Second);
    assert_eq!(p2.pp, 0);
    assert_eq!(p2.available_pp(), 1);
    assert!(
        p2.extra_pp_armed,
        "the armed extra PP stays after ordinary PP pays"
    );
    assert!(p2.extra_pp);
}

// エクストラPPを有効化していれば、アクトのコストにも使える [rule:amulet.act-extra-pp]。
#[test]
fn extra_pp_pays_for_an_engage() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(21),
        name: "engage amulet".to_string(),
        kind: CardKind::Amulet,
        cost: 1,
        abilities: vec![Ability::new(Trigger::Engage(1), Effect::Seq(Vec::new()))],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    let p = player_mut(&mut game, Seat::First);
    p.turns_taken = 1;
    p.max_pp = 1;
    p.pp = 0;
    p.extra_pp = true;
    p.board = vec![make_unit(
        100,
        21,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::ArmExtraPp).unwrap();
    assert!(
        game.legal_actions(&db)
            .contains(&Action::Engage { unit: 0 }),
        "extra PP pays the engage cost"
    );
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    let p = game.player(Seat::First);
    assert!(!p.extra_pp, "the extra PP was consumed");
    assert_eq!(p.pp, 0);
}

// 有効化しなければエクストラPPは支払いに使われず、通常のコストでプレイできる場合は【エンハンス】せずに温存できる [rule:extra-pp.arm]。
#[test]
fn an_unarmed_extra_pp_is_not_spent_on_a_play_or_an_enhance() {
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(22),
        name: "enhance three".to_string(),
        kind: CardKind::Follower,
        cost: 2,
        atk: 1,
        life: 1,
        enhance: vec![3],
        abilities: vec![Ability::new(
            Trigger::Fanfare,
            Effect::If(
                Cond::Enhanced(3),
                Box::new(Effect::Damage(Target::EnemyLeader, 2.into())),
            ),
        )],
        ..Default::default()
    });
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap();
    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 1;
    p2.max_pp = 1;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 2));
    // 残り1PPでは、エクストラPPを有効にしないと2コストを払えない。
    assert!(!game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    // 有効化しても、1コストは通常のPPで足りるのでエクストラPPは残る。
    player_mut(&mut game, Seat::Second)
        .hand
        .push(make_hand_card(1002, 1));
    game.step(&db, Action::ArmExtraPp).unwrap();
    game.step(&db, Action::Play { hand: 1 }).unwrap();
    let p2 = game.player(Seat::Second);
    assert!(p2.extra_pp, "the armed extra PP was not needed");
    assert_eq!(p2.pp, 0);

    // 残り2PPでエクストラPPを有効にしなければ、通常の2コストでプレイし、【エンハンス】は働かない。
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap();
    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 2;
    p2.max_pp = 2;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 22));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).life,
        20,
        "the enhance is not used while unarmed"
    );
    let p2 = game.player(Seat::Second);
    assert!(p2.extra_pp, "the unarmed extra PP was not needed");
    assert_eq!(p2.pp, 0);

    // 有効化すれば、残り2PPとエクストラPPで3コストを払い、【エンハンス】が働く。
    let mut game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    game.step(&db, Action::EndTurn).unwrap();
    let p2 = player_mut(&mut game, Seat::Second);
    p2.pp = 2;
    p2.max_pp = 2;
    p2.extra_pp = true;
    p2.hand.clear();
    p2.hand.push(make_hand_card(1001, 22));
    game.step(&db, Action::ArmExtraPp).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        game.player(Seat::First).life,
        18,
        "the armed extra PP pays for the enhance"
    );
    let p2 = game.player(Seat::Second);
    assert!(!p2.extra_pp, "the extra PP was spent on the enhance");
    assert_eq!(p2.pp, 0);
}

// 権利が戻るまでのターン数は、後攻が自分のターンで数える [rule:extra-pp.turn-count]。
#[test]
fn turns_until_the_extra_pp_returns_are_counted_only_after_it_was_used() {
    let db = db();
    let game = build_game(&db, [deck(1, 40), deck(1, 40)], 1);
    // （権利を持っているか、後攻の自分のターン数）と、戻るまでのターン数。
    for (held, turns, expected) in [
        (true, 1, None),
        (false, 2, Some(4)),
        (false, 5, Some(1)),
        (false, 6, None),
    ] {
        let mut game = game.clone();
        let second = player_mut(&mut game, Seat::Second);
        second.extra_pp = held;
        second.turns_taken = turns;
        assert_eq!(
            game.extra_pp_returns_in(Seat::Second),
            expected,
            "held {held}, turn {turns}"
        );
    }
    // 先攻には権利が無い。
    assert_eq!(game.extra_pp_returns_in(Seat::First), None);
}
