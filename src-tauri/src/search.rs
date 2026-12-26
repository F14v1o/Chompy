//! Searches for videos with yt-dlp.

use serde::Serialize;
use serde_json::Value;

use crate::tools;

const MAX_RESULTS: u32 = 30;

#[derive(Debug, PartialEq, Serialize)]
pub struct Video {
    id: String,
    title: String,
    channel: Option<String>,
    /// Length in seconds. Missing for live streams.
    duration: Option<f64>,
    live: bool,
}

pub fn search(query: &str) -> Result<Vec<Video>, String> {
    let tools = tools::locate().ok_or("A program needed for searching is missing.")?;
    let output = tools
        .yt_dlp_command()
        .args([
            "--flat-playlist",
            "--dump-single-json",
            "--socket-timeout",
            "15",
            "--",
        ])
        // The prefix keeps the query from being read as an option or a link.
        .arg(format!("ytsearch{MAX_RESULTS}:{query}"))
        .output()
        .map_err(|error| format!("yt-dlp could not start: {error}"))?;

    match serde_json::from_slice::<Value>(&output.stdout) {
        Ok(result) if result["entries"].is_array() => Ok(parse(&result)),
        _ => {
            let detail = String::from_utf8_lossy(&output.stderr)
                .lines()
                .rev()
                .find_map(tools::readable_error)
                .unwrap_or_default();
            Err(format!("The search failed. {detail}").trim_end().to_owned())
        }
    }
}

fn parse(result: &Value) -> Vec<Video> {
    let entries = result["entries"].as_array().map_or(&[][..], Vec::as_slice);
    entries
        .iter()
        .filter(|entry| !is_short(entry))
        .filter_map(video)
        .collect()
}

fn video(entry: &Value) -> Option<Video> {
    let text = |key: &str| entry[key].as_str().map(str::to_owned);
    Some(Video {
        id: text("id")?,
        title: text("title")?,
        channel: text("channel").or_else(|| text("uploader")),
        duration: entry["duration"].as_f64(),
        live: entry["live_status"] == "is_live",
    })
}

/// Shorts are recognised by their link or by the hashtag in the title.
fn is_short(entry: &Value) -> bool {
    let contains = |key: &str, needle: &str| {
        entry[key]
            .as_str()
            .is_some_and(|text| text.to_lowercase().contains(needle))
    };
    contains("url", "/shorts/") || contains("title", "#short")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_results_without_shorts() {
        let result = json!({ "entries": [
            { "id": "aaaaaaaaaaa", "title": "Long video", "channel": "Someone", "duration": 612.0,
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
        assert_eq!(videos[1].channel.as_deref(), Some("Station"));
        assert!(videos[1].live && !videos[0].live);
    }
}
