//! STREAMCI.DLL, Windows 98 SE's streaming class installer (file
//! version 5.0.2020.1). DirectX 9.0c's setup leaves RunOnce commands
//! for it: one `rundll32.exe streamci,StreamingDeviceSetup <device>,
//! GLOBAL,<class>,<inf>,<section>` for each broadcast codec (MPE,
//! STREAMIP, SLIP, CCDECODE, NABTSFEC and WSTCODEC). DirectX 8.1's
//! setup, which Devastation's runs, leaves the same six on the built-in
//! Windows, and without the DLL its first start showed RUNDLL32's box
//! for each.
//!
//! What it does is what `fixtures/probe-streamci-setup` shows on
//! Windows 98 SE, with DirectX 9.0c and without. StreamingDeviceSetup
//! reads its command as fields separated by commas: the device's GUID,
//! a reference string, the interface class's GUID, an INF and its
//! section, the last two optional. It registers a device interface of
//! the class on the software device enumerator (SWENUM), which keeps it
//! in the registry under
//! `System\CurrentControlSet\Control\DeviceClasses\{class}\
//! ##.#0000000000000000#{class}\#{device}&<reference>`, the GUIDs in
//! small letters: the key's SymbolicLink, `Control\Linked` = 1, and the
//! parent key's DeviceInstance and RefCount. With an INF it can read,
//! it makes the key's `Device Parameters` key and writes the section's
//! HKR AddReg lines there, HKR standing for it. That is the codec's
//! KSPROXY class and friendly name, and for MPE and SLIP its merit.
//! Here the section's other AddReg lines and its DelReg lines run too;
//! the probe's sections had none whose effect it could see (#4892).
//! Each call the probe saw return showed no box, returned 1 in EAX and
//! took its four arguments off the stack.
//!
//! With fewer than three fields, nothing is registered and the last
//! error is ERROR_NOT_ENOUGH_MEMORY (8). With more than five, a device
//! or class that isn't a GUID in braces, and in the probe's two other
//! refused lines (`,,` in the reference's place of a five-field line,
//! and a blank after every comma), nothing is registered and the last
//! error stays as it was. Otherwise the last error is 0, whether the
//! INF and section are there or not. A call for an interface that
//! is there writes the same values again, which changes nothing.
//!
//! What Windows' own drivers do then isn't done here: SWENUM makes a
//! device node for the device (HKLM\Enum\SW, its list under SWENUM's
//! driver key and the ASD\Prob values), Plug and Play installs a driver
//! for it from the INF that matches its hardware ID (a Media class key
//! for the codec's kernel driver), and in the probe each new made-up
//! device's interface was unlinked by the next call, its class's
//! RefCount dropped. The built-in Windows loads no kernel drivers, so
//! it has no devices for them. Nor does it follow two other outcomes
//! the probe saw, whose cause wasn't looked into: after its keys were
//! deleted, MPE's line didn't register MPE's interface again, and a
//! new device of the BDA receivers' class with MPE's INF didn't return
//! in 40 minutes. Here both register as the others do. #4892 has
//! these.
//!
//! The probe stopped at that call, so these choices rest on no evidence
//! yet (#4892): empty fields are skipped wherever they are (`,,` in the
//! reference's place gives what the probe saw), so an empty section or
//! a trailing comma counts as none; a blank is refused only where a
//! GUID is read; the reference string is used as it is, a backslash
//! included; an INF named without its folder is looked for as
//! SetupOpenInfFileA looks for it. StreamingDeviceSetupA does what
//! StreamingDeviceSetup does (Windows 98 SE's export table gives both
//! the same address); StreamingDeviceSetupW does nothing and returns 0;
//! StreamingDeviceClassInstaller, which no program is known to call,
//! leaves every request to SETUPAPI's default.

use super::com::Guid;
use super::registry::{self, HKEY_LOCAL_MACHINE, Open, REG_DWORD, REG_SZ};
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "STREAMCI.DLL",
    base: 0xBF2A_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: &[],
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, with Windows 98 SE's ordinals. Append only (see
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("StreamingDeviceClassInstaller", 1, 3, class_installer),
    stdcall("StreamingDeviceSetup", 2, 4, device_setup),
    stdcall("StreamingDeviceSetupA", 3, 4, device_setup),
    stdcall("StreamingDeviceSetupW", 4, 4, device_setup_w),
];

const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;

/// Where the device interfaces are kept, under HKEY_LOCAL_MACHINE.
const DEVICE_CLASSES: &str = "System\\CurrentControlSet\\Control\\DeviceClasses";
/// SWENUM's own device instance, of which the interfaces are.
const SWENUM_INSTANCE: &str = "ROOT\\SWENUM\\0000";
/// The longest command read.
const MAX_COMMAND: usize = 4096;

/// What a StreamingDeviceSetup command asks for.
#[derive(Debug, PartialEq)]
struct Command {
    device: Guid,
    reference: String,
    class: Guid,
    inf: Option<String>,
    section: Option<String>,
}

/// Why a command registers nothing.
#[derive(Debug, PartialEq)]
enum Refused {
    /// Fewer than three fields: ERROR_NOT_ENOUGH_MEMORY.
    TooFew,
    /// More than five fields, or a device or class that isn't a GUID:
    /// the last error as it was.
    Malformed,
}

/// The command's fields: split at commas, empty fields skipped, blanks
/// kept.
fn parse(text: &str) -> Result<Command, Refused> {
    let fields: Vec<&str> = text.split(',').filter(|f| !f.is_empty()).collect();
    if fields.len() < 3 {
        return Err(Refused::TooFew);
    }
    if fields.len() > 5 {
        return Err(Refused::Malformed);
    }
    let device = Guid::parse(fields[0]).ok_or(Refused::Malformed)?;
    let class = Guid::parse(fields[2]).ok_or(Refused::Malformed)?;
    Ok(Command {
        device,
        reference: fields[1].to_string(),
        class,
        inf: fields.get(3).map(|s| s.to_string()),
        section: fields.get(4).map(|s| s.to_string()),
    })
}

/// A GUID in braces in small letters, as SWENUM names its keys.
fn lower(guid: &Guid) -> String {
    guid.to_string().to_ascii_lowercase()
}

/// The paths, under HKEY_LOCAL_MACHINE, of the class's key of SWENUM's
/// interfaces and of the command's interface in it, and the interface's
/// symbolic link.
fn interface_paths(command: &Command) -> (String, String, String) {
    let class = lower(&command.class);
    let device = lower(&command.device);
    let parent = format!("{DEVICE_CLASSES}\\{class}\\##.#0000000000000000#{class}");
    let name = format!("{device}&{}", command.reference);
    let key = format!("{parent}\\#{name}");
    let link = format!("\\\\.\\0000000000000000#{class}\\{name}");
    (parent, key, link)
}

fn text(s: &str) -> Vec<u8> {
    let mut data = crate::dosstr::to_bytes(s);
    data.push(0);
    data
}

/// Registers the command's interface as SWENUM does: its key, link and
/// Linked flag, and the parent key's DeviceInstance and RefCount, here
/// the number of interfaces registered under it, as nothing unlinks
/// them. Returns the interface's key.
fn register_interface(cpu: &mut Cpu, command: &Command) -> Option<u32> {
    let Open::Key(machine) = registry::get(cpu).open(HKEY_LOCAL_MACHINE, 0) else {
        return None;
    };
    let (parent_path, key_path, link) = interface_paths(command);
    let reg = registry::get(cpu);
    let (parent, _) = reg.create(machine, &parent_path);
    if reg.value(parent, "DeviceInstance").is_none() {
        reg.set_value(parent, "DeviceInstance", REG_SZ, text(SWENUM_INSTANCE));
    }
    let (key, made) = reg.create(machine, &key_path);
    if made {
        let count = reg
            .value(parent, "RefCount")
            .and_then(|v| {
                v.data
                    .get(..4)
                    .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            })
            .unwrap_or(0);
        reg.set_value(
            parent,
            "RefCount",
            REG_DWORD,
            (count + 1).to_le_bytes().to_vec(),
        );
    }
    reg.set_value(key, "SymbolicLink", REG_SZ, text(&link));
    let (control, _) = reg.create(key, "Control");
    reg.set_value(control, "Linked", REG_DWORD, 1u32.to_le_bytes().to_vec());
    Some(key)
}

/// StreamingDeviceSetup(hwnd, hinst, command, show), a RUNDLL32 entry
/// point: registers the device interface the command names and installs
/// the INF's section into its Device Parameters key (see the module's
/// notes). EAX is 1 whatever happens.
fn device_setup(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let bytes = if args[2] == 0 {
        Vec::new()
    } else {
        cpu.bus.guest_read_asciiz(args[2], MAX_COMMAND)
    };
    let line = crate::dosstr::from_bytes(&bytes);
    let command = match parse(&line) {
        Ok(command) => command,
        Err(Refused::TooFew) => {
            super::set_last_error(cpu, ERROR_NOT_ENOUGH_MEMORY);
            return Some(1);
        }
        Err(Refused::Malformed) => return Some(1),
    };
    cpu.bus
        .log_string(&format!("[W32] STREAMCI: StreamingDeviceSetup {line}"));
    if let Some(key) = register_interface(cpu, &command)
        && let Some(inf) = &command.inf
    {
        super::setupapi::install_to_key(cpu, inf, command.section.as_deref(), |cpu| {
            registry::get(cpu).create(key, "Device Parameters").0
        });
    }
    super::set_last_error(cpu, 0);
    Some(1)
}

/// StreamingDeviceSetupW(hwnd, hinst, command, show): nothing, with 0
/// in EAX, unprobed (#4892).
fn device_setup_w(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(0)
}

/// StreamingDeviceClassInstaller(function, set, device):
/// ERROR_DI_DO_DEFAULT for every request, unprobed (#4892).
fn class_installer(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(ERROR_DI_DO_DEFAULT)
}

/// The class installer's answer for what it leaves to SETUPAPI.
const ERROR_DI_DO_DEFAULT: u32 = 0xE000_020E;

#[cfg(test)]
mod tests {
    use super::*;

    const MPE: &str = "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,\
        {FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},C:\\WINDOWS\\INF\\mpe.inf,BDAcodec";

    #[test]
    fn a_runonce_line_names_the_device_class_inf_and_section() {
        let command = parse(MPE).unwrap();
        assert_eq!(command.reference, "GLOBAL");
        assert_eq!(command.inf.as_deref(), Some("C:\\WINDOWS\\INF\\mpe.inf"));
        assert_eq!(command.section.as_deref(), Some("BDAcodec"));
        let (parent, key, link) = interface_paths(&command);
        assert_eq!(
            parent,
            "System\\CurrentControlSet\\Control\\DeviceClasses\\\
             {fd0a5af4-b41d-11d2-9c95-00c04f7971e0}\\\
             ##.#0000000000000000#{fd0a5af4-b41d-11d2-9c95-00c04f7971e0}"
        );
        assert_eq!(
            key,
            format!("{parent}\\#{{8e60217d-a2ee-47f8-b0c5-0f44c55f66dc}}&GLOBAL")
        );
        assert_eq!(
            link,
            "\\\\.\\0000000000000000#{fd0a5af4-b41d-11d2-9c95-00c04f7971e0}\\\
             {8e60217d-a2ee-47f8-b0c5-0f44c55f66dc}&GLOBAL"
        );
    }

    #[test]
    fn short_and_long_commands_are_refused() {
        assert_eq!(parse(""), Err(Refused::TooFew));
        assert_eq!(
            parse("{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL"),
            Err(Refused::TooFew)
        );
        assert_eq!(parse(&format!("{MPE},more")), Err(Refused::Malformed));
        // A blank before a GUID spoils it.
        assert_eq!(parse(&MPE.replace(",{", ", {")), Err(Refused::Malformed));
    }

    #[test]
    fn empty_fields_are_skipped() {
        // Its reference string gone, the class's field holds the INF.
        let line = "{0D51C1A0-0001-4C11-9A00-000000000009},,\
            {6A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D},C:\\WINDOWS\\INF\\mpe.inf,BDAcodec";
        assert_eq!(parse(line), Err(Refused::Malformed));
        let three = parse(
            "{8E60217D-A2EE-47f8-B0C5-0F44C55F66DC},GLOBAL,\
            {FD0A5AF4-B41D-11d2-9C95-00C04F7971E0},,",
        )
        .unwrap();
        assert_eq!((three.inf, three.section), (None, None));
    }
}
