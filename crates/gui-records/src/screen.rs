//! 記録の画面に描くもの。gpui を使わない。
//!
//! 一覧の行と詳細の文をここで組み立て、`texts()` が画面の文字を全部返す。
//! 席・勝敗・並びの判断は `cardsim-app` が持ち、ここは `Labels` が返した文を並べるだけ。

use cardsim_app::{Labels, RecordCell, RecordId, RecordLibrary, RecordSummary, Seat};

use crate::Band;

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
        let kind = labels.record_kind_cell(summary);
        let own = labels.record_self_cell(summary);
        let seats = summary.players.each_ref().map(|player| RecordSeatCells {
            player: labels.record_player_cell(player),
            class: labels.record_class_cell(player),
            deck: labels.record_deck_cell(player),
        });
        let outcome = labels.record_outcome_cell(summary);
        let tags = labels.record_tags_cell(summary);
        let mut parts = vec![time.text.as_str(), &kind, &own.text];
        for seat in &seats {
            parts.extend([&seat.player, &seat.class, &seat.deck].map(|cell| cell.text.as_str()));
        }
        parts.extend([outcome.as_str(), &tags]);
        parts.retain(|part| !part.is_empty());
        let text = parts.join(" ");
        Self {
            id: summary.id,
            time,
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

/// 記録の画面に描くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordsScreen {
    pub labels: Labels,
    pub rows: Vec<RecordRow>,
    /// 選んでいる行（`rows` の添え字）。
    pub selected: Option<usize>,
    /// 選んだ記録の詳細（見出しと値）。
    pub summary: Option<Vec<(String, String)>>,
    /// ステータスバーの左に出す件数。
    pub count: String,
    /// 一覧を読めて、記録が1件も無いか。
    pub empty: bool,
    /// 一覧を読めなかった理由。読めるまで消えない帯に出す。
    pub read_error: Option<String>,
    /// 開けない・取り込めないときの帯。
    pub band: Option<Band>,
    /// 直前に取り込んだ結果。
    pub import_result: Option<String>,
}

impl RecordsScreen {
    /// 一覧と選択から、描くものを組み立てる。
    pub fn build(
        library: &RecordLibrary,
        selected: Option<RecordId>,
        band: Option<Band>,
        import_result: Option<String>,
        labels: Labels,
    ) -> Self {
        let rows: Vec<RecordRow> = library
            .records
            .iter()
            .map(|summary| RecordRow::of(summary, labels))
            .collect();
        let selected = selected.and_then(|id| rows.iter().position(|row| row.id == id));
        let summary = selected.map(|index| labels.record_summary_lines(&library.records[index]));
        Self {
            labels,
            rows,
            selected,
            summary,
            count: labels.record_count(library.records.len()),
            empty: library.records.is_empty() && library.error.is_none(),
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
            labels.column_kind().to_string(),
            labels.column_self().to_string(),
            labels.seat(Seat::First).to_string(),
            labels.seat(Seat::Second).to_string(),
            labels.column_class().to_string(),
            labels.column_deck().to_string(),
            labels.column_result().to_string(),
            labels.column_tags().to_string(),
            self.count.clone(),
        ];
        if self.empty {
            texts.push(labels.records_empty().to_string());
        }
        texts.extend(self.rows.iter().map(|row| row.text.clone()));
        texts.push(labels.record_summary_heading().to_string());
        match &self.summary {
            Some(lines) => texts.extend(
                lines
                    .iter()
                    .flat_map(|(heading, value)| [heading.clone(), value.clone()]),
            ),
            None => texts.push(labels.record_choose().to_string()),
        }
        texts.extend(
            self.read_error
                .iter()
                .map(|error| labels.records_unreadable(error)),
        );
        texts.extend(self.band.iter().flat_map(|band| band.lines.iter().cloned()));
        texts.extend(self.import_result.iter().cloned());
        texts
    }
}
