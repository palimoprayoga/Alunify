//! Server kecil yang hanya bisa dibuka dari perangkat ini sendiri.
//! Dipakai versi PC (`main.rs`) dan versi Android (`../mobile`).
use alun_core::{models::*, Client, Error, Pkce, Play, Repeat, Token};
use serde_json::{json, Value};
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

const CLIENT_ID: &str = "e9ea99b758984cdaa80bf8feccaeeae6";
pub const HOST: &str = "127.0.0.1:8888";
const REDIRECT: &str = "http://127.0.0.1:8888/callback";
const PAGE: &str = include_str!("../ui/index.html");

const DONE: &str = include_str!("../ui/done.html");

type Reply = Response<Cursor<Vec<u8>>>;

struct App {
    spotify: Client,
    login: Mutex<Option<Pkce>>,
    key: Option<String>,
}

/// `key` diisi di HP: aplikasi lain di HP yang sama tidak boleh meminta apa pun
/// ke alamat lokal ini, jadi setiap permintaan harus membawa kunci tersebut.
#[derive(Default)]
pub struct Options {
    pub token: Option<Token>,
    pub key: Option<String>,
}

pub struct Running {
    app: Arc<App>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl Running {
    pub fn wait(self) {
        for w in self.workers {
            let _ = w.join();
        }
    }

    pub fn wait_token_change(&self, seen: &Option<Token>) -> Option<Token> {
        self.app.spotify.wait_token_change(seen)
    }
}

pub fn start(o: Options) -> Result<Running, String> {
    let server = Arc::new(Server::http(HOST).map_err(|e| e.to_string())?);
    let app = Arc::new(App { spotify: client(o.token), login: Mutex::new(None), key: o.key });
    let workers = (0..4)
        .map(|_| {
            let (server, app) = (server.clone(), app.clone());
            std::thread::spawn(move || {
                while let Ok(mut req) = server.recv() {
                    let res = handle(&app, &mut req);
                    let _ = req.respond(res);
                }
            })
        })
        .collect();
    Ok(Running { app, workers })
}

#[cfg(not(feature = "mock"))]
fn client(token: Option<Token>) -> Client {
    Client::new(CLIENT_ID, token)
}

#[cfg(feature = "mock")]
fn client(token: Option<Token>) -> Client {
    let h = std::env::var("ALUN_MOCK").expect("ALUN_MOCK");
    Client::with_hosts(CLIENT_ID, token, &h, &h)
}

fn header(req: &Request, name: &'static str) -> Option<String> {
    req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.to_string())
}

fn with(res: Reply, name: &str, value: &str) -> Reply {
    match Header::from_bytes(name, value) {
        Ok(h) => res.with_header(h),
        Err(()) => res,
    }
}

fn page(status: u16, body: &str) -> Reply {
    let r = Response::from_data(body.as_bytes()).with_status_code(status);
    let r = with(r, "Content-Type", "text/html; charset=utf-8");
    let r = with(r, "Cache-Control", "no-store");
    let r = with(r, "X-Frame-Options", "DENY");
    with(r, "Referrer-Policy", "strict-origin-when-cross-origin")
}

fn go(to: &str) -> Reply {
    with(page(302, ""), "Location", to)
}

fn data(status: u16, v: Value) -> Reply {
    let r = Response::from_data(v.to_string().into_bytes()).with_status_code(status);
    with(with(r, "Content-Type", "application/json"), "Cache-Control", "no-store")
}

fn handle(app: &App, req: &mut Request) -> Reply {
    // Menolak situs lain yang mencoba menyamar sebagai alamat lokal ini.
    if header(req, "Host").as_deref() != Some(HOST) {
        return page(403, "Buka lewat http://127.0.0.1:8888/");
    }
    let url = req.url().to_string();
    let inside = match &app.key {
        Some(k) => header(req, "Cookie").is_some_and(|c| c.split("; ").any(|p| p.strip_prefix("alun=") == Some(k))),
        None => true,
    };
    // Halaman balasan login dibuka di browser, jadi hanya itu yang boleh tanpa kunci.
    if !inside && !url.starts_with("/callback?") {
        return page(403, "Open Alunify from its icon.");
    }
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    match (req.method().clone(), path) {
        (Method::Get, "/") => page(200, PAGE),
        (Method::Get, "/login") => login_url(app).map_or_else(failed, |u| go(&u)),
        (Method::Get, "/callback") => callback(app, query),
        (m, p) if p.starts_with("/api/") => {
            // Header ini tidak bisa dikirim situs lain tanpa izin server.
            if header(req, "X-Alun").is_none() {
                return data(403, json!({ "error": "Not allowed" }));
            }
            let mut body = Value::Null;
            if m == Method::Post {
                body = serde_json::from_reader(std::io::Read::take(req.as_reader(), 100_000)).unwrap_or(Value::Null);
            }
            match api(app, &m, &p[5..], query, &body) {
                Ok(v) => data(200, v),
                Err(e) => failed(e),
            }
        }
        _ => page(404, "Tidak ada halaman di sini."),
    }
}

fn failed(e: Error) -> Reply {
    let status = match &e {
        Error::LoginRequired | Error::StateMismatch => 401,
        Error::Forbidden(_) => 403,
        Error::NotFound(_) => 404,
        Error::RateLimited { .. } => 429,
        _ => 502,
    };
    data(status, json!({ "error": e.to_string() }))
}

fn login_url(app: &App) -> Result<String, Error> {
    let p = Pkce::new()?;
    let to = p.authorize_url(CLIENT_ID, REDIRECT);
    *app.login.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
    Ok(to)
}

fn callback(app: &App, query: &str) -> Reply {
    // Diambil keluar, jadi satu percobaan login hanya bisa dipakai sekali.
    let pkce = app.login.lock().unwrap_or_else(|e| e.into_inner()).take();
    let done = match (pkce, param(query, "code"), param(query, "state")) {
        (Some(p), Some(code), Some(state)) => app.spotify.finish_login(&p, &code, &state, REDIRECT).is_ok(),
        _ => false,
    };
    if app.key.is_some() {
        let (title, note) = if done { ("You’re signed in", "Your music is waiting in Alunify.") } else { ("Sign-in didn’t finish", "Go back to Alunify and try again.") };
        return page(200, &DONE.replace("{title}", title).replace("{note}", note));
    }
    go(if done { "/" } else { "/#failed" })
}

fn param(query: &str, name: &str) -> Option<String> {
    let raw = query.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| *k == name))?.1;
    let (b, mut out, mut i) = (raw.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        match b[i] {
            b'%' if i + 2 < b.len() => match (hex(b[i + 1]), hex(b[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn track(t: &Track) -> Value {
    let images = t.album.as_ref().map(|a| a.images.as_slice()).unwrap_or(&[]);
    json!({ "uri": t.uri, "name": t.name, "artist": t.artist_line(), "artists": t.artists.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect::<Vec<_>>(), "ms": t.duration_ms, "img": best_image(images, 120) })
}

fn artist(a: &Artist) -> Value {
    json!({ "id": a.id, "name": a.name, "img": best_image(&a.images, 200) })
}

fn playlist(l: &Playlist) -> Value {
    json!({ "id": l.id, "uri": l.uri, "name": l.name, "total": l.total(), "img": best_image(&l.images, 200), "owner": l.owner.as_ref().map(|o| &o.id), "shared": l.collaborative })
}

fn album(a: &Album) -> Value {
    json!({ "id": a.id, "uri": a.uri, "name": a.name, "type": a.album_type, "year": a.release_date.as_deref().and_then(|d| d.get(..4)), "total": a.total_tracks, "img": best_image(&a.images, 200) })
}

fn tracks(p: Page<Track>, offset: u32) -> Value {
    json!({ "items": p.items.iter().map(track).collect::<Vec<_>>(), "total": p.total, "next": p.next.map(|_| offset + 50) })
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

fn api(app: &App, m: &Method, path: &str, query: &str, body: &Value) -> Result<Value, Error> {
    let s = &app.spotify;
    let offset = param(query, "offset").and_then(|o| o.parse().ok()).unwrap_or(0);
    let q = |n| param(query, n).unwrap_or_default();
    let ok = |r: Result<(), Error>| r.map(|_| json!({ "ok": true }));
    match (m, path) {
        (Method::Get, "me") => s.me().map(|u| json!({ "img": best_image(&u.images, 160), "uid": u.id.clone(), "edit": s.can_edit_playlists(), "name": u.display_name.unwrap_or(u.id) })),
        (Method::Get, "login") => login_url(app).map(|u| json!({ "url": u })),
        (Method::Get, "token") => s.access_token().map(|t| json!({ "token": t })),
        (Method::Get, "playlists") => s.playlists(offset).map(|p| {
            let items: Vec<_> = p.items.iter().map(playlist).collect();
            json!({ "items": items, "next": p.next.map(|_| offset + 50) })
        }),
        (Method::Get, "playlist") => s.playlist_tracks(&q("id"), offset).map(|p| tracks(p, offset)),
        (Method::Get, "liked") => s.liked_tracks(offset).map(|p| tracks(p, offset)),
        (Method::Get, "search") => s.search(&q("q")).map(|f| {
            json!({ "items": f.tracks.iter().map(track).collect::<Vec<_>>(), "artists": f.artists.iter().filter(|a| a.id.is_some()).map(artist).collect::<Vec<_>>() })
        }),
        (Method::Get, "artist") => s.artist(&q("id")).map(|a| artist(&a)),
        (Method::Get, "artist-songs") => s.artist_tracks(&q("id"), &q("name")).map(|t| json!({ "items": t.iter().map(track).collect::<Vec<_>>() })),
        (Method::Get, "artist-albums") => s.artist_albums(&q("id"), offset).map(|p| {
            json!({ "items": p.items.iter().filter(|a| a.id.is_some()).map(album).collect::<Vec<_>>(), "next": p.next.map(|_| offset + 10) })
        }),
        (Method::Get, "album") => s.album_tracks(&q("id"), offset).map(|p| tracks(p, offset)),
        (Method::Get, "devices") => s.devices().map(|d| {
            let ok = d.iter().filter(|d| !d.is_restricted && d.id.is_some());
            json!({ "items": ok.map(|d| json!({ "id": d.id, "name": d.name, "kind": d.kind, "active": d.is_active })).collect::<Vec<_>>() })
        }),
        (Method::Get, "player") => s.player().map(|p| match p {
            None => json!({ "track": null }),
            Some(p) => json!({
                "track": p.item.as_ref().map(|t| {
                    let mut v = track(t);
                    v["img"] = json!(t.album.as_ref().and_then(|a| best_image(&a.images, 600)));
                    v
                }),
                "on": p.is_playing, "pos": p.progress_ms.unwrap_or(0), "shuffle": p.shuffle_state,
                "rep": match p.repeat_state.as_str() { "context" => 1, "track" => 2, _ => 0 },
                "device": p.device.map(|d| json!({ "id": d.id, "name": d.name })),
            }),
        }),
        (Method::Get, "queue") => s.up_next().map(|t| json!({ "items": t.iter().map(track).collect::<Vec<_>>() })),
        (Method::Get, "saved") => {
            let uris: Vec<String> = q("uris").split(',').filter(|u| u.starts_with("spotify:track:")).map(Into::into).collect();
            s.are_saved(&uris).map(|v| json!({ "saved": v }))
        }
        (Method::Post, "saved") => ok(s.set_saved(&text(&body["uri"]).unwrap_or_default(), body["on"] == true)),
        (Method::Post, "create") => s.create_playlist(text(&body["name"]).unwrap_or_default().trim(), body["public"] == true).map(|p| playlist(&p)),
        (Method::Post, "add") => ok(s.add_to_playlist(&text(&body["id"]).unwrap_or_default(), &[text(&body["uri"]).unwrap_or_default()])),
        (Method::Post, "play") => {
            let what = match text(&body["context"]) {
                Some(uri) => Play::Context { uri, start_at: text(&body["start"]) },
                None => Play::Tracks(body["uris"].as_array().into_iter().flatten().filter_map(text).collect()),
            };
            ok(s.play(&text(&body["device"]).unwrap_or_default(), what))
        }
        (Method::Post, "resume") => ok(s.play(&text(&body["device"]).unwrap_or_default(), Play::Resume)),
        (Method::Post, "pause") => ok(s.pause()),
        (Method::Post, "next") => ok(s.next()),
        (Method::Post, "previous") => ok(s.previous()),
        (Method::Post, "seek") => ok(s.seek(body["ms"].as_u64().unwrap_or(0))),
        (Method::Post, "shuffle") => ok(s.shuffle(body["on"] == true)),
        (Method::Post, "repeat") => ok(s.repeat(match body["mode"].as_u64() {
            Some(1) => Repeat::List,
            Some(2) => Repeat::Song,
            _ => Repeat::Off,
        })),
        (Method::Post, "signout") => {
            s.sign_out();
            Ok(json!({ "ok": true }))
        }
        _ => Err(Error::NotFound(path.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::param;

    #[test]
    fn reads_query() {
        assert_eq!(param("a=1&q=rock%20%26+roll", "q").as_deref(), Some("rock & roll"));
        assert_eq!(param("q=%E2%99%A5", "q").as_deref(), Some("♥"));
        assert_eq!(param("q=100%", "q").as_deref(), Some("100%"));
        assert_eq!(param("aq=1", "q"), None);
    }
}
