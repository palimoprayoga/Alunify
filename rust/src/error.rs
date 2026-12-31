use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Sesi habis atau dicabut. Tampilkan layar login.
    LoginRequired,
    /// Spotify meminta menunggu sekian detik.
    RateLimited { retry_after_secs: u64 },
    /// Biasanya: bukan Premium, atau akun belum terdaftar sebagai pengguna aplikasi.
    Forbidden(String),
    /// Belum ada pemutar yang aktif.
    NotFound(String),
    Api { status: u16, message: String },
    Network(String),
    Decode(String),
    /// Balasan login tidak cocok dengan permintaan login kita.
    StateMismatch,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::LoginRequired => write!(f, "Please sign in again."),
            Error::RateLimited { retry_after_secs } => {
                write!(f, "Too many requests. Try again in {retry_after_secs} seconds.")
            }
            Error::Forbidden(m) => write!(f, "Spotify refused this: {m}"),
            Error::NotFound(m) => write!(f, "Not found: {m}"),
            Error::Api { status, message } => write!(f, "Spotify error {status}: {message}"),
            Error::Network(m) => write!(f, "No connection: {m}"),
            Error::Decode(m) => write!(f, "Unexpected reply from Spotify: {m}"),
            Error::StateMismatch => write!(f, "Sign-in was interrupted. Try again."),
        }
    }
}

impl std::error::Error for Error {}
