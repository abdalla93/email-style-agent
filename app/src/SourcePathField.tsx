import { useState } from "react";
import type { ReactNode } from "react";

import type { PickerFileFilter, SourcePicker } from "./sourcePicker";

export interface SourcePathFieldProps {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  picker: SourcePicker;
  mode?: "file" | "folder";
  placeholder?: string;
  hint?: ReactNode;
  disabled?: boolean;
  pickerTitle?: string;
  filters?: PickerFileFilter[];
  onPickError?: (message: string) => void;
}

const PICK_ERROR_MESSAGE =
  "The file picker could not be opened. Enter the path manually.";

/**
 * Editable, pasteable path input with a native picker action beside it.
 * Shared by file/folder-based Source flows so picker handling is not duplicated.
 */
export default function SourcePathField({
  id,
  label,
  value,
  onChange,
  picker,
  mode = "file",
  placeholder,
  hint,
  disabled = false,
  pickerTitle,
  filters,
  onPickError,
}: SourcePathFieldProps) {
  const [picking, setPicking] = useState(false);
  const isFolder = mode === "folder";
  const locked = disabled || picking;

  async function handlePick() {
    if (locked) {
      return;
    }
    setPicking(true);
    try {
      const picked = isFolder
        ? await picker.pickFolder({ title: pickerTitle })
        : await picker.pickFile({ title: pickerTitle, filters });
      if (picked !== null && picked !== "") {
        onChange(picked);
      }
    } catch {
      onPickError?.(PICK_ERROR_MESSAGE);
    } finally {
      setPicking(false);
    }
  }

  return (
    <div className="setup-field">
      <label htmlFor={id}>{label}</label>
      <div className="path-input-row">
        <input
          id={id}
          className="text-input"
          type="text"
          dir="auto"
          value={value}
          onChange={(event) => onChange(event.target.value)}
          placeholder={placeholder}
          autoComplete="off"
          spellCheck={false}
          disabled={locked}
        />
        <button
          type="button"
          className="secondary-button"
          onClick={() => void handlePick()}
          disabled={locked}
        >
          {picking ? "Choosing…" : isFolder ? "Choose folder" : "Choose file"}
        </button>
      </div>
      {hint ? <p className="setup-hint">{hint}</p> : null}
    </div>
  );
}
