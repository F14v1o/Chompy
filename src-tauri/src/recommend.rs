//! Suggests videos without an account.
//!
//! What was watched and searched stays on this computer. The app only asks for
//! the public list of related videos of some of them and ranks the results here.

use std::{
    collections::{HashMap, HashSet},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Result};
use serde_json::{json, Value};
use ureq::Agent;

use crate::{
    feed,
    library::Library,
    videos::{self, Video},
};

/// How many recently watched videos count, and searches besides them.
const WATCHED_SEEDS: u32 = 12;
const SEARCH_SEEDS: u32 = 3;
/// With less to go by, new videos of subscribed channels help out.
const FEW_SEEDS: usize = 4;
const WORKERS: usize = 2;
const PAUSE: Duration = Duration::from_millis(300);
const MAX_PER_CHANNEL: usize = 4;
const MAX_RESULTS: usize = 80;
/// Longer than most Shorts, which lists do not always mark.
const MIN_SECONDS: f64 = 62.0;

fn now() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |time| time.as_secs() as i64)
}

impl Library {
    pub fn remember_video(&self, video: &Video) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO history (video_id, title, channel, channel_id, watched_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (video_id) DO UPDATE SET watched_at = excluded.watched_at",
            params![
                video.id,
                video.title,
                video.channel,
                video.channel_id,
                now()
            ],
        )?;
        Ok(())
    }

    pub fn remember_search(&self, query: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO searches (query, searched_at) VALUES (?1, ?2)
             ON CONFLICT (query) DO UPDATE SET searched_at = excluded.searched_at",
            params![query, now()],
        )?;
        Ok(())
    }

    /// Forgets what was watched and searched, and everything derived from it.
    pub fn clear_history(&self) -> Result<()> {
        self.0.lock().unwrap().execute_batch(
            "DELETE FROM history; DELETE FROM searches; DELETE FROM recommendations;",
        )
    }

    /// The suggestions from the last refresh.
    pub fn recommendations(&self) -> Result<Vec<Video>> {
        let connection = self.0.lock().unwrap();
        let mut statement =
            connection.prepare("SELECT video FROM recommendations ORDER BY position")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let videos = rows.collect::<Result<Vec<_>>>()?;
        let videos = videos.iter().filter_map(|v| serde_json::from_str(v).ok());
        Ok(videos.collect())
    }

    fn store_recommendations(&self, videos: &[Video]) -> Result<()> {
        let mut connection = self.0.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM recommendations", [])?;
        for (position, video) in videos.iter().enumerate() {
            transaction.execute(
                "INSERT INTO recommendations (position, video) VALUES (?1, ?2)",
                params![position as i64, json!(video).to_string()],
            )?;
        }
        transaction.commit()
    }

    /// Newest entries first.
    fn recent(&self, query: &str, limit: u32) -> Result<Vec<String>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(query)?;
        let rows = statement.query_map([limit], |row| row.get(0))?;
        rows.collect()
    }
}

/// Where suggestions come from.
enum Seed {
    Video(String),
    Search(String),
}

/// Collects new suggestions. Returns whether there were any.
pub fn refresh(library: &Library) -> Result<bool> {
    let watched = library.recent(
        "SELECT video_id FROM history ORDER BY watched_at DESC LIMIT ?1",
        1000,
    )?;
    let searches = library.recent(
        "SELECT query FROM searches ORDER BY searched_at DESC LIMIT ?1",
        SEARCH_SEEDS,
    )?;
    let mut seeds: Vec<Seed> = watched
        .iter()
        .take(WATCHED_SEEDS as usize)
        .cloned()
        .map(Seed::Video)
        .collect();
    // Searches are put between the videos, so both count while they are recent.
    for (index, query) in searches.into_iter().enumerate() {
        seeds.insert((index * 2 + 1).min(seeds.len()), Seed::Search(query));
    }
    if seeds.len() < FEW_SEEDS {
        let new = library.feed(None)?.into_iter().take(FEW_SEEDS * 2);
        seeds.extend(new.map(|video| Seed::Video(video.id)));
    }

    let agent = feed::agent();
    let lists = std::sync::Mutex::new(Vec::new());
    let numbered: Vec<(usize, Seed)> = seeds.into_iter().enumerate().collect();
    feed::for_each(numbered, WORKERS, |(rank, seed)| {
        let videos = match seed {
            Seed::Video(id) => related(&agent, id)?,
            Seed::Search(query) => videos::search(query).ok()?,
        };
        lists.lock().unwrap().push((*rank, videos));
        thread::sleep(PAUSE);
        Some(())
    });
    let mut lists = lists.into_inner().unwrap();
    lists.sort_by_key(|(rank, _)| *rank);
    let videos = rank(lists, &watched.into_iter().collect());
    if videos.is_empty() {
        return Ok(false);
    }
    library.store_recommendations(&videos)?;
    Ok(true)
}

/// Videos score higher the more recent their seed is, the earlier they appear
/// in a list, and the more lists they appear in.
fn rank(lists: Vec<(usize, Vec<Video>)>, watched: &HashSet<String>) -> Vec<Video> {
    let mut found: HashMap<String, (f64, Video)> = HashMap::new();
    for (seed, videos) in lists {
        for (position, video) in videos.into_iter().enumerate() {
            let too_short = video.duration.is_some_and(|seconds| seconds < MIN_SECONDS);
            if watched.contains(&video.id) || too_short {
                continue;
            }
            let score = 1.0 / (seed as f64 + 3.0) / (position as f64 + 4.0);
            let entry = found.entry(video.id.clone()).or_insert((0.0, video));
            entry.0 += score;
        }
    }
    let mut ranked: Vec<(f64, Video)> = found.into_values().collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));

    let mut per_channel: HashMap<Option<String>, usize> = HashMap::new();
    let videos = ranked.into_iter().map(|(_, video)| video);
    videos
        .filter(|video| {
            let count = per_channel.entry(video.channel.clone()).or_default();
            *count += 1;
            *count <= MAX_PER_CHANNEL
        })
        .take(MAX_RESULTS)
        .collect()
}

/// Asks for what belongs to a video: related videos and comments. `field` is
/// "videoId", or "continuation" for a later part of a list.
pub fn next(agent: &Agent, field: &str, value: &str) -> Option<Value> {
    let mut request = json!({
        "context": { "client": {
            "clientName": "WEB", "clientVersion": "2.20261220.01.00", "hl": "en"
        }},
    });
    request[field] = value.into();
    let body = agent
        .post("https://www.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header("Content-Type", "application/json")
        .header("Cookie", "SOCS=CAI")
        .send(request.to_string())
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    serde_json::from_str(&body).ok()
}

fn related(agent: &Agent, video_id: &str) -> Option<Vec<Video>> {
    let page = next(agent, "videoId", video_id)?;
    let mut videos = Vec::new();
    collect(
        &page["contents"]["twoColumnWatchNextResults"]["secondaryResults"],
        &mut videos,
    );
    Some(videos)
}

/// The nesting of the list varies, the entries themselves do not.
fn collect(value: &Value, videos: &mut Vec<Video>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect(item, videos)),
        Value::Object(fields) => match fields.get("lockupViewModel") {
            Some(entry) => videos.extend(video(entry)),
            None => fields.values().for_each(|field| collect(field, videos)),
        },
        _ => {}
    }
}

fn video(entry: &Value) -> Option<Video> {
    if entry["contentType"] != "LOCKUP_CONTENT_TYPE_VIDEO" {
        return None;
    }
    let details = &entry["metadata"]["lockupMetadataViewModel"];
    let title = details["title"]["content"].as_str()?;
    if videos::is_short(title, "") {
        return None;
    }
    let rows = details["metadata"]["contentMetadataViewModel"]["metadataRows"].as_array()?;
    let mut texts = rows
        .iter()
        .filter_map(|row| row["metadataParts"].as_array())
        .flatten()
        .filter_map(|part| part["text"]["content"].as_str());
    let channel = texts.next()?.to_owned();
    let age = texts.find_map(age);

    let overlays = entry["contentImage"]["thumbnailViewModel"]["overlays"].as_array();
    let badge = overlays.into_iter().flatten().find_map(|overlay| {
        overlay["thumbnailBottomOverlayViewModel"]["badges"][0]["thumbnailBadgeViewModel"]["text"]
            .as_str()
    });
    let avatar = &details["image"]["decoratedAvatarViewModel"];
    let link = &avatar["rendererContext"]["commandContext"]["onTap"]["innertubeCommand"];
    let duration = badge.and_then(seconds);
    Some(Video {
        id: entry["contentId"].as_str()?.to_owned(),
        title: title.to_owned(),
        channel: Some(channel),
        channel_id: link["browseEndpoint"]["browseId"]
            .as_str()
            .map(str::to_owned),
        duration,
        live: badge.is_some_and(|text| text.eq_ignore_ascii_case("live")),
        published: age.map(|age| now() - age),
    })
}

/// "1:02:03" in seconds.
fn seconds(text: &str) -> Option<f64> {
    text.split(':').try_fold(0.0, |total, part| {
        Some(total * 60.0 + f64::from(part.parse::<u32>().ok()?))
    })
}

/// "10d ago" or "10 days ago" in seconds.
fn age(text: &str) -> Option<i64> {
    let text = text.strip_suffix(" ago")?;
    let text = text.strip_prefix("Streamed ").unwrap_or(text);
    let end = text.find(|c: char| !c.is_ascii_digit())?;
    let amount: i64 = text[..end].parse().ok()?;
    let unit = text[end..].trim();
    let length = match unit {
        unit if unit.starts_with("mo") => 2_630_000,
        unit if unit.starts_with('m') => 60,
        unit if unit.starts_with('h') => 3600,
        unit if unit.starts_with('d') => 86_400,
        unit if unit.starts_with('w') => 604_800,
        unit if unit.starts_with('y') => 31_557_600,
        _ => return None,
    };
    Some(amount * length)
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    fn named(id: &str, channel: &str) -> Video {
        Video {
            id: id.into(),
            title: id.into(),
            channel: Some(channel.into()),
            channel_id: None,
            duration: None,
            live: false,
            published: None,
        }
    }

    #[test]
    fn prefers_videos_from_several_lists() {
        let lists = vec![
            (
                0,
                vec![named("a", "1"), named("b", "2"), named("seen", "3")],
            ),
            (1, vec![named("b", "2"), named("c", "4")]),
        ];
        let ranked = rank(lists, &HashSet::from(["seen".to_owned()]));
        let ids: Vec<&str> = ranked.iter().map(|video| video.id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "c"]);
    }

    #[test]
    fn limits_a_single_channel() {
        let many = (0..10).map(|n| named(&n.to_string(), "same")).collect();
        assert_eq!(
            rank(vec![(0, many)], &HashSet::new()).len(),
            MAX_PER_CHANNEL
        );
    }

    #[test]
    fn reads_times() {
        assert_eq!(seconds("1:02:03"), Some(3723.0));
        assert_eq!(seconds("LIVE"), None);
        assert_eq!(age("10d ago"), Some(864_000));
        assert_eq!(age("3 months ago"), Some(3 * 2_630_000));
        assert_eq!(age("5 minutes ago"), Some(300));
        assert_eq!(age("902K"), None);
    }

    #[test]
    fn reads_related_videos() {
        let entry = |kind: &str, id: &str| {
            json!({ "lockupViewModel": {
                "contentType": kind, "contentId": id,
                "contentImage": { "thumbnailViewModel": { "overlays": [
                    { "thumbnailBottomOverlayViewModel": { "badges": [
                        { "thumbnailBadgeViewModel": { "text": "24:53" } }] } }] } },
                "metadata": { "lockupMetadataViewModel": {
                    "title": { "content": "Title" },
                    "metadata": { "contentMetadataViewModel": { "metadataRows": [
                        { "metadataParts": [{ "text": { "content": "Someone" } }] },
                        { "metadataParts": [{ "text": { "content": "902K" } },
                                            { "text": { "content": "10d ago" } }] },
                        { "badges": [] }] } } } }
            }})
        };
        let page = json!({ "results": [
            entry("LOCKUP_CONTENT_TYPE_VIDEO", "a"),
            { "itemSectionRenderer": { "contents": [entry("LOCKUP_CONTENT_TYPE_PLAYLIST", "b")] } },
        ]});
        let mut videos = Vec::new();
        collect(&page, &mut videos);
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].channel.as_deref(), Some("Someone"));
        assert_eq!(videos[0].duration, Some(1493.0));
        assert!(videos[0].published.is_some());
    }

    #[test]
    fn forgets_everything() {
        let library = Library::prepare(Connection::open_in_memory().unwrap()).unwrap();
        library.remember_video(&named("a", "1")).unwrap();
        library.remember_search("query").unwrap();
        library.store_recommendations(&[named("b", "2")]).unwrap();
        assert_eq!(library.recommendations().unwrap(), [named("b", "2")]);
        library.clear_history().unwrap();
        assert!(library.recommendations().unwrap().is_empty());
    }
}
