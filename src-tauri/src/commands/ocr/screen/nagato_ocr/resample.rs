//! Separable triangle filter for the detector. Keep only a single RGB scanline
//! in float precision and write directly into the padded planar BGR tensor.
use image::RgbImage;

fn axis(src: usize, dst: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = src as f32 / dst as f32;
    let radius = scale.max(1.);
    (0..dst)
        .map(|i| {
            let center = (i as f32 + 0.5) * scale;
            let start = (center - radius).floor() as usize;
            let end = ((center + radius).ceil() as usize).min(src);
            let mut weights: Vec<_> = (start..end)
                .map(|j| (1. - ((j as f32 - (center - 0.5)) / radius).abs()).max(0.))
                .collect();
            let sum: f32 = weights.iter().sum();
            for w in &mut weights {
                *w /= sum;
            }
            (start, weights)
        })
        .collect()
}

pub(super) fn detector(
    img: &RgbImage,
    width: usize,
    height: usize,
    stride: usize,
    input: &mut [f32],
) {
    let src = img.width() as usize;
    let xs = axis(src, width);
    let plane = input.len() / 3;
    let (blue, rest) = input.split_at_mut(plane);
    let (green, red) = rest.split_at_mut(plane);
    let mut row = vec![0f32; src * 3];
    for (y, (start, weights)) in axis(img.height() as usize, height).into_iter().enumerate() {
        row.fill(0.);
        for (n, weight) in weights.into_iter().enumerate() {
            let offset = (start + n) * row.len();
            for (sum, &byte) in row.iter_mut().zip(&img.as_raw()[offset..]) {
                *sum += byte as f32 * weight;
            }
        }
        for (x, (left, weights)) in xs.iter().enumerate() {
            let mut rgb = [0f32; 3];
            for (p, w) in row[left * 3..].as_chunks::<3>().0.iter().zip(weights) {
                for c in 0..3 {
                    rgb[c] += p[c] * w;
                }
            }
            let offset = y * stride + x;
            let norm = |v: f32| (v.round() as u8) as f32 / 255.;
            red[offset] = norm(rgb[0]);
            green[offset] = norm(rgb[1]);
            blue[offset] = norm(rgb[2]);
        }
    }
}

#[test]
fn matches_image_triangle_including_padding() {
    for (w, h, rw, rh) in [
        (1, 1, 8, 8),
        (17, 9, 31, 16),
        (133, 67, 99, 50),
        (200, 110, 40, 22),
        (31, 23, 31, 23),
        (1280, 720, 960, 540),
    ] {
        let img = RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x * y) as u8, (x + 7 * y) as u8, (x * 29 + y * 13) as u8])
        });
        let expected = image::imageops::resize(&img, rw, rh, image::imageops::FilterType::Triangle);
        let stride = rw as usize + 2;
        let plane = stride * (rh as usize + 2);
        let mut input = vec![0.; plane * 3];
        detector(&img, rw as usize, rh as usize, stride, &mut input);
        for (i, &v) in input.iter().enumerate() {
            let x = (i % stride) as u32;
            let y = (i % plane / stride) as u32;
            let reference = if x < rw && y < rh {
                expected.get_pixel(x, y)[2 - i / plane] as f32 / 255.
            } else {
                0.
            };
            assert_eq!(v, reference, "{w}x{h} ({x},{y})");
        }
    }
}
