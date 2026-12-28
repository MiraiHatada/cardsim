//! 盤面のカードの表示領域とカードIDの判定。
//!
//! [`crate::board_read`] が検出した領域の絵を [`crate::gallery`] の見本と照合する。
//! 照合点と絵の位置・向き・倍率が基準を満たし、種類や超進化の認識結果と矛盾しなければカードIDを返す。
//! 同定したカードから種類を、照合した絵から進化の有無を決める。
//!
//! 1080pでの表示領域は約165×235px。楕円形のカードフレームと装飾を含む。
//! 領域の上部に絵があり、下部には攻撃力と体力のバッジが重なる。

use std::collections::BTreeSet;

use cardsim_cards::CardIdTable;
use cardsim_core::{CardDef, CardId, CardKind};
use cardsim_nerve::{BoardKind, Unidentified};
use image::RgbaImage;

use crate::gallery::{Gallery, Look};
use crate::identify::{ANSWER_INLIERS, Matched, NO_MATCH_INLIERS};

/// 画像のピクセル座標で表した軸平行矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn center(&self) -> (f32, f32) {
        (
            f32::midpoint(self.x0, self.x1),
            f32::midpoint(self.y0, self.y1),
        )
    }

    /// `self` の矩形を下辺の中点を基準に `scale` 倍したもの。
    #[must_use]
    pub fn scaled_from_bottom(&self, scale: f32) -> Rect {
        let cx = f32::midpoint(self.x0, self.x1);
        let h = self.height() * scale;
        let w = self.width() * scale;
        Rect {
            x0: cx - w / 2.0,
            y0: self.y1 - h,
            x1: cx + w / 2.0,
            y1: self.y1,
        }
    }
}

/// 盤面の自分側／相手側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Me,
    Enemy,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Me => "me",
            Side::Enemy => "enemy",
        }
    }

    pub fn parse(s: &str) -> Option<Side> {
        match s {
            "me" => Some(Side::Me),
            "enemy" => Some(Side::Enemy),
            _ => None,
        }
    }
}

/// カードの表示領域の縦横比（幅／高さ）。
pub const SLOT_ASPECT: f32 = 165.0 / 235.0;

/// 照合に使う絵の領域。カードの表示領域に対する相対座標。
/// 下部の攻撃力と体力のバッジが重ならないよう、バッジの上で切り取る。
const ART_AREA: Rect = Rect {
    x0: 0.06,
    y0: 0.06,
    x1: 0.94,
    y1: 0.66,
};

/// 盤面の絵の回転の上限（度）。盤面のカードの絵は傾かない。
const MAX_ROTATION: f32 = 5.0;
/// 盤面の絵の拡大率の範囲。公式画像の画素から1080pの画面の画素への倍率。
const SCALE_RANGE: [f32; 2] = [0.3, 1.8];
/// 表示領域の中心から絵の中心までのずれの上限（領域の幅と高さに対する比）。
/// 絵の位置はカードごとに異なり、中心が表示領域の外に出ることもある。
const MAX_OFFSET: f32 = 0.75;

/// カードの表示領域 `rect` から、フレーム・光・球を測る矩形を作る。
///
/// フレーム・光・球の走査位置は、攻撃力と体力のバッジの重心から推定した矩形に合わせてある。
/// バッジの重心は数字によってずれる。1080pで測ったずれの中央値を使い、矩形を広げて上に寄せる。
#[must_use]
pub fn overlay_rect(rect: &Rect, side: Side) -> Rect {
    let (x0, y0, width) = overlay_origin(rect, side);
    Rect {
        x0,
        y0,
        x1: x0 + width,
        y1: y0 + width / SLOT_ASPECT,
    }
}

/// [`overlay_rect`] の左上の角と幅。右端と左端の差から幅を求めると丸め誤差が生じるので、計算に使った幅を返す。
pub(crate) fn overlay_origin(rect: &Rect, side: Side) -> (f32, f32, f32) {
    let (rise, grow) = match side {
        Side::Enemy => (2.9, 4.7),
        Side::Me => (4.1, 5.6),
    };
    let width = rect.width() * ((165.0 + grow) / 165.0);
    let y0 = rect.y0 - rect.height() * (rise / 235.0);
    (rect.x0, y0, width)
}

/// 盤面のカードの同定結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// 答えたカードまたは同定できなかった理由。
    pub card: Result<Answered, Unidentified>,
    /// 相似変換で対応した特徴の数。対応する見本がなければ0。
    pub inliers: u32,
}

/// 同定したカードのIDと種類、照合した絵から判定した進化の有無。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    pub id: CardId,
    pub kind: BoardKind,
    /// フォロワーは合った絵が進化後かどうか。アミュレットは `None`。
    pub evolved: Option<bool>,
}

/// 同定結果から枠の種類と進化の有無を返す。
/// 同定できなかった枠の種類は数字の欄から読んだ `read` を使い、超進化と読めた枠だけ進化済みとする。
#[must_use]
pub fn kind_and_evolved(
    identity: Option<Identity>,
    read: Option<BoardKind>,
    super_evolved: bool,
) -> (Option<BoardKind>, Option<bool>) {
    match identity.and_then(|identity| identity.card.ok()) {
        Some(answered) => (Some(answered.kind), answered.evolved),
        None => (read, super_evolved.then_some(true)),
    }
}

/// 照合に使う画素の矩形 `[x0, y0, x1, y1]`。
fn art_pixels(rect: &Rect) -> [u32; 4] {
    let at = |origin: f32, span: f32, part: f32| (origin + span * part).round().max(0.0) as u32;
    [
        at(rect.x0, rect.width(), ART_AREA.x0),
        at(rect.y0, rect.height(), ART_AREA.y0),
        at(rect.x0, rect.width(), ART_AREA.x1),
        at(rect.y0, rect.height(), ART_AREA.y1),
    ]
}

/// 表示領域 `rect` の絵を照合し、盤面のカードとして判定する。
/// `kind` は数字の欄から読んだ種類、`super_evolved` は盤面の並びから判定した超進化の有無。
pub fn identify_card(
    frame: &RgbaImage,
    rect: &Rect,
    kind: Option<BoardKind>,
    super_evolved: bool,
    gallery: &Gallery,
    cards: &CardIdTable,
) -> Identity {
    identify_card_with_match(frame, rect, kind, super_evolved, gallery, cards).0
}

/// [`identify_card`] の結果と、照合で最も点が高かった見本。
pub fn identify_card_with_match(
    frame: &RgbaImage,
    rect: &Rect,
    kind: Option<BoardKind>,
    super_evolved: bool,
    gallery: &Gallery,
    cards: &CardIdTable,
) -> (Identity, Option<Matched>) {
    let matched = gallery.identify(frame, art_pixels(rect));
    let scale = crate::layout::Place::new(frame.width(), frame.height()).scale;
    let identity = judge(matched.as_ref(), rect, scale, kind, super_evolved, cards);
    (identity, matched)
}

/// 照合結果からカードIDを判定する。`screen` は1080pに対する画面の倍率。
///
/// カードの位置は検出済みなので、点が低ければ合う見本が無いと判定する。
/// 点が高くても、絵の置かれ方が基準を外れるか、認識した種類や超進化と矛盾すればIDを返さない。
fn judge(
    matched: Option<&Matched>,
    rect: &Rect,
    screen: f32,
    kind: Option<BoardKind>,
    super_evolved: bool,
    cards: &CardIdTable,
) -> Identity {
    let inliers = matched.map_or(0, |m| m.inliers);
    let card = match matched {
        Some(m) if inliers >= ANSWER_INLIERS && placed(m, rect, screen) => cards
            .get(m.card)
            .and_then(|def| on_board(def, m.look, kind, super_evolved, cards))
            .ok_or(Unidentified::Unclear),
        _ if inliers <= NO_MATCH_INLIERS => Err(Unidentified::NoMatch),
        _ => Err(Unidentified::Unclear),
    };
    Identity { card, inliers }
}

/// 置き方が盤面の絵としてありえるか。
fn placed(matched: &Matched, rect: &Rect, screen: f32) -> bool {
    let [x, y] = matched.center;
    let scale = matched.scale / screen;
    let (cx, cy) = rect.center();
    matched.rotation.abs() <= MAX_ROTATION
        && (x - cx).abs() <= MAX_OFFSET * rect.width()
        && (y - cy).abs() <= MAX_OFFSET * rect.height()
        && (SCALE_RANGE[0]..=SCALE_RANGE[1]).contains(&scale)
}

/// `def` の【結晶】の形（`alt_forms` のうちアミュレットのもの）。
fn crystal_form(def: &CardDef, cards: &CardIdTable) -> Option<CardId> {
    def.alt_forms.iter().copied().find(|&form| {
        cards
            .get(form)
            .is_some_and(|form| form.kind == CardKind::Amulet)
    })
}

/// カードIDテーブルにある【結晶】の形のID。本体と絵が同じため、見本と索引から除く。
pub(crate) fn crystal_forms(cards: &CardIdTable) -> BTreeSet<CardId> {
    cards
        .iter()
        .filter_map(|card| crystal_form(&card.def, cards))
        .collect()
}

/// 照合したカード `def` と絵の種別 `look` を、種類 `kind` と超進化の認識結果に照らして、場のカードを決める。
/// 照合結果と認識結果が矛盾すれば答えない。
/// 【結晶】の形は枠の違う画像があっても本体の進化前と絵が同じなので、見本に入れない。
/// 本体の進化前の絵に一致し、枠の種類がアミュレットなら【結晶】の形のIDを返す。
/// 【結晶】を持つカードで種類が読めないときは、進化後の絵なら本体と答える。進化前の絵では本体と結晶の形を区別できない。
fn on_board(
    def: &CardDef,
    look: Look,
    kind: Option<BoardKind>,
    super_evolved: bool,
    cards: &CardIdTable,
) -> Option<Answered> {
    // 超進化したフォロワーには進化後の絵が表示される。
    if super_evolved && look == Look::Normal {
        return None;
    }
    let crystal = crystal_form(def, cards);
    let (id, kind) = match (def.kind, kind) {
        (CardKind::Follower, Some(BoardKind::Follower)) => (def.id, BoardKind::Follower),
        // 結晶の形は進化しないので、進化後の絵には合わない。
        (CardKind::Follower, Some(BoardKind::Amulet)) if look == Look::Normal => {
            (crystal?, BoardKind::Amulet)
        }
        (CardKind::Follower, None) if crystal.is_none() || look == Look::Evolved => {
            (def.id, BoardKind::Follower)
        }
        (CardKind::Amulet, Some(BoardKind::Amulet) | None) => (def.id, BoardKind::Amulet),
        _ => return None,
    };
    let evolved = (kind == BoardKind::Follower).then_some(look == Look::Evolved);
    Some(Answered { id, kind, evolved })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIGHTER: u32 = 10_001_110;
    const AMULET: u32 = 90_021_210;
    const CRYSTAL_FOLLOWER: u32 = 10_661_110;
    const CRYSTAL_FORM: u32 = 10_661_112;
    const ACCELERATE_FOLLOWER: u32 = 10_671_110;

    const RECT: Rect = Rect {
        x0: 100.0,
        y0: 200.0,
        x1: 265.0,
        y1: 435.0,
    };

    /// 置かれ方が基準を満たす照合結果。点は `inliers`。
    fn matched(card: u32, inliers: u32) -> Matched {
        Matched {
            sample: 0,
            card: CardId::new(card),
            look: Look::Normal,
            inliers,
            scale: 0.7,
            rotation: 0.0,
            center: [180.0, 320.0],
            size: [530.0, 687.0],
        }
    }

    fn judged(matched: Option<Matched>, kind: Option<BoardKind>, super_evolved: bool) -> Identity {
        let cards = cardsim_cards::card_id_table();
        judge(matched.as_ref(), &RECT, 1.0, kind, super_evolved, &cards)
    }

    fn answer(matched: Option<Matched>, kind: Option<BoardKind>) -> Result<u32, Unidentified> {
        judged(matched, kind, false)
            .card
            .map(|answered| answered.id.raw())
    }

    /// 進化後の絵に合った照合結果。
    fn evolved_art(card: u32) -> Matched {
        Matched {
            look: Look::Evolved,
            ..matched(card, 100)
        }
    }

    #[test]
    fn the_score_decides_between_an_answer_no_match_and_unclear() {
        let follower = Some(BoardKind::Follower);
        assert_eq!(answer(Some(matched(FIGHTER, 20)), follower), Ok(FIGHTER));
        for inliers in [19, 11] {
            assert_eq!(
                answer(Some(matched(FIGHTER, inliers)), follower),
                Err(Unidentified::Unclear),
                "{inliers}"
            );
        }
        assert_eq!(
            answer(Some(matched(FIGHTER, 10)), follower),
            Err(Unidentified::NoMatch)
        );
        assert_eq!(answer(None, follower), Err(Unidentified::NoMatch));
    }

    #[test]
    fn a_placement_that_a_board_card_cannot_have_is_unclear() {
        let good = matched(FIGHTER, 100);
        let follower = Some(BoardKind::Follower);
        for bad in [
            Matched {
                rotation: 6.0,
                ..good
            },
            Matched {
                rotation: -6.0,
                ..good
            },
            Matched {
                scale: 0.29,
                ..good
            },
            Matched {
                scale: 1.81,
                ..good
            },
            // 表示領域の中心 `(182.5, 317.5)` から横または縦のずれが上限を超える。
            Matched {
                center: [310.0, 320.0],
                ..good
            },
            Matched {
                center: [180.0, 140.0],
                ..good
            },
        ] {
            assert_eq!(
                answer(Some(bad), follower),
                Err(Unidentified::Unclear),
                "{bad:?}"
            );
        }
        // 絵をずらして出すカードでは、中心が表示領域の外に出る。
        let panned = Matched {
            center: [90.0, 455.0],
            ..good
        };
        assert_eq!(answer(Some(panned), follower), Ok(FIGHTER));
    }

    #[test]
    fn the_read_kind_must_agree_with_the_card() {
        let follower = Some(BoardKind::Follower);
        let amulet = Some(BoardKind::Amulet);
        let unclear = Err(Unidentified::Unclear);
        for (card, kind, expected) in [
            (FIGHTER, follower, Ok(FIGHTER)),
            (FIGHTER, None, Ok(FIGHTER)),
            (FIGHTER, amulet, unclear),
            (AMULET, amulet, Ok(AMULET)),
            (AMULET, None, Ok(AMULET)),
            (AMULET, follower, unclear),
            // 【結晶】で出たアミュレットは本体の絵に合う。
            (CRYSTAL_FOLLOWER, amulet, Ok(CRYSTAL_FORM)),
            (CRYSTAL_FOLLOWER, follower, Ok(CRYSTAL_FOLLOWER)),
            (CRYSTAL_FOLLOWER, None, unclear),
            // 【アクセラレート】の形はスペルで、場に出ない。
            (ACCELERATE_FOLLOWER, amulet, unclear),
            (ACCELERATE_FOLLOWER, None, Ok(ACCELERATE_FOLLOWER)),
        ] {
            assert_eq!(
                answer(Some(matched(card, 100)), kind),
                expected,
                "{card} {kind:?}"
            );
        }
    }

    #[test]
    fn the_answered_card_and_art_decide_the_kind_and_the_evolution() {
        use BoardKind::{Amulet, Follower};
        let normal = |card| matched(card, 100);
        for (art, read, super_evolved, expected) in [
            (
                normal(FIGHTER),
                Some(Follower),
                false,
                (Follower, Some(false)),
            ),
            // 数字の欄で種類が読めなくても、カードが決まれば種類と進化が決まる。
            (normal(FIGHTER), None, false, (Follower, Some(false))),
            (
                evolved_art(FIGHTER),
                Some(Follower),
                false,
                (Follower, Some(true)),
            ),
            (evolved_art(FIGHTER), None, false, (Follower, Some(true))),
            (
                evolved_art(FIGHTER),
                Some(Follower),
                true,
                (Follower, Some(true)),
            ),
            // 結晶の形は進化しないので、種類が読めなくても本体と分かる。
            (
                evolved_art(CRYSTAL_FOLLOWER),
                None,
                false,
                (Follower, Some(true)),
            ),
            (normal(AMULET), None, false, (Amulet, None)),
            (
                normal(CRYSTAL_FOLLOWER),
                Some(Amulet),
                false,
                (Amulet, None),
            ),
            (
                evolved_art(CRYSTAL_FOLLOWER),
                Some(Follower),
                false,
                (Follower, Some(true)),
            ),
        ] {
            let identity = judged(Some(art), read, super_evolved);
            assert_eq!(
                kind_and_evolved(Some(identity), read, super_evolved),
                (Some(expected.0), expected.1),
                "{art:?} {read:?} {super_evolved}"
            );
        }
    }

    /// 結晶の形のIDは返さない。
    #[test]
    fn the_evolved_art_of_a_crystal_follower_answers_the_follower_itself() {
        for read in [Some(BoardKind::Follower), None] {
            assert_eq!(
                answer(Some(evolved_art(CRYSTAL_FOLLOWER)), read),
                Ok(CRYSTAL_FOLLOWER),
                "{read:?}"
            );
        }
    }

    #[test]
    fn a_super_evolved_slot_that_matches_the_unevolved_art_is_unclear() {
        for read in [Some(BoardKind::Follower), None] {
            assert_eq!(
                judged(Some(matched(FIGHTER, 100)), read, true).card,
                Err(Unidentified::Unclear),
                "{read:?}"
            );
        }
    }

    #[test]
    fn an_amulet_that_matches_the_evolved_art_of_a_crystal_follower_is_unclear() {
        let identity = judged(
            Some(evolved_art(CRYSTAL_FOLLOWER)),
            Some(BoardKind::Amulet),
            false,
        );
        assert_eq!(identity.card, Err(Unidentified::Unclear));
    }

    #[test]
    fn an_unanswered_slot_keeps_the_read_kind_and_knows_only_a_super_evolution() {
        use BoardKind::{Amulet, Follower};
        let unanswered = judged(Some(matched(FIGHTER, 5)), Some(Follower), false);
        for identity in [None, Some(unanswered)] {
            for read in [Some(Follower), Some(Amulet), None] {
                assert_eq!(
                    kind_and_evolved(identity, read, false),
                    (read, None),
                    "{identity:?} {read:?}"
                );
                assert_eq!(
                    kind_and_evolved(identity, read, true),
                    (read, Some(true)),
                    "{identity:?} {read:?}"
                );
            }
        }
    }

    #[test]
    fn a_spell_is_never_answered() {
        let spell = cardsim_cards::card_id_table()
            .iter()
            .find(|card| card.def.kind == CardKind::Spell)
            .expect("the table has spells")
            .def
            .id
            .raw();
        for kind in [None, Some(BoardKind::Follower), Some(BoardKind::Amulet)] {
            assert_eq!(
                answer(Some(matched(spell, 100)), kind),
                Err(Unidentified::Unclear),
                "{kind:?}"
            );
        }
    }
}
