//! 印刷された常時の書き換えの書き方と、場の印への変換を全リビジョンで検査する。

use cardsim_cards::{card_db, card_db_at, card_id_table, last_serial};
use cardsim_core::effect::Target as EffectTarget;
use cardsim_core::{
    Ability, CardDb, CardDef, CardId, CardKind, Effect, GrantReceiver, GrantShape, Keywords,
    Rewrite, Stacking, Trigger, Until,
};
use cardsim_loadout::Environment;

mod common;

/// 常時の書き換えを写した印。印刷の `keywords` と `Lose` に直接入れてはいけない。
const REWRITE_MARKS: Keywords = Keywords::DOUBLE_ATTACK
    .union(Keywords::TRIPLE_ATTACK)
    .union(Keywords::CANNOT_ATTACK)
    .union(Keywords::INDESTRUCTIBLE)
    .union(Keywords::IGNORE_WARD)
    .union(Keywords::BANISH_ON_LEAVE)
    .union(Keywords::DAMAGE_CAP_3)
    .union(Keywords::CHOICE_LOCK)
    .union(Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW);

/// 違反を `カードID: 内容` の形で返す。
fn violations(db: &CardDb) -> Vec<String> {
    let mut out = Vec::new();
    for def in db.iter() {
        if def.keywords.without(REWRITE_MARKS) != def.keywords {
            out.push(format!("{}: keywords have a rewrite mark", def.id.raw()));
        }
        for &rewrite in &def.rewrites {
            if rewrite.field_keyword().is_err() {
                out.push(format!("{}: {rewrite:?} is not a field mark", def.id.raw()));
            }
            match rewrite {
                Rewrite::Unplayable if def.kind != CardKind::Amulet => {
                    out.push(format!("{}: Unplayable on {:?}", def.id.raw(), def.kind));
                }
                Rewrite::SuppressFollowerFanfare if def.kind != CardKind::Crest => {
                    out.push(format!(
                        "{}: SuppressFollowerFanfare on {:?}",
                        def.id.raw(),
                        def.kind
                    ));
                }
                Rewrite::BanishOnLeave
                    if !matches!(def.kind, CardKind::Follower | CardKind::Amulet) =>
                {
                    out.push(format!("{}: BanishOnLeave on {:?}", def.id.raw(), def.kind));
                }
                Rewrite::ModeCountPlus(_) => {
                    out.push(format!("{}: ModeCountPlus on a printed card", def.id.raw()));
                }
                _ => {}
            }
        }
        for ability in &def.abilities {
            walk_lose(&ability.effect, def.id, &mut out);
        }
    }
    out
}

fn walk_lose(effect: &Effect, id: CardId, out: &mut Vec<String>) {
    if let Effect::Lose(_, keywords) = effect
        && keywords.without(REWRITE_MARKS) != *keywords
    {
        out.push(format!("{}: Lose removes a rewrite mark", id.raw()));
    }
    for inner in effect.nested() {
        walk_lose(inner, id, out);
    }
}

fn test_def(kind: CardKind) -> CardDef {
    CardDef {
        id: CardId::new(1),
        name: "printed rewrite test".to_string(),
        kind,
        cost: 1,
        ..Default::default()
    }
}

fn violations_of(def: CardDef) -> Vec<String> {
    let mut db = CardDb::new();
    db.insert(def);
    violations(&db)
}

/// 現行版と各リビジョンのスクリプトに書き換えの定義の違反がないことを確かめる。
#[test]
fn every_printed_rewrite_fits_the_mapping_table() {
    let current = card_db();
    let bad = violations(&current);
    assert!(bad.is_empty(), "current scripts: {bad:#?}");

    let table = card_id_table();
    let latest = table.latest_card_set();
    let mut loaded = 0;
    for card_set in 1..=latest {
        for revision in 0..=last_serial(cardsim_core::CardSet::new(card_set)) {
            let environment = Environment::new(card_set, revision);
            let db = card_db_at(Some(environment), &table)
                .unwrap_or_else(|error| panic!("environment {card_set}.{revision}: {error}"));
            let bad = violations(&db);
            assert!(
                bad.is_empty(),
                "environment {card_set}.{revision}: {bad:#?}"
            );
            loaded += 1;
        }
    }
    assert!(loaded >= 19, "environment/revision pairs: {loaded}");
}

/// 印刷された `keywords` に書き換えの印を直接書くと検査で落ちる。
#[test]
fn a_printed_rewrite_mark_as_a_keyword_is_reported() {
    for mark in [
        Keywords::DOUBLE_ATTACK,
        Keywords::TRIPLE_ATTACK,
        Keywords::CANNOT_ATTACK,
        Keywords::INDESTRUCTIBLE,
        Keywords::IGNORE_WARD,
        Keywords::BANISH_ON_LEAVE,
        Keywords::DAMAGE_CAP_3,
        Keywords::CHOICE_LOCK,
        Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
    ] {
        let mut def = test_def(CardKind::Follower);
        def.keywords = mark;
        let bad = violations_of(def);
        assert_eq!(bad.len(), 1, "{mark:?}: {bad:?}");
    }
}

/// `Lose` の `Keywords` に書き換えの印があれば報告する。
#[test]
fn a_lose_effect_with_a_rewrite_mark_is_reported() {
    let mut def = test_def(CardKind::Spell);
    def.abilities = vec![Ability::new(
        Trigger::Spell,
        Effect::Lose(EffectTarget::This, Keywords::CANNOT_ATTACK),
    )];
    let bad = violations_of(def);
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("Lose"), "{bad:?}");
}

/// 場の印で表せない値（`AttacksPerTurn(4)`・`DamageCap { at_least: 2, to: 1 }` など）を報告する。
#[test]
fn unrepresentable_printed_rewrites_are_reported() {
    for rewrite in [
        Rewrite::AttacksPerTurn(4),
        Rewrite::DamageCap { at_least: 2, to: 1 },
        Rewrite::DamageTakenPlus(1),
    ] {
        let mut def = test_def(CardKind::Follower);
        def.rewrites = vec![rewrite];
        let bad = violations_of(def);
        assert_eq!(bad.len(), 1, "{rewrite:?}: {bad:?}");
    }
    let mut valid = test_def(CardKind::Follower);
    valid.rewrites = vec![Rewrite::AttacksPerTurn(2)];
    assert!(violations_of(valid).is_empty());
}

/// 対応しない種類のカードに書き換えを書くと検査で落ちる。
#[test]
fn rewrites_in_the_wrong_place_are_reported() {
    let mut wrong = Vec::new();
    for kind in [CardKind::Follower, CardKind::Amulet, CardKind::Spell] {
        let mut def = test_def(kind);
        def.rewrites = vec![Rewrite::SuppressFollowerFanfare];
        if kind != CardKind::Crest {
            wrong.push(def);
        }
    }
    for kind in [CardKind::Spell, CardKind::Crest] {
        let mut def = test_def(kind);
        def.rewrites = vec![Rewrite::BanishOnLeave];
        wrong.push(def);
    }
    for kind in [CardKind::Follower, CardKind::Spell, CardKind::Crest] {
        let mut def = test_def(kind);
        def.rewrites = vec![Rewrite::Unplayable];
        wrong.push(def);
    }
    for def in wrong {
        let kind = def.kind;
        let bad = violations_of(def);
        assert_eq!(bad.len(), 1, "{kind:?}: {bad:?}");
    }

    for (kind, rewrite) in [
        (CardKind::Crest, Rewrite::SuppressFollowerFanfare),
        (CardKind::Follower, Rewrite::BanishOnLeave),
        (CardKind::Amulet, Rewrite::BanishOnLeave),
        (CardKind::Amulet, Rewrite::Unplayable),
    ] {
        let mut def = test_def(kind);
        def.rewrites = vec![rewrite];
        assert!(violations_of(def).is_empty(), "{kind:?} with {rewrite:?}");
    }
}

/// 場の印にならない書き換えと、印で表せない値を区別する。
#[test]
fn non_field_rewrites_are_not_unrepresentable() {
    assert_eq!(Rewrite::Unplayable.field_keyword(), Ok(None));
    assert_eq!(Rewrite::SuppressFollowerFanfare.field_keyword(), Ok(None));
    assert_eq!(Rewrite::ModeCountPlus(1).field_keyword(), Ok(None));
    assert!(Rewrite::AttacksPerTurn(4).field_keyword().is_err());
    assert!(
        Rewrite::DamageCap { at_least: 2, to: 1 }
            .field_keyword()
            .is_err()
    );
}

/// 印刷された書き換えに `ModeCountPlus` があれば検査で報告する。
#[test]
fn a_printed_mode_count_plus_is_reported() {
    let mut def = test_def(CardKind::Follower);
    def.rewrites = vec![Rewrite::ModeCountPlus(1)];
    let bad = violations_of(def);
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("ModeCountPlus"), "{bad:?}");
}

/// 場の印やリーダーの真偽値に写す書き換えは `Once` か `Max` に限る。`Add` は数値に写す。
#[test]
fn field_marks_and_leader_flags_stack_once_or_max() {
    let rewrites = [
        Rewrite::AttacksPerTurn(2),
        Rewrite::AttacksPerTurn(3),
        Rewrite::CannotAttack,
        Rewrite::IgnoreWard,
        Rewrite::IndestructibleByAbilities,
        Rewrite::DamageCap { at_least: 4, to: 3 },
        Rewrite::DamageCap { at_least: 1, to: 0 },
        Rewrite::DamageTakenPlus(1),
        Rewrite::ChoiceLock,
        Rewrite::BanishOnLeave,
        Rewrite::Unplayable,
        Rewrite::SuppressFollowerFanfare,
    ];
    for rewrite in rewrites {
        if matches!(rewrite.field_keyword(), Ok(Some(_))) {
            assert_ne!(
                rewrite.stacking(),
                Stacking::Add,
                "{rewrite:?} is a field mark"
            );
        }
        let shield = Effect::Grant(
            EffectTarget::OwnLeader,
            rewrite.until(Until::OpponentTurnEnd),
        )
        .grant_shape(GrantReceiver::Leader);
        if matches!(
            shield,
            Some(GrantShape::LeaderBarrier | GrantShape::LeaderShield)
        ) {
            assert_ne!(
                rewrite.stacking(),
                Stacking::Add,
                "{rewrite:?} is a leader flag"
            );
        }
        if rewrite.stacking() == Stacking::Add {
            let leader = Effect::Grant(EffectTarget::EnemyLeader, rewrite.into())
                .grant_shape(GrantReceiver::Leader);
            assert!(
                matches!(leader, Some(GrantShape::LeaderDamageTakenPlus(_))),
                "{rewrite:?} must map to a number"
            );
        }
    }
    assert_eq!(Rewrite::DamageTakenPlus(1).stacking(), Stacking::Add);
    assert_eq!(Rewrite::ModeCountPlus(1).stacking(), Stacking::Add);
    assert_eq!(Rewrite::AttacksPerTurn(2).stacking(), Stacking::Max);
    assert_eq!(Rewrite::AttacksPerTurn(3).stacking(), Stacking::Max);
    assert_eq!(Rewrite::CannotAttack.stacking(), Stacking::Once);
    assert_eq!(
        Effect::Grant(EffectTarget::LinkedFaith, Rewrite::ModeCountPlus(1).into())
            .grant_shape(GrantReceiver::Faith),
        Some(GrantShape::FaithRewrites)
    );
}

/// 手札からプレイしたカードの公開情報には、印刷された書き換えから写した印も入る。
#[test]
fn a_printed_field_mark_is_in_the_public_play_entry() {
    use cardsim_core::{Action, Event, LeaveTo, Seat};

    let db = card_db();
    let medusa = CardId::new(10154120);
    let def = db.get(medusa);
    assert_eq!(def.kind, CardKind::Follower);
    assert!(def.rewrites.contains(&Rewrite::AttacksPerTurn(3)));
    let mut g = common::init_game(&db);
    let me = common::player_mut(&mut g, Seat::First);
    me.hand = vec![common::make_hand_card(900, medusa.raw())];
    me.board.clear();
    me.max_pp = 10;
    me.pp = 10;
    let before = g.trace().expect("sealed").len();
    g.step(&db, Action::Play { hand: 0 }).expect("play");
    let trace = g.trace().expect("sealed");
    let played = trace
        .events()
        .skip(before)
        .find_map(|event| match event {
            Event::Leave {
                to: LeaveTo::Played,
                played: Some(played),
                ..
            } => Some(played.clone()),
            _ => None,
        })
        .expect("a play event");
    let entry = played.entry.as_ref().expect("a follower entry");
    assert!(
        entry.keywords.contains(Keywords::TRIPLE_ATTACK),
        "{entry:?}"
    );
    assert_eq!(
        entry,
        &cardsim_core::EntryView::of(&db, &common::make_hand_card(900, medusa.raw()))
    );
}

/// 同じ `CardDb` に登録し直しても書き換えが重ならない。
#[test]
fn registering_twice_does_not_duplicate_printed_rewrites() {
    let mut db = card_db();
    let before: Vec<_> = db
        .iter()
        .map(|def| (def.id, def.rewrites.clone()))
        .collect();
    cardsim_cards::install(&mut db);
    let after: Vec<_> = db
        .iter()
        .map(|def| (def.id, def.rewrites.clone()))
        .collect();
    assert_eq!(before, after);
}
