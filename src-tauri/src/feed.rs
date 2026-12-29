//! Looks for new videos of all subscribed channels.
//!
//! Channels publish small feeds that load quickly and carry exact dates. Those
//! feeds are down at times, so yt-dlp steps in for channels whose feed fails.

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

use roxmltree::{Document, Node};
use serde::Serialize;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use ureq::Agent;

use crate::{
    library::Library,
    tools,
    videos::{self, Video},
};

const FEED_WORKERS: usize = 4;
/// yt-dlp needs far more memory and time per channel than a feed.
const YT_DLP_WORKERS: usize = 3;
const CHANNEL_VIDEOS: u32 = 15;

#[derive(Clone, Serialize)]
pub struct Progress {
    done: usize,
    total: usize,
}

pub fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

/// Returns the names of channels that could not be checked.
pub fn refresh(
    library: &Library,
    report: impl Fn(Progress) + Sync,
) -> Result<Vec<String>, rusqlite::Error> {
    let channels = library.channels()?;
    let total = channels.len();
    let done = AtomicUsize::new(0);
    let finish = || {
        let done = done.fetch_add(1, Ordering::Relaxed) + 1;
        report(Progress { done, total });
    };

    let agent = agent();
    let without_feed = for_each(channels, FEED_WORKERS, |channel| {
        let videos = from_feed(&agent, &channel.id)?;
        library.store(&channel.id, &videos, true).ok()?;
        finish();
        Some(())
    });

    let tools = tools::locate();
    let failed = for_each(without_feed, YT_DLP_WORKERS, |channel| {
        let videos = videos::of_channel(tools.as_ref()?, &channel.id, CHANNEL_VIDEOS).ok();
        finish();
        library.store(&channel.id, &videos?, false).ok()
    });
    // Deleted channels are marked in the list. Naming them every time helps nobody.
    let failed = failed.into_iter().filter(|channel| !channel.gone);
    Ok(failed.map(|channel| channel.name).collect())
}

/// Runs `work` for all items in parallel and returns those where it failed.
pub fn for_each<T: Send>(
    items: Vec<T>,
    workers: usize,
    work: impl Fn(&T) -> Option<()> + Sync,
) -> Vec<T> {
    let queue = Mutex::new(items.into_iter());
    let failed = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let next = queue.lock().unwrap().next();
                let Some(item) = next else { break };
                if work(&item).is_none() {
                    failed.lock().unwrap().push(item);
                }
            });
        }
    });
    failed.into_inner().unwrap()
}

/// Every channel has automatic playlists: UULF holds its videos without Shorts,
/// UULV its live streams. The second one is missing for many channels.
fn from_feed(agent: &Agent, channel_id: &str) -> Option<Vec<Video>> {
    let key = channel_id.strip_prefix("UC")?;
    let load = |prefix: &str| {
        let url = format!("https://www.youtube.com/feeds/videos.xml?playlist_id={prefix}{key}");
        let body = agent
            .get(&url)
            .call()
            .ok()?
            .body_mut()
            .read_to_string()
            .ok()?;
        parse(&body)
    };
    let mut videos = load("UULF")?;
    videos.extend(load("UULV").unwrap_or_default());
    Some(videos)
}

fn parse(xml: &str) -> Option<Vec<Video>> {
    let document = Document::parse(xml).ok()?;
    let feed = document.root_element();
    if !feed.has_tag_name((ATOM, "feed")) {
        return None;
    }
    let entries = feed
        .children()
        .filter(|node| node.has_tag_name((ATOM, "entry")));
    Some(entries.filter_map(video).collect())
}

const ATOM: &str = "http://www.w3.org/2005/Atom";

fn video(entry: Node) -> Option<Video> {
    let child = |name: &str| entry.children().find(|node| node.tag_name().name() == name);
    let title = child("title")?.text()?.to_owned();
    let link = child("link")
        .and_then(|node| node.attribute("href"))
        .unwrap_or_default();
    if videos::is_short(&title, link) {
        return None;
    }
    let published = OffsetDateTime::parse(child("published")?.text()?, &Rfc3339).ok()?;
    Some(Video {
        id: child("videoId")?.text()?.to_owned(),
        title,
        channel: None,
        channel_id: None,
        duration: None,
        live: false,
        published: Some(published.unix_timestamp()),
        cover: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Channel;

    #[test]
    fn reads_a_feed_without_shorts() {
        let entry = |id: &str, path: &str| {
            format!(
                r#"<entry><id>yt:video:{id}</id><yt:videoId>{id}</yt:videoId>
                <title>Salt &amp; Pepper</title>
                <link rel="alternate" href="https://www.youtube.com/{path}{id}"/>
                <published>2026-12-24T17:00:05+00:00</published></entry>"#
            )
        };
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <feed xmlns:yt="http://www.youtube.com/xml/schemas/2015"
                  xmlns="http://www.w3.org/2005/Atom"><title>Videos</title>{}{}</feed>"#,
            entry("aaaaaaaaaaa", "watch?v="),
            entry("bbbbbbbbbbb", "shorts/")
        );
        let videos = parse(&xml).unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].title, "Salt & Pepper");
        assert_eq!(videos[0].published, Some(1_798_131_605));
    }

    #[test]
    fn treats_error_pages_as_failure() {
        assert!(parse("<!DOCTYPE html><html><p>404</html>").is_none());
        assert!(parse("<html><title>Error</title></html>").is_none());
    }

    #[test]
    fn returns_channels_that_failed() {
        let channels = (0..20).map(|n| Channel {
            id: n.to_string(),
            name: String::new(),
            avatar: None,
            gone: false,
        });
        let failed = for_each(channels.collect(), 4, |c| (c.id != "7").then_some(()));
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].id, "7");
    }
}
