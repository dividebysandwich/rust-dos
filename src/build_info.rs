//! Which source the program was built from: the git commit build.rs found,
//! for `--version`, the debug server's `/api/version` and the journal's
//! `started` entry.

/// The commit's full hash: HEAD at build time, or the one a source archive
/// was made from (src/source_commit.txt). None when the build had neither,
/// as in a copied tree or without git.
pub const COMMIT: Option<&str> = nonempty(env!("RUST_DOS_GIT_COMMIT"));

/// Whether a tracked file differed from HEAD at build time; None when git
/// couldn't tell: in a build from a source archive, or with `COMMIT` None.
pub const DIRTY: Option<bool> = match env!("RUST_DOS_GIT_DIRTY").as_bytes() {
    b"true" => Some(true),
    b"false" => Some(false),
    _ => None,
};

/// HEAD's hash as `git rev-parse --short` gave it (core.abbrev digits, 7
/// by default, or more if the repository needed them to make it unique),
/// or the first 7 digits in a build from a source archive; None with
/// `COMMIT`.
pub const COMMIT_SHORT: Option<&str> = nonempty(env!("RUST_DOS_GIT_COMMIT_SHORT"));

/// The commit for people: "1a2b3c4", "1a2b3c4-dirty" or "unknown".
pub const DESCRIBE: &str = env!("RUST_DOS_GIT_DESCRIBE");

/// The version with the commit, for `--version`: "1.6.0 (commit 1a2b3c4)".
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (commit ", env!("RUST_DOS_GIT_DESCRIBE"), ")");

/// `/api/version`'s and the journal's `build` object.
pub fn json() -> serde_json::Value {
    serde_json::json!({
        "commit": COMMIT,
        "commit_short": COMMIT_SHORT,
        "dirty": DIRTY,
    })
}

const fn nonempty(s: &str) -> Option<&str> {
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commit_is_a_full_hash_or_unknown() {
        match COMMIT {
            Some(c) => {
                assert!(matches!(c.len(), 40 | 64), "a SHA-1 or SHA-256 hash: {}", c);
                assert!(c.bytes().all(|b| b.is_ascii_hexdigit()));
                let short = COMMIT_SHORT.unwrap();
                assert!(!short.is_empty() && c.starts_with(short));
                let dirty = if DIRTY == Some(true) { "-dirty" } else { "" };
                assert_eq!(DESCRIBE, format!("{}{}", short, dirty));
            }
            None => {
                assert_eq!((COMMIT_SHORT, DIRTY), (None, None));
                assert_eq!(DESCRIBE, "unknown");
            }
        }
        assert_eq!(VERSION, format!("{} (commit {})", env!("CARGO_PKG_VERSION"), DESCRIBE));
        assert_eq!(json()["commit"].as_str(), COMMIT);
    }

    /// Without the attribute, or with another text in the file, a build
    /// from a source archive would say that its commit is unknown.
    #[test]
    fn a_source_archive_has_its_commit() {
        // Only git's own answer sets it, so there is a checkout.
        if DIRTY.is_none() {
            return;
        }
        // A repository made from a source archive has the archive's hash in
        // the file, and its own archives keep it. On GitHub the test goes
        // on: a hash committed to Rust-DOS's repository by mistake would
        // give all its later archives that one commit.
        let text = include_str!("source_commit.txt").trim();
        let is_hash = matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit());
        if is_hash && std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let git = |args: &[&str]| {
            let dir = env!("CARGO_MANIFEST_DIR");
            std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
        };
        // The tests can run where the checkout or git is gone.
        let Ok(head) = git(&["rev-parse", "--verify", "HEAD"]) else {
            return;
        };
        if !head.status.success() {
            return;
        }
        let head = String::from_utf8(head.stdout).unwrap();
        let archive = git(&[
            "archive",
            "--format=tar",
            head.trim(),
            "src/source_commit.txt",
        ])
        .unwrap();
        assert!(
            archive.status.success(),
            "{}",
            String::from_utf8_lossy(&archive.stderr)
        );
        // Not anywhere in the archive: its first entry is a comment that
        // has the hash too. A file's content follows its header, which is
        // 512 bytes long and begins with the name.
        let name = b"src/source_commit.txt\0";
        let header = archive
            .stdout
            .chunks(512)
            .position(|block| block.starts_with(name))
            .unwrap();
        let content = &archive.stdout[(header + 1) * 512..];
        let line = content.split(|&b| b == b'\n').next().unwrap();
        assert_eq!(
            String::from_utf8_lossy(line).trim(),
            head.trim(),
            "src/source_commit.txt has to hold $Format:%H$, with export-subst in .gitattributes"
        );
    }
}
