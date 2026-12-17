/** Shared plain-language labels for glossary UI concepts (GLOSSARY.md `_UI label_`). */

export function privacyHandlingLabel(sensitivity: string): string {
  switch (sensitivity) {
    case "LOW":
      return "Show normally";
    case "MASKED":
      return "Show as hidden detail";
    case "NEVER STORE":
      return "Never save";
    default:
      return sensitivity;
  }
}

export function languageLabel(language: string): string {
  switch (language) {
    case "en":
      return "English";
    case "ar":
      return "Arabic";
    case "mixed":
      return "Mixed";
    default:
      return language;
  }
}

export function plainProvenance(description: string): string {
  return description
    .split(" · ")
    .filter((part) => part !== "LOW")
    .map((part) => {
      switch (part) {
        case "MASKED placeholder only":
          return "Hidden detail only";
        case "same recipient":
          return "Used for this relationship";
        case "from other recipients":
          return "Used with other relationships";
        default:
          return part;
      }
    })
    .join(" · ");
}

export function rejectionReasonLabel(reason: string): string {
  return reason === "never_store" ? "never save" : reason;
}
