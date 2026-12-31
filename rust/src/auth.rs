use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::Error;

/// Hanya izin yang benar-benar dipakai aplikasi.
pub const SCOPES: &str = "streaming user-read-email user-read-private playlist-read-private \
playlist-read-collaborative user-library-read user-library-modify playlist-modify-private playlist-modify-public user-read-playback-state user-modify-playback-state";

/// Satu percobaan login. Simpan sampai Spotify mengembalikan kode.
#[derive(Clone)]
pub struct Pkce {
    pub verifier: String,
    pub state: String,
}

impl Pkce {
    pub fn new() -> Result<Self, Error> {
        Ok(Self { verifier: random(64)?, state: random(16)? })
    }

    pub fn challenge(&self) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()))
    }

    /// Alamat halaman login resmi Spotify. Dibuka di browser, bukan di dalam aplikasi.
    pub fn authorize_url(&self, client_id: &str, redirect_uri: &str) -> String {
        format!(
            "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&state={}&code_challenge_method=S256&code_challenge={}",
            encode(client_id), encode(SCOPES), encode(redirect_uri), encode(&self.state), self.challenge()
        )
    }

    pub fn check_state(&self, returned: &str) -> Result<(), Error> {
        if returned == self.state { Ok(()) } else { Err(Error::StateMismatch) }
    }
}

fn random(bytes: usize) -> Result<String, Error> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| Error::Network(format!("random source: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

/// Disimpan tampilan di penyimpanan terenkripsi HP.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Token {
    pub access: String,
    pub refresh: String,
    pub expires_at: u64,
    /// Izin yang benar-benar diberikan. Kosong untuk login dari versi lama.
    #[serde(default)]
    pub scope: String,
}

// Isi token tidak boleh ikut tercetak di log.
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Token {{ expires_at: {} }}", self.expires_at)
    }
}

impl Token {
    pub fn can(&self, scope: &str) -> bool {
        self.scope.split(' ').any(|s| s == scope)
    }

    /// Dianggap habis semenit lebih awal supaya tidak kedaluwarsa di tengah permintaan.
    pub fn is_stale(&self) -> bool {
        now() + 60 >= self.expires_at
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(crate) fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_matches_rfc7636_example() {
        let p = Pkce { verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into(), state: "s".into() };
        assert_eq!(p.challenge(), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn verifier_length_is_valid_and_unique() {
        let (a, b) = (Pkce::new().unwrap(), Pkce::new().unwrap());
        assert!((43..=128).contains(&a.verifier.len()));
        assert_ne!(a.verifier, b.verifier);
        assert!(a.check_state(&b.state).is_err());
    }

    #[test]
    fn url_is_encoded() {
        let u = Pkce::new().unwrap().authorize_url("abc", "alun://callback");
        assert!(u.contains("redirect_uri=alun%3A%2F%2Fcallback"));
        assert!(u.contains("scope=streaming%20user-read-email"));
    }

    #[test]
    fn debug_hides_token() {
        let t = Token { access: "rahasia".into(), refresh: "rahasia".into(), expires_at: 1, scope: String::new() };
        assert!(!format!("{t:?}").contains("rahasia"));
    }
}
