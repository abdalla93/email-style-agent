import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import { tauriSourcePicker } from "./sourcePicker";

const openMock = vi.mocked(open);

beforeEach(() => {
  openMock.mockReset();
});

describe("tauriSourcePicker", () => {
  it("picks one file through the Tauri dialog plugin open command", async () => {
    openMock.mockResolvedValue("D:\\Mail\\sent.pst");
    const filters = [{ name: "Outlook Data File", extensions: ["pst"] }];

    await expect(
      tauriSourcePicker.pickFile({ title: "Choose exported PST file", filters }),
    ).resolves.toBe("D:\\Mail\\sent.pst");

    expect(openMock).toHaveBeenCalledTimes(1);
    const options = openMock.mock.calls[0][0];
    expect(options).toMatchObject({
      multiple: false,
      directory: false,
      title: "Choose exported PST file",
      filters,
    });
  });

  it("returns null when the file dialog is cancelled", async () => {
    openMock.mockResolvedValue(null);

    await expect(tauriSourcePicker.pickFile()).resolves.toBeNull();
    expect(openMock).toHaveBeenCalledTimes(1);
    expect(openMock.mock.calls[0][0]).toMatchObject({
      multiple: false,
      directory: false,
    });
  });

  it("picks multiple files through the Tauri dialog plugin open command", async () => {
    const pickFiles = tauriSourcePicker.pickFiles;
    expect(pickFiles).toBeDefined();
    if (!pickFiles) {
      return;
    }
    openMock.mockResolvedValue(["D:\\Mail\\Part 1.mbox", "D:\\Mail\\Part 2.mbox"]);
    const filters = [
      { name: "Takeout mail export", extensions: ["mbox", "zip", "tgz"] },
    ];

    await expect(
      pickFiles({ title: "Choose Takeout mail exports", filters }),
    ).resolves.toEqual(["D:\\Mail\\Part 1.mbox", "D:\\Mail\\Part 2.mbox"]);

    expect(openMock).toHaveBeenCalledTimes(1);
    expect(openMock.mock.calls[0][0]).toMatchObject({
      multiple: true,
      directory: false,
      title: "Choose Takeout mail exports",
      filters,
    });

    openMock.mockResolvedValue(null);
    await expect(pickFiles()).resolves.toEqual([]);
  });

  it("picks one folder through the Tauri dialog plugin open command", async () => {
    openMock.mockResolvedValue("D:\\Mail\\Exports");

    await expect(
      tauriSourcePicker.pickFolder({ title: "Choose export folder" }),
    ).resolves.toBe("D:\\Mail\\Exports");

    expect(openMock).toHaveBeenCalledTimes(1);
    expect(openMock.mock.calls[0][0]).toMatchObject({
      multiple: false,
      directory: true,
      title: "Choose export folder",
    });
  });

  it("returns null when the folder dialog is cancelled", async () => {
    openMock.mockResolvedValue(null);

    await expect(tauriSourcePicker.pickFolder()).resolves.toBeNull();
    expect(openMock).toHaveBeenCalledTimes(1);
    expect(openMock.mock.calls[0][0]).toMatchObject({
      multiple: false,
      directory: true,
    });
  });
});
