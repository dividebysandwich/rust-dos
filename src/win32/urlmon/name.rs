//! The name CreateURLMoniker gives a moniker: the URL it is made of, on
//! its own or relative to another moniker's. A local file's is `file://`
//! and the file's path, in which escapes are decoded, whatever form of
//! `file:` URL or path the program gave.
//!
//! The rules are those that `fixtures/probe-url-moniker` showed on
//! Windows 98 SE, and the tests below are its lines.

/// What a name starts with when it is a file's.
pub const FILE: &str = "file://";

/// The scheme at the start of `url`, if there is one: what comes before
/// its first `:`. A single character there is a drive instead.
pub fn scheme(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let valid = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    (scheme.len() != 1 && scheme.chars().all(valid)).then_some(scheme)
}

/// Whether `url` starts with a drive: a character and `:`, or a letter
/// and `|`.
fn has_drive(url: &str) -> bool {
    let mut chars = url.chars();
    match (chars.next(), chars.next()) {
        (Some(c), Some(':')) => c != ':',
        (Some(c), Some('|')) => c.is_ascii_alphabetic(),
        _ => false,
    }
}

/// `text` with its escapes decoded. `ansi` gives the text of bytes in the
/// system's code page, which are what escapes stand for. `%` and anything
/// but two hex digits stays.
fn decode(text: &str, ansi: &dyn Fn(&[u8]) -> String) -> String {
    let mut out = String::new();
    let mut bytes = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let code = (c == '%')
            .then(|| rest.get(1..3))
            .flatten()
            .filter(|digits| digits.bytes().all(|d| d.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if let Some(code) = code {
            bytes.push(code);
            rest = &rest[3..];
            continue;
        }
        out.push_str(&ansi(&std::mem::take(&mut bytes)));
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.push_str(&ansi(&bytes));
    out
}

/// `path`, which starts at its root, with its `.` and `..` parts
/// resolved. A `..` at the root stays with `keep`, as in a URL of its
/// own, and goes without, as in one relative to another.
fn resolve_dots(path: &str, separator: char, keep: bool) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let mut given = path.split(separator).peekable();
    while let Some(part) = given.next() {
        let last = given.peek().is_none();
        match part {
            "." => {}
            // The first part is what comes before the root.
            ".." if parts.len() > 1 && parts.last() != Some(&"..") => {
                parts.pop();
            }
            ".." if !keep => {}
            _ => {
                parts.push(part);
                continue;
            }
        }
        if last {
            parts.push("");
        }
    }
    parts.join(&separator.to_string())
}

/// Where the root of a file's path is: after the drive, or after the
/// server of a path on one.
fn root(path: &str) -> usize {
    if has_drive(path) {
        return path.find([':', '|']).map_or(0, |i| i + 1);
    }
    match path.strip_prefix("\\\\") {
        Some(rest) => 2 + rest.find('\\').unwrap_or(rest.len()),
        None => 0,
    }
}

/// `path` with `.` and `..` resolved, if it goes from a root.
fn resolve_path(path: &str, keep: bool) -> String {
    let (start, rest) = path.split_at(root(path));
    match rest.starts_with('\\') {
        true => format!("{start}{}", resolve_dots(rest, '\\', keep)),
        false => path.to_string(),
    }
}

/// The path that `rest`, a `file:` URL's text after the scheme, names.
fn url_path(rest: &str) -> String {
    let path = rest.replace('/', "\\");
    let Some(path) = path.strip_prefix("\\\\") else {
        return path;
    };
    let path = match path.get(..10) {
        Some(host) if host.eq_ignore_ascii_case("localhost\\") => &path[9..],
        _ => path,
    };
    match path.strip_prefix('\\') {
        Some(local) if has_drive(local) => local.to_string(),
        _ if has_drive(path) || path.is_empty() || path.starts_with("\\\\") => path.to_string(),
        _ => format!("\\\\{path}"),
    }
}

/// The name for the file `path`, whose query goes.
fn file_name(path: &str, ansi: &dyn Fn(&[u8]) -> String) -> String {
    let path = path.split('?').next().unwrap_or("");
    format!("{FILE}{}", decode(&resolve_path(path, true), ansi))
}

/// A URL with a server, `rest` being what follows `scheme://`: the
/// server's name in lower case up to a `:`, and a `/` after it where there
/// is no path. Only HTTP's paths have their dots resolved.
fn server_url(scheme: &str, rest: &str) -> String {
    let scheme = scheme.to_ascii_lowercase();
    let known = ["http", "https", "ftp", "gopher"].contains(&scheme.as_str());
    if !known && !rest.is_empty() {
        return format!("{scheme}://{rest}");
    }
    let (server, rest) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (host, port) = server.split_at(server.find(':').unwrap_or(server.len()));
    let (path, extra) = rest.split_at(rest.find(['?', '#']).unwrap_or(rest.len()));
    let path = match path {
        "" => "/".to_string(),
        path => resolve_dots(path, '/', true),
    };
    format!(
        "{scheme}://{}{port}{path}{extra}",
        host.to_ascii_lowercase()
    )
}

/// The name for the URL `url` on its own, or None for an empty one.
pub fn absolute(url: &str, ansi: &dyn Fn(&[u8]) -> String) -> Option<String> {
    let trimmed = url.trim_matches(' ');
    if trimmed.is_empty() {
        return None;
    }
    if has_drive(trimmed) || trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        // With spaces before it, Windows leaves a path as it is.
        return Some(match url.starts_with(' ') {
            true => trimmed.to_string(),
            false => file_name(&trimmed.replace('/', "\\"), ansi),
        });
    }
    let Some(scheme) = scheme(trimmed) else {
        return Some(match trimmed.strip_prefix(['\\', '/']) {
            Some(rest) => resolve_dots(&format!("/{rest}"), '/', true),
            None => trimmed.to_string(),
        });
    };
    let rest = &trimmed[scheme.len() + 1..];
    Some(if scheme.eq_ignore_ascii_case("file") {
        file_name(&url_path(rest), ansi)
    } else if let Some(rest) = rest.strip_prefix("//") {
        server_url(scheme, rest)
    } else {
        format!("{}:{rest}", scheme.to_ascii_lowercase())
    })
}

/// The name for `url` relative to the moniker named `base`. An empty one
/// names the base's directory.
pub fn relative(base: &str, url: &str, ansi: &dyn Fn(&[u8]) -> String) -> Option<String> {
    let url = url.trim_matches(' ');
    if has_drive(url) || url.starts_with("\\\\") || scheme(url).is_some() {
        return absolute(url, ansi);
    }
    if let Some(path) = base.strip_prefix(FILE) {
        return Some(match url.starts_with("//") {
            true => file_name(&url.replace('/', "\\"), ansi),
            false => on_file(path, url, ansi),
        });
    }
    let Some(scheme) = scheme(base) else {
        return absolute(url, ansi);
    };
    match base[scheme.len() + 1..].strip_prefix("//") {
        Some(rest) => Some(on_server(scheme, rest, url)),
        None => Some(format!("{base}{url}")),
    }
}

/// The name for `url` relative to the file `base`. What it has from a `#`
/// or a `?` on goes.
fn on_file(base: &str, url: &str, ansi: &dyn Fn(&[u8]) -> String) -> String {
    let path = url[..url.find(['#', '?']).unwrap_or(url.len())].replace('/', "\\");
    if path.is_empty() && !url.is_empty() {
        return format!("{FILE}{base}");
    }
    let path = decode(&path, ansi);
    if path.starts_with('\\') {
        let start = &base[..root(base)];
        return format!("{FILE}{}", resolve_path(&format!("{start}{path}"), false));
    }
    if url.is_empty()
        && let Some(directory) = base.strip_suffix('\\')
    {
        return format!("{FILE}{directory}");
    }
    let directory = match base.rfind('\\') {
        Some(i) => base[..=i].to_string(),
        None => format!("{base}\\"),
    };
    format!(
        "{FILE}{}",
        resolve_path(&format!("{directory}{path}"), false)
    )
}

/// The name for `url` relative to the one of `scheme` whose text after
/// `//` is `base`.
fn on_server(scheme: &str, base: &str, url: &str) -> String {
    if let Some(rest) = url.strip_prefix("//") {
        return server_url(scheme, rest);
    }
    let fragment = base.find('#').unwrap_or(base.len());
    let query = base.find(['?', '#']).unwrap_or(base.len());
    match url.chars().next() {
        // Windows drops the `#` when it takes another's place.
        Some('#') if fragment < base.len() => {
            return format!("{scheme}://{}{}", &base[..fragment], &url[1..]);
        }
        Some('#') => return format!("{scheme}://{base}{url}"),
        Some('?') => return format!("{scheme}://{}{url}", &base[..query]),
        _ => {}
    }
    let (server, path) = base[..query].split_at(base[..query].find('/').unwrap_or(query));
    let (given, extra) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
    let given = given.replace('\\', "/");
    let path = match given.starts_with('/') {
        true => given,
        false => format!("{}/{given}", &path[..path.rfind('/').unwrap_or(0)]),
    };
    format!(
        "{scheme}://{server}{}{extra}",
        resolve_dots(&path, '/', false)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latin(bytes: &[u8]) -> String {
        crate::dosstr::from_bytes(bytes)
    }

    /// A moniker's name has to be the one Windows makes: a program shows it,
    /// compares it or opens the file it names. The lines are those of
    /// `fixtures/probe-url-moniker/results-win98se-86box.txt`.
    #[test]
    fn names_are_those_of_windows_98() {
        let log = include_str!("../../../fixtures/probe-url-moniker/results-win98se-86box.txt");
        let mut lines = 0;
        for line in log.lines() {
            let line = line.trim_end_matches('\r');
            let Some(given) = line.strip_prefix("  \"") else {
                continue;
            };
            let Some((given, result)) = given.split_once(": 00000000: 00000000 \"") else {
                continue;
            };
            let (url, base) = given.split_once('"').unwrap();
            let base = base.strip_prefix(" on ");
            let name = match base {
                Some(base) => relative(&absolute(base, &latin).unwrap(), url, &latin),
                None => absolute(url, &latin),
            };
            assert_eq!(name.as_deref(), result.strip_suffix('"'), "{line}");
            lines += 1;
        }
        assert_eq!(lines, 152, "the log's lines with a name");
        assert_eq!(absolute("", &latin), None);
        assert_eq!(absolute("  ", &latin), None);
    }
}
