//! Valida lo que pega el usuario y devuelve el ID numérico del post de X:
//! el backend nunca hace peticiones a una URL arbitraria (evita SSRF).

use crate::error::fail;
use reqwest::Url;

const HOSTS: [&str; 6] = [
    "x.com", "www.x.com", "mobile.x.com", "twitter.com", "www.twitter.com", "mobile.twitter.com",
];

pub fn status_id(input: &str) -> Result<String, String> {
    let url = Url::parse(input.trim()).map_err(|_| fail("invalid_link"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(fail("link_scheme"));
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if !HOSTS.contains(&host.as_str()) {
        return Err(fail("host_not_allowed"));
    }
    let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
    if let [author, "article", id] | [author, "article", id, ""] = segments.as_slice() {
        if *author == "i" {
            // El enlace interno identifica la entidad Article, no el post que la publica.
            return Err(fail("article_post_link_required"));
        }
        if !author.is_empty() && author.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return post_id(id);
        }
        return Err(fail("not_a_post"));
    }
    // /usuario/status/ID, /i/status/ID o /i/web/status/ID; lo que venga detrás (/photo/1) se ignora
    let id = segments
        .windows(2)
        .find(|w| w[0] == "status" || w[0] == "statuses")
        .map(|w| w[1])
        .ok_or_else(|| fail("not_a_post"))?;
    post_id(id)
}

#[derive(Debug, PartialEq)]
pub enum Link {
    /// `mirlo://save/<ID>`: guardar ese post.
    Save(String),
    /// `mirlo://hello/<código>`: el saludo del script al pulsar "Conectar con Mirlo".
    Hello(String),
}

/// Lo que manda el userscript. Cualquier web puede abrir estos enlaces, por eso no transportan
/// una URL ni opciones: solo un número, y cualquier otra forma se rechaza.
pub fn deep_link(input: &str) -> Result<Link, String> {
    if let Some(id) = input.strip_prefix("mirlo://save/") {
        return post_id(id).map(Link::Save);
    }
    // el código del saludo tiene la misma forma que un ID: hasta 20 cifras
    let code = input.strip_prefix("mirlo://hello/").ok_or_else(|| fail("invalid_link"))?;
    post_id(code).map(Link::Hello)
}

fn post_id(id: &str) -> Result<String, String> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(fail("invalid_post_id"));
    }
    Ok(id.to_string())
}

#[cfg(test)]
mod tests {
    use super::{deep_link, status_id, Link};

    #[test]
    fn deep_link_accepts_only_save_or_hello_with_digits() {
        assert_eq!(deep_link("mirlo://save/20"), Ok(Link::Save("20".into())));
        assert_eq!(deep_link("mirlo://save/2051361508181856362"), Ok(Link::Save("2051361508181856362".into())));
        assert_eq!(deep_link("mirlo://hello/18446744073709551615"), Ok(Link::Hello("18446744073709551615".into())));
        // cualquier web puede abrir mirlo://, así que aquí no se perdona nada
        for input in [
            "mirlo://save/",
            "mirlo://save/12ab",
            "mirlo://save/123456789012345678901",
            "mirlo://save/20/extra",
            "mirlo://save/20?url=https://evil.com",
            "mirlo://save/20#x",
            "mirlo://save/../20",
            "mirlo://save/%32%30",
            "mirlo://save/٢٠",
            "mirlo://save/20\n",
            "mirlo://delete/20",
            "mirlo://hello/",
            "mirlo://hello/123456789012345678901",
            "mirlo://hello/20/extra",
            "mirlo://hello/20?next=save",
            "mirlo://hello/abc",
            "mirlo://HELLO/20",
            "mirlo://save/hello/20",
            "mirlo://user@save/20",
            "https://x.com/jack/status/20",
            "--mirlo://save/20",
        ] {
            assert!(deep_link(input).is_err(), "{input}");
        }
    }

    #[test]
    fn accepts_post_urls() {
        for (input, id) in [
            ("https://x.com/jack/status/20", "20"),
            ("  https://twitter.com/NASA/status/2051361508181856362/photo/4?s=20  ", "2051361508181856362"),
            ("https://mobile.twitter.com/a/status/123", "123"),
            ("https://x.com/i/web/status/123", "123"),
            ("http://WWW.X.COM/a/status/9", "9"),
            ("https://x.com/author_1/article/2026531440414925307/?s=20", "2026531440414925307"),
        ] {
            assert_eq!(status_id(input).as_deref(), Ok(id), "{input}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        for input in [
            "https://x.com.evil.com/a/status/1",
            "https://evil.com/x.com/a/status/1",
            "https://x.com/jack",
            "https://x.com/a/status/12ab",
            "https://x.com/a/status/../../etc",
            "file:///etc/passwd",
            "https://x.com/a/status/123456789012345678901",
            "no es una url",
        ] {
            assert!(status_id(input).is_err(), "{input}");
        }
    }

    #[test]
    fn errors_are_codes_not_sentences() {
        assert_eq!(status_id("no es una url"), Err("invalid_link".into()));
        assert_eq!(status_id("file:///etc/passwd"), Err("link_scheme".into()));
        assert_eq!(status_id("https://evil.com/a/status/1"), Err("host_not_allowed".into()));
        assert_eq!(status_id("https://x.com/jack"), Err("not_a_post".into()));
        assert_eq!(status_id("https://x.com/a/status/12ab"), Err("invalid_post_id".into()));
        assert_eq!(status_id("https://x.com/i/article/2023495526877155328"), Err("article_post_link_required".into()));
        assert_eq!(status_id("https://x.com/author/article/12ab"), Err("invalid_post_id".into()));
    }
}
