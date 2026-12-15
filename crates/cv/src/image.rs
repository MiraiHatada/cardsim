//! 画像の型と座標の型。

/// 整数座標の点。OpenCVの `cv::Point` に対応する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// 8ビット画像のチャンネル数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    /// 1チャンネル（灰色）。
    One,
    /// 3チャンネル。
    Three,
}

impl Channels {
    /// 1画素の値の数（チャンネル数）。
    pub fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Three => 3,
        }
    }
}

/// 8ビット画像への参照。画素は行優先で隙間なく並ぶ。
#[derive(Clone, Copy, Debug)]
pub struct Image8<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    channels: Channels,
}

impl<'a> Image8<'a> {
    /// 幅か高さが0、要素数の計算があふれる、または画素データの長さが要素数と異なる場合は `None`。
    pub fn new(data: &'a [u8], width: usize, height: usize, channels: Channels) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels.checked_mul(channels.count())? {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
            channels,
        })
    }

    /// 1チャンネルの画像として作る。
    pub fn gray(data: &'a [u8], width: usize, height: usize) -> Option<Self> {
        Self::new(data, width, height, Channels::One)
    }

    /// 3チャンネル（RGBの並び）の画像として作る。
    pub fn rgb(data: &'a [u8], width: usize, height: usize) -> Option<Self> {
        Self::new(data, width, height, Channels::Three)
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn channels(&self) -> Channels {
        self.channels
    }

    /// 1画素の値の数（チャンネル数）。
    pub fn channels_count(&self) -> usize {
        self.channels.count()
    }
}

/// 画素を所有する8ビット画像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image8Buf {
    data: Vec<u8>,
    width: usize,
    height: usize,
    channels: Channels,
}

impl Image8Buf {
    /// 全チャンネルが0の画像を作る。幅か高さが0か、バッファの大きさが上限を超える場合は `None`。
    pub fn zeroed(width: usize, height: usize, channels: Channels) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 {
            return None;
        }
        let values = crate::checked_allocation::<u8>(pixels.checked_mul(channels.count())?)?;
        Some(Self {
            data: vec![0; values],
            width,
            height,
            channels,
        })
    }

    /// 幅か高さが0、要素数の計算があふれる、または画素データの長さが要素数と異なる場合は `None`。
    pub fn from_vec(
        data: Vec<u8>,
        width: usize,
        height: usize,
        channels: Channels,
    ) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels.checked_mul(channels.count())? {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
            channels,
        })
    }

    /// 画素をコピーせずに [`Image8`] を返す。
    pub fn view(&self) -> Image8<'_> {
        Image8 {
            data: &self.data,
            width: self.width,
            height: self.height,
            channels: self.channels,
        }
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn channels(&self) -> Channels {
        self.channels
    }

    /// 1画素の値の数（チャンネル数）。
    pub fn channels_count(&self) -> usize {
        self.channels.count()
    }
}

/// `f32` の1チャンネル画像への参照。画素は行優先で隙間なく並ぶ。
#[derive(Clone, Copy, Debug)]
pub struct ImageF32<'a> {
    data: &'a [f32],
    width: usize,
    height: usize,
}

impl<'a> ImageF32<'a> {
    /// 幅か高さが0、画素数の計算があふれる、またはデータの長さが画素数と異なる場合は `None`。
    pub fn new(data: &'a [f32], width: usize, height: usize) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
        })
    }

    pub fn data(&self) -> &'a [f32] {
        self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }
}

/// `f32` の1チャンネル画像。画素のバッファを所有する。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageF32Buf {
    data: Vec<f32>,
    width: usize,
    height: usize,
}

impl ImageF32Buf {
    /// 全画素が0の画像を作る。幅か高さが0か、バッファの大きさが上限を超える場合は `None`。
    pub fn zeroed(width: usize, height: usize) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 {
            return None;
        }
        let values = crate::checked_allocation::<f32>(pixels)?;
        Some(Self {
            data: vec![0.0; values],
            width,
            height,
        })
    }

    /// 幅か高さが0、画素数の計算があふれる、またはデータの長さが画素数と異なる場合は `None`。
    pub fn from_vec(data: Vec<f32>, width: usize, height: usize) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
        })
    }

    /// 画素をコピーせずに [`ImageF32`] を返す。
    pub fn view(&self) -> ImageF32<'_> {
        ImageF32 {
            data: &self.data,
            width: self.width,
            height: self.height,
        }
    }

    pub fn data(&self) -> &[f32] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }
}
