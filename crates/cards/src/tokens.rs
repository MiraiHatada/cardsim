//! スクリプトが参照するトークンの id。
//! どのトークンも、使うクラスファイルが次のどれかで登録する。
//! 能力を持つものは `r.script`、印刷された性質だけを持つものは `r.card(id)`。
//! 能力も印刷された性質も無いものは `r.vanilla(id)`（スクリプトの無いカードと区別する）。

use cardsim_core::CardId;

pub const KNIGHT: CardId = CardId::new(90021110);
pub const STEEL_KNIGHT: CardId = CardId::new(90021120);
pub(crate) const GOLDEN_SWORD: CardId = CardId::new(90021310);
pub(crate) const GOLDEN_CUP: CardId = CardId::new(90021320);
pub(crate) const GOLDEN_SHOES: CardId = CardId::new(90021330);
pub(crate) const GOLDEN_NECKLACE: CardId = CardId::new(90021340);
pub(crate) const SHINING_COIN: CardId = CardId::new(90021350);
/// (card:90001210)。【証拠】を持つアミュレットのトークン。
pub(crate) const CLUE: CardId = CardId::new(90001210);
pub(crate) const PIRATE_FLAG: CardId = CardId::new(90021210);
/// (card:90001120)。
pub(crate) const SNOWMAN: CardId = CardId::new(90001120);
/// (card:90001130)。
pub(crate) const SNOW_KNIGHT: CardId = CardId::new(90001130);
/// (card:90001140)。
pub(crate) const WILD_SNOWMAN: CardId = CardId::new(90001140);
pub const NACHT_SOLDIER: CardId = CardId::new(90021130);
pub(crate) const DESPERADO_SHOT: CardId = CardId::new(90024330);
pub const ABOMINATION: CardId = CardId::new(90022110);
pub const WINGED_DRAGON: CardId = CardId::new(90041120);
