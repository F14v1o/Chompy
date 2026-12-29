//! Small lookups for things that imports and feeds leave out.

use std::{thread, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use ureq::Agent;

use crate::{feed, library::Library, tools, videos};

const AVATAR_PAUSE: Duration = Duration::from_millis(1200);
const MAX_AVATAR_SIZE: u64 = 200_000;
/// Together about two titles a second. Long imported playlists would otherwise
/// cause hundreds of quick requests, which could get this computer blocked.
const TITLE_WORKERS: usize = 2;
const TITLE_PAUSE: Duration = Duration::from_millis(500);
/// Small enough that titles appear in steps while a long playlist loads.
const TITLES_AT_ONCE: u32 = 12;

/// Looks up missing channel pictures and keeps small copies in the library.
/// `changed` runs after each one that was settled.
///
/// Nobody waits for the pictures, so this goes slowly, one channel after the
/// other. Many quick requests could get this computer blocked for a while.
pub fn load_avatars(library: &Library, changed: impl Fn()) -> rusqlite::Result<()> {
    let agent = feed::agent();
    let mut failed = Vec::new();
    for channel_id in library.without_avatar()? {
        match find_picture(&agent, &channel_id) {
            Lookup::Found(picture) => library.set_avatar(&channel_id, &picture)?,
            Lookup::Gone => library.mark_gone(&channel_id)?,
            Lookup::Failed => {
                failed.push(channel_id);
                continue;
            }
        }
        changed();
        thread::sleep(AVATAR_PAUSE);
    }

    // yt-dlp is slower but knows more ways to get at a channel.
    let Some(tools) = tools::locate() else {
        return Ok(());
    };
    for channel_id in failed {
        thread::sleep(AVATAR_PAUSE * 2);
        let address = videos::channel_avatar(&tools, &channel_id);
        if let Some(picture) = address.and_then(|address| download(&agent, &address)) {
            library.set_avatar(&channel_id, &picture)?;
            changed();
        }
    }
    Ok(())
}

enum Lookup {
    Found(String),
    /// The channel does not exist any more.
    Gone,
    Failed,
}

fn find_picture(agent: &Agent, channel_id: &str) -> Lookup {
    let Some(page) = channel_page(agent, channel_id) else {
        return Lookup::Failed;
    };
    match find_avatar(&page).and_then(|address| download(agent, &address)) {
        Some(picture) => Lookup::Found(picture),
        None if is_gone(&page) => Lookup::Gone,
        None => Lookup::Failed,
    }
}

/// Pages of deleted and blocked channels consist of an error message.
fn is_gone(page: &str) -> bool {
    page.contains(r#""alertRenderer":{"type":"ERROR""#)
}

fn channel_page(agent: &Agent, channel_id: &str) -> Option<String> {
    agent
        .get(format!("https://www.youtube.com/channel/{channel_id}"))
        // Declines optional cookies. Otherwise a consent page appears in Europe.
        .header("Cookie", "SOCS=CAI")
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()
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
        let found = title(&agent, video_id);
        thread::sleep(TITLE_PAUSE);
        let (title, channel) = found?;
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
        assert!(!is_gone(page));
    }
}
