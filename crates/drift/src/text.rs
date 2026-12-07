//! カードの文面の食い違い。

use cardsim_cards::{GapMatch, Patch, TextFingerprints, open_text};
use cardsim_core::CardId;

use crate::types::{DriftDirection, TextDrift};

/// カードIDテーブルとデータの両方にあるカードの文面の食い違い。
/// 文面のフィンガープリントの表に無いカードは比べずに `None`。
pub(crate) fn text_drift(
    id: CardId,
    data: u64,
    texts: &TextFingerprints,
    patches: &[Patch],
) -> Option<TextDrift> {
    let table = texts.fingerprint(id)?;
    // 印の間は、取得したデータも文面のフィンガープリントの表も「変更前」のハッシュのまま。
    // それでもビルドは「変更後」のスクリプトを持つので、データが「変更前」と一致すればデータは古い。
    if open_text(patches, id).and_then(|text| text.matches(data)) == Some(GapMatch::Before) {
        return Some(TextDrift {
            table,
            data,
            direction: DriftDirection::Stale,
        });
    }
    if table == data {
        return None;
    }
    let script_changed = patches
        .iter()
        .flat_map(|patch| patch.changes.iter())
        .any(|change| change.id == id && change.script);
    Some(TextDrift {
        table,
        data,
        direction: if script_changed {
            DriftDirection::Stale
        } else {
            DriftDirection::Newer
        },
    })
}
