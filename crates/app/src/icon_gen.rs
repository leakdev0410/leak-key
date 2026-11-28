use anyhow::Result;
use std::fs;
use std::path::Path;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

pub fn generate_ico(output: &Path) -> Result<()> {
    let bytes = build_ico_bytes()?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output, bytes)?;
    Ok(())
}

pub fn build_ico_bytes() -> Result<Vec<u8>> {
    let mut images: Vec<(u32, Vec<u8>)> = Vec::with_capacity(SIZES.len());
    for size in SIZES {
        let pm = render_icon_pixmap(size);
        let dib = encode_bmp_dib(&pm, size);
        images.push((size, dib));
    }

    let count = images.len() as u16;
    let header_size = 6usize + (images.len() * 16);
    let total_size = header_size + images.iter().map(|(_, d)| d.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_size);

    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = header_size as u32;
    for (size, dib) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim); // bWidth
        out.push(dim); // bHeight
        out.push(0); // bColorCount
        out.push(0); // bReserved
        out.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes()); // dwBytesInRes
        out.extend_from_slice(&offset.to_le_bytes()); // dwImageOffset
        offset += dib.len() as u32;
    }

    for (_, dib) in images {
        out.extend_from_slice(&dib);
    }

    Ok(out)
}

fn render_icon_pixmap(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).expect("valid icon pixmap size");
    let s = size as f32;
    let margin = s * 0.05;
    let box_sz = s - margin * 2.0;
    let rad = box_sz * 0.24;

    // 1. #0071E3 leak-design squircle base
    if let Some(path) = rounded_rect_path(margin, margin, box_sz, box_sz, rad) {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(0x00, 0x71, 0xE3, 0xFF));
        paint.anti_alias = true;
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    // 2. Subtle top-light inner rim
    let rim_inset = (s * 0.025).max(0.5);
    if let Some(rim_path) = rounded_rect_path(
        margin + rim_inset,
        margin + rim_inset,
        box_sz - rim_inset * 2.0,
        box_sz - rim_inset * 2.0,
        (rad - rim_inset).max(1.0),
    ) {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x36));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: (s * 0.024).max(0.75),
            ..Stroke::default()
        };
        pm.stroke_path(&rim_path, &paint, &stroke, Transform::identity(), None);
    }

    // 3. Geometric white 'V' + clean Vietnamese circumflex/macron accent above
    let stroke_w = (s * 0.125).max(1.8);
    let mut pb = PathBuilder::new();
    pb.move_to(s * 0.29, s * 0.34);
    pb.line_to(s * 0.50, s * 0.74);
    pb.line_to(s * 0.71, s * 0.34);
    if let Some(v_path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&v_path, &paint, &stroke, Transform::identity(), None);
    }

    // Crisp minimal diacritic dot/bar at top-center
    let mut pb_cap = PathBuilder::new();
    pb_cap.move_to(s * 0.42, s * 0.22);
    pb_cap.line_to(s * 0.58, s * 0.22);
    if let Some(cap_path) = pb_cap.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(0xD8, 0xEC, 0xFF, 0xF5));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: (s * 0.085).max(1.2),
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&cap_path, &paint, &stroke, Transform::identity(), None);
    }

    pm
}

fn encode_bmp_dib(pm: &Pixmap, size: u32) -> Vec<u8> {
    let w = size as usize;
    let h = size as usize;
    let mask_stride = ((w + 31) / 32) * 4;
    let xor_bytes = w * h * 4;
    let and_bytes = mask_stride * h;
    let mut out = Vec::with_capacity(40 + xor_bytes + and_bytes);

    // BITMAPINFOHEADER (40 bytes; biHeight = 2 * h for XOR + AND masks)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&((h * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up straight-alpha BGRA pixels (un-premultiply from tiny-skia premul RGBA)
    let src = pm.data();
    for y in (0..h).rev() {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let pr = src[idx];
            let pg = src[idx + 1];
            let pb = src[idx + 2];
            let a = src[idx + 3];
            let (r, g, b) = if a == 0 {
                (0, 0, 0)
            } else if a == 255 {
                (pr, pg, pb)
            } else {
                let af = a as f32 / 255.0;
                (
                    ((pr as f32 / af).round().clamp(0.0, 255.0)) as u8,
                    ((pg as f32 / af).round().clamp(0.0, 255.0)) as u8,
                    ((pb as f32 / af).round().clamp(0.0, 255.0)) as u8,
                )
            };
            out.push(b);
            out.push(g);
            out.push(r);
            out.push(a);
        }
    }

    // 1-bit AND mask (0 = use alpha channel)
    out.resize(out.len() + and_bytes, 0);
    out
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let rad = r.min(w * 0.5).min(h * 0.5);
    let k = rad * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rad, y);
    pb.line_to(x + w - rad, y);
    pb.cubic_to(x + w - rad + k, y, x + w, y + rad - k, x + w, y + rad);
    pb.line_to(x + w, y + h - rad);
    pb.cubic_to(x + w, y + h - rad + k, x + w - rad + k, y + h, x + w - rad, y + h);
    pb.line_to(x + rad, y + h);
    pb.cubic_to(x + rad - k, y + h, x, y + h - rad + k, x, y + h - rad);
    pb.line_to(x, y + rad);
    pb.cubic_to(x, y + rad - k, x + rad - k, y, x + rad, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_multi_res_ico() {
        let bytes = build_ico_bytes().unwrap();
        assert!(bytes.len() > 256 * 256 * 4);
        assert_eq!(&bytes[0..6], &[0, 0, 1, 0, 6, 0]);
        // First entry is 16x16, last entry is 256x256 (stored as 0x0)
        assert_eq!(bytes[6], 16);
        assert_eq!(bytes[7], 16);
        let last_entry = 6 + 5 * 16;
        assert_eq!(bytes[last_entry], 0);
        assert_eq!(bytes[last_entry + 1], 0);
    }
}
