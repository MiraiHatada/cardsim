//! HOGの記述子を手計算の期待値で検証する。OpenCVの実行は不要。

use cardsim_cv::objdetect::hog::{Config, compute};
use cardsim_cv::{Channels, Image8};

const MEASURED: Config = Config {
    window: (56, 64),
    block: (16, 16),
    block_stride: (8, 8),
    cell: (8, 8),
    bins: 9,
};

fn gray(data: &[u8], width: usize, height: usize) -> Image8<'_> {
    Image8::new(data, width, height, Channels::One).expect("the size matches the pixels")
}

#[test]
fn the_descriptor_has_six_by_seven_blocks_of_four_cells() {
    // 窓56×64、ブロック16×16、移動間隔8×8、セル8×8、方向ビン9個。
    // ブロックは横 `(56 - 16) / 8 + 1 = 6`、縦 `(64 - 16) / 8 + 1 = 7` で計42個。
    // ブロックのヒストグラムは `2 * 2 * 9 = 36` 要素。窓の記述子は `42 * 36 = 1512` 要素。
    let flat = vec![0u8; 56 * 64];
    let descriptor = compute(gray(&flat, 56, 64), MEASURED).expect("the window fits");
    assert_eq!(descriptor.len(), 1512);

    // 350×64の帯を8画素ずつずらすと、窓は `(350 - 56) / 8 + 1 = 37` 個。
    let strip = vec![0u8; 350 * 64];
    let descriptor = compute(gray(&strip, 350, 64), MEASURED).expect("the strip fits");
    assert_eq!(descriptor.len(), 37 * 1512);
}

#[test]
fn a_flat_image_has_no_gradient() {
    let flat = vec![93u8; 350 * 64];
    let descriptor = compute(gray(&flat, 350, 64), MEASURED).expect("the strip fits");
    assert!(descriptor.iter().all(|&value| value == 0.0));
}

#[test]
fn vertical_stripes_use_only_the_first_and_last_bin() {
    // 縦縞は `dy = 0` なので、勾配方向は0度か180度。
    // OpenCVのビン座標は `angle * nbins / pi - 0.5`。どちらの角度でも勾配の大きさをビン8とビン0に等分する。
    let mut stripes = vec![0u8; 56 * 64];
    for y in 0..64 {
        for x in 0..56 {
            stripes[y * 56 + x] = if x % 4 < 2 { 0 } else { 255 };
        }
    }
    let descriptor = compute(gray(&stripes, 56, 64), MEASURED).expect("the window fits");
    for block in 0..42 {
        for cell in 0..4 {
            let base = block * 36 + cell * 9;
            for bin in 0..9 {
                let value = descriptor[base + bin];
                if bin == 0 || bin == 8 {
                    assert!(value > 0.0, "block {block} cell {cell} bin {bin}");
                } else {
                    assert_eq!(value, 0.0, "block {block} cell {cell} bin {bin}");
                }
            }
            assert_eq!(
                descriptor[base],
                descriptor[base + 8],
                "block {block} cell {cell}"
            );
        }
    }
}

#[test]
fn the_window_weights_and_the_cell_fractions_set_a_tiny_descriptor() {
    // 16×16の黒い画像の `(7, 0)` だけを1にする。窓・ブロック・移動間隔・セルはすべて16×16。
    // 勾配が0でない画素：
    //   `(6, 0)`：`dx = +1`。0度なのでビン8とビン0に0.5ずつ。
    //   `(8, 0)`：`dx = -1`。180度なのでビン8とビン0に0.5ずつ。
    //   `(7, 1)`：`dy = -1`。270度なのでビン4に1。
    // ガウス重みの標準偏差は4。上の3画素の重みは順に `exp(-68/32)`、`exp(-64/32)`、`exp(-50/32)`。
    // 各画素からブロック内のセルへの補間係数は順に `0.90625*0.53125`、`0.96875*0.53125`、`0.96875*0.59375`。
    // ビン0とビン8は `0.5 * (exp(-68/32)*0.90625*0.53125 + exp(-64/32)*0.96875*0.53125) = 0.06357527`。
    // ビン4は `exp(-50/32)*0.96875*0.59375 = 0.12056749`。
    // `L2Hys`（閾値0.2、9要素）の後はビン0とビン8が0.4197763、ビン4が0.7960858。
    let mut one_pixel = vec![0u8; 16 * 16];
    one_pixel[7] = 1;
    let config = Config {
        window: (16, 16),
        block: (16, 16),
        block_stride: (16, 16),
        cell: (16, 16),
        bins: 9,
    };
    let descriptor = compute(gray(&one_pixel, 16, 16), config).expect("the window fits");
    assert_eq!(descriptor.len(), 9);
    let expected = [
        0.4197763, 0.0, 0.0, 0.0, 0.7960858, 0.0, 0.0, 0.0, 0.4197763,
    ];
    for (index, value) in descriptor.iter().enumerate() {
        let want = expected[index];
        assert!(
            (value - want).abs() < 1e-5,
            "element {index}: {value} instead of {want}"
        );
    }
}

#[test]
fn the_l2hys_normalization_clamps_at_the_threshold_then_returns_near_unit_length() {
    // 黒い16×16の画像の `(7, 0)` を255にする。正規化前はビン0とビン8が約16.212、ビン4が約30.745。
    // 切り詰め後は3ビンとも0.2。再正規化で `1 / (sqrt(0.12) + 0.001)` 倍すると0.5756884になる。
    // 切り詰めを外すとビン0は約0.4223、ビン4は約0.8008になる。
    let mut one_pixel = vec![0u8; 16 * 16];
    one_pixel[7] = 255;
    let config = Config {
        window: (16, 16),
        block: (16, 16),
        block_stride: (16, 16),
        cell: (16, 16),
        bins: 9,
    };
    let descriptor = compute(gray(&one_pixel, 16, 16), config).expect("the window fits");
    for (index, value) in descriptor.iter().enumerate() {
        let want = if index == 0 || index == 4 || index == 8 {
            0.5756884
        } else {
            0.0
        };
        assert!(
            (value - want).abs() < 1e-6,
            "element {index}: {value} instead of {want}"
        );
    }

    // 0と255の縞では、再正規化後の各ブロックのL2ノルムが1に近づく。
    let mut stripes = vec![0u8; 56 * 64];
    for y in 0..64 {
        for x in 0..56 {
            stripes[y * 56 + x] = if x % 4 < 2 { 0 } else { 255 };
        }
    }
    let descriptor = compute(gray(&stripes, 56, 64), MEASURED).expect("the window fits");
    for block in 0..42 {
        let histogram = &descriptor[block * 36..(block + 1) * 36];
        let norm = histogram
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        assert!(norm > 0.99 && norm <= 1.0 + 1e-5, "block {block}: {norm}");
    }
}

#[test]
fn stacked_windows_give_the_same_descriptors_when_the_cache_rows_wrap() {
    // 56×256の画像には窓が縦に25個並ぶ。キャッシュは `64 / 8 + 1 = 9` 行なので、下へ進むと一巡する。
    // 期待値は各窓を個別に切り出して計算する。勾配は窓の外の1画素を読むので、余白を残す。
    // セルの格子に位置を揃えるため、余白は上下8画素ずつとし、画像の端では取れる分だけ残す。
    let width = 56;
    let height = 256;
    let data: Vec<u8> = (0..width * height)
        .map(|index| ((index * 53 + 17) % 256) as u8)
        .collect();
    let config = MEASURED;
    let stacked = compute(gray(&data, width, height), config).expect("the windows fit");

    let windows = (height - config.window.1) / config.cell.1 + 1;
    let per_window = 1512;
    assert_eq!(stacked.len(), windows * per_window);
    for window in 0..windows {
        let top = window * config.cell.1;
        let start = top.saturating_sub(config.cell.1);
        let end = (top + config.window.1 + config.cell.1).min(height);
        let mut pixels = Vec::with_capacity(width * (end - start));
        for row in start..end {
            pixels.extend_from_slice(&data[row * width..(row + 1) * width]);
        }
        let cropped =
            compute(gray(&pixels, width, end - start), config).expect("the cropped window fits");
        let index = (top - start) / config.cell.1;
        let expected = &cropped[index * per_window..(index + 1) * per_window];
        let mut count = 0usize;
        let mut first = None;
        for (element, (&actual, &expected)) in stacked
            [window * per_window..(window + 1) * per_window]
            .iter()
            .zip(expected)
            .enumerate()
        {
            if actual != expected {
                count += 1;
                first.get_or_insert((element, actual, expected));
            }
        }
        assert_eq!(
            count, 0,
            "window {window} at y {top}: {count} elements differ, first {first:?}"
        );
    }
}

#[test]
fn a_shape_that_does_not_fit_the_configuration_is_refused() {
    let data = vec![0u8; 16 * 16 * 3];
    let rgb = Image8::new(&data, 16, 16, Channels::Three).expect("three channels");
    assert!(compute(rgb, MEASURED).is_none());

    let small = vec![0u8; 32 * 32];
    assert!(compute(gray(&small, 32, 32), MEASURED).is_none());

    let block_not_cell = Config {
        cell: (6, 8),
        ..MEASURED
    };
    let window = vec![0u8; 56 * 64];
    assert!(compute(gray(&window, 56, 64), block_not_cell).is_none());

    let stride_not_divides = Config {
        block_stride: (9, 8),
        ..MEASURED
    };
    assert!(compute(gray(&window, 56, 64), stride_not_divides).is_none());

    let no_bins = Config {
        bins: 0,
        ..MEASURED
    };
    assert!(compute(gray(&window, 56, 64), no_bins).is_none());
    let too_many_bins = Config {
        bins: 256,
        ..MEASURED
    };
    assert!(compute(gray(&window, 56, 64), too_many_bins).is_none());
    for zero in [
        Config {
            window: (0, 64),
            ..MEASURED
        },
        Config {
            block: (0, 16),
            ..MEASURED
        },
        Config {
            block_stride: (0, 8),
            ..MEASURED
        },
        Config {
            cell: (0, 8),
            ..MEASURED
        },
    ] {
        assert!(compute(gray(&window, 56, 64), zero).is_none(), "{zero:?}");
    }
    let block_larger_than_window = Config {
        block: (64, 16),
        ..MEASURED
    };
    assert!(compute(gray(&window, 56, 64), block_larger_than_window).is_none());
}

#[test]
fn the_same_input_gives_the_same_descriptor() {
    let data: Vec<u8> = (0..350 * 64)
        .map(|index| ((index * 37 + 11) % 251) as u8)
        .collect();
    let first = compute(gray(&data, 350, 64), MEASURED).expect("the strip fits");
    let second = compute(gray(&data, 350, 64), MEASURED).expect("the strip fits");
    assert_eq!(first, second);
}
