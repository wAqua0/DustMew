// Three offset silver slats. Supersample each ICO image independently.
pub fn icon(state: u32) -> Vec<u8> {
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
                let mut lum = 0;
                for i in 0..64 {
                    let x = (col as f32 + (i % 8) as f32 / 8.) * 32. / n as f32;
                    let y = (row as f32 + (i / 8) as f32 / 8.) * 32. / n as f32;
                    let band = ((y - 3.) / 9.).floor();
                    let t = y - 3. - band * 9.;
                    let l = 13. - 1.65 * t + if band == 2. { 4. } else { 0. };
                    let edge = (x - 25.).powi(2) + (y - 24.).powi(2);
                    let mut v = if band >= 0.
                        && band < 3.
                        && t < 7.
                        && x >= l
                        && x < l + if band == 2. { 12. } else { 16. }
                    {
                        250 - band as u32 * 31
                    } else {
                        0
                    };
                    if state == 1 && edge < 52. {
                        v = if edge < 25. { 255 } else { 24 };
                    }
                    if state == 2 && (x - 16.).abs() < 4. {
                        v = if (x - 16.).abs() < 2. { 255 } else { 20 };
                    }
                    if v != 0 {
                        count += 1;
                        lum += v;
                    }
                }
                let c = (lum / count.max(1)) as u8;
                data.extend([c, c, c.saturating_add(2), (count * 255 / 64) as u8]);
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
