//! Perintah `clip`.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use clip_cli::{
    Autostart, CliError, Client, Clipboard, Event, FileClipboard, FileProblem, Job, Notifier, Profile, Seen, Status,
    SystemClipboard, send_copies, system_time,
};
use clip_core::Error;
use clip_core::names::DeviceName;

mod qr;

type Result<T> = std::result::Result<T, CliError>;

#[derive(Parser)]
#[command(name = "clip", version, about = "Kirim teks dan file terenkripsi antarperangkat milikmu")]
struct Cli {
    /// Profil yang dipakai. Dengan ini satu Mac bisa berperan sebagai beberapa perangkat.
    #[arg(long, global = true, default_value = "utama", env = "CLIP_PROFILE")]
    profile: String,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Buat grup baru dengan Mac ini sebagai perangkat induk
    Init {
        /// Alamat relay, misalnya https://relay.example
        #[arg(long)]
        relay: String,
        /// Token pemasangan yang sama dengan CLIP_INSTALL_TOKEN di relay
        #[arg(long, env = "CLIP_INSTALL_TOKEN", hide_env_values = true)]
        token: String,
        /// Nama perangkat ini
        #[arg(long, default_value = "macbook")]
        name: String,
    },
    /// Tampilkan QR dan tambahkan satu perangkat
    Pair,
    /// Gabung ke grup dengan isi QR
    Join {
        /// Isi QR sebagai teks. Kalau kosong, dibaca dari masukan standar.
        qr: Option<String>,
        /// Nama perangkat ini
        #[arg(long)]
        name: Option<String>,
    },
    /// Kirim teks ke semua perangkat lain
    Send {
        /// Teksnya. Kalau kosong, diambil dari clipboard; `-` berarti dari masukan standar.
        text: Option<String>,
    },
    /// Kirim satu file, paling besar 100 MB
    File { path: PathBuf },
    /// Terima kiriman: teks masuk ke clipboard, file masuk ke folder unduhan
    Watch {
        /// Ambil yang sudah ada, lalu selesai
        #[arg(long)]
        once: bool,
        /// Folder untuk file yang diterima (bawaan: ~/Downloads)
        #[arg(long)]
        folder: Option<PathBuf>,
        /// Kirim juga setiap teks yang disalin di Mac ini, kecuali yang ditandai rahasia
        #[arg(long, conflicts_with = "once")]
        kirim: bool,
        /// Untuk `clip autostart`: pesannya menjadi notifikasi, dan gangguan tidak menghentikannya
        #[arg(long, hide = true, conflicts_with = "once")]
        background: bool,
    },
    /// Terima otomatis setiap kali kamu login, tanpa terminal. Tanpa pilihan, tampilkan keadaannya.
    Autostart {
        #[command(subcommand)]
        turn: Option<Turn>,
    },
    /// Tampilkan daftar perangkat
    Devices,
    /// Cabut satu perangkat dari grup
    Revoke { name: String },
}

#[derive(Subcommand)]
enum Turn {
    /// Nyalakan sekarang, dan setiap kali login
    On {
        /// Kirim juga setiap teks yang disalin di Mac ini, kecuali yang ditandai rahasia
        #[arg(long)]
        kirim: bool,
    },
    /// Matikan
    Off,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("clip: {e}");
            ExitCode::FAILURE
        }
    }
}

fn home() -> PathBuf {
    match std::env::var_os("CLIP_HOME") {
        Some(dir) => dir.into(),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/clip"),
    }
}

/// `CLIP_CLIPBOARD_FILE` mengganti clipboard sistem dengan berkas biasa. Hanya untuk test.
fn clipboard() -> Result<Box<dyn Clipboard>> {
    match std::env::var_os("CLIP_CLIPBOARD_FILE") {
        Some(path) => Ok(Box::new(FileClipboard(path.into()))),
        None => Ok(Box::new(SystemClipboard::new()?)),
    }
}

fn run(cli: Cli) -> Result<()> {
    let profile = Profile::new(&home(), &cli.profile)?;
    match cli.command {
        Command::Init { relay, token, name } => {
            Client::init(profile, &relay, &token, &name)?;
            println!("Grup siap. Tambahkan perangkat dengan `clip pair`.");
            Ok(())
        }
        Command::Pair => pair(&mut Client::open(profile)?),
        Command::Join { qr, name } => join(profile, qr, name.unwrap_or(cli.profile)),
        Command::Send { text } => {
            let text = match text.as_deref() {
                None => clipboard()?.read()?,
                Some("-") => read_stdin()?,
                Some(text) => text.to_owned(),
            };
            finish(Client::open(profile)?, |c| c.send_text(&text), "Terkirim.")
        }
        Command::File { path } => finish(Client::open(profile)?, |c| c.send_file(&path), "Terkirim."),
        Command::Watch { once: true, folder, .. } => receive_once(profile, folder),
        Command::Watch { folder, kirim, background, .. } => watch(&cli.profile, folder, kirim, background),
        Command::Autostart { turn } => autostart(&profile, &cli.profile, turn),
        Command::Devices => devices(&Client::open(profile)?),
        Command::Revoke { name } => {
            let done = format!("{} dicabut. Item berikutnya tidak bisa ia baca.", DeviceName::clean(&name));
            finish(Client::open(profile)?, |c| c.revoke(&name), &done)
        }
    }
}

/// Jalankan satu perintah, tampilkan kejadian yang ikut muncul, baru laporkan hasilnya.
fn finish(mut client: Client, work: impl FnOnce(&mut Client) -> Result<()>, done: &str) -> Result<()> {
    let result = work(&mut client);
    show(client.take_events(), &Screen::Terminal, &mut |text| clipboard()?.write(text));
    result.map(|()| println!("{done}"))
}

fn read_stdin() -> Result<String> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    Ok(text)
}

fn pair(client: &mut Client) -> Result<()> {
    let show_qr = |qr: &clip_core::pairing::QrPayload| {
        let text = qr.to_text();
        if let Some(art) = qr::draw(&text) {
            println!("{art}");
        }
        println!("Pindai QR ini dari perangkat baru, atau tempel teks ini di sana:\n\n{}\n", *text);
        println!("QR ini berlaku dua menit dan hanya bisa dicoba sekali.");
    };
    let result = client.pair(show_qr, ask_code);
    show(client.take_events(), &Screen::Terminal, &mut |text| clipboard()?.write(text));
    println!("{} sekarang ada di daftar perangkat.", result?);
    Ok(())
}

/// Minta kode tanpa pernah menampilkan yang benar.
fn ask_code(name: &DeviceName) -> Result<String> {
    println!("\nPerangkat bernama \"{name}\" ingin bergabung.");
    println!(
        "Kalau perangkatmu tidak menampilkan kode apa pun, orang lain yang memakai QR ini: tekan Enter untuk batal."
    );
    let mut input = std::io::stdin().lock();
    loop {
        print!("Ketik 6 digit yang tampil di perangkat itu: ");
        std::io::stdout().flush()?;
        let mut line = String::new();
        input.read_line(&mut line)?;
        let code: String = line.split_whitespace().collect();
        if code.is_empty() {
            return Err(CliError::Cancelled);
        }
        if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(code);
        }
        println!("Kodenya 6 angka.");
    }
}

fn join(profile: Profile, qr: Option<String>, name: String) -> Result<()> {
    let qr = match qr {
        Some(qr) => qr,
        None => read_stdin()?,
    };
    Client::join(profile, &qr, &name, |code| {
        println!("Terhubung ke Mac. Ketik kode ini di sana: {code}");
    })?;
    println!("Selesai. Perangkat ini sudah masuk grup.");
    Ok(())
}

fn devices(client: &Client) -> Result<()> {
    let state = client.state()?;
    for d in state.list().iter() {
        let mut notes = Vec::new();
        if d.id == state.list().mac().id {
            notes.push("Mac");
        }
        if d.id == state.my_id() {
            notes.push("perangkat ini");
        }
        println!("{:<32} {}", d.name.as_str(), notes.join(", "));
    }
    println!("\nDaftar versi {}.", state.list().version().0);
    Ok(())
}

fn autostart(profile: &Profile, name: &str, turn: Option<Turn>) -> Result<()> {
    let user = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let launchctl = std::env::var_os("CLIP_LAUNCHCTL").unwrap_or_else(|| "/bin/launchctl".into());
    let service = Autostart::new(&user, name, launchctl)?;
    let does = |sends| if sends { "menerima dan mengirim otomatis" } else { "menerima otomatis" };
    match turn {
        Some(Turn::On { kirim }) => {
            // Profil yang belum ada lebih baik ketahuan sekarang daripada di latar belakang.
            profile.state()?;
            // launchd memulai dengan lingkungan kosong. Bawa yang menentukan letak profil dan clipboard.
            let env = ["CLIP_HOME", "CLIP_CLIPBOARD_FILE", "CLIP_NOTIFIER"];
            let env = env.into_iter().filter_map(|name| Some((name, std::env::var(name).ok()?))).collect();
            let errors = profile.dir().join("autostart.log");
            service.on(&Job {
                program: &std::env::current_exe()?,
                profile: name,
                sends: kirim,
                errors: &errors,
                env,
            })?;
            println!("Mac ini sekarang {}, juga setelah dinyalakan ulang.", does(kirim));
            if kirim {
                println!(
                    "Setiap teks yang kamu salin terkirim ke semua perangkat di grup. Salinan yang ditandai rahasia oleh \
                     password manager dilewati, tetapi password yang disalin dari tempat lain tidak."
                );
            }
        }
        Some(Turn::Off) => {
            service.off()?;
            println!("Mati. Kiriman untuk Mac ini menunggu di relay, paling lama 24 jam.");
        }
        None => match service.status() {
            Status::Off => println!("Mati. Nyalakan dengan `clip autostart on`."),
            Status::On { sends, running: true } => println!("Menyala: {}.", does(sends)),
            Status::On { .. } => println!(
                "Terpasang, tetapi sedang tidak berjalan. Jalankan lagi `clip autostart on`, dan lihat {} kalau berulang.",
                profile.dir().join("autostart.log").display()
            ),
        },
    }
    Ok(())
}

/// Ke mana pesan untuk pengguna pergi.
#[derive(Clone)]
enum Screen {
    Terminal,
    Background(Arc<Background>),
}

struct Background {
    notifier: Mutex<Notifier>,
    profile: Profile,
}

impl Screen {
    fn say(&self, line: &str) {
        match self {
            Screen::Terminal => println!("{line}"),
            Screen::Background(there) => {
                // Notifikasi cepat hilang, dan mungkin tidak diizinkan. Log-nya tetap ada.
                there.profile.log(system_time(), line);
                there.notifier.lock().unwrap_or_else(PoisonError::into_inner).show(line);
            }
        }
    }

    fn warn(&self, line: &str) {
        match self {
            Screen::Terminal => eprintln!("{line}"),
            Screen::Background(_) => self.say(line),
        }
    }

    /// Notifikasi bisa terbaca di layar terkunci, jadi nama file tidak ikut disebut.
    fn discreet(&self) -> bool {
        matches!(self, Screen::Background(_))
    }
}

fn open_client(profile: Profile, folder: Option<PathBuf>) -> Result<Client> {
    let mut client = Client::open(profile)?;
    if let Some(folder) = folder {
        client.set_downloads(folder);
    }
    Ok(client)
}

fn receive_once(profile: Profile, folder: Option<PathBuf>) -> Result<()> {
    let _lock = profile.try_lock("watch.lock")?.ok_or(CliError::WatchRunning)?;
    let mut client = open_client(profile, folder)?;
    client.clean_partial_downloads();
    let show = |events| show(events, &Screen::Terminal, &mut |text| clipboard()?.write(text));
    loop {
        let found = client.poll(Some(0));
        show(client.take_events());
        if !found? {
            break;
        }
    }
    let result = client.download_pending();
    show(client.take_events());
    result
}

/// Unduh file di thread sendiri, dan kembalikan saluran untuk membangunkannya.
///
/// Unduhan bisa lama. Selain itu, tanpa terminal macOS menahan program yang membuka folder Downloads
/// sampai pengguna menjawab izinnya. Teks tidak boleh ikut tertahan oleh keduanya.
fn fetch_files(mut client: Client, screen: Screen) -> SyncSender<()> {
    let (arrived, wake) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let (mut clean, mut told) = (false, false);
        let mut pause = Duration::from_secs(1);
        loop {
            // Folder unduhan baru disentuh kalau memang ada file untuknya.
            let result = client.awaits_files().and_then(|any| {
                if any && !clean {
                    client.clean_partial_downloads();
                    clean = true;
                }
                if any { client.download_pending() } else { Ok(()) }
            });
            show(client.take_events(), &screen, &mut |_| Ok(()));
            let Err(e) = result else {
                (told, pause) = (false, Duration::from_secs(1));
                match wake.recv() {
                    Ok(()) => continue,
                    Err(_) => return,
                }
            };
            // Gangguan jaringan sudah dilaporkan penerima teks.
            if let (false, CliError::Io(e)) = (told, &e) {
                screen.warn(&not_saved(e));
                told = true;
            }
            if wake.recv_timeout(pause) == Err(RecvTimeoutError::Disconnected) {
                return;
            }
            pause = (pause * 2).min(Duration::from_secs(300));
        }
    });
    arrived
}

fn not_saved(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        "File yang datang belum bisa disimpan, karena macOS belum mengizinkan clip membuka folder unduhan. \
         Izinkan di System Settings, Privacy & Security, Files and Folders."
            .into()
    } else {
        format!("File yang datang belum bisa disimpan: {e}.")
    }
}

fn watch(name: &str, folder: Option<PathBuf>, sends: bool, background: bool) -> Result<()> {
    let profile = || Profile::new(&home(), name);
    let (screen, _lock) = if background {
        let program = std::env::var_os("CLIP_NOTIFIER").unwrap_or_else(|| "/usr/bin/osascript".into());
        let there = Background { notifier: Mutex::new(Notifier::new(program)), profile: profile()? };
        // Menunggu giliran, supaya tidak mati-hidup selama `clip watch` dipakai di terminal.
        (Screen::Background(Arc::new(there)), profile()?.lock("watch.lock")?)
    } else {
        (Screen::Terminal, profile()?.try_lock("watch.lock")?.ok_or(CliError::WatchRunning)?)
    };
    let mut client = Client::open(profile()?)?;
    let arrived = fetch_files(open_client(profile()?, folder)?, screen.clone());
    let mut board = clipboard()?;
    let seen = Arc::new(Seen::new(&mut *board));
    if sends {
        let screen = screen.clone();
        send_copies(clipboard, seen.clone(), Client::open(profile()?)?, move |client, sent| {
            show(client.take_events(), &screen, &mut |text| clipboard()?.write(text));
            match sent {
                Ok(chars) if !background => println!("Terkirim otomatis ({chars} karakter)."),
                // Sudah aman di kotak keluar, atau memang belum ada perangkat lain di grup.
                Ok(_) | Err(CliError::Queued | CliError::Core(Error::NoRecipients)) => {}
                Err(e) => screen.warn(&format!("Salinan terakhir tidak terkirim: {e}.")),
            }
        });
    }
    if !background {
        println!("Menunggu kiriman. Ctrl-C untuk berhenti.");
    }
    let mut show = |events| show(events, &screen, &mut |text| seen.write(&mut *board, text));
    let mut pause = Duration::from_secs(1);
    // Di latar belakang, satu gangguan cukup diberitahukan sekali.
    let mut told = false;
    loop {
        let started = Instant::now();
        let result = client.poll(None);
        show(client.take_events());
        match result {
            Err(CliError::NoProfile) if background => {
                screen.warn("Profil ini sudah tidak ada, jadi clip berhenti.");
                return Ok(());
            }
            Err(e) if e.is_temporary() || background => {
                let longest = Duration::from_secs(if e.is_temporary() { 30 } else { 300 });
                if !background {
                    eprintln!("{e}; mencoba lagi dalam {} detik", pause.as_secs());
                } else if !told && (pause >= longest || !e.is_temporary()) {
                    // Jaringan yang putus sebentar itu wajar. Yang lain perlu diketahui saat itu juga.
                    screen.warn(&format!("Gangguan: {e}. Tetap dicoba di latar belakang."));
                    told = true;
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(longest);
            }
            Err(e) => return Err(e),
            Ok(found) => {
                pause = Duration::from_secs(1);
                told = false;
                // Juga tanpa item baru: daftar yang baru tiba bisa melepas file dari kotak tunggu. Penuh
                // berarti pengunduhnya memang sudah akan melihat lagi.
                let _ = arrived.try_send(());
                // Relay yang menjawab "kosong" tanpa menunggu, atau yang terus mengirim sampah, tidak
                // boleh membuat program ini berputar tanpa henti.
                let hurried = !found && started.elapsed() < Duration::from_secs(1);
                if hurried || client.junk_in_a_row() > 20 {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }
}

fn show(events: Vec<Event>, screen: &Screen, write: &mut dyn FnMut(&str) -> Result<()>) {
    for event in events {
        match event {
            Event::Text { from, text, .. } => match write(&text) {
                Ok(()) => {
                    screen.say(&format!("Teks dari {from} masuk ke clipboard ({} karakter).", text.chars().count()));
                }
                Err(e) => screen.warn(&format!("Teks dari {from} diterima, tetapi {e}.")),
            },
            Event::File { from, size, .. } if screen.discreet() => {
                screen.say(&format!("File dari {from} masuk ke folder unduhan ({}).", human(size)));
            }
            Event::File { from, path, size } => {
                screen.say(&format!("File dari {from}: {} ({}).", path.display(), human(size)));
            }
            Event::FileFailed { from, name, why } => {
                let why = match why {
                    FileProblem::Gone => "sudah tidak ada di relay",
                    FileProblem::Damaged => "isinya bukan yang dibuat pengirim",
                    FileProblem::TooBig => "terlalu besar",
                };
                let file = if screen.discreet() { "File".to_owned() } else { format!("File \"{name}\"") };
                screen.say(&format!("{file} dari {from} tidak diterima: {why}."));
            }
            Event::Missing { from, count } => screen.say(&format!("{count} item dari {from} tidak sampai.")),
            Event::Rejected => screen.say("Item ditolak."),
            Event::Held { from, claimed } => screen.say(&format!(
                "Item dari {from} menunggu daftar perangkat versi {}. Mengirim dihentikan dulu.",
                claimed.0
            )),
            Event::OlderList { from } => screen.say(&format!("{from} masih memakai daftar perangkat yang lama.")),
            Event::ListChanged { added, removed } => {
                added.iter().for_each(|name| screen.say(&format!("Perangkat baru di grup: {name}.")));
                removed.iter().for_each(|name| screen.say(&format!("Perangkat dicabut dari grup: {name}.")));
            }
            Event::Unsent { count } => screen.say(&format!(
                "{count} item yang belum terkirim dibatalkan, karena penerimanya dicabut. Kirim lagi kalau perlu."
            )),
            Event::UploadLost => screen.say("Satu file batal terkirim karena terlalu lama menunggu. Kirim lagi."),
            Event::OverdueClaim { from, claimed } => screen.say(&format!(
                "{from} menyebut daftar perangkat versi {}, tetapi daftarnya belum datang. \
                 Relay menahannya, atau {from} berbohong. Mengirim masih dihentikan.",
                claimed.0
            )),
            Event::RelayAhead { relay, mine } => screen.say(&format!(
                "Relay menyebut daftar versi {}, padahal Mac ini baru membuat versi {}. \
                 Kalau profil ini dipulihkan dari backup lama, pasangkan ulang semuanya dari awal.",
                relay.0, mine.0
            )),
        }
    }
}

fn human(size: u64) -> String {
    match size {
        0..1024 => format!("{size} byte"),
        1024..1_048_576 => format!("{} KB", size / 1024),
        _ => format!("{},{} MB", size / 1_048_576, size % 1_048_576 * 10 / 1_048_576),
    }
}
