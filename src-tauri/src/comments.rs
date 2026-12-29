//! Reads the comments of a video, one page at a time and only when asked to.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::{feed, recommend};

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    id: String,
    author: String,
    /// Whether it was written by the channel of the video.
    creator: bool,
    text: String,
    /// Such as "7 years ago (edited)". There is no exact date.
    age: String,
    /// Shortened, such as "112K". Empty if there are none.
    likes: String,
    /// Such as "806". Empty if there are none.
    reply_count: String,
    /// Loads the replies.
    replies: Option<String>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Page {
    comments: Vec<Comment>,
    /// Loads the next page. Missing on the last one.
    next: Option<String>,
    /// How many comments the video has. Only the first page knows it.
    total: Option<String>,
}

/// The first comments of a video. The page is empty if comments are turned off.
pub fn first(video_id: &str) -> Result<Page, String> {
    let page = request("videoId", video_id)?;
    match find_start(&page).ok_or_else(unreadable)? {
        Some(start) => more(start),
        None => Ok(Page::default()),
    }
}

/// The page or the replies that a token of an earlier page stands for.
pub fn more(token: &str) -> Result<Page, String> {
    parse(&request("continuation", token)?).ok_or_else(unreadable)
}

fn request(field: &str, value: &str) -> Result<Value, String> {
    recommend::next(&feed::agent(), field, value)
        .ok_or_else(|| "The comments could not be loaded. Check your connection.".into())
}

fn unreadable() -> String {
    "The comments could not be read. A newer version of Chompy may fix this.".into()
}

/// The token of the first comments, or an inner `None` if comments are turned off.
/// The outer `None` means that the page looks different than expected.
fn find_start(page: &Value) -> Option<Option<&str>> {
    let results = &page["contents"]["twoColumnWatchNextResults"]["results"]["results"];
    let sections = results["contents"].as_array()?.iter();
    let section = sections
        .map(|entry| &entry["itemSectionRenderer"])
        .find(|section| section["sectionIdentifier"] == "comment-item-section");
    Some(section.and_then(|section| token(&section["contents"][0])))
}

fn token(item: &Value) -> Option<&str> {
    let item = &item["continuationItemRenderer"];
    // Lists of comments continue on their own, lists of replies with a button.
    [
        &item["continuationEndpoint"],
        &item["button"]["buttonRenderer"]["command"],
    ]
    .into_iter()
    .find_map(|command| command["continuationCommand"]["token"].as_str())
}

/// The list only holds keys. The comments themselves are stored next to it.
fn parse(answer: &Value) -> Option<Page> {
    let stored = answer["frameworkUpdates"]["entityBatchUpdate"]["mutations"].as_array();
    let stored: HashMap<&str, &Value> = stored
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let comment = entry["payload"].get("commentEntityPayload")?;
            Some((entry["entityKey"].as_str()?, comment))
        })
        .collect();

    let lists = answer["onResponseReceivedEndpoints"].as_array()?.iter();
    let items = lists
        .filter_map(|list| {
            let list = list
                .get("reloadContinuationItemsCommand")
                .or_else(|| list.get("appendContinuationItemsAction"))?;
            list["continuationItems"].as_array()
        })
        .flatten();

    let mut page = Page::default();
    let mut unreadable = false;
    for item in items {
        let thread = &item["commentThreadRenderer"];
        let view = if thread.is_object() {
            &thread["commentViewModel"]["commentViewModel"]
        } else {
            &item["commentViewModel"]
        };
        if view.is_object() {
            let entry = view["commentKey"].as_str().and_then(|key| stored.get(key));
            let replies = &thread["replies"]["commentRepliesRenderer"]["contents"][0];
            match entry.and_then(|entry| comment(entry, token(replies))) {
                Some(comment) => page.comments.push(comment),
                None => unreadable = true,
            }
        } else if let Some(token) = token(item) {
            page.next = Some(token.to_owned());
        } else if let Some(header) = item.get("commentsHeaderRenderer") {
            page.total = header["countText"]["runs"][0]["text"]
                .as_str()
                .map(str::to_owned);
        }
    }
    // A single odd comment does not matter, but a page of them does.
    if unreadable && page.comments.is_empty() {
        return None;
    }
    Some(page)
}

fn comment(entry: &Value, replies: Option<&str>) -> Option<Comment> {
    let (properties, author) = (&entry["properties"], &entry["author"]);
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
    Some(Comment {
        id: properties["commentId"].as_str()?.to_owned(),
        author: text(&author["displayName"]),
        creator: author["isCreator"] == true,
        text: properties["content"]["content"].as_str()?.to_owned(),
        age: text(&properties["publishedTime"]),
        likes: text(&entry["toolbar"]["likeCountNotliked"]),
        reply_count: text(&entry["toolbar"]["replyCount"]),
        replies: replies.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn stored(key: &str, text: &str) -> Value {
        json!({ "entityKey": key, "payload": { "commentEntityPayload": {
            "properties": { "commentId": key, "content": { "content": text },
                            "publishedTime": "2 days ago" },
            "author": { "displayName": "@someone", "isCreator": false },
            "toolbar": { "likeCountNotliked": " ", "replyCount": "3" },
        }}})
    }

    fn continuation(token: &str) -> Value {
        json!({ "continuationItemRenderer": { "continuationEndpoint": {
            "continuationCommand": { "token": token } } } })
    }

    #[test]
    fn reads_a_page() {
        let answer = json!({
            "onResponseReceivedEndpoints": [
                { "reloadContinuationItemsCommand": { "continuationItems": [
                    { "commentsHeaderRenderer": { "countText": { "runs": [
                        { "text": "1,234" }, { "text": " Comments" }] } } }] } },
                { "reloadContinuationItemsCommand": { "continuationItems": [
                    { "commentThreadRenderer": {
                        "commentViewModel": { "commentViewModel": { "commentKey": "b" } },
                        "replies": { "commentRepliesRenderer": {
                            "contents": [continuation("replies of b")] } } } },
                    { "commentThreadRenderer": {
                        "commentViewModel": { "commentViewModel": { "commentKey": "a" } } } },
                    continuation("next page")] } },
            ],
            "frameworkUpdates": { "entityBatchUpdate": { "mutations": [
                { "entityKey": "x", "payload": { "somethingElse": {} } },
                stored("a", "Second"), stored("b", "First")] } },
        });
        let page = parse(&answer).unwrap();
        let texts: Vec<&str> = page.comments.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["First", "Second"]);
        assert_eq!(page.comments[0].replies.as_deref(), Some("replies of b"));
        assert_eq!(page.comments[0].likes, "");
        assert_eq!(page.comments[1].replies, None);
        assert_eq!(page.next.as_deref(), Some("next page"));
        assert_eq!(page.total.as_deref(), Some("1,234"));
    }

    #[test]
    fn reads_replies() {
        let button = json!({ "continuationItemRenderer": { "button": { "buttonRenderer": {
            "command": { "continuationCommand": { "token": "more replies" } } } } } });
        let answer = json!({
            "onResponseReceivedEndpoints": [{ "appendContinuationItemsAction": {
                "continuationItems": [{ "commentViewModel": { "commentKey": "a" } }, button] } }],
            "frameworkUpdates": { "entityBatchUpdate": { "mutations": [stored("a", "Reply")] } },
        });
        let page = parse(&answer).unwrap();
        assert_eq!(page.comments[0].text, "Reply");
        assert_eq!(page.next.as_deref(), Some("more replies"));
    }

    #[test]
    fn notices_changed_answers() {
        let answer = json!({ "onResponseReceivedEndpoints": [{ "appendContinuationItemsAction": {
            "continuationItems": [{ "commentViewModel": { "commentKey": "missing" } }] } }] });
        assert_eq!(parse(&answer), None);
        assert_eq!(parse(&json!({})), None);
        assert_eq!(find_start(&json!({})), None);
    }

    #[test]
    fn tells_whether_comments_are_on() {
        let page = |content: Value| {
            json!({ "contents": { "twoColumnWatchNextResults": { "results": { "results": {
                "contents": [{ "itemSectionRenderer": {
                    "sectionIdentifier": "comment-item-section", "contents": [content] } }]
            } } } } })
        };
        assert_eq!(find_start(&page(continuation("go"))), Some(Some("go")));
        assert_eq!(
            find_start(&page(json!({ "messageRenderer": {} }))),
            Some(None)
        );
    }

    #[test]
    #[ignore = "needs the internet"]
    fn loads_real_comments() {
        // Shared build servers are often refused, which must not stop a release.
        if std::env::var_os("CI").is_some() {
            return;
        }
        let page = first("jNQXAC9IVRw").unwrap();
        assert!(page.comments.len() >= 10 && page.total.is_some());
        let replies = page.comments.iter().find_map(|c| c.replies.as_deref());
        assert!(!more(replies.unwrap()).unwrap().comments.is_empty());
        let second = more(page.next.as_deref().unwrap()).unwrap();
        assert!(!second.comments.is_empty());
        assert_ne!(second.comments[0].id, page.comments[0].id);
        // A video for children, where comments are always turned off.
        assert_eq!(first("XqZsoesa55w").unwrap(), Page::default());
    }
}
