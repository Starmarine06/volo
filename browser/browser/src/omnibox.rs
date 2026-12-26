//! Decides whether typed text is an address or a search.

use url::Url;

pub const SEARCH_ENGINES: [(&str, &str); 4] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Brave", "https://search.brave.com/search?q=%s"),
];

pub fn resolve(text: &str, search_template: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let has_scheme = ["http://", "https://", "file://", "about:", "data:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    if has_scheme {
        return Url::parse(text).ok().or_else(|| search(text, search_template));
    }
    if looks_like_path(text) {
        return Url::from_file_path(text).ok().or_else(|| search(text, search_template));
    }
    if !text.contains(char::is_whitespace) {
        let host = text.split(['/', '?', '#']).next().unwrap_or_default();
        let name = host.rsplit_once(':').map_or(host, |(name, port)| {
            if port.parse::<u16>().is_ok() { name } else { host }
        });
        let local = name == "localhost" || name.parse::<std::net::Ipv4Addr>().is_ok() || name.starts_with('[');
        if local {
            return Url::parse(&format!("http://{text}")).ok();
        }
        // "example.com" is an address; "node.js?" style words with no real ending are not.
        if let Some((_, ending)) = name.rsplit_once('.')
            && ending.len() >= 2
            && ending.chars().all(|c| c.is_alphabetic())
            && !name.contains('@')
            && let Ok(url) = Url::parse(&format!("https://{text}"))
        {
            return Some(url);
        }
    }
    search(text, search_template)
}

fn looks_like_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn search(text: &str, template: &str) -> Option<Url> {
    let query: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
    Url::parse(&template.replace("%s", &query)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(text: &str) -> String {
        resolve(text, SEARCH_ENGINES[0].1).map(String::from).unwrap_or_default()
    }

    #[test]
    fn addresses() {
        assert_eq!(go("example.com"), "https://example.com/");
        assert_eq!(go("example.com:8443/a?b=1"), "https://example.com:8443/a?b=1");
        assert_eq!(go("localhost:3000"), "http://localhost:3000/");
        assert_eq!(go("127.0.0.1/x"), "http://127.0.0.1/x");
        assert_eq!(go("http://plain.test"), "http://plain.test/");
        assert_eq!(go("C:\\page.html"), "file:///C:/page.html");
    }

    #[test]
    fn searches() {
        assert_eq!(go("rust borrow checker"), "https://duckduckgo.com/?q=rust+borrow+checker");
        assert_eq!(go("cats"), "https://duckduckgo.com/?q=cats");
        assert_eq!(go("3.14"), "https://duckduckgo.com/?q=3.14");
        assert_eq!(go("what is a.b"), "https://duckduckgo.com/?q=what+is+a.b");
        assert_eq!(go("javascript:alert(1)"), "https://duckduckgo.com/?q=javascript%3Aalert%281%29");
        assert_eq!(go("  "), "");
    }
}
