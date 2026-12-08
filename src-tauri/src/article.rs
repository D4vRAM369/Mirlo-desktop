//! Convierte el documento de FxTwitter en texto indexable y bloques de lectura.
use crate::parser::{iso_from_unix, Author, Media, MediaKind, ParseError, Post};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Serialize)]
pub struct ArticleView {
    pub title: String,
    pub blocks: Vec<ArticleBlock>,
    pub cover_url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ArticleBlock {
    Text {
        kind: String,
        spans: Vec<ArticleSpan>,
    },
    Markdown {
        text: String,
    },
    Image {
        url: String,
    },
    Divider,
}

#[derive(Debug, Serialize)]
pub struct ArticleSpan {
    pub text: String,
    pub styles: Vec<String>,
    pub href: Option<String>,
}

#[derive(Deserialize)]
struct Fx {
    tweet: Tweet,
}

#[derive(Deserialize)]
struct Tweet {
    id: String,
    article: Option<Article>,
    author: User,
    created_timestamp: Option<i64>,
}

#[derive(Deserialize)]
struct User {
    screen_name: String,
    name: String,
    avatar_url: Option<String>,
}

#[derive(Deserialize)]
struct Article {
    title: String,
    content: Option<Content>,
    cover_media: Option<Value>,
    #[serde(default)]
    media_entities: Vec<Value>,
}

#[derive(Deserialize)]
struct Content {
    blocks: Vec<Block>,
    #[serde(default, rename = "entityMap")]
    entities: Vec<Entity>,
}

#[derive(Deserialize)]
struct Block {
    text: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "entityRanges")]
    entities: Vec<EntityRange>,
    #[serde(default, rename = "inlineStyleRanges")]
    styles: Vec<StyleRange>,
}

#[derive(Deserialize)]
struct Entity {
    key: String,
    value: Value,
}

#[derive(Deserialize)]
struct EntityRange {
    key: u64,
    #[serde(default, flatten)]
    range: Range,
}

#[derive(Deserialize)]
struct StyleRange {
    style: String,
    #[serde(flatten)]
    range: Range,
}

#[derive(Default, Deserialize)]
struct Range {
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    length: usize,
}

impl Range {
    fn contains(&self, position: usize) -> bool {
        position >= self.offset && position - self.offset < self.length
    }
}

pub(crate) fn web_url(input: &str) -> Option<reqwest::Url> {
    let url = reqwest::Url::parse(input).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub fn parse_fxtwitter_article(
    json: &str,
    id: &str,
) -> Result<Option<(Post, bool, ArticleView)>, ParseError> {
    parse(
        serde_json::from_str(json).map_err(|e| ParseError::Malformed(e.to_string()))?,
        id,
    )
}

pub fn parse(fx: Value, id: &str) -> Result<Option<(Post, bool, ArticleView)>, ParseError> {
    let Fx { tweet } =
        serde_json::from_value(fx).map_err(|e| ParseError::Malformed(e.to_string()))?;
    if tweet.id != id {
        return Err(ParseError::Empty);
    }
    let Some(article) = tweet.article else {
        return Ok(None);
    };
    let title = article.title.trim().to_owned();
    let content = article.content.ok_or(ParseError::Empty)?;
    let entities: HashMap<_, _> = content
        .entities
        .into_iter()
        .filter_map(|e| Some((e.key.parse::<u64>().ok()?, e.value)))
        .collect();
    let photos: HashMap<_, _> = article
        .media_entities
        .iter()
        .filter_map(|m| Some((m["media_id"].as_str()?, photo(m)?)))
        .collect();
    let cover = article.cover_media.as_ref().and_then(photo);
    let mut partial = article.cover_media.is_some() && cover.is_none();
    let cover_url = cover.as_ref().map(|media| media.url.clone());
    let mut media: Vec<_> = cover.into_iter().collect();
    let mut blocks = Vec::new();
    let mut paragraphs = Vec::new();

    for block in content.blocks {
        if block.kind != "atomic" {
            if !block.text.trim().is_empty() {
                paragraphs.push(block.text.trim().to_owned());
                let (spans, incomplete) = format_text(&block, &entities);
                partial |= incomplete;
                blocks.push(ArticleBlock::Text {
                    kind: block.kind,
                    spans,
                });
            }
            continue;
        }
        let count = blocks.len();
        for range in block.entities {
            let Some(entity) = entities.get(&range.key) else {
                partial = true;
                continue;
            };
            let data = &entity["data"];
            match entity["type"].as_str() {
                Some("DIVIDER") => blocks.push(ArticleBlock::Divider),
                Some("MARKDOWN") => {
                    if let Some(text) = data["markdown"].as_str().filter(|s| !s.trim().is_empty()) {
                        paragraphs.push(text.trim().to_owned());
                        blocks.push(ArticleBlock::Markdown {
                            text: text.to_owned(),
                        });
                    } else {
                        partial = true;
                    }
                }
                Some("MEDIA") => {
                    if let Some(items) = data["mediaItems"]
                        .as_array()
                        .filter(|items| !items.is_empty())
                    {
                        for item in items {
                            if let Some(photo) =
                                item["mediaId"].as_str().and_then(|id| photos.get(id))
                            {
                                blocks.push(ArticleBlock::Image {
                                    url: photo.url.clone(),
                                });
                                if !media.iter().any(|m| m.url == photo.url) {
                                    media.push(photo.clone());
                                }
                            } else {
                                partial = true;
                            }
                        }
                    } else {
                        partial = true;
                    }
                }
                _ => partial = true,
            }
        }
        if blocks.len() == count {
            partial = true;
        }
    }

    let user = tweet.author;
    if title.is_empty()
        || (paragraphs.is_empty()
            && !blocks
                .iter()
                .any(|b| matches!(b, ArticleBlock::Image { .. })))
        || user.screen_name.is_empty()
        || !user
            .screen_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(ParseError::Empty);
    }
    let text = if paragraphs.is_empty() {
        title.clone()
    } else {
        format!("{title}\n\n{}", paragraphs.join("\n\n"))
    };
    let post = Post {
        id: tweet.id,
        url: format!("https://x.com/{}/status/{id}", user.screen_name),
        author: Author {
            handle: user.screen_name,
            name: user.name,
            avatar_url: user.avatar_url,
        },
        created_at: tweet.created_timestamp.map(iso_from_unix),
        text,
        text_truncated: false,
        media,
        links: vec![],
        in_reply_to: None,
        quoted: None,
    };
    Ok(Some((
        post,
        partial,
        ArticleView {
            title,
            blocks,
            cover_url,
        },
    )))
}

fn photo(media: &Value) -> Option<Media> {
    let info = &media["media_info"];
    let url = info["original_img_url"]
        .as_str()
        .filter(|url| !url.is_empty())?;
    Some(Media {
        kind: MediaKind::Photo,
        url: url.into(),
        poster_url: None,
        alt_text: info["ext_alt_text"].as_str().map(str::to_owned),
        width: info["original_img_width"]
            .as_u64()
            .and_then(|n| n.try_into().ok()),
        height: info["original_img_height"]
            .as_u64()
            .and_then(|n| n.try_into().ok()),
        duration_ms: None,
        smaller: vec![],
    })
}

fn format_text(block: &Block, entities: &HashMap<u64, Value>) -> (Vec<ArticleSpan>, bool) {
    let mut incomplete = false;
    let styles: Vec<_> = block
        .styles
        .iter()
        .map(|s| (&s.range, s.style.to_ascii_lowercase()))
        .collect();
    let links: Vec<_> = block
        .entities
        .iter()
        .filter_map(|range| {
            let href = entities
                .get(&range.key)
                .filter(|entity| {
                    entity["type"]
                        .as_str()
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("link"))
                })
                .and_then(|entity| entity["data"]["url"].as_str())
                .and_then(web_url);
            incomplete |= href.is_none();
            href.map(|href| (&range.range, href.to_string()))
        })
        .collect();
    if styles.is_empty() && links.is_empty() {
        return (
            vec![ArticleSpan {
                text: block.text.clone(),
                styles: vec![],
                href: None,
            }],
            incomplete,
        );
    }

    let mut spans: Vec<ArticleSpan> = Vec::new();
    let mut position = 0;
    for ch in block.text.chars() {
        let active: Vec<_> = styles
            .iter()
            .filter(|(range, _)| range.contains(position))
            .map(|(_, style)| style.as_str())
            .collect();
        let href = links
            .iter()
            .find(|(range, _)| range.contains(position))
            .map(|(_, href)| href.as_str());
        if let Some(span) = spans
            .last_mut()
            .filter(|span| span.styles == active && span.href.as_deref() == href)
        {
            span.text.push(ch);
        } else {
            spans.push(ArticleSpan {
                text: ch.to_string(),
                styles: active.into_iter().map(str::to_owned).collect(),
                href: href.map(str::to_owned),
            });
        }
        // Draft usa posiciones JavaScript, medidas en unidades UTF-16.
        position += ch.len_utf16();
    }
    (spans, incomplete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inline_ranges_follow_utf16_and_keep_overlapping_styles() {
        let block = serde_json::from_value(json!({
            "text": "🧪 ab c",
            "type": "header-two",
            "inlineStyleRanges": [{"style":"Bold","offset":3,"length":2},{"style":"Italic","offset":4,"length":1}],
            "entityRanges": [{"key": 0,"offset": 3,"length": 2},{"key": 1,"offset": 6,"length": 1}]
        })).unwrap();
        let entities = HashMap::from([
            (
                0,
                json!({"type":"LINK","data":{"url":"https://example.com"}}),
            ),
            (
                1,
                json!({"type":"LINK","data":{"url":"javascript:alert(1)"}}),
            ),
        ]);
        let (spans, partial) = format_text(&block, &entities);
        assert!(partial);
        assert_eq!(
            spans.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["🧪 ", "a", "b", " c"]
        );
        assert_eq!(spans[2].styles, ["bold", "italic"]);
        assert_eq!(spans[2].href.as_deref(), Some("https://example.com/"));
        assert!(spans[3].href.is_none());
    }
}
