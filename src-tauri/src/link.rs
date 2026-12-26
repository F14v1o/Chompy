//! Prüft eingegebene Links und reduziert sie auf die Video-ID.

use url::Url;

/// Liest die Video-ID aus einem Link. Nur die ID wird weitergereicht, nie die
/// Eingabe selbst: So kann ein Link keine Optionen in mpv oder yt-dlp einschleusen.
pub fn video_id(input: &str) -> Result<String, &'static str> {
    const UNKNOWN: &str = "Dieser Link führt zu keinem Video.";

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
            "shorts" => return Err("Shorts spielt HaiRohr nicht ab."),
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

    let valid = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valid {
        Ok(id)
    } else {
        Err(UNKNOWN)
    }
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
    fn rejects_shorts() {
        assert!(video_id("https://www.youtube.com/shorts/abc_DEF-123")
            .unwrap_err()
            .contains("Shorts"));
    }

    #[test]
    fn rejects_everything_else() {
        for link in [
            "",
            "hallo",
            "--script=evil.lua",
            "file:///etc/passwd",
            "https://example.com/watch?v=abc_DEF-123",
            "https://youtube.com.example.com/watch?v=abc_DEF-123",
            "https://www.youtube.com/watch?v=zu-kurz",
            "https://www.youtube.com/watch?v=abc%20DEF123",
            "https://www.youtube.com/@kanal",
        ] {
            assert!(video_id(link).is_err(), "{link}");
        }
    }
}
