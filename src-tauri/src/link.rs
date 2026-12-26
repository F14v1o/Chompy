//! Validates pasted links and reduces them to the video ID.

use url::Url;

/// Extracts the video ID from a link. Only the ID is passed on, never the raw
/// input, so a link cannot smuggle options into mpv or yt-dlp.
pub fn video_id(input: &str) -> Result<String, &'static str> {
    const UNKNOWN: &str = "This link does not lead to a video.";

    let input = input.trim();
    let url = Url::parse(input)
        .or_else(|_| Url::parse(&format!("https://{input}")))
        .map_err(|_| UNKNOWN)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(UNKNOWN);
    }

    let host = url.host_str().unwrap_or_default();
    let mut path = url.path_segments().ok_or(UNKNOWN)?;
    let first = path.next().unwrap_or_default();

    let id = match host {
        "youtu.be" => first.to_owned(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => match first {
            "shorts" => return Err("HaiRohr does not play Shorts."),
            "watch" => url
                .query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, value)| value.into_owned())
                .unwrap_or_default(),
            "live" | "embed" => path.next().unwrap_or_default().to_owned(),
            _ => return Err(UNKNOWN),
        },
        _ => return Err(UNKNOWN),
    };

    if is_video_id(&id) {
        Ok(id)
    } else {
        Err(UNKNOWN)
    }
}

pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && has_id_characters(id)
}

pub fn is_channel_id(id: &str) -> bool {
    id.len() == 24 && id.starts_with("UC") && has_id_characters(id)
}

fn has_id_characters(id: &str) -> bool {
    id.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::video_id;

    #[test]
    fn accepts_common_links() {
        for link in [
            "https://www.youtube.com/watch?v=abc_DEF-123",
            "https://www.youtube.com/watch?list=PL1&v=abc_DEF-123&t=42s",
            "https://m.youtube.com/watch?v=abc_DEF-123",
            "https://youtu.be/abc_DEF-123?si=xyz",
            "youtu.be/abc_DEF-123",
            "https://www.youtube.com/live/abc_DEF-123",
            "  https://www.youtube.com/embed/abc_DEF-123  ",
        ] {
            assert_eq!(video_id(link).as_deref(), Ok("abc_DEF-123"), "{link}");
        }
    }

    #[test]
    fn checks_channel_ids() {
        assert!(super::is_channel_id("UCsXVk37bltHxD1rDPwtNM8Q"));
        assert!(!super::is_channel_id("UCsXVk37bltHxD1rDPwtN/.."));
        assert!(!super::is_channel_id("@channel"));
    }

    #[test]
    fn rejects_shorts() {
        assert!(video_id("https://www.youtube.com/shorts/abc_DEF-123")
            .unwrap_err()
            .contains("Shorts"));
    }

    #[test]
    fn rejects_everything_else() {
        for link in [
            "",
            "hello",
            "--script=evil.lua",
            "file:///etc/passwd",
            "https://example.com/watch?v=abc_DEF-123",
            "https://youtube.com.example.com/watch?v=abc_DEF-123",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=abc%20DEF123",
            "https://www.youtube.com/@channel",
        ] {
            assert!(video_id(link).is_err(), "{link}");
        }
    }
}
