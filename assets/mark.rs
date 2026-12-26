// DustMew: two ears, a sleepy face and a four-point glint on a 32-unit grid.
fn pixel(x: f32, y: f32, state: u32, white: bool) -> Option<[u32; 3]> {
    let fur = if white { [255; 3] } else { [190, 185, 255] };
    let ink = if white { [24, 24, 26] } else { [36, 31, 59] };
    let u = (x - 14.).abs();
    let circle = |a: f32, b: f32, r: f32| (x - a).powi(2) + (y - b).powi(2) < r * r;
    if state == 1 && circle(25., 24., 6.) {
        return Some(if circle(25., 24., 4.) {
            [255, 197, 119]
        } else {
            ink
        });
    }
    let glint = ((x - 26.5).abs() / 5.).sqrt() + ((y - 5.5).abs() / 5.5).sqrt();
    if glint < 1. {
        return Some(fur);
    }
    let cheek = (u / 13.).powi(2) + ((y - 19.) / 10.5).powi(2) <= 1.;
    let ear = y >= 4.5 && y <= 18. && u >= 14.5 - y && u <= 9.5 + (y - 4.5) * 0.24;
    if !cheek && !ear {
        return None;
    }
    let eye = (u - 5.5).abs();
    let blink = eye < 3. && (y - 18.8 + eye * eye * 0.23).abs() < 1.05;
    let dot = (eye / 1.5).powi(2) + ((y - 18.) / 2.2).powi(2) < 1.;
    let eyes = if state == 1 {
        dot
    } else if state == 2 {
        eye < 2.8 && (y - 18.).abs() < 1.
    } else {
        blink
    };
    let mouth = u < 3.3 && (y - 23. + (u - 1.6).powi(2) * 0.5).abs() < 0.85;
    Some(if eyes || mouth { ink } else { fur })
}

pub fn icon(state: u32, white: bool) -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64];
    let mut header = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for n in sizes {
        let mut data = vec![];
        for v in [40, n, 2 * n, 0x200001, 0, 4 * n * n, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        for row in (0..n).rev() {
            for col in 0..n {
                let mut count = 0u32;
                let mut rgb = [0u32; 3];
                for i in 0..64 {
                    let x = (col as f32 + (i % 8) as f32 / 8.) * 32. / n as f32;
                    let y = (row as f32 + (i / 8) as f32 / 8.) * 32. / n as f32;
                    if let Some(color) = pixel(x, y, state, white) {
                        count += 1;
                        for k in 0..3 {
                            rgb[k] += color[k];
                        }
                    }
                }
                let [r, g, b] = rgb.map(|value| (value / count.max(1)) as u8);
                data.extend([b, g, r, (count * 255 / 64) as u8]);
            }
        }
        data.resize(data.len() + ((n + 31) / 32 * 4 * n) as usize, 0);
        header.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        header.extend((data.len() as u32).to_le_bytes());
        header.extend((6 + sizes.len() as u32 * 16 + images.len() as u32).to_le_bytes());
        images.extend(data);
    }
    header.extend(images);
    header
}
