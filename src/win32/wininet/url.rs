//! WININET's URL functions as Windows 98 SE's (5.00.2614.3500) does
//! them: InternetCanonicalizeUrlA's text and InternetCrackUrlA's parts.
//! MFC's CInternetSession::OpenURL parses each URL with both
//! (AfxParseURL), file paths included, which come back as `file:` URLs:
//! Cyberswine's player opens `D:\CSWINECD\EPISODE1.TXT` that way (#3743).
//! The rules are what the probe `fixtures/probe-wininet-offline`
//! (`urlprb.c`) showed for its URLs, and the tests below are its lines.

/// InternetCanonicalizeUrlA's flags (ICU_*).
pub const NO_ENCODE: u32 = 0x2000_0000;
pub const DECODE: u32 = 0x1000_0000;
pub const NO_META: u32 = 0x0800_0000;
pub const ENCODE_SPACES_ONLY: u32 = 0x0400_0000;
pub const ENCODE_PERCENT: u32 = 0x0000_1000;
/// InternetCrackUrlA's: ICU_ESCAPE turns escape sequences into the
/// characters they stand for, as ICU_DECODE does.
pub const ESCAPE: u32 = 0x8000_0000;

/// The schemes InternetCrackUrlA numbers (INTERNET_SCHEME_*), with the
/// port each one's server has unless the URL gives another.
const SCHEMES: [(&[u8], i32, u16); 10] = [
    (b"ftp", 1, 21),
    (b"gopher", 2, 70),
    (b"http", 3, 80),
    (b"https", 4, 443),
    (b"file", 5, 0),
    (b"news", 6, 0),
    (b"mailto", 7, 0),
    (b"socks", 8, 0),
    (b"javascript", 9, 0),
    (b"vbscript", 10, 0),
];
/// INTERNET_SCHEME_UNKNOWN.
pub const UNKNOWN: i32 = -1;

/// The schemes whose URLs name a server after `//`.
fn has_server(scheme: &[u8]) -> bool {
    [&b"http"[..], b"https", b"ftp", b"gopher"]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(scheme))
}

/// The number and default port of `scheme`.
fn scheme_number(scheme: &[u8]) -> (i32, u16) {
    SCHEMES
        .iter()
        .find(|(name, _, _)| name.eq_ignore_ascii_case(scheme))
        .map_or((UNKNOWN, 0), |&(_, n, port)| (n, port))
}

/// The scheme at the start of `url`, before its `:`, if it has one: a
/// letter, then letters, digits, `+`, `-` and `.`.
fn scheme_of(url: &[u8]) -> Option<&[u8]> {
    let end = url.iter().position(|&c| c == b':')?;
    let scheme = &url[..end];
    let valid = scheme.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || b"+-.".contains(&c));
    valid.then_some(scheme)
}

/// Whether `path` starts with a drive: a letter and `:` or `|`.
fn drive(path: &[u8]) -> bool {
    path.len() >= 2 && path[0].is_ascii_alphabetic() && (path[1] == b':' || path[1] == b'|')
}

/// The file path a `file:` URL's text after `file:` stands for: with
/// `//` and a `/` before a drive dropped, `/` turned into `\`, and a
/// server's name after `\\`.
fn file_path(rest: &[u8]) -> Vec<u8> {
    let mut rest = rest.strip_prefix(b"//").unwrap_or(rest);
    if rest.first() == Some(&b'/') && drive(&rest[1..]) {
        rest = &rest[1..];
    }
    let mut path = Vec::new();
    if !drive(rest) && !rest.starts_with(b"\\\\") {
        path.extend_from_slice(b"\\\\");
    }
    path.extend(rest.iter().map(|&c| if c == b'/' { b'\\' } else { c }));
    path
}

/// `text` with the escapes the flags ask for: spaces as `%20` (unless
/// ICU_NO_ENCODE), and `%` as `%25` with ICU_ENCODE_PERCENT. `spaces`
/// is false for the query and the fragment, whose spaces stay unless
/// the flags have ICU_ENCODE_SPACES_ONLY.
fn escape(text: &[u8], flags: u32, spaces: bool, out: &mut Vec<u8>) {
    let spaces = (spaces || flags & ENCODE_SPACES_ONLY != 0) && flags & NO_ENCODE == 0;
    for &c in text {
        match c {
            b' ' if spaces => out.extend_from_slice(b"%20"),
            b'%' if flags & ENCODE_PERCENT != 0 => out.extend_from_slice(b"%25"),
            _ => out.push(c),
        }
    }
}

/// `path` with its `.` and `..` segments taken out.
fn remove_dots(path: &[u8]) -> Vec<u8> {
    let mut segments: Vec<&[u8]> = Vec::new();
    let parts: Vec<&[u8]> = path.split(|&c| c == b'/').collect();
    let last = parts.len() - 1;
    for (i, part) in parts.into_iter().enumerate() {
        match part {
            b"." => {
                if i == last {
                    segments.push(b"");
                }
            }
            b".." => {
                if segments.len() > 1 {
                    segments.pop();
                }
                if i == last {
                    segments.push(b"");
                }
            }
            _ => segments.push(part),
        }
    }
    segments.join(&b'/')
}

/// InternetCanonicalizeUrlA's text for `url` with `flags`.
///
/// - A file path, with a drive or a server, becomes a `file:` URL, as
///   does a `file:` URL in any of its forms: `file://` and the path with
///   `\` between its parts.
/// - An HTTP, HTTPS, FTP or Gopher URL gets its scheme and user name in
///   lower case, a `/` for an empty path, the path's `.` and `..` parts
///   resolved (unless ICU_NO_META) and its spaces escaped.
/// - A URL of another scheme, or one of those without `//`, stays as it
///   is.
/// - With ICU_DECODE, a file path's or a server URL's escapes are
///   turned into characters first, and spaces escaped again.
/// - A relative URL gets a `/` for a `\` at its start, and `%5C` for the
///   other `\` (unless ICU_NO_ENCODE or ICU_ENCODE_SPACES_ONLY).
pub fn canonicalize(url: &[u8], flags: u32) -> Vec<u8> {
    let decoded;
    let url = if flags & DECODE != 0 && (drive(url) || scheme_of(url).is_some_and(has_server)) {
        decoded = unescape(url);
        &decoded[..]
    } else {
        url
    };
    let mut out = Vec::new();
    if drive(url) || url.starts_with(b"\\\\") {
        out.extend_from_slice(b"file://");
        let path: Vec<u8> = if drive(url) {
            url.iter()
                .map(|&c| if c == b'/' { b'\\' } else { c })
                .collect()
        } else {
            url.to_vec()
        };
        escape(&path, flags, true, &mut out);
        return out;
    }
    let Some(scheme) = scheme_of(url) else {
        let keep = flags & (NO_ENCODE | ENCODE_SPACES_ONLY) != 0;
        for (i, &c) in url.iter().enumerate() {
            match c {
                b'\\' if i == 0 => out.push(b'/'),
                b'\\' if !keep => out.extend_from_slice(b"%5C"),
                _ => out.push(c),
            }
        }
        return out;
    };
    let rest = &url[scheme.len() + 1..];
    if scheme.eq_ignore_ascii_case(b"file") {
        out.extend_from_slice(b"file://");
        escape(&file_path(rest), flags, true, &mut out);
        return out;
    }
    let Some(rest) = rest.strip_prefix(b"//").filter(|_| has_server(scheme)) else {
        return url.to_vec();
    };
    out.extend(scheme.iter().map(u8::to_ascii_lowercase));
    out.extend_from_slice(b"://");
    let end = rest
        .iter()
        .position(|c| b"/?#".contains(c))
        .unwrap_or(rest.len());
    let (authority, rest) = rest.split_at(end);
    match authority.iter().position(|&c| c == b'@') {
        Some(at) => {
            let (user, host) = authority.split_at(at);
            let colon = user.iter().position(|&c| c == b':').unwrap_or(user.len());
            out.extend(user[..colon].iter().map(u8::to_ascii_lowercase));
            out.extend_from_slice(&user[colon..]);
            out.extend_from_slice(host);
        }
        None => out.extend_from_slice(authority),
    }
    let query = rest
        .iter()
        .position(|c| b"?#".contains(c))
        .unwrap_or(rest.len());
    let (path, extra) = rest.split_at(query);
    let mut path = if path.is_empty() {
        b"/".to_vec()
    } else {
        path.to_vec()
    };
    if flags & NO_META == 0 {
        path = remove_dots(&path);
    }
    escape(&path, flags, true, &mut out);
    escape(extra, flags, false, &mut out);
    out
}

/// A part of a cracked URL: where it starts in the URL and how long it
/// is there, and its text, which for a `file:` URL's path is the file's
/// path (`file_path`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub at: usize,
    pub len: usize,
    pub text: Vec<u8>,
}

/// InternetCrackUrlA's parts of a URL. Each is None where the URL has
/// none.
#[derive(Debug, Default, PartialEq)]
pub struct Cracked {
    pub number: i32,
    pub port: u16,
    pub scheme: Part,
    pub host: Option<Part>,
    pub user: Option<Part>,
    pub password: Option<Part>,
    pub path: Part,
    /// The query and the fragment, after the path.
    pub extra: Option<Part>,
}

fn part(url: &[u8], at: usize, len: usize) -> Part {
    Part {
        at,
        len,
        text: url[at..at + len].to_vec(),
    }
}

/// `user:password@host:port` at `at` in `url`, `len` bytes of it.
fn authority(url: &[u8], at: usize, len: usize, cracked: &mut Cracked) {
    let text = &url[at..at + len];
    let mut host_at = at;
    if let Some(sign) = text.iter().rposition(|&c| c == b'@') {
        let user = &text[..sign];
        match user.iter().position(|&c| c == b':') {
            Some(colon) => {
                cracked.user = Some(part(url, at, colon));
                cracked.password = Some(part(url, at + colon + 1, sign - colon - 1));
            }
            None => cracked.user = Some(part(url, at, sign)),
        }
        host_at = at + sign + 1;
    }
    let host = &url[host_at..at + len];
    let host_len = match host.iter().position(|&c| c == b':') {
        Some(colon) => {
            let port = std::str::from_utf8(&host[colon + 1..])
                .ok()
                .and_then(|p| p.parse().ok());
            if let Some(port) = port {
                cracked.port = port;
            }
            colon
        }
        None => host.len(),
    };
    if host_len > 0 {
        cracked.host = Some(part(url, host_at, host_len));
    }
}

/// InternetCrackUrlA's parts of `url`, or None where it fails with
/// ERROR_INTERNET_UNRECOGNIZED_SCHEME: a URL with no scheme, or an
/// HTTP, HTTPS, FTP, Gopher or `file:` URL without `//` or with
/// nothing after it.
///
/// A file path cracks as a URL whose scheme is the drive letter. A
/// `file:` URL's path is the file's path, as `file_path` makes it, with
/// no server. A URL of another scheme with `//` has a server and a path
/// as an HTTP URL has. Without `//`, `mailto:` and `javascript:` URLs
/// have their text as the server's part (`user@host`), and other
/// schemes' as the path.
pub fn crack(url: &[u8]) -> Option<Cracked> {
    let scheme = scheme_of(url)?;
    let (number, port) = scheme_number(scheme);
    let mut cracked = Cracked {
        number,
        port,
        scheme: part(url, 0, scheme.len()),
        ..Default::default()
    };
    let start = scheme.len() + 1;
    let rest = &url[start..];
    let slashes = rest.starts_with(b"//");
    if (has_server(scheme) || number == 5) && (!slashes || rest.len() == 2) {
        return None;
    }
    if number == 5 {
        // A pointer to the path points after `file://`, at the URL's text.
        cracked.path = Part {
            at: start + 2,
            len: url.len() - start - 2,
            text: file_path(&url[start..]),
        };
        return Some(cracked);
    }
    if slashes {
        let at = start + 2;
        let len = url[at..]
            .iter()
            .position(|c| b"/?#".contains(c))
            .unwrap_or(url.len() - at);
        authority(url, at, len, &mut cracked);
        let path_at = at + len;
        let extra_at = url[path_at..]
            .iter()
            .position(|c| b"?#".contains(c))
            .map_or(url.len(), |i| path_at + i);
        cracked.path = part(url, path_at, extra_at - path_at);
        if extra_at < url.len() {
            cracked.extra = Some(part(url, extra_at, url.len() - extra_at));
        }
        return Some(cracked);
    }
    if number == 7 || number == 9 {
        authority(url, start, url.len() - start, &mut cracked);
        cracked.path = part(url, url.len(), 0);
    } else {
        cracked.path = part(url, start, url.len() - start);
    }
    Some(cracked)
}

/// `text` with its `%XX` escapes turned into the characters they stand
/// for.
pub fn unescape(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if text[i] == b'%'
            && let (Some(&a), Some(&b)) = (text.get(i + 1), text.get(i + 2))
            && let (Some(a), Some(b)) = (hex(a), hex(b))
        {
            out.push((a * 16 + b) as u8);
            i += 3;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BROWSER_MODE: u32 = 0x0200_0000;

    fn canon(url: &str, flags: u32) -> String {
        String::from_utf8(canonicalize(url.as_bytes(), flags)).unwrap()
    }

    /// Lines of the probe's log (results-win98se-86box-urls.txt).
    #[test]
    fn file_paths_become_file_urls() {
        let want = "file://D:\\CSWINECD\\EPISODE1.TXT";
        assert_eq!(canon("D:\\CSWINECD\\EPISODE1.TXT", BROWSER_MODE), want);
        assert_eq!(canon("D:/CSWINECD/EPISODE1.TXT", 0), want);
        assert_eq!(canon("file://D:\\CSWINECD\\EPISODE1.TXT", 0), want);
        assert_eq!(
            canon("d:\\a dir\\b%20c.txt", 0),
            "file://d:\\a%20dir\\b%20c.txt"
        );
        assert_eq!(
            canon("d:\\a dir\\b%20c.txt", NO_ENCODE),
            "file://d:\\a dir\\b%20c.txt"
        );
        assert_eq!(
            canon("d:\\a dir\\b%20c.txt", ENCODE_PERCENT),
            "file://d:\\a%20dir\\b%2520c.txt"
        );
        assert_eq!(canon("C:", 0), "file://C:");
        assert_eq!(canon("C:\\", 0), "file://C:\\");
        assert_eq!(
            canon("\\\\server\\share\\x.txt", 0),
            "file://\\\\server\\share\\x.txt"
        );
        for url in [
            "file:///D:/x/y.txt",
            "file://D:/x/y.txt",
            "file:D:\\x\\y.txt",
        ] {
            assert_eq!(canon(url, 0), "file://D:\\x\\y.txt", "{url}");
        }
        assert_eq!(
            canon("file://server/share/x.txt", 0),
            "file://\\\\server\\share\\x.txt"
        );
        assert_eq!(canon("FILE://C:/A/B.TXT", 0), "file://C:\\A\\B.TXT");
    }

    #[test]
    fn server_urls_are_tidied() {
        assert_eq!(canon("http://www.bde3d.com", 0), "http://www.bde3d.com/");
        let url = "http://www.bde3d.com/a b/../c.html?x=1 2#frag";
        assert_eq!(canon(url, 0), "http://www.bde3d.com/c.html?x=1 2#frag");
        assert_eq!(
            canon(url, NO_META),
            "http://www.bde3d.com/a%20b/../c.html?x=1 2#frag"
        );
        assert_eq!(
            canon(url, ENCODE_SPACES_ONLY),
            "http://www.bde3d.com/c.html?x=1%202#frag"
        );
        let url = "HTTP://User:Pw@Host.Example.COM:8080/p/./q/../r";
        assert_eq!(canon(url, 0), "http://user:Pw@Host.Example.COM:8080/p/r");
        assert_eq!(
            canon("http://host/%41%20b/c%2fd", DECODE),
            "http://host/A%20b/c/d"
        );
        assert_eq!(
            canon("d:\\a dir\\b%20c.txt", DECODE),
            "file://d:\\a%20dir\\b%20c.txt"
        );
        assert_eq!(
            canon("http://host/%41%20b/c%2fd", ENCODE_PERCENT),
            "http://host/%2541%2520b/c%252fd"
        );
        assert_eq!(canon("http://", 0), "http:///");
        assert_eq!(canon("http:x", 0), "http:x");
    }

    #[test]
    fn other_urls_stay() {
        for url in [
            "mailto:a@b.com",
            "news:comp.lang.c",
            "javascript:alert(1)",
            "about:blank",
            "res://x.dll/y",
            "relative/path.html",
            "www.bde3d.com",
            "nonsense",
            "",
        ] {
            assert_eq!(canon(url, 0), url);
        }
        assert_eq!(canon("\\x\\y.txt", 0), "/x%5Cy.txt");
        assert_eq!(canon("\\x\\y.txt", NO_ENCODE), "/x\\y.txt");
        assert_eq!(canon("\\x\\y.txt", ENCODE_SPACES_ONLY), "/x\\y.txt");
    }

    fn text(p: &Option<Part>) -> Option<&str> {
        p.as_ref().map(|p| std::str::from_utf8(&p.text).unwrap())
    }

    #[test]
    fn urls_crack_into_their_parts() {
        let c = crack(b"file://D:\\CSWINECD\\EPISODE1.TXT").unwrap();
        assert_eq!((c.number, c.port, c.host.is_none()), (5, 0, true));
        assert_eq!(c.path.text, b"D:\\CSWINECD\\EPISODE1.TXT");
        assert_eq!((c.path.at, c.path.len), (7, 24));
        let c = crack(b"file:///D:/x/y.txt").unwrap();
        assert_eq!((c.path.at, c.path.len), (7, 11));
        assert_eq!(
            crack(b"file://server/share/x.txt").unwrap().path.text,
            b"\\\\server\\share\\x.txt"
        );
        assert_eq!(
            crack(b"file:///D:/x/y.txt").unwrap().path.text,
            b"D:\\x\\y.txt"
        );
        let c = crack(b"D:\\CSWINECD\\EPISODE1.TXT").unwrap();
        assert_eq!((c.number, c.scheme.text.as_slice()), (UNKNOWN, &b"D"[..]));
        assert_eq!(
            (c.path.at, c.path.text.as_slice()),
            (2, &b"\\CSWINECD\\EPISODE1.TXT"[..])
        );
        let c = crack(b"HTTP://User:Pw@Host.Example.COM:8080/p/./q/../r").unwrap();
        assert_eq!((c.number, c.port), (3, 8080));
        assert_eq!(text(&c.user), Some("User"));
        assert_eq!(text(&c.password), Some("Pw"));
        assert_eq!(text(&c.host), Some("Host.Example.COM"));
        assert_eq!(c.path.text, b"/p/./q/../r");
        let c = crack(b"http://www.bde3d.com/a b/../c.html?x=1 2#frag").unwrap();
        assert_eq!(c.path.text, b"/a b/../c.html");
        assert_eq!(text(&c.extra), Some("?x=1 2#frag"));
        let c = crack(b"http://host/%41%20b/c%2fd").unwrap();
        assert_eq!((c.host.unwrap().at, c.path.at, c.user), (7, 11, None));
        let c = crack(b"mailto:a@b.com").unwrap();
        assert_eq!(
            (text(&c.user), text(&c.host), c.path.at),
            (Some("a"), Some("b.com"), 14)
        );
        let c = crack(b"javascript:alert(1)").unwrap();
        assert_eq!((c.number, text(&c.host)), (9, Some("alert(1)")));
        let c = crack(b"news:comp.lang.c").unwrap();
        assert_eq!((c.number, c.path.text.as_slice()), (6, &b"comp.lang.c"[..]));
        let c = crack(b"res://x.dll/y").unwrap();
        assert_eq!(
            (c.number, text(&c.host), c.path.text.as_slice()),
            (UNKNOWN, Some("x.dll"), &b"/y"[..])
        );
        let c = crack(b"about:blank").unwrap();
        assert_eq!((c.number, c.path.text.as_slice()), (UNKNOWN, &b"blank"[..]));
        for url in [
            &b"relative/path.html"[..],
            b"nonsense",
            b"http:x",
            b"http://",
            b"file:D:\\x\\y.txt",
            b"",
            b"\\\\server\\share\\x.txt",
        ] {
            assert_eq!(crack(url), None, "{}", String::from_utf8_lossy(url));
        }
        assert_eq!(unescape(b"/%41%20b/c%2fd"), b"/A b/c/d");
    }
}
