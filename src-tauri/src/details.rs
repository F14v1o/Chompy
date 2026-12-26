//! Small lookups for things that imports and feeds leave out.

use std::{thread, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use ureq::Agent;

use crate::{
    feed,
    library::{Channel, Library},
    tools, videos,
};

const AVATAR_WORKERS: usize = 2;
const MAX_AVATAR_SIZE: u64 = 200_000;
const TITLE_WORKERS: usize = 6;
/// Small enough that titles appear in steps while a long playlist loads.
const TITLES_AT_ONCE: u32 = 24;

/// Looks up missing channel pictures and keeps small copies in the library.
/// `found` runs after each one.
pub fn load_avatars(library: &Library, found: impl Fn() + Sync) -> rusqlite::Result<()> {
    let mut missing = library.channels()?;
    missing.retain(|channel| !channel.avatar.as_deref().is_some_and(is_stored));
    let agent = feed::agent();
    let store = |channel: &Channel, address: Option<String>| {
        let picture = download(&agent, &address?)?;
        library.set_avatar(&channel.id, &picture).ok()?;
        found();
        Some(())
    };

    // Many quick requests can get refused, so the second attempt waits and
    // leaves the lookup to yt-dlp, which is slower but knows more ways.
    let mut missing = feed::for_each(missing, AVATAR_WORKERS, |channel| {
        store(channel, avatar(&agent, &channel.id))
    });
    let Some(tools) = tools::locate().filter(|_| !missing.is_empty()) else {
        return Ok(());
    };
    thread::sleep(Duration::from_secs(2));
    missing = feed::for_each(missing, AVATAR_WORKERS, |channel| {
        store(channel, videos::channel_avatar(&tools, &channel.id))
    });
    if !missing.is_empty() {
        eprintln!("No picture found for {} channels", missing.len());
    }
    Ok(())
}

fn is_stored(avatar: &str) -> bool {
    avatar.starts_with("data:")
}

fn avatar(agent: &Agent, channel_id: &str) -> Option<String> {
    let page = agent
        .get(format!("https://www.youtube.com/channel/{channel_id}"))
        // Declines optional cookies. Otherwise a consent page appears in Europe.
        .header("Cookie", "SOCS=CAI")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    find_avatar(&page)
}

/// Reads the preview picture of a channel page.
fn find_avatar(page: &str) -> Option<String> {
    let (_, rest) = page.split_once("<meta property=\"og:image\" content=\"")?;
    let (address, _) = rest.split_once('"')?;
    Some(address.to_owned())
}

/// The address of a small version of a channel picture. Other addresses are refused.
fn small_version(address: &str) -> Option<String> {
    let known = [
        "https://yt3.googleusercontent.com/",
        "https://yt3.ggpht.com/",
    ];
    if !known.iter().any(|host| address.starts_with(host)) {
        return None;
    }
    let base = address.split_once('=').map_or(address, |(base, _)| base);
    Some(format!("{base}=s88-c-k-c0x00ffffff-no-rj"))
}

/// Loads a picture as a data address, which the interface can show directly.
fn download(agent: &Agent, address: &str) -> Option<String> {
    let mut response = agent.get(small_version(address)?).call().ok()?;
    let body = response.body_mut();
    let kind = body.mime_type()?.to_owned();
    if !kind.starts_with("image/") {
        return None;
    }
    let picture = body
        .with_config()
        .limit(MAX_AVATAR_SIZE)
        .read_to_vec()
        .ok()?;
    Some(format!("data:{kind};base64,{}", STANDARD.encode(picture)))
}

/// Looks up some missing titles of a playlist. Returns how many it settled.
pub fn complete_playlist(library: &Library, id: i64) -> rusqlite::Result<usize> {
    let missing = library.untitled_videos(id, TITLES_AT_ONCE)?;
    let total = missing.len();
    let agent = feed::agent();
    let failed = feed::for_each(missing, TITLE_WORKERS, |video_id| {
        let (title, channel) = title(&agent, video_id)?;
        library
            .describe_video(video_id, &title, channel.as_deref())
            .ok()
    });
    Ok(total - failed.len())
}

/// Title and channel. The title is empty if the video is gone or private.
fn title(agent: &Agent, video_id: &str) -> Option<(String, Option<String>)> {
    let address = format!(
        "https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/watch?v={video_id}"
    );
    match agent.get(address).call() {
        Ok(mut response) => {
            let body = response.body_mut().read_to_string().ok()?;
            let info: Value = serde_json::from_str(&body).ok()?;
            let text = |key: &str| info[key].as_str().map(str::to_owned);
            Some((text("title")?, text("author_name")))
        }
        Err(ureq::Error::StatusCode(400 | 401 | 403 | 404)) => Some((String::new(), None)),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_small_avatar() {
        let page =
            "<meta property=\"og:image\" content=\"https://yt3.googleusercontent.com/abc=s900-c-k\">";
        let address = find_avatar(page).unwrap();
        assert_eq!(
            small_version(&address).as_deref(),
            Some("https://yt3.googleusercontent.com/abc=s88-c-k-c0x00ffffff-no-rj")
        );
        assert_eq!(small_version("https://example.com/a.png"), None);
        assert_eq!(find_avatar("<html>"), None);
    }
}
