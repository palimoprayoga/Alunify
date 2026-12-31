//! Fungsi yang dipanggil dari `Core.java`.
use alun_core::Token;
use alun_web::{start, Options, Running};
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jstring};
use jni::JNIEnv;
use std::sync::OnceLock;

static RUNNING: OnceLock<Running> = OnceLock::new();

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn parse(s: &str) -> Option<Token> {
    serde_json::from_str(s).ok()
}

/// Menyalakan server lokal. Aman dipanggil lagi saat layar dibuat ulang.
#[no_mangle]
pub extern "system" fn Java_id_alun_player_Core_start(mut env: JNIEnv, _: JClass, saved: JString, key: JString) -> jboolean {
    if RUNNING.get().is_some() {
        return 1;
    }
    let options = Options { token: parse(&text(&mut env, &saved)), key: Some(text(&mut env, &key)) };
    match start(options) {
        Ok(r) => RUNNING.set(r).is_ok() as jboolean,
        Err(_) => 0,
    }
}

/// Menunggu sampai login berubah, lalu mengembalikan isinya. Kosong berarti sudah keluar.
#[no_mangle]
pub extern "system" fn Java_id_alun_player_Core_waitToken(mut env: JNIEnv, _: JClass, seen: JString) -> jstring {
    let seen = parse(&text(&mut env, &seen));
    let now = RUNNING.get().and_then(|r| r.wait_token_change(&seen));
    let json = now.and_then(|t| serde_json::to_string(&t).ok()).unwrap_or_default();
    env.new_string(json).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
