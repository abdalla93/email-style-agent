import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import SourcePathField from "./SourcePathField";
import type { SourcePicker } from "./sourcePicker";

function makePicker(overrides: Partial<SourcePicker> = {}): SourcePicker {
  return {
    pickFile: vi.fn().mockResolvedValue(null),
    pickFolder: vi.fn().mockResolvedValue(null),
    ...overrides,
  };
}

describe("SourcePathField", () => {
  it("picks a folder through the injected picker and keeps the path editable", async () => {
    const user = userEvent.setup();
    const picker = makePicker({
      pickFolder: vi.fn().mockResolvedValue("D:\\Mail\\Exports"),
    });
    function FolderField() {
      const [value, setValue] = useState("");
      return (
        <SourcePathField
          id="export-folder"
          label="Export folder"
          mode="folder"
          value={value}
          onChange={setValue}
          picker={picker}
          pickerTitle="Choose export folder"
        />
      );
    }
    render(<FolderField />);

    await user.click(screen.getByRole("button", { name: "Choose folder" }));
    const input = screen.getByLabelText("Export folder");
    await waitFor(() => expect(input).toHaveValue("D:\\Mail\\Exports"));
    expect(picker.pickFolder).toHaveBeenCalledWith({ title: "Choose export folder" });
    expect(picker.pickFile).not.toHaveBeenCalled();

    await user.clear(input);
    await user.type(input, "D:\\Edited");
    expect(input).toHaveValue("D:\\Edited");
  });

  it("leaves the path unchanged when the picker is cancelled", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue(null);
    const onChange = vi.fn();
    const onPickError = vi.fn();
    render(
      <SourcePathField
        id="export-file"
        label="Export file"
        value={"C:\\Existing.pst"}
        onChange={onChange}
        picker={makePicker({ pickFile })}
        onPickError={onPickError}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(1));
    expect(onChange).not.toHaveBeenCalled();
    expect(onPickError).not.toHaveBeenCalled();
  });

  it("reports picker failures with a safe message that never echoes a path", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const onPickError = vi.fn();
    const picker = makePicker({
      pickFile: vi.fn().mockRejectedValue(new Error("dialog failed for C:\\Secret\\mail.pst")),
    });
    render(
      <SourcePathField
        id="export-file"
        label="Export file"
        value=""
        onChange={onChange}
        picker={picker}
        onPickError={onPickError}
      />,
    );

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() =>
      expect(onPickError).toHaveBeenCalledWith(
        "The file picker could not be opened. Enter the path manually.",
      ),
    );
    expect(onChange).not.toHaveBeenCalled();
  });
});
