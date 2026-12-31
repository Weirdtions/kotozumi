//! Secondary CTC recognizer for uncertain small horizontal text.
use image::RgbImage;
use ort::{session::Session, value::Tensor};

pub(super) struct Reader {
    session: Session,
    alphabet: Vec<char>,
}
impl Reader {
    pub fn new(env: &ort::environment::Environment) -> ort::Result<Self> {
        let session = super::load(
            env,
            include_bytes!("../../../../../resources/paddle/PP-OCRv6_rec_small.onnx"),
        )?;
        let dict = session
            .metadata()?
            .custom("character")
            .ok_or_else(|| ort::Error::new("Missing CTC alphabet"))?;
        let mut alphabet = vec!['\0'];
        alphabet.extend(dict.lines().map(|s| s.chars().next().unwrap_or(' ')));
        alphabet.push(' ');
        Ok(Self { session, alphabet })
    }
    pub fn read(&mut self, img: &RgbImage) -> ort::Result<Vec<(char, f32)>> {
        let w = (img.width() * 48).div_ceil(img.height()).clamp(1, 1280);
        let stride = w.max(320).next_multiple_of(8) as usize;
        let pixels = image::DynamicImage::ImageRgb8(img.clone())
            .resize_exact(w, 48, image::imageops::FilterType::Triangle)
            .into_rgb8();
        let plane = 48 * stride;
        let mut data = vec![0f32; 3 * plane];
        for (y, row) in pixels.rows().enumerate() {
            for (x, p) in row.enumerate() {
                for c in 0..3 {
                    data[c * plane + y * stride + x] = p[2 - c] as f32 / 127.5 - 1.;
                }
            }
        }
        let input = Tensor::from_array(([1, 3, 48, stride], data))?;
        let output = self.session.run(ort::inputs![input])?;
        let (shape, values) = output[0].try_extract_tensor::<f32>()?;
        if shape.last().copied() != Some(self.alphabet.len() as i64) {
            return Err(ort::Error::new("Unexpected CTC alphabet"));
        }
        let mut text = Vec::new();
        let mut prev = 0;
        for step in values.chunks_exact(self.alphabet.len()) {
            let mut k = 0;
            for (i, &s) in step.iter().enumerate() {
                if s > step[k] {
                    k = i;
                }
            }
            if k != 0 && k != prev && !self.alphabet[k].is_whitespace() {
                text.push((self.alphabet[k], step[k]));
            }
            prev = k;
        }
        Ok(text)
    }
}

pub(super) fn reconcile(kept: &mut [(u32, u32, char, f32)], second: &[(char, f32)]) {
    // Compare the reading characters only. Punctuation varies between
    // recognizers, especially at the edges. Never shift or insert glyphs.
    use crate::texthook::cleaner::is_reading_char;
    let reference: Vec<_> = second
        .iter()
        .copied()
        .filter(|p| is_reading_char(p.0))
        .collect();
    let primary: Vec<_> = kept.iter_mut().filter(|p| is_reading_char(p.2)).collect();
    if primary.len() != reference.len()
        || primary.len() < 3
        || primary
            .iter()
            .zip(&reference)
            .filter(|(a, b)| a.2 == b.0)
            .count()
            * 2
            < primary.len()
    {
        return;
    }
    for ((_, _, c, score), (alt, prob)) in primary.into_iter().zip(reference) {
        if *score < 0.65 && prob >= 0.85 && matches!((*c, alt), ('一'..='鿿', '一'..='鿿')) {
            *c = alt;
            *score = prob;
        }
    }
}

#[test]
fn secondary_read_preserves_positions_and_rejects_misalignment() {
    let mut first = [(2, 9, '南', 0.4), (12, 10, 'の', 0.9), (22, 10, '日', 0.9)];
    reconcile(&mut first, &[('雨', 0.99), ('日', 0.99)]);
    assert_eq!(first[0].2, '南');
    reconcile(
        &mut first,
        &[('雨', 0.99), ('の', 0.96), ('日', 0.97), ('。', 0.95)],
    );
    assert_eq!(first[0], (2, 9, '雨', 0.99));
    reconcile(&mut first, &[('南', 0.99), ('の', 0.96), ('日', 0.97)]);
    assert_eq!(first[0].2, '雨');
}
