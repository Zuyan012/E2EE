//! Menyalakan `clip watch` lewat launchd setiap kali pengguna login.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::CliError;

type Result<T> = std::result::Result<T, CliError>;

/// `bootout` kembali sebelum proses lamanya benar-benar berhenti, dan selama itu `bootstrap` ditolak.
const TRIES: u32 = 10;
const PAUSE: Duration = Duration::from_millis(200);

pub struct Autostart {
    label: String,
    plist: PathBuf,
    /// Sesi login pengguna ini, misalnya `gui/501`.
    domain: String,
    launchctl: OsString,
}

/// Yang dijalankan launchd.
pub struct Job<'a> {
    pub program: &'a Path,
    pub profile: &'a str,
    pub sends: bool,
    /// Hanya terisi kalau programnya mati mendadak.
    pub errors: &'a Path,
    pub env: Vec<(&'static str, String)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    On { sends: bool, running: bool },
}

impl Autostart {
    /// `home` adalah folder rumah pengguna, dan `launchctl` biasanya `/bin/launchctl`.
    pub fn new(home: &Path, profile: &str, launchctl: OsString) -> Result<Self> {
        let label = format!("clip.autostart.{profile}");
        let plist = home.join("Library/LaunchAgents").join(format!("{label}.plist"));
        Ok(Autostart { label, plist, domain: format!("gui/{}", std::fs::metadata(home)?.uid()), launchctl })
    }

    /// Pasang dan nyalakan. Yang sudah menyala diganti, termasuk versi programnya.
    pub fn on(&self, job: &Job) -> Result<()> {
        let dir = self.plist.parent().unwrap_or(Path::new("/"));
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(self.describe(job).as_bytes())?;
        tmp.persist(&self.plist).map_err(|e| e.error)?;
        // Gagal kalau memang belum menyala.
        let _ = self.launchctl(["bootout", &self.target()]);
        let mut refused = String::new();
        for _ in 0..TRIES {
            match self.launchctl([OsStr::new("bootstrap"), self.domain.as_ref(), self.plist.as_ref()]) {
                Ok(_) => return Ok(()),
                Err(why) => refused = why,
            }
            std::thread::sleep(PAUSE);
        }
        // Tanpa ini, layanan yang baru dilaporkan gagal akan menyala sendiri pada login berikutnya.
        std::fs::remove_file(&self.plist)?;
        Err(CliError::Launchd(refused))
    }

    pub fn off(&self) -> Result<()> {
        let _ = self.launchctl(["bootout", &self.target()]);
        match std::fs::remove_file(&self.plist) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub fn status(&self) -> Status {
        let Ok(plist) = std::fs::read_to_string(&self.plist) else { return Status::Off };
        let running = self.launchctl(["print", &self.target()]).is_ok_and(|out| out.contains("state = running"));
        Status::On { sends: plist.contains("<string>--kirim</string>"), running }
    }

    fn target(&self) -> String {
        format!("{}/{}", self.domain, self.label)
    }

    fn launchctl<S: AsRef<OsStr>>(&self, args: impl IntoIterator<Item = S>) -> std::result::Result<String, String> {
        let out = Command::new(&self.launchctl).args(args).output().map_err(|e| e.to_string())?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
    }

    fn describe(&self, job: &Job) -> String {
        let string = |text: &str| format!("<string>{}</string>", escape(text));
        let path = |path: &Path| string(&path.to_string_lossy());
        let mut args = vec![path(job.program)];
        args.extend(["--profile", job.profile, "watch", "--background"].map(string));
        args.extend(job.sends.then(|| string("--kirim")));
        let env: String = job.env.iter().map(|(name, value)| format!("<key>{name}</key>{}\n", string(value))).collect();
        // Selesai dengan baik berarti profilnya sudah dihapus. Selain itu, nyalakan lagi.
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key>{label}
<key>ProgramArguments</key>
<array>
{args}
</array>
<key>EnvironmentVariables</key>
<dict>
{env}</dict>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key>
<dict>
<key>SuccessfulExit</key><false/>
</dict>
<key>ThrottleInterval</key><integer>30</integer>
<key>StandardErrorPath</key>{errors}
</dict>
</plist>
"#,
            label = string(&self.label),
            args = args.join("\n"),
            errors = path(job.errors),
        )
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
