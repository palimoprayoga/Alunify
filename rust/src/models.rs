use serde::Deserialize;

fn nullable<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Image {
    pub url: String,
    pub width: Option<u32>,
}

/// Gambar terkecil yang masih cukup tajam, supaya hemat kuota dan memori.
pub fn best_image(images: &[Image], px: u32) -> Option<&str> {
    images
        .iter()
        .filter(|i| i.width.unwrap_or(0) >= px)
        .min_by_key(|i| i.width)
        .or_else(|| images.iter().max_by_key(|i| i.width))
        .map(|i| i.url.as_str())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Me {
    pub id: String,
    pub display_name: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub images: Vec<Image>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Artist {
    /// Kosong untuk file lokal yang tidak dikenal Spotify.
    pub id: Option<String>,
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub images: Vec<Image>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Album {
    pub id: Option<String>,
    pub uri: Option<String>,
    pub album_type: Option<String>,
    pub release_date: Option<String>,
    #[serde(default)]
    pub total_tracks: u32,
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub images: Vec<Image>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Track {
    pub uri: String,
    pub name: String,
    pub duration_ms: u64,
    #[serde(default, deserialize_with = "nullable")]
    pub artists: Vec<Artist>,
    pub album: Option<Album>,
}

impl Track {
    pub fn artist_line(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Count {
    #[serde(default)]
    pub total: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub uri: String,
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub images: Vec<Image>,
    pub owner: Option<Owner>,
    #[serde(default)]
    pub collaborative: bool,
    /// Sejak Februari 2026 bernama `items`, sebelumnya `tracks`. Keduanya bisa datang bersamaan.
    #[serde(default)]
    items: Option<Count>,
    #[serde(default)]
    tracks: Option<Count>,
}

impl Playlist {
    pub fn total(&self) -> u32 {
        self.items.as_ref().or(self.tracks.as_ref()).map_or(0, |c| c.total)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Owner {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: u32,
    pub next: Option<String>,
}

/// Lagu yang sudah dihapus datang sebagai null, dan episode tidak punya bentuk lagu.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Entry {
    #[serde(default)]
    item: Option<serde_json::Value>,
    #[serde(default)]
    track: Option<serde_json::Value>,
}

impl Entry {
    pub fn song(self) -> Option<Track> {
        [self.item, self.track].into_iter().flatten().find_map(|v| serde_json::from_value(v).ok())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SearchReply {
    pub tracks: Option<Page<Option<Track>>>,
    pub artists: Option<Page<Option<Artist>>>,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct QueueReply {
    #[serde(default)]
    pub queue: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerState {
    pub is_playing: bool,
    pub progress_ms: Option<u64>,
    #[serde(default)]
    pub shuffle_state: bool,
    #[serde(default)]
    pub repeat_state: String,
    pub device: Option<Device>,
    /// Kosong kalau yang diputar bukan lagu, misalnya iklan atau episode.
    #[serde(default, deserialize_with = "track_only")]
    pub item: Option<Track>,
}

fn track_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Track>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

/// Tempat musik diputar, misalnya aplikasi Spotify di HP.
#[derive(Debug, Clone, Deserialize)]
pub struct Device {
    pub id: Option<String>,
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub is_restricted: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DevicesReply {
    pub devices: Vec<Device>,
}
