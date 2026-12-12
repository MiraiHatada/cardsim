//! 記録の画面に描くもの。gpui を使わない。
//!
//! 一覧の行と詳細の欄をここで組み立て、`texts()` が画面の文字を全部返す。
//! 席・勝敗・並びの判断は `cardsim-app` が持ち、ここは `Labels` が返した文を並べるだけ。

use cardsim_app::{
    DeckId, DeckVersionId, Labels, MatchKind, PlayerId, PlayerName, RecordCell, RecordFilter,
    RecordFilterChoices, RecordId, RecordLibrary, RecordSummary, Seat,
};

use crate::Band;

mod filter;

pub use filter::{FilterField, FilterItem, FilterKind, FilterPanel, FilterSlot, FilterValue};

/// 一覧の、席ごとの欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSeatCells {
    pub player: RecordCell,
    pub class: RecordCell,
    pub deck: RecordCell,
}

/// 一覧の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordRow {
    pub id: RecordId,
    /// 日時。対戦した時刻が無ければ入れた時刻で、薄い色で出す。
    pub time: RecordCell,
    /// 記録の名前。付いていなければ空。
    pub name: String,
    pub kind: String,
    /// 自分の席。決まらなければ「×」を薄い色で出す。
    pub own: RecordCell,
    /// 先攻・後攻の順。
    pub seats: [RecordSeatCells; 2],
    pub outcome: String,
    /// 自分が勝ったか。勝敗の色を決める。自分の席が決まらない行は色を付けない。
    pub self_won: Option<bool>,
    pub tags: String,
    /// 行の全部の文字。アクセシビリティ名と `texts()` が使う。
    pub text: String,
}

impl RecordRow {
    fn of(summary: &RecordSummary, labels: Labels) -> Self {
        let time = labels.record_time_cell(summary);
        let name = labels.record_name_cell(summary);
        let kind = labels.record_kind_cell(summary);
        let own = labels.record_self_cell(summary);
        let seats = summary.players.each_ref().map(|player| RecordSeatCells {
            player: labels.record_player_cell(player),
            class: labels.record_class_cell(player),
            deck: labels.record_deck_cell(player),
        });
        let outcome = labels.record_outcome_cell(summary);
        let tags = labels.record_tags_cell(summary);
        let mut parts = vec![time.text.as_str(), &name, &kind, &own.text];
        for seat in &seats {
            parts.extend([&seat.player, &seat.class, &seat.deck].map(|cell| cell.text.as_str()));
        }
        parts.extend([outcome.as_str(), &tags]);
        parts.retain(|part| !part.is_empty());
        let text = parts.join(" ");
        Self {
            id: summary.id,
            time,
            name,
            kind,
            own,
            seats,
            outcome,
            self_won: summary.self_won(),
            tags,
            text,
        }
    }
}

/// 詳細の、席ごとの欄。直せる値と、選ぶ欄に出す今の値を持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSeatDetail {
    /// 当てたプレイヤー。当てていなければ `None`。
    pub player_id: Option<PlayerId>,
    /// プレイヤーの選ぶ欄に出す文。決めていない席（原文の名前を出すときも）は薄い色。
    pub player: RecordCell,
    pub class: RecordCell,
    /// デッキの選ぶ欄に出す文。結んでいない席（原文の名前を出すときも）は薄い色。
    pub deck: RecordCell,
    /// 結んだデッキ。結んでいなければ `None`。
    pub deck_id: Option<DeckId>,
    /// 結んだデッキの版。結んでいなければ `None`。
    pub version_id: Option<DeckVersionId>,
    pub version_number: Option<u32>,
    /// 操作の担当。読むだけ。`agent` の語は日本語の呼び名にして持つ。
    pub agent: String,
}

/// 選んだ記録の詳細。上は読むだけの事実、下は直せる欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordDetail {
    pub id: RecordId,
    /// 読むだけの事実（見出しと値）。
    pub facts: Vec<(String, String)>,
    pub name: Option<String>,
    pub kind: MatchKind,
    /// 先攻・後攻の順。
    pub seats: [RecordSeatDetail; 2],
    /// 付いているタグ。文字列の昇順。
    pub tags: Vec<String>,
    pub memo: String,
}

impl RecordDetail {
    fn of(summary: &RecordSummary, labels: Labels) -> Self {
        let seats = std::array::from_fn(|index| {
            let player = &summary.players[index];
            let player_cell = match player.player_id {
                Some(PlayerId::SELF) => RecordCell {
                    text: labels.record_self().to_string(),
                    muted: false,
                },
                Some(_) => labels.record_player_cell(player),
                None => match &player.name {
                    PlayerName::Named(name) => RecordCell {
                        text: labels.record_unbound_hint(name),
                        muted: true,
                    },
                    _ => RecordCell {
                        text: labels.record_player_none().to_string(),
                        muted: true,
                    },
                },
            };
            // 版の番号は隣の版の欄が出すので、デッキの欄は名前だけ。
            let deck_cell = match &player.deck_version {
                Some(link) => RecordCell {
                    text: link.deck_name.clone(),
                    muted: false,
                },
                None => match player.deck_name.as_deref() {
                    Some(name) if !name.trim().is_empty() => RecordCell {
                        text: labels.record_unbound_hint(name),
                        muted: true,
                    },
                    _ => RecordCell {
                        text: labels.record_blank().to_string(),
                        muted: true,
                    },
                },
            };
            let version = player
                .deck_version
                .as_ref()
                .map(|link| (link.deck_id, link.version_id, link.number));
            RecordSeatDetail {
                player_id: player.player_id,
                player: player_cell,
                class: labels.record_class_cell(player),
                deck: deck_cell,
                deck_id: version.map(|(deck, _, _)| deck),
                version_id: version.map(|(_, version, _)| version),
                version_number: version.map(|(_, _, number)| number),
                agent: labels.agent_name(&player.agent),
            }
        });
        Self {
            id: summary.id,
            facts: labels.record_facts(summary),
            name: summary.name.clone(),
            kind: summary.match_kind,
            seats,
            tags: summary.tags.clone(),
            memo: summary.memo.clone(),
        }
    }
}

/// 一覧を作るときの、絞り込みの状態。
pub struct ScreenFilter<'a> {
    pub filter: &'a RecordFilter,
    pub choices: &'a RecordFilterChoices,
    pub open: bool,
    /// 期間の基準の時刻（UNIXの秒）。
    pub now: i64,
}

/// 記録の画面に描くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordsScreen {
    pub labels: Labels,
    pub rows: Vec<RecordRow>,
    /// 選んでいる行（`rows` の添え字）。
    pub selected: Option<usize>,
    /// 選んだ記録の詳細。選んでいなければ `None`。
    pub detail: Option<RecordDetail>,
    /// ステータスバーの左に出す、全部の記録の件数。
    pub count: String,
    /// 一覧の見出しに出す、絞り込んだ後の件数。
    pub list_count: String,
    /// ステータスバーの、絞り込んだ後の件数。条件が効いていないときは `None`。
    pub filtered_count: Option<String>,
    /// 一覧を読めて、記録が1件も無いか。
    pub empty: bool,
    /// 条件に適合する記録が1件も無いか。
    pub no_matches: bool,
    /// 絞り込みの欄。
    pub filter: FilterPanel,
    /// 一覧を読めなかった理由。読めるまで消えない帯に出す。
    pub read_error: Option<String>,
    /// 開けない・取り込めない・保存できないときの帯。
    pub band: Option<Band>,
    /// 直前に取り込んだ結果。
    pub import_result: Option<String>,
}

impl RecordsScreen {
    /// 一覧と選択から、描くものを組み立てる。
    pub fn build(
        library: &RecordLibrary,
        screen_filter: &ScreenFilter<'_>,
        selected: Option<RecordId>,
        band: Option<Band>,
        import_result: Option<String>,
        labels: Labels,
    ) -> Self {
        let filter = screen_filter.filter;
        let filtered: Vec<&RecordSummary> = library
            .records
            .iter()
            .filter(|summary| filter.matches(summary, screen_filter.now))
            .collect();
        let row_count = filtered.len();
        let rows: Vec<RecordRow> = filtered
            .iter()
            .map(|summary| RecordRow::of(summary, labels))
            .collect();
        let selected = selected.and_then(|id| rows.iter().position(|row| row.id == id));
        let detail = selected.map(|index| {
            let id = rows[index].id;
            let summary = library
                .records
                .iter()
                .find(|summary| summary.id == id)
                .expect("a row comes from the library");
            RecordDetail::of(summary, labels)
        });
        Self {
            labels,
            rows,
            selected,
            detail,
            count: labels.record_count(library.records.len()),
            list_count: labels.record_count(row_count),
            filtered_count: (!filter.is_empty()).then(|| labels.record_filtered_count(row_count)),
            empty: library.records.is_empty() && library.error.is_none(),
            no_matches: !library.records.is_empty() && library.error.is_none() && row_count == 0,
            filter: FilterPanel::of(filter, screen_filter.choices, screen_filter.open, labels),
            read_error: library.error.clone(),
            band,
            import_result,
        }
    }

    /// 描く文字を全部返す。テストと `gui-ctl state` が読む。
    pub fn texts(&self) -> Vec<String> {
        let labels = self.labels;
        let mut texts = vec![
            labels.open_record().to_string(),
            labels.import_kamo().to_string(),
            labels.column_time().to_string(),
            labels.column_name().to_string(),
            labels.column_kind().to_string(),
            labels.column_self().to_string(),
            labels.seat(Seat::First).to_string(),
            labels.seat(Seat::Second).to_string(),
            labels.column_class().to_string(),
            labels.column_deck().to_string(),
            labels.column_result().to_string(),
            labels.column_tags().to_string(),
            self.count.clone(),
            self.list_count.clone(),
        ];
        texts.extend(self.filter.texts());
        texts.extend(self.filtered_count.iter().cloned());
        if self.empty {
            texts.push(labels.records_empty().to_string());
        }
        if self.no_matches {
            texts.push(labels.record_filter_no_matches().to_string());
        }
        texts.extend(self.rows.iter().map(|row| row.text.clone()));
        texts.push(labels.record_summary_heading().to_string());
        match &self.detail {
            Some(detail) => {
                texts.extend(
                    detail
                        .facts
                        .iter()
                        .flat_map(|(heading, value)| [heading.clone(), value.clone()]),
                );
                texts.push(labels.column_name().to_string());
                if let Some(name) = &detail.name {
                    texts.push(name.clone());
                }
                texts.push(labels.record_name_placeholder().to_string());
                texts.push(labels.column_kind().to_string());
                texts.push(labels.match_kind(detail.kind).to_string());
                for (index, seat) in detail.seats.iter().enumerate() {
                    texts.push(
                        labels
                            .seat(if index == 0 {
                                Seat::First
                            } else {
                                Seat::Second
                            })
                            .to_string(),
                    );
                    texts.push(seat.player.text.clone());
                    texts.push(seat.class.text.clone());
                    texts.push(seat.deck.text.clone());
                    if let Some(number) = seat.version_number {
                        texts.push(labels.record_version_choice(number));
                    }
                    texts.push(seat.agent.clone());
                }
                texts.push(labels.column_tags().to_string());
                texts.extend(detail.tags.iter().cloned());
                texts.push(labels.record_tag_add_placeholder().to_string());
                texts.push(labels.record_memo_heading().to_string());
                texts.push(detail.memo.clone());
                texts.push(labels.record_player_none().to_string());
                texts.push(labels.record_player_unknown().to_string());
                texts.push(labels.record_player_new().to_string());
                texts.push(labels.record_version().to_string());
            }
            None => texts.push(labels.record_choose().to_string()),
        }
        if let Some(error) = &self.read_error {
            texts.push(labels.band_line(labels.records_unreadable(), error));
        }
        if let Some(band) = &self.band {
            texts.extend(band.texts(labels));
        }
        texts.extend(self.import_result.iter().cloned());
        texts
    }
}
