//! カードのスクリプト：実装したカードが行う処理と、もとから印刷されている性質。
//!
//! 不変条件はこの crate の `README.md` が持つ。
//!
//! 能力は `cardsim_core::effect` の `Ability` で表す。
//! 印刷された性質のうち、公式のキーワードは `Keywords`、常時の書き換えは `Rewrite` で表す。
//!
//! クラスごとのファイルが1つの関数でカードを登録する。
//! 各スクリプトの上に `《文面:カードID》` の印を置く。
//! 開発版では印の後に公式の文面が続き、スクリプトと読み比べられる。
//! 公開版には印だけが残る。
//!
//! `revision` はカードの調整（パッチ）の履歴を持つ。
//! [`install_at`] が今のデータから調整を戻して古い版にする。
//! [`card_db_as_fetched`] は、取得したデータにまだ反映されていない調整だけを戻す。
//! 調整の前の能力と印刷された性質は同じクラスファイルの `register_environments`（`Registry::environment`）に書き、`environments` が集める。
//!
//! `version` は弾ごとのリビジョン・その版で使えるカード・その版の `CardDb`・2つの版の間の違いを答える。

#![no_std]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

mod abyss;
mod card_id_table;
mod crest_id_table;
mod dragon;
mod forest;
mod haven;
mod limits;
mod neutral;
mod portal;
mod revision;
mod rune;
mod sword;
mod text_fingerprints;
mod tokens;
mod version;

use cardsim_core::effect::FaithGain;
use cardsim_core::{Ability, CardDb, CardDef, CardId, Keywords, Rewrite};
use revision::EnvironmentStore;

pub use card_id_table::{
    CardIdTable, TableCard, TablePrinting, card_db, card_id_table, class_from_number, class_number,
    kind_from_number, kind_number, tribe_bits, tribes_from_bits,
};
pub use crest_id_table::{
    CREST_ART_HEIGHT, CREST_ART_WIDTH, CrestCrop, CrestIdTable, crest_id_table,
};
pub use limits::{LIMITS, Limit, caps, newest_serial};
pub use neutral::{apocalypse_deck, mazelbane_deck};
pub use revision::{
    BeforeText, CardChange, DataStatus, EnvironmentError, GapMatch, NumberField, OpenNumbers,
    OpenText, PATCH_3_1, PATCH_4_1, PATCH_4_2, PATCH_5_1, PATCH_5_2, PATCH_6_0, PATCH_6_1,
    PATCH_6_2, PATCH_7_1, PATCH_7_2, PATCH_9_0, PATCH_9_1, PATCH_10_1, PATCH_11_0, PATCHES, Patch,
    card_db_as_fetched, card_db_as_fetched_with, check_current, install_at, missing_environments,
    open_numbers, open_text, restore_numbers,
};
pub use text_fingerprints::{TextFingerprints, text_fingerprints};
pub use tokens::{ABOMINATION, KNIGHT, NACHT_SOLDIER, STEEL_KNIGHT, WINGED_DRAGON};
pub use version::{
    ChangedCard, DbError, card_db_at, changed_cards, check_environment, last_serial, legal_cards,
    legal_cards_in, legal_cards_unlimited, newest_environment, newest_format, newest_format_at,
    undo,
};

/// スクリプトのあるカードの能力を `db` に足す。`db` に無いカードは飛ばす。
pub fn install(db: &mut CardDb) {
    sword::install(db);
    dragon::install(db);
    forest::install(db);
    neutral::install(db);
    portal::install(db);
    haven::install(db);
    abyss::install(db);
    rune::install(db);
}

/// スクリプトのあるカードの id（`vanilla` で登録したカードも含む）。
pub fn scripted() -> Vec<CardId> {
    let mut db = Recorder::default();
    sword::register(&mut db);
    dragon::register(&mut db);
    forest::register(&mut db);
    neutral::register(&mut db);
    portal::register(&mut db);
    haven::register(&mut db);
    abyss::register(&mut db);
    rune::register(&mut db);
    db.ids
}

/// 能力か印刷された性質が変わったカードの古い版（`install` が入れる前の版）。
/// クラスごとのファイルの `register_environments`。
/// 呼ぶのは [`install_at`] と [`missing_environments`] だけ。
///
/// 調整の無いクラスは `register_environments` を持たない（カードと一緒に足す）。
pub(crate) fn environments() -> EnvironmentStore {
    let mut store = EnvironmentStore::default();
    // メアの猫みたいなコスト変更だけのリビジョンは効果（印刷性質）変更を含まないためここにはない。
    sword::register_environments(&mut store);
    neutral::register_environments(&mut store);
    forest::register_environments(&mut store);
    dragon::register_environments(&mut store);
    portal::register_environments(&mut store);
    haven::register_environments(&mut store);
    rune::register_environments(&mut store);
    store
}

/// スクリプトの登録を受け取る側。
/// クラスごとの登録の関数は1つで、受け取る側を替えて使い回す。
/// `CardDb` は今の版の能力と性質を書き込み、`Recorder` はスクリプトのあるカードIDを集め、古い版の登録簿（[`environments`]）は古い版だけを書き込む。
pub(crate) trait Registry {
    /// カードの【エンハンス】の値と能力を書き込む。
    /// 印刷された性質は戻り値の `Props` で書き込む。
    /// 例えば `r.script(id, &[], abilities).keywords(Keywords::STORM);`。
    fn script(&mut self, id: u32, enhance: &[u8], abilities: Vec<Ability>) -> Props<'_>;

    /// `id` が `patch` より前に持っていた能力と印刷された性質。
    /// [`install_at`] がそのパッチを戻すときに使う。
    /// 引数は [`Registry::script`] の引数にパッチを足したもの。
    /// キーワードとほかの印刷された性質もすべて書き込む。
    /// 古い版は差分でなくカード全体（性質が無かったカードは `CardDef::default()`）。
    ///
    /// 書き込むのは古い版の登録簿（[`environments`]）だけ。
    /// `CardDb` と `Recorder` は今の版だけを持つので、既定の実装は何もしない。
    fn environment(
        &mut self,
        _environment: cardsim_loadout::Environment,
        _id: u32,
        _enhance: &[u8],
        _abilities: Vec<Ability>,
    ) -> Props<'_> {
        Props::none()
    }

    /// 印刷された性質だけのカード（能力なし）：性質はハンドルで書き込む。
    fn card(&mut self, id: u32) -> Props<'_> {
        self.script(id, &[], vec![])
    }

    /// 数値だけのカード：能力も印刷された性質も無い。
    /// スクリプトの無いカードと区別するため、`script` と別の名前にしてある。
    fn vanilla(&mut self, id: u32) {
        self.script(id, &[], vec![]);
    }
}

/// スクリプトを登録したカードに、印刷された性質を書き込むハンドル。
/// 書き込まなかった性質はカードに無い（データの文面からは読まない）。
/// 開発側の比較のテストが全スクリプトの値を公式の文面と突き合わせる。
pub(crate) struct Props<'a> {
    /// 書き込み先。`None` なら書き込んだ性質を捨てる。
    def: Option<&'a mut CardDef>,
}

impl<'a> Props<'a> {
    /// 書き込み先の無いハンドル。
    /// id を集めるだけの `Recorder`、今の版を受け取らない古い版の登録簿の `script`、`CardDb` に無いカードが返す。
    pub(crate) fn none() -> Self {
        Self { def: None }
    }

    /// `def` に性質を書き込むハンドル。
    pub(crate) fn write(def: &'a mut CardDef) -> Self {
        Self { def: Some(def) }
    }

    /// カードに印刷されたキーワード（【守護】【疾走】【突進】など）。
    /// 効果で付与するキーワードは能力の側に `Effect::Grant` などで書く。
    /// 攻撃回数などの常時の書き換えは `rewrite` で書く。
    pub(crate) fn keywords(mut self, keywords: Keywords) -> Self {
        if let Some(def) = self.def.as_deref_mut() {
            def.keywords = keywords;
        }
        self
    }

    /// カードに印刷された常時の書き換えを文面の順に追加する。
    pub(crate) fn rewrite(mut self, rewrite: Rewrite) -> Self {
        if let Some(def) = self.def.as_deref_mut() {
            def.rewrites.push(rewrite);
        }
        self
    }

    /// 【カウントダウン_n】：アミュレット（クレストも）が場に出るときのカウント。
    pub(crate) fn countdown(mut self, count: u8) -> Self {
        if let Some(def) = self.def.as_deref_mut() {
            def.countdown = Some(count);
        }
        self
    }

    /// 【スペルブースト時】：カードの文面がスペルブーストの能力を持つ。
    pub(crate) fn spellboost(mut self) -> Self {
        if let Some(def) = self.def.as_deref_mut() {
            def.has_spellboost = true;
        }
        self
    }

    /// 【信仰】：値は `start` から始まり、`gain` の誘発で1ずつ上がる。
    /// どのカードがこの信仰に紐づくかはデータが持つ（`CardDef::faith_link`）。
    pub(crate) fn faith(mut self, start: u32, gain: FaithGain) -> Self {
        if let Some(def) = self.def.as_deref_mut() {
            def.faith = Some(cardsim_core::effect::FaithDef { start, gain });
        }
        self
    }
}

impl Registry for CardDb {
    fn script(&mut self, id: u32, enhance: &[u8], abilities: Vec<Ability>) -> Props<'_> {
        match self.get_mut(CardId::new(id)) {
            Some(def) => {
                def.enhance = enhance.to_vec();
                def.abilities = abilities;
                // 再登録で書き換えが重複しないよう、追加する前に空にする。
                def.rewrites.clear();
                Props::write(def)
            }
            None => Props::none(),
        }
    }
}

#[derive(Default)]
struct Recorder {
    ids: Vec<CardId>,
}

impl Registry for Recorder {
    fn script(&mut self, id: u32, _enhance: &[u8], _abilities: Vec<Ability>) -> Props<'_> {
        self.ids.push(CardId::new(id));
        Props::none()
    }
}
