//! Small lookups for things that imports and feeds leave out.

use serde_json::Value;
use ureq::Agent;

use crate::{feed, library::Library};

const WORKERS: usize = 6;
/// Small enough that titles appear in steps while a long playlist loads.
const TITLES_AT_ONCE: u32 = 24;

/// Looks up missing channel pictures. Returns whether it found any.
pub fn load_avatars(library: &Library) -> rusqlite::Result<bool> {
    let mut missing = library.channels()?;
    missing.retain(|channel| channel.avatar.is_none());
    let total = missing.len();
    let agent = feed::agent();
    let failed = feed::for_each(missing, WORKERS, |channel| {
        library
            .set_avatar(&channel.id, &avatar(&agent, &channel.id)?)
            .ok()
    });
    Ok(failed.len() < total)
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

/// Reads the preview picture of a channel page and asks for a small version of it.
fn find_avatar(page: &str) -> Option<String> {
    let (_, rest) = page.split_once("<meta property=\"og:image\" content=\"")?;
    let (address, _) = rest.split_once('"')?;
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

/// Looks up some missing titles of a playlist. Returns how many it settled.
pub fn complete_playlist(library: &Library, id: i64) -> rusqlite::Result<usize> {
    let missing = library.untitled_videos(id, TITLES_AT_ONCE)?;
    let total = missing.len();
    let agent = feed::agent();
    let failed = feed::for_each(missing, WORKERS, |video_id| {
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
    use super::find_avatar;

    #[test]
    fn finds_a_small_avatar() {
        let page = |address: &str| format!("<meta property=\"og:image\" content=\"{address}\">");
        assert_eq!(
            find_avatar(&page("https://yt3.googleusercontent.com/abc=s900-c-k")).as_deref(),
            Some("https://yt3.googleusercontent.com/abc=s88-c-k-c0x00ffffff-no-rj")
        );
        assert_eq!(find_avatar(&page("https://example.com/a.png")), None);
        assert_eq!(find_avatar("<html>"), None);
    }
}
