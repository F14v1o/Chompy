//! Songs for ChompyMusic: searching them, and finding similar ones.
//!
//! This needs no account. Only the search text or the ID of a song is sent.

use serde_json::{json, Value};
use ureq::Agent;

use crate::{recommend::seconds, videos::Video};

/// Limits the search to songs, so there are no videos, albums or podcasts in between.
const ONLY_SONGS: &str = "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D";
/// The only server of square pictures that the interface may contact.
const COVERS: &str = "https://yt3.googleusercontent.com/";
/// Longest address of a picture that is accepted.
const MAX_ADDRESS: usize = 400;

pub fn songs(agent: &Agent, query: &str) -> Result<Vec<Video>, String> {
    let page = ask(
        agent,
        "search",
        json!({ "query": query, "params": ONLY_SONGS }),
    )?;
    let mut entries = Vec::new();
    collect(&page["contents"], RESULT, &mut entries);
    Ok(entries.into_iter().filter_map(result).collect())
}

/// Songs that go well with another one, without that one.
pub fn similar(agent: &Agent, song: &str) -> Result<Vec<Video>, String> {
    let page = ask(
        agent,
        "next",
        json!({ "videoId": song, "playlistId": format!("RDAMVM{song}") }),
    )?;
    let mut entries = Vec::new();
    collect(&page["contents"], QUEUED, &mut entries);
    let songs = entries.into_iter().filter_map(queued);
    Ok(songs.filter(|found| found.id != song).collect())
}

fn ask(agent: &Agent, what: &str, mut request: Value) -> Result<Value, String> {
    request["context"] = json!({ "client": {
        "clientName": "WEB_REMIX", "clientVersion": "1.20261215.01.00", "hl": "en"
    }});
    let answer = agent
        .post(format!(
            "https://www.youtube.com/youtubei/v1/{what}?prettyPrint=false"
        ))
        .header("Content-Type", "application/json")
        .header("Cookie", "SOCS=CAI")
        .send(request.to_string())
        .and_then(|mut answer| answer.body_mut().read_to_string())
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&answer).map_err(|error| error.to_string())
}

const RESULT: &str = "musicResponsiveListItemRenderer";
const QUEUED: &str = "playlistPanelVideoRenderer";

/// The nesting of the lists varies, the entries themselves do not.
fn collect<'a>(value: &'a Value, kind: &str, entries: &mut Vec<&'a Value>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect(item, kind, entries)),
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == kind {
                    entries.push(field);
                } else if name != "counterpart" {
                    // A counterpart is the video of a song that is listed already.
                    collect(field, kind, entries);
                }
            }
        }
        _ => {}
    }
}

fn result(entry: &Value) -> Option<Video> {
    let column = |index: usize| {
        &entry["flexColumns"][index]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"]
    };
    let id = entry["playlistItemData"]["videoId"].as_str()?;
    let duration = column(1).as_array()?.last()?["text"].as_str();
    let pictures = &entry["thumbnail"]["musicThumbnailRenderer"]["thumbnail"];
    song(id, column(0), column(1), duration, pictures)
}

fn queued(entry: &Value) -> Option<Video> {
    let id = entry["videoId"].as_str()?;
    let duration = entry["lengthText"]["runs"][0]["text"].as_str();
    let details = &entry["longBylineText"]["runs"];
    let title = &entry["title"]["runs"];
    song(id, title, details, duration, &entry["thumbnail"])
}

/// `details` starts with the artists. Album, year or clicks follow after a dot.
fn song(
    id: &str,
    title: &Value,
    details: &Value,
    duration: Option<&str>,
    pictures: &Value,
) -> Option<Video> {
    let text = |run: &Value| run["text"].as_str().unwrap_or_default().to_owned();
    let title: String = title.as_array()?.iter().map(text).collect();
    let details = details.as_array()?;
    let artists = details.iter().take_while(|run| text(run).trim() != "•");
    let channel: String = artists.clone().map(text).collect();
    let channel_id = artists
        .filter_map(|run| run["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str())
        .find(|id| crate::link::is_channel_id(id));
    let pictures = pictures["thumbnails"].as_array().into_iter().flatten();
    let cover = pictures
        .filter_map(|picture| picture["url"].as_str())
        .find_map(cover);
    (crate::link::is_video_id(id) && !title.is_empty()).then(|| Video {
        id: id.to_owned(),
        title,
        channel: Some(channel).filter(|name| !name.is_empty()),
        channel_id: channel_id.map(str::to_owned),
        duration: duration.and_then(seconds),
        live: false,
        published: None,
        cover,
    })
}

/// The address of a square picture without its size, which the interface chooses.
/// Everything else is refused, because addresses can also come from other people.
pub fn cover(address: &str) -> Option<String> {
    let name = address.strip_prefix(COVERS)?;
    let name = name.split('=').next()?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/');
    let valid = !name.is_empty() && address.len() <= MAX_ADDRESS && name.chars().all(plain);
    valid.then(|| format!("{COVERS}{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, browse: Option<&str>) -> Value {
        json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": browse } } })
    }

    #[test]
    fn reads_search_results() {
        let artist = "UCaaaaaaaaaaaaaaaaaaaaaa";
        let column = |runs| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
        let page = json!({ "contents": [{ "musicShelfRenderer": { "contents": [
            { RESULT: {
                "playlistItemData": { "videoId": "abc_DEF-123" },
                "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                    { "url": "https://yt3.googleusercontent.com/x_Y-z=w60-h60-l90-rj" } ] } } },
                "flexColumns": [
                    column(json!([run("Song", None)])),
                    column(json!([run("One", Some(artist)), run(" & ", None), run("Two", None),
                        run(" • ", None), run("Album", Some("MPREb_x")), run(" • ", None),
                        run("3:47", None)])),
                ]
            } },
            { RESULT: { "flexColumns": [] } },
        ] } }] });
        let mut entries = Vec::new();
        collect(&page, RESULT, &mut entries);
        let songs: Vec<Video> = entries.into_iter().filter_map(result).collect();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].channel.as_deref(), Some("One & Two"));
        assert_eq!(songs[0].channel_id.as_deref(), Some(artist));
        assert_eq!(songs[0].duration, Some(227.0));
        assert_eq!(
            songs[0].cover.as_deref(),
            Some("https://yt3.googleusercontent.com/x_Y-z")
        );
    }

    #[test]
    fn reads_similar_songs_once() {
        let entry = |id: &str| {
            json!({ QUEUED: {
                "videoId": id, "title": { "runs": [{ "text": "Song" }] },
                "longBylineText": { "runs": [{ "text": "One" }, { "text": " • " }, { "text": "1999" }] },
                "lengthText": { "runs": [{ "text": "4:42" }] },
                "thumbnail": { "thumbnails": [{ "url": "https://i.ytimg.com/vi/x/hq720.jpg" }] }
            }})
        };
        let page = json!([
            entry("aaaaaaaaaaa"),
            { "playlistPanelVideoWrapperRenderer": {
                "primaryRenderer": entry("bbbbbbbbbbb"),
                "counterpart": [{ "counterpartRenderer": entry("ccccccccccc") }] } },
        ]);
        let mut entries = Vec::new();
        collect(&page, QUEUED, &mut entries);
        let songs: Vec<Video> = entries.into_iter().filter_map(queued).collect();
        let ids: Vec<&str> = songs.iter().map(|song| song.id.as_str()).collect();
        assert_eq!(ids, ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert_eq!(songs[0].duration, Some(282.0));
        assert_eq!(songs[0].cover, None);
    }

    #[test]
    fn accepts_covers_from_one_server_only() {
        assert!(cover("https://yt3.googleusercontent.com/a/b-c=w544-h544").is_some());
        assert_eq!(cover("https://example.com/a"), None);
        assert_eq!(cover("https://yt3.googleusercontent.com/a?b"), None);
        assert_eq!(cover("https://yt3.googleusercontent.com/"), None);
    }

    #[test]
    #[ignore = "needs the internet"]
    fn finds_songs() {
        let agent = crate::feed::agent();
        let found = songs(&agent, "daft punk one more time").unwrap();
        assert!(found.len() > 5 && found[0].cover.is_some() && found[0].duration.is_some());
        let similar = similar(&agent, &found[0].id).unwrap();
        assert!(similar.len() > 10);
        assert!(similar.iter().all(|song| song.channel.is_some()));
    }
}
