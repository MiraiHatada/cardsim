//! 証拠アミュレットの【アクト】と、ロイヤルのカードの能力。

use super::*;
use crate::common;
use crate::common::card_db;

/// 場に置くアミュレット。印を持つカードは印1で置く。
fn amulet(db: &CardDb, id: u32, card: u32) -> Unit {
    let mut u = common::make_unit(id, card, CardKind::Amulet, 0, 0, Keywords::NONE, 0);
    if db.get(CardId::new(card)).sigil_kind().is_some() {
        u.sigils = 1;
    }
    u
}

/// 手札にある `card` の、今の攻撃力と体力。
fn hand_stats(db: &CardDb, game: &Game, card: u32) -> (i32, i32) {
    let h = game
        .player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(card))
        .expect("the card stays in hand");
    let def = db.get(h.card);
    (def.atk + h.state.atk_mod, def.life + h.state.life_mod)
}

/// 手札にある `card` の、今のコスト。無ければ `None`。
fn hand_cost(db: &CardDb, game: &Game, card: u32) -> Option<u8> {
    game.player(Seat::First)
        .hand
        .iter()
        .find(|h| h.card == CardId::new(card))
        .map(|h| h.cost(db.get(h.card)))
}

/// (card:11021110) は、手札にある間に証拠タイプのアミュレットのアクトで二つの値が入れ替わり、その後に攻撃力だけ+1される。
/// 2/1が1回で2/2、2回目で3/2になる。
#[test]
fn newspaper_seller_swaps_in_hand_after_a_clue_is_engaged() {
    let db = card_db();
    let mut game = hand_game(&db, &[NEWSPAPER_SELLER], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];
    assert_eq!(hand_stats(&db, &game, NEWSPAPER_SELLER), (2, 1));

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(hand_stats(&db, &game, NEWSPAPER_SELLER), (2, 2));

    // 1枚目はアクトで証拠が0になって破壊された。
    // 2枚目を場に置き直してアクトする（証拠1のアミュレット2枚を同時に置く盤面は、場に出たときの合算で作れない）。
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 601, CLUE)];
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(hand_stats(&db, &game, NEWSPAPER_SELLER), (3, 2));
}

/// 証拠タイプ以外のアミュレットのアクトでは、(card:11021110) は変わらない。
#[test]
fn newspaper_seller_ignores_a_non_clue_amulet_being_engaged() {
    let db = card_db();
    let mut game = hand_game(&db, &[NEWSPAPER_SELLER], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, TRIAL_TABLET)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();

    assert!(game.player(Seat::First).board[0].engage_used);
    assert_eq!(hand_stats(&db, &game, NEWSPAPER_SELLER), (2, 1));
}

/// (card:11022110) の手札で働く能力。1/4が4/1になり、+1/+0で5/1になる。
#[test]
fn cheeky_designer_swaps_in_hand_after_a_clue_is_engaged() {
    let db = card_db();
    let mut game = hand_game(&db, &[CHEEKY_DESIGNER], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();

    assert_eq!(hand_stats(&db, &game, CHEEKY_DESIGNER), (5, 1));
}

/// (card:11023110) の手札で働く能力。5/1が1/5になり、+1/+0で2/5になる。
#[test]
fn peaceful_dilettante_swaps_in_hand_after_a_clue_is_engaged() {
    let db = card_db();
    let mut game = hand_game(&db, &[PEACEFUL_DILETTANTE], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();

    assert_eq!(hand_stats(&db, &game, PEACEFUL_DILETTANTE), (2, 5));
}

/// (card:11024110) の手札で働く能力。5/6が6/5になり、+1/+0で7/5になる。
#[test]
fn no_life_detective_swaps_in_hand_after_a_clue_is_engaged() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_DETECTIVE], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();

    assert_eq!(hand_stats(&db, &game, NO_LIFE_DETECTIVE), (7, 5));
}

/// (card:11021110) の【エンハンス_4】は、これのコピー1枚を場に出す。
#[test]
fn newspaper_seller_enhance_puts_a_copy_on_the_field() {
    let db = card_db();

    // PP2では本体だけ。
    let mut game = hand_game(&db, &[NEWSPAPER_SELLER], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 1);

    // PP4なら本体とコピー。
    let mut game = hand_game(&db, &[NEWSPAPER_SELLER], 4);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_ne!(board[0].id, board[1].id);
    for u in board {
        assert_eq!(u.card, CardId::new(NEWSPAPER_SELLER));
        assert_eq!((u.atk, u.life), (2, 1));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
}

/// (card:11021110) の【ラストワード】は(card:90001210) を場に出す。
#[test]
fn newspaper_seller_last_words_puts_a_clue_on_the_field() {
    let db = card_db();
    let mut game = attack_game(&db, NEWSPAPER_SELLER, &[3]);

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(CLUE));
    assert_eq!(board[0].kind, CardKind::Amulet);
    assert_eq!(board[0].sigils, 1);
}

/// (card:11021120) の【ファンファーレ】は(card:90021340) を加える。
#[test]
fn jewel_lady_fanfare_adds_a_golden_necklace() {
    let db = card_db();
    let mut game = hand_game(&db, &[JEWEL_LADY], 5);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(hand_ids(&game, Seat::First), vec![GOLDEN_NECKLACE]);
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(JEWEL_LADY));
    assert_eq!((board[0].atk, board[0].life), (3, 3));
}

/// (card:11021120) は、自分がスペルを使うたび、自分のターンに1度だけ相手のフォロワー全員と相手リーダーに2ダメージ。
/// 次の自分のターンにはまた働く。
#[test]
fn jewel_lady_damages_all_enemies_once_per_turn_when_a_spell_is_played() {
    let db = card_db();
    let mut game = hand_game(&db, &[GOLDEN_CUP, GOLDEN_CUP, GOLDEN_CUP], 3);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 600, JEWEL_LADY)];
    set_enemy_lives(&db, &mut game, &[3, 4]);
    let enemy_life = game.player(Seat::Second).life;

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = game.player(Seat::Second);
    assert_eq!(opp.life, enemy_life - 2);
    assert_eq!(opp.board[0].life, 1);
    assert_eq!(opp.board[1].life, 2);

    // 同じターンの2回目のスペルでは働かない。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = game.player(Seat::Second);
    assert_eq!(opp.life, enemy_life - 2);
    assert_eq!(opp.board[0].life, 1);

    // 次の自分のターンにはまた1回だけ働く。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).life, enemy_life - 4);
}

/// (card:11022110) の【ファンファーレ】は、選んだ相手フォロワーにこれの攻撃力のダメージを与え、(card:90001210) を場に出す。
#[test]
fn cheeky_designer_fanfare_damages_the_chosen_enemy_and_puts_a_clue() {
    let db = card_db();
    let mut game = hand_game(&db, &[CHEEKY_DESIGNER], 3);
    set_enemy_lives(&db, &mut game, &[5]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 4);
    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].card, CardId::new(CHEEKY_DESIGNER));
    assert_eq!(board[1].card, CardId::new(CLUE));
}

/// (card:11022110) の【進化時】は(card:11021110) を出す。
#[test]
fn cheeky_designer_evolve_summons_a_newspaper_seller() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[], 0);
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 700, CHEEKY_DESIGNER)];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].card, CardId::new(CHEEKY_DESIGNER));
    assert_eq!((board[0].atk, board[0].life), (3, 6));
    assert_eq!(board[1].card, CardId::new(NEWSPAPER_SELLER));
    assert_eq!((board[1].atk, board[1].life), (2, 1));
    assert!(board[1].keywords.contains(Keywords::RUSH));
}

/// (card:11022120) は、場にアミュレットがあるとき【ファンファーレ】で相手のフォロワー1枚を消滅させる。
/// 8/8の【守護】。
#[test]
fn turncoat_guard_fanfare_banishes_an_enemy_with_an_amulet() {
    let db = card_db();
    let mut game = hand_game(&db, &[TURNCOAT_GUARD], 7);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, TRIAL_TABLET)];
    set_enemy_lives(&db, &mut game, &[4, 4]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.banished.len(), 1);
    assert_eq!(opp.cemetery, 0);
    let guard = &game.player(Seat::First).board[1];
    assert_eq!(guard.card, CardId::new(TURNCOAT_GUARD));
    assert_eq!((guard.atk, guard.life), (8, 8));
    assert!(guard.keywords.contains(Keywords::WARD));
}

/// (card:11022120) は、場にアミュレットが無ければ何も消滅させない。
#[test]
fn turncoat_guard_does_not_banish_without_an_amulet() {
    let db = card_db();
    let mut game = hand_game(&db, &[TURNCOAT_GUARD], 7);
    set_enemy_lives(&db, &mut game, &[4]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    assert_eq!(game.phase, Phase::Main(Seat::First));
    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert!(opp.banished.is_empty());
}

/// (card:11022120) の【超進化時】は、【ファンファーレ】の効果をもう一度働かせる。
#[test]
fn turncoat_guard_super_evolve_banishes_an_enemy() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[TURNCOAT_GUARD], 7);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, TRIAL_TABLET)];
    set_enemy_lives(&db, &mut game, &[4, 4]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    game.step(&db, Action::SuperEvolve { unit: 1 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.banished.len(), 2);
}

/// (card:11023110) の【ファンファーレ】は(card:11021110) 2枚を出し、それをこれの今の攻撃力と体力にする。
/// 手札で入れ替えた後なら2/5になる。
#[test]
fn peaceful_dilettante_fanfare_summons_sellers_with_its_stats() {
    let db = card_db();
    let mut game = hand_game(&db, &[PEACEFUL_DILETTANTE], 8);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(hand_stats(&db, &game, PEACEFUL_DILETTANTE), (2, 5));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 3);
    assert_eq!(board[0].card, CardId::new(PEACEFUL_DILETTANTE));
    assert_eq!((board[0].atk, board[0].life), (2, 5));
    for u in &board[1..] {
        assert_eq!(u.card, CardId::new(NEWSPAPER_SELLER));
        assert_eq!((u.atk, u.life), (2, 5));
        assert_eq!(u.max_life, 5, "the max life follows the set life");
        assert!(u.keywords.contains(Keywords::RUSH));
    }
}

/// (card:11023110) の【進化時】は、他の味方フォロワー全員に【必殺】を付与する。
#[test]
fn peaceful_dilettante_evolve_grants_bane_to_other_followers() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[PEACEFUL_DILETTANTE], 6);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 3);
    assert_eq!(board[0].card, CardId::new(PEACEFUL_DILETTANTE));
    assert!(!board[0].keywords.contains(Keywords::BANE));
    for u in &board[1..] {
        assert_eq!(u.card, CardId::new(NEWSPAPER_SELLER));
        assert!(u.keywords.contains(Keywords::BANE));
    }
}

/// (card:11024110) の【ファンファーレ】は、自身のコピーを場に出し、攻撃力が体力を下回るならコピーに【必殺】、本体に【ドレイン】を与える。
/// 5/6で確かめる。
#[test]
fn no_life_detective_copy_gains_bane_and_it_gains_drain_when_attack_is_lower() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_DETECTIVE], 9);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_ne!(board[0].id, board[1].id);
    for u in board {
        assert_eq!(u.card, CardId::new(NO_LIFE_DETECTIVE));
        assert_eq!((u.atk, u.life), (5, 6));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
    assert!(board[0].keywords.contains(Keywords::DRAIN));
    assert!(!board[0].keywords.contains(Keywords::BANE));
    assert!(board[1].keywords.contains(Keywords::BANE));
    assert!(!board[1].keywords.contains(Keywords::DRAIN));
}

/// (card:11024110) の【ファンファーレ】は、攻撃力が体力を上回るならコピーに【守護】、本体に【疾走】を与える。
/// 手札で入れ替えて7/5にしてから確かめる。
#[test]
fn no_life_detective_copy_gains_ward_and_it_gains_storm_when_attack_is_higher() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_DETECTIVE], 10);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];
    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    assert_eq!(hand_stats(&db, &game, NO_LIFE_DETECTIVE), (7, 5));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    for u in board {
        assert_eq!(u.card, CardId::new(NO_LIFE_DETECTIVE));
        assert_eq!((u.atk, u.life), (7, 5));
    }
    assert!(board[0].keywords.contains(Keywords::STORM));
    assert!(!board[0].keywords.contains(Keywords::WARD));
    assert!(board[1].keywords.contains(Keywords::WARD));
    assert!(!board[1].keywords.contains(Keywords::STORM));
}

/// (card:11024120) の【ファンファーレ】は(card:90021350) を加え、【進化時】は(card:11024122) をカウント2で与える。
#[test]
fn almerize_fanfare_adds_a_coin_and_evolve_gives_the_crest() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[ALMERIZE], 3);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(coins(&game), 1);

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let me = game.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(ALMERIZE_CREST));
    assert_eq!(me.leader_area.crests[0].countdown, Some(2));
}

/// (card:11024120) の【超進化時】は、自分のクレストのカウントを+2する。
#[test]
fn almerize_super_evolve_adds_to_the_crest_countdown() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[ALMERIZE], 3);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let crest = &game.player(Seat::First).leader_area.crests[0];
    assert_eq!(crest.card, CardId::new(ALMERIZE_CREST));
    assert_eq!(
        crest.countdown,
        Some(4),
        "2 from evolve and +2 from super evolve"
    );
}

/// (card:11024122) は自分のターン終了時に、1回目は(card:90021310)、2回目は(card:90021320) を加えてコストを0にする。
#[test]
fn almerize_crest_adds_a_free_sword_then_a_free_cup() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[ALMERIZE], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    assert_eq!(hand_cost(&db, &game, GOLDEN_SWORD), None);
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(hand_cost(&db, &game, GOLDEN_SWORD), Some(0));
    assert_eq!(hand_cost(&db, &game, GOLDEN_CUP), None);

    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(hand_cost(&db, &game, GOLDEN_CUP), Some(0));
}

/// (card:11021310) は(card:90021120) 2枚を出し、進化させ、【バリア】を与える。
/// 2/2が進化して4/4になる。
#[test]
fn charge_command_summons_two_evolved_steel_knights_with_barrier() {
    let db = card_db();
    let mut game = hand_game(&db, &[CHARGE_COMMAND], 7);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    for u in board {
        assert_eq!(u.card, CardId::new(STEEL_KNIGHT));
        assert_eq!((u.atk, u.life), (4, 4));
        assert_eq!(u.evolution, Evolution::Evolved);
        assert!(u.keywords.contains(Keywords::BARRIER));
    }
}

/// (card:11022310) は、そのターンに証拠タイプのアミュレットをアクトしていなければ5ダメージ。
#[test]
fn scene_investigation_deals_five_without_a_clue_act() {
    let db = card_db();
    let mut game = hand_game(&db, &[SCENE_INVESTIGATION], 2);
    set_enemy_lives(&db, &mut game, &[8]);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = game.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].life, 3);
}

/// (card:11022310) は、同じターンに証拠タイプのアミュレットをアクトしていれば10ダメージ。
#[test]
fn scene_investigation_deals_ten_after_a_clue_act() {
    let db = card_db();
    let mut game = hand_game(&db, &[SCENE_INVESTIGATION], 3);
    set_enemy_lives(&db, &mut game, &[8]);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert!(game.player(Seat::Second).board.is_empty());
}

/// (card:11022310) の「このターン中に【アクト】していたなら」は、次のターンには消える。
#[test]
fn scene_investigation_forgets_the_clue_act_on_the_next_turn() {
    let db = card_db();
    let mut game = hand_game(&db, &[SCENE_INVESTIGATION, SCENE_INVESTIGATION], 3);
    set_enemy_lives(&db, &mut game, &[8]);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 3);
}

/// (card:11023310) は、そのターンに証拠タイプのアミュレットをアクトしていなければ(card:90001210) だけを場に出す。
#[test]
fn no_life_question_puts_a_clue_without_a_clue_act() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_QUESTION], 1);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(CLUE));
}

/// (card:11023310) は、同じターンに証拠タイプのアミュレットをアクトしていれば(card:11021110) も場に出す。
#[test]
fn no_life_question_also_puts_a_newspaper_seller_after_a_clue_act() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_QUESTION], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].card, CardId::new(CLUE));
    assert_eq!(board[1].card, CardId::new(NEWSPAPER_SELLER));
    assert_eq!((board[1].atk, board[1].life), (2, 1));
    assert!(board[1].keywords.contains(Keywords::RUSH));
}

/// (card:11023310) の「このターン中に【アクト】していたなら」は、次のターンには消える。
#[test]
fn no_life_question_forgets_the_clue_act_on_the_next_turn() {
    let db = card_db();
    let mut game = hand_game(&db, &[NO_LIFE_QUESTION, NO_LIFE_QUESTION], 2);
    common::player_mut(&mut game, Seat::First).board = vec![amulet(&db, 600, CLUE)];

    game.step(&db, Action::Engage { unit: 0 }).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let board = &game.player(Seat::First).board;
    assert_eq!(board.len(), 1);
    assert_eq!(board[0].card, CardId::new(CLUE));
}
