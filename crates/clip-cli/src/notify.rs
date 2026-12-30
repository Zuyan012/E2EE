//! Notifikasi macOS, untuk `clip` yang berjalan tanpa terminal.

use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Paling banyak sekian notifikasi dalam satu jendela waktu. Perangkat yang terinfeksi bisa mengirim
/// ribuan item, dan tiap notifikasi adalah satu proses baru.
const BURST: u32 = 5;
const WINDOW: Duration = Duration::from_secs(10);

/// Teksnya masuk sebagai argumen, bukan sebagai bagian skrip, jadi nama perangkat yang aneh tidak
/// bisa menjadi perintah.
const SCRIPT: [&str; 3] = ["on run argv", "display notification (item 1 of argv) with title \"clip\"", "end run"];

pub struct Notifier {
    program: OsString,
    window: Instant,
    shown: u32,
}

impl Notifier {
    /// `program` biasanya `/usr/bin/osascript`.
    pub fn new(program: OsString) -> Self {
        Notifier { program, window: Instant::now(), shown: 0 }
    }

    pub fn show(&mut self, text: &str) {
        if !self.allowed(Instant::now()) {
            return;
        }
        let mut cmd = Command::new(&self.program);
        SCRIPT.iter().for_each(|line| _ = cmd.args(["-e", line]));
        cmd.args(["--", text]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Notifikasi yang gagal tidak boleh mengganggu penerimaan. Pesannya juga ada di log.
        let _ = cmd.status();
    }

    fn allowed(&mut self, now: Instant) -> bool {
        if now.duration_since(self.window) >= WINDOW {
            self.window = now;
            self.shown = 0;
        }
        self.shown = self.shown.saturating_add(1);
        self.shown <= BURST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banjir_pesan_tidak_menjadi_banjir_proses() {
        let mut notifier = Notifier::new("/usr/bin/true".into());
        let start = notifier.window;
        let shown = |notifier: &mut Notifier, after: u64| {
            (0..1000).filter(|_| notifier.allowed(start + Duration::from_secs(after))).count()
        };
        assert_eq!(shown(&mut notifier, 1), 5);
        assert_eq!(shown(&mut notifier, 9), 0);
        assert_eq!(shown(&mut notifier, 11), 5, "jendela berikutnya terbuka lagi");
    }
}
