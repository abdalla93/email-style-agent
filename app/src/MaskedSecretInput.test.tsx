import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import MaskedSecretInput from "./MaskedSecretInput";
import { expectNoSecretInDom } from "./test/secretAssertions";

function Harness() {
  const [value, setValue] = useState("");
  return (
    <form>
      <label htmlFor="secret">App password</label>
      <MaskedSecretInput
        id="secret"
        value={value}
        onChange={(event) => setValue(event.target.value)}
      />
      <output data-testid="mirror">{value ? "set" : "empty"}</output>
    </form>
  );
}

describe("MaskedSecretInput", () => {
  it("is masked, controlled, and never serializes the value into DOM attributes", async () => {
    const user = userEvent.setup();
    const secret = "synthetic-masked-secret-99";
    render(<Harness />);
    const input = screen.getByLabelText("App password") as HTMLInputElement;
    expect(input).toHaveAttribute("type", "password");
    await user.type(input, secret);
    expect(input).toHaveValue(secret);
    expect(screen.getByTestId("mirror")).toHaveTextContent("set");
    expect(input.getAttribute("value")).toBeNull();
    expectNoSecretInDom(secret);
    await user.clear(input);
    expect(input).toHaveValue("");
    expect(input.getAttribute("value")).toBeNull();
  });
});
