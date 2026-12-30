//! The display adapter the machine has (`machine`): the one programs find
//! when they look for it, and so the one whose graphics they choose.

/// A display adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Adapter {
    /// A VGA with the VESA BIOS extensions: Super VGA modes up to
    /// 1600x1200, and the sizes the user adds (`vesa_setup`).
    #[default]
    Svga,
    /// An S3 Trio64 with 4 MB: the Super VGA's modes, and the chip's own
    /// registers and graphics engine that S3's drivers (Windows') use.
    S3,
    /// An S3 ViRGE (86C325) with 4 MB: the Trio64's registers, and the
    /// ViRGE's own 2D engine and 3D engine (S3d) behind its memory-mapped
    /// registers, which Windows 95's Direct3D drives through S3's driver.
    S3Virge,
    /// The ViRGE/VX (86C988): the ViRGE's engines, other IDs, and its
    /// engine reset in CR63 instead of CR66.
    S3VirgeVx,
    /// A Rendition Vérité V1000 with 4 MB: the Super VGA's modes, and the
    /// RISC processor whose microcode draws 3D from commands in its FIFO.
    Verite,
    /// A Tseng Labs ET4000AX with 1 MB and a Sierra HiColor DAC: Tseng's
    /// BIOS modes up to 1024x768 in 256 colours, 32K and 64K colours, and
    /// VBE 1.2 through the 64 KB window its segment register banks.
    Et4000,
    /// A 3dfx Voodoo3 3000 with 16 MB: the VGA, and the card's own modes,
    /// 2D engine and 3D engine, which 3dfx's drivers use (Windows' with
    /// Direct3D and an OpenGL ICD on the primary display).
    Voodoo3,
    /// A 3dfx Voodoo Banshee with 16 MB: the Voodoo3's registers with one
    /// texture unit.
    Banshee,
    /// An ATI 3D RAGE (mach64 GT) with 4 MB: the Super VGA's modes, and
    /// ATI's accelerator CRTC, 2D engine and 3D engine, which ATI's
    /// drivers (Windows' DirectDraw, Direct3D and ATI3DCIF) use.
    AtiRage,
    /// An ATI 3D RAGE II (mach64 GT-B): the 3D RAGE's registers, and a
    /// texture palette of its own.
    AtiRage2,
    /// ToadForce (`toadforce`), a card rust-dos defines: the Super VGA's
    /// modes, and its own registers, 64 MB of memory and command ring,
    /// which the built-in Windows drives.
    ToadForce,
    /// IBM's VGA, without VESA modes.
    Vga,
    /// IBM's Enhanced Graphics Adapter with an Enhanced Color Display: 16
    /// of 64 colours at 640x350, 16 at 320x200 and 640x200, 60 Hz.
    Ega,
    /// IBM's Color Graphics Adapter: 4 colours at 320x200, 2 at 640x200,
    /// 16 in text, through a 6845 CRTC.
    Cga,
    /// The Hercules Graphics Card on a monochrome monitor: the MDA's text
    /// and 720x348 graphics, 50 Hz.
    Hercules,
    /// The Tandy 1000's video: the CGA's modes and 16 colours at 160x200
    /// and 320x200 and 4 at 640x200, from the top of system memory.
    Tandy,
    /// The IBM PCjr's, which the Tandy's copies: its memory is the first
    /// 128 KB of system memory.
    Pcjr,
}

impl Adapter {
    pub const ALL: [Adapter; 17] = [
        Adapter::Svga,
        Adapter::S3,
        Adapter::S3Virge,
        Adapter::S3VirgeVx,
        Adapter::Verite,
        Adapter::Et4000,
        Adapter::Voodoo3,
        Adapter::Banshee,
        Adapter::AtiRage,
        Adapter::AtiRage2,
        Adapter::ToadForce,
        Adapter::Vga,
        Adapter::Ega,
        Adapter::Cga,
        Adapter::Tandy,
        Adapter::Pcjr,
        Adapter::Hercules,
    ];

    /// The adapter a `machine` value names, DOSBox's names included.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "svga" | "svga_et3000" | "svga_paradise" | "vesa_nolfb" | "vesa_oldvbe" => {
                Some(Adapter::Svga)
            }
            "svga_s3" | "s3" | "s3trio" => Some(Adapter::S3),
            "svga_s3virge" | "virge" | "s3virge" => Some(Adapter::S3Virge),
            "svga_s3virgevx" | "virgevx" | "s3virgevx" => Some(Adapter::S3VirgeVx),
            "svga_verite" | "verite" | "rendition" => Some(Adapter::Verite),
            "svga_et4000" | "et4000" | "tseng" => Some(Adapter::Et4000),
            "svga_voodoo3" | "voodoo3" => Some(Adapter::Voodoo3),
            "svga_banshee" | "banshee" => Some(Adapter::Banshee),
            "svga_ati_3drage" | "rage" | "3drage" | "mach64" => Some(Adapter::AtiRage),
            "svga_ati_3drage2" | "rage2" | "3drage2" => Some(Adapter::AtiRage2),
            "svga_toadforce" | "toadforce" => Some(Adapter::ToadForce),
            "vga" | "vgaonly" => Some(Adapter::Vga),
            "ega" => Some(Adapter::Ega),
            "cga" => Some(Adapter::Cga),
            "hercules" | "herc" | "hgc" => Some(Adapter::Hercules),
            "tandy" => Some(Adapter::Tandy),
            "pcjr" => Some(Adapter::Pcjr),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Adapter::Svga => "svga",
            Adapter::S3 => "svga_s3",
            Adapter::S3Virge => "svga_s3virge",
            Adapter::S3VirgeVx => "svga_s3virgevx",
            Adapter::Verite => "svga_verite",
            Adapter::Et4000 => "svga_et4000",
            Adapter::Voodoo3 => "svga_voodoo3",
            Adapter::Banshee => "svga_banshee",
            Adapter::AtiRage => "svga_ati_3drage",
            Adapter::AtiRage2 => "svga_ati_3drage2",
            Adapter::ToadForce => "svga_toadforce",
            Adapter::Vga => "vga",
            Adapter::Ega => "ega",
            Adapter::Cga => "cga",
            Adapter::Hercules => "hercules",
            Adapter::Tandy => "tandy",
            Adapter::Pcjr => "pcjr",
        }
    }

    /// The adapter as the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            Adapter::Svga => "Super VGA (VESA)",
            Adapter::S3 => "S3 Trio64",
            Adapter::S3Virge => "S3 ViRGE (3D)",
            Adapter::S3VirgeVx => "S3 ViRGE/VX (3D)",
            Adapter::Verite => "Rendition Vérité (3D)",
            Adapter::Et4000 => "Tseng ET4000 (HiColor)",
            Adapter::Voodoo3 => "3dfx Voodoo3 (3D)",
            Adapter::Banshee => "3dfx Voodoo Banshee (3D)",
            Adapter::AtiRage => "ATI 3D RAGE (3D)",
            Adapter::AtiRage2 => "ATI 3D RAGE II (3D)",
            Adapter::ToadForce => "ToadForce",
            Adapter::Vga => "VGA",
            Adapter::Ega => "EGA",
            Adapter::Cga => "CGA",
            Adapter::Hercules => "Hercules (mono)",
            Adapter::Tandy => "Tandy 1000",
            Adapter::Pcjr => "IBM PCjr",
        }
    }

    /// The adapter's name as the built-in Windows gives it: DirectDraw's
    /// GetDeviceIdentifier, Direct3D 8's GetAdapterIdentifier and the
    /// DeviceDesc of its key under HKLM\Enum. That is the settings
    /// window's name without its " (3D)". It is Latin-1 text, which
    /// `dosstr::to_bytes` makes the ANSI code page's bytes.
    pub fn windows_name(self) -> &'static str {
        let name = self.describe();
        name.strip_suffix(" (3D)").unwrap_or(name)
    }

    /// Whether the BIOS has the VESA extensions (INT 10h AH=4Fh).
    pub fn has_vbe(self) -> bool {
        matches!(self, Adapter::Svga | Adapter::Et4000 | Adapter::Verite)
            || self.is_s3()
            || self.is_banshee()
            || self.is_mach64()
            || self.is_toadforce()
    }

    /// Whether the BIOS lists the VESA modes a user adds
    /// (`vesa_setup::VesaSetup`): on the Super VGA, and on the cards that
    /// show its modes from its memory beside their own. The others are
    /// copies of chips with 1 or 4 MB, whose BIOSes had lists of their own
    /// and whose registers describe the modes.
    pub fn takes_vesa_modes(self) -> bool {
        self == Adapter::Svga || self.is_banshee() || self.is_toadforce()
    }

    /// Whether the adapter is the ToadForce, the card in `toadforce`.
    pub fn is_toadforce(self) -> bool {
        self == Adapter::ToadForce
    }

    /// Whether the adapter is one of ATI's mach64 GTs, the card in
    /// `mach64`.
    pub fn is_mach64(self) -> bool {
        matches!(self, Adapter::AtiRage | Adapter::AtiRage2)
    }

    /// Whether the adapter is a 3dfx Banshee or Voodoo3, the card in
    /// `voodoo::banshee`.
    pub fn is_banshee(self) -> bool {
        matches!(self, Adapter::Voodoo3 | Adapter::Banshee)
    }

    /// The 3dfx board the adapter is, if it is one.
    pub fn voodoo_board(self) -> Option<crate::voodoo::Board> {
        match self {
            Adapter::Voodoo3 => Some(crate::voodoo::Board::Voodoo3),
            Adapter::Banshee => Some(crate::voodoo::Board::Banshee),
            _ => None,
        }
    }

    /// Whether the adapter is one of S3's chips: the Trio64's registers
    /// and hardware cursor, and PCI.
    pub fn is_s3(self) -> bool {
        matches!(self, Adapter::S3 | Adapter::S3Virge | Adapter::S3VirgeVx)
    }

    /// Whether the adapter is the Rendition Vérité.
    pub fn is_verite(self) -> bool {
        self == Adapter::Verite
    }

    /// Whether the adapter is the Tseng ET4000.
    pub fn is_et4000(self) -> bool {
        self == Adapter::Et4000
    }

    /// Whether the adapter is a ViRGE, with the ViRGE's engines.
    pub fn is_virge(self) -> bool {
        matches!(self, Adapter::S3Virge | Adapter::S3VirgeVx)
    }

    /// The bits a pixel of the built-in Windows' True Color desktop on
    /// this card: 24 (packed) on an S3 ViRGE, whose VESA BIOS has that
    /// instead of 32, and 32 on the others. 3dfx's Banshee and Voodoo3
    /// driver lists desktops of 8, 16 and 32 bits a pixel, and no 24,
    /// though the card can show one; the ToadForce has no 24-bit format.
    pub fn true_color_bits(self) -> u32 {
        if self.is_virge() { 24 } else { 32 }
    }

    /// Whether the BIOS has the VGA's functions: the display combination
    /// code (INT 10h AH=1Ah), the state information (AH=1Bh) and the DAC.
    pub fn vga_bios(self) -> bool {
        matches!(self, Adapter::Svga | Adapter::Vga | Adapter::Et4000 | Adapter::Verite)
            || self.is_s3()
            || self.is_banshee()
            || self.is_mach64()
            || self.is_toadforce()
    }

    /// Whether the BIOS has the EGA's functions: the palette registers
    /// (INT 10h AH=10h), the character generator (AH=11h) and the
    /// configuration (AH=12h).
    pub fn ega_bios(self) -> bool {
        !matches!(self, Adapter::Cga | Adapter::Hercules | Adapter::Tandy | Adapter::Pcjr)
    }

    /// Whether the adapter works as a CGA does: a 6845 at 3D4h, the CGA's
    /// modes and colours, and no EGA or VGA registers.
    pub fn cga_like(self) -> bool {
        matches!(self, Adapter::Cga | Adapter::Tandy | Adapter::Pcjr)
    }

    /// Whether the video is the PCjr's video gate array (or the Tandy
    /// 1000's copy of it), which shows system memory.
    pub fn gate_array(self) -> bool {
        matches!(self, Adapter::Tandy | Adapter::Pcjr)
    }

    /// Whether the adapter only has a monochrome monitor's modes: the text
    /// mode 7 (and graphics the BIOS doesn't know).
    pub fn mono_only(self) -> bool {
        self == Adapter::Hercules
    }

    /// Whether the BIOS sets standard mode `mode` (INT 10h AH=00h).
    pub fn supports_mode(self, mode: u8) -> bool {
        match self {
            Adapter::Hercules => mode == 0x07,
            Adapter::Cga => mode <= 0x06,
            Adapter::Tandy | Adapter::Pcjr => matches!(mode, 0x00..=0x06 | 0x08..=0x0A),
            Adapter::Ega => matches!(mode, 0x00..=0x06 | 0x0D | 0x0E | 0x10),
            // Tseng's text with 132 columns, 80x60 and 100x40, 800x600 and
            // 1024x768 in 16 colours, and 640x350 to 1024x768 in 256.
            Adapter::Et4000 => matches!(mode, 0x00..=0x07 | 0x0D..=0x13 | 0x22..=0x24 | 0x26 | 0x29 | 0x2A | 0x2D..=0x30 | 0x37 | 0x38),
            _ => matches!(mode, 0x00..=0x07 | 0x0D..=0x13),
        }
    }
}

/// The display adapter and the monitor on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoSetup {
    pub adapter: Adapter,
    /// A monochrome monitor (`monochrome`): a VGA's analog one, which only
    /// shows shades of grey, or the IBM Monochrome Display on an EGA, which
    /// only takes the monochrome modes. A Hercules card always has one; a
    /// CGA's colour monitor shows a monochrome look only.
    pub mono_monitor: bool,
}

impl VideoSetup {
    /// Whether programs see a monochrome display.
    pub fn mono(self) -> bool {
        self.adapter.mono_only() || self.mono_monitor
    }

    /// Whether the BIOS sets standard mode `mode` (INT 10h AH=00h): an EGA
    /// on a monochrome monitor has modes 07h and 0Fh only.
    pub fn supports_mode(self, mode: u8) -> bool {
        match self.adapter {
            Adapter::Ega if self.mono_monitor => matches!(mode, 0x07 | 0x0F),
            adapter => adapter.supports_mode(mode),
        }
    }

    /// The mode the machine starts in and the DOS prompt runs in: 80x25
    /// text, in colour (3) or monochrome (7).
    pub fn prompt_mode(self) -> u8 {
        if self.mono() { 0x07 } else { 0x03 }
    }
}
