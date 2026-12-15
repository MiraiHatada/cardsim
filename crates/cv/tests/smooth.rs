//! 一様な画像や1×1の核では、ガウスぼかしをかけても画素値が変わらないことを確かめる。

use cardsim_cv::imgproc::{gaussian_blur, gaussian_blur_f32};
use cardsim_cv::{Channels, Image8, ImageF32};

#[test]
fn a_flat_image_stays_flat() {
    let pixels = [7u8; 8 * 6];
    let image = Image8::new(&pixels, 8, 6, Channels::One).expect("a valid image");
    for (ksize, sigma) in [((3, 3), 0.0), ((5, 5), 0.0), ((0, 0), 1.5)] {
        let blurred = gaussian_blur(image, (ksize.0 as usize, ksize.1 as usize), sigma, 0.0)
            .expect("cv blurs");
        assert!(
            blurred.data().iter().all(|&value| value == 7),
            "{ksize:?} sigma {sigma}"
        );
    }
}

#[test]
fn a_flat_float_image_stays_flat() {
    let pixels = [0.25f32; 7 * 5];
    let image = ImageF32::new(&pixels, 7, 5).expect("a valid image");
    for (ksize, sigma) in [((3, 3), 0.0), ((0, 0), 1.2)] {
        let blurred = gaussian_blur_f32(image, (ksize.0 as usize, ksize.1 as usize), sigma, 0.0)
            .expect("cv blurs");
        for &value in blurred.data() {
            assert!(
                (value - 0.25).abs() < 1e-6,
                "{ksize:?} sigma {sigma}: {value}"
            );
        }
    }
}

#[test]
fn a_one_by_one_kernel_copies_the_image() {
    let pixels = [1u8, 2, 3, 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    let blurred = gaussian_blur(image, (1, 1), 0.0, 0.0).expect("cv blurs");
    assert_eq!(blurred.data(), &pixels);
}

#[test]
fn kernels_too_large_to_build_are_refused() {
    let pixels = [0u8; 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    assert!(gaussian_blur(image, (0, 0), 1e300, 0.0).is_none());
    assert!(gaussian_blur(image, (usize::MAX, 1), 0.0, 0.0).is_none());
    let floats = [0.0f32; 4];
    let image = ImageF32::new(&floats, 2, 2).expect("a valid image");
    assert!(gaussian_blur_f32(image, (0, 0), 1e300, 0.0).is_none());
    assert!(gaussian_blur_f32(image, (1, usize::MAX), 0.0, 0.0).is_none());
}

#[test]
fn a_non_finite_sigma_is_refused_even_with_a_kernel_size() {
    let pixels = [0u8; 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    for sigma in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for (sigma_x, sigma_y) in [(sigma, 0.0), (0.0, sigma), (1.0, sigma)] {
            assert!(
                gaussian_blur(image, (3, 3), sigma_x, sigma_y).is_none(),
                "8-bit {sigma_x} {sigma_y}"
            );
        }
    }
    let floats = [0.0f32; 4];
    let image = ImageF32::new(&floats, 2, 2).expect("a valid image");
    for sigma in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for (sigma_x, sigma_y) in [(sigma, 0.0), (0.0, sigma), (1.0, sigma)] {
            assert!(
                gaussian_blur_f32(image, (3, 3), sigma_x, sigma_y).is_none(),
                "float {sigma_x} {sigma_y}"
            );
        }
    }
}

#[test]
fn an_even_kernel_size_is_refused() {
    let pixels = [0u8; 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    assert!(gaussian_blur(image, (4, 3), 0.0, 0.0).is_none());
    assert!(gaussian_blur(image, (0, 0), 0.0, 0.0).is_none());
    let floats = [0.0f32; 4];
    let image = ImageF32::new(&floats, 2, 2).expect("a valid image");
    assert!(gaussian_blur_f32(image, (4, 3), 0.0, 0.0).is_none());
}

#[test]
fn a_three_channel_image_is_refused() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    assert!(gaussian_blur(image, (1, 1), 0.0, 0.0).is_none());
}
