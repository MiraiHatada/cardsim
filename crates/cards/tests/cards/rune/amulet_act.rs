//! アミュレットの【アクト】で働く能力と、そのターンの【アクト】を参照する条件。

use super::*;
use crate::common;

/// 《文面:11031110》
#[test]
fn shattered_errand_summons_evidence_and_grows_on_an_amulet_act() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![SHATTERED_ERRAND], 5));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[0].card, CardId::new(SHATTERED_ERRAND));
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3), "printed 3/3");
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
    assert_eq!(me.board[1].card, CardId::new(CLUE));
    assert_eq!(me.board[1].sigils, 1, "evidence 1");

    // (card:90001210) のアクトで+1/+1する。
    step(&mut g, &db, Action::Engage { unit: 1 });
    let errand = &g.player(Seat::First).board[0];
    assert_eq!((errand.atk, errand.life), (4, 4), "the amulet act: +1/+1");
}

/// 《文面:11032110》
#[test]
fn bored_counselor_cheapens_in_hand_and_heals_on_an_amulet_act() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![BORED_COUNSELOR], 6));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(600, 1)];
    assert_eq!(hand_cost(&db, &g, BORED_COUNSELOR), 4);

    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(hand_cost(&db, &g, BORED_COUNSELOR), 3, "the cost is -1");

    // 場に出た後は、アクトのたびにリーダーを1回復する。
    common::player_mut(&mut g, Seat::First).life = 15;
    let slot = hand_index(&g, BORED_COUNSELOR);
    step(&mut g, &db, Action::Play { hand: slot });
    let slot = g
        .player(Seat::First)
        .board
        .iter()
        .position(|u| u.card == CardId::new(CLUE))
        .expect("the fanfare puts evidence on the field");
    step(&mut g, &db, Action::Engage { unit: slot });
    assert_eq!(g.player(Seat::First).life, 16, "the amulet act: heal 1");
}

/// 《文面:11033110》
#[test]
fn opera_assistant_damages_on_an_amulet_act_and_recovers_pp_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![OPERA_ASSISTANT], 6, 10));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(600, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 8, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[1].card, CardId::new(OPERA_ASSISTANT));
    assert_eq!(me.board[2].card, CardId::new(SHATTERED_ERRAND));
    assert_eq!(me.board[2].atk, 3, "the errand is printed 3/3");

    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        3,
        "the amulet act: 5 damage"
    );
    assert_eq!(
        g.player(Seat::First).board[2].atk,
        4,
        "the errand also grows"
    );

    // 【進化時】にPPを1回復する。
    let before = g.player(Seat::First).pp;
    step(&mut g, &db, Action::Evolve { unit: 1 });
    assert_eq!(g.player(Seat::First).pp, before + 1);
}

/// 《文面:11034110》
#[test]
fn noin_detective_damages_on_an_amulet_act_and_gains_the_crest_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![NOIN_DETECTIVE], 5, 10));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(
        g.player(Seat::First).board[1].card,
        CardId::new(CLUE),
        "the fanfare puts evidence on the field"
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    let crest = &g.player(Seat::First).leader_area.crests[0];
    assert_eq!(crest.card, CardId::new(NOIN_CREST));

    step(&mut g, &db, Action::Engage { unit: 1 });
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "the amulet act: 3 damage"
    );
}

/// 《文面:11034112》
#[test]
fn noin_crest_recovers_pp_once_per_own_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    push_crest(&mut g, Seat::First, NOIN_CREST, None);
    common::player_mut(&mut g, Seat::First).board =
        vec![earth_sigil_amulet(600, 1), earth_sigil_amulet(601, 1)];
    common::player_mut(&mut g, Seat::First).pp = 1;

    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(g.player(Seat::First).pp, 1, "the cost 1 comes back as PP 1");
    step(&mut g, &db, Action::Engage { unit: 1 });
    assert_eq!(
        g.player(Seat::First).pp,
        0,
        "once per own turn, so the second act does not recover"
    );

    // 次の自分のターンにはまた働く。
    step(&mut g, &db, Action::EndTurn);
    step(&mut g, &db, Action::EndTurn);
    common::player_mut(&mut g, Seat::First).pp = 1;
    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(g.player(Seat::First).pp, 1, "a new own turn");
}

// 実機：(card:11033312) を持ち、手札に(card:11032110) がある。
// 場の(card:90001210) を【アクト】するとアミュレットの能力、手札のコスト-1、クレストの3ダメージの順に働いた [rule:in-hand.act-crest]。
#[test]
fn bored_counselor_cheapens_before_the_interrogation_crest_damages() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![BORED_COUNSELOR], 10));
    push_crest(&mut g, Seat::First, INTERROGATION_CREST, None);
    let mut clue = common::make_unit_with_tribes(
        600,
        CLUE,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::CLUE,
    );
    clue.sigils = 1;
    common::player_mut(&mut g, Seat::First).board = vec![clue];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 6, Keywords::NONE, 0)];

    let moments = g
        .step_recording(&db, Action::Engage { unit: 0 })
        .expect("the amulet engages");
    let steps: Vec<String> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::Drawn { .. } => Some("drew".to_string()),
            cardsim_core::ViewEvent::AbilityFired { card, .. } => {
                Some(format!("fired {}", card.raw()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            "drew".to_string(),
            format!("fired {BORED_COUNSELOR}"),
            format!("fired {INTERROGATION_CREST}"),
        ],
        "the amulet draws, then the hand card works before the crest"
    );
    assert_eq!(hand_cost(&db, &g, BORED_COUNSELOR), 3);
    assert_eq!(g.player(Seat::Second).board[0].life, 3, "3 damage");
}

/// 《文面:11032310》
#[test]
fn riddle_melody_does_not_damage_without_an_amulet_act() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![RIDDLE_MELODY], 2));
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });

    assert_eq!(g.player(Seat::First).board[0].card, CardId::new(CLUE));
    assert_eq!(g.player(Seat::Second).board[0].life, 5, "no damage");
}

/// 同じターンにアミュレットへ【アクト】を使っていれば、(card:11032310) は3ダメージも与える。
#[test]
fn riddle_melody_damages_after_an_amulet_act() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![RIDDLE_MELODY], 2));
    common::player_mut(&mut g, Seat::First).board = vec![earth_sigil_amulet(600, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Engage { unit: 0 });
    let slot = hand_index(&g, RIDDLE_MELODY);
    step(&mut g, &db, Action::Play { hand: slot });

    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "3 damage after the act"
    );
}

/// 《文面:11033312》
#[test]
fn interrogation_crest_runs_its_options_in_order_and_destroys_itself() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![], 10));
    push_crest(&mut g, Seat::First, INTERROGATION_CREST, None);
    common::player_mut(&mut g, Seat::First).board = vec![
        earth_sigil_amulet(600, 1),
        earth_sigil_amulet(601, 1),
        earth_sigil_amulet(602, 1),
        earth_sigil_amulet(603, 1),
    ];
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::First).ep = 1;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 6, Keywords::NONE, 0)];

    // （1）3ダメージ。
    step(&mut g, &db, Action::Engage { unit: 0 });
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
    // （2）リーダーを2回復。
    step(&mut g, &db, Action::Engage { unit: 1 });
    assert_eq!(g.player(Seat::First).life, 17);
    // （3）EPを1回復して、このクレストを破壊する。
    step(&mut g, &db, Action::Engage { unit: 2 });
    {
        let me = g.player(Seat::First);
        assert_eq!(me.ep, 2, "EP 1 + 1");
        assert!(me.leader_area.crests.is_empty(), "the crest is destroyed");
        assert_eq!(me.cemetery, 0, "a crest does not fill the cemetery");
    }
    // クレストが破壊されたので、4回目のアクトでは能力は働かない。
    step(&mut g, &db, Action::Engage { unit: 3 });
    let me = g.player(Seat::First);
    assert_eq!((me.life, me.ep), (17, 2));
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
}
