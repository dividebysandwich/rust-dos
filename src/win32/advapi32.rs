//! ADVAPI32.DLL: of what Windows 95 has, the registry's functions
//! (registry.rs has the registry itself), GetUserNameA, and the security
//! and service functions, which it has only as stubs that fail (or, for
//! a security descriptor's, succeed without doing anything).
//!
//! The registry's functions return an error code, which they don't make
//! the last error. Their W forms are stubs that return 0 and make the
//! last error ERROR_CALL_NOT_IMPLEMENTED, as Windows 95's do.

use super::registry::{
    self, HKEY_CLASSES_ROOT, HKEY_DYN_DATA, HKEY_LOCAL_MACHINE, Open, REG_EXPAND_SZ, REG_SZ,
};
use super::stubs::{Api, Conv, Dll};
use crate::cpu::Cpu;

pub static DLL: Dll = Dll {
    name: "ADVAPI32.DLL",
    base: 0xBFEC_0000,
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

/// One of the functions Windows 95 and 98 export as their shared stub
/// for what they don't implement, as KERNEL32's `shared` describes them:
/// the low four bits of `stub` are the number of arguments, and the high
/// four say what it returns, 120 (ERROR_CALL_NOT_IMPLEMENTED) for Eh.
const fn shared(name: &'static str, ordinal: u16, stub: u8) -> Api {
    let handler: super::stubs::Handler = match stub >> 4 {
        0 => not_implemented,
        1 => succeeds_not_implemented,
        0xE => returns_not_implemented,
        _ => panic!("no shared stub returns that"),
    };
    stdcall(name, ordinal, stub & 0xF, handler)
}

/// The functions. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("InitializeSecurityDescriptor", 159, 2, succeeds_not_implemented),
    stdcall("SetSecurityDescriptorDacl", 286, 4, succeeds_not_implemented),
    stdcall("InitializeAcl", 158, 3, not_implemented),
    stdcall("RegOpenKeyA", 238, 3, reg_open_key),
    stdcall("RegOpenKeyExA", 239, 5, reg_open_key_ex),
    stdcall("RegCreateKeyA", 219, 3, reg_create_key),
    stdcall("RegCreateKeyExA", 220, 9, reg_create_key_ex),
    stdcall("RegCloseKey", 216, 1, reg_close_key),
    stdcall("RegQueryValueA", 246, 4, reg_query_value),
    stdcall("RegQueryValueExA", 247, 6, reg_query_value_ex),
    stdcall("RegSetValueA", 258, 5, reg_set_value),
    stdcall("RegSetValueExA", 259, 6, reg_set_value_ex),
    stdcall("RegDeleteKeyA", 223, 2, reg_delete_key),
    stdcall("RegDeleteValueA", 225, 2, reg_delete_value),
    stdcall("RegEnumKeyA", 227, 4, reg_enum_key),
    stdcall("RegEnumKeyExA", 228, 8, reg_enum_key_ex),
    stdcall("RegEnumValueA", 231, 8, reg_enum_value),
    stdcall("RegQueryInfoKeyA", 242, 12, reg_query_info_key),
    stdcall("RegFlushKey", 233, 1, reg_flush_key),
    stdcall("RegConnectRegistryA", 217, 3, reg_connect_registry),
    stdcall("GetUserNameA", 153, 2, get_user_name),
    stdcall("RegOpenKeyW", 241, 3, reg_not_implemented),
    stdcall("RegOpenKeyExW", 240, 5, reg_not_implemented),
    stdcall("RegCreateKeyW", 222, 3, reg_not_implemented),
    stdcall("RegCreateKeyExW", 221, 9, reg_not_implemented),
    stdcall("RegQueryValueW", 249, 4, reg_not_implemented),
    stdcall("RegQueryValueExW", 248, 6, reg_not_implemented),
    stdcall("RegSetValueW", 261, 5, reg_not_implemented),
    stdcall("RegSetValueExW", 260, 6, reg_not_implemented),
    stdcall("RegDeleteKeyW", 224, 2, reg_not_implemented),
    stdcall("RegDeleteValueW", 226, 2, reg_not_implemented),
    stdcall("RegEnumKeyW", 230, 4, reg_not_implemented),
    stdcall("RegEnumKeyExW", 229, 8, reg_not_implemented),
    stdcall("RegEnumValueW", 232, 8, reg_not_implemented),
    stdcall("RegQueryInfoKeyW", 243, 12, reg_not_implemented),
    stdcall("RegConnectRegistryW", 218, 3, reg_not_implemented),
    stdcall("GetUserNameW", 154, 2, not_implemented),
    stdcall("OpenProcessToken", 199, 3, not_implemented),
    stdcall("LookupPrivilegeValueA", 178, 3, not_implemented),
    stdcall("AdjustTokenPrivileges", 11, 6, not_implemented),
    stdcall("OpenSCManagerA", 200, 3, not_implemented),
    stdcall("SetSecurityDescriptorOwner", 288, 3, succeeds_not_implemented),
    stdcall("AllocateAndInitializeSid", 12, 11, not_implemented),
    stdcall("FreeSid", 102, 1, not_implemented),
    stdcall("EqualSid", 100, 2, not_implemented),
    stdcall("GetTokenInformation", 148, 5, not_implemented),
    stdcall("OpenThreadToken", 204, 4, not_implemented),
    // The Registry Editor, C:\WINDOWS\REGEDIT.EXE: its work (regedit.rs).
    stdcall("RegeditMain", 0, 1, super::regedit::main),
    // Windows Installer's MSIEXEC.EXE calls it; Windows 98 fails it.
    stdcall("SetThreadToken", 296, 2, not_implemented),
    // C:\WINDOWS\SYSTEM\REGSVR32.EXE: its work (regsvr32.rs).
    stdcall("Regsvr32Main", 0, 2, super::regsvr32::main),
    // Windows 98 has it only as a stub that says the text isn't Unicode:
    // the DirectX 8.1 setup that Devastation's runs reads its INF files
    // as ANSI then.
    stdcall("IsTextUnicode", 163, 3, not_implemented),
    // Windows 98 has no file security and no services: these are stubs
    // there too. The setup library of DirectX 8.1 imports them, and
    // calls GetFileSecurityA before it replaces a file.
    stdcall("GetFileSecurityA", 115, 5, not_implemented),
    stdcall("SetFileSecurityA", 278, 3, not_implemented),
    stdcall("OpenServiceA", 202, 3, not_implemented),
    stdcall("CreateServiceA", 48, 13, not_implemented),
    stdcall("DeleteService", 90, 1, not_implemented),
    stdcall("CloseServiceHandle", 36, 1, not_implemented),
    stdcall("ChangeServiceConfigA", 31, 11, not_implemented),
    stdcall("QueryServiceConfigA", 208, 4, not_implemented),
    stdcall("LockServiceDatabase", 167, 1, not_implemented),
    stdcall("UnlockServiceDatabase", 304, 1, not_implemented),
    // Windows 9x's checks of security data, stubs as on Windows 95: the
    // descriptor is valid whatever it holds, and the rest return 0, all
    // with ERROR_CALL_NOT_IMPLEMENTED. Devastation's copy protection
    // calls IsValidSecurityDescriptor as the game starts.
    stdcall("IsValidSecurityDescriptor", 165, 1, succeeds_not_implemented),
    stdcall("IsValidSid", 166, 1, not_implemented),
    stdcall("IsValidAcl", 164, 1, not_implemented),
    stdcall("GetSecurityDescriptorLength", 134, 1, not_implemented),
    stdcall("GetLengthSid", 118, 1, not_implemented),
    // A stub on Windows 98 SE, as SetFileSecurityA is. The InstallShield
    // 7 launcher of Devastation's v390 patch imports it, and its UPX stub
    // exits when GetProcAddress doesn't find it.
    stdcall("SetFileSecurityW", 279, 3, not_implemented),
    // A stub on Windows 98, as the other account functions are. The
    // Setup Factory 7 runtime (IRSETUP.EXE) of Rockman X8's setup
    // imports it, and its UPX stub exits when GetProcAddress doesn't
    // find it.
    stdcall("LookupAccountSidA", 172, 7, not_implemented),
    // More of Windows 98's service stubs, which the same runtime imports.
    stdcall("EnumServicesStatusA", 97, 8, not_implemented),
    stdcall("QueryServiceStatus", 213, 2, not_implemented),
    stdcall("StartServiceA", 298, 3, not_implemented),
    stdcall("ControlService", 37, 3, not_implemented),
    stdcall("GetServiceDisplayNameA", 140, 4, not_implemented),
    // The Java bootstrapper in My Amazing Human Body looks this up.
    // Windows 98 SE leaves both outputs alone and sets error 120
    // (tests/win32/data/win98-descriptor-control.txt).
    stdcall("GetSecurityDescriptorControl", 131, 3, not_implemented),
    // The rest of Windows 98 SE's stubs, with the byte each has in its
    // code (fixtures/probe-advapi32-stubs). The Java 1.5 installer of My
    // Amazing Human Body looks up the security functions of Windows NT
    // and gives up at the first that isn't there.
    shared("AbortSystemShutdownA", 1, 0x01),
    shared("AbortSystemShutdownW", 2, 0x01),
    shared("AccessCheck", 3, 0x08),
    shared("AccessCheckAndAuditAlarmA", 4, 0x0B),
    shared("AccessCheckAndAuditAlarmW", 5, 0x0B),
    shared("AddAccessAllowedAce", 6, 0x04),
    shared("AddAccessDeniedAce", 7, 0x04),
    shared("AddAce", 8, 0x05),
    shared("AddAuditAccessAce", 9, 0x06),
    shared("AdjustTokenGroups", 10, 0x06),
    shared("AllocateLocallyUniqueId", 13, 0x01),
    shared("AreAllAccessesGranted", 14, 0x02),
    shared("AreAnyAccessesGranted", 15, 0x02),
    shared("BackupEventLogA", 16, 0x02),
    shared("BackupEventLogW", 17, 0x02),
    shared("BuildExplicitAccessWithNameA", 18, 0x05),
    shared("BuildExplicitAccessWithNameW", 19, 0x05),
    shared("BuildImpersonateExplicitAccessWithNameA", 20, 0x06),
    shared("BuildImpersonateExplicitAccessWithNameW", 21, 0x06),
    shared("BuildImpersonateTrusteeA", 22, 0x02),
    shared("BuildImpersonateTrusteeW", 23, 0x02),
    shared("BuildSecurityDescriptorA", 24, 0xE9),
    shared("BuildSecurityDescriptorW", 25, 0xE9),
    shared("BuildTrusteeWithNameA", 26, 0x02),
    shared("BuildTrusteeWithNameW", 27, 0x02),
    shared("BuildTrusteeWithSidA", 28, 0x02),
    shared("BuildTrusteeWithSidW", 29, 0x02),
    shared("CancelOverlappedAccess", 30, 0xE1),
    shared("ChangeServiceConfigW", 32, 0x0B),
    shared("ClearEventLogA", 33, 0x02),
    shared("ClearEventLogW", 34, 0x02),
    shared("CloseEventLog", 35, 0x01),
    shared("ConvertAccessToSecurityDescriptorA", 38, 0xE5),
    shared("ConvertAccessToSecurityDescriptorW", 39, 0xE5),
    shared("ConvertSecurityDescriptorToAccessA", 40, 0xE7),
    shared("ConvertSecurityDescriptorToAccessNamedA", 41, 0xE7),
    shared("ConvertSecurityDescriptorToAccessNamedW", 42, 0xE7),
    shared("ConvertSecurityDescriptorToAccessW", 43, 0xE7),
    shared("CopySid", 44, 0x03),
    shared("CreatePrivateObjectSecurity", 45, 0x06),
    shared("CreateProcessAsUserA", 46, 0x0B),
    shared("CreateProcessAsUserW", 47, 0x0B),
    shared("CreateServiceW", 49, 0x0D),
    shared("DeleteAce", 89, 0x02),
    shared("DeregisterEventSource", 91, 0x01),
    shared("DestroyPrivateObjectSecurity", 92, 0x01),
    shared("DuplicateToken", 93, 0x03),
    shared("DuplicateTokenEx", 94, 0x06),
    shared("EnumDependentServicesA", 95, 0x06),
    shared("EnumDependentServicesW", 96, 0x06),
    shared("EnumServicesStatusW", 98, 0x08),
    shared("EqualPrefixSid", 99, 0x02),
    shared("FindFirstFreeAce", 101, 0x02),
    shared("GetAccessPermissionsForObjectA", 103, 0xE9),
    shared("GetAccessPermissionsForObjectW", 104, 0xE9),
    shared("GetAce", 105, 0x03),
    shared("GetAclInformation", 106, 0x04),
    shared("GetAuditedPermissionsFromAclA", 107, 0xE4),
    shared("GetAuditedPermissionsFromAclW", 108, 0xE4),
    shared("GetCurrentHwProfileA", 109, 0x01),
    shared("GetCurrentHwProfileW", 110, 0x01),
    shared("GetEffectiveRightsFromAclA", 111, 0xE3),
    shared("GetEffectiveRightsFromAclW", 112, 0xE3),
    shared("GetExplicitEntriesFromAclA", 113, 0xE3),
    shared("GetExplicitEntriesFromAclW", 114, 0xE3),
    shared("GetFileSecurityW", 116, 0x05),
    shared("GetKernelObjectSecurity", 117, 0x05),
    shared("GetMultipleTrusteeA", 119, 0x01),
    shared("GetMultipleTrusteeOperationA", 120, 0x01),
    shared("GetMultipleTrusteeOperationW", 121, 0x01),
    shared("GetMultipleTrusteeW", 122, 0x01),
    shared("GetNamedSecurityInfoA", 123, 0xE8),
    shared("GetNamedSecurityInfoExA", 124, 0xE9),
    shared("GetNamedSecurityInfoExW", 125, 0xE9),
    shared("GetNamedSecurityInfoW", 126, 0xE8),
    shared("GetNumberOfEventLogRecords", 127, 0x02),
    shared("GetOldestEventLogRecord", 128, 0x02),
    shared("GetOverlappedAccessResults", 129, 0xE4),
    shared("GetPrivateObjectSecurity", 130, 0x05),
    shared("GetSecurityDescriptorDacl", 132, 0x04),
    shared("GetSecurityDescriptorGroup", 133, 0x03),
    shared("GetSecurityDescriptorOwner", 135, 0x03),
    shared("GetSecurityDescriptorSacl", 136, 0x04),
    shared("GetSecurityInfo", 137, 0xE8),
    shared("GetSecurityInfoExA", 138, 0xE9),
    shared("GetSecurityInfoExW", 139, 0xE9),
    shared("GetServiceDisplayNameW", 141, 0x04),
    shared("GetServiceKeyNameA", 142, 0x04),
    shared("GetServiceKeyNameW", 143, 0x04),
    shared("GetSidIdentifierAuthority", 144, 0x01),
    shared("GetSidLengthRequired", 145, 0x01),
    shared("GetSidSubAuthority", 146, 0x02),
    shared("GetSidSubAuthorityCount", 147, 0x01),
    shared("GetTrusteeNameA", 149, 0x01),
    shared("GetTrusteeNameW", 150, 0x01),
    shared("GetTrusteeTypeA", 151, 0x01),
    shared("GetTrusteeTypeW", 152, 0x01),
    shared("ImpersonateLoggedOnUser", 155, 0x01),
    shared("ImpersonateNamedPipeClient", 156, 0x01),
    shared("ImpersonateSelf", 157, 0x01),
    shared("InitializeSid", 160, 0x03),
    shared("InitiateSystemShutdownA", 161, 0x05),
    shared("InitiateSystemShutdownW", 162, 0x05),
    shared("LogonUserA", 168, 0x06),
    shared("LogonUserW", 169, 0x06),
    shared("LookupAccountNameA", 170, 0x07),
    shared("LookupAccountNameW", 171, 0x07),
    shared("LookupAccountSidW", 173, 0x07),
    shared("LookupPrivilegeDisplayNameA", 174, 0x05),
    shared("LookupPrivilegeDisplayNameW", 175, 0x05),
    shared("LookupPrivilegeNameA", 176, 0x04),
    shared("LookupPrivilegeNameW", 177, 0x04),
    shared("LookupPrivilegeValueW", 179, 0x03),
    shared("LookupSecurityDescriptorPartsA", 180, 0xE7),
    shared("LookupSecurityDescriptorPartsW", 181, 0xE7),
    shared("MakeAbsoluteSD", 182, 0x0B),
    shared("MakeSelfRelativeSD", 183, 0x03),
    shared("MapGenericMask", 184, 0x02),
    shared("NotifyBootConfigStatus", 185, 0x01),
    shared("NotifyChangeEventLog", 186, 0x02),
    shared("ObjectCloseAuditAlarmA", 187, 0x03),
    shared("ObjectCloseAuditAlarmW", 188, 0x03),
    shared("ObjectDeleteAuditAlarmA", 189, 0x03),
    shared("ObjectDeleteAuditAlarmW", 190, 0x03),
    shared("ObjectOpenAuditAlarmA", 191, 0x0C),
    shared("ObjectOpenAuditAlarmW", 192, 0x0C),
    shared("ObjectPrivilegeAuditAlarmA", 193, 0x06),
    shared("ObjectPrivilegeAuditAlarmW", 194, 0x06),
    shared("OpenBackupEventLogA", 195, 0x02),
    shared("OpenBackupEventLogW", 196, 0x02),
    shared("OpenEventLogA", 197, 0x02),
    shared("OpenEventLogW", 198, 0x02),
    shared("OpenSCManagerW", 201, 0x03),
    shared("OpenServiceW", 203, 0x03),
    shared("PrivilegeCheck", 205, 0x03),
    shared("PrivilegedServiceAuditAlarmA", 206, 0x05),
    shared("PrivilegedServiceAuditAlarmW", 207, 0x05),
    shared("QueryServiceConfigW", 209, 0x04),
    shared("QueryServiceLockStatusA", 210, 0x04),
    shared("QueryServiceLockStatusW", 211, 0x04),
    shared("QueryServiceObjectSecurity", 212, 0x05),
    shared("ReadEventLogA", 214, 0x07),
    shared("ReadEventLogW", 215, 0x07),
    shared("RegGetKeySecurity", 234, 0xE4),
    shared("RegisterEventSourceA", 264, 0x02),
    shared("RegisterEventSourceW", 265, 0x02),
    shared("RegisterServiceCtrlHandlerA", 266, 0x02),
    shared("RegisterServiceCtrlHandlerW", 267, 0x02),
    stdcall("RegLoadKeyW", 236, 3, reg_not_implemented),
    stdcall("RegQueryMultipleValuesW", 245, 5, reg_not_implemented),
    stdcall("RegReplaceKeyW", 252, 4, reg_not_implemented),
    shared("RegRestoreKeyA", 253, 0xE3),
    stdcall("RegRestoreKeyW", 254, 3, reg_not_implemented),
    stdcall("RegSaveKeyW", 256, 3, reg_not_implemented),
    shared("RegSetKeySecurity", 257, 0xE3),
    stdcall("RegUnLoadKeyW", 263, 2, reg_not_implemented),
    shared("ReportEventA", 268, 0x09),
    shared("ReportEventW", 269, 0x09),
    shared("RevertToSelf", 270, 0x00),
    shared("SetAclInformation", 271, 0x04),
    shared("SetEntriesInAccessListA", 272, 0xE6),
    shared("SetEntriesInAccessListW", 273, 0xE6),
    shared("SetEntriesInAclA", 274, 0xE4),
    shared("SetEntriesInAclW", 275, 0xE4),
    shared("SetEntriesInAuditListA", 276, 0xE6),
    shared("SetEntriesInAuditListW", 277, 0xE6),
    shared("SetKernelObjectSecurity", 280, 0x03),
    shared("SetNamedSecurityInfoA", 281, 0xE7),
    shared("SetNamedSecurityInfoExA", 282, 0xE9),
    shared("SetNamedSecurityInfoExW", 283, 0xE9),
    shared("SetNamedSecurityInfoW", 284, 0xE7),
    shared("SetPrivateObjectSecurity", 285, 0x05),
    shared("SetSecurityDescriptorGroup", 287, 0x13),
    shared("SetSecurityDescriptorSacl", 289, 0x14),
    shared("SetSecurityInfo", 290, 0xE7),
    shared("SetSecurityInfoExA", 291, 0xE9),
    shared("SetSecurityInfoExW", 292, 0xE9),
    shared("SetServiceBits", 293, 0x04),
    shared("SetServiceObjectSecurity", 294, 0x03),
    shared("SetServiceStatus", 295, 0x02),
    shared("SetTokenInformation", 297, 0x04),
    shared("StartServiceCtrlDispatcherA", 299, 0x01),
    shared("StartServiceCtrlDispatcherW", 300, 0x01),
    shared("StartServiceW", 301, 0x03),
    shared("TrusteeAccessToObjectA", 302, 0xE6),
    shared("TrusteeAccessToObjectW", 303, 0xE6),
];

/// The address of ADVAPI32's function `name` in the image a process
/// started now gets, for a program file the system makes (REGEDIT.EXE,
/// REGSVR32.EXE).
pub(super) fn address_for_new(bus: &crate::bus::Bus, name: &str) -> u32 {
    let dll = super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("ADVAPI32 is a built-in DLL");
    let api = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("ADVAPI32 has no {}", name));
    super::stub_tables::address_for_new(bus, dll, api)
}

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// Error codes.
const ERROR_SUCCESS: u32 = 0;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_BAD_NETPATH: u32 = 53;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_MORE_DATA: u32 = 234;
const ERROR_NO_MORE_ITEMS: u32 = 259;
const ERROR_BADKEY: u32 = 1010;

/// RegCreateKeyEx's dispositions.
const REG_CREATED_NEW_KEY: u32 = 1;
const REG_OPENED_EXISTING_KEY: u32 = 2;

/// The most data a value takes.
const MAX_DATA: u32 = 0x10_0000;

/// A registry function of Unicode strings, which Windows 95 has only as a
/// stub that sets ERROR_CALL_NOT_IMPLEMENTED and returns 0, as Wine's
/// registry tests find. Guest code (`windows_dll_folder`) is written for
/// Windows NT, where 0 is ERROR_SUCCESS: it gets the error as the result,
/// or Wine's MSACM32 would go on with a key it never got.
fn reg_not_implemented(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if super::called_from_guest(cpu) {
        return Some(ERROR_CALL_NOT_IMPLEMENTED);
    }
    not_implemented(cpu, args)
}

/// A function Windows 95 has only as a stub that fails.
fn not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::set_last_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(FALSE)
}

/// A security descriptor's function, which Windows 9x has as a stub that
/// does nothing to the descriptor, sets ERROR_CALL_NOT_IMPLEMENTED and
/// returns TRUE. Windows 98 SE has InitializeSecurityDescriptor,
/// SetSecurityDescriptorDacl and SetSecurityDescriptorOwner so: setup
/// programs build a descriptor for RegCreateKeyExA, which ignores it,
/// and give up on the key when the descriptor fails (InstallShield 5's
/// engine). A probe on Windows 95 showed IsValidSecurityDescriptor so
/// too, for any descriptor and for NULL.
fn succeeds_not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::set_last_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(TRUE)
}

/// A function whose result is an error code, which Windows 98 has as a
/// stub: ERROR_CALL_NOT_IMPLEMENTED, the last error too.
fn returns_not_implemented(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::set_last_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
    Some(ERROR_CALL_NOT_IMPLEMENTED)
}

/// The string at `at`, one char per byte, or "" for NULL. None if a page
/// isn't there.
fn string_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at == 0 {
        return Some(String::new());
    }
    let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
    (!cpu.bus.guest_faulted()).then(|| crate::dosstr::from_bytes(&bytes))
}

/// The 32-bit value at `at`, or 0 for NULL. None if a page isn't there.
fn read_32(cpu: &mut Cpu, at: u32) -> Option<u32> {
    if at == 0 {
        return Some(0);
    }
    let value = cpu.bus.guest_read_32(at);
    (!cpu.bus.guest_faulted()).then_some(value)
}

/// Write `value` at `at` unless it is NULL.
fn write_32(cpu: &mut Cpu, at: u32, value: u32) {
    if at != 0 {
        cpu.bus.guest_write_32(at, value);
    }
}

/// Whether the 32-bit values at the addresses `at` that aren't NULL can
/// be written: false after a page fault.
fn writable(cpu: &mut Cpu, at: &[u32]) -> bool {
    at.iter()
        .all(|&a| a == 0 || cpu.bus.guest_probe(a, 4, true))
}

/// The running process's id, which its keys' handles carry.
fn pid(cpu: &mut Cpu) -> u32 {
    super::process(cpu).id
}

/// The key the handle `hkey` names, or the error for it.
fn open(cpu: &mut Cpu, hkey: u32) -> Result<u32, u32> {
    let id = pid(cpu);
    match registry::get(cpu).open(hkey, id) {
        Open::Key(key) => Ok(key),
        Open::Error(code) => Err(code),
    }
}

/// The subkey at `path` of `key`. A path that starts with a backslash
/// names none, as on Windows 95.
fn find(cpu: &mut Cpu, key: u32, path: &str) -> Option<u32> {
    if path.starts_with('\\') {
        return None;
    }
    registry::get(cpu).find(key, path)
}

/// A new handle of `key` for the running process, written at `phk`.
fn give_handle(cpu: &mut Cpu, key: u32, phk: u32) {
    let id = pid(cpu);
    let handle = registry::get(cpu).new_handle(key, id);
    cpu.bus.guest_write_32(phk, handle);
}

/// Unwrap a key or return its error from the function.
macro_rules! key {
    ($cpu:expr, $hkey:expr) => {
        match open($cpu, $hkey) {
            Ok(key) => key,
            Err(code) => return Some(code),
        }
    };
}

/// RegOpenKeyA: as RegOpenKeyExA, but with no subkey the handle is the
/// one given.
pub(crate) fn reg_open_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub, phk] = args else {
        unreachable!()
    };
    if phk == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let path = string_at(cpu, sub)?;
    let key = key!(cpu, hkey);
    if path.is_empty() {
        cpu.bus.guest_write_32(phk, hkey);
        return Some(ERROR_SUCCESS);
    }
    open_subkey(cpu, key, &path, phk)
}

/// RegOpenKeyExA: a new handle of the subkey `args[1]` of the key
/// `args[0]`, written at `args[4]`.
fn reg_open_key_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub, _, _, phk] = args else {
        unreachable!()
    };
    if phk == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let path = string_at(cpu, sub)?;
    let key = key!(cpu, hkey);
    open_subkey(cpu, key, &path, phk)
}

fn open_subkey(cpu: &mut Cpu, key: u32, path: &str, phk: u32) -> Option<u32> {
    if !writable(cpu, &[phk]) {
        return None;
    }
    match find(cpu, key, path) {
        Some(found) => {
            give_handle(cpu, found, phk);
            Some(ERROR_SUCCESS)
        }
        None => {
            cpu.bus.guest_write_32(phk, 0);
            Some(ERROR_FILE_NOT_FOUND)
        }
    }
}

/// RegCreateKeyA: RegCreateKeyExA's work.
pub(crate) fn reg_create_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_key(cpu, args[0], args[1], args[2], 0)
}

/// RegCreateKeyExA: the subkey `args[1]` of the key `args[0]`, made if
/// it isn't there, and a new handle of it at `args[7]`. Windows 95 has
/// no classes, security or volatile keys: those arguments are ignored.
fn reg_create_key_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_key(cpu, args[0], args[1], args[7], args[8])
}

/// The subkey `sub` of `hkey`, made if it isn't there: its new handle
/// at `phk`, and whether it was made at `disposition`.
fn create_key(cpu: &mut Cpu, hkey: u32, sub: u32, phk: u32, disposition: u32) -> Option<u32> {
    if phk == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let path = string_at(cpu, sub)?;
    let key = key!(cpu, hkey);
    if !writable(cpu, &[phk, disposition]) {
        return None;
    }
    let (key, created) = registry::get(cpu).create(key, &path);
    give_handle(cpu, key, phk);
    let made = if created {
        REG_CREATED_NEW_KEY
    } else {
        REG_OPENED_EXISTING_KEY
    };
    write_32(cpu, disposition, made);
    Some(ERROR_SUCCESS)
}

/// RegCloseKey. The predefined keys don't close. The registry is saved
/// if it changed, as `registry::save` says. A handle that isn't open,
/// closed already or never one, gives ERROR_BADKEY, as on Windows 98 SE
/// (`fixtures/probe-shgetvalue`). Windows 98 SE gives one key opened
/// twice the same handle, so a second close succeeds while another open
/// holds it (#4497); Wine's registry test meets that at registry.c:1206.
pub(crate) fn reg_close_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hkey = args[0];
    if hkey == 0 {
        return Some(ERROR_BADKEY);
    }
    if (HKEY_CLASSES_ROOT..=HKEY_DYN_DATA).contains(&hkey) {
        return Some(ERROR_SUCCESS);
    }
    let id = pid(cpu);
    if !registry::get(cpu).close(hkey, id) {
        return Some(ERROR_BADKEY);
    }
    registry::save(cpu);
    Some(ERROR_SUCCESS)
}

/// The data of a value, at `data` (unless it is NULL) if it fits in the
/// size at `size`; its size at `size` and type at `kind` (unless they are
/// NULL). ERROR_MORE_DATA, with the size it needs, if it doesn't fit.
fn give_data(cpu: &mut Cpu, value: &[u8], kind: u32, at: (u32, u32, u32)) -> Option<u32> {
    let (ptype, data, size) = at;
    let room = read_32(cpu, size)?;
    let len = value.len() as u32;
    if !writable(cpu, &[ptype, size]) {
        return None;
    }
    if data != 0 && room < len {
        write_32(cpu, ptype, kind);
        write_32(cpu, size, len);
        return Some(ERROR_MORE_DATA);
    }
    if data != 0 {
        if !cpu.bus.guest_probe(data, value.len(), true) {
            return None;
        }
        cpu.bus.guest_write_bytes(data, value);
    }
    write_32(cpu, ptype, kind);
    write_32(cpu, size, len);
    Some(ERROR_SUCCESS)
}

/// RegQueryValueA: the default value of the subkey `args[1]` of the key
/// `args[0]` (or of that key, with no subkey), as RegQueryValueExA gives
/// it, an empty string when it has none, which a buffer of 0 bytes gets
/// as ERROR_SUCCESS and the size 1, as on Windows 98 SE
/// (`fixtures/probe-shgetvalue`).
pub(crate) fn reg_query_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub, data, size] = args else {
        unreachable!()
    };
    let path = string_at(cpu, sub)?;
    let key = key!(cpu, hkey);
    let Some(key) = find(cpu, key, &path) else {
        return Some(ERROR_FILE_NOT_FOUND);
    };
    if data != 0 && size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let value = registry::get(cpu).value(key, "").map(|v| v.data.clone());
    let Some(value) = value else {
        if data == 0 || read_32(cpu, size)? == 0 {
            write_32(cpu, size, 1);
            return Some(ERROR_SUCCESS);
        }
        return give_data(cpu, &[0], REG_SZ, (0, data, size));
    };
    give_data(cpu, &value, REG_SZ, (0, data, size))
}

/// RegQueryValueExA: the value `args[1]` of the key `args[0]` (its
/// default value with NULL or ""): its type at `args[3]`, its data at
/// `args[4]` and their size at `args[5]`, which says how much room there
/// is. Without the value, Windows 95 sets the type to 0 and leaves the
/// size as it was.
pub(crate) fn reg_query_value_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, name, _, ptype, data, size] = args else {
        unreachable!()
    };
    let name = string_at(cpu, name)?;
    let key = match open(cpu, hkey) {
        Ok(key) => key,
        Err(code) => {
            write_32(cpu, ptype, 0);
            return Some(code);
        }
    };
    if data != 0 && size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let Some((value, unset)) = value_or_default(cpu, key, &name) else {
        write_32(cpu, ptype, 0);
        return Some(ERROR_FILE_NOT_FOUND);
    };
    if unset && data != 0 && read_32(cpu, size)? == 0 {
        return Some(unset_default_without_room(cpu, ptype, size));
    }
    give_data(cpu, &value.data, value.kind, (ptype, data, size))
}

/// The value `name` of `key`, for RegQueryValueExA, and whether it is a
/// default value that was never set. A key's default value (NULL or "")
/// that was never set is an empty REG_SZ string on Windows 98 SE
/// (`fixtures/probe-shgetvalue`), as RegQueryValueA gives it.
fn value_or_default(cpu: &mut Cpu, key: u32, name: &str) -> Option<(registry::Value, bool)> {
    match registry::get(cpu).value(key, name).cloned() {
        Some(value) => {
            make_shell_folder(cpu, key, &value);
            Some((value, false))
        }
        None if name.is_empty() => Some((
            registry::Value {
                name: String::new(),
                kind: REG_SZ,
                data: vec![0],
            },
            true,
        )),
        None => None,
    }
}

/// A default value that was never set, read into a buffer of 0 bytes:
/// on Windows 98 SE, ERROR_SUCCESS, REG_SZ and the size 1, with nothing
/// written in the buffer, from RegQueryValueExA and SHGetValueA alike.
fn unset_default_without_room(cpu: &mut Cpu, ptype: u32, size: u32) -> u32 {
    write_32(cpu, ptype, REG_SZ);
    write_32(cpu, size, 1);
    ERROR_SUCCESS
}

/// SHLWAPI's SHGetValueA(key, subkey, value, type, data, size): the
/// value `args[2]` of the subkey `args[1]` of the key `args[0]` (of that
/// key itself with NULL or ""). What Windows 98 SE's does is in
/// `fixtures/probe-shgetvalue`: what RegQueryValueExA gives for the
/// same value, for each type and for a value that isn't there, with
/// these differences:
///
/// - When the key can't be opened, its error. With a subkey, 0 for the
///   size and the type as it was; without one, as RegQueryValueExA gives
///   it, the type 0 and the size as it was, except for the NULL key,
///   which gives ERROR_SUCCESS with the size 0 and the type as it was.
/// - A REG_SZ string gets a zero after its data when the buffer has room
///   for one, which the size leaves out: "abc" in 16 bytes is "abc", 0,
///   0 with the size 4.
/// - A REG_EXPAND_SZ string that doesn't fit as it is gives
///   ERROR_MORE_DATA with REG_EXPAND_SZ and its size. Without a buffer,
///   REG_SZ and the larger of its size and its expansion's. Otherwise
///   REG_SZ, ERROR_SUCCESS, and in the buffer the string that
///   ExpandEnvironmentStringsA leaves in the room the buffer has, up to
///   its first zero, with a zero after it, and that length with the zero
///   as the size, though the expansion was cut: "%WINDIR%\x" in 12 bytes
///   gives "C:\WINDOWS" and 11, "ab%WINDIR%" in 11 bytes "ab" and 3, and
///   "%WINDIR%" in 9 bytes "" and 1. A string of 0 bytes in a buffer of
///   0 bytes writes nothing and gives REG_SZ, the size 1 and, as its
///   result, the thread's last error.
pub(crate) fn sh_get_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub, name, ptype, data, size] = args else {
        unreachable!()
    };
    let path = string_at(cpu, sub)?;
    let name = string_at(cpu, name)?;
    if !writable(cpu, &[ptype, size]) {
        return None;
    }
    let key = match open(cpu, hkey) {
        Ok(key) => key,
        Err(_) if hkey == 0 && path.is_empty() => {
            write_32(cpu, size, 0);
            return Some(ERROR_SUCCESS);
        }
        Err(code) if path.is_empty() => {
            write_32(cpu, ptype, 0);
            return Some(code);
        }
        Err(code) => {
            write_32(cpu, size, 0);
            return Some(code);
        }
    };
    let found = if path.is_empty() {
        Some(key)
    } else {
        find(cpu, key, &path)
    };
    let Some(key) = found else {
        write_32(cpu, size, 0);
        return Some(ERROR_FILE_NOT_FOUND);
    };
    if data != 0 && size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let room = read_32(cpu, size)?;
    let Some((value, unset)) = value_or_default(cpu, key, &name) else {
        write_32(cpu, ptype, 0);
        return Some(ERROR_FILE_NOT_FOUND);
    };
    if unset && data != 0 && room == 0 {
        return Some(unset_default_without_room(cpu, ptype, size));
    }
    let result = give_data(cpu, &value.data, value.kind, (ptype, data, size))?;
    let stored_len = value.data.len() as u32;
    if value.kind == REG_SZ && result == ERROR_SUCCESS && data != 0 && room > stored_len {
        // The zero after the string's data, which the size leaves out.
        let after = data.wrapping_add(stored_len);
        if !cpu.bus.guest_probe(after, 1, true) {
            return None;
        }
        cpu.bus.guest_write_bytes(after, &[0]);
    }
    if value.kind != REG_EXPAND_SZ || result != ERROR_SUCCESS {
        return Some(result);
    }
    let raw = value.data.split(|&b| b == 0).next().unwrap_or_default();
    if data != 0 && room == 0 {
        // Only a string of 0 bytes fits in no room.
        write_32(cpu, size, 1);
        write_32(cpu, ptype, REG_SZ);
        return Some(super::last_error(cpu));
    }
    let (out, need) =
        super::kernel32::files::expand_into(cpu, raw, if data != 0 { room } else { 0 });
    let len = if data != 0 {
        // The string ExpandEnvironmentStringsA leaves, up to the first
        // zero, with a zero after it: what it wrote into a buffer of
        // zeros, copied as a string. The bytes after that zero stay.
        let text = out.split(|&b| b == 0).next().unwrap_or_default();
        if !cpu.bus.guest_probe(data, text.len() + 1, true) {
            return None;
        }
        cpu.bus.guest_write_bytes(data, text);
        cpu.bus
            .guest_write_bytes(data.wrapping_add(text.len() as u32), &[0]);
        text.len() as u32 + 1
    } else {
        need.max(value.data.len() as u32)
    };
    write_32(cpu, size, len);
    write_32(cpu, ptype, REG_SZ);
    Some(ERROR_SUCCESS)
}

/// On Windows, Explorer has made every folder Shell Folders names by the
/// time a program runs. Setup programs read the Start Menu's path there
/// and go into it without making it (Zanzarah's), so a folder is made
/// when a program reads its path, by RegQueryValueExA or RegEnumValueA,
/// as SHELL32 makes one it is asked for: with the special folders the
/// key names inside it, and the groups Windows Setup makes in Programs
/// whenever Programs is made (shell32/folders.rs).
fn make_shell_folder(cpu: &mut Cpu, key: u32, value: &registry::Value) {
    if value.kind == REG_SZ && registry::get(cpu).is_shell_folders(key) {
        super::shell32::make_folder(cpu, key, &value.text());
    }
}

/// RegSetValueA: set the default value of the subkey `args[1]` of the
/// key `args[0]`, made if it isn't there, to the string at `args[3]`.
/// Windows 95 takes any type and ignores the size: the string is stored
/// up to its zero.
pub(crate) fn reg_set_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub, _, data, _] = args else {
        unreachable!()
    };
    if data == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let path = string_at(cpu, sub)?;
    let mut text = cpu.bus.guest_read_asciiz(data, MAX_DATA as usize);
    if cpu.bus.guest_faulted() {
        return None;
    }
    text.push(0);
    let key = key!(cpu, hkey);
    let registry = registry::get(cpu);
    let (key, _) = registry.create(key, &path);
    registry.set_value(key, "", REG_SZ, text);
    Some(ERROR_SUCCESS)
}

/// RegSetValueExA: set the value `args[1]` of the key `args[0]` to the
/// `args[5]` bytes at `args[4]`, of the type `args[3]`. A REG_SZ string is
/// stored up to its zero, whatever the size says, as Windows 95 does.
pub(crate) fn reg_set_value_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, name, _, kind, data, len] = args else {
        unreachable!()
    };
    let name = string_at(cpu, name)?;
    let key = key!(cpu, hkey);
    let bytes = if kind == REG_SZ {
        if data == 0 {
            return Some(ERROR_INVALID_PARAMETER);
        }
        let mut text = cpu.bus.guest_read_asciiz(data, MAX_DATA as usize);
        text.push(0);
        text
    } else if data == 0 {
        if len != 0 {
            return Some(ERROR_INVALID_PARAMETER);
        }
        Vec::new()
    } else {
        if len > MAX_DATA {
            return Some(ERROR_INVALID_PARAMETER);
        }
        let mut bytes = vec![0; len as usize];
        cpu.bus.guest_read_bytes(data, &mut bytes);
        bytes
    };
    if cpu.bus.guest_faulted() {
        return None;
    }
    registry::get(cpu).set_value(key, &name, kind, bytes);
    Some(ERROR_SUCCESS)
}

/// RegDeleteKeyA: delete the subkey `args[1]` of the key `args[0]` with
/// the keys under it, as Windows 95 does; with "", the key itself.
pub(crate) fn reg_delete_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, sub] = args else { unreachable!() };
    if sub == 0 {
        return Some(ERROR_BADKEY);
    }
    let path = string_at(cpu, sub)?;
    let key = key!(cpu, hkey);
    let Some(key) = find(cpu, key, &path) else {
        return Some(ERROR_FILE_NOT_FOUND);
    };
    let predefined = (HKEY_CLASSES_ROOT..=HKEY_DYN_DATA).contains(&hkey) && path.is_empty();
    let registry = registry::get(cpu);
    if predefined || registry.is_root(key) {
        return Some(ERROR_ACCESS_DENIED);
    }
    registry.delete(key);
    Some(ERROR_SUCCESS)
}

/// RegDeleteValueA: delete the value `args[1]` of the key `args[0]`.
pub(crate) fn reg_delete_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let name = string_at(cpu, args[1])?;
    let key = key!(cpu, args[0]);
    if registry::get(cpu).delete_value(key, &name) {
        Some(ERROR_SUCCESS)
    } else {
        Some(ERROR_FILE_NOT_FOUND)
    }
}

/// The name of the subkey `index` of `key`, as bytes.
fn subkey_name(cpu: &mut Cpu, key: u32, index: u32) -> Option<Vec<u8>> {
    let registry = registry::get(cpu);
    let child = *registry.key(key).children.get(index as usize)?;
    Some(crate::dosstr::to_bytes(&registry.key(child).name))
}

/// Write `bytes` and a zero at `at`.
fn write_string(cpu: &mut Cpu, at: u32, bytes: &[u8]) {
    let mut bytes = bytes.to_vec();
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// RegEnumKeyA: the name of the subkey `args[1]` of the key `args[0]`
/// into the buffer at `args[2]` of `args[3]` bytes.
pub(crate) fn reg_enum_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, index, buffer, size] = args else {
        unreachable!()
    };
    let key = key!(cpu, hkey);
    let Some(name) = subkey_name(cpu, key, index) else {
        return Some(ERROR_NO_MORE_ITEMS);
    };
    if name.len() as u32 >= size {
        return Some(ERROR_MORE_DATA);
    }
    write_string(cpu, buffer, &name);
    Some(ERROR_SUCCESS)
}

/// RegEnumKeyExA: as RegEnumKeyA, the buffer's size at `args[3]`, where
/// the name's length goes. Keys have no class (an empty one at `args[5]`)
/// and no time they were written (0 at `args[7]`).
fn reg_enum_key_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, index, buffer, size, _, class, class_size, time] = args else {
        unreachable!()
    };
    if size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let key = key!(cpu, hkey);
    let Some(name) = subkey_name(cpu, key, index) else {
        return Some(ERROR_NO_MORE_ITEMS);
    };
    let room = read_32(cpu, size)?;
    let class_room = read_32(cpu, class_size)?;
    if name.len() as u32 >= room {
        return Some(ERROR_MORE_DATA);
    }
    write_string(cpu, buffer, &name);
    write_32(cpu, size, name.len() as u32);
    if class != 0 && class_room > 0 {
        cpu.bus.guest_write_8(class, 0);
    }
    write_32(cpu, class_size, 0);
    if time != 0 {
        cpu.bus.guest_write_bytes(time, &[0; 8]);
    }
    Some(ERROR_SUCCESS)
}

/// RegEnumValueA: the value `args[1]` of the key `args[0]`: its name
/// into the buffer at `args[2]`, whose size is at `args[3]`, and its type
/// and data as RegQueryValueExA gives them. When the data doesn't fit,
/// only the type and the size it needs are given. When the name doesn't
/// fit, Windows 95 gives as much of it as fits, with its zero, and that
/// length; both are ERROR_MORE_DATA.
pub(crate) fn reg_enum_value(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hkey, index, buffer, size, _, ptype, data, data_size] = args else {
        unreachable!()
    };
    if buffer == 0 || size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let key = key!(cpu, hkey);
    let value = registry::get(cpu)
        .key(key)
        .values
        .get(index as usize)
        .cloned();
    let Some(value) = value else {
        return Some(ERROR_NO_MORE_ITEMS);
    };
    let room = read_32(cpu, size)?;
    if data != 0 && data_size == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    let name = crate::dosstr::to_bytes(&value.name);
    if !writable(cpu, &[size]) {
        return None;
    }
    make_shell_folder(cpu, key, &value);
    let result = give_data(cpu, &value.data, value.kind, (ptype, data, data_size))?;
    if result != ERROR_SUCCESS {
        return Some(result);
    }
    if name.len() as u32 >= room {
        if room > 0 {
            let part = room as usize - 1;
            write_string(cpu, buffer, &name[..part]);
            cpu.bus.guest_write_32(size, part as u32);
        }
        return Some(ERROR_MORE_DATA);
    }
    write_string(cpu, buffer, &name);
    cpu.bus.guest_write_32(size, name.len() as u32);
    Some(ERROR_SUCCESS)
}

/// RegQueryInfoKeyA: of the key `args[0]`, its class (none), how many
/// subkeys and values it has, and the longest of their names and data,
/// at the addresses that aren't NULL.
fn reg_query_info_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[
        hkey,
        class,
        class_size,
        _,
        subkeys,
        max_subkey,
        max_class,
        values,
        max_name,
        max_data,
        security,
        time,
    ] = args
    else {
        unreachable!()
    };
    let key = key!(cpu, hkey);
    let class_room = read_32(cpu, class_size)?;
    let registry = registry::get(cpu);
    let k = registry.key(key);
    let longest = |names: &mut dyn Iterator<Item = usize>| names.max().unwrap_or(0) as u32;
    let counts = [
        (subkeys, k.children.len() as u32),
        (
            max_subkey,
            longest(&mut k.children.iter().map(|&c| registry.key(c).name.len())),
        ),
        (max_class, 0),
        (values, k.values.len() as u32),
        (
            max_name,
            longest(&mut k.values.iter().map(|v| v.name.len())),
        ),
        (
            max_data,
            longest(&mut k.values.iter().map(|v| v.data.len())),
        ),
        (security, 0),
        (class_size, 0),
    ];
    for (at, value) in counts {
        write_32(cpu, at, value);
    }
    if class != 0 && class_room > 0 {
        cpu.bus.guest_write_8(class, 0);
    }
    if time != 0 {
        cpu.bus.guest_write_bytes(time, &[0; 8]);
    }
    Some(ERROR_SUCCESS)
}

/// RegFlushKey: write the registry to its file, if it changed.
pub(crate) fn reg_flush_key(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    key!(cpu, args[0]);
    registry::flush(cpu);
    Some(ERROR_SUCCESS)
}

/// RegConnectRegistryA: with no computer name, the predefined key
/// `args[1]` itself; there is no network to reach another computer's.
fn reg_connect_registry(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[machine, hkey, phk] = args else {
        unreachable!()
    };
    let machine = string_at(cpu, machine)?;
    if !machine.is_empty() {
        return Some(ERROR_BAD_NETPATH);
    }
    if phk == 0 {
        return Some(ERROR_INVALID_PARAMETER);
    }
    key!(cpu, hkey);
    cpu.bus.guest_write_32(phk, hkey);
    Some(ERROR_SUCCESS)
}

/// The local logon name shared by ADVAPI32 and MPR.
pub(super) fn logon_name(cpu: &mut Cpu) -> Result<Vec<u8>, u32> {
    let root = open(cpu, HKEY_LOCAL_MACHINE)?;
    let registry = registry::get(cpu);
    Ok(registry
        .find(root, "Network\\Logon")
        .and_then(|k| registry.value(k, "username"))
        .filter(|v| v.kind == REG_SZ)
        .map(|v| v.data.split(|&b| b == 0).next().unwrap_or(&[]).to_vec())
        .unwrap_or_else(|| b"User".to_vec()))
}

/// GetUserNameA: the name of the user who logged on, which Windows 95
/// keeps in HKLM\Network\Logon, into the buffer at `args[0]` whose size
/// is at `args[1]`, where the size it took or needs goes, with the zero.
fn get_user_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[buffer, size] = args else {
        unreachable!()
    };
    let room = read_32(cpu, size)?;
    let name = match logon_name(cpu) {
        Ok(name) => name,
        Err(code) => return Some(code),
    };
    let need = name.len() as u32 + 1;
    if room < need {
        write_32(cpu, size, need);
        super::set_last_error(cpu, ERROR_INSUFFICIENT_BUFFER);
        return Some(FALSE);
    }
    write_string(cpu, buffer, &name);
    write_32(cpu, size, need);
    Some(TRUE)
}
