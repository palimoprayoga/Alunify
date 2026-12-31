//! Server tiruan lokal. Tidak ada akun atau jaringan Spotify yang disentuh.
use alun_core::{models::best_image, Client, Error, Pkce, Play, Token};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

fn serve(replies: Vec<(u16, &'static str, &'static str)>) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Default::default();
    let seen = log.clone();
    std::thread::spawn(move || {
        for (status, extra, body) in replies {
            let (mut s, _) = l.accept().unwrap();
            let (mut raw, mut buf) = (Vec::new(), [0u8; 4096]);
            loop {
                let n = s.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                if let Some(i) = text.find("\r\n\r\n") {
                    let head = text[..i].to_lowercase();
                    let len = head.split("content-length: ").nth(1).and_then(|v| v.lines().next()?.parse().ok()).unwrap_or(0usize);
                    let chunked = head.contains("transfer-encoding: chunked");
                    if (chunked && text.ends_with("0\r\n\r\n")) || (!chunked && raw.len() >= i + 4 + len) {
                        break;
                    }
                }
                if n == 0 { break; }
            }
            seen.lock().unwrap().push(String::from_utf8_lossy(&raw).into());
            write!(s, "HTTP/1.1 {status} X\r\n{extra}Connection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (base, log)
}

fn token(expires_at: u64) -> Option<Token> {
    Some(Token { access: "lama".into(), refresh: "r1".into(), expires_at, scope: "streaming".into() })
}
const LATER: u64 = u64::MAX - 100;
const TRACK: &str = r#"{"uri":"spotify:track:1","name":"Low tide","duration_ms":221000,"artists":[{"name":"A"},{"name":"B"}],"album":{"name":"X","images":[]}}"#;

#[test]
fn login_sends_verifier_and_no_secret() {
    let (b, log) = serve(vec![(200, "", r#"{"access_token":"a","refresh_token":"r","expires_in":3600}"#)]);
    let c = Client::with_hosts("id", None, &b, &b);
    let p = Pkce::new().unwrap();
    c.finish_login(&p, "kode", &p.state, "alun://callback").unwrap();
    let req = log.lock().unwrap()[0].clone();
    assert!(req.contains(&p.verifier) && !req.contains("client_secret"));
    assert_eq!(c.token().unwrap().refresh, "r");
}

#[test]
fn login_with_wrong_state_never_reaches_network() {
    let c = Client::with_hosts("id", None, "http://127.0.0.1:1", "http://127.0.0.1:1");
    assert_eq!(c.finish_login(&Pkce::new().unwrap(), "k", "palsu", "x"), Err(Error::StateMismatch));
}

#[test]
fn stale_token_is_renewed_and_old_refresh_kept() {
    let (b, log) = serve(vec![(200, "", r#"{"access_token":"baru","expires_in":3600}"#), (200, "", r#"{"id":"u","display_name":null}"#)]);
    let c = Client::with_hosts("id", token(0), &b, &b);
    assert_eq!(c.me().unwrap().id, "u");
    assert!(log.lock().unwrap()[1].contains("Bearer baru"));
    assert_eq!(c.token().unwrap().refresh, "r1");
}

#[test]
fn rejected_token_retries_once() {
    let (b, log) = serve(vec![(401, "", "{}"), (200, "", r#"{"access_token":"baru","expires_in":3600}"#), (200, "", r#"{"id":"u","display_name":"Y"}"#)]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    c.me().unwrap();
    assert_eq!(log.lock().unwrap().len(), 3);
}

#[test]
fn revoked_session_signs_out_but_offline_does_not() {
    let (b, _) = serve(vec![(400, "", r#"{"error":"invalid_grant"}"#)]);
    let c = Client::with_hosts("id", token(0), &b, &b);
    assert_eq!(c.me().unwrap_err(), Error::LoginRequired);
    assert!(c.token().is_none());

    let c = Client::with_hosts("id", token(0), "http://127.0.0.1:1", "http://127.0.0.1:1");
    assert!(matches!(c.me(), Err(Error::Network(_))));
    assert!(c.token().is_some());
}

#[test]
fn playlist_reads_new_and_old_shape_and_skips_missing() {
    let body: &'static str = Box::leak(format!(r#"{{"items":[{{"item":{TRACK},"track":{TRACK}}},{{"track":{TRACK}}},{{"item":null}},{{"item":{{"type":"episode"}}}}],"total":4,"next":null}}"#).into_boxed_str());
    let (b, log) = serve(vec![(200, "", body)]);
    let p = Client::with_hosts("id", token(LATER), &b, &b).playlist_tracks("p/1", 0).unwrap();
    assert_eq!(p.items.len(), 2);
    assert_eq!(p.items[0].artist_line(), "A, B");
    assert!(log.lock().unwrap()[0].starts_with("GET /playlists/p%2F1/items?"));
}

#[test]
fn playlists_accept_null_images() {
    let (b, _) = serve(vec![(200, "", r#"{"items":[{"id":"1","uri":"u","name":"N","images":null,"owner":{"id":"me"},"items":{"total":48},"tracks":{"total":48}},null],"total":2,"next":null}"#)]);
    let p = Client::with_hosts("id", token(LATER), &b, &b).playlists(0).unwrap();
    assert_eq!((p.items.len(), p.items[0].total()), (1, 48));
}

#[test]
fn search_encodes_and_respects_limit() {
    let (b, log) = serve(vec![(200, "", r#"{"tracks":{"items":[null],"total":0,"next":null},"artists":{"items":[{"id":"a1","name":"Q","images":null}],"total":1,"next":null}}"#)]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    assert!(c.search("  ").unwrap().tracks.is_empty());
    let f = c.search("rock & roll").unwrap();
    assert_eq!((f.tracks.len(), f.artists.len()), (0, 1));
    let r = log.lock().unwrap()[0].clone();
    assert!(r.contains("limit=10") && r.contains("type=track%2Cartist") && r.contains("q=rock%20%26%20roll"));
}

#[test]
fn play_sends_context_and_start() {
    let (b, log) = serve(vec![(204, "", "")]);
    Client::with_hosts("id", token(LATER), &b, &b)
        .play("hp", Play::Context { uri: "spotify:playlist:9".into(), start_at: Some("spotify:track:1".into()) })
        .unwrap();
    let r = log.lock().unwrap()[0].clone();
    let body: String = r.split("\r\n\r\n").nth(1).unwrap().split_whitespace().collect();
    assert!(r.starts_with("PUT /me/player/play?device_id=hp") && body.contains(r#""context_uri":"spotify:playlist:9""#) && body.contains(r#""offset":{"uri":"spotify:track:1"}"#));
}

#[test]
fn errors_are_told_apart() {
    let (b, _) = serve(vec![(429, "Retry-After: 30\r\n", "{}"), (403, "", r#"{"error":{"message":"Premium required"}}"#), (204, "", "")]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    assert_eq!(c.me().unwrap_err(), Error::RateLimited { retry_after_secs: 30 });
    assert_eq!(c.pause().unwrap_err(), Error::Forbidden("Premium required".into()));
    assert!(c.player().unwrap().is_none());
}

#[test]
fn picks_smallest_sharp_image() {
    let i: Vec<alun_core::models::Image> = serde_json::from_str(r#"[{"url":"640","width":640},{"url":"300","width":300},{"url":"64","width":64}]"#).unwrap();
    assert_eq!(best_image(&i, 150), Some("300"));
    assert_eq!(best_image(&i, 900), Some("640"));
}

#[test]
fn saving_uses_library_endpoint() {
    let (b, log) = serve(vec![(200, "", ""), (200, "", ""), (200, "", "[true,false]")]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    c.set_saved("spotify:track:1", true).unwrap();
    c.set_saved("spotify:track:1", false).unwrap();
    assert_eq!(c.are_saved(&["spotify:track:1".into(), "spotify:track:2".into()]).unwrap(), [true, false]);
    let l = log.lock().unwrap();
    assert!(l[0].starts_with("PUT /me/library?uris=spotify%3Atrack%3A1 "));
    assert!(l[1].starts_with("DELETE /me/library?uris=spotify%3Atrack%3A1 "));
    assert!(l[2].starts_with("GET /me/library/contains?uris=spotify%3Atrack%3A1%2Cspotify%3Atrack%3A2 "));
}

#[test]
fn player_and_devices_are_read() {
    let body: &'static str = Box::leak(format!(r#"{{"is_playing":true,"progress_ms":5,"shuffle_state":true,"repeat_state":"track","device":{{"id":"d","name":"HP","type":"Smartphone"}},"item":{TRACK}}}"#).into_boxed_str());
    let (b, _) = serve(vec![(200, "", body), (200, "", r#"{"is_playing":true,"progress_ms":null,"item":{"type":"episode"}}"#), (200, "", r#"{"devices":[{"id":null,"name":"TV","type":"TV","is_restricted":true}]}"#)]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    let p = c.player().unwrap().unwrap();
    assert!(p.shuffle_state && p.repeat_state == "track" && p.item.is_some());
    assert!(c.player().unwrap().unwrap().item.is_none());
    assert!(c.devices().unwrap()[0].is_restricted);
}

#[test]
fn token_changes_wake_the_saver() {
    let (b, _) = serve(vec![(200, "", r#"{"access_token":"baru","refresh_token":"r2","expires_in":3600}"#)]);
    let c = Arc::new(Client::with_hosts("id", token(0), &b, &b));
    let (w, seen) = (c.clone(), token(0));
    let h = std::thread::spawn(move || w.wait_token_change(&seen));
    c.access_token().unwrap();
    assert_eq!(h.join().unwrap().unwrap().refresh, "r2");
}

#[test]
fn artist_tracks_drop_namesakes() {
    let t = |uri: &str, artist: &str| format!(r#"{{"uri":"{uri}","name":"L","duration_ms":1,"artists":[{{"id":"{artist}","name":"Sama"}}]}}"#);
    let body = format!(r#"{{"tracks":{{"items":[{},{},{}],"total":3,"next":null}}}}"#, t("u1", "a1"), t("u2", "lain"), t("u1", "a1"));
    let (b, log) = serve(vec![(200, "", Box::leak(body.into_boxed_str()))]);
    let found = Client::with_hosts("id", token(LATER), &b, &b).artist_tracks("a1", "Sa\"ma").unwrap();
    assert_eq!(found.len(), 1);
    assert!(log.lock().unwrap()[0].contains("q=artist%3A%22Sa%20ma%22"));
}

#[test]
fn albums_and_their_songs_are_read() {
    let (b, log) = serve(vec![
        (200, "", r#"{"items":[{"id":"al","uri":"spotify:album:al","name":"X","album_type":"single","release_date":"2024-05-01","total_tracks":3,"images":[]}],"total":12,"next":"x"}"#),
        (200, "", r#"{"items":[{"uri":"u","name":"L","duration_ms":1,"artists":[]}],"total":1,"next":null}"#),
    ]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    assert_eq!(c.artist_albums("a1", 10).unwrap().items[0].total_tracks, 3);
    assert!(c.album_tracks("al", 0).unwrap().items[0].album.is_none());
    let l = log.lock().unwrap();
    assert!(l[0].starts_with("GET /artists/a1/albums?include_groups=album%2Csingle&limit=10&offset=10"));
    assert!(l[1].starts_with("GET /albums/al/tracks?"));
}

#[test]
fn playlists_are_created_and_filled() {
    let (b, log) = serve(vec![(201, "", r#"{"id":"n","uri":"spotify:playlist:n","name":"Baru","images":[],"owner":{"id":"me"},"items":{"total":0}}"#), (201, "", r#"{"snapshot_id":"s"}"#)]);
    let c = Client::with_hosts("id", token(LATER), &b, &b);
    assert_eq!(c.create_playlist("Baru \"1\"", false).unwrap().total(), 0);
    c.add_to_playlist("n", &["spotify:track:1".into()]).unwrap();
    let l = log.lock().unwrap();
    let flat = |i: usize| l[i].split_whitespace().collect::<String>();
    assert!(flat(0).contains("POST/me/playlistsHTTP") && flat(0).contains(r#""name":"Baru\"1\"""#) && flat(0).contains(r#""public":false"#));
    assert!(flat(1).contains("POST/playlists/n/itemsHTTP") && flat(1).contains(r#"{"uris":["spotify:track:1"]}"#));
}

#[test]
fn old_logins_know_they_lack_permission() {
    let (b, _) = serve(vec![
        (200, "", r#"{"access_token":"a","expires_in":3600}"#),
        (200, "", r#"{"id":"u"}"#),
        (200, "", r#"{"access_token":"a","refresh_token":"r","expires_in":3600,"scope":"streaming playlist-modify-private playlist-modify-public"}"#),
    ]);
    let old: Token = serde_json::from_str(r#"{"access":"x","refresh":"r","expires_at":0}"#).unwrap();
    let c = Client::with_hosts("id", Some(old), &b, &b);
    c.me().unwrap();
    assert!(!c.can_edit_playlists());
    let p = Pkce::new().unwrap();
    c.finish_login(&p, "k", &p.state, "x").unwrap();
    assert!(c.can_edit_playlists());
}
