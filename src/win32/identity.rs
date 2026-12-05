//! The display adapter's identity as the built-in Windows reports it:
//! the driver's name and version, the adapter's name and its PCI IDs,
//! which DirectDraw's GetDeviceIdentifier, Direct3D 8's
//! GetAdapterIdentifier and the display adapter's keys in the registry
//! give. EnumDisplayDevicesA names the adapter after a preset's card, and
//! otherwise as Windows 98's standard driver does, and OpenGL's
//! GL_VENDOR and GL_RENDERER name a preset's card.
//!
//! A ToadForce reports a preset by default: the identity of a real card
//! of its time that has what the ToadForce has (hardware transform and
//! lighting, no shaders, 64 MB). Many games choose their renderer by the
//! vendor and device IDs, and give an unknown vendor, such as the
//! ToadForce's 1234h, their software renderer or none. With
//! `toadforce_identity=toadforce` it reports its own. A preset changes
//! only the names and IDs the built-in Windows gives. The card's PCI
//! configuration space keeps its own IDs, which a booted Windows matches
//! a driver on, and the capabilities and OpenGL extensions stay the
//! card's.

use crate::cpu::Cpu;

/// The identity a ToadForce reports (`toadforce_identity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToadForceIdentity {
    /// The card's own: vendor 1234h, device 7F01h.
    Own,
    /// An NVIDIA GeForce4 MX 440 (NV17) on NVIDIA's last driver for
    /// Windows 98 and Me: the default, as games of 1998 to 2005 know
    /// NVIDIA's cards and give this class its hardware renderer.
    #[default]
    GeForce4Mx,
}

impl ToadForceIdentity {
    pub const ALL: [ToadForceIdentity; 2] = [ToadForceIdentity::Own, ToadForceIdentity::GeForce4Mx];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|i| s.trim().eq_ignore_ascii_case(i.name()))
    }

    /// The setting's value.
    pub fn name(self) -> &'static str {
        match self {
            ToadForceIdentity::Own => "toadforce",
            ToadForceIdentity::GeForce4Mx => "geforce4_mx",
        }
    }

    /// The identity as the settings window shows it.
    pub fn describe(self) -> &'static str {
        match self {
            ToadForceIdentity::Own => "ToadForce (its own)",
            ToadForceIdentity::GeForce4Mx => "GeForce4 MX 440",
        }
    }

    /// The identity this preset reports, or None for the card's own.
    pub fn preset(self) -> Option<Identity> {
        match self {
            ToadForceIdentity::Own => None,
            // PCI 10DEh:0171h, NV17 revision A3. Its driver is
            // ForceWare 81.98, version 4.14.10.8198, whose display
            // driver on Windows 98 is NVDISP.DRV. No board maker's
            // subsystem ID is claimed.
            ToadForceIdentity::GeForce4Mx => Some(Identity {
                driver: "nvdisp.drv",
                description: "NVIDIA GeForce4 MX 440",
                manufacturer: "NVIDIA",
                version: [4, 14, 10, 8198],
                pci: Some(Pci {
                    vendor: 0x10DE,
                    device: 0x0171,
                    subsystem: 0,
                    revision: 0xA3,
                }),
            }),
        }
    }
}

/// An adapter's PCI IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pci {
    pub vendor: u16,
    pub device: u16,
    /// The subsystem's vendor (low word) and ID (high word), as
    /// register 2Ch has them.
    pub subsystem: u32,
    pub revision: u8,
}

impl Pci {
    /// The IDs as the configuration space's registers have them: the
    /// vendor and device (00h), the subsystem (2Ch) and the revision.
    pub fn registers(self) -> (u32, u32, u8) {
        (
            u32::from(self.device) << 16 | u32::from(self.vendor),
            self.subsystem,
            self.revision,
        )
    }
}

/// The display adapter's identity as the built-in Windows reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The display driver's file name.
    pub driver: &'static str,
    /// The adapter's name, in Latin-1 (`dosstr::to_bytes` makes it the
    /// ANSI code page's bytes).
    pub description: &'static str,
    /// The manufacturer, as the device's key in the registry names it.
    pub manufacturer: &'static str,
    /// The driver's version: product, version, subversion and build.
    pub version: [u16; 4],
    /// The PCI IDs, for an adapter on the PCI bus.
    pub pci: Option<Pci>,
}

impl Identity {
    /// The driver's version as DDDEVICEIDENTIFIER's and
    /// D3DADAPTER_IDENTIFIER's LARGE_INTEGER has it: (low part, high
    /// part).
    pub fn version_parts(&self) -> (u32, u32) {
        let [product, version, subversion, build] = self.version.map(u32::from);
        (subversion << 16 | build, product << 16 | version)
    }

    /// The device identifier GUID, which is the driver's and the chip's:
    /// Direct3D's for the adapter, with the device ID in it.
    pub fn guid(&self) -> [u32; 4] {
        let device = self.pci.map_or(0, |p| u32::from(p.device));
        [0xD7B7_1E3E, 0x11CF_4A29 ^ device, 0xA000_9A8E, 0x35C9_FB0B]
    }
}

/// Windows 98's own display driver and its version, 4.10.0.1998, which
/// the built-in Windows gives an adapter with no preset.
const OWN_DRIVER: &str = "display.drv";
const OWN_VERSION: [u16; 4] = [4, 10, 0, 1998];

/// OpenGL's GL_VENDOR and GL_RENDERER for a ToadForce with a preset, as
/// the preset card's driver gives them: the chip, the bus and the
/// processor's extensions the driver uses. None for the card's own.
pub fn gl_names(cpu: &Cpu) -> Option<(&'static str, String)> {
    let preset = preset(cpu)?;
    let chip = preset
        .description
        .strip_prefix("NVIDIA ")
        .unwrap_or(preset.description);
    // The ToadForce is on the PCI bus.
    let mut renderer = format!("{chip}/PCI");
    if cpu.model.has_sse() {
        renderer.push_str("/SSE");
    }
    if cpu.model.has_3dnow() {
        renderer.push_str("/3DNOW!");
    }
    Some(("NVIDIA Corporation", renderer))
}

/// The display adapter's identity: a ToadForce's preset, or the
/// adapter's own name and IDs.
pub fn of(cpu: &Cpu) -> Identity {
    preset(cpu).unwrap_or_else(|| Identity {
        driver: OWN_DRIVER,
        description: cpu.bus.vga.adapter.windows_name(),
        manufacturer: "(Standard display types)",
        version: OWN_VERSION,
        pci: own_pci(cpu),
    })
}

/// The preset identity the display adapter reports, if it is a ToadForce
/// with one.
pub fn preset(cpu: &Cpu) -> Option<Identity> {
    if !cpu.bus.vga.adapter.is_toadforce() {
        return None;
    }
    cpu.bus.toadforce_identity.preset()
}

/// The display adapter's own PCI IDs, from its configuration space,
/// which games' drivers look at to work round a card's quirks: a
/// Banshee's or Voodoo3's, an S3's and a ToadForce's. The built-in
/// DirectDraw gives the Vérité's and the mach64's none.
fn own_pci(cpu: &Cpu) -> Option<Pci> {
    let adapter = *cpu.bus.vga.adapter;
    if !(super::screen::is_card(cpu) || adapter.is_s3() || adapter.is_toadforce()) {
        return None;
    }
    let (ids, subsystem, revision) = cpu.bus.display_pci_ids()?;
    Some(Pci {
        vendor: ids as u16,
        device: (ids >> 16) as u16,
        subsystem,
        revision,
    })
}

/// Write the identity at `at` as DirectDraw's DDDEVICEIDENTIFIER and
/// Direct3D 8's D3DADAPTER_IDENTIFIER8 have it, which share a layout:
/// the driver and the description (512 bytes each), the driver's
/// version, the vendor, device, subsystem and revision, and the device
/// identifier. The caller has zeroed the structure.
pub fn write(cpu: &mut Cpu, at: u32) {
    write_with_numbers_at(cpu, at, 1024);
}

/// Write the identity at `at` as [`write`] does, with the numbers (the
/// driver's version and what follows it) `numbers` bytes on: 1024 in
/// DDDEVICEIDENTIFIER and D3DADAPTER_IDENTIFIER8, 1056 in
/// D3DADAPTER_IDENTIFIER9, which has the device's name between.
pub fn write_with_numbers_at(cpu: &mut Cpu, at: u32, numbers: u32) {
    let identity = of(cpu);
    cpu.bus.guest_write_bytes(at, identity.driver.as_bytes());
    // In the ANSI code page, as the registry has it: the Vérité's é is
    // one byte, E9h.
    let name = crate::dosstr::to_bytes(identity.description);
    cpu.bus
        .guest_write_bytes(at + 512, &name[..name.len().min(511)]);
    let (low, high) = identity.version_parts();
    let at = at + numbers;
    cpu.bus.guest_write_32(at, low);
    cpu.bus.guest_write_32(at + 4, high);
    if let Some(pci) = identity.pci {
        cpu.bus.guest_write_32(at + 8, pci.vendor.into());
        cpu.bus.guest_write_32(at + 12, pci.device.into());
        cpu.bus.guest_write_32(at + 16, pci.subsystem);
        cpu.bus.guest_write_32(at + 20, pci.revision.into());
    }
    for (i, w) in identity.guid().iter().enumerate() {
        cpu.bus.guest_write_32(at + 24 + 4 * i as u32, *w);
    }
}
