#Requires -Version 5.1
<#
.SYNOPSIS
  Small helper to seed/check/delete one synthetic per-Source credential in
  Windows Credential Manager for the Mail Source expansion device proof.

.DESCRIPTION
  Writes the same generic credential shape as the App: a UTF-8 credential blob
  under the target name email-style-agent/source/<source_id>. It never prints
  the secret value; output is a single compact JSON line. Use only synthetic,
  clearly-labelled test values for proof and delete the entry afterwards.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_credential_helper.ps1 -Action write -Target email-style-agent/source/src_imap_0001 -Secret SYNTHETIC-PROOF-SECRET
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("write", "check", "delete")]
    [string]$Action,
    [Parameter(Mandatory = $true)]
    [string]$Target,
    [string]$Secret = ""
)

$ErrorActionPreference = "Stop"

if ($Action -eq "write" -and [string]::IsNullOrWhiteSpace($Secret)) {
    throw "Secret is required for write."
}

Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class MailProofCredential {
    private const uint CRED_TYPE_GENERIC = 1;
    private const uint CRED_PERSIST_LOCAL_MACHINE = 2;
    private const int ERROR_NOT_FOUND = 1168;

    [StructLayout(LayoutKind.Sequential)]
    private struct FILETIME {
        public uint dwLowDateTime;
        public uint dwHighDateTime;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CREDENTIAL {
        public uint Flags;
        public uint Type;
        public IntPtr TargetName;
        public IntPtr Comment;
        public FILETIME LastWritten;
        public uint CredentialBlobSize;
        public IntPtr CredentialBlob;
        public uint Persist;
        public uint AttributeCount;
        public IntPtr Attributes;
        public IntPtr TargetAlias;
        public IntPtr UserName;
    }

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredWriteW(ref CREDENTIAL credential, uint flags);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredReadW(string target, uint type, uint flags, out IntPtr credential);

    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CredDeleteW(string target, uint type, uint flags);

    [DllImport("advapi32.dll")]
    private static extern void CredFree(IntPtr buffer);

    public static void Write(string target, string secret) {
        IntPtr targetPtr = Marshal.StringToHGlobalUni(target);
        byte[] blob = System.Text.Encoding.UTF8.GetBytes(secret);
        IntPtr blobPtr = Marshal.AllocHGlobal(blob.Length);
        try {
            Marshal.Copy(blob, 0, blobPtr, blob.Length);
            CREDENTIAL credential = new CREDENTIAL();
            credential.Type = CRED_TYPE_GENERIC;
            credential.TargetName = targetPtr;
            credential.CredentialBlobSize = (uint)blob.Length;
            credential.CredentialBlob = blobPtr;
            credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
            if (!CredWriteW(ref credential, 0)) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
        } finally {
            Array.Clear(blob, 0, blob.Length);
            Marshal.FreeHGlobal(blobPtr);
            Marshal.FreeHGlobal(targetPtr);
        }
    }

    public static bool Exists(string target) {
        IntPtr credentialPtr;
        if (CredReadW(target, CRED_TYPE_GENERIC, 0, out credentialPtr)) {
            CredFree(credentialPtr);
            return true;
        }
        int error = Marshal.GetLastWin32Error();
        if (error == ERROR_NOT_FOUND) {
            return false;
        }
        throw new Win32Exception(error);
    }

    public static void Delete(string target) {
        if (!CredDeleteW(target, CRED_TYPE_GENERIC, 0)) {
            int error = Marshal.GetLastWin32Error();
            if (error == ERROR_NOT_FOUND) {
                return;
            }
            throw new Win32Exception(error);
        }
    }
}
"@

try {
    if ($Action -eq "write") {
        [MailProofCredential]::Write($Target, $Secret)
        [Console]::Out.WriteLine((@{ action = "write"; saved = $true } | ConvertTo-Json -Compress))
    } elseif ($Action -eq "check") {
        $present = [MailProofCredential]::Exists($Target)
        [Console]::Out.WriteLine((@{ action = "check"; present = $present } | ConvertTo-Json -Compress))
    } else {
        [MailProofCredential]::Delete($Target)
        $present = [MailProofCredential]::Exists($Target)
        [Console]::Out.WriteLine((@{ action = "delete"; present = $present } | ConvertTo-Json -Compress))
    }
} catch {
    [Console]::Error.WriteLine("credential helper failed: $($_.Exception.Message)")
    exit 1
}
