//! Glide's DOS overlay, GLIDE2X.OVL: the Glide 2 library as a DOS/4G DLL,
//! which games load from their folder or the PATH instead of linking
//! Glide in, such as Tomb Raider's Voodoo Rush version. Each board has
//! its own: the Voodoo Graphics driver's looks for a Voodoo Graphics on
//! the PCI bus and finds no Voodoo2, and the Voodoo2 driver's is the one a
//! Voodoo2's owner had. Either drives the emulated card of its board
//! whatever board the game was made for. They are 3dfx's and don't come
//! with rust-dos: the settings window fetches the add-on card's, once the
//! user agrees, from 3dfx's last driver for that board as the Internet
//! Archive keeps it, and it is then on Z:, which is on the PATH. In a
//! build without the `downloads` feature the user copies it into rust-dos's
//! directory.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use super::Model;

pub const FILE_NAME: &str = "GLIDE2X.OVL";

/// A board's overlay and the driver it comes out of.
#[derive(Debug, PartialEq, Eq)]
pub struct Overlay {
    /// The board it drives.
    pub model: Model,
    /// What the user is told it comes from.
    pub driver: &'static str,
    /// Where the download comes from, for the question.
    pub source: &'static str,
    /// The driver: a zip, or a self-extracting zip, with the overlay in it
    /// or in an archive in it.
    #[cfg_attr(
        not(all(feature = "downloads", not(target_arch = "wasm32"))),
        allow(dead_code)
    )]
    url: &'static str,
    /// Its name in rust-dos's configuration directory.
    kept_as: &'static str,
    sha256: &'static str,
}

/// The overlay of 3dfx's Voodoo Graphics driver 3.01.00 (Glide 2.46). The
/// download is a zip of the driver's self-extracting archive.
pub const VOODOO1: Overlay = Overlay {
    model: Model::Voodoo1,
    driver: "Voodoo Graphics driver 3.01.00",
    source: "archive.org/details/voodoo1-30100_20251011_1715",
    url: "https://archive.org/download/voodoo1-30100_20251011_1715/voodoo1-30100.zip",
    kept_as: FILE_NAME,
    sha256: "9dadbeb79ddaa23d6125e0a84a4f2aafaec74bf1c2c18a07f5847931d2d42b43",
};

/// The overlay of 3dfx's Voodoo2 driver 3.02.02 (Glide 2.56), which its
/// readme calls "DOS Glide for Voodoo2". The download is the driver's
/// self-extracting zip as 3dfx shipped it.
pub const VOODOO2: Overlay = Overlay {
    model: Model::Voodoo2,
    driver: "Voodoo2 driver 3.02.02",
    source: "archive.org/details/v2-w9x-3.02.02",
    url: "https://archive.org/download/v2-w9x-3.02.02/v2-w9x-3.02.02.exe",
    kept_as: "GLIDE2X-VOODOO2.OVL",
    sha256: "1098ddd7adb25a4f95402544a8db704298d0ec10d0981ffa07bf0e1870e383bf",
};

/// The overlays known by their hash.
#[cfg(not(test))]
const KNOWN: &[&Overlay] = &[&VOODOO1, &VOODOO2];
/// The tests' stand for 3dfx's, whose files aren't ours to keep here.
#[cfg(test)]
const KNOWN: &[&Overlay] = &[&VOODOO1, &VOODOO2, &tests::STAND1, &tests::STAND2];

/// More than an overlay has: both boards' are under 230 KB.
const BIGGEST: usize = 1 << 20;

/// The biggest archive taken, and looked into.
const LIMIT: u64 = 16 << 20;

impl Overlay {
    /// The overlay for a card of `model`. A Banshee or Voodoo3 is the
    /// display adapter, whose driver has no DOS overlay.
    pub fn of(model: Model) -> Option<&'static Overlay> {
        match model {
            Model::Voodoo1 => Some(&VOODOO1),
            Model::Voodoo2 => Some(&VOODOO2),
            Model::Banshee => None,
        }
    }

    /// The card's name, as the user is told it.
    pub fn board(&self) -> &'static str {
        match self.model {
            Model::Voodoo1 => "Voodoo Graphics",
            Model::Voodoo2 => "Voodoo2",
            Model::Banshee => "Voodoo Banshee",
        }
    }

    /// Where the overlay is kept, downloaded or copied there by the user.
    pub fn path(&self) -> Option<PathBuf> {
        #[cfg(not(test))]
        let dir = crate::config::user_dir();
        // Not the developer's own, whose files would change the tests.
        #[cfg(test)]
        let dir = Some(tests::kept_in());
        dir.map(|dir| dir.join(self.kept_as))
    }

    /// The overlay, if it is there.
    pub fn find(&self) -> Option<PathBuf> {
        self.path().filter(|p| p.is_file())
    }

    /// How the user puts it in place, in a rust-dos built without
    /// downloads.
    pub fn by_hand(&self) -> String {
        let to = match self.path() {
            Some(path) => path.display().to_string(),
            // The browser, for one, has no directory of rust-dos's.
            None => "the game's folder".to_string(),
        };
        format!("Copy {} from 3dfx's {} to {}", FILE_NAME, self.driver, to)
    }

    /// Whether the user has put it in place by hand. If not, the error
    /// says how to.
    pub fn put_in_place(&self) -> Result<(), String> {
        match self.read() {
            Some(bytes) => bytes.map(|_| ()),
            None => Err(self.by_hand()),
        }
    }

    /// The overlay's bytes, or what is wrong with the file, if one is
    /// there. Another board's isn't taken: the game's own is the one at
    /// hand to copy there, and with it the game finds no card.
    fn read(&self) -> Option<Result<Vec<u8>, String>> {
        let path = self.find()?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => return Some(Err(format!("{}: {}", path.display(), e))),
        };
        Some(match known(&bytes) {
            Some(found) if found.model != self.model => Err(format!(
                "{} is the file for the {}. {}",
                self.kept_as,
                found.board(),
                self.by_hand()
            )),
            _ => Ok(bytes),
        })
    }

    /// The overlay in `zip`, looked for in the archives in it too, by its
    /// hash.
    pub fn extract(&self, zip: &[u8]) -> Result<Vec<u8>, String> {
        self.find_in(zip, 2)
            .ok_or_else(|| format!("the download has no {} of the {}", FILE_NAME, self.driver))
    }

    fn find_in(&self, zip: &[u8], depth: u32) -> Option<Vec<u8>> {
        let mut cursor = Cursor::new(zip);
        let entries = crate::archive::zip::central_directory(&mut cursor).ok()?;
        for entry in entries.iter().filter(|e| !e.is_dir() && e.size <= LIMIT) {
            let name = entry.name().to_ascii_lowercase();
            if name.ends_with(".ovl") {
                let bytes = crate::archive::zip::read(&mut cursor, entry).ok()?;
                if crate::sc55::rom::sha256_hex(&bytes) == self.sha256 {
                    return Some(bytes);
                }
            } else if depth > 0 && (name.ends_with(".zip") || name.ends_with(".exe")) {
                let bytes = crate::archive::zip::read(&mut cursor, entry).ok()?;
                if let Some(found) = self.find_in(&bytes, depth - 1) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// Download the driver and keep its overlay at `dest`, checked against
    /// its hash and written to a temporary file first, so a failed
    /// download leaves nothing behind. It blocks: run it on a thread of
    /// its own.
    #[cfg(all(feature = "downloads", not(target_arch = "wasm32")))]
    pub fn download(&self, dest: &Path) -> Result<(), String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .user_agent(format!("rust-dos/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let zip = agent
            .get(self.url)
            .call()
            .and_then(|mut response| response.body_mut().with_config().limit(LIMIT).read_to_vec())
            .map_err(|e| format!("download failed: {}", e))?;
        let overlay = self.extract(&zip)?;
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        }
        let temp = dest.with_extension("part");
        std::fs::write(&temp, &overlay).map_err(|e| format!("{}: {}", temp.display(), e))?;
        std::fs::rename(&temp, dest).map_err(|e| format!("{}: {}", dest.display(), e))
    }

    #[cfg(not(all(feature = "downloads", not(target_arch = "wasm32"))))]
    pub fn download(&self, _dest: &Path) -> Result<(), String> {
        Err("this rust-dos is built without downloads".to_string())
    }
}

/// The overlay for the machine's 3dfx add-on card, if it has one.
fn of_card(bus: &crate::bus::Bus) -> Option<&'static Overlay> {
    bus.voodoo
        .as_ref()
        .and_then(|v| Overlay::of(v.board.model()))
}

/// Put the overlay of the machine's add-on card on Z:, if the user has it,
/// and take off one of another board, which a card swapped at the prompt
/// leaves there: a Voodoo2 with the Voodoo Graphics overlay is a machine
/// with no card, to the game.
pub fn provide(bus: &mut crate::bus::Bus) {
    let Some(overlay) = of_card(bus) else {
        place(bus, None);
        return;
    };
    let bytes = match overlay.read() {
        Some(Ok(bytes)) => Some((overlay, bytes)),
        Some(Err(e)) => {
            bus.log_string(&format!("[3DFX] {}", e));
            None
        }
        None => None,
    };
    place(bus, bytes);
}

/// Make Z:'s GLIDE2X.OVL `wanted`'s bytes, or take it off.
fn place(bus: &mut crate::bus::Bus, wanted: Option<(&Overlay, Vec<u8>)>) {
    let z = format!("Z:\\{}", FILE_NAME);
    let on_z = bus.disk.virtual_file_bytes(&z);
    if on_z == wanted.as_ref().map(|(_, bytes)| &bytes[..]) {
        return;
    }
    match wanted {
        Some((overlay, bytes)) => {
            bus.disk.add_virtual_file(FILE_NAME, bytes);
            bus.log_string(&format!(
                "[3DFX] {} for the {} is on Z:",
                FILE_NAME,
                overlay.board()
            ));
        }
        None => {
            bus.disk.remove_virtual_file(FILE_NAME);
            bus.log_string(&format!(
                "[3DFX] {} is off Z:, as there is none for the card in the machine",
                FILE_NAME
            ));
        }
    }
}

/// A program looked for `path` and didn't find it: if it is the overlay
/// and Z: hasn't it either, tell the user where to get it, or to put the
/// 3dfx card in, once for the program.
pub fn looked_for(cpu: &mut crate::cpu::Cpu, path: &str) {
    let name = path.rsplit(['\\', '/', ':']).next().unwrap_or(path);
    if !name.eq_ignore_ascii_case(FILE_NAME) {
        return;
    }
    // Copied into rust-dos's directory since the card was put in, as the
    // message below asks for: the program finds it further along the PATH.
    let on_z = format!("Z:\\{}", FILE_NAME);
    if !cpu.bus.disk.exists(&on_z) {
        provide(&mut cpu.bus);
    }
    if cpu.bus.disk.exists(&on_z) {
        return;
    }
    let psp = cpu.current_psp;
    if cpu.bus.glide.lacked.replace(psp) == Some(psp) {
        return;
    }
    // The overlays drive a Voodoo Graphics or a Voodoo2, which a Voodoo3
    // or Banshee as the display adapter leaves no room for: the settings
    // window offers neither the download nor the add-on card's switch
    // then.
    let card = cpu
        .bus
        .voodoo
        .as_ref()
        .map(|v| Overlay::of(v.board.model()));
    // The settings window's key, as `[hotkeys]` has it.
    let key = match &cpu.startup.settings_key {
        Some(key) => format!(" ({})", key),
        None => String::new(),
    };
    let (title, detail) = match card {
        None => (
            "This game wants a 3dfx card".to_string(),
            format!("Turn on 3dfx Voodoo Graphics on the settings' Emulator page{}", key),
        ),
        Some(None) => (
            "This game wants a 3dfx Voodoo Graphics".to_string(),
            format!(
                "Pick another Video card, then turn on 3dfx Voodoo Graphics, on the settings' \
                 Emulator page{}",
                key
            ),
        ),
        Some(Some(overlay)) => (
            format!(
                "This game needs 3dfx's GLIDE2X.OVL for the {}",
                overlay.board()
            ),
            // The page offers the download only while no file is there.
            if crate::DOWNLOADS && overlay.find().is_none() {
                format!("Download it on the settings' Emulator page{}", key)
            } else {
                let wrong = overlay.put_in_place().err();
                wrong.unwrap_or_else(|| overlay.by_hand())
            },
        ),
    };
    cpu.bus.log_string(&format!("[3DFX] {}: {}", title, detail));
    cpu.bus.notices.push((title, detail));
}

/// What a program gets that opens a GLIDE2X.OVL of its own made for another
/// board than the machine's (`voodoo_glide_file`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlideFile {
    /// What the player chooses, or its own where nobody is there to ask.
    #[default]
    Ask,
    /// The one for the machine's card, from Z:.
    Card,
    /// Its own.
    Game,
}

impl GlideFile {
    pub const ALL: [GlideFile; 3] = [GlideFile::Ask, GlideFile::Card, GlideFile::Game];

    /// The name in the configuration.
    pub fn name(self) -> &'static str {
        match self {
            GlideFile::Ask => "ask",
            GlideFile::Card => "card",
            GlideFile::Game => "game",
        }
    }

    pub fn parse(value: &str) -> Option<GlideFile> {
        Self::ALL
            .into_iter()
            .find(|file| value.eq_ignore_ascii_case(file.name()))
    }
}

/// How the frontend can tell the player about another board's overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tell {
    /// Only the log says so: a hidden, a deterministic or a recorded run,
    /// which nobody watches or which has to repeat.
    #[default]
    Log,
    /// A message on the screen.
    Notice,
    /// The question of the settings window's box, which the program waits
    /// for.
    Box,
}

/// The question for the player: a program opened another board's overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The file's full path.
    pub path: String,
    /// The overlay it is, and the one for the machine's card.
    pub found: &'static Overlay,
    pub wanted: &'static Overlay,
    /// Whether the wanted one is on Z:, or has to be downloaded.
    pub there: bool,
    /// The program, by its PSP.
    psp: u16,
}

/// What the machine knows of the running program's Glide overlay.
#[derive(Default)]
pub struct Glide {
    pub tell: Tell,
    /// `voodoo_glide_file`.
    pub file: GlideFile,
    /// The program (its PSP) last told it lacks the overlay
    /// (`looked_for`), and the one whose overlay was found to be another
    /// board's, which the log and the frontend have been told.
    lacked: Option<u16>,
    told: Option<u16>,
    /// The question that a program waits for, for the frontend to ask, and
    /// the player's answer for the program.
    pub question: Option<Question>,
    answer: Option<(u16, GlideFile)>,
    /// The program that went on with another board's overlay, as the
    /// player chose.
    went_on: Option<(u16, Question)>,
    /// What to show until the next key: the program that went on has ended
    /// with an error.
    pub hint: Option<String>,
}

impl Glide {
    /// The player's answer to the question: the program goes on.
    pub fn answer(&mut self, file: GlideFile) {
        if let Some(question) = self.question.take() {
            self.answer = Some((question.psp, file));
        }
    }

    /// No program of before runs any more: the shell has been loaded
    /// again, or a saved state. The next program can have the same PSP.
    pub fn forget_programs(&mut self) {
        self.lacked = None;
        self.told = None;
        self.question = None;
        self.answer = None;
        self.went_on = None;
    }
}

/// What the call that opens a file does, once `opening` has looked at it.
#[derive(Debug, PartialEq, Eq)]
pub enum Opening {
    /// It opens the file it was given.
    Given,
    /// It opens this one instead.
    Instead(String),
    /// It waits for the player's answer and runs again (`Cpu::hle_wait`).
    Waits,
}

/// A DOS program opens `path`: if that is the overlay of another board
/// than the machine's add-on card, the game finds no card and usually
/// crashes, so the player is asked which file it gets.
pub fn opening(cpu: &mut crate::cpu::Cpu, path: &str) -> Opening {
    let name = path.rsplit(['\\', '/', ':']).next().unwrap_or(path);
    if !name.eq_ignore_ascii_case(FILE_NAME) {
        return Opening::Given;
    }
    open_overlay(cpu, path)
}

#[cold]
fn open_overlay(cpu: &mut crate::cpu::Cpu, path: &str) -> Opening {
    let psp = cpu.current_psp;
    // The call runs again until the player has chosen.
    if cpu.bus.glide.question.as_ref().is_some_and(|q| q.psp == psp) {
        cpu.hle_wait();
        return Opening::Waits;
    }
    // Only a protected-mode program loads the overlay, with DOS/4G or as
    // a DPMI client. Another one that opens it copies it, as an installer
    // does.
    let dpmi = &cpu.bus.dpmi;
    if dpmi.passed_over != Some(psp) && !dpmi.active() {
        return Opening::Given;
    }
    let Some(wanted) = of_card(&cpu.bus) else {
        return Opening::Given;
    };
    let Some(found) = other_board(cpu, path, wanted) else {
        return Opening::Given;
    };
    // Downloaded since the card was put in, by another rust-dos perhaps.
    let on_z = format!("Z:\\{FILE_NAME}");
    if !cpu.bus.disk.exists(&on_z) {
        provide(&mut cpu.bus);
    }
    let there = cpu.bus.disk.exists(&on_z);
    let full = cpu.bus.disk.qualify_path(path);
    let question = Question {
        path: full.unwrap_or_else(|| path.to_uppercase()),
        found,
        wanted,
        there,
        psp,
    };
    let answered = cpu
        .bus
        .glide
        .answer
        .filter(|&(program, _)| program == psp)
        .map(|(_, file)| file);
    let file = answered.unwrap_or(cpu.bus.glide.file);
    // The card's file isn't there: asked all the same, as the box offers
    // its download.
    let ask = answered.is_none() && (file == GlideFile::Ask || (file == GlideFile::Card && !there));
    if file == GlideFile::Card && there {
        cpu.bus.log_string(&format!(
            "[3DFX] The program gets {on_z} for {}",
            question.path
        ));
        return Opening::Instead(on_z);
    }
    if cpu.bus.glide.told.replace(psp) != Some(psp) {
        tell(cpu, &question);
    }
    if ask && cpu.bus.glide.tell == Tell::Box {
        cpu.bus.glide.question = Some(question);
        cpu.hle_wait();
        return Opening::Waits;
    }
    if cpu.bus.glide.tell == Tell::Box {
        cpu.bus.glide.went_on = Some((psp, question));
    }
    Opening::Given
}

/// The board's overlay that `bytes` are, unless they are unknown.
fn known(bytes: &[u8]) -> Option<&'static Overlay> {
    let hash = crate::sc55::rom::sha256_hex(bytes);
    KNOWN.iter().copied().find(|overlay| overlay.sha256 == hash)
}

/// The board's overlay that the file `path` is, unless it is unknown, the
/// one `wanted` or not there.
fn other_board(
    cpu: &mut crate::cpu::Cpu,
    path: &str,
    wanted: &'static Overlay,
) -> Option<&'static Overlay> {
    let psp = cpu.current_psp;
    let disk = &mut cpu.bus.disk;
    let handle = disk.open_file(path, 0, psp).ok()?;
    let bytes = disk.read_file(handle, BIGGEST);
    disk.close_file(handle);
    known(&bytes.ok()?).filter(|overlay| overlay.model != wanted.model)
}

/// Say in the log, and on the screen where no box asks, that the program's
/// overlay is for another board.
fn tell(cpu: &mut crate::cpu::Cpu, question: &Question) {
    let (found, wanted) = (question.found.board(), question.wanted.board());
    cpu.bus.log_string(&format!(
        "[3DFX] {} is 3dfx's file for the {found}, and this PC has a {wanted}: the game won't \
         find the card and will probably crash. To play, {}",
        question.path,
        question.way_out()
    ));
    if cpu.bus.glide.tell == Tell::Notice {
        cpu.bus.notices.push((
            "This game's 3dfx file is for another card".to_string(),
            format!("{}: {}", question.path, question.way_out()),
        ));
    }
}

impl Question {
    /// A question for the tests of the box, with the card's file on Z: or
    /// not.
    #[cfg(test)]
    pub fn sample(there: bool) -> Question {
        Question {
            path: "E:\\GLIDE2X.OVL".to_string(),
            found: &VOODOO1,
            wanted: &VOODOO2,
            there,
            psp: 0x1000,
        }
    }

    /// What helps, for the log or a message.
    fn way_out(&self) -> String {
        let (found, wanted) = (self.found.board(), self.wanted.board());
        match self.there {
            true => format!(
                "set voodoo_glide_file=card, which gives it the {wanted}'s file, or pick the \
                 {found} as the 3dfx card"
            ),
            false => format!(
                "pick the {found} as the 3dfx card, or put the {wanted}'s file, {}, into \
                 rust-dos's folder and set voodoo_glide_file=card",
                self.wanted.kept_as
            ),
        }
    }
}

/// The program `psp` ended with the exit code `code`: if it went on with
/// another board's overlay and failed, that is why.
pub fn program_ended(bus: &mut crate::bus::Bus, psp: u16, code: u8) {
    let glide = &mut bus.glide;
    // The next program can have the same PSP.
    for told in [&mut glide.lacked, &mut glide.told] {
        *told = told.filter(|&program| program != psp);
    }
    glide.answer = glide.answer.filter(|&(program, _)| program != psp);
    if let Some((_, question)) = glide.went_on.take_if(|(program, _)| *program == psp)
        && code != 0
    {
        let wanted = question.wanted.board();
        // With the choice kept, the box doesn't come again.
        let how = match glide.file {
            GlideFile::Game => "set \"Another card's GLIDE2X.OVL\" to \"Use the card's\" in its \
                                settings"
                .to_string(),
            _ => format!("start it again and choose the {wanted}'s file"),
        };
        glide.hint = Some(format!(
            "The game ended with an error\n{}\nis 3dfx's file for the {}, and this PC has a \
             {wanted}.\nTo play, {how}, or pick the {} as the 3dfx card.",
            question.path,
            question.found.board(),
            question.found.board(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the overlays of this thread's test are kept. Nothing makes
    /// the folder but the tests that keep one.
    pub(super) fn kept_in() -> PathBuf {
        let thread = std::thread::current().id();
        crate::test_dir::path(&format!("glide-kept-{thread:?}"))
    }

    /// A driver's archive, when a copy is at hand (RUST_DOS_GLIDE_ZIP for
    /// the Voodoo Graphics driver's zip, RUST_DOS_GLIDE_V2_EXE for the
    /// Voodoo2 driver's self-extracting zip).
    #[test]
    fn the_overlays_come_out_of_the_drivers_archives() {
        for (var, overlay, len) in [
            ("RUST_DOS_GLIDE_ZIP", &VOODOO1, 195_815),
            ("RUST_DOS_GLIDE_V2_EXE", &VOODOO2, 228_196),
        ] {
            let Some(zip) = std::env::var_os(var).and_then(|p| std::fs::read(p).ok()) else {
                continue;
            };
            assert_eq!(overlay.extract(&zip).unwrap().len(), len, "{var}");
        }
    }

    #[test]
    fn other_archives_have_none() {
        for overlay in [&VOODOO1, &VOODOO2] {
            assert!(
                overlay
                    .extract(b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0")
                    .is_err()
            );
            assert!(overlay.extract(b"not a zip").is_err());
        }
    }

    #[test]
    fn each_add_on_board_has_its_own() {
        assert_eq!(Overlay::of(Model::Voodoo1), Some(&VOODOO1));
        assert_eq!(Overlay::of(Model::Voodoo2), Some(&VOODOO2));
        assert_eq!(Overlay::of(Model::Banshee), None);
        // The Voodoo Graphics overlay stays where earlier versions kept
        // it, so a download made by one is found.
        assert_eq!(VOODOO1.kept_as, FILE_NAME);
        assert_ne!(VOODOO2.kept_as, FILE_NAME);
    }

    /// Z: holds the overlay of the card in the machine, and none when
    /// there is none for it: the Voodoo Graphics one doesn't find a
    /// Voodoo2, and a game that loaded it would act as with no card.
    #[test]
    fn z_has_the_cards_overlay_or_none() {
        let mut bus = crate::bus::Bus::new(PathBuf::from("."));
        let z = format!("Z:\\{}", FILE_NAME);
        place(&mut bus, Some((&VOODOO1, b"voodoo1".to_vec())));
        assert_eq!(bus.disk.virtual_file_bytes(&z), Some(&b"voodoo1"[..]));
        place(&mut bus, Some((&VOODOO2, b"voodoo2".to_vec())));
        assert_eq!(bus.disk.virtual_file_bytes(&z), Some(&b"voodoo2"[..]));
        place(&mut bus, None);
        assert_eq!(bus.disk.virtual_file_bytes(&z), None);
        assert!(!bus.disk.exists(&z));
        // Nothing to take off.
        place(&mut bus, None);
        assert!(!bus.disk.exists(&z));
    }

    #[test]
    fn the_overlay_follows_the_card() {
        let mut bus = crate::bus::Bus::new(PathBuf::from("."));
        assert_eq!(of_card(&bus), None);
        bus.configure_voodoo(Some(super::super::Board::Max));
        assert_eq!(of_card(&bus), Some(&VOODOO1));
        bus.configure_voodoo(Some(super::super::Board::Voodoo2Max));
        assert_eq!(of_card(&bus), Some(&VOODOO2));
        bus.configure_voodoo(Some(super::super::Board::Voodoo3));
        assert_eq!(of_card(&bus), None);
    }

    /// Swapping the card takes the old card's overlay off Z:, whoever
    /// swaps it: `Hardware::apply` changes the card after the settings
    /// window has placed the overlay of the card that was in.
    #[test]
    fn a_card_swap_takes_the_old_overlay_off() {
        let mut bus = crate::bus::Bus::new(PathBuf::from("."));
        let z = format!("Z:\\{}", FILE_NAME);
        bus.configure_voodoo(Some(super::super::Board::Max));
        place(&mut bus, Some((&VOODOO1, b"voodoo1".to_vec())));
        bus.configure_voodoo(Some(super::super::Board::Voodoo3));
        assert!(!bus.disk.exists(&z));
    }

    /// A game lacks the overlay, and the player copies it into place with
    /// rust-dos running: the next start of the game finds it on Z:, with
    /// nothing more to say. The other board's isn't put there.
    #[test]
    fn an_overlay_copied_into_place_is_found_at_the_next_start() {
        let dir = crate::test_dir::path("glide-by-hand");
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = crate::cpu::Cpu::new(dir);
        cpu.bus
            .configure_voodoo(Some(super::super::Board::Voodoo2Max));
        cpu.current_psp = 0x1000;
        looked_for(&mut cpu, "C:\\GAME\\GLIDE2X.OVL");
        let (_, detail) = cpu.bus.notices.pop().expect("says that it is missing");
        assert!(!cpu.bus.disk.exists(Z));
        let path = VOODOO2.path().unwrap();
        if !crate::DOWNLOADS {
            assert!(detail.ends_with(&path.display().to_string()), "{detail}");
        }

        std::fs::create_dir_all(kept_in()).unwrap();
        std::fs::write(&path, STAND1_BYTES).unwrap();
        program_ended(&mut cpu.bus, 0x1000, 1);
        looked_for(&mut cpu, "C:\\GAME\\GLIDE2X.OVL");
        let (_, detail) = cpu.bus.notices.pop().expect("says what is wrong");
        assert!(detail.contains("for the Voodoo Graphics"), "{detail}");
        assert!(!cpu.bus.disk.exists(Z));

        std::fs::write(&path, STAND2_BYTES).unwrap();
        program_ended(&mut cpu.bus, 0x1000, 1);
        looked_for(&mut cpu, "C:\\GAME\\GLIDE2X.OVL");
        std::fs::remove_dir_all(kept_in()).unwrap();
        assert_eq!(cpu.bus.disk.virtual_file_bytes(Z), Some(STAND2_BYTES));
        assert!(cpu.bus.notices.is_empty(), "{:?}", cpu.bus.notices);
    }

    /// The player copies the game's own overlay, which is for the other
    /// board, to where the card's belongs: the box doesn't take it.
    #[test]
    fn another_boards_overlay_is_not_taken_for_the_cards() {
        let path = VOODOO2.path().unwrap();
        assert_eq!(VOODOO2.put_in_place(), Err(VOODOO2.by_hand()));
        std::fs::create_dir_all(kept_in()).unwrap();
        std::fs::write(&path, STAND1_BYTES).unwrap();
        let others = VOODOO2.put_in_place();
        std::fs::write(&path, STAND2_BYTES).unwrap();
        let own = VOODOO2.put_in_place();
        std::fs::remove_dir_all(kept_in()).unwrap();
        let error = others.unwrap_err();
        assert!(error.contains("for the Voodoo Graphics"), "{error}");
        assert!(error.ends_with(&VOODOO2.by_hand()), "{error}");
        assert_eq!(own, Ok(()));
    }

    const STAND1_BYTES: &[u8] = b"a test's Voodoo Graphics overlay";
    const STAND2_BYTES: &[u8] = b"a test's Voodoo2 overlay";
    pub(super) const STAND1: Overlay = Overlay {
        sha256: "a4925cd1e8cd27c8bc5cbe20499f494199811614338cc6ef661cd4b614e700f8",
        ..VOODOO1
    };
    pub(super) const STAND2: Overlay = Overlay {
        sha256: "038a591317eacc730cd7f1456a2b55358f19d93548a01c86c6635a79b0db0388",
        ..VOODOO2
    };

    /// A machine with a Voodoo2, its overlay on Z:, and `ours` as the
    /// program's own GLIDE2X.OVL in C:\GAME, the current directory, and in
    /// C:\TOOLS.
    fn with_overlay(name: &str, ours: &[u8]) -> Box<crate::cpu::Cpu> {
        let dir = crate::test_dir::path(name);
        for folder in ["GAME", "TOOLS"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join(FILE_NAME), ours).unwrap();
        }
        let mut cpu = crate::cpu::Cpu::new(dir);
        cpu.bus
            .configure_voodoo(Some(super::super::Board::Voodoo2Max));
        place(&mut cpu.bus, Some((&VOODOO2, STAND2_BYTES.to_vec())));
        cpu.bus.disk.set_current_directory("C:\\GAME");
        cpu.bus.glide.tell = Tell::Box;
        cpu.current_psp = 0x1000;
        // A DOS/4G program that loads the overlay (`dpmi::passes_over`).
        cpu.bus.dpmi.passed_over = Some(0x1000);
        cpu
    }

    const Z: &str = "Z:\\GLIDE2X.OVL";

    /// Lands of Lore 2 with the Voodoo Graphics' file beside it: the open
    /// waits for the player, and gives the file chosen, however often the
    /// program opens it. Its next run asks again.
    #[test]
    fn another_boards_overlay_waits_for_the_players_choice() {
        for path in ["GLIDE2X.OVL", "C:\\TOOLS\\glide2x.ovl"] {
            let mut cpu = with_overlay("glide-ask", STAND1_BYTES);
            assert_eq!(opening(&mut cpu, path), Opening::Waits);
            assert!(cpu.hle_retry);
            let asked = cpu.bus.glide.question.clone().unwrap();
            assert!(asked.path.starts_with("C:\\") && asked.path.ends_with(FILE_NAME));
            assert_eq!((asked.found.model, asked.wanted.model), (Model::Voodoo1, Model::Voodoo2));
            assert!(asked.there);
            cpu.bus.glide.answer(GlideFile::Card);
            assert!(cpu.bus.glide.question.is_none());
            for _ in 0..2 {
                assert_eq!(opening(&mut cpu, path), Opening::Instead(Z.to_string()));
            }
            program_ended(&mut cpu.bus, 0x1000, 1);
            assert_eq!(cpu.bus.glide.hint, None);
            assert_eq!(opening(&mut cpu, path), Opening::Waits);
        }
    }

    /// The game's own file, and what is said when it then fails.
    #[test]
    fn a_program_that_went_on_and_failed_leaves_a_hint() {
        for (code, hint) in [(0, false), (35, true)] {
            let mut cpu = with_overlay("glide-went-on", STAND1_BYTES);
            assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Waits);
            cpu.bus.glide.answer(GlideFile::Game);
            assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
            // A program it started ended.
            program_ended(&mut cpu.bus, 0x2000, 1);
            assert_eq!(cpu.bus.glide.hint, None);
            program_ended(&mut cpu.bus, 0x1000, code);
            assert_eq!(cpu.bus.glide.hint.is_some(), hint, "exit code {code}");
        }
    }

    /// The box comes again at the next start, unless the choice was kept
    /// for the game: then the hint names the setting.
    #[test]
    fn the_hint_names_the_way_out_that_is_left() {
        for (kept, how) in [
            (GlideFile::Ask, "start it again and choose the Voodoo2's file"),
            (GlideFile::Game, "\"Another card's GLIDE2X.OVL\""),
        ] {
            let mut cpu = with_overlay("glide-way-out", STAND1_BYTES);
            cpu.bus.glide.file = kept;
            if opening(&mut cpu, FILE_NAME) == Opening::Waits {
                cpu.bus.glide.answer(GlideFile::Game);
                assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
            }
            program_ended(&mut cpu.bus, 0x1000, 35);
            let hint = cpu.bus.glide.hint.take().unwrap();
            assert!(hint.contains(how), "{hint}");
        }
    }

    #[test]
    fn a_choice_in_the_settings_asks_nothing() {
        let mut cpu = with_overlay("glide-chosen", STAND1_BYTES);
        cpu.bus.glide.file = GlideFile::Card;
        assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Instead(Z.to_string()));
        cpu.bus.glide.file = GlideFile::Game;
        assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
        assert!(cpu.bus.glide.question.is_none() && !cpu.hle_retry);
    }

    #[test]
    fn the_cards_own_an_unknown_and_zs_overlay_ask_nothing() {
        for ours in [STAND2_BYTES, b"another Glide"] {
            let mut cpu = with_overlay("glide-other", ours);
            assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
            assert_eq!(opening(&mut cpu, Z), Opening::Given);
            assert_eq!(opening(&mut cpu, "MISSING.OVL"), Opening::Given);
            assert!(cpu.bus.glide.question.is_none() && !cpu.hle_retry);
        }
    }

    /// An installer that copies the game's overlay gets that one, whatever
    /// the setting.
    #[test]
    fn a_program_that_only_copies_the_overlay_gets_it() {
        let mut cpu = with_overlay("glide-copy", STAND1_BYTES);
        cpu.bus.dpmi.passed_over = None;
        for file in GlideFile::ALL {
            cpu.bus.glide.file = file;
            assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
        }
        assert!(cpu.bus.glide.question.is_none() && !cpu.hle_retry);
    }

    /// A hidden, deterministic or recorded run only logs it, and the
    /// libretro core shows a message: the program gets its own file at
    /// once.
    #[test]
    fn without_a_window_the_program_goes_on() {
        for (tell, notices) in [(Tell::Log, 0), (Tell::Notice, 1)] {
            let mut cpu = with_overlay("glide-log", STAND1_BYTES);
            cpu.bus.glide.tell = tell;
            for _ in 0..2 {
                assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
            }
            assert!(cpu.bus.glide.question.is_none() && !cpu.hle_retry);
            assert_eq!(cpu.bus.notices.len(), notices);
        }
        // With the right file given, there is nothing to warn of.
        let mut cpu = with_overlay("glide-log", STAND1_BYTES);
        cpu.bus.glide.tell = Tell::Notice;
        cpu.bus.glide.file = GlideFile::Card;
        assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Instead(Z.to_string()));
        assert!(cpu.bus.notices.is_empty());
    }

    /// A program that hangs is closed or reset without having ended: the
    /// next one can have its PSP, and isn't answered for or blamed.
    #[test]
    fn a_program_that_is_closed_leaves_no_answer() {
        let mut cpu = with_overlay("glide-closed", STAND1_BYTES);
        assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Waits);
        cpu.bus.glide.answer(GlideFile::Game);
        assert_eq!(opening(&mut cpu, FILE_NAME), Opening::Given);
        cpu.load_shell();
        program_ended(&mut cpu.bus, 0x1000, 1);
        assert_eq!(cpu.bus.glide.hint, None);
        cpu.current_psp = 0x1000;
        cpu.bus.dpmi.passed_over = Some(0x1000);
        cpu.hle_retry = false;
        assert_eq!(opening(&mut cpu, "C:\\GAME\\GLIDE2X.OVL"), Opening::Waits);
        // Closed while the box is open: there is nobody to answer for.
        cpu.load_shell();
        assert!(cpu.bus.glide.question.is_none());
    }

    /// `call` with DS:DX or DS:SI on the overlay's name, as the program
    /// of `with_overlay` makes it.
    fn open_call(cpu: &mut crate::cpu::Cpu, ax: u16, bx: u16, dx: u16) {
        use iced_x86::Register;
        const NAME: usize = 0x5_0000;
        // The program's table of handles.
        let psp = (cpu.current_psp as usize) << 4;
        cpu.bus.write_16(psp + 0x32, 20);
        cpu.bus.write_16(psp + 0x34, 0x18);
        cpu.bus.write_16(psp + 0x36, cpu.current_psp);
        for i in 0..20 {
            cpu.bus.write_8(psp + 0x18 + i, 0xFF);
        }
        for (i, &byte) in b"GLIDE2X.OVL\0".iter().enumerate() {
            cpu.bus.write_8(NAME + i, byte);
        }
        cpu.set_reg16(Register::DS, (NAME >> 4) as u16);
        cpu.set_reg16(Register::SI, 0);
        cpu.set_ax(ax);
        cpu.set_reg16(Register::BX, bx);
        cpu.set_reg16(Register::CX, 0);
        cpu.set_reg16(Register::DX, dx);
        cpu.set_cpu_flag(crate::cpu::CpuFlags::CF, true);
        cpu.last_dos_error = 0x55;
        crate::interrupts::int21::handle(cpu);
    }

    /// The two calls that open a file (AH=3Dh, AX=6C00h) wait with their
    /// registers as they were, run again and open the file chosen.
    #[test]
    fn dos_opens_the_file_chosen() {
        for (ax, dx) in [(0x3D00, 0), (0x6C00, 1)] {
            for (file, wanted) in [
                (GlideFile::Card, STAND2_BYTES),
                (GlideFile::Game, STAND1_BYTES),
            ] {
                let mut cpu = with_overlay("glide-dos", STAND1_BYTES);
                for _ in 0..2 {
                    open_call(&mut cpu, ax, 0, dx);
                    assert!(std::mem::take(&mut cpu.hle_retry), "AX={ax:04X}h waits");
                    assert_eq!((cpu.ax(), cpu.dx(), cpu.last_dos_error), (ax, dx, 0x55));
                }
                cpu.bus.glide.answer(file);
                open_call(&mut cpu, ax, 0, dx);
                assert!(!cpu.hle_retry && !cpu.get_cpu_flag(crate::cpu::CpuFlags::CF));
                let handle = cpu.ax();
                let sft = crate::dos_files::sft_of(&mut cpu.bus, 0x1000, handle).unwrap();
                assert_eq!(cpu.bus.disk.read_file(sft, BIGGEST).unwrap(), wanted);
            }
        }
    }

    /// A program that writes the game's overlay, or replaces it, gets that
    /// one, whatever the setting.
    #[test]
    fn an_open_to_write_or_replace_is_left_alone() {
        for (ax, bx, dx) in [(0x3D02, 0, 0), (0x6C00, 2, 1), (0x6C00, 1, 0x12)] {
            for file in GlideFile::ALL {
                let mut cpu = with_overlay("glide-write", STAND1_BYTES);
                cpu.bus.glide.file = file;
                open_call(&mut cpu, ax, bx, dx);
                assert!(!cpu.hle_retry && cpu.bus.glide.question.is_none());
                assert!(!cpu.get_cpu_flag(crate::cpu::CpuFlags::CF), "AX={ax:04X}h");
            }
        }
    }
}
