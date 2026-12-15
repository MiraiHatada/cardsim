//! 出力バッファと確保サイズの検査。

use std::mem::MaybeUninit;

/// バッファのバイト数が `isize::MAX` を超えなければ要素数を返す。
/// 外部から受け取った寸法で確保するときに `Vec` の `capacity overflow` を防ぐ。
pub(crate) fn checked_allocation<T>(elements: usize) -> Option<usize> {
    elements
        .checked_mul(size_of::<T>())
        .filter(|&bytes| isize::try_from(bytes).is_ok())
        .map(|_| elements)
}

/// 出力用の領域を0で埋めずに確保する。全要素を書いてから [`OutputBuffer::into_vec`] を呼ぶ。
///
/// OpenCVの `Mat::create` と同様に中身を初期化しない。全画素を上書きする関数で不要な書き込みを省く。
pub(crate) struct OutputBuffer<T> {
    data: Vec<T>,
    elements: usize,
}

/// 書き残しを検出するためのテスト用の初期値。再利用した領域に残った値で書き残しが隠れるのを防ぐ。
#[cfg(test)]
pub(crate) trait FillMarker {
    fn fill_marker() -> Self;
}

#[cfg(test)]
impl FillMarker for u8 {
    fn fill_marker() -> Self {
        0xA5
    }
}

#[cfg(test)]
impl FillMarker for f32 {
    fn fill_marker() -> Self {
        Self::from_bits(0x7FA5_A5A5)
    }
}

#[cfg(not(test))]
impl<T> OutputBuffer<T> {
    pub(crate) fn new(elements: usize) -> Self {
        Self {
            data: Vec::with_capacity(elements),
            elements,
        }
    }
}

#[cfg(test)]
impl<T: FillMarker> OutputBuffer<T> {
    pub(crate) fn new(elements: usize) -> Self {
        let mut data = Vec::with_capacity(elements);
        for slot in data.spare_capacity_mut() {
            slot.write(T::fill_marker());
        }
        Self { data, elements }
    }
}

impl<T> OutputBuffer<T> {
    pub(crate) fn as_mut_ptr(&mut self) -> *mut T {
        self.data.as_mut_ptr()
    }

    pub(crate) fn spare_capacity_mut(&mut self) -> &mut [MaybeUninit<T>] {
        self.data.spare_capacity_mut()
    }

    /// 全要素を書いた後に長さを設定する。
    ///
    /// # Safety
    ///
    /// `as_mut_ptr` または `spare_capacity_mut` を通じて `Self::new` に指定した範囲の全要素を初期化しておくこと。
    #[expect(
        unsafe_code,
        reason = "確保したままの `Vec` に、全要素を書いた後の長さを設定する"
    )]
    pub(crate) unsafe fn into_vec(self) -> Vec<T> {
        let mut data = self.data;
        debug_assert!(data.capacity() >= self.elements);
        // SAFETY: 呼び出し側が全 `self.elements` 要素の初期化を保証する。
        unsafe { data.set_len(self.elements) };
        data
    }
}
