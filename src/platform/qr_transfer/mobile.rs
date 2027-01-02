//! Static client and its strictly allowlisted preview types.
use super::{clean, Download};
use std::path::Path;

pub(super) const CSP:&str="default-src 'none'; img-src 'self' blob: data:; media-src 'self'; frame-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'";
pub(super) const PAGE_SIZE: usize = 8;
pub(super) const TEXT_LIMIT: u64 = 256 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Format {
    pub kind: &'static str,
    pub mime: &'static str,
}
impl Format {
    pub fn of(name: &str) -> Self {
        let ext = Path::new(name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (kind, mime) = match ext.as_str() {
            "png" => ("image", "image/png"),
            "jpg" | "jpeg" => ("image", "image/jpeg"),
            "webp" => ("image", "image/webp"),
            "gif" => ("image", "image/gif"),
            "bmp" => ("image", "image/bmp"),
            "avif" => ("image", "image/avif"),
            "mp4" => ("video", "video/mp4"),
            "webm" => ("video", "video/webm"),
            "mov" => ("video", "video/quicktime"),
            "mp3" => ("audio", "audio/mpeg"),
            "wav" => ("audio", "audio/wav"),
            "ogg" => ("audio", "audio/ogg"),
            "m4a" => ("audio", "audio/mp4"),
            "flac" => ("audio", "audio/flac"),
            "pdf" => ("pdf", "application/pdf"),
            "txt" | "md" | "json" | "csv" | "log" | "toml" | "yaml" | "yml" | "ini" | "xml"
            | "rs" | "js" | "ts" | "py" | "css" => ("text", "text/plain; charset=utf-8"),
            _ => ("none", "application/octet-stream"),
        };
        Self { kind, mime }
    }
    fn category(self) -> &'static str {
        match self.kind {
            "image" => "photo",
            "audio" | "video" => self.kind,
            "text" | "pdf" => "document",
            _ => "other",
        }
    }
}
fn script_data(value: &serde_json::Value) -> String {
    value
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}
pub(super) fn page(key: &str, files: &[Download]) -> String {
    let items: Vec<_> = files
        .iter()
        .enumerate()
        .map(|(index, f)| {
            serde_json::json!({
                "index":index,"name":clean(&f.name),"size":f.file.metadata().map_or(0,|m|m.len()),
                "category":f.format.category(),"previewKind":f.format.kind
            })
        })
        .collect();
    include_str!("mobile.html")
        .replace("__TOKEN__", key)
        .replace("__PAGE_SIZE__", &PAGE_SIZE.to_string())
        .replace("__FILES__", &script_data(&items.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_are_allowlisted_and_categories_match() {
        for (exts, kind, cat) in [
            ("png JPG jpeg webp gif bmp avif", "image", "photo"),
            ("mp4 webm MOV", "video", "video"),
            ("mp3 wav ogg m4a flac", "audio", "audio"),
            ("pdf", "pdf", "document"),
            (
                "txt md json csv log toml yaml yml ini xml rs js ts py css",
                "text",
                "document",
            ),
            (
                "html svg svgz htm exe sh docx apk zip xhtml",
                "none",
                "other",
            ),
        ] {
            for ext in exts.split_whitespace() {
                let f = Format::of(&format!("Report.png.{ext}"));
                assert_eq!((f.kind, f.category()), (kind, cat));
                if kind == "text" {
                    assert_eq!(f.mime, "text/plain; charset=utf-8");
                }
            }
        }
    }
    #[test]
    fn script_data_roundtrips_without_markup() {
        let value = serde_json::json!(["</script><img>&\u{2028}\u{2029}", "\"\\"]);
        let encoded = script_data(&value);
        assert!(!encoded.contains(['<', '>', '&', '\u{2028}', '\u{2029}']));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&encoded).unwrap(),
            value
        );
    }
}
