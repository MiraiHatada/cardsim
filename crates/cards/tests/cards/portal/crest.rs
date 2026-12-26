//! クレスト。

use super::*;
use crate::common;
use crate::common::card_db;
use crate::common::test_id;
use cardsim_core::OptionProgress;

/// 《文面:10974110》
///
/// 進化で【必殺】持ちを引き、デッキに重複がなければクレストを得る。
#[test]
fn cutthroat_evolve_draws_a_bane_portal_follower_and_gains_the_crest_on_a_highlander_deck() {
    let db = common::card_db();
    for (rest, crest) in [
        (vec![common::QUICKBLADER], true),
        (vec![common::QUICKBLADER, common::QUICKBLADER], false),
    ] {
        let mut g = setup(&db, &Setup::new(&[], 5));
        let mut d = deck_from(&mut g, &rest);
        d.insert(0, common::deck_card(&mut g, IRON_BEAST));
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(600, CUTTHROAT, 1, 1, 0)];
        me.deck = d.into();
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let me = g.player(Seat::First);
        assert!(me.hand.iter().any(|h| h.card() == CardId::new(IRON_BEAST)));
        assert_eq!(
            me.leader_area
                .crests
                .iter()
                .any(|c| c.card == CardId::new(CUTTHROAT_CREST)),
            crest,
            "deck left: {rest:?}"
        );
    }
}

/// 《文面:10974110》
///
/// `PATCH_9_1` の変更前の版。同名を消してから重複を判定し、カードは引かない。
#[test]
fn cutthroat_before_the_patch_banishes_its_namesakes_and_then_checks_the_deck() {
    let mut db = common::card_db();
    cardsim_cards::install_at(&mut db, &[cardsim_cards::PATCH_9_1]).expect("the old version");
    for (rest, crest) in [
        (vec![CUTTHROAT, CUTTHROAT, IRON_BEAST], true),
        (
            vec![CUTTHROAT, common::QUICKBLADER, common::QUICKBLADER],
            false,
        ),
    ] {
        let mut g = setup(&db, &Setup::new(&[], 5));
        let d = deck_from(&mut g, &rest);
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(600, CUTTHROAT, 2, 2, 0)];
        me.deck = d.into();
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        let me = g.player(Seat::First);
        assert!(me.deck.iter().all(|c| c.card() != CardId::new(CUTTHROAT)));
        assert_eq!(
            me.deck.len(),
            rest.len() - rest.iter().filter(|&&c| c == CUTTHROAT).count()
        );
        assert!(me.hand.is_empty(), "the old version draws nothing");
        assert_eq!(
            me.banished
                .iter()
                .filter(|&&c| c == CardId::new(CUTTHROAT))
                .count(),
            rest.iter().filter(|&&c| c == CUTTHROAT).count()
        );
        assert_eq!(
            me.leader_area
                .crests
                .iter()
                .any(|c| c.card == CardId::new(CUTTHROAT_CREST)),
            crest,
            "deck: {rest:?}"
        );
    }
}

/// 《文面:10974112》
///
/// (card:10414122) も、自分のターンに1回だけ、プレイしたフォロワーを進化させる。
#[test]
fn played_follower_crest_evolves_once_per_turn() {
    let db = common::card_db();
    for crest in [CUTTHROAT_CREST, YUEL_SOCIE_CREST] {
        let mut g = setup(
            &db,
            &Setup::new(&[common::QUICKBLADER, common::QUICKBLADER], 2),
        );
        common::player_mut(&mut g, Seat::First).leader_area.crests = vec![Crest {
            id: test_id(800),
            card: CardId::new(crest),
            countdown: db.get(CardId::new(crest)).countdown,
            once_used: false,
            options_used: 0,
            seq_step: 0,
        }];
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let board = &g.player(Seat::First).board;
        assert_eq!(board[0].evolution, Evolution::Evolved, "crest {crest}");
        assert_eq!(board[1].evolution, Evolution::None, "once per turn");
    }
}

/// 《文面:10974112》
///
/// プレイしたフォロワーが能力の解決前に場を離れても、能力は働き、ターンごとの1回を使う [rule:play.follower-played-gone]。
#[test]
fn cutthroat_crest_uses_its_once_per_turn_when_the_played_follower_leaves() {
    let db = common::db_with_leaving_follower();
    let mut g = setup(&db, &Setup::new(&[common::LEAVING_FOLLOWER], 2));
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![Crest {
        id: test_id(800),
        card: CardId::new(CUTTHROAT_CREST),
        countdown: None,
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board.is_empty(), "the played follower returned to hand");
    assert_eq!(me.hand.len(), 1, "it is back in hand");
    assert!(
        me.leader_area.crests[0].once_used,
        "the crest spent its once-per-turn"
    );
}

// 自身の能力で既に進化したフォロワーをプレイしたときは、クレストは進化させないが「ターンごとに1回」を使う [rule:play.follower-played-evolved] 《FAQ:wu9rfk1hfppv》。
#[test]
fn a_self_evolved_follower_spends_the_crest_once_per_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[CLUMSY_PUPPET, common::QUICKBLADER], 7));
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(CUTTHROAT_CREST, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    {
        let me = g.player(Seat::First);
        assert!(
            me.board.iter().all(|u| u.evolution == Evolution::Evolved),
            "the puppet evolved itself"
        );
        assert!(
            me.leader_area.crests[0].once_used,
            "the crest spent its once-per-turn"
        );
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    let next = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(common::QUICKBLADER))
        .expect("the next follower");
    assert_eq!(
        next.evolution,
        Evolution::None,
        "the next follower is not evolved"
    );
}

/// 《文面:10414120》
///
/// 相手の場のフォロワーが1枚だけなら、その1枚に4ダメージが2回。クレストは【カウントダウン_4】。
#[test]
fn yuel_socie_hits_twice_and_the_crest_counts_down() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::new(&[YUEL_SOCIE], 5));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 1, 9, 0)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "4 + 4 on the only target"
    );
    assert_eq!(db.get(CardId::new(YUEL_SOCIE_CREST)).countdown, Some(4));
}

/// 《文面:10174110》
///
/// すでに持っていれば2つ目は持たない [rule:crest.regain-keeps-countdown]。《カードQ&A:10174110》。
#[test]
fn ace_gains_the_crest_only_once() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[MAIDEN_ACE], 3));
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(ACE_CREST, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 1, "the fanfare draws one");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1, "does not gain a second");
    assert_eq!(
        me.leader_area.crests[0].countdown,
        Some(2),
        "the countdown is unchanged"
    );
}

/// 《文面:10174110》
///
/// 持っていなければ【カウントダウン_3】で得る。
#[test]
fn ace_gains_the_crest_with_three_counters() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[MAIDEN_ACE], 3));
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(ACE_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(3), "countdown 3");
}

/// 《文面:10174112》
///
/// 手札が5枚以下でドローになる場合と6枚以上で回復になる場合の両方。
#[test]
fn ace_crest_draws_or_heals_at_turn_end() {
    let db = common::card_db();

    let mut g = setup(&db, &Setup::evolvable(&[common::QUICKBLADER; 6], 0));
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(ACE_CREST, 3)];
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16, "six cards in hand, so heal 1");
    assert_eq!(me.hand.len(), 6, "no draw");

    let mut g = setup(&db, &Setup::evolvable(&[common::QUICKBLADER; 3], 0));
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(ACE_CREST, 3)];
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.life, 15, "three cards in hand, so no heal");
    assert_eq!(me.hand.len(), 4, "draw one from the deck");
}

/// (card:10174112) の【カウントダウン_3】。
/// 3回の自分のターン開始でカウントダウンが0になり、クレストを失う。
#[test]
fn ace_crest_counts_down_and_leaves() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    common::player_mut(&mut g, Seat::First).leader_area.crests = vec![crest(ACE_CREST, 3)];
    for _ in 0..3 {
        g.step(&db, Action::EndTurn).unwrap();
        g.step(&db, Action::EndTurn).unwrap();
    }
    assert!(
        g.player(Seat::First).leader_area.crests.is_empty(),
        "the crest leaves at zero"
    );
}

/// 《文面:10474112》
///
/// 攻撃するフォロワーの【攻撃時】と同じく、リーダーへのダメージより前に働き、攻撃のたびに働く [rule:crest.attacked-by-keyword]。
#[test]
fn luo_crest_weakens_a_storm_follower_attacking_the_leader() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    push_crest(&mut g, Seat::First, LO_CREST, Some(2));
    end_turn(&mut g, &db); // 相手（Second）のターン
    {
        let mut u = unit(9002, common::QUICKBLADER, 6, 6, 1);
        u.keyword_parts = cardsim_core::Timed::settled(Keywords::STORM | Keywords::DOUBLE_ATTACK);
        u.refresh_keywords();
        u.entered_turn = 0;
        common::player_mut(&mut g, Seat::Second).board = vec![u];
    }
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    );
    let a = &g.player(Seat::Second).board[0];
    assert_eq!(a.atk, 3, "-3/-0 until end of turn");
    assert_eq!(a.atk_parts.until(Seat::Second), -3);
    assert_eq!(
        g.player(Seat::First).life,
        17,
        "attacks the leader with the lowered attack (3)"
    );
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Leader,
        },
    );
    let a = &g.player(Seat::Second).board[0];
    assert_eq!(a.atk, 0, "the second attack is weakened again");
    assert_eq!(a.atk_parts.until(Seat::Second), -6);
    assert_eq!(
        g.player(Seat::First).life,
        17,
        "the second attack does 0 damage"
    );
}

/// 進化後なら自分のターン終了時に相手プレイヤーにクレストを渡し、このカードは消滅する。
#[test]
fn slow_evolved_grants_the_crest_and_is_banished() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        let mut u = unit(9001, SLOW, 2, 2, 1);
        u.evolution = Evolution::Evolved;
        me.board = vec![u];
    }
    let before = g.player(Seat::First).cards_sent_to_cemetery;
    end_turn(&mut g, &db);
    assert_eq!(
        g.player(Seat::Second).leader_area.crests[0].card,
        CardId::new(SLOW_CREST),
        "the opponent (Second) has the crest"
    );
    assert!(
        g.player(Seat::First).banished.contains(&CardId::new(SLOW)),
        "banished, not in the cemetery"
    );
    assert_eq!(
        g.player(Seat::First).cards_sent_to_cemetery,
        before,
        "the banished card does not fill the cemetery"
    );
}

/// 選択肢が働いたかどうかはカードごとに記録し、本体からクレストに引き継がない [rule:random.unused-option-per-card]。
/// クレストを得た時点ではどの選択肢も未使用。
#[test]
fn slow_crest_starts_with_no_option_worked_even_after_the_body_worked() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::First).board = vec![unit(9001, SLOW, 2, 2, 1)];
    for expected in 1..=2u8 {
        end_turn(&mut g, &db); // 相手のターン
        end_turn(&mut g, &db); // 自分のターン開始（本体が1つ使う）
        assert_eq!(
            g.player(Seat::First).board[0].options_used.count_ones(),
            u32::from(expected),
            "the body works one new option per turn start"
        );
    }
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    end_turn(&mut g, &db);
    let crest = g
        .player(Seat::Second)
        .leader_area
        .crests
        .first()
        .expect("the evolved body gives the crest")
        .clone();
    assert_eq!(crest.card, CardId::new(SLOW_CREST));
    assert_eq!(
        crest.options_used.count_ones(),
        1,
        "the crest starts at zero and works one fresh option at the turn start, not inheriting the body's worked options"
    );
    for expected in 2..=3u8 {
        end_turn(&mut g, &db); // 先攻のターン
        end_turn(&mut g, &db); // 後攻のターン開始（クレストが1つ使う）
        if expected < 3 {
            let crest = &g.player(Seat::Second).leader_area.crests[0];
            assert_eq!(
                crest.options_used.count_ones(),
                u32::from(expected),
                "the crest works a new option each turn start"
            );
        } else {
            assert!(
                g.player(Seat::Second).leader_area.crests.is_empty(),
                "the crest is gone at countdown zero"
            );
        }
    }
}

/// 《文面:10574112》
///
/// クレストのターン開始時の能力は、ターン開始時のドローより先に働く [rule:turn-start.crests-first]。
/// そのため、あとで引いたカードにはコスト+1がかからない。《FAQ:uv26oo1h1els》。
#[test]
fn slow_crest_works_before_the_turn_start_draw() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    {
        let deck = common::deck_cards(&mut g, common::QUICKBLADER, 5);
        let me = common::player_mut(&mut g, Seat::First);
        me.deck = deck.into();
    }
    push_crest(&mut g, Seat::First, SLOW_CREST, Some(3));
    // 働いていない選択肢が（1）だけになるように、ほかの2つを働いたことにする。
    common::player_mut(&mut g, Seat::First).leader_area.crests[0].options_used = 0b110;
    end_turn(&mut g, &db); // 相手のターン
    end_turn(&mut g, &db); // 自分のターン開始: クレスト（1）→ ドロー

    let p = g.player(Seat::First);
    assert_eq!(p.hand.len(), 2, "one original plus one drawn");
    assert_eq!(
        p.hand[0].state().cost.until(Seat::First),
        1,
        "the card already in hand gets +1"
    );
    assert_eq!(
        p.hand[1].state().cost.until(Seat::First),
        0,
        "the card drawn at turn start does not get +1"
    );
}

/// カウントダウンが0になるターンにも、そのクレストの「自分のターン開始時」は働き、働いていない選択肢から選ぶ [rule:crest.countdown]。
#[test]
fn slow_crest_works_on_the_turn_its_countdown_reaches_zero() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    push_crest(&mut g, Seat::First, SLOW_CREST, Some(1));
    // 働いていない選択肢が（3）だけになるように、ほかの2つを働いたことにする。
    common::player_mut(&mut g, Seat::First).leader_area.crests[0].options_used = 0b011;
    common::player_mut(&mut g, Seat::First).life = 20;
    end_turn(&mut g, &db); // 相手のターン
    end_turn(&mut g, &db); // 自分のターン開始: クレスト（3）
    let p = g.player(Seat::First);
    assert!(
        p.leader_area.crests.is_empty(),
        "countdown 0 loses the crest"
    );
    assert_eq!(p.life, 17, "the remaining option works on the last turn");
}

/// (card:10574112) では、次の番号は未定で、働いた選択肢の番号だけが分かる [rule:visible.random-option]。
#[test]
fn slow_crest_reports_the_options_it_has_used() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    // 3つの選択肢がすべて働くまでクレストを残すため、カウントダウンを付けない。
    push_crest(&mut g, Seat::First, SLOW_CREST, None);
    common::player_mut(&mut g, Seat::First)
        .board
        .push(common::make_unit(
            7000,
            common::QUICKBLADER,
            CardKind::Follower,
            10,
            10,
            Keywords::NONE,
            0,
        ));
    let crest = g.player(Seat::First).leader_area.crests[0].id;
    let progress = |spent| Some(OptionProgress { next: None, spent });
    assert_eq!(g.option_progress(&db, crest), progress(0));

    let mut used = 0;
    for _ in 0..3 {
        let life = g.player(Seat::First).life;
        let atk = g.player(Seat::First).board[0].atk;
        end_turn(&mut g, &db); // 相手のターン
        end_turn(&mut g, &db); // 自分のターン開始時にクレストが働く。
        let p = g.player(Seat::First);
        // 手札のコスト、フォロワーの攻撃力、リーダーの体力の変化から働いた選択肢を判定する。
        let worked = [
            p.hand
                .iter()
                .any(|h| h.state().cost.until(Seat::First) == 1),
            p.board[0].atk == atk - 2,
            p.life == life - 3,
        ];
        assert_eq!(worked.iter().filter(|&&w| w).count(), 1, "{worked:?}");
        used |= 1u8 << worked.iter().position(|&w| w).unwrap();
        assert_eq!(g.option_progress(&db, crest), progress(used));
    }
    assert_eq!(used, 0b111);
}

/// クレストの働いた選択肢も、詳細のグレーアウトで相手に見える [rule:visible.random-option]。
#[test]
fn slow_crest_reveals_the_worked_option_to_the_opponent() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[common::QUICKBLADER], common::QUICKBLADER, 42),
    );
    push_crest(&mut g, Seat::First, SLOW_CREST, Some(3));
    let start = g.trace().expect("the test game is sealed").len();
    end_turn(&mut g, &db); // 相手のターン
    end_turn(&mut g, &db); // 自分のターン開始（選択肢が1つ働く）
    common::assert_options_revealed_to_both(&g, start);
}

/// 《文面:11174110》
/// 《文面:11174112》
///
/// 【ファンファーレ】で得たクレストは直後に場に出る2枚にも働く。
#[test]
fn wintry_orchis_crest_gives_storm_and_ward_to_puppets() {
    let db = card_db();
    let mut g = setup(&db, &Setup::evolvable(&[WINTRY_ORCHIS], 9));
    play(&mut g, &db, WINTRY_ORCHIS);
    assert_eq!(board_ids(&g, Seat::First), [WINTRY_ORCHIS, LOID, VICTORIA]);
    let crests = &g.player(Seat::First).leader_area.crests;
    assert_eq!(crests.len(), 1);
    assert_eq!(crests[0].card, CardId::new(WINTRY_CREST));
    let both = Keywords::STORM | Keywords::WARD;
    let has_both: Vec<bool> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.keywords.contains(both))
        .collect();
    assert_eq!(has_both, [false, true, true]);

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    assert_eq!(hand_ids(&g, Seat::First), [IMPROVED_PUPPET, PUPPET]);
    let bane = |g: &Game| -> Vec<bool> {
        g.player(Seat::First)
            .hand
            .iter()
            .map(|h| h.state().keywords.contains(Keywords::BANE))
            .collect()
    };
    assert_eq!(bane(&g), [true, true]);

    play(&mut g, &db, PUPPET);
    let puppet = &g.player(Seat::First).board[3];
    assert!(puppet.keywords.contains(both | Keywords::BANE));
}

/// 人形タイプでないフォロワーと相手の人形フォロワーには【疾走】も【守護】も付与しない。
#[test]
fn wintry_orchis_crest_ignores_other_followers() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[CAT], 10));
    push_crest(&mut g, Seat::First, WINTRY_CREST, None);
    play(&mut g, &db, CAT);
    let keywords = g.player(Seat::First).board[0].keywords;
    assert!(!keywords.contains(Keywords::STORM));
    assert!(!keywords.contains(Keywords::WARD));

    let mut g = setup(&db, &Setup::new(&[], 10));
    push_crest(&mut g, Seat::Second, WINTRY_CREST, None);
    give_hand(&mut g, PUPPET);
    play(&mut g, &db, PUPPET);
    let keywords = g.player(Seat::First).board[0].keywords;
    assert!(!keywords.contains(Keywords::STORM));
    assert!(!keywords.contains(Keywords::WARD));
}
