#Requires -Version 5.1
<#
.SYNOPSIS
  Select one file in the real Windows native file dialog opened by the App.

.DESCRIPTION
  Proof-only helper that automates the common file dialog through Win32
  messages (WM_SETTEXT on the File name Edit control id 1148 and BM_CLICK on the
  Open button id 1). Output is one compact JSON line without the local path.
#>
[CmdletBinding()]
param(
    [string]$DialogTitle = "Choose exported PST file",
    [Parameter(Mandatory = $true)]
    [string]$FilePath,
    [int]$TimeoutSeconds = 15
)

$ErrorActionPreference = "Stop"

Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public static class MailProofNativeDialog {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr hWndParent, EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, string lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    public const uint WM_SETTEXT = 0x000C;
    public const uint BM_CLICK = 0x00F5;

    public static IntPtr FindDialog(string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            if (!IsWindowVisible(hWnd)) return true;
            StringBuilder sb = new StringBuilder(512);
            GetWindowText(hWnd, sb, sb.Capacity);
            if (sb.ToString() == title) {
                found = hWnd;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindChild(IntPtr dialog, string className, int controlId) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(dialog, delegate(IntPtr hWnd, IntPtr lParam) {
            if (!IsWindowVisible(hWnd)) return true;
            StringBuilder cb = new StringBuilder(256);
            GetClassName(hWnd, cb, cb.Capacity);
            if (cb.ToString() == className && GetDlgCtrlID(hWnd) == controlId) {
                found = hWnd;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static void SetText(IntPtr hWnd, string text) {
        SendMessage(hWnd, WM_SETTEXT, IntPtr.Zero, text);
    }

    public static void Click(IntPtr hWnd) {
        PostMessage(hWnd, BM_CLICK, IntPtr.Zero, IntPtr.Zero);
    }
}
"@

$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
$dialog = [IntPtr]::Zero
while ((Get-Date) -lt $deadline) {
    $dialog = [MailProofNativeDialog]::FindDialog($DialogTitle)
    if ($dialog -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 200
}
if ($dialog -eq [IntPtr]::Zero) {
    [Console]::Error.WriteLine("native dialog not found: $DialogTitle")
    exit 1
}

$edit = [MailProofNativeDialog]::FindChild($dialog, "Edit", 1148)
if ($edit -eq [IntPtr]::Zero) {
    [Console]::Error.WriteLine("file name Edit control (id 1148) not found")
    exit 1
}
$openButton = [MailProofNativeDialog]::FindChild($dialog, "Button", 1)
if ($openButton -eq [IntPtr]::Zero) {
    [Console]::Error.WriteLine("Open button (id 1) not found")
    exit 1
}

[MailProofNativeDialog]::SetText($edit, $FilePath)
Start-Sleep -Milliseconds 150
[MailProofNativeDialog]::Click($openButton)

$closeDeadline = (Get-Date).AddSeconds(10)
$closed = $false
while ((Get-Date) -lt $closeDeadline) {
    if ([MailProofNativeDialog]::FindDialog($DialogTitle) -eq [IntPtr]::Zero) {
        $closed = $true
        break
    }
    Start-Sleep -Milliseconds 200
}

$result = @{
    action = "nativePickerSelect"
    dialogTitle = $DialogTitle
    fileNameControl = "Edit#1148"
    openButton = "Button#1"
    textSet = $true
    clicked = $true
    dialogClosed = $closed
} | ConvertTo-Json -Compress
[Console]::Out.WriteLine($result)
if (-not $closed) { exit 1 }
