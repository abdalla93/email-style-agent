import type { SourceOptions } from "./sourceApi";
import type { SourceFlowMode, SourceFormValues } from "./sourceTypeFlowTypes";
import type { SourceView } from "./types";

export const IMAP_SOURCE_TYPE = "imap";

export type ImapSecurity = "tls" | "starttls";

export type ImapPresetId =
  | "gmail"
  | "icloud"
  | "yahoo"
  | "zoho"
  | "fastmail"
  | "custom";

export interface ImapPreset {
  id: ImapPresetId;
  label: string;
  host: string;
  port: number;
  security: ImapSecurity;
  serverLine: string;
  steps: string[];
}

export const IMAP_PRESETS: ImapPreset[] = [
  {
    id: "gmail",
    label: "Gmail",
    host: "imap.gmail.com",
    port: 993,
    security: "tls",
    serverLine: "imap.gmail.com:993 · implicit TLS",
    steps: [
      "Turn on 2-Step Verification (2FA) for your Google Account, then create an app password (Google Account → Security → App passwords).",
      "Enter the app password below. Gmail rejects your normal Google password for IMAP, and the app password only works while 2-Step Verification is on.",
      "App passwords are unavailable with security-key-only 2-Step Verification (security keys only), with Advanced Protection on, or when a Google Workspace admin blocks app passwords or IMAP access.",
      "If app passwords are blocked for this account, use a local export Source Type instead.",
    ],
  },
  {
    id: "icloud",
    label: "iCloud",
    host: "imap.mail.me.com",
    port: 993,
    security: "tls",
    serverLine: "imap.mail.me.com:993 · implicit TLS",
    steps: [
      "Create an app-specific password at appleid.apple.com (Sign-In and Security → App-Specific Passwords).",
      "Enter that app-specific password below. Your Apple ID password is not accepted for IMAP.",
    ],
  },
  {
    id: "yahoo",
    label: "Yahoo",
    host: "imap.mail.yahoo.com",
    port: 993,
    security: "tls",
    serverLine: "imap.mail.yahoo.com:993 · implicit TLS",
    steps: [
      "Generate an app password in Yahoo Account Security, then enter it below.",
      "Your regular Yahoo password is not accepted for IMAP.",
    ],
  },
  {
    id: "zoho",
    label: "Zoho",
    host: "imap.zoho.com",
    port: 993,
    security: "tls",
    serverLine: "imap.zoho.com:993 · implicit TLS",
    steps: [
      "Use an app password from Zoho Accounts (Security → App Passwords), or your Zoho mail password if app passwords are not enabled for your account.",
    ],
  },
  {
    id: "fastmail",
    label: "Fastmail",
    host: "imap.fastmail.com",
    port: 993,
    security: "tls",
    serverLine: "imap.fastmail.com:993 · implicit TLS",
    steps: [
      "Create an app password in Fastmail Settings → Privacy & Security → App passwords, then enter it below.",
    ],
  },
  {
    id: "custom",
    label: "Custom IMAP server",
    host: "",
    port: 993,
    security: "tls",
    serverLine: "Custom host and port",
    steps: [
      "Use implicit TLS on port 993 or STARTTLS on port 143 with your server's IMAP hostname.",
      "Ask your mail administrator for the IMAP host, port, and required TLS mode.",
      "TLS certificate verification is always on. There is no option to skip or bypass certificate checks.",
    ],
  },
];

export function getImapPreset(presetId: string | undefined): ImapPreset {
  return (
    IMAP_PRESETS.find((preset) => preset.id === presetId) ?? IMAP_PRESETS[0]
  );
}

export function isImapCustomPreset(presetId: string | undefined): boolean {
  return getImapPreset(presetId).id === "custom";
}

function trimmed(value: string | undefined): string {
  return (value ?? "").trim();
}

/**
 * Build the Adapter options for IMAP add (connection fields + masked app
 * password) or Import again (existing source id + optional updated password;
 * the stored Private Zone profile and credential are reused by the backend).
 */
export function buildImapOptions(
  values: SourceFormValues,
  mode: SourceFlowMode,
  existingSource?: SourceView | null,
): SourceOptions | null {
  if (mode === "reimport") {
    const sourceId = existingSource?.sourceId?.trim();
    if (!sourceId) {
      return null;
    }
    const options: SourceOptions = { sourceId };
    const password = trimmed(values.password);
    if (password) {
      options.password = password;
    }
    return options;
  }

  const preset = getImapPreset(values.preset);
  const username = trimmed(values.username);
  const password = trimmed(values.password);
  if (!username || !password) {
    return null;
  }

  let host: string;
  let port: number;
  let security: ImapSecurity;
  if (preset.id === "custom") {
    host = trimmed(values.host);
    const portText = trimmed(values.port) || "993";
    if (!/^\d+$/.test(portText)) {
      return null;
    }
    port = Number(portText);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      return null;
    }
    security = values.security === "starttls" ? "starttls" : "tls";
  } else {
    host = preset.host;
    port = preset.port;
    security = preset.security;
  }
  if (!host || /\s/.test(host)) {
    return null;
  }
  return { host, port, security, username, password };
}
