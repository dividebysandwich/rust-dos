//! The MIME type a binding gives for a local file: by the file's
//! extension, or else by its first bytes, as Windows 98 SE's URLMON finds
//! it (`fixtures/probe-url-moniker`, whose lines are the tests below).

/// The bytes looked at, of which the last one doesn't count.
pub const SAMPLE: usize = 256;

pub const TEXT: &str = "text/plain";
const BINARY: &str = "application/octet-stream";

/// The types of the extensions that Windows 98 SE's registry has one for.
/// The built-in registry has hardly any, and a program sees a key that is
/// there, so they are kept here.
const TYPES: [(&str, &str); 98] = [
    ("323", "text/h323"),
    ("ai", "application/postscript"),
    ("aif", "audio/aiff"),
    ("aifc", "audio/aiff"),
    ("aiff", "audio/aiff"),
    ("asf", "video/x-ms-asf"),
    ("asx", "video/x-ms-asf"),
    ("au", "audio/basic"),
    ("avi", "video/avi"),
    ("bmp", "image/bmp"),
    ("cat", "application/vnd.ms-pki.seccat"),
    ("cdf", "application/x-cdf"),
    ("cer", "application/pkix-cert"),
    ("crl", "application/pkix-crl"),
    ("crt", "application/pkix-cert"),
    ("css", "text/css"),
    ("dcr", "application/x-director"),
    ("der", "application/pkix-cert"),
    ("dib", "image/bmp"),
    ("dir", "application/x-director"),
    ("dll", "application/x-msdownload"),
    ("dxr", "application/x-director"),
    ("eml", "message/rfc822"),
    ("eps", "application/postscript"),
    ("exe", "application/x-msdownload"),
    ("fif", "application/fractals"),
    ("gif", "image/gif"),
    ("gz", "application/x-gzip"),
    ("hqx", "application/mac-binhex40"),
    ("hta", "application/hta"),
    ("htc", "text/x-component"),
    ("htm", "text/html"),
    ("html", "text/html"),
    ("htt", "text/webviewhtml"),
    ("ico", "image/x-icon"),
    ("iii", "application/x-iphone"),
    ("ins", "application/x-internet-signup"),
    ("isp", "application/x-internet-signup"),
    ("ivf", "video/x-ivf"),
    ("jfif", "image/pjpeg"),
    ("jpe", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("latex", "application/x-latex"),
    ("lsf", "video/x-la-asf"),
    ("lsx", "video/x-la-asf"),
    ("m1v", "video/mpeg"),
    ("m3u", "audio/x-mpegurl"),
    ("man", "application/x-troff-man"),
    ("mht", "message/rfc822"),
    ("mhtml", "message/rfc822"),
    ("mid", "audio/mid"),
    ("midi", "audio/mid"),
    ("mov", "video/quicktime"),
    ("mp2", "video/mpeg"),
    ("mp3", "audio/mpeg"),
    ("mpa", "video/mpeg"),
    ("mpe", "video/mpeg"),
    ("mpeg", "video/mpeg"),
    ("mpg", "video/mpeg"),
    ("mpv2", "video/mpeg"),
    ("nws", "message/rfc822"),
    ("p10", "application/pkcs10"),
    ("p12", "application/x-pkcs12"),
    ("p7b", "application/x-pkcs7-certificates"),
    ("p7c", "application/pkcs7-mime"),
    ("p7m", "application/pkcs7-mime"),
    ("p7r", "application/x-pkcs7-certreqresp"),
    ("p7s", "application/pkcs7-signature"),
    ("pfx", "application/x-pkcs12"),
    ("pko", "application/vnd.ms-pki.pko"),
    ("png", "image/png"),
    ("prf", "application/pics-rules"),
    ("ps", "application/postscript"),
    ("qt", "video/quicktime"),
    ("rmi", "audio/mid"),
    ("sct", "text/scriptlet"),
    ("sit", "application/x-stuffit"),
    ("snd", "audio/basic"),
    ("spc", "application/x-pkcs7-certificates"),
    ("spl", "application/futuresplash"),
    ("sst", "application/vnd.ms-pki.certstore"),
    ("stl", "application/vnd.ms-pki.stl"),
    ("swf", "application/x-shockwave-flash"),
    ("tar", "application/x-tar"),
    ("tgz", "application/x-compressed"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("txt", TEXT),
    ("uls", "text/iuls"),
    ("vcf", "text/x-vcard"),
    ("wav", "audio/wav"),
    ("wsc", "text/scriptlet"),
    ("xbm", "image/x-xbitmap"),
    ("xml", "text/xml"),
    ("xsl", "text/xml"),
    ("z", "application/x-compress"),
    ("zip", "application/x-zip-compressed"),
];

/// Extensions that Windows 98 SE's registry has a key for, without a type.
const UNTYPED: [&str; 91] = [
    "386", "ani", "art", "asa", "asp", "awd", "bat", "cab", "cda", "cdr", "cdx", "cgm", "chm",
    "cnf", "com", "cpl", "cur", "dcx", "desklink", "dfx", "doc", "dot", "drv", "drw", "dsn", "dun",
    "emf", "fnd", "fon", "fpx", "grp", "hlp", "icc", "icm", "idf", "inf", "ini", "its", "job",
    "jod", "js", "lnk", "mapimail", "mic", "mix", "mpp", "mydocs", "nmw", "nsc", "obd", "obt",
    "pbk", "pbr", "pcd", "pct", "pcx", "pif", "pot", "ppt", "que", "rat", "reg", "rtf", "sam",
    "scf", "scp", "scr", "shb", "shs", "shw", "sys", "tga", "ttf", "udl", "url", "vbs", "vxd",
    "wab", "wb2", "wht", "wif", "wk4", "wlg", "wmf", "wpd", "wpg", "wri", "wsh", "xif", "xls",
    "xlt",
];

/// What Windows 98 SE's registry says of `extension`: its type, or that it
/// has a key without one.
pub fn of_extension(extension: &str) -> Option<Option<&'static str>> {
    let same = |known: &str| known.eq_ignore_ascii_case(extension);
    TYPES
        .iter()
        .find(|(known, _)| same(known))
        .map(|&(_, mime)| Some(mime))
        .or_else(|| UNTYPED.iter().any(|u| same(u)).then_some(None))
}

/// The tags that make a text HTML, wherever they are in it.
const HTML: [&str; 10] = [
    "<html",
    "<head",
    "<title",
    "<body",
    "<script",
    "<table",
    "<a href",
    "<img",
    "<pre",
    "<plaintext",
];

/// The type of the first tag in `bytes` that says what the text is.
fn by_tag(bytes: &[u8]) -> Option<&'static str> {
    let text = bytes.to_ascii_lowercase();
    (0..text.len()).filter(|&i| text[i] == b'<').find_map(|i| {
        let rest = &text[i..];
        if HTML.iter().any(|tag| rest.starts_with(tag.as_bytes())) {
            Some("text/html")
        } else if rest.starts_with(b"<channel") {
            Some("application/x-cdf")
        } else if rest.starts_with(b"<?xml") && rest.get(5).is_some_and(u8::is_ascii_whitespace) {
            Some("text/xml")
        } else {
            None
        }
    })
}

/// The type that the first bytes of a file's format give.
fn by_magic(bytes: &[u8]) -> Option<&'static str> {
    const STARTS: [(&[u8], &str); 19] = [
        (b"{\\rtf", "text/richtext"),
        (b"%!", "application/postscript"),
        (b"%PDF", "application/pdf"),
        (b"begin ", "application/base64"),
        (
            b"(This file must be converted with BinHex",
            "application/macbinhex40",
        ),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"\xFF\xD8", "image/pjpeg"),
        (b"\x89PNG\r\n\x1A\n", "image/x-png"),
        (b"MM\0*", "image/tiff"),
        (b"\xD7\xCD\xC6\x9A", "image/x-wmf"),
        (b".snd", "audio/basic"),
        (b"\0\0\x01\xB3", "video/mpeg"),
        (b"\0\0\x01\xBA", "video/mpeg"),
        (b"PK\x03\x04", "application/x-zip-compressed"),
        (b"\x1F\x8B", "application/x-gzip-compressed"),
        (b"\x1F\x9D", "application/x-compressed"),
        (b"\xCA\xFE\xBA\xBE", "application/java"),
        (b"MZ", "application/x-msdownload"),
    ];
    if let Some((_, mime)) = STARTS.iter().find(|(start, _)| bytes.starts_with(start)) {
        return Some(mime);
    }
    match (bytes.get(..4)?, bytes.get(8..12)?) {
        (b"RIFF", b"WAVE") => Some("audio/wav"),
        (b"RIFF", b"AVI ") => Some("video/avi"),
        (b"FORM", b"AIFF" | b"AIFC") => Some("audio/x-aiff"),
        // A bitmap's two reserved fields are 0, and its header is whole.
        _ if bytes.starts_with(b"BM") && bytes.len() >= 14 && bytes[6..10] == [0; 4] => {
            Some("image/bmp")
        }
        _ => None,
    }
}

/// Whether the bytes are a text's: control characters are at most one to
/// 16 characters of text. Those past 7Fh are neither.
fn is_text(bytes: &[u8]) -> bool {
    let bytes = &bytes[..bytes.len().saturating_sub(1)];
    let space = |b: u8| matches!(b, b'\t' | b'\n' | 0x0C | b'\r');
    let control = bytes.iter().filter(|&&b| b < b' ' && !space(b)).count();
    let text = bytes
        .iter()
        .filter(|&&b| space(b) || (b' '..0x80).contains(&b))
        .count();
    control * 16 <= text
}

/// The type of a file whose extension has none: by its first bytes,
/// `SAMPLE` of them at most. `known` says that the registry has a key for
/// the extension. None for an empty file.
pub fn of_bytes(bytes: &[u8], known: bool) -> Option<&'static str> {
    let bytes = &bytes[..bytes.len().min(SAMPLE)];
    let counted = &bytes[..bytes.len().min(SAMPLE - 1)];
    if let Some(mime) = by_tag(counted).or_else(|| by_magic(bytes)) {
        return Some(mime);
    }
    match bytes {
        [] => None,
        _ if known || !is_text(bytes) => Some(BINARY),
        _ => Some(TEXT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The type a binding gives has to be Windows' for the same file, as
    /// programs choose what to do with it by that. The lines are those of
    /// `fixtures/probe-url-moniker/results-win98se-86box.txt`: the name,
    /// the first bytes and what follows them in a file of 400 bytes.
    #[test]
    fn types_are_those_of_windows_98() {
        let log = include_str!("../../../fixtures/probe-url-moniker/results-win98se-86box.txt");
        let mut lines = 0;
        for line in log.lines().filter(|l| l.starts_with("  mime")) {
            let (given, mime) = line.trim_end_matches('\r').rsplit_once(": ").unwrap();
            let (name, given) = given.trim_start().split_once(' ').unwrap_or((given, ""));
            let (at, given) = match given.split_once(" in: ") {
                Some((at, given)) => (at.parse().unwrap(), given),
                None => (0, given),
            };
            let mut bytes = vec![b'x'; at];
            bytes.extend(
                given
                    .split(' ')
                    .map_while(|hex| u8::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 2)),
            );
            for size in bytes.len()..400 {
                match given {
                    _ if given.ends_with("then text") => bytes.push(b"some text\n"[size % 10]),
                    _ if given.ends_with("then bytes") => bytes.push((size * 37) as u8),
                    _ => {}
                }
            }
            let extension = name.rsplit_once('.').map(|(_, e)| e);
            // The two the probe registers.
            let found = match extension {
                Some("qq1") => Some(None),
                Some("qq2" | "QQ2") => Some(Some("probe/made-up")),
                extension => extension.and_then(of_extension),
            };
            let type_ = match found {
                Some(Some(mime)) => Some(mime),
                found => of_bytes(&bytes, found.is_some()),
            };
            assert_eq!(type_, Some(mime), "{line}");
            lines += 1;
        }
        assert_eq!(lines, 244, "the log's lines with a type");
        assert_eq!(of_bytes(&[], false), None);
    }

    /// A text with the extension of something else: the extension counts,
    /// if the registry has it. The lines are those of
    /// `fixtures/probe-url-moniker/results2-win98se-86box.txt`.
    #[test]
    fn a_text_has_the_type_of_its_extension() {
        let log = include_str!("../../../fixtures/probe-url-moniker/results2-win98se-86box.txt");
        let mut lines = 0;
        for line in log
            .lines()
            .skip_while(|l| !l.starts_with("A text in a file"))
        {
            let Some((extension, mime)) = line.strip_prefix("  .").and_then(|l| l.split_once(": "))
            else {
                match lines {
                    0 => continue,
                    _ => break,
                }
            };
            let type_ = match of_extension(extension) {
                Some(Some(mime)) => Some(mime),
                found => of_bytes(&b"some text\n".repeat(30), found.is_some()),
            };
            assert_eq!(type_, Some(mime.trim_end()), "{line}");
            lines += 1;
        }
        assert_eq!(lines, 17, "the log's lines with an extension");
    }
}
