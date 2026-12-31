<p align="center"><img src="docs/icon.png" width="112" alt="Alunify icon"></p>

# Alunify

A small, colourful music player for your own Spotify Premium account. It runs on Android and on Windows, and its core is written in Rust.

Alunify signs in through Spotify's official login and plays through Spotify's official player. The Android app is about 1 MB.

## Screenshots

| Home | Player | Library |
| --- | --- | --- |
| <img src="docs/screenshots/home.webp" width="250" alt="Home screen with playlists"> | <img src="docs/screenshots/player.webp" width="250" alt="Player with a wave-shaped progress line"> | <img src="docs/screenshots/library.webp" width="250" alt="Library with pinned items"> |

| Search | Artist | Add to playlist |
| --- | --- | --- |
| <img src="docs/screenshots/search.webp" width="250" alt="Search results for artists and songs"> | <img src="docs/screenshots/artist.webp" width="250" alt="Artist page with songs and albums"> | <img src="docs/screenshots/add-to-playlist.webp" width="250" alt="Choosing a playlist for a song"> |

| Colors | Sign in |
| --- | --- |
| <img src="docs/screenshots/colors.webp" width="250" alt="Settings with a pink theme"> | <img src="docs/screenshots/sign-in.webp" width="250" alt="Sign-in screen"> |

The songs, artists and covers in these pictures are made-up demo data.

## Install on Android

**[Download Alunify.apk](https://github.com/palimoprayoga/Alunify/releases/download/v0.5.0/Alunify.apk)** (version 0.5.0, about 1 MB)

You need:

- Android 10 or newer on a 64-bit ARM phone
- A Spotify Premium account
- Access to the Spotify developer app behind this build. It allows at most 5 users, and signing in will not work for an account that has not been added. To use your own, follow [Build it yourself](#build-it-yourself).

Steps:

1. Open the download link above on your phone.
2. Tap the downloaded `Alunify.apk`. If Android says it cannot install unknown apps, open the settings it offers, allow your browser or file manager, then go back.
3. Tap **Install**. Google Play Protect may show a warning, because this app does not come from the Play Store.
4. Open Alunify and tap **Sign in with Spotify**. Spotify's own login page opens in your browser.
5. Approve the request, then tap **Back to Alunify**.

To update, install the newer APK over the old one. Do not uninstall first, because that signs you out and removes your pins and search history.

This is an early test version. If something does not work, please [open an issue](https://github.com/palimoprayoga/Alunify/issues) with your phone model and Android version. All versions are on the [Releases page](https://github.com/palimoprayoga/Alunify/releases).

## Features

- Browse playlists, liked songs, albums and artist pages
- Search songs and artists, with a search history
- Create playlists and add any song to them
- Pin playlists, albums and artists to the top of the library
- One color choice that recolors the whole app
- Animated transitions between screens
- Lock screen and notification controls on Android
- Plays inside the app, or controls the Spotify app if the phone does not support that

## How it is built

| Folder | What it holds |
| --- | --- |
| `rust/` | The core: sign-in with PKCE, Spotify Web API client, tests |
| `web/` | A local server on `127.0.0.1:8888` and the interface. This is also the Windows app |
| `mobile/` | The bridge between the Rust core and Android |
| `android/` | Java code, icon, manifest and the APK build script |

On Android the sign-in is stored encrypted with a key from the Android Keystore, and the local server only answers requests that carry a random key made at launch. On Windows the sign-in is kept in memory only.

## Build it yourself

You need Rust and a Spotify Premium account.

1. Create an app in the [Spotify developer dashboard](https://developer.spotify.com/dashboard) with the redirect URI `http://127.0.0.1:8888/callback`.
2. Put its Client ID in `CLIENT_ID` in `web/src/lib.rs`. A client secret is not needed, so never add one.
3. Start it:

```
cd web
cargo run --release
```

To build the APK, run `python3 android/build.py`. The tools it needs are listed at the top of that file. The script makes a new signing key if you do not have one. Keep that key safe and private, because updates must be signed with the same key.

To run the tests, use `cargo test` inside `rust/` and `web/`.

## Known limits

- Spotify Premium is required.
- A personal Spotify developer app can have at most 5 users, so the Client ID in this repository will not work for everyone.
- Spotify's API does not offer friends' listening activity or an artist's top songs.
- The Android app has been tested mostly with a mock server, not on many phones.

## Credits

Idea, features and design direction by Palimo Prayoga. The code was written with the help of AI.

Alunify is an independent hobby project. It is not made, endorsed or supported by Spotify. Spotify is a trademark of Spotify AB.
