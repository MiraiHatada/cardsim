//! キーワード：付与・喪失・印刷されたキーワード。

use super::*;
use crate::common;

// スタッツ・クラス・タイプはカードIDテーブルから、能力も印刷された性質もスクリプトが持つ。
// (card:10631110) は能力が無いので `r.card` に【突進】だけを書く。
#[test]
fn celestial_hand_has_no_scripted_effect() {
    let db = common::card_db();
    let def = db.get(CardId::new(CELESTIAL_HAND));
    assert!(def.abilities.is_empty(), "no scripted abilities");
    assert!(
        def.keywords.contains(Keywords::RUSH),
        "the script writes the printed rush"
    );
}

/// 《文面:10134110》
/// 選んだ式神が【疾走】を持つ。
#[test]
fn quon_super_evolve_grants_storm_to_a_shikigami() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![QUON], 7, 10));
    step(&mut g, &db, Action::Play { hand: 0 }); // 【エンハンス_10】には届かないので【ファンファーレ】だけが働く
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(1)));
    assert!(
        g.player(Seat::First).board[1]
            .keywords
            .contains(Keywords::STORM),
        "the chosen shikigami has storm"
    );
}

// (card:10433110)：ファンファーレで能力を失わせて3ダメージ、超進化でクレストを得る。
#[test]
fn elmott_silences_and_damages_and_grants_the_crest() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ELMOTT], 3, 7));
    let opp = common::player_mut(&mut g, Seat::Second);
    let mut target = unit(501, QUICKBLADER, 2, 5, Keywords::NONE, 0);
    target.keywords = Keywords::BANE | Keywords::WARD;
    opp.board.push(target);

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 2);
    assert_eq!(
        opp.board[0].keywords,
        Keywords::NONE,
        "the abilities are gone"
    );

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.leader_area.crests.len(), 1);
    assert_eq!(me.leader_area.crests[0].card, CardId::new(ELMOTT_CREST));
}

// 《文面:90034350》
// 自分のフォロワー1枚に2回攻撃を許す。
#[test]
fn great_return_grants_double_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![GREAT_RETURN], 1, 7));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(501, QUICKBLADER, 1, 1, Keywords::NONE, 0)];

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Ally(0)));

    let me = g.player(Seat::First);
    assert!(me.board[0].keywords.contains(Keywords::DOUBLE_ATTACK));
}
