//! The settings window's text fields and its dialog for mounting a drive,
//! and booting from it.

use super::UiKey;
use crate::disk::{
    DRIVE_C, DRIVE_SLOTS, DRIVE_Z, DriveInfo, DriveKind, FLOPPY_DRIVES, LASTDRIVE, MountOptions, drive_letter, drive_number,
    numbered_unit,
};
use crate::diskimage::{self, Chs, ImageKind};
use crate::ide::{ChannelId, IdeSlot};
use crate::mount::{MountSpec, contract_home, expand_host_path};
use std::path::{Path, PathBuf};

/// A drive as messages start with it: "Drive C:", or "BIOS disk 2 (80h)"
/// for a disk mounted by number, which DOS has no letter for.
pub fn drive_title(drive: u8) -> String {
    match drive_number(drive) {
        Some(number) => format!("BIOS disk {} ({:02X}h)", number, numbered_unit(number)),
        None => format!("Drive {}:", drive_letter(drive)),
    }
}

/// A drive as a choice shows it: "C:", or "2 = BIOS disk 80h".
pub fn drive_choice(drive: u8) -> String {
    match drive_number(drive) {
        Some(number) => format!("{} = BIOS disk {:02X}h", number, numbered_unit(number)),
        None => format!("{}:", drive_letter(drive)),
    }
}

/// Whether `info` is C: with nothing mounted on it: DOS always has a C:,
/// so it stays in the list, as an empty drive held in memory.
pub fn is_empty_c(info: &DriveInfo) -> bool {
    info.drive == DRIVE_C && info.kind == DriveKind::Virtual
}

/// The drive table's places a new drive can take with `drives` mounted:
/// the letters but Z:, then the BIOS disk numbers. An empty C: is free.
pub fn free_drives(drives: &[DriveInfo]) -> Vec<u8> {
    let taken = |d: u8| drives.iter().any(|i| i.drive == d && !is_empty_c(i));
    (0..DRIVE_SLOTS)
        .filter(|&d| d != DRIVE_Z && !taken(d))
        .collect()
}

/// The letters `info`'s drive can have with `drives` mounted: its own and
/// the free ones that take its kind, as A: and B: are floppy drives and C:
/// can't be a CD-ROM drive. A disk mounted by number has no letter.
fn letters_for(info: &DriveInfo, drives: &[DriveInfo]) -> Vec<u8> {
    if drive_number(info.drive).is_some() {
        return Vec::new();
    }
    let takes = |d: u8| match info.kind {
        DriveKind::Floppy => true,
        DriveKind::CdRom => d >= FLOPPY_DRIVES && d != DRIVE_C,
        _ => d >= FLOPPY_DRIVES,
    };
    let free = free_drives(drives);
    (0..LASTDRIVE)
        .filter(|&d| d == info.drive || (free.contains(&d) && takes(d)))
        .collect()
}

/// A line of text being edited.
#[derive(Clone, Debug, Default)]
pub struct TextField {
    chars: Vec<char>,
    /// Cursor position, in characters.
    cursor: usize,
}

impl TextField {
    pub fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        Self { cursor: chars.len(), chars }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Edit with `key`. Returns false for keys a text field doesn't take.
    pub fn key(&mut self, key: UiKey) -> bool {
        match key {
            UiKey::Char(c) if !c.is_control() => {
                self.chars.insert(self.cursor, c);
                self.cursor += 1;
            }
            UiKey::Left => self.cursor = self.cursor.saturating_sub(1),
            UiKey::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
            UiKey::Home => self.cursor = 0,
            UiKey::End => self.cursor = self.chars.len(),
            UiKey::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.chars.remove(self.cursor);
            }
            UiKey::Delete if self.cursor < self.chars.len() => {
                self.chars.remove(self.cursor);
            }
            UiKey::Backspace | UiKey::Delete => {}
            _ => return false,
        }
        true
    }

    /// The part of the text that shows in `width` columns, scrolled so the
    /// cursor is visible, and the cursor's column in it.
    pub fn view(&self, width: usize) -> (String, usize) {
        let width = width.max(1);
        let first = (self.cursor + 1).saturating_sub(width);
        let text = self.chars[first..].iter().take(width).collect();
        (text, self.cursor - first)
    }
}

/// The dialog's controls, in focus order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Drive,
    Path,
    Browse,
    Kind,
    Label,
    ReadOnly,
    /// The IDE slot a booted system finds a hard disk or CD-ROM drive on.
    Ide,
    /// The folder the drive's changes go to (`-overlay`), and the button
    /// that picks it.
    Overlay,
    OverlayBrowse,
    /// Whether the image boots when Rust-DOS starts.
    BootFlag,
    Mount,
    /// Mount, and boot from the drive now.
    Boot,
    Unmount,
    Cancel,
}

const KINDS: [DriveKind; 3] = [DriveKind::HardDisk, DriveKind::Floppy, DriveKind::CdRom];

/// The IDE slots to pick from, after none (the first free one).
const IDE_SLOTS: [IdeSlot; 4] = [
    IdeSlot::new(ChannelId::Primary, false),
    IdeSlot::new(ChannelId::Primary, true),
    IdeSlot::new(ChannelId::Secondary, false),
    IdeSlot::new(ChannelId::Secondary, true),
];

/// What a key did in the dialog.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    None,
    Cancel,
    Browse,
    /// Pick the folder for the drive's changes.
    BrowseOverlay,
    Submit,
    Boot,
    Unmount,
}

/// Mounting a new drive, or changing (swapping) a mounted one.
pub struct MountDialog {
    /// The mounted drive that it changes, whose mount is replaced and which
    /// moves to `drive` if that is another letter. None for a new drive.
    pub from: Option<u8>,
    pub drive: u8,
    /// The letters to pick from.
    free: Vec<u8>,
    pub path: TextField,
    pub kind: DriveKind,
    pub label: TextField,
    pub read_only: bool,
    /// The folder the drive's changes go to, which leave a directory or
    /// archive as it is: empty for none.
    pub overlay: TextField,
    pub boot: bool,
    pub focus: Field,
    /// What the dialog doesn't show of the mount it changes, kept while
    /// the path stays as it was: the drive's other images and a hard disk
    /// image's geometry.
    original: String,
    more_images: Vec<PathBuf>,
    geometry: Option<Chs>,
    /// The IDE slot a booted system finds the drive on: None for the
    /// first free one.
    pub ide: Option<IdeSlot>,
    /// Whether a host directory is shared with a booted system, which
    /// stays too.
    share: Option<bool>,
    /// Whether a hard disk image is written as it is (`-inplace`), which
    /// stays too unless the dialog gives it an overlay folder.
    in_place: bool,
    /// How a CD reads its first pregap (`-pregap`), None to follow
    /// `cd_pregap`. That says what one disc holds, so it is kept as the
    /// drive's other images are, while the path stays as it was.
    pregap: Option<crate::diskio::CdPregap>,
    /// The launch configuration over a game's archive (`-variant`), kept
    /// while the path stays as it was.
    variant: Option<String>,
    /// The mount it changes, and the kind of drive that made: the mount of
    /// an image needn't name it.
    current: Option<MountSpec>,
    current_kind: DriveKind,
}

impl MountDialog {
    /// A dialog for a new drive, on the first free letter from D:, else
    /// any free letter or BIOS disk number. None if every one is taken.
    pub fn new_drive(drives: &[DriveInfo]) -> Option<Self> {
        let free = free_drives(drives);
        let drive = free.iter().copied().find(|&d| (3..LASTDRIVE).contains(&d)).or_else(|| free.first().copied())?;
        Some(Self::new_on(drive, free))
    }

    /// A dialog for what the empty C: gets. Another letter can be picked.
    pub fn for_empty_c(drives: &[DriveInfo]) -> Self {
        Self::new_on(DRIVE_C, free_drives(drives))
    }

    /// A dialog for a new drive, which starts on `drive`, one of `free`.
    fn new_on(drive: u8, free: Vec<u8>) -> Self {
        Self {
            from: None,
            drive,
            free,
            path: TextField::default(),
            kind: Self::default_kind(drive),
            label: TextField::default(),
            read_only: false,
            overlay: TextField::default(),
            boot: false,
            focus: Field::Path,
            original: String::new(),
            more_images: Vec::new(),
            geometry: None,
            ide: None,
            share: None,
            in_place: false,
            pregap: None,
            variant: None,
            current: None,
            current_kind: Self::default_kind(drive),
        }
    }

    /// A dialog for changing `info`'s drive, one of `drives`, filled in
    /// with its mount.
    pub fn change(info: &DriveInfo, drives: &[DriveInfo], home: Option<&Path>) -> Self {
        let (path, opts) = match &info.mount {
            Some(spec) if spec.path.is_absolute() => (spec.path.clone(), spec.opts.clone()),
            spec => (
                info.root.clone().or(info.image.clone()).unwrap_or_default(),
                spec.as_ref().map(|s| s.opts.clone()).unwrap_or_default(),
            ),
        };
        let path = contract_home(&path, home);
        Self {
            from: Some(info.drive),
            drive: info.drive,
            free: letters_for(info, drives),
            path: TextField::new(&path),
            kind: info.kind,
            label: TextField::new(opts.label.as_deref().unwrap_or("")),
            read_only: opts.read_only,
            overlay: TextField::new(&opts.overlay.as_deref().map(|p| contract_home(p, home)).unwrap_or_default()),
            boot: opts.boot,
            focus: Field::Path,
            original: path,
            more_images: opts.more_images,
            geometry: opts.geometry,
            ide: opts.ide,
            share: opts.share,
            in_place: opts.in_place,
            pregap: opts.pregap,
            variant: opts.variant,
            current: info.mount.clone(),
            current_kind: info.kind,
        }
    }

    fn default_kind(drive: u8) -> DriveKind {
        let number = drive_number(drive).unwrap_or(drive);
        if number < FLOPPY_DRIVES { DriveKind::Floppy } else { DriveKind::HardDisk }
    }

    /// A disk mounted by number: the BIOS's alone, without a DOS drive.
    pub fn numbered(&self) -> bool {
        drive_number(self.drive).is_some()
    }

    /// A: and B: are always floppies; the BIOS disks 0 and 1 are floppies
    /// and 2 and 3 hard disks.
    pub fn kind_fixed(&self) -> bool {
        self.drive < FLOPPY_DRIVES || self.numbered()
    }

    /// A CD-ROM drive has nothing written to it to keep apart.
    pub fn can_overlay(&self) -> bool {
        self.kind != DriveKind::CdRom
    }

    /// Floppies aren't on the IDE channels.
    pub fn can_ide(&self) -> bool {
        self.kind != DriveKind::Floppy
    }

    /// "the primary master", or the first free slot's.
    pub fn ide_name(&self) -> String {
        self.ide.map_or_else(|| "first free".to_string(), IdeSlot::describe)
    }

    /// Only disk images boot, and a CD image doesn't.
    pub fn can_boot(&self) -> bool {
        self.kind != DriveKind::CdRom
    }

    pub fn title(&self) -> String {
        match self.from {
            Some(from) => format!("Change {}", drive_title(from).replacen("Drive", "drive", 1)),
            None => "Mount a drive".to_string(),
        }
    }

    /// The controls that take the focus.
    pub fn fields(&self) -> Vec<Field> {
        use Field::*;
        let mut fields = vec![];
        if self.from.is_none() || self.free.len() > 1 {
            fields.push(Drive);
        }
        fields.extend([Path, Browse]);
        if !self.kind_fixed() {
            fields.push(Kind);
        }
        if !self.numbered() {
            fields.push(Label);
        }
        fields.push(ReadOnly);
        if self.can_ide() {
            fields.push(Ide);
        }
        if self.can_overlay() {
            fields.extend([Overlay, OverlayBrowse]);
        }
        if self.can_boot() {
            fields.push(BootFlag);
        }
        fields.push(Mount);
        if self.can_boot() {
            fields.push(Boot);
        }
        if self.from.is_some() {
            fields.push(Unmount);
        }
        fields.push(Cancel);
        fields
    }

    fn move_focus(&mut self, step: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|&f| f == self.focus).unwrap_or(0) as isize;
        self.focus = fields[(at + step).rem_euclid(fields.len() as isize) as usize];
    }

    fn is_button(field: Field) -> bool {
        matches!(field, Field::Browse | Field::OverlayBrowse | Field::Mount | Field::Boot | Field::Unmount | Field::Cancel)
    }

    /// Step a choice (drive letter, type, read-only) left or right.
    pub fn step(&mut self, field: Field, dir: isize) {
        match field {
            Field::Drive if !self.free.is_empty() => {
                let was_fixed = self.kind_fixed();
                let at = self.free.iter().position(|&d| d == self.drive).unwrap_or(0) as isize;
                self.drive = self.free[(at + dir).rem_euclid(self.free.len() as isize) as usize];
                // A drive that moves stays what it is, but on A: and B:.
                if self.kind_fixed() || (was_fixed && self.from.is_none()) {
                    self.kind = Self::default_kind(self.drive);
                }
            }
            Field::Kind if !self.kind_fixed() => {
                let at = KINDS.iter().position(|&k| k == self.kind).unwrap_or(0) as isize;
                self.kind = KINDS[(at + dir).rem_euclid(KINDS.len() as isize) as usize];
            }
            Field::ReadOnly => self.read_only = !self.read_only,
            Field::Ide => {
                let at = self.ide.and_then(|slot| IDE_SLOTS.iter().position(|&s| s == slot)).map_or(0, |i| i as isize + 1);
                let at = (at + dir).rem_euclid(IDE_SLOTS.len() as isize + 1) as usize;
                self.ide = at.checked_sub(1).map(|i| IDE_SLOTS[i]);
            }
            Field::BootFlag => self.boot = !self.boot,
            _ => {}
        }
    }

    pub fn key(&mut self, key: UiKey) -> Event {
        let text = match self.focus {
            Field::Path => Some(&mut self.path),
            Field::Label => Some(&mut self.label),
            Field::Overlay => Some(&mut self.overlay),
            _ => None,
        };
        if let Some(field) = text
            && field.key(key)
        {
            return Event::None;
        }
        match key {
            UiKey::Esc => return Event::Cancel,
            UiKey::Enter => {
                return match self.focus {
                    Field::Browse => Event::Browse,
                    Field::OverlayBrowse => Event::BrowseOverlay,
                    Field::Boot => Event::Boot,
                    Field::Unmount => Event::Unmount,
                    Field::Cancel => Event::Cancel,
                    _ => Event::Submit,
                };
            }
            UiKey::Tab | UiKey::Down => self.move_focus(1),
            UiKey::BackTab | UiKey::Up => self.move_focus(-1),
            // Between the buttons, left and right move the focus.
            UiKey::Left if Self::is_button(self.focus) => self.move_focus(-1),
            UiKey::Right if Self::is_button(self.focus) => self.move_focus(1),
            UiKey::Left => self.step(self.focus, -1),
            UiKey::Right | UiKey::Char(' ') => self.step(self.focus, 1),
            _ => {}
        }
        Event::None
    }

    /// Take a path picked in the browser. An image sets the drive type to
    /// its own, except on A: and B:, where mounting a CD will fail.
    pub fn picked(&mut self, path: &Path, home: Option<&Path>) {
        self.path = TextField::new(&contract_home(path, home));
        if path.is_file() && !self.kind_fixed() {
            let _opening = crate::beside::Opening::as_around();
            self.kind = match diskimage::detect(path, DriveKind::HardDisk) {
                Ok(ImageKind::Cd) => DriveKind::CdRom,
                Ok(ImageKind::Floppy) => DriveKind::Floppy,
                _ => DriveKind::HardDisk,
            };
        }
        self.focus = Field::Mount;
    }

    /// Take a folder picked in the browser for the drive's changes.
    pub fn picked_overlay(&mut self, path: &Path, home: Option<&Path>) {
        self.overlay = TextField::new(&contract_home(path, home));
        self.focus = Field::Mount;
    }

    /// The name of the file a disk image's changes go to in the "Write
    /// to" folder (`<image>.rdelta`), if the path is an image's.
    pub fn delta_name(&self) -> Option<String> {
        let path = PathBuf::from(self.path.text().trim());
        let name = path.file_name()?.to_string_lossy().into_owned();
        crate::mount::is_image_name(&path).then(|| format!("{}.rdelta", name))
    }

    /// The mount the dialog asks for. Relative paths are taken from `cwd`,
    /// as MOUNT does.
    pub fn spec(&self, cwd: &Path, home: Option<&Path>) -> Result<MountSpec, String> {
        let raw = self.path.text();
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("Enter a host directory or a disk or CD image".to_string());
        }
        let label = self.label.text().trim().to_string();
        let overlay = self.overlay.text().trim().to_string();
        if raw.contains('"') || label.contains('"') || overlay.contains('"') {
            return Err("The configuration file can't hold a '\"'".to_string());
        }
        let path = expand_host_path(raw, cwd, home);
        if self.numbered() && path.is_dir() {
            return Err("A BIOS disk takes a floppy or hard disk image, not a directory".to_string());
        }
        let label = if self.numbered() { String::new() } else { label };
        let boot = self.boot && self.can_boot();
        if boot && path.is_dir() {
            return Err("Only a disk image can boot".to_string());
        }
        let overlay = (!overlay.is_empty() && self.can_overlay()).then(|| expand_host_path(&overlay, cwd, home));
        if overlay.is_some() {
            if self.read_only {
                return Err("A read-only drive has no changes to keep apart: leave \"Write to\" empty".to_string());
            }
            if overlay.as_deref() == Some(path.as_path()) {
                return Err("The changes need a folder of their own".to_string());
            }
        }
        let unchanged = raw == self.original;
        Ok(MountSpec {
            drive: self.drive,
            path,
            opts: MountOptions {
                kind: self.kind,
                label: (!label.is_empty()).then_some(label),
                read_only: self.read_only,
                more_images: if unchanged { self.more_images.clone() } else { Vec::new() },
                geometry: if unchanged { self.geometry } else { None },
                ide: self.ide.filter(|_| self.can_ide()),
                boot,
                share: self.share,
                in_place: self.in_place && overlay.is_none(),
                overlay,
                variant: self.variant.clone().filter(|_| unchanged),
                pregap: self.pregap.filter(|_| unchanged && self.kind == DriveKind::CdRom),
            },
        })
    }

    /// Whether `spec` mounts the drive as it is, but for whether it boots
    /// at startup: it needn't be mounted again.
    pub fn same_mount(&self, spec: &MountSpec) -> bool {
        self.current.as_ref().is_some_and(|current| self.same_as(current, current.opts.kind, spec))
    }

    /// `same_mount` for a drive that moves to another letter, whose kind
    /// is the one that its image gave it.
    pub fn only_moves(&self, spec: &MountSpec) -> bool {
        self.current.as_ref().is_some_and(|current| self.same_as(current, self.current_kind, spec))
    }

    /// Whether `spec` is `current`, a mount of the kind `kind`, but for
    /// whether it boots and its letter.
    fn same_as(&self, current: &MountSpec, kind: DriveKind, spec: &MountSpec) -> bool {
        let same_path = current.path == spec.path
            || std::fs::canonicalize(&current.path).is_ok_and(|p| std::fs::canonicalize(&spec.path).is_ok_and(|q| p == q));
        let current = MountOptions { boot: spec.opts.boot, kind, ..current.opts.clone() };
        same_path && current == spec.opts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn text_fields_edit_at_the_cursor() {
        let mut f = TextField::new("dos");
        for key in [UiKey::Home, UiKey::Char('~'), UiKey::Char('/'), UiKey::End, UiKey::Backspace] {
            assert!(f.key(key));
        }
        assert_eq!(f.text(), "~/do");
        assert!(!f.key(UiKey::Enter));
        // The cursor after the end takes a column of its own.
        assert_eq!(f.view(3), ("do".to_string(), 2));
        f.key(UiKey::Home);
        assert_eq!(f.view(3), ("~/d".to_string(), 0));
    }

    fn drive(drive: u8, kind: DriveKind) -> DriveInfo {
        DriveInfo {
            drive,
            kind,
            root: Some(PathBuf::from("/x")),
            overlay: None,
            image: None,
            label: String::new(),
            read_only: false,
            current_dir: String::new(),
            mount: Some(MountSpec { drive, path: "/x".into(), opts: MountOptions::default() }),
            images: Vec::new(),
            image_index: 0,
        }
    }

    #[test]
    fn new_drives_take_free_letters() {
        let drives = [drive(2, DriveKind::HardDisk), drive(3, DriveKind::CdRom), drive(25, DriveKind::Virtual)];
        let mut d = MountDialog::new_drive(&drives).unwrap();
        assert_eq!(d.drive, 4);
        assert_eq!(d.focus, Field::Path);
        d.focus = Field::Drive;
        d.key(UiKey::Left);
        assert_eq!(d.drive, 1);
        d.key(UiKey::Left);
        d.key(UiKey::Left);
        // Past A: to the BIOS disks, then to Y:, skipping Z:
        assert_eq!(d.drive, crate::disk::numbered_drive(3));
        for _ in 0..4 {
            d.key(UiKey::Left);
        }
        assert_eq!(d.drive, 24);

        d.focus = Field::Path;
        for c in "/tmp".chars() {
            d.key(UiKey::Char(c));
        }
        d.key(UiKey::Tab);
        d.key(UiKey::Tab);
        d.key(UiKey::Right);
        assert_eq!(d.kind, DriveKind::Floppy);
        assert_eq!(d.key(UiKey::Enter), Event::Submit);
        let spec = d.spec(Path::new("/"), None).unwrap();
        assert_eq!((spec.drive, spec.path.as_path(), spec.opts.kind), (24, Path::new("/tmp"), DriveKind::Floppy));
    }

    #[test]
    fn a_and_b_are_only_floppies() {
        let drives = [drive(2, DriveKind::HardDisk), drive(25, DriveKind::Virtual)];
        let mut d = MountDialog::new_drive(&drives).unwrap();
        d.kind = DriveKind::CdRom;
        d.focus = Field::Drive;
        d.key(UiKey::Left);
        assert_eq!((d.drive, d.kind), (1, DriveKind::Floppy));
        assert!(!d.fields().contains(&Field::Kind));
        d.step(Field::Kind, 1);
        d.key(UiKey::Left);
        assert_eq!((d.drive, d.kind), (0, DriveKind::Floppy));
        d.key(UiKey::Right);
        d.key(UiKey::Right);
        assert_eq!((d.drive, d.kind), (3, DriveKind::HardDisk));

        // With C: to Z: taken, a new drive is A:.
        let taken: Vec<DriveInfo> = (2..26).map(|n| drive(n, DriveKind::HardDisk)).collect();
        let d = MountDialog::new_drive(&taken).unwrap();
        assert_eq!((d.drive, d.kind), (0, DriveKind::Floppy));
    }

    #[test]
    fn changing_a_drive_keeps_its_mount() {
        let mut info = drive(3, DriveKind::Floppy);
        info.mount.as_mut().unwrap().opts = MountOptions {
            kind: DriveKind::Floppy,
            label: Some("D1".into()),
            read_only: true,
            more_images: vec!["/y".into()],
            geometry: None,
            overlay: None,
            ide: None,
            boot: false,
            share: None,
            in_place: false,
            variant: None,
            pregap: None,
        };
        let mut d = MountDialog::change(&info, &[], None);
        assert_eq!((d.path.text(), d.label.text(), d.read_only, d.kind), ("/x".into(), "D1".into(), true, DriveKind::Floppy));
        assert_eq!(
            d.fields(),
            [
                Field::Drive,
                Field::Path,
                Field::Browse,
                Field::Kind,
                Field::Label,
                Field::ReadOnly,
                Field::Overlay,
                Field::OverlayBrowse,
                Field::BootFlag,
                Field::Mount,
                Field::Boot,
                Field::Unmount,
                Field::Cancel
            ]
        );
        // The drive's other images stay while the path does.
        assert_eq!(d.spec(Path::new("/"), None).unwrap().opts.more_images, [PathBuf::from("/y")]);
        d.path = TextField::new("/z");
        assert!(d.spec(Path::new("/"), None).unwrap().opts.more_images.is_empty());
        d.focus = Field::Mount;
        d.key(UiKey::Right);
        assert_eq!(d.key(UiKey::Enter), Event::Boot);
        d.key(UiKey::Right);
        assert_eq!(d.key(UiKey::Enter), Event::Unmount);
        assert_eq!(d.key(UiKey::Esc), Event::Cancel);
        // C: too.
        let c = MountDialog::change(&drive(2, DriveKind::HardDisk), &[], None);
        assert!(c.fields().contains(&Field::Unmount));
        d.path = TextField::default();
        assert!(d.spec(Path::new("/"), None).is_err());
    }

    /// Issue 4285: C: had no letter to change.
    #[test]
    fn a_mounted_drive_can_take_another_letter() {
        let mut empty_c = drive(2, DriveKind::Virtual);
        empty_c.mount = None;
        let cd = drive(4, DriveKind::CdRom);
        let floppy = drive(0, DriveKind::Floppy);
        let numbered = drive(crate::disk::numbered_drive(2), DriveKind::HardDisk);
        let z = drive(25, DriveKind::Virtual);
        let drives = [
            floppy.clone(),
            drive(2, DriveKind::HardDisk),
            cd.clone(),
            z.clone(),
            numbered.clone(),
        ];

        // C: has its own letter and the free ones, but A: and B:.
        let mut c = MountDialog::change(&drives[1], &drives, None);
        assert_eq!((c.drive, c.focus, c.fields()[0]), (2, Field::Path, Field::Drive));
        c.focus = Field::Drive;
        c.key(UiKey::Right);
        assert_eq!((c.drive, c.kind), (3, DriveKind::HardDisk));
        c.key(UiKey::Right);
        assert_eq!(c.drive, 5, "E: is taken");
        for _ in 0..3 {
            c.key(UiKey::Left);
        }
        assert_eq!(c.drive, 24, "round to Y:, past B:, A: and Z:");
        c.key(UiKey::Right);
        c.key(UiKey::Right);
        assert_eq!(c.title(), "Change drive C:", "the drive it changes");
        let spec = c.spec(Path::new("/"), None).unwrap();
        assert!(spec.drive == 3 && c.only_moves(&spec));
        c.read_only = true;
        assert!(!c.only_moves(&c.spec(Path::new("/"), None).unwrap()));

        // A floppy drive goes to B: too, and stays one on D:.
        let mut a = MountDialog::change(&floppy, &drives, None);
        a.step(Field::Drive, 1);
        assert_eq!((a.drive, a.kind), (1, DriveKind::Floppy));
        a.step(Field::Drive, 1);
        assert_eq!((a.drive, a.kind), (3, DriveKind::Floppy));

        // An empty C: is a letter to take, but not for a CD-ROM drive.
        let drives = [floppy, empty_c, drive(3, DriveKind::HardDisk), cd.clone(), z];
        let mut d = MountDialog::change(&drives[2], &drives, None);
        d.step(Field::Drive, -1);
        assert_eq!(d.drive, 2);
        let mut e = MountDialog::change(&cd, &drives, None);
        e.step(Field::Drive, -1);
        assert_eq!((e.drive, e.kind), (24, DriveKind::CdRom));
        // A new drive starts on another letter, and the empty C:'s on it.
        assert_eq!(MountDialog::new_drive(&drives).unwrap().drive, 5);
        let c = MountDialog::for_empty_c(&drives);
        assert_eq!((c.drive, c.kind, c.from), (2, DriveKind::HardDisk, None));
        assert!(!c.fields().contains(&Field::Unmount));

        // A disk mounted by number has no letter.
        let n = MountDialog::change(&numbered, &drives, None);
        assert!(!n.fields().contains(&Field::Drive));
    }

    /// `-pregap unreadable` says what one disc holds: it stays while the
    /// path does, and another disc's image mounts without it.
    #[test]
    fn a_cd_s_unreadable_pregap_stays_with_its_disc() {
        use crate::diskio::CdPregap;
        let mut info = drive(3, DriveKind::CdRom);
        let opts = &mut info.mount.as_mut().unwrap().opts;
        opts.kind = DriveKind::CdRom;
        opts.pregap = Some(CdPregap::Unreadable);
        let mut d = MountDialog::change(&info, &[], None);
        let spec = d.spec(Path::new("/"), None).unwrap();
        assert_eq!(spec.opts.pregap, Some(CdPregap::Unreadable));
        d.path = TextField::new("/other.cue");
        assert_eq!(d.spec(Path::new("/"), None).unwrap().opts.pregap, None);
    }

    /// A game's archive with one of its launch configurations over it moves
    /// with that, and another archive is mounted without it.
    #[test]
    fn a_launch_configuration_stays_with_its_archive() {
        let mut info = drive(2, DriveKind::HardDisk);
        info.mount.as_mut().unwrap().opts.variant = Some("MIDI".into());
        let mut d = MountDialog::change(&info, &[], None);
        d.step(Field::Drive, 1);
        let spec = d.spec(Path::new("/"), None).unwrap();
        assert!(spec.drive == 3 && d.only_moves(&spec));
        assert_eq!(spec.opts.variant.as_deref(), Some("MIDI"));
        d.path = TextField::new("/other.dosz");
        assert_eq!(d.spec(Path::new("/"), None).unwrap().opts.variant, None);
    }

    #[test]
    fn a_drive_keeps_its_changes_in_the_folder_given() {
        let mut info = drive(3, DriveKind::HardDisk);
        info.mount.as_mut().unwrap().opts.overlay = Some("/home/u/saves/d".into());
        let mut d = MountDialog::change(&info, &[], Some(Path::new("/home/u")));
        assert_eq!(d.overlay.text(), "~/saves/d");
        let spec = d.spec(Path::new("/"), Some(Path::new("/home/u"))).unwrap();
        assert_eq!(spec.opts.overlay, Some(PathBuf::from("/home/u/saves/d")));
        // Typed, relative to where MOUNT takes them from.
        d.focus = Field::Overlay;
        for _ in 0..9 {
            d.key(UiKey::Backspace);
        }
        for c in "changes".chars() {
            d.key(UiKey::Char(c));
        }
        assert_eq!(d.spec(Path::new("/w"), None).unwrap().opts.overlay, Some(PathBuf::from("/w/changes")));
        // Not on a read-only drive, nor on a CD-ROM, which has none.
        d.read_only = true;
        assert!(d.spec(Path::new("/w"), None).is_err());
        d.read_only = false;
        d.kind = DriveKind::CdRom;
        assert!(!d.fields().contains(&Field::Overlay));
        assert_eq!(d.spec(Path::new("/w"), None).unwrap().opts.overlay, None);
        // Emptied: written in place.
        d.kind = DriveKind::HardDisk;
        d.overlay = TextField::default();
        assert_eq!(d.spec(Path::new("/w"), None).unwrap().opts.overlay, None);
        assert_eq!(d.delta_name(), None);
        // A disk image's go to <image>.rdelta there, and it stays as it is.
        d.path = TextField::new("/w/win95.vhd");
        d.overlay = TextField::new("saves");
        assert_eq!(d.spec(Path::new("/w"), None).unwrap().opts.overlay, Some(PathBuf::from("/w/saves")));
        assert_eq!(d.delta_name().as_deref(), Some("win95.vhd.rdelta"));
        d.focus = Field::OverlayBrowse;
        assert_eq!(d.key(UiKey::Enter), Event::BrowseOverlay);
    }

    #[test]
    fn hard_disks_and_cds_take_an_ide_slot() {
        let mut info = drive(3, DriveKind::HardDisk);
        info.mount.as_mut().unwrap().opts.ide = IdeSlot::parse("2s");
        let mut d = MountDialog::change(&info, &[], None);
        assert_eq!(d.ide_name(), "the secondary slave");
        assert!(d.fields().contains(&Field::Ide));
        d.focus = Field::Ide;
        d.key(UiKey::Right);
        assert_eq!((d.ide, d.ide_name().as_str()), (None, "first free"));
        d.key(UiKey::Right);
        assert_eq!(d.spec(Path::new("/"), None).unwrap().opts.ide, IdeSlot::parse("1m"));
        d.key(UiKey::Left);
        d.key(UiKey::Left);
        assert_eq!(d.ide, IdeSlot::parse("2s"));
        // A floppy has none.
        d.kind = DriveKind::Floppy;
        assert!(!d.fields().contains(&Field::Ide));
        assert_eq!(d.spec(Path::new("/"), None).unwrap().opts.ide, None);
    }

    #[test]
    fn bios_disks_take_images_of_their_kind() {
        use crate::disk::numbered_drive;
        let drives = [drive(2, DriveKind::HardDisk), drive(25, DriveKind::Virtual), drive(numbered_drive(2), DriveKind::HardDisk)];
        let mut d = MountDialog::new_drive(&drives).unwrap();
        assert_eq!(d.drive, 3, "letters come first");
        d.focus = Field::Drive;
        d.key(UiKey::Left);
        d.key(UiKey::Left);
        d.key(UiKey::Left);
        // 2 is taken: 3, the hard disk 81h.
        assert_eq!((d.drive, d.kind, d.numbered()), (numbered_drive(3), DriveKind::HardDisk, true));
        assert_eq!((drive_choice(d.drive).as_str(), drive_title(d.drive).as_str()), ("3 = BIOS disk 81h", "BIOS disk 3 (81h)"));
        assert!(d.kind_fixed());
        let fields = d.fields();
        assert!(!fields.contains(&Field::Label) && !fields.contains(&Field::Kind));
        assert!(fields.contains(&Field::Ide) && fields.contains(&Field::Overlay) && fields.contains(&Field::BootFlag));
        // A floppy number is a floppy.
        d.key(UiKey::Left);
        d.key(UiKey::Left);
        assert_eq!((d.drive, d.kind), (numbered_drive(0), DriveKind::Floppy));
        assert!(!d.fields().contains(&Field::Ide));
        // An image, not a directory; it has no label.
        d.path = TextField::new("/");
        assert!(d.spec(Path::new("/"), None).unwrap_err().contains("not a directory"));
        d.path = TextField::new("/x/boot.img");
        d.label = TextField::new("GAME");
        let spec = d.spec(Path::new("/"), None).unwrap();
        assert_eq!((spec.drive, spec.opts.kind, spec.opts.label), (numbered_drive(0), DriveKind::Floppy, None));
        // Back on the letters, the type can be picked again.
        d.key(UiKey::Left);
        assert_eq!((d.drive, d.kind, d.kind_fixed()), (24, DriveKind::HardDisk, false));
        // A mounted one is changed as itself.
        let c = MountDialog::change(&drives[2], &drives, None);
        assert_eq!(c.title(), "Change BIOS disk 2 (80h)");
        assert_eq!(MountDialog::change(&drives[0], &drives, None).title(), "Change drive C:");
    }

    #[test]
    fn disk_images_boot_now_or_at_startup() {
        let dir = crate::test_dir::path("dialog-boot");
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("win95.img");
        std::fs::write(&image, [0u8; 512]).unwrap();
        let mut info = drive(2, DriveKind::HardDisk);
        info.mount.as_mut().unwrap().path = image.clone();
        let mut d = MountDialog::change(&info, &[], None);
        assert!(!d.boot);
        d.focus = Field::BootFlag;
        d.key(UiKey::Right);
        let spec = d.spec(&dir, None).unwrap();
        assert!(spec.opts.boot);
        // Only whether it boots changed: the drive needn't be mounted again.
        assert!(d.same_mount(&spec));
        d.read_only = true;
        assert!(!d.same_mount(&d.spec(&dir, None).unwrap()));

        // A directory doesn't boot, and a CD has no say.
        d.path = TextField::new(&dir.display().to_string());
        assert!(d.spec(&dir, None).is_err());
        d.kind = DriveKind::CdRom;
        assert!(!d.fields().contains(&Field::BootFlag) && !d.fields().contains(&Field::Boot));
        assert!(!d.spec(&dir, None).unwrap().opts.boot);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
