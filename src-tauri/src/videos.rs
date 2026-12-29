//! Lists of videos, read with yt-dlp.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::{self, Tools};

const MAX_SEARCH_RESULTS: u32 = 30;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub channel_id: Option<String>,
    /// Length in seconds. Missing for live streams and videos from feeds.
    pub duration: Option<f64>,
    pub live: bool,
    /// Unix time in seconds. yt-dlp only knows it roughly, such as "3 months ago".
    pub published: Option<i64>,
    /// The address of a square picture. Only songs have one.
    #[serde(default)]
    pub cover: Option<String>,
}

pub fn search(query: &str) -> Result<Vec<Video>, String> {
    let tools = tools::locate().ok_or("A program needed for searching is missing.")?;
    // The prefix keeps the query from being read as an option or a link.
    let target = format!("ytsearch{MAX_SEARCH_RESULTS}:{query}");
    list(&tools, &target, MAX_SEARCH_RESULTS).map_err(|detail| {
        format!("The search failed. {}", detail.unwrap_or_default())
            .trim_end()
            .to_owned()
    })
}

/// The newest videos of a channel. Its "videos" tab contains no Shorts.
pub fn of_channel(
    tools: &Tools,
    channel_id: &str,
    limit: u32,
) -> Result<Vec<Video>, Option<String>> {
    let target = format!("https://www.youtube.com/channel/{channel_id}/videos");
    list(tools, &target, limit).or_else(|error| match error {
        Some(error) if has_no_videos(&error) => Ok(Vec::new()),
        error => Err(error),
    })
}

/// Channels that are empty or only publish Shorts have no "videos" tab.
fn has_no_videos(error: &str) -> bool {
    error.contains("does not have a videos tab")
}

/// The address of a channel's picture.
pub fn channel_avatar(tools: &Tools, channel_id: &str) -> Option<String> {
    let output = tools
        .yt_dlp_command()
        .args(["--flat-playlist", "--dump-single-json"])
        .args(["--socket-timeout", "15", "--playlist-items", "0", "--"])
        .arg(format!(
            "https://www.youtube.com/channel/{channel_id}/videos"
        ))
        .output()
        .ok()?;
    avatar(&serde_json::from_slice(&output.stdout).ok()?)
}

/// Channel pages list pictures and banners together.
fn avatar(page: &Value) -> Option<String> {
    let pictures = page["thumbnails"].as_array()?;
    let picture = pictures.iter().find(|picture| {
        picture["id"] == "avatar_uncropped"
            || (picture["width"].is_u64() && picture["width"] == picture["height"])
    })?;
    picture["url"].as_str().map(str::to_owned)
}

/// The error is what yt-dlp reported, if it is readable.
fn list(tools: &Tools, target: &str, limit: u32) -> Result<Vec<Video>, Option<String>> {
    let output = tools
        .yt_dlp_command()
        .args([
            "--flat-playlist",
            "--dump-single-json",
            "--socket-timeout",
            "15",
        ])
        .args(["--extractor-args", "youtubetab:approximate_date"])
        .args(["--playlist-end", &limit.to_string(), "--", target])
        .output()
        .map_err(|error| Some(error.to_string()))?;

    match serde_json::from_slice::<Value>(&output.stdout) {
        Ok(result) if result["entries"].is_array() => Ok(parse(&result)),
        _ => {
            let errors = String::from_utf8_lossy(&output.stderr);
            Err(errors.lines().rev().find_map(tools::readable_error))
        }
    }
}

fn parse(result: &Value) -> Vec<Video> {
    let entries = result["entries"].as_array().map_or(&[][..], Vec::as_slice);
    let videos = entries.iter().filter_map(|entry| video(entry, result));
    videos.collect()
}

/// Entries of a channel page leave out the channel, so it comes from the page itself.
fn video(entry: &Value, page: &Value) -> Option<Video> {
    let text = |source: &Value, key: &str| source[key].as_str().map(str::to_owned);
    let title = text(entry, "title")?;
    if is_short(&title, entry["url"].as_str().unwrap_or_default()) {
        return None;
    }
    Some(Video {
        id: text(entry, "id")?,
        title,
        channel: text(entry, "channel")
            .or_else(|| text(entry, "uploader"))
            .or_else(|| text(page, "channel")),
        channel_id: text(entry, "channel_id").or_else(|| text(page, "channel_id")),
        duration: entry["duration"].as_f64(),
        live: entry["live_status"] == "is_live",
        published: entry["timestamp"].as_i64(),
        cover: None,
    })
}

/// Shorts are recognised by their link or by the hashtag in the title.
pub fn is_short(title: &str, link: &str) -> bool {
    link.contains("/shorts/") || title.to_lowercase().contains("#short")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_results_without_shorts() {
        let result = json!({ "entries": [
            { "id": "aaaaaaaaaaa", "title": "Long video", "channel": "Someone", "duration": 612.0,
              "channel_id": "UCa", "timestamp": 1_790_000_000,
              "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "live_status": null },
            { "id": "bbbbbbbbbbb", "title": "Quick clip", "duration": 20.0,
              "url": "https://www.youtube.com/shorts/bbbbbbbbbbb" },
            { "id": "ccccccccccc", "title": "Funny #Shorts", "duration": 30.0, "url": "x" },
            { "id": "ddddddddddd", "title": "On air", "uploader": "Station", "duration": null,
              "url": "x", "live_status": "is_live" },
            { "id": "eeeeeeeeeee", "title": null, "url": "x" },
        ]});
        let videos = parse(&result);
        assert_eq!(videos.len(), 2);
        assert_eq!(videos[0].duration, Some(612.0));
        assert_eq!(videos[0].published, Some(1_790_000_000));
        assert_eq!(videos[1].channel.as_deref(), Some("Station"));
        assert!(videos[1].live && !videos[0].live);
    }

    #[test]
    fn takes_the_channel_from_the_page() {
        let page = json!({ "channel": "Someone", "channel_id": "UCa",
            "entries": [{ "id": "aaaaaaaaaaa", "title": "Video", "url": "x" }] });
        let videos = parse(&page);
        assert_eq!(videos[0].channel.as_deref(), Some("Someone"));
        assert_eq!(videos[0].channel_id.as_deref(), Some("UCa"));
    }

    #[test]
    fn tells_pictures_from_banners() {
        let page = json!({ "thumbnails": [
            { "url": "banner", "width": 1060, "height": 175 },
            { "url": "banner full", "id": "banner_uncropped" },
            { "url": "picture", "id": "avatar_uncropped" },
        ]});
        assert_eq!(avatar(&page).as_deref(), Some("picture"));
        assert_eq!(avatar(&json!({ "thumbnails": [] })), None);
    }
}
