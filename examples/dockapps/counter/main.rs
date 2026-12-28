// Build with rustc --edition=2021 main.rs -o counter
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
};

fn draw(value: u32) -> io::Result<()> {
    let mut pixels = [0u8; 60 * 60 * 4];
    let mut rect = |x: usize, y: usize, w: usize, h: usize, rgb: [u8; 3]| {
        for j in y..y + h {
            for i in x..x + w {
                let at = (j * 60 + i) * 4;
                pixels[at..at + 3].copy_from_slice(&[rgb[2], rgb[1], rgb[0]]);
            }
        }
    };
    rect(0, 0, 60, 60, [41, 49, 56]);
    rect(3, 12, 54, 36, [12, 19, 19]);
    rect(3, 48, 54, 1, [145, 154, 148]);
    for (n, digit) in format!("{value:03}").bytes().enumerate() {
        let mask = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111][(digit - b'0') as usize];
        for (i, (x, y, w, h)) in [
            (2, 0, 9, 2),
            (11, 2, 2, 10),
            (11, 14, 2, 10),
            (2, 24, 9, 2),
            (0, 14, 2, 10),
            (0, 2, 2, 10),
            (2, 12, 9, 2),
        ]
        .iter()
        .copied()
        .enumerate()
        {
            rect(
                6 + n * 17 + x,
                17 + y,
                w,
                h,
                if mask & (1 << i) != 0 {
                    [187, 242, 153]
                } else {
                    [31, 45, 39]
                },
            );
        }
    }
    let mut out = io::stdout().lock();
    out.write_all(&pixels)?;
    out.flush()
}
fn main() -> io::Result<()> {
    let path = PathBuf::from(env::var_os("LATERSTEP_DOCKAPP_CONFIG").unwrap()).join("count");
    let mut value = fs::read_to_string(&path)
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_default()
        % 1000;
    draw(value)?;
    for line in io::stdin().lock().lines() {
        if line?.starts_with("CLICK ") {
            value = (value + 1) % 1000;
            fs::write(&path, value.to_string())?;
            draw(value)?;
        }
    }
    Ok(())
}
