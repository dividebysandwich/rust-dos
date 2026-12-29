/* ADVSTB.EXE: what the ADVAPI32 of Windows 95 and 98 does for the
   functions it exports as its shared not-implemented stubs (issue 4269).
   Logs C:\ADVSTB.TXT. */
#include <windows.h>
#include <stdio.h>

/* Every name that ADVAPI32 exports as its shared stub (xor eax,eax;
   mov cl,n; jmp), in Windows 98 SE. Windows 95
   OSR2.5 has 175 of them, and RegNotifyChangeKeyValue. */
static const char *const names[] = {
    "AbortSystemShutdownA", "AbortSystemShutdownW", "AccessCheck",
    "AccessCheckAndAuditAlarmA", "AccessCheckAndAuditAlarmW",
    "AddAccessAllowedAce", "AddAccessDeniedAce", "AddAce",
    "AddAuditAccessAce", "AdjustTokenGroups", "AdjustTokenPrivileges",
    "AllocateAndInitializeSid", "AllocateLocallyUniqueId",
    "AreAllAccessesGranted", "AreAnyAccessesGranted", "BackupEventLogA",
    "BackupEventLogW", "BuildExplicitAccessWithNameA",
    "BuildExplicitAccessWithNameW",
    "BuildImpersonateExplicitAccessWithNameA",
    "BuildImpersonateExplicitAccessWithNameW", "BuildImpersonateTrusteeA",
    "BuildImpersonateTrusteeW", "BuildSecurityDescriptorA",
    "BuildSecurityDescriptorW", "BuildTrusteeWithNameA",
    "BuildTrusteeWithNameW", "BuildTrusteeWithSidA", "BuildTrusteeWithSidW",
    "CancelOverlappedAccess", "ChangeServiceConfigA",
    "ChangeServiceConfigW", "ClearEventLogA", "ClearEventLogW",
    "CloseEventLog", "CloseServiceHandle", "ControlService",
    "ConvertAccessToSecurityDescriptorA",
    "ConvertAccessToSecurityDescriptorW",
    "ConvertSecurityDescriptorToAccessA",
    "ConvertSecurityDescriptorToAccessNamedA",
    "ConvertSecurityDescriptorToAccessNamedW",
    "ConvertSecurityDescriptorToAccessW", "CopySid",
    "CreatePrivateObjectSecurity", "CreateProcessAsUserA",
    "CreateProcessAsUserW", "CreateServiceA", "CreateServiceW", "DeleteAce",
    "DeleteService", "DeregisterEventSource",
    "DestroyPrivateObjectSecurity", "DuplicateToken", "DuplicateTokenEx",
    "EnumDependentServicesA", "EnumDependentServicesW",
    "EnumServicesStatusA", "EnumServicesStatusW", "EqualPrefixSid",
    "EqualSid", "FindFirstFreeAce", "FreeSid",
    "GetAccessPermissionsForObjectA", "GetAccessPermissionsForObjectW",
    "GetAce", "GetAclInformation", "GetAuditedPermissionsFromAclA",
    "GetAuditedPermissionsFromAclW", "GetCurrentHwProfileA",
    "GetCurrentHwProfileW", "GetEffectiveRightsFromAclA",
    "GetEffectiveRightsFromAclW", "GetExplicitEntriesFromAclA",
    "GetExplicitEntriesFromAclW", "GetFileSecurityA", "GetFileSecurityW",
    "GetKernelObjectSecurity", "GetLengthSid", "GetMultipleTrusteeA",
    "GetMultipleTrusteeOperationA", "GetMultipleTrusteeOperationW",
    "GetMultipleTrusteeW", "GetNamedSecurityInfoA",
    "GetNamedSecurityInfoExA", "GetNamedSecurityInfoExW",
    "GetNamedSecurityInfoW", "GetNumberOfEventLogRecords",
    "GetOldestEventLogRecord", "GetOverlappedAccessResults",
    "GetPrivateObjectSecurity", "GetSecurityDescriptorControl",
    "GetSecurityDescriptorDacl", "GetSecurityDescriptorGroup",
    "GetSecurityDescriptorLength", "GetSecurityDescriptorOwner",
    "GetSecurityDescriptorSacl", "GetSecurityInfo", "GetSecurityInfoExA",
    "GetSecurityInfoExW", "GetServiceDisplayNameA",
    "GetServiceDisplayNameW", "GetServiceKeyNameA", "GetServiceKeyNameW",
    "GetSidIdentifierAuthority", "GetSidLengthRequired",
    "GetSidSubAuthority", "GetSidSubAuthorityCount", "GetTokenInformation",
    "GetTrusteeNameA", "GetTrusteeNameW", "GetTrusteeTypeA",
    "GetTrusteeTypeW", "GetUserNameW", "ImpersonateLoggedOnUser",
    "ImpersonateNamedPipeClient", "ImpersonateSelf", "InitializeAcl",
    "InitializeSecurityDescriptor", "InitializeSid",
    "InitiateSystemShutdownA", "InitiateSystemShutdownW", "IsTextUnicode",
    "IsValidAcl", "IsValidSecurityDescriptor", "IsValidSid",
    "LockServiceDatabase", "LogonUserA", "LogonUserW", "LookupAccountNameA",
    "LookupAccountNameW", "LookupAccountSidA", "LookupAccountSidW",
    "LookupPrivilegeDisplayNameA", "LookupPrivilegeDisplayNameW",
    "LookupPrivilegeNameA", "LookupPrivilegeNameW", "LookupPrivilegeValueA",
    "LookupPrivilegeValueW", "LookupSecurityDescriptorPartsA",
    "LookupSecurityDescriptorPartsW", "MakeAbsoluteSD",
    "MakeSelfRelativeSD", "MapGenericMask", "NotifyBootConfigStatus",
    "NotifyChangeEventLog", "ObjectCloseAuditAlarmA",
    "ObjectCloseAuditAlarmW", "ObjectDeleteAuditAlarmA",
    "ObjectDeleteAuditAlarmW", "ObjectOpenAuditAlarmA",
    "ObjectOpenAuditAlarmW", "ObjectPrivilegeAuditAlarmA",
    "ObjectPrivilegeAuditAlarmW", "OpenBackupEventLogA",
    "OpenBackupEventLogW", "OpenEventLogA", "OpenEventLogW",
    "OpenProcessToken", "OpenSCManagerA", "OpenSCManagerW", "OpenServiceA",
    "OpenServiceW", "OpenThreadToken", "PrivilegeCheck",
    "PrivilegedServiceAuditAlarmA", "PrivilegedServiceAuditAlarmW",
    "QueryServiceConfigA", "QueryServiceConfigW", "QueryServiceLockStatusA",
    "QueryServiceLockStatusW", "QueryServiceObjectSecurity",
    "QueryServiceStatus", "ReadEventLogA", "ReadEventLogW",
    "RegConnectRegistryW", "RegCreateKeyExW", "RegCreateKeyW",
    "RegDeleteKeyW", "RegDeleteValueW", "RegEnumKeyExW", "RegEnumKeyW",
    "RegEnumValueW", "RegGetKeySecurity", "RegisterEventSourceA",
    "RegisterEventSourceW", "RegisterServiceCtrlHandlerA",
    "RegisterServiceCtrlHandlerW", "RegLoadKeyW", "RegOpenKeyExW",
    "RegOpenKeyW", "RegQueryInfoKeyW", "RegQueryMultipleValuesW",
    "RegQueryValueExW", "RegQueryValueW", "RegReplaceKeyW",
    "RegRestoreKeyA", "RegRestoreKeyW", "RegSaveKeyW", "RegSetKeySecurity",
    "RegSetValueExW", "RegSetValueW", "RegUnLoadKeyW", "ReportEventA",
    "ReportEventW", "RevertToSelf", "SetAclInformation",
    "SetEntriesInAccessListA", "SetEntriesInAccessListW",
    "SetEntriesInAclA", "SetEntriesInAclW", "SetEntriesInAuditListA",
    "SetEntriesInAuditListW", "SetFileSecurityA", "SetFileSecurityW",
    "SetKernelObjectSecurity", "SetNamedSecurityInfoA",
    "SetNamedSecurityInfoExA", "SetNamedSecurityInfoExW",
    "SetNamedSecurityInfoW", "SetPrivateObjectSecurity",
    "SetSecurityDescriptorDacl", "SetSecurityDescriptorGroup",
    "SetSecurityDescriptorOwner", "SetSecurityDescriptorSacl",
    "SetSecurityInfo", "SetSecurityInfoExA", "SetSecurityInfoExW",
    "SetServiceBits", "SetServiceObjectSecurity", "SetServiceStatus",
    "SetThreadToken", "SetTokenInformation", "StartServiceA",
    "StartServiceCtrlDispatcherA", "StartServiceCtrlDispatcherW",
    "StartServiceW", "TrusteeAccessToObjectA", "TrusteeAccessToObjectW",
    "UnlockServiceDatabase",
};

static DWORD rv, popped, err;
static FARPROC target;

/* Call `target` with 16 zero dwords on the stack: what it returns, how
   many bytes of them it took off, and the last error, 1234h before. */
static void call(void)
{
    SetLastError(0x1234);
    __asm {
        push ebx
        push esi
        push edi
        mov esi, esp
        mov ecx, 16
    zero:
        push 0
        loop zero
        mov edi, esp
        call dword ptr target
        mov rv, eax
        mov ebx, esp
        sub ebx, edi
        mov popped, ebx
        mov esp, esi
        pop edi
        pop esi
        pop ebx
    }
    err = GetLastError();
}

int main(void)
{
    HMODULE dll = LoadLibrary("ADVAPI32.DLL");
    FILE *out = fopen("C:\\ADVSTB.TXT", "w");
    int i;
    fprintf(out, "GetVersion %08lX\n", GetVersion());
    for (i = 0; i < sizeof names / sizeof *names; ++i) {
        target = GetProcAddress(dll, names[i]);
        if (!target) {
            fprintf(out, "%s: missing\n", names[i]);
        } else {
            call();
            fprintf(out, "%s: ret %lu popped %lu err %lu\n", names[i], rv, popped, err);
        }
        fflush(out);
    }
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
