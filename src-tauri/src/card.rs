//! Fixed vocabulary + generated pixels. No user strings, fonts, file uploads,
//! screen access, arbitrary URLs or image metadata are accepted.
use crew_core::{digest, Attachment, Proof, Result};
use tauri::image::Image;
const W: usize = 1200;
const H: usize = 630;
type Color = [u8; 3];
struct Art(Vec<u8>);
const MINT: Color = [142, 245, 210];
const MILK: Color = [244, 246, 255];
const STEEL: Color = [151, 174, 194];
const LILAC: Color = [186, 171, 255];
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        _ => [0; 7],
    }
}
impl Art {
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color) {
        for yy in y..(y + h).min(H) {
            for xx in x..(x + w).min(W) {
                let pos = (yy * W + xx) * 3;
                self.0[pos..pos + 3].copy_from_slice(&c);
            }
        }
    }
    fn title(&mut self, text: &str, x: usize, y: usize, size: usize, color: Color) {
        for (line, c) in text.chars().enumerate() {
            for (row, bits) in glyph(c).iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        self.fill(
                            x + (line * 6 + col) * size,
                            y + row * size,
                            size,
                            size,
                            color,
                        );
                    }
                }
            }
        }
    }
    fn mon(&mut self, x: usize, y: usize, skin: usize, mode: usize, size: usize) -> Result<()> {
        let sheet =
            Image::from_bytes(include_bytes!("../icons/crew.png")).map_err(|_| "Missing Mon")?;
        for row in 0..22 {
            for col in 0..24 {
                let pos = (((skin * 4 + mode) * 44 + row * 2) * 384 + col * 2) * 4;
                let px = &sheet.rgba()[pos..pos + 4];
                if px[3] > 64 {
                    self.fill(
                        x + col * size,
                        y + row * size,
                        size,
                        size,
                        [px[0], px[1], px[2]],
                    );
                }
            }
        }
        Ok(())
    }
}
pub fn generate(proof: &Proof) -> Result<(Attachment, Vec<u8>)> {
    if !proof.valid() {
        return Err("Recheck the result".into());
    }
    let mut a = Art(vec![0; W * H * 3]);
    for i in 0..H {
        a.fill(
            0,
            i,
            W,
            1,
            [
                14 + (i / 56) as u8,
                20 + (i / 45) as u8,
                40 + (i / 29) as u8,
            ],
        );
    }
    for i in 1..90 {
        a.fill((i * 257 + i * i) % W, (i * i * 13) % H, 3, 3, [57, 69, 103])
    }
    a.title("VIBEMON", 72, 60, 6, MINT);
    a.fill(72, 136, 1056, 2, [53, 68, 89]);
    let label = match proof {
        Proof::Timing { before, after } => {
            a.title("LOCAL BENCHMARK", 784, 72, 4, STEEL);
            a.title("BEFORE", 72, 212, 5, STEEL);
            a.title("AFTER", 642, 212, 5, MINT);
            let n = before.max(after).to_string().len();
            let size = (465 / ((n + 3) * 6 - 1)).min(14);
            a.title(&format!("{before} MS"), 72, 286, size, MILK);
            a.title(&format!("{after} MS"), 642, 286, size, MINT);
            let max = *before.max(after) as usize;
            for (y, v, color) in [(453, *before, LILAC), (502, *after, MINT)] {
                a.fill(72, y, 810, 25, [47, 60, 84]);
                a.fill(72, y, (810 * v as usize / max).max(3), 25, color);
            }
            a.mon(944, 394, 0, if after < before { 2 } else { 0 }, 8)?;
            format!("Local benchmark. Before {before} ms, after {after} ms. A mint Mon sits beside the two bars.")
        }
        Proof::Checks { passed, failed } => {
            a.title("LOCAL CHECKS", 848, 72, 4, STEEL);
            a.title("PASSED", 72, 206, 5, MINT);
            a.title("FAILED", 636, 206, 5, LILAC);
            let n = passed.max(failed).to_string().len();
            let size = (435 / (n * 6 - 1)).min(18);
            a.title(&passed.to_string(), 72, 284, size, MILK);
            a.title(&failed.to_string(), 636, 284, size, LILAC);
            a.mon(942, 397, 2, if *failed > 0 { 1 } else { 2 }, 8)?;
            format!(
                "Local checks. {passed} passed and {failed} failed. A purple Mon is on the right."
            )
        }
        Proof::Commit => {
            a.title("LOCAL COMMIT", 848, 72, 4, STEEL);
            a.mon(165, 203, 0, 0, 11)?;
            a.mon(467, 203, 1, 2, 11)?;
            a.mon(768, 203, 2, 0, 11)?;
            a.title("ONE LOCAL CHANGE", 318, 504, 6, MILK);
            "Three pixel characters with one local commit.".into()
        }
        _ => return Err("There is no shareable measurement".into()),
    };
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, W as u32, H as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|_| "Image encoding failed")?;
        writer
            .write_image_data(&a.0)
            .map_err(|_| "Image encoding failed")?;
        writer.finish().map_err(|_| "Image encoding failed")?;
    }
    Ok((
        Attachment {
            sha256: digest(&data),
            alt: label,
        },
        data,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_assets_are_repeatable() {
        for p in [
            Proof::Timing {
                before: 1200,
                after: 380,
            },
            Proof::Checks {
                passed: 18,
                failed: 0,
            },
            Proof::Commit,
        ] {
            let (asset, data) = generate(&p).unwrap();
            assert_eq!(asset.sha256, generate(&p).unwrap().0.sha256);
            assert_eq!(asset.sha256, digest(&data));
            assert!(!crew_core::sensitive(&asset.alt));
            let mut i = 8;
            while i < data.len() {
                let len = u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) as usize;
                assert!(matches!(&data[i + 4..i + 8], b"IHDR" | b"IDAT" | b"IEND"));
                i += 12 + len;
            }
            assert_eq!(data.len(), i);
        }
        assert!(generate(&Proof::Conversation).is_err());
    }
}
