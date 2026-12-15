//! バッファの上限を超える寸法で画像を作れないことを確かめる。

use cardsim_cv::{Channels, Image8, Image8Buf, ImageF32, ImageF32Buf};

#[test]
fn images_too_large_to_allocate_are_refused() {
    assert!(Image8Buf::zeroed(usize::MAX, 1, Channels::One).is_none());
    assert!(Image8Buf::zeroed(isize::MAX as usize, 2, Channels::One).is_none());
    assert!(Image8Buf::zeroed(isize::MAX as usize / 3 + 1, 1, Channels::Three).is_none());
    assert!(ImageF32Buf::zeroed(usize::MAX, 1).is_none());
    assert!(ImageF32Buf::zeroed(isize::MAX as usize / 4 + 1, 1).is_none());
}

#[test]
fn zero_sized_images_are_refused() {
    assert!(Image8Buf::zeroed(0, 1, Channels::One).is_none());
    assert!(Image8Buf::zeroed(1, 0, Channels::Three).is_none());
    assert!(ImageF32Buf::zeroed(0, 1).is_none());
    assert!(ImageF32Buf::zeroed(1, 0).is_none());
}

#[test]
fn views_refuse_bad_dimensions_and_lengths() {
    assert!(Image8::new(&[], 0, 0, Channels::One).is_none());
    assert!(Image8::new(&[0; 4], 2, 2, Channels::Three).is_none());
    assert!(Image8::gray(&[0; 4], 3, 2).is_none());
    assert!(Image8::rgb(&[0; 11], 2, 2).is_none());
    assert!(Image8::new(&[], usize::MAX, 2, Channels::One).is_none());
    assert!(ImageF32::new(&[], 0, 0).is_none());
    assert!(ImageF32::new(&[0.0; 4], 3, 2).is_none());
    assert!(ImageF32::new(&[], usize::MAX, 2).is_none());
}

#[test]
fn owned_images_refuse_mismatched_parts() {
    assert!(Image8Buf::from_vec(vec![], 0, 0, Channels::One).is_none());
    assert!(Image8Buf::from_vec(vec![0; 4], 2, 2, Channels::Three).is_none());
    assert!(Image8Buf::from_vec(vec![], usize::MAX, 2, Channels::One).is_none());
    assert!(ImageF32Buf::from_vec(vec![], 0, 0).is_none());
    assert!(ImageF32Buf::from_vec(vec![0.0; 4], 3, 2).is_none());
    assert!(ImageF32Buf::from_vec(vec![], usize::MAX, 2).is_none());
}
