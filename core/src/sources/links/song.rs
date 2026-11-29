//! Metadata for a single pasted YouTube video. The link is reduced to a video ID before use.

use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::library::matcher::normalize::parse_title;
use crate::sources::youtube::valid_video_id;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SongLink {
    pub id: String,
    pub title: String,
    pub artist: String,
}

#[derive(Deserialize)]
struct VideoMetadata {
    title: String,
    #[serde(default)]
    author_name: String,
}

pub fn video_id(input: &str) -> Option<String> {
    let input = input.trim();
    let url = if input.contains("://") {
        Url::parse(input).ok()?
    } else {
        Url::parse(&format!("https://{input}")).ok()?
    };
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let short = matches!(url.host_str()?, "youtu.be" | "www.youtu.be");
    if !short && !matches!(url.host_str()?, "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com") {
        return None;
    }
    if !short && url.path() == "/watch" {
        return url.query_pairs().find(|(key, _)| key == "v").map(|(_, id)| id.into_owned()).filter(|id| valid_video_id(id));
    }
    let segments: Vec<_> = url.path().trim_end_matches('/').trim_start_matches('/').split('/').collect();
    match (short, segments.as_slice()) {
        (true, [id]) | (false, ["shorts" | "live" | "embed", id]) if valid_video_id(id) => Some((*id).to_string()),
        _ => None,
    }
}

fn song_info(id: String, meta: VideoMetadata) -> SongLink {
    let author = meta.author_name.trim();
    let title = meta.title.trim();
    if let Some(artist) = author.strip_suffix(" - Topic") {
        return SongLink { id, title: title.into(), artist: artist.into() };
    }
    let separated = title.replace(" – ", " - ").replace(" — ", " - ");
    if parse_title(&separated).main.contains(" - ") {
        if let Some((artist, song)) = separated.split_once(" - ") {
            return SongLink { id, title: song.trim().into(), artist: artist.trim().into() };
        }
    }
    SongLink { id, title: title.into(), artist: author.into() }
}

pub fn read_metadata(id: String, body: &str) -> Result<SongLink, String> {
    let meta = serde_json::from_str(body).map_err(|_| "Couldn't read this video's details.")?;
    Ok(song_info(id, meta))
}

#[cfg(not(target_os = "android"))]
pub async fn read(input: &str) -> Result<SongLink, String> {
    let id = video_id(input).ok_or("Paste a YouTube or YouTube Music song link.")?;
    let watch = format!("https://www.youtube.com/watch?v={id}");
    let mut endpoint = Url::parse("https://www.youtube.com/oembed").expect("valid YouTube oEmbed URL");
    endpoint.query_pairs_mut().append_pair("url", &watch).append_pair("format", "json");
    let http = super::client().map_err(|e| e.to_string())?;
    let response = http
        .get(endpoint)
        .send()
        .await
        .map_err(|_| "Couldn't reach YouTube. Try again.")?;
    if !response.status().is_success() {
        return Err(if response.status().as_u16() == 429 {
            "YouTube is limiting requests. Try again in a minute.".into()
        } else {
            "YouTube couldn't share details for this video. Try another link.".into()
        });
    }
    let body = response.text().await.map_err(|_| "Couldn't read this video's details.")?;
    read_metadata(id, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_youtube_video_links_with_or_without_playlist_context() {
        for url in [
            "https://www.youtube.com/watch?v=Q6FarZpy67M",
            " music.youtube.com/watch?list=PLexample&v=Q6FarZpy67M&si=ignored ",
            "https://youtu.be/Q6FarZpy67M?t=12",
            "https://m.youtube.com/shorts/Q6FarZpy67M",
            "https://www.youtube.com/live/Q6FarZpy67M",
        ] {
            assert_eq!(video_id(url).as_deref(), Some("Q6FarZpy67M"), "{url}");
        }
    }

    #[test]
    fn rejects_playlists_bad_ids_and_other_hosts() {
        for url in [
            "https://music.youtube.com/playlist?list=PLexample",
            "https://youtube.com/watch?v=too_short",
            "https://youtu.be/Q6FarZpy67M/extra",
            "https://youtube.com.example/watch?v=Q6FarZpy67M",
            "https://youtube.com@example.com/watch?v=Q6FarZpy67M",
            "https://example.com@youtube.com/watch?v=Q6FarZpy67M",
            "ftp://youtube.com/watch?v=Q6FarZpy67M",
        ] {
            assert!(video_id(url).is_none(), "{url}");
        }
    }

    #[test]
    fn uses_the_topic_artist_or_the_title_credit_and_keeps_version_words() {
        let info = |title: &str, author: &str| song_info("Q6FarZpy67M".into(), VideoMetadata {
            title: title.into(),
            author_name: author.into(),
        });
        let topic = info("Dark Red", "Steve Lacy - Topic");
        assert_eq!((topic.title.as_str(), topic.artist.as_str()), ("Dark Red", "Steve Lacy"));
        let upload = info("Artist — Song (Live)", "Music Channel");
        assert_eq!((upload.title.as_str(), upload.artist.as_str()), ("Song (Live)", "Artist"));
        let qualifier = info("Song - Official Audio", "Artist");
        assert_eq!((qualifier.title.as_str(), qualifier.artist.as_str()), ("Song - Official Audio", "Artist"));
    }
}
