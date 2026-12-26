//! クレストと信仰の丸をカードの絵から切り出す位置と大きさの表。
//!
//! `crest_id_table.txt` は1行に1件。10進数を空白1つで区切り、見出しは付けない。
//! 各欄は順にクレストか信仰のID、進化後の絵を使うか（0か1）、中心のx座標とy座標、直径。
//! 横と直径は絵の幅の1/1000、縦は絵の高さの1/1000が単位で、直径はゲームの丸の縁の内径。
//!
//! 壊れた行は行番号つきで拒む。
//! 表はビルドに埋め込むので、壊れていればテストで必ず落ちる。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cardsim_core::CardId;

const CREST_ID_TABLE: &str = include_str!("../crest_id_table.txt");

/// 元のカード画像の幅（画素）。
pub const CREST_ART_WIDTH: u32 = 530;
/// 元のカード画像の高さ（画素）。
pub const CREST_ART_HEIGHT: u32 = 687;

/// 丸の切り出し条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrestCrop {
    /// クレストか信仰のID。
    pub crest: CardId,
    /// 進化後の絵を切るか。
    pub evolved: bool,
    /// 丸の中心の横（絵の幅の1/1000）。
    pub x: u32,
    /// 丸の中心の縦（絵の高さの1/1000）。
    pub y: u32,
    /// 丸の直径（絵の幅の1/1000）。
    pub diameter: u32,
}

impl CrestCrop {
    /// 絵を切り出す付与元のカード [fact:card-id.parent]。
    pub fn parent(&self) -> CardId {
        CardId::new(self.crest.raw() / 10 * 10)
    }
}

/// クレストと信仰の切り方。IDの昇順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrestIdTable {
    crops: BTreeMap<CardId, CrestCrop>,
}

/// 埋め込んだ切り方の表。壊れた行は行番号つきでパニックする。
pub fn crest_id_table() -> CrestIdTable {
    CrestIdTable::parse(CREST_ID_TABLE).unwrap_or_else(|error| panic!("{error}"))
}

impl CrestIdTable {
    /// 表の文字列を読む。壊れた行は行番号つきのエラーにする。
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut crops = BTreeMap::new();
        let mut last: Option<u32> = None;
        for (index, line) in text.lines().enumerate() {
            let crop = parse_line(line)
                .map_err(|reason| format!("crest_id_table.txt line {}: {reason}", index + 1))?;
            let id = crop.crest.raw();
            if last.is_some_and(|previous| id <= previous) {
                return Err(format!(
                    "crest_id_table.txt line {}: the ids must be ascending and unique",
                    index + 1
                ));
            }
            last = Some(id);
            crops.insert(crop.crest, crop);
        }
        if !text.ends_with('\n') {
            return Err(String::from(
                "crest_id_table.txt: the last line must end with a newline",
            ));
        }
        Ok(Self { crops })
    }

    /// 切り方の行。IDの昇順。
    pub fn iter(&self) -> impl Iterator<Item = &CrestCrop> {
        self.crops.values()
    }

    /// クレストの切り方。表に無ければ `None`。
    pub fn get(&self, crest: CardId) -> Option<&CrestCrop> {
        self.crops.get(&crest)
    }

    pub fn len(&self) -> usize {
        self.crops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.crops.is_empty()
    }
}

fn parse_line(line: &str) -> Result<CrestCrop, String> {
    let fields: Vec<&str> = line.split(' ').collect();
    let [crest, evolved, x, y, diameter] = fields[..] else {
        return Err(format!(
            "a crest needs 5 columns separated by one space, found {}",
            fields.len()
        ));
    };
    let number = |name: &str, field: &str| {
        field
            .parse::<u32>()
            .ok()
            .filter(|_| field.bytes().all(|byte| byte.is_ascii_digit()))
            .ok_or_else(|| format!("{name} {field:?} is not a number"))
    };
    let crest = CardId::new(number("id", crest)?);
    let evolved = match number("evolved", evolved)? {
        0 => false,
        1 => true,
        other => return Err(format!("evolved is {other}, not 0 or 1")),
    };
    let (x, y, diameter) = (
        number("x", x)?,
        number("y", y)?,
        number("diameter", diameter)?,
    );
    // 掛け算でオーバーフローしないよう、先に上限を調べる。
    for (name, value) in [("x", x), ("y", y), ("diameter", diameter)] {
        if value > 1000 {
            return Err(format!("{name} is {value}, above 1000"));
        }
    }
    if diameter == 0 {
        return Err(String::from("the diameter must be above zero"));
    }
    // 単位は絵の画素の1/1000。
    let radius = diameter * CREST_ART_WIDTH / 2;
    let inside = |centre: u32, side: u32| (radius..=side * 1000 - radius).contains(&centre);
    let fits = inside(x * CREST_ART_WIDTH, CREST_ART_WIDTH)
        && inside(y * CREST_ART_HEIGHT, CREST_ART_HEIGHT);
    if !fits {
        return Err(String::from("the circle leaves the art"));
    }
    Ok(CrestCrop {
        crest,
        evolved,
        x,
        y,
        diameter,
    })
}
