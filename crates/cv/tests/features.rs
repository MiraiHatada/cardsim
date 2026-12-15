//! SIFTの入力と設定の失敗を、段の通知を出さずに `None` で返すことを確かめる。

use cardsim_cv::Image8;
use cardsim_cv::features::{Config, extract, extract_with_stages};

fn refused_without_stages(image: Image8<'_>, config: Config) {
    let mut stages = Vec::new();
    let result = extract_with_stages(image, config, |stage| stages.push(stage));
    assert!(result.is_none());
    assert!(stages.is_empty(), "{stages:?}");
}

#[test]
fn invalid_images_and_configurations_are_refused_without_stage_notifications() {
    let gray_pixels = [9u8; 4];
    let gray = Image8::gray(&gray_pixels, 2, 2).expect("a valid image");
    let rgb_pixels = [9u8; 12];
    let rgb = Image8::rgb(&rgb_pixels, 2, 2).expect("a valid image");
    refused_without_stages(rgb, Config::default());

    let layers_zero = Config {
        octave_layers: 0,
        ..Config::default()
    };
    refused_without_stages(gray, layers_zero);
    for sigma in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
        refused_without_stages(
            gray,
            Config {
                sigma,
                ..Config::default()
            },
        );
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        refused_without_stages(
            gray,
            Config {
                contrast_threshold: value,
                ..Config::default()
            },
        );
        refused_without_stages(
            gray,
            Config {
                edge_threshold: value,
                ..Config::default()
            },
        );
    }
    refused_without_stages(
        gray,
        Config {
            octave_layers: usize::MAX,
            ..Config::default()
        },
    );
}

#[test]
fn sizes_over_the_allocation_line_are_refused() {
    let gray_pixels = [9u8; 4];
    let gray = Image8::gray(&gray_pixels, 2, 2).expect("a valid image");
    refused_without_stages(
        gray,
        Config {
            octave_layers: isize::MAX as usize / 4,
            ..Config::default()
        },
    );
    refused_without_stages(
        gray,
        Config {
            sigma: 1.0e18,
            ..Config::default()
        },
    );
    // 16×16を2倍にした32×32が4オクターブになる設定で、層の配列そのものは収まるが、
    // ピラミッドの全画素（層×オクターブ×2倍の画像）が上限を超える層の数。
    let image_pixels = [0u8; 16 * 16];
    let image = Image8::gray(&image_pixels, 16, 16).expect("a valid image");
    let too_many_layers = isize::MAX as usize / (4 * 32 * 32 * size_of::<f32>()) + 1;
    refused_without_stages(
        image,
        Config {
            octave_layers: too_many_layers,
            ..Config::default()
        },
    );
}

#[test]
fn a_too_small_image_is_an_empty_result_not_a_failure() {
    let pixels = [7u8];
    let image = Image8::gray(&pixels, 1, 1).expect("a valid image");
    let extracted = extract(image, Config::default()).expect("a valid request");
    assert!(extracted.is_empty());
}
