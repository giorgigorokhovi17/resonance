//! Android networking and installer commands backed by NativeBridge.

use jni::objects::{JString, JValue};
use serde::Deserialize;
use serde_json::Value;

use crate::sources::links::song;

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    value: Value,
    error: Option<String>,
}

fn request(method: &str, version: Option<&str>) -> Result<Value, String> {
    let response = super::smtc::with_bridge(|env, class| {
        let value = if let Some(version) = version {
            let version = env.new_string(version)?;
            env.call_static_method(class, method, "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&version)])?
        } else {
            env.call_static_method(class, method, "()Ljava/lang/String;", &[])?
        };
        let value = JString::from(value.l()?);
        let text = env.get_string(&value)?;
        Ok(String::from(text))
    })
    .ok_or("Open Undertone and try again.")?;
    let reply: Reply = serde_json::from_str(&response).map_err(|_| "Couldn't read the Android response.")?;
    match reply.error {
        Some(error) => Err(error),
        None => Ok(reply.value),
    }
}

pub fn read_song_metadata(id: String) -> Result<song::SongLink, String> {
    let metadata = request("readYouTubeMetadata", Some(&id))?;
    song::read_metadata(id, metadata.as_str().ok_or("Couldn't read this video's details.")?)
}

#[tauri::command]
pub async fn android_check_update() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| request("checkAppUpdate", None)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn android_install_update(version: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || request("installAppUpdate", Some(&version))).await.map_err(|e| e.to_string())?
}
