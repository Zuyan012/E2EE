//! Perintah `clip`.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use clip_cli::{CliError, Client, Clipboard, Event, FileClipboard, FileProblem, Profile, SystemClipboard};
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
    },
    /// Tampilkan daftar perangkat
    Devices,
    /// Cabut satu perangkat dari grup
    Revoke { name: String },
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
        Command::Watch { once, folder } => {
            let mut client = Client::open(profile)?;
            if let Some(folder) = folder {
                client.set_downloads(folder);
            }
            watch(&mut client, once)
        }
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
    show(client.take_events());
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
    show(client.take_events());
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

fn watch(client: &mut Client, once: bool) -> Result<()> {
    let Some(_lock) = client.profile().try_lock("watch.lock")? else {
        return Err(CliError::WatchRunning);
    };
    client.clean_partial_downloads();
    if once {
        loop {
            let found = client.poll(Some(0));
            show(client.take_events());
            if !found? {
                break;
            }
        }
        let result = client.download_pending();
        show(client.take_events());
        return result;
    }
    println!("Menunggu kiriman. Ctrl-C untuk berhenti.");
    let mut pause = Duration::from_secs(1);
    loop {
        let started = Instant::now();
        let polled = client.poll(None);
        // Tampilkan dulu yang sudah diterima, sebelum unduhan yang mungkin lama.
        show(client.take_events());
        let result = polled.and_then(|found| client.download_pending().map(|()| found));
        show(client.take_events());
        match result {
            Err(e) if e.is_temporary() => {
                eprintln!("{e}; mencoba lagi dalam {} detik", pause.as_secs());
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_secs(30));
            }
            Err(e) => return Err(e),
            Ok(found) => {
                pause = Duration::from_secs(1);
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

fn show(events: Vec<Event>) {
    for event in events {
        match event {
            Event::Text { from, text, .. } => match clipboard().and_then(|mut c| c.write(&text)) {
                Ok(()) => println!("Teks dari {from} masuk ke clipboard ({} karakter).", text.chars().count()),
                Err(e) => eprintln!("Teks dari {from} diterima, tetapi {e}."),
            },
            Event::File { from, path, size } => {
                println!("File dari {from}: {} ({}).", path.display(), human(size));
            }
            Event::FileFailed { from, name, why } => {
                let why = match why {
                    FileProblem::Gone => "sudah tidak ada di relay",
                    FileProblem::Damaged => "isinya bukan yang dibuat pengirim",
                    FileProblem::TooBig => "terlalu besar",
                };
                println!("File \"{name}\" dari {from} tidak diterima: {why}.");
            }
            Event::Missing { from, count } => println!("{count} item dari {from} tidak sampai."),
            Event::Rejected => println!("Item ditolak."),
            Event::Held { from, claimed } => {
                println!("Item dari {from} menunggu daftar perangkat versi {}. Mengirim dihentikan dulu.", claimed.0);
            }
            Event::OlderList { from } => println!("{from} masih memakai daftar perangkat yang lama."),
            Event::ListChanged { added, removed } => {
                added.iter().for_each(|name| println!("Perangkat baru di grup: {name}."));
                removed.iter().for_each(|name| println!("Perangkat dicabut dari grup: {name}."));
            }
            Event::Unsent { count } => {
                println!(
                    "{count} item yang belum terkirim dibatalkan, karena penerimanya dicabut. Kirim lagi kalau perlu."
                );
            }
            Event::UploadLost => println!("Satu file batal terkirim karena terlalu lama menunggu. Kirim lagi."),
            Event::OverdueClaim { from, claimed } => println!(
                "{from} menyebut daftar perangkat versi {}, tetapi daftarnya belum datang. \
                 Relay menahannya, atau {from} berbohong. Mengirim masih dihentikan.",
                claimed.0
            ),
            Event::RelayAhead { relay, mine } => println!(
                "Relay menyebut daftar versi {}, padahal Mac ini baru membuat versi {}. \
                 Kalau profil ini dipulihkan dari backup lama, pasangkan ulang semuanya dari awal.",
                relay.0, mine.0
            ),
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
