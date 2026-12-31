//! A folder of audio files named after the tracks of a CD, as GOG's
//! releases keep a game's music (`Music\Track02.ogg`): mounted as a CD it
//! is an audio disc (`CdImage::from_track_files`).

use crate::hostfs;
use std::path::{Path, PathBuf};

/// The files a disc's tracks can be in.
const EXTENSIONS: [&str; 4] = ["ogg", "flac", "mp3", "wav"];

/// Files that aren't the disc's: those that host systems leave in folders,
/// and the list of the tracks' lengths that DxWnd's CD player writes there.
const NOT_THE_DISCS: [&str; 3] = ["desktop.ini", "thumbs.db", "tracklen.nfo"];

/// The number of the track that a file called `name` holds: TrackNN with
/// two digits and the extension of an audio file, in any case.
fn number(name: &str) -> Option<u8> {
    let (stem, extension) = name.rsplit_once('.')?;
    if !EXTENSIONS.iter().any(|e| extension.eq_ignore_ascii_case(e)) {
        return None;
    }
    let (word, digits) = stem.split_at_checked(5)?;
    let two = digits.len() == 2 && digits.bytes().all(|b| b.is_ascii_digit());
    if !two || !word.eq_ignore_ascii_case("track") {
        return None;
    }
    digits.parse().ok().filter(|&n| n > 0)
}

/// The track files of the host folder `dir`, by their numbers, if it holds
/// nothing else. None with anything else in it, with two files of one
/// number, or with none: that folder is a disc of files.
pub fn find(dir: &Path) -> Option<Vec<(u8, PathBuf)>> {
    let mut files: Vec<(u8, PathBuf)> = Vec::new();
    for entry in hostfs::read_dir(dir).ok()? {
        let name = entry.name.to_string_lossy();
        if name.starts_with('.') || NOT_THE_DISCS.iter().any(|n| name.eq_ignore_ascii_case(n)) {
            continue;
        }
        if entry.is_dir {
            return None;
        }
        files.push((number(&name)?, entry.path.clone()));
    }
    files.sort();
    let twice = files.windows(2).any(|pair| pair[0].0 == pair[1].0);
    (!files.is_empty() && !twice).then_some(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beside::Opening;
    use crate::cdrom::image::CdImage;

    fn folder(name: &str) -> PathBuf {
        let dir = crate::test_dir::path(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names_give_track_numbers() {
        assert_eq!(number("Track02.ogg"), Some(2));
        assert_eq!(number("TRACK17.WAV"), Some(17));
        let others = [
            "Track2.ogg",
            "Track002.ogg",
            "Track00.ogg",
            "Track02.txt",
            "02.wav",
            "Trac\u{fc}02.ogg",
        ];
        for other in others {
            assert_eq!(number(other), None, "{other}");
        }
    }

    /// A second of 16-bit stereo at 44.1 kHz with every sample `value`.
    fn wave(value: i16) -> Vec<u8> {
        let data = 44_100u32 * 4;
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        file.extend(44_100u32.to_le_bytes());
        file.extend(data.to_le_bytes());
        file.extend(b"\x04\0\x10\0data");
        file.extend(data.to_le_bytes());
        file.extend(value.to_le_bytes().repeat(data as usize / 2));
        file
    }

    /// A missing file must not move the files after it to other numbers:
    /// a game would play another track's music.
    #[test]
    fn each_file_keeps_its_number_and_gaps_are_silent() {
        let dir = folder("track_files");
        for (name, value) in [("Track02.wav", 200), ("track04.WAV", 400)] {
            std::fs::write(dir.join(name), wave(value)).unwrap();
        }
        let files = find(&dir).unwrap();
        let _opening = Opening::as_player();
        let image = CdImage::from_track_files(&dir, &files).unwrap();
        let tracks: Vec<_> = image
            .tracks()
            .iter()
            .map(|t| (t.number, t.is_audio(), t.end - t.start))
            .collect();
        let wanted = [(1, true, 300), (2, true, 75), (3, true, 300), (4, true, 75)];
        assert_eq!(tracks, wanted);
        for (index, value) in [(0, 0), (1, 200), (2, 0), (3, 400)] {
            let mut samples = Vec::new();
            image
                .read_audio(image.tracks()[index].start, &mut samples)
                .unwrap();
            assert!(samples.iter().all(|&s| s == (value, value)), "{index}");
        }
    }

    /// A track file can be a link out of the folder: a batch file's mount
    /// must not open what the machine wasn't given.
    #[test]
    fn a_track_the_machine_was_not_given_is_not_opened() {
        let dir = folder("track_files_outside");
        std::fs::write(dir.join("Track02.wav"), wave(200)).unwrap();
        let files = find(&dir).unwrap();
        let guard = crate::host_guard::HostGuard::default();
        let _opening = Opening::of_given(&guard);
        assert!(CdImage::from_track_files(&dir, &files).is_err());
        guard.give(&dir, crate::host_guard::Access::Read);
        assert!(CdImage::from_track_files(&dir, &files).is_ok());
    }

    #[test]
    fn a_folder_with_another_file_is_no_audio_disc() {
        let dir = folder("track_files_and_more");
        std::fs::write(dir.join("Track02.ogg"), b"").unwrap();
        std::fs::write(dir.join("tracklen.nfo"), b"").unwrap();
        assert_eq!(find(&dir).unwrap().len(), 1);
        std::fs::write(dir.join("SETUP.EXE"), b"").unwrap();
        assert!(find(&dir).is_none());
    }
}
