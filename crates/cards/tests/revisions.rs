//! パッチの表の並び・数・印と、今のカードIDテーブルとスクリプトから戻した旧版のスクリプト。
//! 調整内容を期待値として直接記述し、`revision.rs` の定数からは生成しない。
//! 表の書き間違いはこのファイルで落ちる。
//!
//! 環境のリビジョンが戻すパッチ、版を戻した `CardDb`、形式の語の最新もここで確かめる。
//! 2つの版の間で変わったカードは、偽のパッチの列で確かめる。

use cardsim_cards::{
    CardChange, CardIdTable, ChangedCard, DataStatus, EnvironmentError, PATCH_3_1, PATCH_4_2,
    PATCH_5_2, PATCH_6_0, PATCH_6_1, PATCH_6_2, PATCH_7_1, PATCH_7_2, PATCH_9_0, PATCH_9_1,
    PATCH_10_1, PATCH_11_0, PATCHES, Patch, TableCard, TablePrinting, card_db_at, changed_cards,
    check_current, install_at, last_serial, missing_environments, newest_format, newest_format_at,
    restore_numbers, undo,
};
use cardsim_core::effect::Event;
use cardsim_core::{
    Actor, CardDb, CardDef, CardId, CardKind, CardSet, Class, EvolutionKind, EvolutionMethod,
    Keywords, Tribes, Trigger, TurnSide, Watch,
};
use cardsim_loadout::{Environment, FormatKind, FormatWord};

mod common;

#[test]
fn patch_table_is_ordered_and_counts_its_changes() {
    assert_eq!(PATCHES.len(), 14, "patch count mismatch");
    // 古い順（`undo` が後ろから引き、その順に当てる）
    assert!(
        PATCHES.windows(2).all(|pair| pair[0].id < pair[1].id),
        "PATCHES must be ordered by (environment, sequence)"
    );
    assert!(
        PATCHES.iter().all(|patch| !patch.changes.is_empty()),
        "a patch must change at least one card"
    );
    let changes: usize = PATCHES.iter().map(|patch| patch.changes.len()).sum();
    assert_eq!(changes, 36, "patch change count mismatch");
}

#[test]
fn every_script_change_has_its_old_version() {
    // `script: true` のカードはすべて旧版を書いた。
    // `missing_environments()` が空でないと `install_at` はそのパッチで `MissingEnvironment` に止まる。
    assert_eq!(missing_environments(), Vec::new());
    let scripted_changes = PATCHES
        .iter()
        .flat_map(|patch| patch.changes.iter())
        .filter(|change| change.script)
        .count();
    assert_eq!(scripted_changes, 20, "20 cards need an old version");
}

#[test]
fn a_script_marker_names_a_scripted_card() {
    // `script: true` は「スクリプトのあるカードの能力・性質が変わった」を表す。
    // スクリプトの無いカードに付けると `register_environments` で書く旧版が無く、`MissingEnvironment` を出し続ける。
    // このテストは印の付け忘れ・付け過ぎのうち、機械で捕まえられる側だけを確かめる。
    let scripted = cardsim_cards::scripted();
    for patch in PATCHES {
        for change in patch.changes {
            if change.script {
                assert!(
                    scripted.contains(&change.id),
                    "{}: card {} has no script but is marked with script: true",
                    patch.id,
                    change.id.raw()
                );
            }
        }
    }
}

fn def(db: &CardDb, id: u32) -> &CardDef {
    db.get(CardId::new(id))
}

fn def_mut(db: &mut CardDb, id: u32) -> &mut CardDef {
    db.get_mut(CardId::new(id))
        .expect("the card is in the data")
}

/// 能力の木構造の `Debug` 文字列。呼び出し側が語を数えて比べる。
fn abilities(db: &CardDb, id: u32) -> String {
    format!("{:?}", def(db, id).abilities)
}

/// 能力のトリガー（順に）。
fn triggers(db: &CardDb, id: u32) -> Vec<Trigger> {
    def(db, id)
        .abilities
        .iter()
        .map(|ability| ability.trigger)
        .collect()
}

fn own_turn_end_on_field() -> Trigger {
    Watch::on(Event::TurnEnd(TurnSide::Own)).into()
}

fn golem_enters() -> Trigger {
    Watch::on(Event::Entered)
        .by(Actor::Ally)
        .kind(CardKind::Follower)
        .tribe(Tribes::from_id(12))
        .into()
}

/// `haystack` の中の `needle` の数。
fn count(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

/// 能力が参照するカードID（`Debug` の `CardId(n)` を拾う）。
fn card_ids(debug: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut rest = debug;
    while let Some(start) = rest.find("CardId(") {
        rest = &rest[start + "CardId(".len()..];
        let Some(end) = rest.find(')') else { break };
        if let Ok(id) = rest[..end].parse() {
            ids.push(id);
        }
        rest = &rest[end..];
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// 旧版が参照するカードの集合が調整後の版と同じこと。
/// 調整後の版が参照するカードは `referenced_cards.rs` がすべて登録済みと確かめているので、同じなら旧版の参照も登録済み。
fn assert_same_references(now: &CardDef, old: &CardDef) {
    assert_eq!(
        card_ids(&format!("{:?}", now.abilities)),
        card_ids(&format!("{:?}", old.abilities)),
        "card {}: the old version references a card that the current version does not",
        now.id.raw()
    );
}

/// 旧版が参照するカードがすべて `CardDb` にある。
/// （旧版だけが参照するカードがあれば、`referenced_cards.rs` の対象が増える）。
fn assert_references_registered(db: &CardDb, old: &CardDef) {
    for id in card_ids(&format!("{:?}", old.abilities)) {
        assert!(
            db.contains(CardId::new(id)),
            "card {}: the old version references card {id}, which is not in the card db",
            old.id.raw()
        );
    }
}

/// カードIDテーブルが持つ欄（クラス・カードの種類・タイプ・代替の姿）。旧版は写さない。
fn table_fields(def: &CardDef) -> (Class, CardKind, Tribes, Vec<CardId>) {
    (def.class, def.kind, def.tribes, def.alt_forms.clone())
}

/// 調整後の版の目立つ所（パッチの「変更後」。旧版の登録で変わってはいけない）。
fn assert_today(db: &CardDb) {
    // (card:10413110)：【奥義】(ゲージ10) で進化し、【解放奥義】(15) で3ダメージ
    assert_eq!(count(&abilities(db, 10413110), "GaugeAtLeast(10)"), 1);
    assert_eq!(count(&abilities(db, 10413110), "GaugeAtLeast(15)"), 1);
    // (card:10414110)：【突進】
    assert_eq!(def(db, 10414110).keywords, Keywords::RUSH);
    // (card:10114110)：【進化時】
    assert_eq!(
        triggers(db, 10114110),
        vec![Trigger::Fanfare, Trigger::Evolve]
    );
    // (card:10614120)：信仰の能力は相手リーダーへの1ダメージだけ
    assert_eq!(count(&abilities(db, 10614120), "Damage(EnemyFollowers"), 0);
    assert_eq!(count(&abilities(db, 10614120), "Damage(EnemyLeader"), 1);
    // (card:10423110)：コスト6、【エンハンス_8】
    assert_eq!(def(db, 10423110).cost, 6);
    assert_eq!(def(db, 10423110).enhance, vec![8]);
    // (card:10271120)：コスト1・1/1、【突進】（PATCH(3,1) で追加）
    let cat = def(db, 10271120);
    assert_eq!((cat.cost, cat.atk, cat.life), (1, 1, 1));
    assert_eq!(cat.keywords, Keywords::RUSH);
    // (card:10274110) の【進化時】は(card:90071120) を1枚場に出す。
    assert_eq!(
        triggers(db, 10274110).len(),
        3,
        "fanfare, puppet entrance, evolve"
    );
    assert_eq!(
        count(
            &abilities(db, 10274110),
            "Summon(CardId(90071120), Const(1))"
        ),
        1
    );
    // (card:10632310)：デッキから条件なしで2枚
    assert_eq!(count(&abilities(db, 10632310), "DrawFiltered"), 0);
    assert_eq!(count(&abilities(db, 10632310), "Draw(Const(2))"), 1);
    // (card:10633310)：コスト4、【エンハンス_6】
    assert_eq!(def(db, 10633310).cost, 4);
    assert_eq!(def(db, 10633310).enhance, vec![6]);
    // (card:10664120)：【守護】と自分のターン終了時
    assert_eq!(def(db, 10664120).keywords, Keywords::WARD);
    assert_eq!(
        triggers(db, 10664120),
        vec![Trigger::Fanfare, own_turn_end_on_field()]
    );
    // (card:10972310)：デッキから【必殺】のネメシス・フォロワーを1枚（条件なしの引きは無い）。
    assert_eq!(count(&abilities(db, 10972310), "DrawFiltered"), 1);
    assert_eq!(count(&abilities(db, 10972310), "Draw(Const(1))"), 0);
    // (card:10514110)：【進化時】のコピー6枚、【超進化時】のコスト-1
    let lholesforce = abilities(db, 10514110);
    assert_eq!(count(&lholesforce, "CopyEnemyDeck(6)"), 1, "{lholesforce}");
    assert_eq!(
        count(&lholesforce, "ModifyCost(AddedThisActivation, -1)"),
        1,
        "{lholesforce}"
    );
    assert_eq!(
        triggers(db, 10514110),
        vec![Trigger::Fanfare, Trigger::Evolve, Trigger::SuperEvolve]
    );
    // (card:10533110)：【超進化時】にゴーレム1枚へ【疾走】
    assert_eq!(
        triggers(db, 10533110),
        vec![Trigger::Fanfare, golem_enters(), Trigger::SuperEvolve]
    );
    // (card:10734110)：コスト6
    assert_eq!(def(db, 10734110).cost, 6);
    // (card:10544120)：【進化時】にPP最大値を+1する段が入る
    assert_eq!(count(&abilities(db, 10544120), "RaiseMaxPp(1)"), 1);
    // (card:11043110)：4/4、【進化時】の4ダメージ
    let robber = def(db, 11043110);
    assert_eq!((robber.atk, robber.life), (4, 4));
    assert_eq!(
        count(&abilities(db, 11043110), "Damage(Chosen(0), Const(4))"),
        1
    );
    // (card:10554120)：コスト9
    assert_eq!(def(db, 10554120).cost, 9);
    // (card:10361120)：回復は自分のターン中に1回まで [rule:crest.once-per-own-turn]。
    assert_eq!(count(&abilities(db, 10361120), "OncePerTurn"), 1);
}

#[test]
fn patches_match_the_card_id_table() {
    let mut db = common::card_db();
    // 全パッチの「変更後」＝今のカードIDテーブル。ずれたらパッチ・カード・欄・値が出る。
    install_at(&mut db, &[]).expect("the patch's `after` does not match the card ID table");
}

#[test]
fn numeric_only_patches_restore_their_old_numbers() {
    let db = common::card_db();

    // (card:10533310)：コスト7 → 5（PATCH(6,1)）
    let mut sixth = db.clone();
    install_at(&mut sixth, &[PATCH_6_1]).expect("numeric-only patch");
    assert_eq!(def(&sixth, 10533310).cost, 5);

    // (card:10524110)：コスト9 → 7（PATCH(6,0)）。
    let mut start = db.clone();
    install_at(&mut start, &[PATCH_6_0]).expect("numeric-only patch");
    assert_eq!(def(&start, 10524110).cost, 7);

    // PATCH(7,2) は数値だけのパッチ。
    let mut seventh = db.clone();
    install_at(&mut seventh, &[PATCH_7_2]).expect("numeric-only patch");
    // (card:10554110)：コスト7 → 6
    assert_eq!(def(&seventh, 10554110).cost, 6);
    // (card:10734120)：コスト8・4/8 → 9・6/10
    let piece = def(&seventh, 10734120);
    assert_eq!((piece.cost, piece.atk, piece.life), (9, 6, 10));
    // (card:10271210)：コスト1 → 2
    assert_eq!(def(&seventh, 10271210).cost, 2);
    // (card:10274120)：コスト5 → 6
    assert_eq!(def(&seventh, 10274120).cost, 6);

    // PATCH(9,1) は旧版の要るカードを含むので `install_at` は止まる。数値だけを戻すと：
    let mut ninth = db.clone();
    restore_numbers(&mut ninth, &[PATCH_9_1]).expect("numeric-only patch");
    // (card:10423110)：コスト6 → 7（【エンハンス_8】→_9は旧版のスクリプトで戻す）
    assert_eq!(def(&ninth, 10423110).cost, 7);
    // (card:10921110)：体力2 → 1
    let scout = def(&ninth, 10921110);
    assert_eq!((scout.atk, scout.life), (2, 1));
    // (card:10922110)：4/2 → 3/1
    let gunner = def(&ninth, 10922110);
    assert_eq!((gunner.atk, gunner.life), (3, 1));
    // (card:10633310)：コスト4 → 3（【エンハンス_6】→_5は旧版のスクリプトで戻す）
    assert_eq!(def(&ninth, 10633310).cost, 3);
    // (card:10973310)：コスト3 → 4
    assert_eq!(def(&ninth, 10973310).cost, 4);
    // (card:10974110)：コスト1・1/1 → 2・2/2（【進化時】は旧版のスクリプトで戻す）
    let cutthroat = def(&ninth, 10974110);
    assert_eq!((cutthroat.cost, cutthroat.atk, cutthroat.life), (2, 2, 2));
}

// 旧版のスクリプト（調整後の版から戻したときの姿）。

#[test]
fn the_latest_revision_keeps_today_s_scripts() {
    let mut db = common::card_db();
    // 旧版を登録しても `install`（調整後の版）の `CardDb` は変わらない
    assert_today(&db);
    // 最新のリビジョン（戻すパッチが空）の `CardDb` は `install` の `CardDb` と同じ。
    install_at(&mut db, &[]).expect("the latest revision applies no patch");
    assert_today(&db);
}

#[test]
fn the_registered_old_versions_of_4_2_and_5_2_are_installed() {
    let now = common::card_db();
    let mut old = now.clone();
    // 旧版の揃ったパッチ（PATCH(4,2)・PATCH(5,2)）は戻せる。
    install_at(&mut old, &[PATCH_4_2, PATCH_5_2]).expect("patch with old versions");

    // (card:10413110) の旧版はファンファーレと解放奥義で進化し、相手リーダーへ3ダメージ。
    // 調整後の版は【奥義】(10) で進化し、【解放奥義】(15) で3ダメージ。
    let kutipan = abilities(&old, 10413110);
    assert_eq!(
        count(&kutipan, "GaugeAtLeast(10)"),
        0,
        "the old version has no Skybound Art (10): {kutipan}"
    );
    assert_eq!(count(&kutipan, "GaugeAtLeast(15)"), 1, "{kutipan}");
    assert_eq!(
        count(&kutipan, "EvolveTargets(This, Evolve)"),
        1,
        "{kutipan}"
    );
    assert_eq!(count(&kutipan, "Damage(EnemyLeader"), 1, "{kutipan}");

    // (card:10414110)：【突進】が無い（キーワードもスクリプトが書き込む）。能力は調整後の版から変わらない。
    assert_eq!(def(&old, 10414110).keywords, Keywords::NONE);
    assert_eq!(
        abilities(&old, 10414110),
        abilities(&now, 10414110),
        "the old version differs only in Rush"
    );

    // (card:10114110)：旧版は【超進化時】、調整後の版は【進化時】。(card:90011110) は3枚とも同じカード。
    assert_eq!(
        triggers(&old, 10114110),
        vec![Trigger::Fanfare, Trigger::SuperEvolve]
    );
    assert_eq!(
        count(
            &abilities(&old, 10114110),
            "Summon(CardId(90011110), Const(3))"
        ),
        1
    );

    // 旧版がコピーするのは能力と性質だけ（名前・クラス・カードの種類・タイプ・数値・代替の姿はカードIDテーブルのまま）
    for id in [10413110, 10414110, 10114110] {
        let (before, after) = (def(&now, id), def(&old, id));
        assert_eq!(table_fields(before), table_fields(after), "card {id}");
        assert_eq!(
            (before.cost, before.atk, before.life),
            (after.cost, after.atk, after.life),
            "card {id}: numbers come from the card ID table and the patch"
        );
        assert_same_references(before, after);
    }
}

#[test]
fn patching_6_2_restores_sasanido_and_riantose() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_6_2]).expect("PATCH(6,2) has all old versions");

    // (card:10614120)：信仰の能力が相手のフォロワー全員と相手リーダーへ1ダメージ。
    // （フォロワーとリーダーは同じ段。調整後の版は相手リーダーへの1ダメージだけ。）
    let sasanido = abilities(&old, 10614120);
    assert_eq!(count(&sasanido, "EnemyFollowersAndLeader"), 1, "{sasanido}");
    assert_eq!(count(&sasanido, "Damage(EnemyLeader"), 0, "{sasanido}");
    // 信仰に付与する能力は index 1（ファンファーレの `GrantFaith(1)` が指す所）のまま
    assert_eq!(
        triggers(&old, 10614120),
        vec![
            Trigger::Fanfare,
            Watch::on(Event::Evolved {
                kind: EvolutionKind::Either,
                method: EvolutionMethod::Either,
            })
            .by(Actor::Ally)
            .kind(CardKind::Follower)
            .into(),
        ]
    );
    // 信仰・【ドレイン】・ファンファーレは調整後の版から変わらない。
    let (before, after) = (def(&now, 10614120), def(&old, 10614120));
    assert_eq!(after.keywords, Keywords::DRAIN);
    assert_eq!(before.faith, after.faith);
    assert_eq!(count(&sasanido, "PayFaith"), 1, "{sasanido}");
    assert_eq!(table_fields(before), table_fields(after));
    assert_same_references(before, after);

    // (card:10664120)：旧版は【進化時】。
    // 調整後の版は【守護】と自分のターン終了時。
    // ファンファーレと信仰は調整後の版から変わらない。
    let riantose = def(&old, 10664120);
    assert_eq!(
        triggers(&old, 10664120),
        vec![Trigger::Fanfare, Trigger::Evolve]
    );
    assert_eq!(
        riantose.keywords,
        Keywords::NONE,
        "the old version has no Ward"
    );
    assert_eq!(riantose.faith, def(&now, 10664120).faith);
    let riantose_abilities = abilities(&old, 10664120);
    assert_eq!(
        count(&riantose_abilities, "PayFaith"),
        1,
        "{riantose_abilities}"
    );
    assert_eq!(
        count(&riantose_abilities, "Destroy(Chosen(0))"),
        1,
        "{riantose_abilities}"
    );
    assert_eq!(table_fields(def(&now, 10664120)), table_fields(riantose));
    assert_same_references(def(&now, 10664120), riantose);
    // PATCH(6,2) より後のパッチだけを戻した版（第6弾環境のリビジョン2）では調整後の版のまま
    let mut later = now.clone();
    install_at(&mut later, &[PATCH_9_1, PATCH_9_0, PATCH_7_2, PATCH_7_1])
        .expect("patch with old versions");
    assert_eq!(def(&later, 10664120).keywords, Keywords::WARD);
    assert_eq!(
        triggers(&later, 10664120),
        vec![Trigger::Fanfare, own_turn_end_on_field()]
    );

    // 数値はすべて戻っている（(card:10323310) コスト2 → 1、(card:10164120) コスト7 → 8）
    assert_eq!(def(&old, 10323310).cost, 1);
    assert_eq!(def(&old, 10164120).cost, 8);
}

#[test]
fn patching_3_1_restores_puppet_cat_and_symphonia_heart() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_3_1]).expect("PATCH(3,1) has all old versions");

    // (card:10271120)：コスト2・2/2、【突進】が無い。ファンファーレは調整後の版から変わらない。
    let cat = def(&old, 10271120);
    assert_eq!((cat.cost, cat.atk, cat.life), (2, 2, 2));
    assert_eq!(cat.keywords, Keywords::NONE, "the old version has no Rush");
    assert_eq!(
        abilities(&old, 10271120),
        abilities(&now, 10271120),
        "the old version differs only in Rush and numbers"
    );
    assert_eq!(table_fields(def(&now, 10271120)), table_fields(cat));
    assert_same_references(def(&now, 10271120), cat);

    // (card:10274110)：旧版は【進化時】（(card:90071120) を出す）が無い。
    // 【ファンファーレ】（(card:90074130)）と人形への【守護】は調整後の版から変わらない。
    let zweite = def(&old, 10274110);
    assert_eq!(
        (zweite.cost, zweite.atk, zweite.life),
        (5, 3, 3),
        "the numbers do not change"
    );
    let today = abilities(&now, 10274110);
    let old_zweite = abilities(&old, 10274110);
    assert_eq!(
        count(&today, "Summon(CardId(90071120), Const(1))"),
        1,
        "{today}"
    );
    assert_eq!(
        count(&old_zweite, "Summon(CardId(90071120), Const(1))"),
        0,
        "{old_zweite}"
    );
    assert_eq!(
        count(&old_zweite, "Summon(CardId(90074130), Const(1))"),
        1,
        "card 90074130 is the same: {old_zweite}"
    );
    assert_eq!(
        triggers(&old, 10274110),
        vec![
            Trigger::Fanfare,
            Watch::on(Event::Entered)
                .by(Actor::Ally)
                .kind(CardKind::Follower)
                .tribe(Tribes::PUPPETRY)
                .into(),
        ],
        "only fanfare and puppet entrance: {old_zweite}"
    );
    assert_eq!(table_fields(def(&now, 10274110)), table_fields(zweite));
    assert_references_registered(&now, zweite);
}

#[test]
fn patching_9_0_restores_the_witch_follower_draw() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_9_0]).expect("the old version exists");

    // (card:10632310) の旧版は、デッキからウィッチ・フォロワーを2枚引く。
    let erosion = abilities(&old, 10632310);
    assert_eq!(count(&erosion, "DrawFiltered"), 1, "{erosion}");
    assert_eq!(count(&erosion, "kind: Some(Follower)"), 1, "{erosion}");
    assert_eq!(count(&erosion, "class: Some(Rune)"), 1, "{erosion}");
    // (card:10631110) を選んで破壊する能力は調整後の版から変わらない。
    assert_eq!(count(&erosion, "Destroy(Chosen(0))"), 1, "{erosion}");
    assert_eq!(
        count(&erosion, "AllyFollowerNamed(CardId(10631110))"),
        1,
        "{erosion}"
    );
    // 調整後の版は条件なしの2枚（`assert_today` でも確かめている）
    assert_eq!(count(&abilities(&now, 10632310), "Draw(Const(2))"), 1);
    // PATCH(9,0) より後のパッチだけを戻した版でも、(card:10632310) は調整後の版のまま
    let mut after = now.clone();
    install_at(&mut after, &[PATCH_9_1]).expect("patch with old versions");
    assert_eq!(count(&abilities(&after, 10632310), "DrawFiltered"), 0);
    assert_eq!(
        table_fields(def(&now, 10632310)),
        table_fields(def(&old, 10632310))
    );
    assert_same_references(def(&now, 10632310), def(&old, 10632310));
}

#[test]
fn patching_9_1_restores_tensho_and_exile() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_9_1]).expect("all old versions exist");

    // (card:10633310)：コスト3、【エンハンス_5】
    let tensho = def(&old, 10633310);
    assert_eq!(tensho.cost, 3);
    assert_eq!(tensho.enhance, vec![5]);
    let tensho_abilities = abilities(&old, 10633310);
    assert_eq!(
        count(&tensho_abilities, "Enhanced(5)"),
        1,
        "{tensho_abilities}"
    );
    assert_eq!(
        count(&tensho_abilities, "Enhanced(6)"),
        0,
        "{tensho_abilities}"
    );
    // モードと「それは」（+1/+0、【疾走】）は調整後の版から変わらない。
    assert_eq!(count(&tensho_abilities, "Modes"), 1, "{tensho_abilities}");
    assert_eq!(
        count(&tensho_abilities, "Buff(Summoned, 1, 0)"),
        2,
        "{tensho_abilities}"
    );
    assert_eq!(
        count(&tensho_abilities, "Grant(Summoned,"),
        1,
        "{tensho_abilities}"
    );
    assert_eq!(table_fields(def(&now, 10633310)), table_fields(tensho));
    assert_same_references(def(&now, 10633310), tensho);

    // (card:10972310) の旧版は、デッキから1枚引き、デッキに同じカードがないなら1枚ではなく3枚引く。
    // 引く枚数の置き換えなので、重複の判定は引く前に1度だけ（1枚か3枚）。
    let exile = abilities(&old, 10972310);
    assert_eq!(
        count(&exile, "DrawFiltered"),
        0,
        "the old version is an unconditional draw: {exile}"
    );
    assert_eq!(count(&exile, "Discard(0)"), 1, "{exile}");
    assert_eq!(
        count(&exile, "Draw(If(DeckHighlander, Const(3), Const(1)))"),
        1,
        "{exile}"
    );
    assert_eq!(count(&exile, "DeckHighlander"), 1, "{exile}");
    assert_eq!(
        table_fields(def(&now, 10972310)),
        table_fields(def(&old, 10972310))
    );
    assert_same_references(def(&now, 10972310), def(&old, 10972310));

    // PATCH(9,1) の数値も戻っている（(card:10423110) 6 → 7、【エンハンス_8】→_9）。
    let knight = def(&old, 10423110);
    assert_eq!(knight.cost, 7);
    assert_eq!(knight.enhance, vec![9]);
}

#[test]
fn patching_10_1_restores_the_four_scripts_and_two_costs() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_10_1]).expect("all old versions exist");

    // (card:10514110)：旧版はコピー5枚で、【超進化時】のコストの変更も無い。
    // 【ファンファーレ】は調整後の版と同じ。
    let lholesforce = abilities(&old, 10514110);
    assert_eq!(count(&lholesforce, "CopyEnemyDeck(5)"), 1, "{lholesforce}");
    assert_eq!(
        count(&lholesforce, "AddedThisActivation"),
        0,
        "{lholesforce}"
    );
    assert_eq!(
        triggers(&old, 10514110),
        vec![Trigger::Fanfare, Trigger::Evolve]
    );
    assert_eq!(
        count(&lholesforce, "BuffX(This, Combo, Combo)"),
        1,
        "{lholesforce}"
    );
    assert_same_references(def(&now, 10514110), def(&old, 10514110));

    // (card:10533110)：旧版は【超進化時】が無い。
    assert_eq!(
        triggers(&old, 10533110),
        vec![Trigger::Fanfare, golem_enters()]
    );
    assert_same_references(def(&now, 10533110), def(&old, 10533110));

    // (card:10544120)：旧版はPP最大値を上げない。捨てる段とクレストは調整後の版と同じ。
    let yuube = abilities(&old, 10544120);
    assert_eq!(count(&yuube, "RaiseMaxPp"), 0, "{yuube}");
    assert_eq!(count(&yuube, "Discard(0)"), 1, "{yuube}");
    assert_eq!(count(&yuube, "GainCrest"), 1, "{yuube}");
    assert_same_references(def(&now, 10544120), def(&old, 10544120));

    // (card:11043110)：旧版は3/3で、【進化時】は3ダメージ。
    let robber = def(&old, 11043110);
    assert_eq!((robber.cost, robber.atk, robber.life), (4, 3, 3));
    assert_eq!(
        count(&abilities(&old, 11043110), "Damage(Chosen(0), Const(3))"),
        1
    );
    // 【ファンファーレ】は調整後の版と同じ（数値だけのパッチではないので、旧版も持つ）。
    let robber_abilities = abilities(&old, 11043110);
    assert_eq!(
        count(&robber_abilities, "DiscardRandomHandMatching"),
        1,
        "{robber_abilities}"
    );
    assert_same_references(def(&now, 11043110), robber);

    // 数値だけの2枚も戻る（(card:10554120) 9 → 10、(card:10734110) 6 → 7）。
    assert_eq!(def(&old, 10554120).cost, 10);
    assert_eq!(def(&old, 10734110).cost, 7);
}

#[test]
fn patching_11_0_restores_the_heal_on_every_buff() {
    let now = common::card_db();
    let mut old = now.clone();
    install_at(&mut old, &[PATCH_11_0]).expect("the old version exists");

    // (card:10361120)：旧版は回復にターンごとの上限が無い。
    let member = abilities(&old, 10361120);
    assert_eq!(count(&member, "OncePerTurn"), 0, "{member}");
    assert_eq!(count(&member, "Heal(OwnLeader, Const(1))"), 1, "{member}");
    assert_eq!(def(&old, 10361120).keywords, Keywords::WARD);
    assert_eq!(
        table_fields(def(&now, 10361120)),
        table_fields(def(&old, 10361120))
    );
    assert_same_references(def(&now, 10361120), def(&old, 10361120));

    // 巻き戻すパッチが無ければ最新版のスクリプトを使う。
    let mut latest = now.clone();
    install_at(&mut latest, &[]).expect("the latest revision keeps today's scripts");
    assert_today(&latest);
}

#[test]
fn the_sixth_environment_last_revision_restores_its_cards() {
    let now = common::card_db();
    let mut old = now.clone();
    // 第6弾環境のリビジョン2に戻すため、検査対象のカードを変更したパッチだけを新しい順に戻す。
    install_at(&mut old, &[PATCH_9_1, PATCH_9_0, PATCH_7_2, PATCH_7_1])
        .expect("the old versions of the sixth environment revision 2 exist");

    // (card:10633310)：コスト3、【エンハンス_5】
    let tensho = def(&old, 10633310);
    assert_eq!(tensho.cost, 3);
    assert_eq!(tensho.enhance, vec![5]);
    // (card:10632310)：デッキからウィッチ・フォロワー2枚
    assert_eq!(count(&abilities(&old, 10632310), "DrawFiltered"), 1);
    // (card:10423110)：コスト7、【エンハンス_9】
    let knight = def(&old, 10423110);
    assert_eq!(knight.cost, 7);
    assert_eq!(knight.enhance, vec![9]);
    // (card:10664120)：このリビジョンはPATCH(6,2) を戻さないので調整後の版のまま。
    assert_eq!(def(&old, 10664120).keywords, Keywords::WARD);
    assert_eq!(
        triggers(&old, 10664120),
        vec![Trigger::Fanfare, own_turn_end_on_field()]
    );

    // 数値だけのパッチのカードも戻っている（(card:10921110) 2/2 → 2/1、(card:10922110) 4/2 → 3/1）
    let scout = def(&old, 10921110);
    assert_eq!((scout.atk, scout.life), (2, 1));
    let gunner = def(&old, 10922110);
    assert_eq!((gunner.atk, gunner.life), (3, 1));
}

#[test]
fn every_old_version_keeps_the_table_fields_and_names_registered_cards() {
    let now = common::card_db();
    // `script: true` のカードを1枚ずつ戻す。
    // 旧版がコピーするのは能力と性質だけなので、名前・クラス・カードの種類・タイプ・代替の姿はカードIDテーブルのまま。
    // 旧版が参照するカードは調整後の版と違ってよいが（(card:10274110) は旧版に【進化時】が無い）、すべて `CardDb` にあること。
    let mut checked = 0;
    for patch in PATCHES {
        for change in patch.changes {
            if !change.script {
                continue;
            }
            let mut old = now.clone();
            install_at(&mut old, &[patch.id])
                .unwrap_or_else(|error| panic!("card {}: {error}", change.id));
            let (before, after) = (def(&now, change.id.raw()), def(&old, change.id.raw()));
            assert_eq!(
                table_fields(before),
                table_fields(after),
                "card {}",
                change.id
            );
            // 数値を変えるのはパッチの数値の欄だけ（旧版のコピーは数値を持たない）
            if change.cost.is_none() {
                assert_eq!(before.cost, after.cost, "card {} cost", change.id);
            }
            if change.atk.is_none() {
                assert_eq!(before.atk, after.atk, "card {} attack", change.id);
            }
            if change.life.is_none() {
                assert_eq!(before.life, after.life, "card {} life", change.id);
            }
            assert_references_registered(&now, after);
            checked += 1;
        }
    }
    assert_eq!(checked, 20, "`script: true` card count");
}

#[test]
fn a_broken_chain_is_reported_as_stale() {
    let mut db = common::card_db();
    // カードIDテーブルの1枚の数値を1つずらす（表の書き間違いやエラッタの模擬）。
    def_mut(&mut db, 10533310).cost = 6;
    let error = check_current(&db).expect_err("stale data must be rejected");
    assert_eq!(
        error,
        EnvironmentError::Stale {
            patch: PATCH_6_1,
            id: CardId::new(10533310),
            field: "cost",
            expected: "7".to_string(),
            found: "6".to_string(),
        }
    );
    let message = error.to_string();
    assert!(message.contains("PATCH(6,1)"), "{message}");
    assert!(message.contains("10533310"), "{message}");
    // ずれたままでは戻せない（古い版を黙って作らない）
    assert!(install_at(&mut db, &[PATCH_6_1]).is_err());
}

#[test]
fn unknown_and_repeated_patches_are_refused() {
    let mut db = common::card_db();
    let unknown = Environment::new(8, 0);
    assert_eq!(
        install_at(&mut db, &[unknown]).expect_err("unknown patches must be rejected"),
        EnvironmentError::BadRequest {
            patch: unknown,
            reason: "unknown patch id",
        }
    );
    assert_eq!(
        install_at(&mut db, &[PATCH_6_1, PATCH_6_1])
            .expect_err("a repeated patch hides a broken chain"),
        EnvironmentError::BadRequest {
            patch: PATCH_6_1,
            reason: "the same patch appears twice",
        }
    );
}

#[test]
fn sixth_environment_revisions_undo_the_right_patches() {
    // 第6弾環境の開始時点に戻すには8パッチ・25枚、リビジョン2に戻すには6パッチ・20枚を巻き戻す。
    let start = undo(Environment::new(6, 0));
    assert_eq!(start.len(), 8);
    assert_eq!(patches_with_cards(&start), 25);
    let last = undo(Environment::new(6, 2));
    assert_eq!(last.len(), 6);
    assert_eq!(patches_with_cards(&last), 20);
    // 新しい順（`install_at` がそのまま当てる順）
    assert_eq!(start[0], PATCH_11_0);
    assert_eq!(start[7], PATCH_6_1);
    // 最新のリビジョンより後にパッチは無い。
    assert!(undo(Environment::new(11, 0)).is_empty());
    // 第10弾環境のリビジョン1は、第11弾環境の調整だけを巻き戻す。
    assert_eq!(undo(PATCH_10_1), vec![PATCH_11_0]);
}

/// `patches` のパッチが変えるカードの数。
fn patches_with_cards(patches: &[Environment]) -> usize {
    PATCHES
        .iter()
        .filter(|patch| patches.contains(&patch.id))
        .map(|patch| patch.changes.len())
        .sum()
}

/// 2つのパッチで2回コストの変わるカード。4→3→2。
const TWICE: CardId = CardId::new(101);
/// 攻撃力が2→3→2と戻るカード。
const REVERTED: CardId = CardId::new(102);
/// 能力だけが変わるカード。
const SCRIPT: CardId = CardId::new(103);
/// 前の環境のパッチだけで体力の変わるカード。
const EARLIER: CardId = CardId::new(104);
/// デッキに枚数0で書いた想定の、入力に無いカード。
const ABSENT: CardId = CardId::new(105);
/// デッキに書いていない、パッチだけにあるカード。
const ELSEWHERE: CardId = CardId::new(106);

static CHANGED_TABLE: &[Patch] = &[
    Patch {
        id: Environment::new(9, 1),
        applied_on: "2000-01-01",
        data: DataStatus::Current,
        changes: &[
            CardChange::new(TWICE).cost(4, 3),
            CardChange::new(REVERTED).atk(2, 3),
            CardChange::new(SCRIPT).script_changed(),
            CardChange::new(EARLIER).life(1, 2),
            CardChange::new(ABSENT).cost(1, 2),
            CardChange::new(ELSEWHERE).life(3, 4),
        ],
    },
    Patch {
        id: Environment::new(10, 1),
        applied_on: "2000-02-01",
        data: DataStatus::Current,
        changes: &[
            CardChange::new(TWICE).cost(3, 2),
            CardChange::new(REVERTED).atk(3, 2),
        ],
    },
];

/// `TWICE`・`REVERTED`・`SCRIPT`・`EARLIER` のカードの並び（枚数の分だけ続ける）。
/// 枚数0の `ABSENT` は呼び手が落とす（`DeckList::expand`）ので、ここには入れない。
/// `ELSEWHERE` はパッチだけにあり、入力に無い。
fn deck() -> Vec<CardId> {
    vec![
        TWICE, TWICE, TWICE, REVERTED, REVERTED, REVERTED, SCRIPT, EARLIER, EARLIER,
    ]
}

/// カードIDテーブルに無いIDも、そのIDのままパッチと照らす。
fn table() -> CardIdTable {
    CardIdTable::default()
}

#[test]
fn a_card_changed_between_the_two_environments_keeps_the_before_and_after_of_each_field() {
    let found = changed_cards(
        &deck(),
        Environment::new(9, 0),
        Environment::new(10, 1),
        &table(),
        CHANGED_TABLE,
    );
    let ids: Vec<CardId> = found.iter().map(|card| card.id).collect();
    // 戻した `REVERTED` は出ない。
    assert_eq!(ids, [TWICE, SCRIPT, EARLIER]);
    // 入力に無いカード（枚数0の `ABSENT` と、パッチだけにある `ELSEWHERE`）は返さない。
    assert!(!ids.contains(&ABSENT) && !ids.contains(&ELSEWHERE));
    assert_eq!(
        found[0],
        ChangedCard {
            id: TWICE,
            cost: Some((4, 2)),
            atk: None,
            life: None,
            script: false,
        },
        "two changes in the range read as the oldest before and the newest after"
    );
    assert_eq!(
        found[1],
        ChangedCard {
            id: SCRIPT,
            cost: None,
            atk: None,
            life: None,
            script: true,
        }
    );
    assert_eq!(
        found[2],
        ChangedCard {
            id: EARLIER,
            cost: None,
            atk: None,
            life: Some((1, 2)),
            script: false,
        }
    );
}

#[test]
fn going_back_keeps_the_same_before_and_after_reading() {
    let forward = changed_cards(
        &deck(),
        Environment::new(9, 0),
        Environment::new(10, 1),
        &table(),
        CHANGED_TABLE,
    );
    let backward = changed_cards(
        &deck(),
        Environment::new(10, 1),
        Environment::new(9, 0),
        &table(),
        CHANGED_TABLE,
    );
    let ids = |cards: &[ChangedCard]| cards.iter().map(|card| card.id).collect::<Vec<_>>();
    assert_eq!(ids(&backward), ids(&forward));
    let twice = backward
        .iter()
        .find(|card| card.id == TWICE)
        .expect("twice");
    assert_eq!(twice.cost, Some((2, 4)));
    let earlier = backward
        .iter()
        .find(|card| card.id == EARLIER)
        .expect("earlier");
    assert_eq!(earlier.life, Some((2, 1)));
    let script = backward
        .iter()
        .find(|card| card.id == SCRIPT)
        .expect("script");
    assert!(script.script);
}

#[test]
fn the_same_environment_has_no_changed_cards() {
    let at = Environment::new(10, 1);
    assert_eq!(
        changed_cards(&deck(), at, at, &table(), CHANGED_TABLE),
        Vec::new()
    );
}

/// 印刷IDのカードは、カード定義のIDで1回だけ返す。
#[test]
fn a_printing_is_reported_as_its_definition_once() {
    const PRINTING: u32 = 1101;
    let table = CardIdTable::from_parts(
        [TableCard {
            def: CardDef {
                id: TWICE,
                name: "試験の調整カード".to_string(),
                class: Class::Neutral,
                kind: CardKind::Follower,
                cost: 2,
                atk: 1,
                life: 1,
                ..CardDef::default()
            },
            is_token: false,
        }],
        [
            TablePrinting {
                id: TWICE.raw(),
                card: TWICE,
                card_set_id: 10010,
            },
            TablePrinting {
                id: PRINTING,
                card: TWICE,
                card_set_id: 10010,
            },
        ],
    )
    .expect("the table is valid");
    let ids = [TWICE, CardId::new(PRINTING), CardId::new(PRINTING)];
    let found = changed_cards(
        &ids,
        Environment::new(9, 0),
        Environment::new(10, 1),
        &table,
        CHANGED_TABLE,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, TWICE);
    assert_eq!(found[0].cost, Some((4, 2)));
}

/// 2つのリビジョンの間のパッチだけを読む。範囲が空なら何も出ない。
#[test]
fn the_range_of_the_patches_decides_the_changes() {
    // 9.0→9.1の範囲は9.1のパッチだけ。
    let first = changed_cards(
        &deck(),
        Environment::new(9, 0),
        Environment::new(9, 1),
        &table(),
        CHANGED_TABLE,
    );
    let ids: Vec<CardId> = first.iter().map(|card| card.id).collect();
    assert_eq!(ids, [TWICE, REVERTED, SCRIPT, EARLIER]);
    let twice = first.iter().find(|card| card.id == TWICE).expect("twice");
    assert_eq!(
        twice.cost,
        Some((4, 3)),
        "only the first change is in range"
    );
    // 10.1→10.1は空。
    assert_eq!(
        changed_cards(
            &deck(),
            Environment::new(10, 1),
            Environment::new(10, 1),
            &table(),
            CHANGED_TABLE
        ),
        Vec::new()
    );
}

#[test]
fn the_sixth_environment_last_revision_loads_its_cards() {
    let table = cardsim_cards::card_id_table();
    // 第6弾環境のリビジョン2を読み込む。
    // 旧版のスクリプトが無ければ `MissingEnvironment` で止まる。
    let db = card_db_at(Some(Environment::new(6, 2)), &table).expect("environment 6 revision 2");
    // (card:10633310)：コスト3、【エンハンス_5】（取得データは4、【エンハンス_6】）
    let tensho = db.get(CardId::new(10633310));
    assert_eq!(tensho.cost, 3);
    assert_eq!(tensho.enhance, vec![5]);
    // (card:10632310)：引くカードをウィッチ・フォロワーに限定する旧版の条件を確認する。
    let erosion = db.get(CardId::new(10632310));
    assert!(
        format!("{:?}", erosion.abilities).contains("DrawFiltered"),
        "the old version draws with a condition"
    );
    // (card:10664120)：指定リビジョンに含まれるPATCH(6,2)は巻き戻さない。
    let riantose = db.get(CardId::new(10664120));
    assert_eq!(riantose.keywords, Keywords::WARD);
}

#[test]
fn every_environment_and_revision_loads() {
    let table = cardsim_cards::card_id_table();
    // カードIDテーブルにある環境（第1弾〜最新）のどのリビジョンでも `card_db_at` が通る。
    // 旧版の要る変更に旧版が無ければ `MissingEnvironment` で落ちる。
    let latest = table.latest_card_set();
    let mut loaded = 0;
    for card_set in 1..=latest {
        for revision in 0..=last_serial(CardSet::new(card_set)) {
            let at = Environment::new(card_set, revision);
            card_db_at(Some(at), &table)
                .unwrap_or_else(|error| panic!("environment {card_set}.{revision}: {error}"));
            loaded += 1;
        }
    }
    // 第1〜11弾環境で既知のリビジョンの総数を下限とする。
    assert!(loaded >= 20, "environment/revision pairs: {loaded}");
}

#[test]
fn revisions_that_do_not_exist_are_refused() {
    let table = cardsim_cards::card_id_table();
    // 第6弾環境のリビジョンは0〜2。
    let error = card_db_at(Some(Environment::new(6, 3)), &table)
        .expect_err("a revision that does not exist");
    assert!(error.to_string().contains("0..=2"), "{error}");
    // 第12弾はカードIDテーブルに無い。最寄りに丸めない。
    let error = card_db_at(Some(Environment::new(12, 0)), &table)
        .expect_err("an environment not in the card ID table");
    assert!(error.to_string().contains("environment 12"), "{error}");
    // 第0弾環境は無い
    assert!(card_db_at(Some(Environment::new(0, 0)), &table).is_err());
}

#[test]
fn an_undecided_format_word_takes_the_newest_environment_and_the_newest_limits() {
    let table = cardsim_cards::card_id_table();
    // 期待値は `latest_card_set` から求めず、第11弾環境のリビジョン0を指定する。
    let newest = Environment::new(11, 0);
    assert_eq!(cardsim_cards::newest_environment(&table), newest);
    for word in [
        FormatWord::Rotation,
        FormatWord::Unlimited,
        FormatWord::Infinity,
    ] {
        let format = newest_format(word, &table);
        assert_eq!(format.environment, newest, "{word:?}");
    }
    let unlimited = newest_format(FormatWord::Unlimited, &table);
    assert_eq!(
        unlimited.limits(),
        Some(cardsim_cards::newest_serial(cardsim_cards::LIMITS))
    );
    // リビジョンを指定して作る形式は、そのリビジョンをそのまま持つ。
    let at = newest_format_at(FormatWord::Infinity, Environment::new(6, 2));
    assert_eq!(at.environment, Environment::new(6, 2));
    assert_eq!(at.kind, FormatKind::Infinity);
}

#[test]
fn the_empty_limits_list_is_still_empty_after_a_list_exists() {
    // 連番0は一覧が1つも出ていない時点を指すので、一覧が出た後でも空。
    static LATER: &[cardsim_cards::Limit] = &[cardsim_cards::Limit {
        id: cardsim_loadout::LimitId::new(1),
        applied_on: "2000-01-01",
        caps: &[(CardId::new(101), 0)],
    }];
    assert_eq!(
        cardsim_cards::caps(LATER, cardsim_loadout::LimitId::new(0)),
        Some(&[] as &[(CardId, u8)])
    );
    assert_eq!(
        cardsim_cards::caps(LATER, cardsim_loadout::LimitId::new(1)),
        Some(LATER[0].caps)
    );
    assert_eq!(
        cardsim_cards::caps(LATER, cardsim_loadout::LimitId::new(2)),
        None
    );
}
