import type { SourceProviderOption } from "./types";

/**
 * Shared test fixture: all eight builtin Source Types in agreed catalog order,
 * all available (no coming-later entries), with canonical labels/descriptions
 * and Network Source flags. Keep in sync with the Rust SOURCE_TYPE_CATALOG.
 */
export const SOURCE_TYPE_CATALOG_FIXTURE: readonly SourceProviderOption[] = [
  {
    id: "outlook_pst",
    label: "Outlook (classic desktop)",
    description:
      "Export Sent Items to a .pst file from classic Outlook, then import your Sent mail. The original .pst file is not modified.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "outlook_new_pst",
    label: "Outlook (new for Windows)",
    description:
      "Export Sent mail from new Outlook to a mail-only .pst file (Settings → Files → Export → Get started); calendar and contacts are not included.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "gmail_takeout",
    label: "Gmail / Google Workspace",
    description:
      "Export Gmail or Google Workspace mail with Google Takeout: Takeout → Mail, Sent label or all mail, download/unzip, then choose the .mbox, .zip, or .tgz archive.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "mbox_file",
    label: "MBOX file",
    description:
      "Generic .mbox export from Apple Mail, Thunderbird export, or another mail tool; choose one or more .mbox files or a folder of .mbox files.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "eml_files",
    label: "EML files",
    description:
      "A folder of .eml files (subfolders are included) or a .zip archive of .eml files, such as a Windows Mail/People export or any .eml collection.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "thunderbird",
    label: "Thunderbird",
    description:
      "Import sent mail from a local Thunderbird profile folder or plain mbox file. Close Thunderbird before importing; the profile is never modified and password stores are not read.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "imap",
    label: "IMAP (read-only)",
    description: "Read-only IMAP Sent folder using a mailbox password.",
    available: true,
    availabilityNote: null,
    network: true,
  },
  {
    id: "microsoft_graph",
    label: "Microsoft 365 / Outlook.com (read-only)",
    description:
      "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
    available: true,
    availabilityNote: null,
    network: true,
  },
];

/** Return a fresh mutable copy of the shared catalog fixture for each test. */
export function sourceTypeCatalogFixture(): SourceProviderOption[] {
  return SOURCE_TYPE_CATALOG_FIXTURE.map((option) => ({ ...option }));
}

/** Return one Source Type fixture option by id (fresh copy). */
export function sourceTypeFixture(id: string): SourceProviderOption {
  const option = SOURCE_TYPE_CATALOG_FIXTURE.find((item) => item.id === id);
  if (!option) {
    throw new Error(`unknown Source Type fixture: ${id}`);
  }
  return { ...option };
}
