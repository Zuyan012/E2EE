//! Menggambar QR di terminal.

use qrcode::{Color, EcLevel, QrCode};

/// Pinggiran kosong di sekeliling QR, dalam modul. Kamera butuh ini untuk menemukan tepinya.
const QUIET: usize = 3;

/// Dua baris modul digambar dalam satu baris teks memakai setengah blok. Warnanya ditulis
/// langsung (hitam di atas putih), jadi hasilnya sama di terminal terang maupun gelap.
pub fn draw(text: &str) -> Option<String> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let side = width + 2 * QUIET;
    let dark = |x: usize, y: usize| {
        let inside = |v: usize| v.checked_sub(QUIET).filter(|v| *v < width);
        match (inside(x), inside(y)) {
            (Some(x), Some(y)) => colors.get(y * width + x) == Some(&Color::Dark),
            _ => false,
        }
    };
    let shade = |dark: bool| if dark { 16 } else { 231 };
    let mut out = String::new();
    for y in (0..side).step_by(2) {
        for x in 0..side {
            out.push_str(&format!("\x1b[38;5;{}m\x1b[48;5;{}m▀", shade(dark(x, y)), shade(dark(x, y + 1))));
        }
        out.push_str("\x1b[0m\n");
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baca kembali gambarnya seperti kamera: dari kode warna, bukan dari data aslinya.
    #[test]
    fn gambarnya_terbaca_pembaca_qr() {
        let text = "ARodHRwczovL3JlbGF5LmV4YW1wbGU".repeat(5);
        let art = draw(&text).unwrap();
        let mut rows: Vec<Vec<bool>> = Vec::new();
        for line in art.lines() {
            let cells: Vec<_> = line.split('▀').filter(|c| c.contains("48;5;")).collect();
            rows.push(cells.iter().map(|c| c.contains("38;5;16m")).collect());
            rows.push(cells.iter().map(|c| c.contains("48;5;16m")).collect());
        }
        const SCALE: usize = 4;
        let (w, h) = (rows[0].len() * SCALE, rows.len() * SCALE);
        let shade = |x: usize, y: usize| if rows[y / SCALE][x / SCALE] { 0 } else { 255 };
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(w, h, shade);
        let (_, found) = image.detect_grids()[0].decode().unwrap();
        assert_eq!(found, text);
    }

    #[test]
    fn ukurannya_muat_di_terminal_biasa() {
        // Isi QR pairing sekitar 155 huruf.
        let art = draw(&"A".repeat(155)).unwrap();
        let lines: Vec<_> = art.lines().collect();
        assert!(lines.len() <= 30, "{} baris", lines.len());
        assert!(lines.iter().all(|l| l.matches('▀').count() <= 60));
        assert!(draw(&"A".repeat(5000)).is_none());
    }
}
