//! Inti Alunify. Tampilan tidak pernah bicara langsung ke Spotify, semuanya lewat sini.
//! Tidak ada client secret: login memakai Authorization Code + PKCE.

pub mod auth;
pub mod client;
pub mod error;
pub mod models;

pub use auth::{Pkce, Token};
pub use client::{Client, Play, Repeat};
pub use error::Error;
