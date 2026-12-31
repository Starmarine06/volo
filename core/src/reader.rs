//! Volo's PDF reader: a page of our own around PDF.js. The document travels to it as a script file,
//! which a page on disk may load where it may not fetch.

use std::io::Write;
use std::path::Path;

use serde_json::{Value, json};
use url::Url;

const PAGE: &str = include_str!("reader/reader.html");
const LIBRARY: &str = include_str!("reader/pdf.min.js");
const WORKER: &str = include_str!("reader/pdf.worker.min.js");
/// Past this a phone runs short of memory; the engine's own viewer takes over.
const LIMIT: u64 = 60 * 1024 * 1024;
const REMEMBERED: usize = 200;

fn saved(dir: &Path) -> Value {
    std::fs::read(dir.join("reading.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| json!({"night": false, "pages": {}}))
}

fn keep(dir: &Path, data: &Value) {
    let _ = std::fs::write(dir.join("reading.json"), data.to_string());
}

/// Remembers where a document was left.
pub fn remember_page(dir: &Path, document: &str, page: u32) {
    let mut data = saved(dir);
    if !data["pages"].is_object() || data["pages"].as_object().is_some_and(|p| p.len() >= REMEMBERED) {
        data["pages"] = json!({});
    }
    data["pages"][document] = json!(page);
    keep(dir, &data);
}

pub fn remember_night(dir: &Path, night: bool) {
    let mut data = saved(dir);
    data["night"] = json!(night);
    keep(dir, &data);
}

fn base64(from: &[u8], to: &mut impl Write) -> std::io::Result<()> {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for group in from.chunks(3) {
        let n = group.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        let mut four = [b'='; 4];
        for (i, out) in four.iter_mut().enumerate().take(group.len() + 1) {
            *out = SET[(n >> (18 - 6 * i) & 63) as usize];
        }
        to.write_all(&four)?;
    }
    Ok(())
}

/// Writes the reader for one tab's document and returns its address. A private tab's page number is
/// neither read nor kept.
pub fn write_reader(dir: &Path, tab: u32, document: &Path, name: &str, private: bool) -> std::io::Result<String> {
    let size = std::fs::metadata(document)?.len();
    if size > LIMIT {
        return Err(std::io::Error::other("too large for the reader"));
    }
    let folder = dir.join("reader");
    std::fs::create_dir_all(&folder)?;
    for (file, text) in [("pdf.min.js", LIBRARY), ("pdf.worker.min.js", WORKER)] {
        let path = folder.join(file);
        if std::fs::metadata(&path).map(|m| m.len()).ok() != Some(text.len() as u64) {
            std::fs::write(path, text)?;
        }
    }
    let mut data = std::io::BufWriter::new(std::fs::File::create(folder.join(format!("data-{tab}.js")))?);
    data.write_all(b"window.PDF=\"")?;
    base64(&std::fs::read(document)?, &mut data)?;
    data.write_all(b"\";")?;
    data.flush()?;

    let kept = saved(dir);
    let key = format!("{size}:{name}");
    let page = if private { 1 } else { kept["pages"][&key].as_u64().unwrap_or(1) };
    let about = json!({"name": name, "key": if private { "" } else { &key }, "page": page,
        "night": kept["night"].as_bool().unwrap_or(false), "ios": crate::IOS});
    let html = PAGE
        .replacen("/*ABOUT*/null", &about.to_string().replace('<', "\\u003c"), 1)
        .replacen("data.js", &format!("data-{tab}.js"), 1);
    let path = folder.join(format!("index-{tab}.html"));
    std::fs::write(&path, html.replacen("/*THEME*/", &crate::theme(), 1))?;
    Url::from_file_path(&path)
        .map(String::from)
        .map_err(|()| std::io::Error::other("profile folder is not an absolute path"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_reaches_the_reader_and_its_page_is_remembered() {
        let dir = std::env::temp_dir().join(format!("volo-reader-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("a.pdf");
        std::fs::write(&pdf, b"%PDF-1.7 test").unwrap();
        let url = write_reader(&dir, 3, &pdf, "a </script>.pdf", false).unwrap();
        assert!(url.ends_with("reader/index-3.html"));
        assert_eq!(std::fs::read_to_string(dir.join("reader/data-3.js")).unwrap(), "window.PDF=\"JVBERi0xLjcgdGVzdA==\";");
        let page = std::fs::read_to_string(dir.join("reader/index-3.html")).unwrap();
        assert!(page.contains("data-3.js") && !page.contains("a </script>.pdf"));
        remember_page(&dir, "13:a </script>.pdf", 4);
        write_reader(&dir, 3, &pdf, "a </script>.pdf", false).unwrap();
        assert!(std::fs::read_to_string(dir.join("reader/index-3.html")).unwrap().contains("\"page\":4"));
        write_reader(&dir, 4, &pdf, "a </script>.pdf", true).unwrap();
        assert!(std::fs::read_to_string(dir.join("reader/index-4.html")).unwrap().contains("\"page\":1"));
    }
}
