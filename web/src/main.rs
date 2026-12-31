//! Versi PC. Login disimpan di memori saja, jadi menutup jendela program berarti keluar.
use alun_web::{start, Options, HOST};

fn main() {
    let home = format!("http://{HOST}/");
    let running = match start(Options::default()) {
        Ok(r) => r,
        Err(e) => {
            println!("Alunify tidak bisa mulai: {e}");
            println!("Mungkin Alunify sudah berjalan. Coba buka {home}");
            println!("Tekan Enter untuk menutup.");
            let _ = std::io::stdin().read_line(&mut String::new());
            return;
        }
    };
    println!("Alunify berjalan di {home}");
    println!("Tutup jendela ini untuk menghentikan musik dan keluar.");
    if std::env::var_os("ALUN_NO_BROWSER").is_none() {
        open_browser(&home);
    }
    running.wait();
}

fn open_browser(url: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if r.is_err() {
        println!("Buka alamat itu di Chrome atau Edge.");
    }
}
