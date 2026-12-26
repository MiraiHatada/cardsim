//! カードデータの読み込みと、モードが対象にするカードの選択。

use std::collections::BTreeSet;
use std::path::PathBuf;

use cardsim_core::effect::FaithDef;
use cardsim_core::{CardDef, CardId, CardKind};
use cardsim_data::{CardCatalog, CardMeta};

use crate::names::Names;

/// 取得したカード一覧の既定のパス。リポジトリのルートから実行する。
pub const DEFAULT_DATA: &str = "data/fetched/cards.json";

/// 処理対象を絞る指定。未指定ならモードごとの全対象を使う。
/// カタログに存在しない弾は空集合として扱い、エラーにしない。
#[derive(Default, Clone)]
pub struct Selection {
    pub sets: Vec<u32>,
    pub rotation_only: bool,
}

impl Selection {
    /// 選択が対象を狭めるか。
    pub fn any(&self) -> bool {
        !self.sets.is_empty() || self.rotation_only
    }

    pub(crate) fn matches(&self, catalog: &CardCatalog, meta: &CardMeta) -> bool {
        if !self.sets.is_empty()
            && !self
                .sets
                .iter()
                .any(|&set| catalog.is_printed_in(meta.def.id, set))
        {
            return false;
        }
        !self.rotation_only || meta.rotation
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if !self.sets.is_empty() {
            parts.push(format!(
                "set {}",
                self.sets
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if self.rotation_only {
            parts.push("rotation only".to_string());
        }
        if parts.is_empty() {
            "all scripted cards".to_string()
        } else {
            parts.join(", ")
        }
    }
}

/// スクリプトのあるカードを集計用に分類する。
/// クレストはカードの種類、別形態は親カードの `alt_forms` から識別し、トークンと区別する。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Scope {
    Rotation,
    Crest,
    AltForm,
    Token,
    OffRotation,
}

impl Scope {
    pub(crate) const ALL: [Scope; 5] = [
        Scope::Rotation,
        Scope::Crest,
        Scope::AltForm,
        Scope::Token,
        Scope::OffRotation,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Scope::Rotation => "rotation",
            Scope::Crest => "crest",
            Scope::AltForm => "alt form",
            Scope::Token => "token",
            Scope::OffRotation => "off rotation",
        }
    }
}

/// 処理対象のカードデータ、スクリプトの定義、集計用の分類。
pub struct TargetCard {
    pub meta: CardMeta,
    pub def: CardDef,
    /// このカードが読む【信仰】を持つカードのスクリプトの信仰。
    pub faith: Option<FaithDef>,
    pub scope: Scope,
}

pub fn load(data: &str) -> (CardCatalog, Names, Vec<TargetCard>) {
    let catalog = cardsim_files::load_catalog(&PathBuf::from(data)).expect("load card data");
    let (names, targets) = prepare(&catalog);
    (catalog, names, targets)
}

/// 読み込んだカタログから作る、名前の照合とデータのあるスクリプト済みカード。
pub(crate) fn prepare(catalog: &CardCatalog) -> (Names, Vec<TargetCard>) {
    let names = Names::build(catalog);
    // 取得した文面と同じ時点のスクリプトを照合に使う。
    let db = cardsim_cards::card_db_as_fetched().unwrap_or_else(|error| panic!("{error}"));
    // 【アクセラレート】と【結晶】の形：親のカードが並べる。
    let alt_forms: BTreeSet<CardId> = catalog
        .iter()
        .flat_map(|meta| meta.def.alt_forms.iter().copied())
        .collect();
    let mut targets = Vec::new();
    for id in cardsim_cards::scripted() {
        let Some(meta) = catalog.get(id) else {
            eprintln!("card {id:?} has a script but no data");
            continue;
        };
        let scope = if meta.def.kind == CardKind::Crest {
            Scope::Crest
        } else if alt_forms.contains(&id) {
            Scope::AltForm
        } else if meta.is_token {
            Scope::Token
        } else if meta.rotation {
            Scope::Rotation
        } else {
            Scope::OffRotation
        };
        let def = db.get(id).clone();
        // 別のカードの信仰に紐づくカードは、そのカードの信仰を読む [rule:faith.linked]。
        let faith = def.faith_link.and_then(|owner| db.get(owner).faith);
        targets.push(TargetCard {
            meta: meta.clone(),
            def,
            faith,
            scope,
        });
    }
    targets.sort_by_key(|card| (card.scope, card.meta.def.id));
    (names, targets)
}

/// スクリプトのあるカードのうち、データに無いもの。
pub(crate) fn missing_scripts(catalog: &CardCatalog) -> Vec<CardId> {
    cardsim_cards::scripted()
        .into_iter()
        .filter(|id| catalog.get(*id).is_none())
        .collect()
}

/// 対象指定に一致するカードを抽出する。
pub(crate) fn selected<'a>(
    targets: &'a [TargetCard],
    catalog: &CardCatalog,
    selection: &Selection,
) -> Vec<&'a TargetCard> {
    targets
        .iter()
        .filter(|card| selection.matches(catalog, &card.meta))
        .collect()
}

pub(crate) fn scope_line(
    selection: &Selection,
    cards: &[&TargetCard],
    targets: &[TargetCard],
    without_script: Option<usize>,
) -> String {
    if selection.any() {
        let mut line = format!(
            "{} ({} of {} scripted cards",
            selection.label(),
            cards.len(),
            targets.len()
        );
        if let Some(n) = without_script {
            line.push_str(&format!(", {n} without a script"));
        }
        line.push(')');
        line
    } else {
        format!("all scripted cards ({})", cards.len())
    }
}
