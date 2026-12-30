//! Mengirim otomatis yang baru disalin di Mac ini.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use zeroize::Zeroizing;

use crate::{CliError, Client, Clipboard, Kind};

const POLL: Duration = Duration::from_millis(250);

/// Salinan yang boleh menunggu dikirim.
const WAITING: usize = 20;

/// Berapa kali menaruh teks yang diterima ke clipboard sebelum menyerah.
const WRITES: u32 = 3;

/// Perubahan clipboard yang sudah ditangani.
///
/// Dipegang bersama oleh penerima dan pemantau. Selama penerima menulis, pemantau tidak bisa
/// melihat, jadi teks yang baru diterima tidak pernah tampak seperti salinan baru.
pub struct Seen(Mutex<State>);

struct State {
    done: i64,
    /// Perubahan yang baru terlihat satu kali.
    fresh: Option<i64>,
}

impl Seen {
    /// Yang sudah ada di clipboard sekarang dianggap sudah ditangani.
    pub fn new(clipboard: &mut dyn Clipboard) -> Self {
        Seen(Mutex::new(State { done: clipboard.change(), fresh: None }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tulis teks yang diterima dari perangkat lain.
    pub fn write(&self, clipboard: &mut dyn Clipboard, text: &str) -> Result<(), CliError> {
        let mut state = self.lock();
        // Saat komputer sibuk, macOS kadang melaporkan gagal padahal isinya masuk sesaat kemudian.
        let mut written = clipboard.write(text);
        for _ in 1..WRITES {
            if written.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            written = clipboard.write(text);
        }
        // Berhasil atau tidak, yang ada di clipboard sesudah ini bukan salinan pengguna.
        state.done = clipboard.change();
        written
    }

    /// Teks yang baru disalin pengguna, kalau ada dan boleh dikirim. Panggil berkala.
    pub fn copied(&self, clipboard: &mut dyn Clipboard) -> Option<Zeroizing<String>> {
        let mut state = self.lock();
        let change = clipboard.change();
        if change == state.done {
            return None;
        }
        // Aplikasi menulis isi dan tandanya dalam beberapa langkah, dengan nomor yang sama. Satu
        // putaran jeda memastikan tanda rahasia yang ditulis belakangan ikut terbaca.
        if state.fresh != Some(change) {
            state.fresh = Some(change);
            return None;
        }
        let text = match clipboard.kind() {
            // Belum dianggap selesai, jadi putaran berikutnya melihat lagi.
            Kind::Empty => return None,
            Kind::Private => None,
            Kind::Shareable => clipboard.read().ok().map(Zeroizing::new),
        };
        // Tanda rahasia dan isinya dibaca terpisah. Kalau isinya berganti di antaranya, keduanya
        // mungkin milik salinan yang berbeda, jadi jangan dipakai; putaran berikutnya mengulang.
        if clipboard.change() != change {
            return None;
        }
        state.done = change;
        text.filter(|text| !text.trim().is_empty())
    }
}

/// Kirim setiap teks yang disalin, sampai programnya berhenti.
///
/// Pemantau dan pengirim ada di thread terpisah, supaya jaringan yang lambat tidak membuat salinan
/// terlewat. `report` menerima hasil tiap kiriman: jumlah karakternya, atau alasannya gagal.
pub fn send_copies(
    open: fn() -> Result<Box<dyn Clipboard>, CliError>,
    seen: Arc<Seen>,
    mut client: Client,
    mut report: impl FnMut(&mut Client, Result<usize, CliError>) + Send + 'static,
) {
    let (copies, to_send) = mpsc::sync_channel::<Zeroizing<String>>(WAITING);
    std::thread::spawn(move || {
        let Ok(mut clipboard) = open() else { return };
        loop {
            std::thread::sleep(POLL);
            if let Some(text) = seen.copied(&mut *clipboard) {
                // Penuh berarti jaringannya tertinggal jauh. Lewati yang ini, dan coba lagi nanti.
                let _ = copies.try_send(text);
            }
        }
    });
    std::thread::spawn(move || {
        for text in to_send {
            let sent = client.send_text(&text).map(|()| text.chars().count());
            report(&mut client, sent);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clipboard di memori. `later` disalin aplikasi lain tepat saat isinya sedang dibaca.
    #[derive(Default)]
    struct Fake {
        text: String,
        change: i64,
        private: bool,
        /// macOS menjawab kosong, padahal isinya sedang dalam perjalanan.
        late: bool,
        /// Sekian tulisan berikutnya dilaporkan gagal, walaupun isinya tetap masuk.
        failures: u32,
        later: Option<&'static str>,
    }

    impl Fake {
        fn copy(&mut self, text: &str) {
            self.text = text.into();
            self.change += 1;
        }
    }

    impl Clipboard for Fake {
        fn read(&mut self) -> Result<String, CliError> {
            let text = self.text.clone();
            if let Some(later) = self.later.take() {
                self.copy(later);
            }
            Ok(text)
        }

        fn write(&mut self, text: &str) -> Result<(), CliError> {
            self.copy(text);
            if self.failures > 0 {
                self.failures -= 1;
                return Err(CliError::Clipboard("sibuk".into()));
            }
            Ok(())
        }

        fn change(&mut self) -> i64 {
            self.change
        }

        fn kind(&mut self) -> Kind {
            match (self.late, self.private) {
                (true, _) => Kind::Empty,
                (_, true) => Kind::Private,
                _ => Kind::Shareable,
            }
        }
    }

    /// Dua putaran pemantau: yang pertama melihat ada perubahan, yang kedua mengurusnya.
    fn copied(seen: &Seen, clipboard: &mut Fake) -> Option<String> {
        seen.copied(clipboard).or_else(|| seen.copied(clipboard)).map(|t| t.to_string())
    }

    #[test]
    fn yang_baru_disalin_dikirim_sekali() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        clipboard.copy("halo");
        assert_eq!(copied(&seen, &mut clipboard).as_deref(), Some("halo"));
        assert_eq!(copied(&seen, &mut clipboard), None);
        // Menyalin teks yang sama lagi tetap salinan baru.
        clipboard.copy("halo");
        assert_eq!(copied(&seen, &mut clipboard).as_deref(), Some("halo"));
    }

    #[test]
    fn isi_yang_sudah_ada_sebelum_menyala_tidak_dikirim() {
        let mut clipboard = Fake::default();
        clipboard.copy("disalin kemarin");
        let seen = Seen::new(&mut clipboard);
        assert_eq!(copied(&seen, &mut clipboard), None);
    }

    #[test]
    fn yang_baru_diterima_tidak_dikirim_balik() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        seen.write(&mut clipboard, "dari ponsel").unwrap();
        assert_eq!(clipboard.text, "dari ponsel");
        assert_eq!(copied(&seen, &mut clipboard), None);
        clipboard.copy("disalin di Mac");
        assert_eq!(copied(&seen, &mut clipboard).as_deref(), Some("disalin di Mac"));
    }

    #[test]
    fn salinan_rahasia_dilewati_selamanya() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        clipboard.copy("kata sandi");
        clipboard.private = true;
        assert_eq!(copied(&seen, &mut clipboard), None);
        // Tandanya hilang, tetapi tidak ada yang disalin lagi.
        clipboard.private = false;
        assert_eq!(copied(&seen, &mut clipboard), None);
    }

    /// Aplikasi menulis isi dan tandanya dalam beberapa langkah, dengan nomor perubahan yang sama.
    #[test]
    fn tanda_rahasia_yang_menyusul_tetap_dihormati() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        clipboard.copy("kata sandi");
        assert!(seen.copied(&mut clipboard).is_none(), "putaran pertama belum boleh percaya");
        clipboard.private = true;
        assert_eq!(copied(&seen, &mut clipboard), None);
    }

    /// Aplikasi mengosongkan clipboard dulu, baru mengisinya, dengan nomor perubahan yang sama. Saat
    /// komputer sibuk, jedanya bisa lebih dari satu putaran.
    #[test]
    fn clipboard_yang_masih_kosong_ditunggu_isinya() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        clipboard.copy("datang terlambat");
        clipboard.late = true;
        for _ in 0..5 {
            assert_eq!(copied(&seen, &mut clipboard), None);
        }
        clipboard.late = false;
        assert_eq!(copied(&seen, &mut clipboard).as_deref(), Some("datang terlambat"));
    }

    #[test]
    fn tulisan_yang_gagal_dicoba_lagi_dan_tidak_dipantulkan() {
        let mut clipboard = Fake { failures: 2, ..Fake::default() };
        let seen = Seen::new(&mut clipboard);
        seen.write(&mut clipboard, "dari ponsel").unwrap();
        assert_eq!(copied(&seen, &mut clipboard), None);
        // Gagal terus: laporkan, tetapi yang terlanjur masuk tetap bukan salinan pengguna.
        clipboard.failures = 100;
        assert!(seen.write(&mut clipboard, "dari ponsel lagi").is_err());
        assert_eq!(copied(&seen, &mut clipboard), None);
    }

    #[test]
    fn salinan_kosong_dilewati() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        for blank in ["", " ", "\n\t "] {
            clipboard.copy(blank);
            assert_eq!(copied(&seen, &mut clipboard), None, "{blank:?}");
        }
    }

    /// Tanda rahasia dan isinya dibaca dalam dua langkah. Kalau di antaranya password disalin,
    /// tandanya milik salinan lama tetapi isinya milik password itu.
    #[test]
    fn isi_yang_berganti_selagi_dibaca_tidak_dipercaya() {
        let mut clipboard = Fake::default();
        let seen = Seen::new(&mut clipboard);
        clipboard.copy("lama");
        clipboard.later = Some("baru");
        assert_eq!(copied(&seen, &mut clipboard), None);
        assert_eq!(copied(&seen, &mut clipboard).as_deref(), Some("baru"));
    }
}
