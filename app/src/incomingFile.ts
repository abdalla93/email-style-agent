export const MAX_INCOMING_FILE_BYTES = 2_000_000;

export interface IncomingFileAdapter {
  readFile(file: File): Promise<string>;
}

const ALLOWED_EXTENSIONS = [".txt", ".eml"];
const ALLOWED_TYPES = ["message/rfc822"];

function fileLooksAllowed(file: File): boolean {
  const name = (file.name || "").toLowerCase();
  const type = (file.type || "").toLowerCase();
  if (ALLOWED_EXTENSIONS.some((extension) => name.endsWith(extension))) {
    return true;
  }
  if (type.startsWith("text/") || ALLOWED_TYPES.includes(type)) {
    return true;
  }
  return false;
}

/**
 * File reading adapter kept behind a seam so UI tests can inject a fake
 * reader without relying on browser File/FileReader behavior.
 */
export const browserIncomingFileAdapter: IncomingFileAdapter = {
  async readFile(file: File): Promise<string> {
    if (!fileLooksAllowed(file)) {
      throw new Error("Only .txt and .eml files can be imported.");
    }
    if (file.size > MAX_INCOMING_FILE_BYTES) {
      throw new Error("This file is larger than the 2 MB import limit.");
    }
    return file.text();
  },
};

export function readIncomingFile(
  file: File,
  adapter: IncomingFileAdapter = browserIncomingFileAdapter,
): Promise<string> {
  return adapter.readFile(file);
}
