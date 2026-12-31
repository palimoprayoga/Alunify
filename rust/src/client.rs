use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use ureq::{http::Response, Agent, Body};

use crate::auth::{encode, now, Pkce, Token};
use crate::error::Error;
use crate::models::*;

/// Apa yang diputar.
pub enum Play {
    Resume,
    Tracks(Vec<String>),
    /// Playlist atau album, mulai dari lagu tertentu.
    Context { uri: String, start_at: Option<String> },
}

pub enum Repeat {
    Off,
    List,
    Song,
}

pub struct Client {
    http: Agent,
    client_id: String,
    api: String,
    accounts: String,
    token: Mutex<Option<Token>>,
    changed: Condvar,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    scope: Option<String>,
}

impl Client {
    pub fn new(client_id: &str, saved: Option<Token>) -> Self {
        Self::with_hosts(client_id, saved, "https://api.spotify.com/v1", "https://accounts.spotify.com")
    }

    pub fn with_hosts(client_id: &str, saved: Option<Token>, api: &str, accounts: &str) -> Self {
        // Gagal hanya berarti sudah terpasang. ring dipakai karena ringan dan mudah dibangun untuk Android.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .build()
            .into();
        Self { http, client_id: client_id.into(), api: api.into(), accounts: accounts.into(), token: Mutex::new(saved), changed: Condvar::new() }
    }

    /// Token terbaru untuk disimpan tampilan. Panggil setelah login dan setelah permintaan.
    pub fn token(&self) -> Option<Token> {
        self.lock().clone()
    }

    pub fn sign_out(&self) {
        *self.lock() = None;
        self.changed.notify_all();
    }

    /// Menunggu sampai login berbeda dari `seen`, untuk disimpan tampilan.
    pub fn wait_token_change(&self, seen: &Option<Token>) -> Option<Token> {
        let mut slot = self.lock();
        while *slot == *seen {
            slot = self.changed.wait(slot).unwrap_or_else(|p| p.into_inner());
        }
        slot.clone()
    }

    pub fn finish_login(&self, pkce: &Pkce, code: &str, state: &str, redirect_uri: &str) -> Result<(), Error> {
        pkce.check_state(state)?;
        let t = self.request_token(
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("client_id", &self.client_id),
                ("code_verifier", &pkce.verifier),
            ],
            None,
        )?;
        *self.lock() = Some(t);
        self.changed.notify_all();
        Ok(())
    }

    /// Juga dipakai pemutar resmi, yang meminta token segar tiap kali tersambung.
    pub fn access_token(&self) -> Result<String, Error> {
        // Kunci ditahan selama pembaruan supaya dua permintaan tidak memperbarui bersamaan.
        let mut slot = self.lock();
        let current = slot.clone().ok_or(Error::LoginRequired)?;
        if !current.is_stale() {
            return Ok(current.access);
        }
        self.renew(&mut slot, &current)
    }

    fn renew(&self, slot: &mut Option<Token>, old: &Token) -> Result<String, Error> {
        let form = [("grant_type", "refresh_token"), ("refresh_token", old.refresh.as_str()), ("client_id", &self.client_id)];
        match self.request_token(&form, Some(old)) {
            Ok(t) => {
                let access = t.access.clone();
                *slot = Some(t);
                self.changed.notify_all();
                Ok(access)
            }
            Err(Error::LoginRequired) => {
                *slot = None;
                self.changed.notify_all();
                Err(Error::LoginRequired)
            }
            // Jaringan putus bukan alasan untuk mengeluarkan pengguna.
            Err(e) => Err(e),
        }
    }

    fn request_token(&self, form: &[(&str, &str)], old: Option<&Token>) -> Result<Token, Error> {
        let res = self
            .http
            .post(format!("{}/api/token", self.accounts))
            .send_form(form.iter().copied())
            .map_err(|e| Error::Network(e.to_string()))?;
        if matches!(res.status().as_u16(), 400 | 401) {
            return Err(Error::LoginRequired);
        }
        let r: TokenReply = decode(check(res)?)?;
        let refresh = r.refresh_token.or(old.map(|o| o.refresh.clone())).ok_or(Error::LoginRequired)?;
        let scope = r.scope.or(old.map(|o| o.scope.clone())).unwrap_or_default();
        Ok(Token { access: r.access_token, refresh, expires_at: now() + r.expires_in, scope })
    }

    pub fn me(&self) -> Result<Me, Error> {
        self.get("/me")
    }

    pub fn playlists(&self, offset: u32) -> Result<Page<Playlist>, Error> {
        let p: Page<Option<Playlist>> = self.get(&format!("/me/playlists?limit=50&offset={offset}"))?;
        Ok(Page { items: p.items.into_iter().flatten().collect(), total: p.total, next: p.next })
    }

    /// Login dari versi lama belum punya izin ini, jadi pengguna perlu masuk sekali lagi.
    pub fn can_edit_playlists(&self) -> bool {
        self.lock().as_ref().is_some_and(|t| t.can("playlist-modify-private") && t.can("playlist-modify-public"))
    }

    pub fn create_playlist(&self, name: &str, public: bool) -> Result<Playlist, Error> {
        decode(self.call("POST", "/me/playlists", Some(json!({ "name": name, "public": public })))?)
    }

    pub fn add_to_playlist(&self, id: &str, uris: &[String]) -> Result<(), Error> {
        self.call("POST", &format!("/playlists/{}/items", encode(id)), Some(json!({ "uris": uris }))).map(drop)
    }

    pub fn playlist_tracks(&self, id: &str, offset: u32) -> Result<Page<Track>, Error> {
        self.tracks(&format!("/playlists/{}/items?limit=50&offset={offset}", encode(id)))
    }

    pub fn liked_tracks(&self, offset: u32) -> Result<Page<Track>, Error> {
        self.tracks(&format!("/me/tracks?limit=50&offset={offset}"))
    }

    fn tracks(&self, path: &str) -> Result<Page<Track>, Error> {
        let p: Page<Entry> = self.get(path)?;
        let items = p.items.into_iter().filter_map(Entry::song).collect();
        Ok(Page { items, total: p.total, next: p.next })
    }

    /// Spotify membatasi 10 hasil per jenis untuk sekali minta.
    pub fn search(&self, query: &str) -> Result<Found, Error> {
        if query.trim().is_empty() {
            return Ok(Found::default());
        }
        self.find("track,artist", query.trim(), 0)
    }

    fn find(&self, kinds: &str, query: &str, offset: u32) -> Result<Found, Error> {
        let r: SearchReply = self.get(&format!("/search?type={}&limit=10&offset={offset}&q={}", encode(kinds), encode(query)))?;
        Ok(Found {
            tracks: r.tracks.map(|p| p.items.into_iter().flatten().collect()).unwrap_or_default(),
            artists: r.artists.map(|p| p.items.into_iter().flatten().collect()).unwrap_or_default(),
        })
    }

    pub fn artist(&self, id: &str) -> Result<Artist, Error> {
        self.get(&format!("/artists/{}", encode(id)))
    }

    /// Spotify tidak lagi memberi daftar lagu terpopuler, jadi diambil dari pencarian nama
    /// lalu disaring supaya penyanyi lain yang namanya mirip tidak ikut.
    pub fn artist_tracks(&self, id: &str, name: &str) -> Result<Vec<Track>, Error> {
        let query = format!("artist:\"{}\"", name.replace('"', " "));
        let mut out: Vec<Track> = Vec::new();
        for offset in [0, 10] {
            let found = self.find("track", &query, offset)?.tracks;
            let last = found.len() < 10;
            for t in found {
                if t.artists.iter().any(|a| a.id.as_deref() == Some(id)) && !out.iter().any(|o| o.uri == t.uri) {
                    out.push(t);
                }
            }
            if last {
                break;
            }
        }
        Ok(out)
    }

    pub fn artist_albums(&self, id: &str, offset: u32) -> Result<Page<Album>, Error> {
        self.get(&format!("/artists/{}/albums?include_groups={}&limit=10&offset={offset}", encode(id), encode("album,single")))
    }

    pub fn album_tracks(&self, id: &str, offset: u32) -> Result<Page<Track>, Error> {
        self.get(&format!("/albums/{}/tracks?limit=50&offset={offset}", encode(id)))
    }

    /// None kalau tidak ada yang sedang diputar.
    pub fn player(&self) -> Result<Option<PlayerState>, Error> {
        let res = self.call("GET", "/me/player", None)?;
        if res.status().as_u16() == 204 { Ok(None) } else { decode(res).map(Some) }
    }

    pub fn devices(&self) -> Result<Vec<Device>, Error> {
        Ok(self.get::<DevicesReply>("/me/player/devices")?.devices)
    }

    pub fn play(&self, device_id: &str, what: Play) -> Result<(), Error> {
        let body = match what {
            Play::Resume => json!({}),
            Play::Tracks(uris) => json!({ "uris": uris }),
            Play::Context { uri, start_at: None } => json!({ "context_uri": uri }),
            Play::Context { uri, start_at: Some(t) } => json!({ "context_uri": uri, "offset": { "uri": t } }),
        };
        self.call("PUT", &format!("/me/player/play?device_id={}", encode(device_id)), Some(body)).map(drop)
    }

    pub fn pause(&self) -> Result<(), Error> {
        self.call("PUT", "/me/player/pause", Some(json!({}))).map(drop)
    }

    pub fn next(&self) -> Result<(), Error> {
        self.call("POST", "/me/player/next", Some(json!({}))).map(drop)
    }

    pub fn previous(&self) -> Result<(), Error> {
        self.call("POST", "/me/player/previous", Some(json!({}))).map(drop)
    }

    pub fn seek(&self, position_ms: u64) -> Result<(), Error> {
        self.call("PUT", &format!("/me/player/seek?position_ms={position_ms}"), Some(json!({}))).map(drop)
    }

    pub fn shuffle(&self, on: bool) -> Result<(), Error> {
        self.call("PUT", &format!("/me/player/shuffle?state={on}"), Some(json!({}))).map(drop)
    }

    pub fn repeat(&self, mode: Repeat) -> Result<(), Error> {
        let m = match mode {
            Repeat::Off => "off",
            Repeat::List => "context",
            Repeat::Song => "track",
        };
        self.call("PUT", &format!("/me/player/repeat?state={m}"), Some(json!({}))).map(drop)
    }

    /// Lagu berikutnya. Episode dilewati karena bentuknya bukan lagu.
    pub fn up_next(&self) -> Result<Vec<Track>, Error> {
        let r: QueueReply = self.get("/me/player/queue")?;
        Ok(r.queue.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
    }

    /// Urutannya sama dengan `uris`. Spotify menerima paling banyak 40 sekali minta.
    pub fn are_saved(&self, uris: &[String]) -> Result<Vec<bool>, Error> {
        let mut out = Vec::with_capacity(uris.len());
        for part in uris.chunks(40) {
            out.extend(self.get::<Vec<bool>>(&format!("/me/library/contains?uris={}", encode(&part.join(","))))?);
        }
        Ok(out)
    }

    pub fn set_saved(&self, uri: &str, on: bool) -> Result<(), Error> {
        let method = if on { "PUT" } else { "DELETE" };
        self.call(method, &format!("/me/library?uris={}", encode(uri)), Some(json!({}))).map(drop)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        decode(self.call("GET", path, None)?)
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Response<Body>, Error> {
        let used = self.access_token()?;
        let res = self.send(method, path, body.as_ref(), &used)?;
        if res.status().as_u16() != 401 {
            return check(res);
        }
        // Token ditolak lebih awal dari jadwal: perbarui sekali, lalu ulangi sekali.
        let fresh = {
            let mut slot = self.lock();
            let current = slot.clone().ok_or(Error::LoginRequired)?;
            if current.access != used { current.access } else { self.renew(&mut slot, &current)? }
        };
        check(self.send(method, path, body.as_ref(), &fresh)?)
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>, access: &str) -> Result<Response<Body>, Error> {
        let url = format!("{}{path}", self.api);
        let auth = format!("Bearer {access}");
        let empty = json!({});
        let body = body.unwrap_or(&empty);
        match method {
            "GET" => self.http.get(url).header("Authorization", auth).call(),
            "POST" => self.http.post(url).header("Authorization", auth).send_json(body),
            "DELETE" => self.http.delete(url).header("Authorization", auth).call(),
            _ => self.http.put(url).header("Authorization", auth).send_json(body),
        }
        .map_err(|e| Error::Network(e.to_string()))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Token>> {
        self.token.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn check(mut res: Response<Body>) -> Result<Response<Body>, Error> {
    let status = res.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(res);
    }
    let retry = res.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok());
    let text = res.body_mut().read_to_string().unwrap_or_default();
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| "no details".into());
    Err(match status {
        401 => Error::LoginRequired,
        403 => Error::Forbidden(message),
        404 => Error::NotFound(message),
        429 => Error::RateLimited { retry_after_secs: retry.unwrap_or(5) },
        _ => Error::Api { status, message },
    })
}

fn decode<T: DeserializeOwned>(mut res: Response<Body>) -> Result<T, Error> {
    res.body_mut().read_json().map_err(|e| Error::Decode(e.to_string()))
}
