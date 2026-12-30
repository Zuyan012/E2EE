//! `clip` yang berjalan sendiri: mengirim yang disalin, dan hidup tanpa terminal.

mod common;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use clip_cli::Client;
use common::*;

/// Lebih lama daripada beberapa putaran pemantau clipboard.
const A_WHILE: Duration = Duration::from_millis(1200);

fn copy(w: &World, profile: &str, text: &str) {
    std::fs::write(w.dir.path().join(format!("clipboard-{profile}")), text).unwrap();
}

/// `clip watch` di terminal, sesudah menyatakan siap.
fn watch(w: &World, profile: &str, args: &[&str]) -> Killed {
    let mut child = clip(w, profile).arg("watch").args(args).stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.next().expect("clip watch berhenti sebelum siap").unwrap().starts_with("Menunggu kiriman"));
    // Pipa yang ditutup akan mematikan prosesnya saat ia mencetak lagi.
    std::thread::spawn(move || lines.for_each(drop));
    Killed(child)
}

fn notes(w: &World) -> String {
    std::fs::read_to_string(w.dir.path().join("notifikasi")).unwrap_or_default()
}

fn send_file(w: &World, from: &mut Client, name: &str) {
    let path = w.dir.path().join(name);
    std::fs::write(&path, name).unwrap();
    from.send_file(&path).unwrap();
}

/// Seperti yang dijalankan launchd: tanpa terminal, dan notifikasinya ditulis ke berkas.
fn background(w: &World, profile: &str, args: &[&str]) -> Killed {
    let notifier = w.dir.path().join("notifier");
    let notes = w.dir.path().join("notifikasi");
    std::fs::write(&notifier, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n", notes.display())).unwrap();
    std::fs::set_permissions(&notifier, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = std::fs::File::create(w.dir.path().join(format!("keluaran-{profile}"))).unwrap();
    let mut cmd = clip(w, profile);
    cmd.env("CLIP_NOTIFIER", &notifier).args(["watch", "--background", "--folder"]).arg(w.downloads(profile));
    Killed(cmd.args(args).stdin(Stdio::null()).stdout(output.try_clone().unwrap()).stderr(output).spawn().unwrap())
}

#[test]
fn yang_disalin_di_mac_sampai_ke_ponsel() {
    let w = World::new();
    let (_, mut b) = w.two();
    let mut arrived = |what: &str| {
        let mut got = Vec::new();
        eventually(what, || {
            got.extend(texts(&drain(&mut b)));
            !got.is_empty()
        });
        got
    };
    copy(&w, "a", "sudah ada sebelumnya");
    let _watch = watch(&w, "a", &["--kirim"]);
    copy(&w, "a", "disalin di Mac");
    assert_eq!(arrived("salinan pertama"), ["disalin di Mac"]);

    // Yang diterima masuk ke clipboard yang sama, tetapi tidak dipantulkan kembali.
    assert!(run(clip(&w, "b").args(["send", "dari ponsel"])).status.success());
    eventually("masuk ke clipboard", || clipboard(&w, "a").as_deref() == Some("dari ponsel"));
    std::thread::sleep(A_WHILE);
    // Salinan rahasia dan yang terlalu panjang dilewati, dan yang sesudahnya tetap terkirim.
    let secret = w.dir.path().join("clipboard-a.rahasia");
    std::fs::write(&secret, "").unwrap();
    copy(&w, "a", "kata sandi");
    std::thread::sleep(A_WHILE);
    copy(&w, "a", &"x".repeat(65_537));
    std::fs::remove_file(&secret).unwrap();
    std::thread::sleep(A_WHILE);
    copy(&w, "a", "terakhir");
    assert_eq!(arrived("salinan terakhir"), ["terakhir"]);
}

#[test]
fn tanpa_diminta_tidak_ada_salinan_yang_terkirim() {
    let w = World::new();
    let (_, mut b) = w.two();
    let _watch = watch(&w, "a", &[]);
    copy(&w, "a", "diam-diam");
    std::thread::sleep(A_WHILE);
    assert!(run(clip(&w, "a").args(["send", "penanda"])).status.success());
    assert_eq!(texts(&drain(&mut b)), ["penanda"]);
}

#[test]
fn latar_belakang_memberi_tahu_tanpa_membocorkan_isi() {
    let w = World::new();
    let (_, mut b) = w.two();
    let _watch = background(&w, "a", &[]);
    b.send_text("isi yang rahasia").unwrap();
    eventually("notifikasi teks", || notes(&w).contains("Teks dari b masuk ke clipboard"));
    assert_eq!(clipboard(&w, "a").as_deref(), Some("isi yang rahasia"));
    send_file(&w, &mut b, "nama rahasia.txt");
    eventually("notifikasi file", || notes(&w).contains("File dari b"));
    assert_eq!(names_in(&w.downloads("a")), ["nama rahasia.txt"]);

    let log = std::fs::read_to_string(w.home().join("a/log")).unwrap();
    let output = std::fs::read_to_string(w.dir.path().join("keluaran-a")).unwrap();
    for (place, text) in [("notifikasi", notes(&w)), ("log", log), ("keluaran", output)] {
        assert!(!text.contains("rahasia"), "{place}: {text}");
    }
}

/// Tanpa terminal, macOS menahan program yang membuka folder Downloads sampai pengguna menjawab
/// izinnya. Jadi folder itu tidak boleh disentuh sebelum benar-benar ada file.
#[test]
fn folder_unduhan_tidak_disentuh_sebelum_ada_file() {
    let w = World::new();
    let (_, mut b) = w.two();
    let folder = w.downloads("a");
    let id = w.profile("a").state().unwrap().my_id();
    let leftover = folder.join(format!(".clip-{id}-abc.sebagian"));
    std::fs::write(&leftover, "sisa unduhan yang terputus").unwrap();
    let _watch = background(&w, "a", &[]);
    b.send_text("teks saja").unwrap();
    eventually("teks masuk", || clipboard(&w, "a").as_deref() == Some("teks saja"));
    assert!(leftover.exists(), "folder unduhan sudah dibuka padahal belum ada file");
    send_file(&w, &mut b, "satu.txt");
    eventually("file tersimpan dan sisanya dibuang", || names_in(&folder) == ["satu.txt"]);
}

/// Pengguna boleh menolak izin itu. Teks tetap jalan, dan file-nya menyusul setelah diizinkan.
#[test]
fn folder_yang_tidak_diizinkan_tidak_menahan_teks() {
    let w = World::new();
    let (_, mut b) = w.two();
    let folder = w.downloads("a");
    let allow = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let _watch = background(&w, "a", &[]);
    send_file(&w, &mut b, "satu.txt");
    eventually("diberi tahu cara mengizinkannya", || notes(&w).contains("Files and Folders"));
    b.send_text("tetap sampai").unwrap();
    eventually("teks masuk", || clipboard(&w, "a").as_deref() == Some("tetap sampai"));
    allow(0o755);
    // Kiriman berikutnya membawa serta yang tertunda.
    send_file(&w, &mut b, "dua.txt");
    eventually("kedua file tersimpan", || names_in(&folder) == ["dua.txt", "satu.txt"]);
    assert_eq!(notes(&w).matches("Files and Folders").count(), 1, "{}", notes(&w));
}

/// Relay yang menyembunyikan daftar baru, sampai diminta berhenti.
static HIDE_LIST: AtomicBool = AtomicBool::new(true);

fn hide_new_list(router: axum::Router) -> axum::Router {
    router.layer(axum::middleware::map_response(|mut reply: axum::response::Response| async {
        if HIDE_LIST.load(SeqCst)
            && let Some(version) = reply.headers_mut().get_mut("x-clip-list-version")
            && version.to_str().is_ok_and(|v| v.parse::<u64>().is_ok_and(|v| v > 2))
        {
            *version = "2".parse().unwrap();
        }
        reply
    }))
}

/// File yang tertahan karena daftarnya belum datang dilepas saat daftar itu tiba, tanpa item baru.
#[test]
fn file_dari_kotak_tunggu_tetap_diunduh() {
    let w = World::wrapped(hide_new_list);
    let (mut a, _) = w.two();
    let _watch = background(&w, "b", &[]);
    // `c` bergabung sesudahnya, tetapi `b` tidak diberi tahu. Kiriman Mac berikutnya memakai daftar itu.
    w.pair(&mut a, "c");
    send_file(&w, &mut a, "dari Mac.txt");
    eventually("item ditahan", || notes(&w).contains("menunggu daftar perangkat"));
    assert!(names_in(&w.downloads("b")).is_empty());
    HIDE_LIST.store(false, SeqCst);
    eventually("file diunduh", || names_in(&w.downloads("b")) == ["dari Mac.txt"]);
}

/// Selama `clip watch` dipakai di terminal, yang di latar belakang menunggu, bukan mati-hidup.
#[test]
fn latar_belakang_menunggu_giliran() {
    let w = World::new();
    let (_, mut b) = w.two();
    let terminal = watch(&w, "a", &[]);
    let mut waiting = background(&w, "a", &[]);
    b.send_text("pertama").unwrap();
    eventually("diterima yang di terminal", || clipboard(&w, "a").as_deref() == Some("pertama"));
    assert!(waiting.0.try_wait().unwrap().is_none(), "yang di latar belakang masih hidup");
    assert_eq!(notes(&w), "");
    drop(terminal);
    b.send_text("kedua").unwrap();
    eventually("diterima yang di latar belakang", || notes(&w).contains("Teks dari b"));
    assert_eq!(clipboard(&w, "a").as_deref(), Some("kedua"));
}

/// Relay bisa menjawab 401 kapan saja. Itu tidak boleh mematikan penerimaan untuk seterusnya, dan
/// pengguna cukup diberi tahu sekali.
#[test]
fn login_yang_ditolak_tidak_mematikan_latar_belakang() {
    let w = World::new();
    let (mut a, _) = w.two();
    a.revoke("b").unwrap();
    let mut watch = background(&w, "b", &[]);
    eventually("diberi tahu", || notes(&w).contains("menolak login"));
    // Cukup untuk beberapa percobaan ulang: jedanya 1, 2, lalu 4 detik.
    std::thread::sleep(Duration::from_millis(3500));
    assert!(watch.0.try_wait().unwrap().is_none(), "masih hidup");
    assert_eq!(notes(&w).matches("menolak login").count(), 1, "{}", notes(&w));
}
