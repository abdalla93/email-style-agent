import EmlFilesForm from "./EmlFilesForm";
import GmailTakeoutForm from "./GmailTakeoutForm";
import GraphSourceForm from "./GraphForm";
import ImapSourceForm from "./ImapForm";
import MboxFileForm from "./MboxFileForm";
import OutlookPstForm from "./OutlookPstForm";
import ThunderbirdForm from "./ThunderbirdForm";
import {
  MICROSOFT_GRAPH_SOURCE_TYPE,
  buildGraphOptions,
} from "./graphClientId";
import { IMAP_SOURCE_TYPE, buildImapOptions } from "./imapPresets";
import type {
  SourceFlowMode,
  SourceFormStepProps,
  SourceFormValues,
  SourceTypeFlowDefinition,
} from "./sourceTypeFlowTypes";

export const OUTLOOK_CLASSIC_SOURCE_TYPE = "outlook_pst";
export const OUTLOOK_NEW_SOURCE_TYPE = "outlook_new_pst";
export const EML_FILES_SOURCE_TYPE = "eml_files";
export const GMAIL_TAKEOUT_SOURCE_TYPE = "gmail_takeout";
export const THUNDERBIRD_SOURCE_TYPE = "thunderbird";
export const MBOX_FILE_SOURCE_TYPE = "mbox_file";
export { IMAP_SOURCE_TYPE, MICROSOFT_GRAPH_SOURCE_TYPE };

function OutlookClassicFormStep(props: SourceFormStepProps) {
  return <OutlookPstForm variant="classic" {...props} />;
}

function OutlookNewFormStep(props: SourceFormStepProps) {
  return <OutlookPstForm variant="new" {...props} />;
}

function ImapAddFormStep(props: SourceFormStepProps) {
  return <ImapSourceForm variant="add" {...props} />;
}

function ImapReimportFormStep(props: SourceFormStepProps) {
  return <ImapSourceForm variant="reimport" {...props} />;
}

function GraphAddFormStep(props: SourceFormStepProps) {
  return <GraphSourceForm variant="add" {...props} />;
}

function GraphReimportFormStep(props: SourceFormStepProps) {
  return <GraphSourceForm variant="reimport" {...props} />;
}

function pstOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const pstPath = (values.pstPath ?? "").trim();
  return pstPath ? { pstPath } : null;
}

function emlOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const emlPath = (values.emlPath ?? "").trim();
  return emlPath ? { emlPath } : null;
}

export function parseGmailPaths(value: string | undefined): string[] {
  const seen = new Set<string>();
  const paths: string[] = [];
  for (const line of (value ?? "").split(/\r?\n/)) {
    const trimmed = line.trim();
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed);
      paths.push(trimmed);
    }
  }
  return paths;
}

function gmailOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const gmailPaths = parseGmailPaths(values.gmailPaths);
  return gmailPaths.length > 0 ? { gmailPaths } : null;
}

function GmailTakeoutFormStep(props: SourceFormStepProps) {
  return <GmailTakeoutForm {...props} />;
}

function thunderbirdOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const thunderbirdPath = (values.thunderbirdPath ?? "").trim();
  return thunderbirdPath ? { thunderbirdPath } : null;
}

export function parseMboxPaths(value: string | undefined): string[] {
  const seen = new Set<string>();
  const paths: string[] = [];
  for (const line of (value ?? "").split(/\r?\n/)) {
    const trimmed = line.trim();
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed);
      paths.push(trimmed);
    }
  }
  return paths;
}

function mboxOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const mboxPaths = parseMboxPaths(values.mboxPaths);
  return mboxPaths.length > 0 ? { mboxPaths } : null;
}

const SOURCE_TYPE_FLOWS: Record<string, SourceTypeFlowDefinition> = {
  [OUTLOOK_CLASSIC_SOURCE_TYPE]: {
    id: OUTLOOK_CLASSIC_SOURCE_TYPE,
    addActionLabel: "Add Outlook source",
    missingInputMessage: "Enter the path to your exported .pst file.",
    reimportMissingInputMessage: "Enter the path to your fresh exported .pst file.",
    buildOptions: pstOptions,
    FormStep: OutlookClassicFormStep,
    originalNote: "The original .pst file was not modified.",
  },
  [OUTLOOK_NEW_SOURCE_TYPE]: {
    id: OUTLOOK_NEW_SOURCE_TYPE,
    addActionLabel: "Add Outlook (new for Windows) source",
    missingInputMessage: "Enter the path to your exported .pst file.",
    reimportMissingInputMessage: "Enter the path to your fresh exported .pst file.",
    buildOptions: pstOptions,
    FormStep: OutlookNewFormStep,
    originalNote: "The original .pst file was not modified.",
  },
  [EML_FILES_SOURCE_TYPE]: {
    id: EML_FILES_SOURCE_TYPE,
    addActionLabel: "Add EML files source",
    missingInputMessage: "Enter the path to your EML folder or .zip archive.",
    reimportMissingInputMessage:
      "Enter the path to your fresh EML folder or .zip archive.",
    buildOptions: emlOptions,
    FormStep: EmlFilesForm,
    ReimportStep: EmlFilesForm,
    previewHeading: "Confirm EML files",
    originalNote: "The original EML files or archive were not modified.",
  },
  [GMAIL_TAKEOUT_SOURCE_TYPE]: {
    id: GMAIL_TAKEOUT_SOURCE_TYPE,
    addActionLabel: "Add Gmail / Google Workspace source",
    missingInputMessage: "Enter or choose a Takeout mail export, archive, or folder.",
    reimportMissingInputMessage:
      "Enter or choose a fresh Takeout mail export, archive, or folder.",
    buildOptions: gmailOptions,
    FormStep: GmailTakeoutFormStep,
    previewHeading: "Confirm Sent mail files",
    originalNote: "The original Takeout export was not modified.",
    previewKind: "files",
  },
  [THUNDERBIRD_SOURCE_TYPE]: {
    id: THUNDERBIRD_SOURCE_TYPE,
    addActionLabel: "Add Thunderbird source",
    missingInputMessage:
      "Enter or choose a Thunderbird profile folder, mail folder, or mbox file.",
    reimportMissingInputMessage:
      "Enter or choose a fresh Thunderbird profile folder, mail folder, or mbox file.",
    buildOptions: thunderbirdOptions,
    FormStep: ThunderbirdForm,
    ReimportStep: ThunderbirdForm,
    previewHeading: "Confirm Sent mbox files",
    originalNote: "The original Thunderbird profile was not modified.",
    previewKind: "thunderbird",
    selectionLabel: "Mbox files",
  },
  [MBOX_FILE_SOURCE_TYPE]: {
    id: MBOX_FILE_SOURCE_TYPE,
    addActionLabel: "Add MBOX file source",
    missingInputMessage: "Enter or choose one or more .mbox files or a folder.",
    reimportMissingInputMessage:
      "Enter or choose fresh .mbox files or a folder.",
    buildOptions: mboxOptions,
    FormStep: MboxFileForm,
    previewHeading: "Confirm Sent mail files",
    originalNote: "The original .mbox files were not modified.",
    previewKind: "mbox",
  },
  [IMAP_SOURCE_TYPE]: {
    id: IMAP_SOURCE_TYPE,
    addActionLabel: "Add IMAP source",
    missingInputMessage:
      "Enter the mail server settings, username, and app password.",
    reimportMissingInputMessage:
      "This source needs its saved credentials; enter a new app password to reconnect.",
    buildOptions: buildImapOptions,
    FormStep: ImapAddFormStep,
    ReimportStep: ImapReimportFormStep,
    originalNote:
      "Your mailbox was read read-only; no messages, flags, folders, or labels were changed.",
  },
  [MICROSOFT_GRAPH_SOURCE_TYPE]: {
    id: MICROSOFT_GRAPH_SOURCE_TYPE,
    addActionLabel: "Add Microsoft 365 / Outlook.com source",
    missingInputMessage:
      "Enter a valid Entra application client ID and finish Microsoft sign-in.",
    reimportMissingInputMessage:
      "This source needs its saved sign-in; sign in with Microsoft again to reconnect.",
    buildOptions: buildGraphOptions,
    FormStep: GraphAddFormStep,
    ReimportStep: GraphReimportFormStep,
    cancelPreview: (api, source) => {
      void api.cancelGraphPreview?.(source.sourceId).catch(() => undefined);
    },
    originalNote:
      "Microsoft Graph was read with GET requests only; no messages, folders, or flags were changed.",
  },
};

export function sourceTypeFlow(
  sourceType: string,
): SourceTypeFlowDefinition | undefined {
  return SOURCE_TYPE_FLOWS[sourceType];
}
