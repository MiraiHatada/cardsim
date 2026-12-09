//! カードの版の問い：弾ごとのリビジョン、その版で使えるカード、その版の `CardDb`、2つの版の間の違い。
//!
//! 使用可能な弾の集合は弾だけで決まる [rule:deck.rotation]。
//! リビジョンは弾の中のパッチの連番。
//! 同じ弾の中ではリビジョンが違っても使用可能な弾は同じ。
//! 使える弾と印刷は、ビルドのカードIDテーブルの印刷から求める。
//! 弾は `cardsim-core`、リビジョン・環境・形式・禁止と制限の一覧の連番は `cardsim-loadout` が持つ。
//!
//! ここの関数は値のメソッドにせず、素の関数にする。
//! ほかの crate の型に知識を足す拡張トレイトにもしない。

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::{CardDb, CardId, CardSet};
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord, LimitId};

use crate::{
    CardChange, CardIdTable, EnvironmentError, LIMITS, PATCHES, Patch, install_at, newest_serial,
};

/// 対象の環境より後のパッチを適用順の逆順で返す。
/// `Environment`（弾・リビジョン）の辞書順と適用順は一致する。
pub fn undo(environment: Environment) -> Vec<Environment> {
    PATCHES
        .iter()
        .rev()
        .filter(|patch| patch.id > environment)
        .map(|patch| patch.id)
        .collect()
}

/// 弾 `card_set` のパッチの最大のリビジョン。パッチが無ければ0。
pub fn last_serial(card_set: CardSet) -> u8 {
    PATCHES
        .iter()
        .filter(|patch| patch.id.card_set == card_set)
        .map(|patch| patch.id.revision)
        .max()
        .unwrap_or(0)
}

/// 環境を検証する。
/// 第0弾・カードIDテーブルに無い弾・最大のリビジョンを超える環境はエラー。
pub fn check_environment(environment: Environment, table: &CardIdTable) -> Result<(), String> {
    let number = environment.card_set.number();
    if number == 0 || table.card_set(number).is_empty() {
        return Err(format!(
            "environment {environment} is not in the card ID table (the table has card sets 1..={})",
            table.latest_card_set()
        ));
    }
    let last = last_serial(environment.card_set);
    if environment.revision > last {
        return Err(format!(
            "card set {number} has no revision {} (0..={last})",
            environment.revision
        ));
    }
    Ok(())
}

/// 弾 `card_set` が定めるローテーションで使用可能なカードの集合 [rule:deck.rotation]。
///
/// 弾は印刷から求めるので、再録の原書の弾が外れていても拾える。
/// 最新の環境では、公式データのローテーションの印（`CardMeta::rotation`）が同じ集合を与える。
/// 印は今のローテーションなので、過去の環境の集合は弾の番号から求める。
pub fn legal_cards_in(card_set: CardSet, table: &CardIdTable) -> BTreeSet<CardId> {
    table.card_sets(&card_set.card_sets())
}

/// 弾 `card_set` までのすべての弾に属するカードの集合 [rule:deck.unlimited] [rule:deck.infinity]。
pub fn legal_cards_unlimited(card_set: CardSet, table: &CardIdTable) -> BTreeSet<CardId> {
    table.card_sets(&card_set.all_card_sets())
}

/// `format` で使えるカードの集合。
/// ローテーションは環境の弾で決まる使用可能な弾、アンリミテッドとインフィニティはベーシックと第1弾から環境の弾までのすべての弾 [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
pub fn legal_cards(format: Format, table: &CardIdTable) -> BTreeSet<CardId> {
    let card_set = format.environment.card_set;
    match format.kind {
        FormatKind::Rotation => legal_cards_in(card_set, table),
        FormatKind::Unlimited { .. } | FormatKind::Infinity => {
            legal_cards_unlimited(card_set, table)
        }
    }
}

/// 形式の語 `word` の最新の形式。
/// カードIDテーブルの最新の弾とその最大のリビジョン（B）を使い、アンリミテッドはビルドの最新の一覧の連番も持つ。
pub fn newest_format(word: FormatWord, table: &CardIdTable) -> Format {
    newest_format_at(word, newest_environment(table))
}

/// カードIDテーブルの最新の弾と、その弾の最大のリビジョン。
pub fn newest_environment(table: &CardIdTable) -> Environment {
    let card_set = CardSet::new(table.latest_card_set());
    Environment::new(card_set.number(), last_serial(card_set))
}

/// 形式の語 `word` で、環境が `environment` の形式。
/// アンリミテッドはビルドの最新の一覧の連番を持つ。
pub fn newest_format_at(word: FormatWord, environment: Environment) -> Format {
    Format::new(FormatKind::new(word, newest_serial(LIMITS)), environment)
}

/// 版を戻した `CardDb` や、形式のデータを用意できない理由。
#[derive(Debug)]
pub enum DbError {
    /// 指定した環境がカードIDテーブルに無いか、リビジョンが `PATCHES` に無い。
    NoSuchEnvironment(String),
    /// パッチの巻き戻しエラー。
    Environment(EnvironmentError),
    /// アンリミテッドの一覧の連番が、このビルドの最新より新しい。
    UnknownLimits { serial: LimitId, newest: LimitId },
}

impl core::fmt::Display for DbError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoSuchEnvironment(message) => write!(f, "{message}"),
            Self::Environment(error) => write!(f, "{error}"),
            Self::UnknownLimits { serial, newest } => write!(
                f,
                "the limits list {serial} is not in this build (the newest is {newest})"
            ),
        }
    }
}

impl core::error::Error for DbError {}

/// `environment` を指定して、カードIDテーブルからカードデータベースを作る。
/// 名前はカードIDテーブルの仮名 `card-<id>` のまま。
///
/// `None` は登録済みスクリプトを組み込む。
/// パッチは巻き戻さない。
/// パッチを戻さない組み立てでは `install_at` の検査を省いて負荷を抑える。
/// `Some(environment)` は [`undo`] が返すパッチを巻き戻す。
/// 必要な旧版のスクリプトが無ければエラーにする。
/// 登録済みの最新版で代用しない。
///
/// カードIDテーブルに無い環境（表に無い弾、弾が持たなかったリビジョン）は拒む。
/// [`check_environment`] は近い環境に丸めない。
pub fn card_db_at(
    environment: Option<Environment>,
    table: &CardIdTable,
) -> Result<CardDb, DbError> {
    let Some(environment) = environment else {
        return Ok(table.to_card_db());
    };
    check_environment(environment, table).map_err(DbError::NoSuchEnvironment)?;
    let mut db = table.to_card_db();
    install_at(&mut db, &undo(environment)).map_err(DbError::Environment)?;
    Ok(db)
}

/// 組んだときの環境と遊ぶ形式の間で数値か能力の変わったカード。
///
/// 前後は組んだとき（`created`）と遊ぶ形式（`played`）の時点の値で、変わった欄だけを持つ。
/// デッキは組んだときの数値を持たないので、変わったかは `PATCHES` の変更の前後から読む。
/// アンリミテッドに専用のパッチは無い（禁止・制限は `LIMITS`）ので、差分は `PATCHES` だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangedCard {
    /// カード定義のID。印刷IDで書かれたカードも定義のIDで返す。
    pub id: CardId,
    /// コストの前後。変わらなければ `None`。
    pub cost: Option<(u8, u8)>,
    /// 攻撃力の前後。変わらなければ `None`。
    pub atk: Option<(i32, i32)>,
    /// 体力の前後。変わらなければ `None`。
    pub life: Option<(i32, i32)>,
    /// 範囲のどれかのパッチが能力か印刷された性質を変えたか。
    pub script: bool,
}

/// `ids` のカードのうち、`created` から `played` までのパッチで変わったものを返す。
///
/// 範囲は2つの環境の間のパッチ（`Environment` の順で、古い方より後・新しい方以下）。
/// 弾をまたいでよい。
/// `played` の方が古ければ同じ範囲を逆向きにたどる。
/// 前後がすべて同じで能力も変えていないカード（調整して戻したカード）は返さない。
/// 同じ定義は1回だけ、定義のIDの昇順で返す。
///
/// `table` は印刷IDをカード定義のIDに直すのに使う。
/// `patches` を引数で受けるのは、テストが偽のパッチの列を渡せるようにするため。
pub fn changed_cards(
    ids: &[CardId],
    created: Environment,
    played: Environment,
    table: &CardIdTable,
    patches: &[Patch],
) -> Vec<ChangedCard> {
    let forward = created <= played;
    let (older, newer) = if forward {
        (created, played)
    } else {
        (played, created)
    };
    let mut changes: Vec<(Environment, &CardChange)> = patches
        .iter()
        .filter(|patch| older < patch.id && patch.id <= newer)
        .flat_map(|patch| patch.changes.iter().map(|change| (patch.id, change)))
        .collect();
    changes.sort_by_key(|(patch, _)| *patch);

    let mut changed: BTreeMap<CardId, ChangedCard> = BTreeMap::new();
    for &written in ids {
        let id = table.card_of(written.raw()).unwrap_or(written);
        if changed.contains_key(&id) {
            continue;
        }
        let Some(card) = changed_card(id, &changes) else {
            continue;
        };
        let card = orient(card, forward);
        if card.cost.is_some() || card.atk.is_some() || card.life.is_some() || card.script {
            changed.insert(id, card);
        }
    }
    changed.into_values().collect()
}

/// カード定義 `id` の `changes` での変わり方。
/// 前後は範囲の古い方の「変更前」と新しい方の「変更後」。
/// 変更が無ければ `None`。
fn changed_card(id: CardId, changes: &[(Environment, &CardChange)]) -> Option<ChangedCard> {
    let mut card = ChangedCard {
        id,
        cost: None,
        atk: None,
        life: None,
        script: false,
    };
    let mut found = false;
    for change in changes
        .iter()
        .map(|(_, change)| *change)
        .filter(|change| change.id == id)
    {
        found = true;
        card.script |= change.script;
        if let Some((before, after)) = change.cost {
            card.cost = Some((card.cost.map_or(before, |(first, _)| first), after));
        }
        if let Some((before, after)) = change.atk {
            card.atk = Some((card.atk.map_or(before, |(first, _)| first), after));
        }
        if let Some((before, after)) = change.life {
            card.life = Some((card.life.map_or(before, |(first, _)| first), after));
        }
    }
    found.then_some(card)
}

/// 範囲の古い方から新しい方の向きの値を、組んだときから遊ぶ形式の向きに直す。
/// 変わらない欄は落とす。
fn orient(card: ChangedCard, forward: bool) -> ChangedCard {
    ChangedCard {
        id: card.id,
        cost: orient_pair(card.cost, forward),
        atk: orient_pair(card.atk, forward),
        life: orient_pair(card.life, forward),
        script: card.script,
    }
}

/// 前後を `created` から `played` の向きに直す。同じ値なら `None`。
fn orient_pair<T: PartialEq>(pair: Option<(T, T)>, forward: bool) -> Option<(T, T)> {
    let (before, after) = pair?;
    if before == after {
        return None;
    }
    Some(if forward {
        (before, after)
    } else {
        (after, before)
    })
}
