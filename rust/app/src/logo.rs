//! Any image → the 160×40 RGB565 boot logo, the same way the HTML tool does it.
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use t90_core::{color::rgb_to_565, LOGO_BYTES, LOGO_H, LOGO_W};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    /// Keep the whole image (letterbox on black).
    Contain,
    /// Fill the area, cropping the edges.
    Cover,
    Stretch,
}

impl Fit {
    pub const ALL: [(Fit, &'static str); 3] = [
        (Fit::Contain, "Fit (keep whole image)"),
        (Fit::Cover, "Fill (crop edges)"),
        (Fit::Stretch, "Stretch"),
    ];
    pub fn label(self) -> &'static str {
        Fit::ALL.iter().find(|(f, _)| *f == self).unwrap().1
    }
}

pub fn image_to_logo(img: &DynamicImage, fit: Fit) -> Vec<u8> {
    let (bw, bh) = (LOGO_W as f64, LOGO_H as f64);
    let (iw, ih) = (img.width().max(1) as f64, img.height().max(1) as f64);
    let (w, h) = match fit {
        Fit::Stretch => (bw, bh),
        Fit::Contain => {
            let s = (bw / iw).min(bh / ih);
            (iw * s, ih * s)
        }
        Fit::Cover => {
            let s = (bw / iw).max(bh / ih);
            (iw * s, ih * s)
        }
    };
    let (w, h) = ((w.round() as u32).max(1), (h.round() as u32).max(1));
    let scaled: RgbaImage = img.resize_exact(w, h, FilterType::Lanczos3).to_rgba8();
    let (x0, y0) = (
        ((bw - w as f64) / 2.0).round() as i64,
        ((bh - h as f64) / 2.0).round() as i64,
    );
    let mut out = vec![0u8; LOGO_BYTES];
    for y in 0..LOGO_H as i64 {
        for x in 0..LOGO_W as i64 {
            let (sx, sy) = (x - x0, y - y0);
            let px = if sx >= 0 && sy >= 0 && (sx as u32) < w && (sy as u32) < h {
                let p = scaled.get_pixel(sx as u32, sy as u32).0;
                let a = p[3] as u32;
                // composited over black
                [
                    (p[0] as u32 * a / 255) as u8,
                    (p[1] as u32 * a / 255) as u8,
                    (p[2] as u32 * a / 255) as u8,
                ]
            } else {
                [0, 0, 0]
            };
            let v = rgb_to_565(px[0], px[1], px[2]);
            let i = 2 * (y as usize * LOGO_W + x as usize);
            out[i..i + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// RGBA pixels of a logo, for display.
pub fn logo_to_rgba(logo: &[u8]) -> Vec<u8> {
    logo.as_chunks::<2>()
        .0
        .iter()
        .flat_map(|c| {
            let [r, g, b] = t90_core::color::c565_to_rgb(u16::from_le_bytes(*c));
            [r, g, b, 255]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contain_letterboxes_and_converts() {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            40,
            40,
            image::Rgba([255, 255, 255, 255]),
        ));
        let l = image_to_logo(&img, Fit::Contain);
        assert_eq!(l.len(), LOGO_BYTES);
        let px = |x: usize, y: usize| {
            u16::from_le_bytes([l[2 * (y * LOGO_W + x)], l[2 * (y * LOGO_W + x) + 1]])
        };
        assert_eq!(px(80, 20), 0xFFFF);
        assert_eq!(px(0, 20), 0);
        assert_eq!(px(159, 20), 0);
        let full = image_to_logo(&img, Fit::Stretch);
        assert!(full.iter().all(|&b| b == 0xFF));
    }

    #[test]
    fn transparent_is_black() {
        let img =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(160, 40, image::Rgba([255, 0, 0, 0])));
        assert!(image_to_logo(&img, Fit::Contain).iter().all(|&b| b == 0));
    }
}
