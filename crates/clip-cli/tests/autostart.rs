//! `clip autostart`, dengan launchctl tiruan dan folder rumah sementara.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

use common::*;

/// Berperan sebagai launchd: ingat apakah layanannya dimuat, dan catat setiap perintah.
const LAUNCHCTL: &str = r#"#!/bin/sh
cd "$(dirname "$0")"
echo "$1" >> perintah
case "$1" in
  bootstrap)
    [ -e tolak ] && { echo "Bootstrap failed: 119: Service is disabled" >&2; exit 119; }
    [ -e dimuat ] && { echo "Bootstrap failed: 5: Input/output error" >&2; exit 5; }
    touch dimuat ;;
  bootout) [ -e dimuat ] || { echo "Boot-out failed: 3: No such process" >&2; exit 3; }; rm dimuat ;;
  print) [ -e dimuat ] || exit 113; printf '\tstate = running\n' ;;
esac
"#;

struct Mac {
    w: World,
}

impl Mac {
    fn new() -> Mac {
        let mac = Mac { w: World::new() };
        std::fs::create_dir_all(mac.user()).unwrap();
        std::os::unix::fs::symlink(mac.w.home(), mac.home()).unwrap();
        std::fs::create_dir_all(mac.launchd("")).unwrap();
        std::fs::write(mac.launchd("launchctl"), LAUNCHCTL).unwrap();
        std::fs::set_permissions(mac.launchd("launchctl"), std::fs::Permissions::from_mode(0o755)).unwrap();
        mac
    }

    fn user(&self) -> PathBuf {
        self.w.dir.path().join("pengguna")
    }

    /// Folder profil. Namanya memuat karakter yang punya arti khusus di XML, dan ikut tertulis di plist.
    fn home(&self) -> PathBuf {
        self.user().join("Tom & <Jerry>")
    }

    fn launchd(&self, name: &str) -> PathBuf {
        self.w.dir.path().join("launchd").join(name)
    }

    fn plist(&self) -> PathBuf {
        self.user().join("Library/LaunchAgents/clip.autostart.a.plist")
    }

    fn autostart(&self, profile: &str, args: &[&str]) -> Output {
        let mut cmd = clip(&self.w, profile);
        cmd.env("HOME", self.user()).env("CLIP_HOME", self.home()).env("CLIP_LAUNCHCTL", self.launchd("launchctl"));
        run(cmd.arg("autostart").args(args))
    }

    /// Satu nilai dari berkas plist, dibaca alat milik macOS.
    fn value(&self, key: &str) -> String {
        let out = Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(self.plist()).output();
        String::from_utf8(out.unwrap().stdout).unwrap().trim_end().to_owned()
    }

    fn arguments(&self) -> Vec<String> {
        let count = self.value("ProgramArguments").parse().unwrap();
        (0..count).map(|n: usize| self.value(&format!("ProgramArguments.{n}"))).collect()
    }
}

#[test]
fn on_memasang_layanan_yang_menerima_saja() {
    let mac = Mac::new();
    mac.w.init("a");
    let out = mac.autostart("a", &["on"]);
    assert!(out.status.success(), "{out:?}");
    assert!(stdout(&out).contains("menerima otomatis"), "{out:?}");

    assert!(Command::new("/usr/bin/plutil").arg("-lint").arg(mac.plist()).output().unwrap().status.success());
    assert_eq!(mac.value("Label"), "clip.autostart.a");
    assert_eq!(mac.arguments(), [env!("CARGO_BIN_EXE_clip"), "--profile", "a", "watch", "--background"]);
    assert_eq!(mac.value("RunAtLoad"), "true");
    // Selesai dengan baik berarti memang mau berhenti. Selain itu, nyalakan lagi.
    assert_eq!(mac.value("KeepAlive.SuccessfulExit"), "false");
    // Folder profilnya sama dengan yang dipakai perintah ini.
    assert_eq!(mac.value("EnvironmentVariables.CLIP_HOME"), mac.home().to_str().unwrap());
    assert_eq!(mac.value("StandardErrorPath"), mac.home().join("a/autostart.log").to_str().unwrap());

    let status = stdout(&mac.autostart("a", &[]));
    assert!(status.contains("Menyala") && !status.contains("mengirim"), "{status}");
}

#[test]
fn on_lagi_mengganti_pilihan_yang_lama() {
    let mac = Mac::new();
    mac.w.init("a");
    assert!(mac.autostart("a", &["on"]).status.success());
    let out = mac.autostart("a", &["on", "--kirim"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(mac.arguments().last().unwrap(), "--kirim");
    assert!(stdout(&mac.autostart("a", &[])).contains("menerima dan mengirim"));
    // Kembali ke menerima saja.
    assert!(mac.autostart("a", &["on"]).status.success());
    assert!(!mac.arguments().contains(&"--kirim".to_owned()));
}

#[test]
fn off_menghentikan_dan_menghapus() {
    let mac = Mac::new();
    mac.w.init("a");
    assert!(stdout(&mac.autostart("a", &[])).contains("Mati"));
    assert!(mac.autostart("a", &["on"]).status.success());
    assert!(mac.autostart("a", &["off"]).status.success());
    assert!(!mac.plist().exists() && !mac.launchd("dimuat").exists());
    assert!(stdout(&mac.autostart("a", &[])).contains("Mati"));
    assert!(mac.autostart("a", &["off"]).status.success(), "mematikan yang sudah mati bukan kesalahan");
}

#[test]
fn terpasang_tetapi_tidak_berjalan() {
    let mac = Mac::new();
    mac.w.init("a");
    assert!(mac.autostart("a", &["on"]).status.success());
    std::fs::remove_file(mac.launchd("dimuat")).unwrap();
    assert!(stdout(&mac.autostart("a", &[])).contains("tidak berjalan"));
}

#[test]
fn tanpa_profil_tidak_ada_yang_dipasang() {
    let mac = Mac::new();
    let out = mac.autostart("a", &["on"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("clip init"), "{out:?}");
    assert!(!mac.plist().exists() && !mac.launchd("perintah").exists());
}

/// Kalau launchd menolak, jangan sisakan berkas yang akan menyala sendiri pada login berikutnya.
#[test]
fn penolakan_launchd_disampaikan_dan_tidak_meninggalkan_sisa() {
    let mac = Mac::new();
    mac.w.init("a");
    std::fs::write(mac.launchd("tolak"), "").unwrap();
    let out = mac.autostart("a", &["on"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Service is disabled"), "{out:?}");
    assert!(!mac.plist().exists());
}
