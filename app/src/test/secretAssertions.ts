import { expect } from "vitest";

/**
 * Assert a secret never appears in rendered text or serialized DOM HTML
 * (`documentElement.outerHTML`), including attribute values.
 */
export function expectNoSecretInDom(secret: string): void {
  expect(document.documentElement.outerHTML).not.toContain(secret);
  expect(document.body.textContent ?? "").not.toContain(secret);
}
