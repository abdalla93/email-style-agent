import OutlookPstForm from "./OutlookPstForm";
import type {
  SourceFormStepProps,
  SourceFormValues,
  SourceTypeFlowDefinition,
} from "./sourceTypeFlowTypes";

export const OUTLOOK_CLASSIC_SOURCE_TYPE = "outlook_pst";
export const OUTLOOK_NEW_SOURCE_TYPE = "outlook_new_pst";

function OutlookClassicFormStep(props: SourceFormStepProps) {
  return <OutlookPstForm variant="classic" {...props} />;
}

function OutlookNewFormStep(props: SourceFormStepProps) {
  return <OutlookPstForm variant="new" {...props} />;
}

function pstOptions(values: SourceFormValues) {
  const pstPath = (values.pstPath ?? "").trim();
  return pstPath ? { pstPath } : null;
}

const SOURCE_TYPE_FLOWS: Record<string, SourceTypeFlowDefinition> = {
  [OUTLOOK_CLASSIC_SOURCE_TYPE]: {
    id: OUTLOOK_CLASSIC_SOURCE_TYPE,
    addActionLabel: "Add Outlook source",
    missingInputMessage: "Enter the path to your exported .pst file.",
    buildOptions: pstOptions,
    FormStep: OutlookClassicFormStep,
  },
  [OUTLOOK_NEW_SOURCE_TYPE]: {
    id: OUTLOOK_NEW_SOURCE_TYPE,
    addActionLabel: "Add Outlook (new for Windows) source",
    missingInputMessage: "Enter the path to your exported .pst file.",
    buildOptions: pstOptions,
    FormStep: OutlookNewFormStep,
  },
};

export function sourceTypeFlow(
  sourceType: string,
): SourceTypeFlowDefinition | undefined {
  return SOURCE_TYPE_FLOWS[sourceType];
}
