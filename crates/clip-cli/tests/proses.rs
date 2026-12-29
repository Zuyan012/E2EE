//! Program `clip` sebagai proses sungguhan. Clipboard-nya diganti berkas, supaya clipboard asli di
//! komputer yang menjalankan test tidak tertimpa.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

use clip_core::ids::{Seq, Time};
use clip_core::item::seal_text;
use common::*;

fn clip(w: &World, profile: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_clip"));
    cmd.env("CLIP_HOME", w.home())
        .env("CLIP_CLIPBOARD_FILE", w.dir.path().join(format!("clipboard-{profile}")))
        .env_remove("CLIP_PROFILE")
        .args(["--profile", profile]);
    cmd
}

fn run(cmd: &mut Command) -> Output {
    cmd.stdin(Stdio::null()).output().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn clipboard(w: &World, profile: &str) -> Option<String> {
    std::fs::read_to_string(w.dir.path().join(format!("clipboard-{profile}"))).ok()
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < Duration::from_secs(10), "tidak terjadi: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Killed(Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Capaian pertama Tahap 5, persis seperti tertulis di laporan.
#[test]
fn send_di_b_masuk_ke_clipboard_lewat_watch_di_a() {
    let w = World::new();
    w.two();
    let _watch = Killed(clip(&w, "a").arg("watch").stdout(Stdio::null()).spawn().unwrap());
    let out = run(clip(&w, "b").args(["send", "halo"]));
    assert!(out.status.success(), "{out:?}");
    eventually("clipboard a berisi halo", || clipboard(&w, "a").as_deref() == Some("halo"));

    // `watch` kedua untuk profil yang sama menolak jalan.
    let second = run(clip(&w, "a").args(["watch", "--once"]));
    assert!(!second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("sedang berjalan"));

    // Tanpa teks, isinya diambil dari clipboard; `-` membaca masukan standar.
    std::fs::write(w.dir.path().join("clipboard-b"), "dari clipboard b").unwrap();
    assert!(run(clip(&w, "b").arg("send")).status.success());
    eventually("teks dari clipboard", || clipboard(&w, "a").as_deref() == Some("dari clipboard b"));
    let mut piped = clip(&w, "b").args(["send", "-"]).stdin(Stdio::piped()).spawn().unwrap();
    piped.stdin.take().unwrap().write_all("dari pipa\n".as_bytes()).unwrap();
    assert!(piped.wait().unwrap().success());
    eventually("teks dari pipa", || clipboard(&w, "a").as_deref() == Some("dari pipa\n"));
}

/// Pairing penuh memakai dua proses, dengan kode yang dipindahkan "mata pengguna".
#[test]
fn init_pair_dan_join_dari_terminal() {
    let w = World::new();
    let out = run(clip(&w, "a").args(["init", "--relay", &w.url(), "--token", TOKEN]));
    assert!(out.status.success(), "{out:?}");

    let mut mac = Killed(clip(&w, "a").arg("pair").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap());
    let mut mac_out = BufReader::new(mac.0.stdout.take().unwrap()).lines().map(|l| l.unwrap());
    // Isi QR adalah satu-satunya baris panjang yang hanya berisi huruf base64url.
    let is_qr = |l: &String| l.len() > 100 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let qr = mac_out.find(is_qr).unwrap();

    let mut joiner = Killed(clip(&w, "tablet").args(["join", &qr]).stdout(Stdio::piped()).spawn().unwrap());
    let mut join_out = BufReader::new(joiner.0.stdout.take().unwrap()).lines().map(|l| l.unwrap());
    let line = join_out.next().unwrap();
    let code = line.rsplit(' ').next().unwrap().to_owned();
    assert!(code.len() == 6, "{line}");

    writeln!(mac.0.stdin.take().unwrap(), "{code}").unwrap();
    assert!(mac.0.wait().unwrap().success());
    assert!(joiner.0.wait().unwrap().success());
    // Mac tidak pernah menampilkan kodenya sendiri.
    assert!(!mac_out.any(|l| l.contains(&code)));

    let list = stdout(&run(clip(&w, "a").arg("devices")));
    assert!(list.contains("macbook") && list.contains("tablet"), "{list}");
    assert!(run(clip(&w, "a").args(["revoke", "tablet"])).status.success());
    let out = run(clip(&w, "tablet").args(["send", "masih di sini?"]));
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("dicabut"), "{out:?}");
}

/// Selesai sendiri, atau mati oleh `kill -9`? Keluar karena kesalahan bukan keduanya.
fn finished_itself(status: ExitStatus) -> bool {
    assert!(status.success() || status.signal() == Some(9), "{status:?}");
    status.success()
}

/// Jalankan perintah berulang-ulang dan matikan di saat yang tersebar sepanjang umurnya, sampai
/// cukup banyak yang mati di tengah dan cukup banyak yang sempat selesai. Hasilnya jumlah yang selesai.
///
/// Umurnya dihitung sejak proses itu lahir, bukan sejak diminta lahir: di mesin virtual, melahirkan
/// proses bisa jauh lebih lama daripada menjalankannya. Perkiraannya diperbaiki setiap kali meleset.
fn kill_at_random(command: impl Fn(u32) -> Command) -> usize {
    // Penerimanya tidak mengosongkan antrean, dan relay menyimpan paling banyak 200 item.
    const ROUNDS: u32 = 180;
    // `None` berarti dibiarkan selesai. Hasilnya: selesai sendiri atau tidak, dan umurnya.
    let live = |n, limit: Option<Duration>| {
        let mut child = command(n).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
        let born = Instant::now();
        if let Some(limit) = limit {
            std::thread::sleep(limit);
            child.kill().unwrap();
        } else {
            child.wait().unwrap();
        }
        let age = born.elapsed();
        (finished_itself(child.wait().unwrap()), age)
    };
    let (_, mut whole) = live(0, None);
    let (mut finished, mut killed) = (1, 0);
    for n in 1..ROUNDS {
        // 0% sampai 150% dari perkiraan umur satu perintah utuh.
        let (done, age) = live(n, Some(whole * (n * 7 % 16) / 10));
        if done {
            finished += 1;
            whole = if age < whole { whole * 9 / 10 } else { whole };
        } else {
            killed += 1;
            whole = if age > whole { whole * 11 / 10 } else { whole };
        }
        if finished >= 8 && killed >= 20 {
            return finished;
        }
    }
    panic!("matinya harus tersebar: {finished} selesai, {killed} mati, perkiraan umur {whole:?}");
}

/// Capaian Tahap 5: `kill -9` di tengah pengiriman tidak pernah menghasilkan item ganda atau nomor
/// urut mundur.
#[test]
fn kill_9_di_tengah_pengiriman() {
    let w = World::new();
    let (mut a, _) = w.two();
    let send = |n: u32| {
        let mut cmd = clip(&w, "b");
        cmd.args(["send", &format!("n-{n}")]);
        cmd
    };
    let finished = kill_at_random(send);
    let out = run(clip(&w, "b").args(["send", "akhir"]));
    assert!(out.status.success(), "{out:?}");

    let got = drain(&mut a);
    // Nomor yang hilang atau mundur akan muncul di sini sebagai `Missing` atau teks yang tidak sampai.
    assert!(alarms(&got).is_empty(), "{got:?}");
    let texts = texts(&got);
    let order: Vec<u64> = texts.iter().filter_map(|t| t.strip_prefix("n-")?.parse().ok()).collect();
    assert!(order.is_sorted_by(|x, y| x < y), "tidak ganda dan tidak tertukar: {order:?}");
    assert_eq!(texts.last().unwrap(), "akhir");
    assert!(order.len() >= finished, "yang selesai pasti sampai");
}

/// Harga dari "simpan dulu, baru pakai": program yang mati tepat di tengahnya kehilangan satu teks.
/// Tidak lebih dari satu, dan tidak ada yang dipakai dua kali.
#[test]
fn kill_9_di_tengah_penerimaan() {
    const TEXTS: usize = 80;
    let w = World::new();
    w.two();
    // Isi antreannya langsung, karena yang diuji di sini hanya penerimanya.
    let (keys, state) = (w.profile("b").identity().unwrap(), w.profile("b").state().unwrap());
    let mut session = w.raw_session("b");
    for n in 1..=TEXTS as u64 {
        let raw = seal_text(&keys, state.my_id(), state.list(), Seq(n), Time(1), &format!("teks {n}")).unwrap();
        session.send(&raw, None).unwrap();
    }
    let is_text = |line: &String| line.contains("masuk ke clipboard");
    // Matikan setelah dua sampai empat teks, ditambah sebagian waktu satu teks. Dengan begitu saat
    // matinya tersebar di sepanjang siklus satu teks, secepat atau selambat apa pun mesinnya.
    let (mut used, mut kills) = (0, 0);
    for n in 0..TEXTS {
        let mut child = clip(&w, "a").args(["watch", "--once"]).stdout(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map(|l| l.unwrap()).filter(is_text);
        let (mut last, mut gap) = (Instant::now(), Duration::ZERO);
        let seen = lines.by_ref().take(2 + n % 3).inspect(|_| (gap, last) = (last.elapsed(), Instant::now())).count();
        while last.elapsed() < gap * (n as u32 * 7 % 16) / 16 {
            std::hint::spin_loop();
        }
        child.kill().unwrap();
        used += seen + lines.count();
        // Selesai sendiri berarti antreannya sudah habis.
        if finished_itself(child.wait().unwrap()) {
            break;
        }
        kills += 1;
    }
    let rest = drain(&mut w.client("a"));
    assert!(alarms(&rest).is_empty(), "{rest:?}");
    used += texts(&rest).len();
    assert!(kills >= 5, "matinya harus di tengah kerja: {kills} kali");
    assert!(used <= TEXTS, "{used} kali dipakai untuk {TEXTS} teks");
    assert!(TEXTS - used <= kills, "{} teks hilang oleh {kills} kali mati", TEXTS - used);
}

/// Alasan rinci hanya ada di log lokal, dan log itu tidak memuat isi item.
#[test]
fn alasan_penolakan_masuk_log_tanpa_isi() {
    let w = World::new();
    w.two();
    let (keys, state) = (w.profile("b").identity().unwrap(), w.profile("b").state().unwrap());
    let mut bad = seal_text(&keys, state.my_id(), state.list(), Seq(1), Time(1), "rahasia").unwrap();
    *bad.last_mut().unwrap() ^= 1;
    w.raw_session("b").send(&bad, None).unwrap();
    let out = run(clip(&w, "a").args(["watch", "--once"]));
    assert_eq!(stdout(&out), "Item ditolak.\n");
    let log = std::fs::read_to_string(w.home().join("a/log")).unwrap();
    assert!(log.contains("tanda tangan tidak sah"), "{log}");
    assert!(!log.contains("rahasia"));
}

#[test]
fn sisa_unduhan_dibersihkan_saat_watch_mulai() {
    let w = World::new();
    w.two();
    let dir = w.downloads("a");
    let id = w.profile("a").state().unwrap().my_id();
    let other = w.profile("b").state().unwrap().my_id();
    for name in [format!(".clip-{id}-abc.sebagian"), format!(".clip-{other}-abc.sebagian"), "catatan.sebagian".into()] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    assert!(run(clip(&w, "a").args(["watch", "--once", "--folder", dir.to_str().unwrap()])).status.success());
    // Milik profil lain dan milik pengguna tidak disentuh.
    assert_eq!(names_in(&dir), [format!(".clip-{other}-abc.sebagian"), "catatan.sebagian".into()]);
}

/// Satu profil terikat ke satu relay. Alamat lain di `init` berarti pengguna menginginkan grup baru,
/// jadi token untuk relay yang baru tidak boleh terkirim ke relay yang lama.
#[test]
fn init_dengan_alamat_relay_lain_tidak_menghubungi_relay_lama() {
    let mut w = World::new();
    w.init("a");
    let old = w.url();
    w.relay_down();
    let out = run(clip(&w, "a").args(["init", "--relay", "https://relay.example", "--token", TOKEN]));
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    // Mencoba relay lama yang sedang mati akan menghasilkan "relay tidak terjangkau".
    assert!(message.contains(&format!("sudah punya grup di {old}")), "{message}");
    assert!(message.contains(w.home().join("a").to_str().unwrap()), "folder yang boleh dihapus disebut: {message}");
}

#[test]
fn pesan_kesalahan_yang_jelas() {
    let w = World::new();
    let out = run(clip(&w, "kosong").args(["send", "x"]));
    assert!(String::from_utf8_lossy(&out.stderr).contains("clip init"), "{out:?}");
    assert_eq!(out.status.code(), Some(1));
}
