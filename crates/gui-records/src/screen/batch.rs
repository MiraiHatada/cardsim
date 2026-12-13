//! 2件以上を選んだときの「まとめて直す」欄の表示データ。
//!
//! 選んだ記録の要約と、選ぶ欄の選択肢から作る。数は `cardsim-app` の [`cardsim_app::BulkSummary`] が持つ。

use cardsim_app::{
    BulkSummary, BulkTag, DeckChoice, DeckId, DeckVersionId, Labels, LocalTime, MatchKind,
    RecordSummary,
};

/// まとめて直す欄に出すデッキ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkDeck {
    pub id: DeckId,
    pub name: String,
}

/// まとめて直す欄に出すデッキの版。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkVersion {
    pub id: DeckVersionId,
    pub number: u32,
}

/// まとめて直す欄に並べる記録のIDの数。これを超えた分は数だけ言う。
const SHOWN_IDS: usize = 5;

/// 右の欄に出す、まとめて直すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkPanel {
    /// 選んだ記録の数。
    pub count: usize,
    /// 読むだけの事実（見出しと値）。
    pub facts: Vec<(String, String)>,
    /// 「自分」の席がある記録の数。
    pub self_seats: usize,
    /// 選んだ記録の対戦の種類が全部同じなら、その種類。
    pub kind: Option<MatchKind>,
    /// 自分のデッキの選択肢。
    pub decks: Vec<BulkDeck>,
    /// 選んだ記録の自分の席が全部結んでいるデッキ。
    pub deck: Option<DeckId>,
    /// 選んだデッキの版の選択肢。
    pub versions: Vec<BulkVersion>,
    /// 選んだ記録の自分の席が全部結んでいる版。
    pub version: Option<DeckVersionId>,
    /// 付いているタグと、そのタグが付いている記録の数。
    pub tags: Vec<BulkTag>,
}

impl BulkPanel {
    /// 選んだ記録から、まとめて直す欄の表示データを作る。
    ///
    /// 種類と自分のデッキとその版は要約が持つ。
    pub fn of(
        labels: Labels,
        records: &[&RecordSummary],
        summary: &BulkSummary,
        decks: &[DeckChoice],
    ) -> Self {
        let ids: Vec<String> = records
            .iter()
            .take(SHOWN_IDS)
            .map(|record| labels.record_number(&record.id.to_string()))
            .collect();
        let more = records.len().saturating_sub(SHOWN_IDS);
        let played = played_range(records);
        let played_text = match played {
            Some((from, to)) => labels.record_date_range(from, to),
            None => labels.record_blank().to_string(),
        };
        let deck = summary
            .self_deck
            .filter(|id| decks.iter().any(|choice| choice.id == *id));
        let versions: Vec<BulkVersion> = deck
            .and_then(|id| decks.iter().find(|candidate| candidate.id == id))
            .map(|choice| {
                choice
                    .versions
                    .iter()
                    .map(|version| BulkVersion {
                        id: version.id,
                        number: version.number,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let version = summary
            .self_version
            .filter(|id| versions.iter().any(|candidate| candidate.id == *id));
        Self {
            count: summary.records,
            facts: vec![
                (
                    labels.record_number_heading().to_string(),
                    labels.record_bulk_ids(&ids, more),
                ),
                (labels.record_played_heading().to_string(), played_text),
            ],
            self_seats: summary.self_seats,
            kind: summary.kind,
            decks: decks
                .iter()
                .map(|deck| BulkDeck {
                    id: deck.id,
                    name: deck.name.clone(),
                })
                .collect(),
            deck,
            versions,
            version,
            tags: summary.tags.clone(),
        }
    }

    /// 種類の欄の見出し。値が揃えばその種類、揃わなければ「複数の値」。
    pub fn kind_label(&self, labels: Labels) -> String {
        match self.kind {
            Some(kind) => labels.match_kind(kind).to_string(),
            None => labels.record_bulk_mixed().to_string(),
        }
    }

    /// 自分のデッキの欄の見出し。値が揃えばそのデッキ名、揃わなければ「複数の値」。
    ///
    /// 自分の席がある記録が無ければ空。欄は薄くして、下の文で自分の席が無いと言う。
    pub fn deck_label(&self, labels: Labels) -> String {
        if self.self_seats == 0 {
            return String::new();
        }
        match self.deck {
            Some(id) => self
                .decks
                .iter()
                .find(|deck| deck.id == id)
                .map(|deck| deck.name.clone())
                .unwrap_or_default(),
            None => labels.record_bulk_mixed().to_string(),
        }
    }

    /// 版の欄の見出し。版が揃えばその番号。デッキが揃って版が揃わなければ「複数の値」、デッキが揃わなければ空。
    pub fn version_label(&self, labels: Labels) -> String {
        if self.deck.is_none() {
            return String::new();
        }
        let Some(version) = self.version else {
            return labels.record_bulk_mixed().to_string();
        };
        self.versions
            .iter()
            .find(|candidate| candidate.id == version)
            .map(|version| labels.record_version_choice(version.number))
            .unwrap_or_default()
    }
}

/// 選んだ記録の対戦日時の範囲。対戦日時の無い記録は数えない。
fn played_range<'a>(records: &'a [&'a RecordSummary]) -> Option<(&'a LocalTime, &'a LocalTime)> {
    let mut played: Vec<(i64, &LocalTime)> = records
        .iter()
        .filter_map(|record| Some((record.played_at_seconds?, record.played_at.as_ref()?)))
        .collect();
    played.sort_by_key(|(seconds, _)| *seconds);
    let first = played.first()?;
    let last = played.last()?;
    Some((first.1, last.1))
}
