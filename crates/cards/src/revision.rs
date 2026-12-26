//! カードの調整（エラッタ）の履歴。今のデータから逆に適用する。
//!
//! 今のデータと今のスクリプトが正。
//! `Patch` は1回のメンテナンスの変更を表し、変更の前後の数値と能力か印刷された性質が変わったかを持つ。
//! 古い版を求めると、それより後のパッチを新しい順に戻す。
//! 各パッチは変更の両端を持つので、データが「変更後」を保っていなければ適用を断る（`EnvironmentError::Stale`）。
//! 黙殺すると、古い版すべてが静かに間違ったものになる。
//!
//! 古いスクリプト（能力の「変更前」）は各クラスファイルの `register_environments` が `r.environment(PATCH_x_y, …)` で書き込み、`environments` が `EnvironmentStore` に集める。
//! 登録が無いまま `script: true` の変更を戻すと `EnvironmentError::MissingEnvironment` で失敗する。
//! 古い能力が書かれていない版は明白なエラーであり、最新の版を古い版として扱ってはならない。
//!
//! 調整は適用より前に発表される。
//! 発表の日から取得したデータが変わるまでの間は、パッチが「まだデータに来ていない」印（[`DataStatus::Pending`]）と「変更前」の文面を持つ。
//! この間、`fetched_` のテストはデータが「変更前」と一致することを確かめる（[`open_numbers`]・[`open_text`]）。
//! 文面とスクリプトを比べる検査は、印のあるパッチを戻した版（[`card_db_as_fetched`]）のスクリプトを読む。
//!
//! 同じカードを複数のパッチで変えてよい。
//!
//! 表はJSONでなく Rust の定数。
//! スクリプトの隣に置け、serde を要さず、カードの id と数値だけを持つので公開版にも入る。

use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use cardsim_core::{Ability, CardDb, CardDef, CardId};
use cardsim_loadout::Environment;

use crate::{Props, Registry, environments, install};

// `PATCH(弾, リビジョン)` の順に並べたすべての調整。
// `r.environment(PATCH_6_2, …)` が、戻すパッチとして読めるようにここで名前を付ける。
pub const PATCH_3_1: Environment = Environment::new(3, 1);
pub const PATCH_4_1: Environment = Environment::new(4, 1);
pub const PATCH_4_2: Environment = Environment::new(4, 2);
pub const PATCH_5_1: Environment = Environment::new(5, 1);
pub const PATCH_5_2: Environment = Environment::new(5, 2);
pub const PATCH_6_0: Environment = Environment::new(6, 0);
pub const PATCH_6_1: Environment = Environment::new(6, 1);
pub const PATCH_6_2: Environment = Environment::new(6, 2);
pub const PATCH_7_1: Environment = Environment::new(7, 1);
pub const PATCH_7_2: Environment = Environment::new(7, 2);
pub const PATCH_9_0: Environment = Environment::new(9, 0);
pub const PATCH_9_1: Environment = Environment::new(9, 1);
pub const PATCH_10_1: Environment = Environment::new(10, 1);
pub const PATCH_11_0: Environment = Environment::new(11, 0);

/// 印を立てたパッチの、能力か印刷された性質の変わったカードの「変更前」の文面のハッシュ。
///
/// `CardMeta::text_fingerprint` と同じ値。パッチを書いた日の取得したデータから写す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeforeText {
    pub id: CardId,
    pub fingerprint: u64,
}

impl BeforeText {
    pub const fn new(id: CardId, fingerprint: u64) -> Self {
        Self { id, fingerprint }
    }
}

/// 取得したデータが、まだパッチの「変更前」のままか。
///
/// 調整は適用より前に発表され、その間の取得したデータは「変更前」のまま残る。
/// `Pending` の間、`fetched_` のテストはデータが「変更前」と一致することを確かめ、`Cards::data_drift` は文面が古いと答える。
/// 日付と今日は比べない（取り直しが遅れても、時計で答えが変わらない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataStatus {
    /// 取得したデータは「変更後」（適用済み）。
    Current,
    /// 取得したデータはまだ「変更前」。
    /// 能力の変わったカードの「変更前」の文面を持つ（数値だけのパッチは空）。
    Pending { before_texts: &'static [BeforeText] },
}

/// 1回のメンテナンスのカードの調整。
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub id: Environment,
    /// 適用した日。並べ替えと表示に使う。
    pub applied_on: &'static str,
    /// 取得したデータがまだ「変更前」なら、その印と「変更前」の文面。
    pub data: DataStatus,
    pub changes: &'static [CardChange],
}

impl Patch {
    /// 取得したデータがまだ「変更前」か。
    pub fn is_pending(&self) -> bool {
        matches!(self.data, DataStatus::Pending { .. })
    }

    /// 能力か印刷された性質の変わったカード `id` の「変更前」の文面のハッシュ。
    /// 印が無いか、`id` のハッシュを書いていなければ `None`。
    pub fn before_text(&self, id: CardId) -> Option<u64> {
        let DataStatus::Pending { before_texts } = self.data else {
            return None;
        };
        before_texts
            .iter()
            .find(|text| text.id == id)
            .map(|text| text.fingerprint)
    }
}

/// 1枚のカードのパッチでの変更。両端を持つ（「変更前」「変更後」）。
///
/// すべての欄が空（数値なし、`script == false`）の変更は、文面だけが変わったことを表す。
/// カードの文面か能力は変わったが、スクリプトの無いカードなので、シミュレーターが読むものは無い。
/// スクリプトを書くときに `script: true` にし、古い版を `r.environment` に書き込む。
#[derive(Clone, Copy, Debug, Default)]
pub struct CardChange {
    pub id: CardId,
    /// コストの変更（`変更前`, `変更後`）。変わらなければ `None`。
    pub cost: Option<(u8, u8)>,
    pub atk: Option<(i32, i32)>,
    pub life: Option<(i32, i32)>,
    /// 能力か印刷された性質が変わったか。
    /// `true` ならそのカードの古い版を `r.environment(PATCH_x_y, …)` に書き込み、無ければその版のパッチを戻せない。
    pub script: bool,
}

impl CardChange {
    /// 何も書き込んでいない `id` の変更。
    /// 下の `const` のビルダーは `PATCHES` が `static` で、`Default::default()` が `const fn` でないためにある。
    pub const fn new(id: CardId) -> Self {
        Self {
            id,
            cost: None,
            atk: None,
            life: None,
            script: false,
        }
    }

    /// `cost` が `before` から `after` へ変わった（`u8`。`CardDef::cost` と同じ）。
    #[must_use]
    pub const fn cost(self, before: u8, after: u8) -> Self {
        Self {
            cost: Some((before, after)),
            ..self
        }
    }

    /// `atk` が `before` から `after` へ変わった（`i32`。`CardDef::atk` と同じ）。
    #[must_use]
    pub const fn atk(self, before: i32, after: i32) -> Self {
        Self {
            atk: Some((before, after)),
            ..self
        }
    }

    /// `life` が `before` から `after` へ変わった（`i32`。`CardDef::life` と同じ）。
    #[must_use]
    pub const fn life(self, before: i32, after: i32) -> Self {
        Self {
            life: Some((before, after)),
            ..self
        }
    }

    /// 能力か印刷された性質が変わった変更。カードの古いスクリプトが要る。
    #[must_use]
    pub const fn script_changed(self) -> Self {
        Self {
            script: true,
            ..self
        }
    }
}

/// `CardChange` が変える数値の欄（`cost`・`atk`・`life`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberField {
    Cost,
    Atk,
    Life,
}

/// 取得したデータの値が、印の間の「変更前」「変更後」と一致するか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapMatch {
    /// 「変更前」と一致する。データはまだ古い。
    Before,
    /// 「変更後」と一致する。データが届いたので、印を外す。
    After,
    /// 途中の値と一致する。その値に変えたパッチのうち、印のある最新のパッチを返す。
    /// この欄を変えたパッチのうち、そこまでの印を外す。
    Partway(Environment),
    /// どれとも違う。
    Other,
}

/// 印のあるパッチが変えた数値の欄の初期値、途中の値、最終値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenNumbers {
    /// 取得したデータが持つ「変更前」の値と、その値から変えた最も古い印のパッチ。
    pub before: (Environment, i64),
    /// 印のあるパッチと「変更後」の値を古い順に並べたもの。最新のパッチは `after` に含める。
    pub between: Vec<(Environment, i64)>,
    /// カードIDテーブルが持つ「変更後」の値と、その値にした最も新しい印のパッチ。
    pub after: (Environment, i64),
}

impl OpenNumbers {
    /// 取得した値 `data` がどの段階の値と一致するか。
    pub fn matches(&self, data: i64) -> GapMatch {
        // 値が元に戻ると調整の前後を値だけでは区別できないので「変更前」と判定する。
        if data == self.before.1 {
            GapMatch::Before
        } else if data == self.after.1 {
            GapMatch::After
        } else if let Some(&(patch, _)) =
            self.between.iter().rev().find(|(_, value)| *value == data)
        {
            GapMatch::Partway(patch)
        } else {
            GapMatch::Other
        }
    }

    /// 取得した値 `data` から反映済みと判定したパッチを古い順に返す。
    /// [`OpenNumbers::matches`] が `Before` か `Other` を返す場合は空。
    pub fn arrived(&self, data: i64) -> Vec<Environment> {
        let through = match self.matches(data) {
            GapMatch::After => self.after.0,
            GapMatch::Partway(patch) => patch,
            GapMatch::Before | GapMatch::Other => return Vec::new(),
        };
        self.between
            .iter()
            .chain([&self.after])
            .map(|&(patch, _)| patch)
            .filter(|&patch| patch <= through)
            .collect()
    }
}

/// カード `id` の欄 `field` の値の推移。印のあるパッチがこの欄を変えていなければ `None`。
///
/// 取得したデータは「変更前」、カードIDテーブルは「変更後」のはず。
/// 複数の印のあるパッチが同じ欄を変えるときは、データは最も古い「変更前」、表は最も新しい「変更後」を持つ。
/// 古いパッチだけが反映されると、データは途中の値になる。
pub fn open_numbers(table: &[Patch], id: CardId, field: NumberField) -> Option<OpenNumbers> {
    let mut before = None;
    let mut afters = Vec::new();
    for patch in table.iter().filter(|patch| patch.is_pending()) {
        for change in patch.changes.iter().filter(|change| change.id == id) {
            let Some((change_before, change_after)) = change.numbers(field) else {
                continue;
            };
            if before.is_none() {
                before = Some((patch.id, change_before));
            }
            afters.push((patch.id, change_after));
        }
    }
    let after = afters.pop()?;
    Some(OpenNumbers {
        before: before?,
        between: afters,
        after,
    })
}

/// 印の間の、能力か印刷された性質の変わったカードの「変更前」の文面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenText {
    /// 「変更前」のハッシュと、そのカードを変えた最も古い印のパッチ。
    Before {
        patch: Environment,
        fingerprint: u64,
    },
    /// 印のあるパッチが「変更前」のハッシュを書いていない（写し忘れ）。
    Unset { patch: Environment },
}

impl OpenText {
    /// 取得したデータの文面のハッシュの一致。
    /// 「変更後」のハッシュはまだ無いので、「変更前」と違えばデータが届いた（`GapMatch::After`、印を外す）と見る。
    /// 写し忘れ（`Unset`）は比べられないので `None`。
    pub fn matches(&self, data: u64) -> Option<GapMatch> {
        match *self {
            Self::Before { fingerprint, .. } if fingerprint == data => Some(GapMatch::Before),
            Self::Before { .. } => Some(GapMatch::After),
            Self::Unset { .. } => None,
        }
    }
}

/// 印の間の、`id` の文面。能力か印刷された性質の変わった印のある変更が無ければ `None`。
///
/// 取得したデータは「変更前」のハッシュのまま。
/// 複数の印のあるパッチが同じカードを変えるときは、最も古いパッチの「変更前」がデータの文面。
pub fn open_text(table: &[Patch], id: CardId) -> Option<OpenText> {
    let (patch, change) = table
        .iter()
        .filter(|patch| patch.is_pending())
        .find_map(|patch| {
            patch
                .changes
                .iter()
                .find(|change| change.id == id && change.script)
                .map(|change| (patch, change))
        })?;
    Some(match patch.before_text(change.id) {
        Some(fingerprint) => OpenText::Before {
            patch: patch.id,
            fingerprint,
        },
        None => OpenText::Unset { patch: patch.id },
    })
}

impl CardChange {
    /// `self` と `other` がともに変える数値の欄か能力（印刷された性質を含む）の名前。無ければ `None`。
    fn overlap(&self, other: &CardChange) -> Option<&'static str> {
        if self.cost.is_some() && other.cost.is_some() {
            Some("cost")
        } else if self.atk.is_some() && other.atk.is_some() {
            Some("atk")
        } else if self.life.is_some() && other.life.is_some() {
            Some("life")
        } else if self.script && other.script {
            Some("script")
        } else {
            None
        }
    }

    /// `field` の「変更前」「変更後」。変えていなければ `None`。
    pub fn numbers(&self, field: NumberField) -> Option<(i64, i64)> {
        match field {
            NumberField::Cost => self
                .cost
                .map(|(before, after)| (i64::from(before), i64::from(after))),
            NumberField::Atk => self
                .atk
                .map(|(before, after)| (i64::from(before), i64::from(after))),
            NumberField::Life => self
                .life
                .map(|(before, after)| (i64::from(before), i64::from(after))),
        }
    }
}

/// すべてのカードの調整。古い順。
///
/// 数値は変更後の公式データの値。
/// 変更前の値は GameWith・Shadowverse Magazine・公式のお知らせから。
/// `script: true` は能力か印刷された性質が変わったカードで、古い版が要る。
pub static PATCHES: &[Patch] = &[
    Patch {
        id: PATCH_3_1,
        applied_on: "2025-09-29",
        data: DataStatus::Current,
        changes: &[
            // (card:10143120)：コスト4 → 3（スタッツは3/3のまま）。
            CardChange::new(CardId::new(10143120)).cost(4, 3),
            // (card:10173130)：コスト10 → 9、8/8 → 7/7。
            CardChange::new(CardId::new(10173130))
                .cost(10, 9)
                .atk(8, 7)
                .life(8, 7),
            // (card:10271120)：コスト2 → 1、2/2 → 1/1、【突進】を追加（キーワードもスクリプトが書き込む）。
            // 今の版のスクリプトがあるので旧版が要る。
            CardChange::new(CardId::new(10271120))
                .cost(2, 1)
                .atk(2, 1)
                .life(2, 1)
                .script_changed(),
            // (card:10274110)：進化時に(card:90071120)1枚を自分の場に出す能力を追加。
            // 今の版のスクリプトがあるので、旧版（その能力の無い版）が要る。
            CardChange::new(CardId::new(10274110)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_4_1,
        applied_on: "2025-10-29",
        data: DataStatus::Current,
        changes: &[
            // (card:10263310)：コスト2 → 4。
            CardChange::new(CardId::new(10263310)).cost(2, 4),
        ],
    },
    Patch {
        id: PATCH_4_2,
        applied_on: "2025-11-27",
        data: DataStatus::Current,
        changes: &[
            // (card:10114120)：手札で変身するエルフ・カードのコスト条件を1以下から2以下へ広げ、1ターンに攻撃できる回数を2回に増やす能力を追加（GameWith を正とする）。
            CardChange::new(CardId::new(10114120)).script_changed(),
            // (card:10413110)：進化する能力の条件が【解放奥義】から【奥義】へ移った。
            CardChange::new(CardId::new(10413110)).script_changed(),
            // (card:10414110)：【突進】を追加（キーワードもスクリプトが書き込む）。
            CardChange::new(CardId::new(10414110)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_5_1,
        applied_on: "2025-12-29",
        data: DataStatus::Current,
        changes: &[
            // (card:10303210)：【アクト】にコスト1が付いた（アクトのコストはスクリプト）。
            CardChange::new(CardId::new(10303210)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_5_2,
        applied_on: "2026-01-27",
        data: DataStatus::Current,
        changes: &[
            // (card:10114110)：(card:90011110) 3枚を場に出す能力が【超進化時】から【進化時】へ。
            // 今の版のスクリプトがあるので、旧版が要る。
            CardChange::new(CardId::new(10114110)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_6_0,
        applied_on: "2026-02-26",
        data: DataStatus::Current,
        changes: &[
            // (card:10524110)：コスト7 → 9（第6弾の発売と同じメンテナンス）。
            CardChange::new(CardId::new(10524110)).cost(7, 9),
        ],
    },
    Patch {
        id: PATCH_6_1,
        applied_on: "2026-02-27",
        data: DataStatus::Current,
        changes: &[
            // (card:10533310)：コスト5 → 7（能力は変わらない）。
            CardChange::new(CardId::new(10533310)).cost(5, 7),
        ],
    },
    Patch {
        id: PATCH_6_2,
        applied_on: "2026-03-30",
        data: DataStatus::Current,
        changes: &[
            // (card:10614120)：信仰の能力が、相手の場のフォロワー全部と相手のリーダーへの1ダメージから、相手のリーダーへの1ダメージへ。
            CardChange::new(CardId::new(10614120)).script_changed(),
            // (card:10323310)：コスト1 → 2。
            CardChange::new(CardId::new(10323310)).cost(1, 2),
            // (card:10164120)：コスト8 → 7。
            CardChange::new(CardId::new(10164120)).cost(8, 7),
            // (card:10664120)：信仰値を10減らして(card:90064320) を出す能力が、【進化時】から【守護】と自分のターン終了時へ。
            CardChange::new(CardId::new(10664120)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_7_1,
        applied_on: "2026-05-12",
        data: DataStatus::Current,
        changes: &[
            // (card:10654120)：コスト3 → 4。
            CardChange::new(CardId::new(10654120)).cost(3, 4),
        ],
    },
    Patch {
        id: PATCH_7_2,
        applied_on: "2026-05-28",
        data: DataStatus::Current,
        changes: &[
            // (card:10554110)：コスト6 → 7。
            CardChange::new(CardId::new(10554110)).cost(6, 7),
            // (card:10734120)：コスト9 → 8、6/10 → 4/8。
            CardChange::new(CardId::new(10734120))
                .cost(9, 8)
                .atk(6, 4)
                .life(10, 8),
            // (card:10271210)：コスト2 → 1、ファンファーレに(card:90071220) 1枚を追加。
            // 今の版のスクリプトがあるので、旧版（(card:90071210) だけ）が要る。
            CardChange::new(CardId::new(10271210))
                .cost(2, 1)
                .script_changed(),
            // (card:10274120)：コスト6 → 5。
            CardChange::new(CardId::new(10274120)).cost(6, 5),
        ],
    },
    Patch {
        id: PATCH_9_0,
        applied_on: "2026-08-27",
        data: DataStatus::Current,
        changes: &[
            // (card:10632310)：デッキから引くカードの条件がウィッチ・フォロワー2枚から任意の2枚へ（第9弾の発売と同じメンテナンス）。
            CardChange::new(CardId::new(10632310)).script_changed(),
        ],
    },
    Patch {
        id: PATCH_9_1,
        applied_on: "2026-09-29",
        data: DataStatus::Current,
        changes: &[
            // (card:10423110)：コスト7 → 6、【エンハンス_9】→【エンハンス_8】。
            CardChange::new(CardId::new(10423110))
                .cost(7, 6)
                .script_changed(),
            // (card:10921110)：体力1 → 2。
            CardChange::new(CardId::new(10921110)).life(1, 2),
            // (card:10922110)：3/1 → 4/2。
            CardChange::new(CardId::new(10922110)).atk(3, 4).life(1, 2),
            // (card:10633310)：コスト3 → 4、【エンハンス_5】→【エンハンス_6】。
            CardChange::new(CardId::new(10633310))
                .cost(3, 4)
                .script_changed(),
            // (card:10973310)：コスト4 → 3。
            CardChange::new(CardId::new(10973310)).cost(4, 3),
            // (card:10972310)：デッキから引くカードを、任意の1枚から【必殺】持ちのネメシス・フォロワーへ。
            CardChange::new(CardId::new(10972310)).script_changed(),
            // (card:10974110)：コスト2 → 1、2/2 → 1/1。
            // 【進化時】の前半が、自分のデッキの同名をすべて消滅させる能力から【必殺】のネメシス・フォロワーを引く能力へ。
            CardChange::new(CardId::new(10974110))
                .cost(2, 1)
                .atk(2, 1)
                .life(2, 1)
                .script_changed(),
        ],
    },
    Patch {
        id: PATCH_10_1,
        applied_on: "2026-11-26",
        data: DataStatus::Current,
        changes: &[
            // (card:10514110)：【進化時】の手札に加えるコピーが5枚から6枚へ。
            // 【超進化時】に、そのコピーのコストを-1する能力を追加。
            CardChange::new(CardId::new(10514110)).script_changed(),
            // (card:10533110)：【超進化時】に、ゴーレム1枚へ【疾走】を与える能力を追加。
            CardChange::new(CardId::new(10533110)).script_changed(),
            // (card:10734110)：コスト7 → 6。
            CardChange::new(CardId::new(10734110)).cost(7, 6),
            // (card:10544120)：【進化時】に、PP最大値を1上げる段を追加。
            CardChange::new(CardId::new(10544120)).script_changed(),
            // (card:11043110)：3/3 → 4/4、【進化時】のダメージ3 → 4。
            CardChange::new(CardId::new(11043110))
                .atk(3, 4)
                .life(3, 4)
                .script_changed(),
            // (card:10554120)：コスト10 → 9。
            CardChange::new(CardId::new(10554120)).cost(10, 9),
        ],
    },
    Patch {
        id: PATCH_11_0,
        applied_on: "2026-12-24",
        data: DataStatus::Current,
        changes: &[
            // (card:10361120)：回復を自分のターン中の1回に制限する [rule:crest.once-per-own-turn]。
            CardChange::new(CardId::new(10361120)).script_changed(),
        ],
    },
];

/// 1枚のカードの古い版。
/// `patch` より前に持っていた能力と印刷された性質を表す。
/// 入れ物には `CardDef` を使うが、`install_at` がコピーするのはスクリプトが書き込む欄（`write_old_script` が並べる）だけで、名前・クラス・数値・`alt_forms` はデータのまま。
pub(crate) struct OldVersion {
    pub patch: Environment,
    pub def: CardDef,
}

/// クラスごとのファイルの `register_environments` が書き込む古い版（`install` が入れる前の版）。
/// (パッチ, カード) をキーとする。
#[derive(Default)]
pub(crate) struct EnvironmentStore {
    entries: Vec<OldVersion>,
}

impl EnvironmentStore {
    /// `id` が `patch` より前に持っていた能力と印刷された性質（登録されていれば）。
    pub(crate) fn get(&self, patch: Environment, id: CardId) -> Option<&CardDef> {
        self.entries
            .iter()
            .find(|old| old.patch == patch && old.def.id == id)
            .map(|old| &old.def)
    }
}

impl Registry for EnvironmentStore {
    fn script(&mut self, _id: u32, _enhance: &[u8], _abilities: Vec<Ability>) -> Props<'_> {
        // 旧版の登録簿は `environment` だけを使う（今の版を書き込むのは `install` の仕事）。
        Props::none()
    }

    fn environment(
        &mut self,
        environment: Environment,
        id: u32,
        enhance: &[u8],
        abilities: Vec<Ability>,
    ) -> Props<'_> {
        let mut def = CardDef {
            id: CardId::new(id),
            ..CardDef::default()
        };
        def.enhance = enhance.to_vec();
        def.abilities = abilities;
        self.entries.push(OldVersion {
            patch: environment,
            def,
        });
        let entry = self.entries.last_mut().expect("just pushed");
        Props::write(&mut entry.def)
    }
}

/// 版を戻せない理由。黙って別の版にしない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvironmentError {
    /// パッチの「変更後」がデータと違う。取得の誤りか、後の調整が連鎖を壊した。
    Stale {
        patch: Environment,
        id: CardId,
        field: &'static str,
        expected: String,
        found: String,
    },
    /// `script: true` なのにカードの古い版が登録されていない（`r.environment` で足す）。
    MissingEnvironment { patch: Environment, id: CardId },
    /// パッチがデータに無いカードを指している。
    UnknownCard { patch: Environment, id: CardId },
    /// 印のあるパッチが変えた数値の欄か能力を、後から印の無いパッチが変えている。
    /// この場合は印のあるパッチだけを戻せない。
    Overlap {
        patch: Environment,
        newer: Environment,
        id: CardId,
        field: &'static str,
    },
    /// 知らないパッチの id、または `after` に同じパッチが2回。
    BadRequest {
        patch: Environment,
        reason: &'static str,
    },
}

impl EnvironmentError {
    /// 誤りの対象のパッチ。
    pub fn patch(&self) -> Environment {
        match self {
            Self::Stale { patch, .. }
            | Self::MissingEnvironment { patch, .. }
            | Self::UnknownCard { patch, .. }
            | Self::Overlap { patch, .. }
            | Self::BadRequest { patch, .. } => *patch,
        }
    }

    /// 誤りの対象のカード（`BadRequest` はカードでなくパッチについて）。
    pub fn card(&self) -> Option<CardId> {
        match self {
            Self::Stale { id, .. }
            | Self::MissingEnvironment { id, .. }
            | Self::UnknownCard { id, .. }
            | Self::Overlap { id, .. } => Some(*id),
            Self::BadRequest { .. } => None,
        }
    }
}

impl core::fmt::Display for EnvironmentError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Stale {
                patch,
                id,
                field,
                expected,
                found,
            } => write!(
                f,
                "{} card {id}: {field} is {found}, but the patch expects {expected}",
                patch.patch_name()
            ),
            Self::MissingEnvironment { patch, id } => write!(
                f,
                "{} card {id}: the old script is not registered (add it with r.environment)",
                patch.patch_name()
            ),
            Self::UnknownCard { patch, id } => {
                write!(f, "{} card {id}: not in the card data", patch.patch_name())
            }
            Self::Overlap {
                patch,
                newer,
                id,
                field,
            } => write!(
                f,
                "{} card {id}: the newer {} also changes {field}, so the pending patch cannot be undone alone",
                patch.patch_name(),
                newer.patch_name()
            ),
            Self::BadRequest { patch, reason } => {
                write!(f, "{}: {reason}", patch.patch_name())
            }
        }
    }
}

impl core::error::Error for EnvironmentError {}

/// 今のスクリプトを `db` に入れ、その後 `after` を新しいパッチから順に戻す。
///
/// `after` は戻すパッチ（求めた版より後に適用したもの）。
/// 空なら最新の版で、`install` が書き込んだまま。
/// 各変更はまずデータが「変更後」を保つことを確かめ（`check_current`）、それから「変更前」を書き込む。
/// 数値と、`script: true` なら `environments` の古い能力・印刷された性質。
///
/// `script: true` の変更にはカードの古い能力が要る。
/// 登録が無ければ `EnvironmentError::MissingEnvironment` で失敗する。
/// 誤りのときは、失敗した変更より前の変更は戻したままで、失敗した変更は適用しない（古い版は何かを書き込む前に引く）。
/// 呼び出し側が `db` を捨てる（[`crate::card_db_at`] がそうする）。
pub fn install_at(db: &mut CardDb, after: &[Environment]) -> Result<(), EnvironmentError> {
    install(db);
    check_current(db)?;
    if after.is_empty() {
        return Ok(());
    }
    undo_patches(db, &newest_first(PATCHES, after)?, &environments())
}

/// 取得したデータと同じ時点の `CardDb`。今のスクリプトから、印のあるパッチだけを新しい順に戻す。
/// 印が無ければ [`crate::card_db`] と同じ中身になる。
///
/// 印がある間は文面が「変更前」、スクリプトが「変更後」なので、照合には戻した版を使う。
pub fn card_db_as_fetched() -> Result<CardDb, EnvironmentError> {
    card_db_as_fetched_with(PATCHES)
}

/// テストで [`card_db_as_fetched`] に使うパッチの表を指定できるように、`table` を古い順で受け取る。
pub fn card_db_as_fetched_with(table: &[Patch]) -> Result<CardDb, EnvironmentError> {
    let mut db = crate::card_db();
    undo_pending(&mut db, table, &environments())?;
    Ok(db)
}

/// `table` で印のあるパッチだけを新しい順に取り消して `db` を更新する。
fn undo_pending(
    db: &mut CardDb,
    table: &[Patch],
    old_versions: &EnvironmentStore,
) -> Result<(), EnvironmentError> {
    check_pending_separable(table)?;
    let pending: Vec<Environment> = table
        .iter()
        .filter(|patch| patch.is_pending())
        .map(|patch| patch.id)
        .collect();
    undo_patches(db, &newest_first(table, &pending)?, old_versions)
}

/// 印のあるパッチが変えた数値の欄や能力を、後から印の無いパッチが変えていないか確かめる。
/// 重なると、印のあるパッチだけを戻したときに後の調整が消えるか、変更前後の値がつながらなくなる。
fn check_pending_separable(table: &[Patch]) -> Result<(), EnvironmentError> {
    for pending in table.iter().filter(|patch| patch.is_pending()) {
        for change in pending.changes {
            for newer in table
                .iter()
                .filter(|patch| !patch.is_pending() && patch.id > pending.id)
            {
                let shared = newer
                    .changes
                    .iter()
                    .filter(|other| other.id == change.id)
                    .find_map(|other| change.overlap(other));
                if let Some(field) = shared {
                    return Err(EnvironmentError::Overlap {
                        patch: pending.id,
                        newer: newer.id,
                        id: change.id,
                        field,
                    });
                }
            }
        }
    }
    Ok(())
}

/// `patches`（新しい順）を戻す。数値と、`script: true` なら `old_versions` の古い能力・印刷された性質。
fn undo_patches(
    db: &mut CardDb,
    patches: &[&Patch],
    old_versions: &EnvironmentStore,
) -> Result<(), EnvironmentError> {
    for patch in patches {
        for change in patch.changes {
            let old = if change.script {
                Some(old_version(old_versions, patch.id, change.id)?)
            } else {
                None
            };
            undo_numbers(db, patch.id, change)?;
            if let Some(old) = old {
                write_old_script(db, patch.id, change.id, old)?;
            }
        }
    }
    Ok(())
}

/// `after` の数値だけを戻す（新しい順）。スクリプトはそのまま。
///
/// `install_at` は古いスクリプトの無い変更で止まる。
/// こちらは数値だけを適用するので、`script: true` のカードを含むパッチでも数値を確かめられる（テストが使う）。
pub fn restore_numbers(db: &mut CardDb, after: &[Environment]) -> Result<(), EnvironmentError> {
    for patch in newest_first(PATCHES, after)? {
        for change in patch.changes {
            undo_numbers(db, patch.id, change)?;
        }
    }
    Ok(())
}

/// `db`（`install` を適用したデータ）から `PATCHES` の数値が新しい順にたどれることを確かめる。
///
/// 能力はここで確かめない。
/// 正はスクリプト自身で、パッチは古い版しか持たない。
/// データと比べられるのは数値だけなので、連鎖の破れ（公式サイトの取得の誤り、足し忘れた後の調整）は数値が見つける。
pub fn check_current(db: &CardDb) -> Result<(), EnvironmentError> {
    check_chain(db, PATCHES)
}

/// `table`（古い順）を写しの上で新しい順に戻す。
/// 各変更の「変更後」は、そのカードの1つ新しい調整の「変更前」か、それが無ければ `db` の値と比べることになる。
fn check_chain(db: &CardDb, table: &[Patch]) -> Result<(), EnvironmentError> {
    let mut numbers = db.clone();
    for patch in table.iter().rev() {
        for change in patch.changes {
            undo_numbers(&mut numbers, patch.id, change)?;
        }
    }
    Ok(())
}

/// 能力か印刷された性質が変わった（`script: true`）のに古い版が登録されていない変更。
/// 古いパッチから順に並べる。
/// すべて登録すれば空になる。
///
/// `install_at` はその最初の変更で止まる（`MissingEnvironment`）。この関数で一覧全体を読む。
pub fn missing_environments() -> Vec<(Environment, CardId)> {
    let old_versions = environments();
    let mut missing = Vec::new();
    for patch in PATCHES {
        for change in patch.changes {
            if change.script && old_versions.get(patch.id, change.id).is_none() {
                missing.push((patch.id, change.id));
            }
        }
    }
    missing
}

/// `id` が `patch` より前に持っていた登録済みの古い版。
/// 無ければ戻すのを止める誤り（今の能力に古い番号を付けない）。
fn old_version(
    old_versions: &EnvironmentStore,
    patch: Environment,
    id: CardId,
) -> Result<&CardDef, EnvironmentError> {
    old_versions
        .get(patch, id)
        .ok_or(EnvironmentError::MissingEnvironment { patch, id })
}

/// `id` の古い能力と印刷された性質を今の版の上に書き込む。データと数値のパッチが持つ欄はそのまま。
fn write_old_script(
    db: &mut CardDb,
    patch: Environment,
    id: CardId,
    old: &CardDef,
) -> Result<(), EnvironmentError> {
    let Some(def) = db.get_mut(id) else {
        return Err(EnvironmentError::UnknownCard { patch, id });
    };
    // スクリプトが書き込む欄。名前・クラス・数値・`alt_forms` は写さない。
    def.abilities = old.abilities.clone();
    def.enhance = old.enhance.clone();
    def.keywords = old.keywords;
    def.rewrites = old.rewrites.clone();
    def.countdown = old.countdown;
    def.has_spellboost = old.has_spellboost;
    def.faith = old.faith;
    Ok(())
}

/// `table` の `after` のパッチを新しい順に。知らない id と重複は断る（壊れた連鎖を隠さない）。
fn newest_first<'a>(
    table: &'a [Patch],
    after: &[Environment],
) -> Result<Vec<&'a Patch>, EnvironmentError> {
    let mut patches: Vec<&'a Patch> = Vec::with_capacity(after.len());
    for &id in after {
        let Some(patch) = table.iter().find(|patch| patch.id == id) else {
            return Err(EnvironmentError::BadRequest {
                patch: id,
                reason: "unknown patch id",
            });
        };
        if patches.iter().any(|known| known.id == id) {
            return Err(EnvironmentError::BadRequest {
                patch: id,
                reason: "the same patch appears twice",
            });
        }
        patches.push(patch);
    }
    patches.sort_by_key(|patch| core::cmp::Reverse(patch.id));
    Ok(patches)
}

/// 1つの変更の「変更前」の数値を `db` に書き込む（先に「変更後」を確かめる）。
fn undo_numbers(
    db: &mut CardDb,
    patch: Environment,
    change: &CardChange,
) -> Result<(), EnvironmentError> {
    let Some(def) = db.get_mut(change.id) else {
        return Err(EnvironmentError::UnknownCard {
            patch,
            id: change.id,
        });
    };
    expect_numbers(patch, change, def)?;
    if let Some((before, _)) = change.cost {
        def.cost = before;
    }
    if let Some((before, _)) = change.atk {
        def.atk = before;
    }
    if let Some((before, _)) = change.life {
        def.life = before;
    }
    Ok(())
}

/// 1つの変更の「変更後」の数値を `def` と比べる（データが今持つ数値）。
fn expect_numbers(
    patch: Environment,
    change: &CardChange,
    def: &CardDef,
) -> Result<(), EnvironmentError> {
    let id = change.id;
    if let Some((_, after)) = change.cost {
        expect(patch, id, "cost", def.cost.to_string(), after.to_string())?;
    }
    if let Some((_, after)) = change.atk {
        expect(patch, id, "atk", def.atk.to_string(), after.to_string())?;
    }
    if let Some((_, after)) = change.life {
        expect(patch, id, "life", def.life.to_string(), after.to_string())?;
    }
    Ok(())
}

fn expect(
    patch: Environment,
    id: CardId,
    field: &'static str,
    found: String,
    expected: String,
) -> Result<(), EnvironmentError> {
    if found == expected {
        Ok(())
    } else {
        Err(EnvironmentError::Stale {
            patch,
            id,
            field,
            expected,
            found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_core::Keywords;

    const OLDER: Environment = Environment::new(1, 1);
    const MIDDLE: Environment = Environment::new(2, 1);
    const NEWER: Environment = Environment::new(3, 1);
    const CARD: CardId = CardId::new(7);

    /// 同じカードを3回変える表。
    /// 真ん中のパッチは数値だけ。
    /// コスト：1 → 2 → 3 → 4。
    /// 能力と性質は `OLDER` と `NEWER` で変わる。
    static TABLE: &[Patch] = &[
        Patch {
            id: OLDER,
            applied_on: "2000-01-01",
            data: DataStatus::Current,
            changes: &[CardChange::new(CARD).cost(1, 2).script_changed()],
        },
        Patch {
            id: MIDDLE,
            applied_on: "2000-02-01",
            data: DataStatus::Current,
            changes: &[CardChange::new(CARD).cost(2, 3)],
        },
        Patch {
            id: NEWER,
            applied_on: "2000-03-01",
            data: DataStatus::Current,
            changes: &[CardChange::new(CARD).cost(3, 4).script_changed()],
        },
    ];

    fn today() -> CardDb {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CARD,
            cost: 4,
            keywords: Keywords::WARD,
            ..CardDef::default()
        });
        db
    }

    /// `OLDER` の直前は【突進】と【スペルブースト時】、`NEWER` の直前は【疾走】を持つ。
    fn old_versions() -> EnvironmentStore {
        let mut store = EnvironmentStore::default();
        store
            .environment(OLDER, CARD.raw(), &[], Vec::new())
            .keywords(Keywords::RUSH)
            .spellboost();
        store
            .environment(NEWER, CARD.raw(), &[], Vec::new())
            .keywords(Keywords::STORM);
        store
    }

    fn undone(after: &[Environment]) -> (u8, Keywords) {
        let mut db = today();
        let patches = newest_first(TABLE, after).expect("known patches");
        undo_patches(&mut db, &patches, &old_versions()).expect("the chain holds");
        (db.get(CARD).cost, db.get(CARD).keywords)
    }

    #[test]
    fn a_card_changed_by_several_patches_checks_against_the_next_change() {
        assert_eq!(check_chain(&today(), TABLE), Ok(()));
        // 途中の調整の「変更前」が1つ古い調整の「変更後」とつながらない表は断る。
        static BROKEN: &[CardChange] = &[CardChange::new(CARD).cost(1, 9)];
        let broken = [
            Patch {
                id: OLDER,
                applied_on: "2000-01-01",
                data: DataStatus::Current,
                changes: BROKEN,
            },
            TABLE[1],
            TABLE[2],
        ];
        assert_eq!(
            check_chain(&today(), &broken),
            Err(EnvironmentError::Stale {
                patch: OLDER,
                id: CARD,
                field: "cost",
                expected: "9".to_string(),
                found: "2".to_string(),
            })
        );
    }

    #[test]
    fn undoing_some_of_the_patches_stops_at_that_version() {
        // 今の版。
        assert_eq!(undone(&[]), (4, Keywords::WARD));
        // `NEWER` を戻すと、その直前の写し。
        assert_eq!(undone(&[NEWER]), (3, Keywords::STORM));
        // 数値だけのパッチは、残っている写しを変えない。
        assert_eq!(undone(&[NEWER, MIDDLE]), (2, Keywords::STORM));
        // 最も古いパッチを戻すと、その写し。渡す順に頼らない。
        assert_eq!(undone(&[OLDER, NEWER, MIDDLE]), (1, Keywords::RUSH));
    }

    /// `TABLE` のうち `marked` に含まれるパッチだけに印を立てた表。
    fn marked(marked: &[Environment]) -> Vec<Patch> {
        TABLE
            .iter()
            .map(|patch| Patch {
                data: if marked.contains(&patch.id) {
                    DataStatus::Pending { before_texts: &[] }
                } else {
                    DataStatus::Current
                },
                ..*patch
            })
            .collect()
    }

    #[test]
    fn only_the_pending_patches_are_undone_for_the_fetched_data() {
        let as_fetched = |ids: &[Environment]| {
            let mut db = today();
            undo_pending(&mut db, &marked(ids), &old_versions()).expect("the chain holds");
            let def = db.get(CARD);
            (def.cost, def.keywords, def.has_spellboost)
        };
        assert_eq!(as_fetched(&[]), (4, Keywords::WARD, false));
        assert_eq!(as_fetched(&[NEWER]), (3, Keywords::STORM, false));
        assert_eq!(as_fetched(&[MIDDLE, NEWER]), (2, Keywords::STORM, false));
        assert_eq!(
            as_fetched(&[OLDER, MIDDLE, NEWER]),
            (1, Keywords::RUSH, true)
        );
    }

    #[test]
    fn a_pending_patch_under_a_newer_change_of_the_same_field_is_refused() {
        let mut db = today();
        assert_eq!(
            undo_pending(&mut db, &marked(&[MIDDLE]), &old_versions()),
            Err(EnvironmentError::Overlap {
                patch: MIDDLE,
                newer: NEWER,
                id: CARD,
                field: "cost",
            })
        );
    }

    #[test]
    fn each_old_version_answers_to_one_marked_change() {
        let store = environments();
        for (i, old) in store.entries.iter().enumerate() {
            let marked = PATCHES
                .iter()
                .filter(|patch| patch.id == old.patch)
                .flat_map(|patch| patch.changes)
                .filter(|change| change.id == old.def.id && change.script)
                .count();
            assert_eq!(
                marked,
                1,
                "{} card {}: an old version needs one change with script: true",
                old.patch,
                old.def.id.raw()
            );
            assert!(
                !store.entries[..i]
                    .iter()
                    .any(|earlier| earlier.patch == old.patch && earlier.def.id == old.def.id),
                "{} card {}: registered twice",
                old.patch,
                old.def.id.raw()
            );
        }
    }

    #[test]
    fn a_patch_names_a_card_once() {
        for patch in PATCHES {
            for (i, change) in patch.changes.iter().enumerate() {
                assert!(
                    !patch.changes[..i].iter().any(|c| c.id == change.id),
                    "{} names card {} twice",
                    patch.id,
                    change.id.raw()
                );
            }
        }
    }
}
