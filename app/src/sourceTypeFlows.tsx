import EmlFilesForm from "./EmlFilesForm";
import ImapSourceForm from "./ImapForm";
import OutlookPstForm from "./OutlookPstForm";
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
export { IMAP_SOURCE_TYPE };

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

function pstOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const pstPath = (values.pstPath ?? "").trim();
  return pstPath ? { pstPath } : null;
}

function emlOptions(values: SourceFormValues, _mode?: SourceFlowMode) {
  const emlPath = (values.emlPath ?? "").trim();
  return emlPath ? { emlPath } : null;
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
};

export function sourceTypeFlow(
  sourceType: string,
): SourceTypeFlowDefinition | undefined {
  return SOURCE_TYPE_FLOWS[sourceType];
}
