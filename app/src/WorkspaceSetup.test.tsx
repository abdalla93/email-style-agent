import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import WorkspaceSetup from "./WorkspaceSetup";
import type { WorkspaceApi } from "./workspaceApi";
import type {
  DisplayNames,
  SetupOutcome,
  SetupSnapshot,
  SetupState,
} from "./types";

const OS = { id: "windows", label: "Windows" };
const WORKSPACE = "C:\\Users\\mira\\EmailWorkspace";

function state(overrides: Partial<SetupState> = {}): SetupState {
  return {
    stage: "names",
    status: "in_progress",
    timestamp: "2026-12-15T09:00:00Z",
    workspacePath: WORKSPACE,
    displayNames: { latin: "", arabic: "" },
    addresses: [],
    syncOverride: false,
    syncRoot: null,
    ...overrides,
  };
}

function snapshot(overrides: Partial<SetupSnapshot> = {}): SetupSnapshot {
  const mergedState = overrides.state;
  return {
    os: OS,
    workspacePath: mergedState ? mergedState.workspacePath : null,
    workspaceExists: mergedState ? true : false,
    state: null,
    setupComplete: mergedState ? mergedState.status === "completed" : false,
    problem: null,
    ...overrides,
  };
}

const fresh = snapshot();

function updated(next: SetupSnapshot): SetupOutcome {
  return { kind: "updated", snapshot: next };
}

function makeApi(overrides: Partial<WorkspaceApi> = {}) {
  const api: WorkspaceApi = {
    getSnapshot: vi.fn(),
    submitLocation: vi.fn(),
    submitNames: vi.fn(),
    submitAddresses: vi.fn(),
    completeSetup: vi.fn(),
    ...overrides,
  };
  return api;
}

async function advanceToNames(user: ReturnType<typeof userEvent.setup>, api: WorkspaceApi) {
  vi.mocked(api.submitLocation).mockResolvedValueOnce(
    updated(snapshot({ state: state({ stage: "names" }) })),
  );
  await user.type(screen.getByLabelText("Your folder"), WORKSPACE);
  await user.click(screen.getByRole("button", { name: "Continue" }));
  return screen.findByRole("heading", { name: "Your names" });
}

async function advanceToAddresses(
  user: ReturnType<typeof userEvent.setup>,
  api: WorkspaceApi,
  names: DisplayNames = { latin: "Mira Hanna", arabic: "ميرا حنا" },
) {
  await advanceToNames(user, api);
  vi.mocked(api.submitNames).mockResolvedValueOnce(
    updated(snapshot({ state: state({ stage: "addresses", displayNames: names }) })),
  );
  await user.type(screen.getByLabelText("Latin display name"), names.latin);
  await user.type(screen.getByLabelText("Arabic display name"), names.arabic);
  await user.click(screen.getByRole("button", { name: "Continue" }));
  return screen.findByRole("heading", { name: "Your addresses" });
}

async function advanceToReview(
  user: ReturnType<typeof userEvent.setup>,
  api: WorkspaceApi,
  addresses = ["mira@example.com", "mira.ar@example.org"],
) {
  await advanceToAddresses(user, api);
  vi.mocked(api.submitAddresses).mockResolvedValueOnce(
    updated(
      snapshot({
        state: state({
          stage: "review",
          displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
          addresses,
        }),
      }),
    ),
  );
  await user.type(screen.getByLabelText("Sending address 1"), addresses[0]);
  await user.click(screen.getByRole("button", { name: "Add another address" }));
  await user.type(screen.getByLabelText("Sending address 2"), addresses[1]);
  await user.click(screen.getByRole("button", { name: "Continue" }));
  return screen.findByRole("heading", { name: "Review and create your folder" });
}

describe("WorkspaceSetup wizard", () => {
  it("shows the choosing state with the auto-detected OS and advances to names", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<WorkspaceSetup initialSnapshot={fresh} api={api} />);

    expect(screen.getByTestId("detected-os")).toHaveTextContent("Windows");
    expect(screen.getByText(/auto-detected/i)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();
    expect(
      within(screen.getByRole("list", { name: "Setup steps" }))
        .getByText("Your folder")
        .closest("li"),
    ).toHaveAttribute("aria-current", "step");
    expect(screen.queryByTestId("setup-error")).toBeNull();
    expect(screen.queryByRole("heading", { name: /Workspace/i })).toBeNull();

    await advanceToNames(user, api);

    expect(api.submitLocation).toHaveBeenCalledWith(WORKSPACE, null);
    expect(screen.getByTestId("detected-os")).toHaveTextContent("Windows");
    expect(
      within(screen.getByRole("list", { name: "Setup steps" }))
        .getByText("Your names")
        .closest("li"),
    ).toHaveAttribute("aria-current", "step");
    expect(screen.getByLabelText("Arabic display name")).toHaveAttribute("dir", "rtl");
    const folderDetails = screen.getByTestId("setup-folder-details");
    expect(folderDetails).not.toHaveAttribute("open");
    expect(folderDetails).toHaveTextContent(WORKSPACE);
    await user.click(within(folderDetails).getByText("Show details"));
    expect(folderDetails).toHaveAttribute("open");
  });

  it("blocks a sync-root location and requires the exact typed override phrase", async () => {
    const user = userEvent.setup();
    const blockedLocation = "C:\\Users\\mira\\OneDrive\\EmailWorkspace";
    const api = makeApi({
      submitLocation: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "blocked_sync_root",
          path: blockedLocation,
          root: "OneDrive",
          message:
            "This folder is inside OneDrive, a cloud-sync location. Choose a local folder, or type USE SYNC FOLDER to override.",
          overridePhrase: "USE SYNC FOLDER",
          overrideRejected: false,
        })
        .mockResolvedValueOnce({
          kind: "blocked_sync_root",
          path: blockedLocation,
          root: "OneDrive",
          message: "The override phrase did not match. Type USE SYNC FOLDER exactly.",
          overridePhrase: "USE SYNC FOLDER",
          overrideRejected: true,
        })
        .mockResolvedValueOnce(
          updated(
            snapshot({
              state: state({ stage: "names", workspacePath: blockedLocation, syncOverride: true, syncRoot: "OneDrive" }),
              workspacePath: blockedLocation,
            }),
          ),
        ),
    });
    render(<WorkspaceSetup initialSnapshot={fresh} api={api} />);

    await user.type(screen.getByLabelText("Your folder"), blockedLocation);
    await user.click(screen.getByRole("button", { name: "Continue" }));

    const block = await screen.findByTestId("sync-block");
    expect(block).toHaveTextContent("OneDrive");
    expect(block).toHaveTextContent("USE SYNC FOLDER");
    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();
    expect(api.submitLocation).toHaveBeenLastCalledWith(blockedLocation, null);

    const overrideInput = screen.getByLabelText("Type USE SYNC FOLDER to override");
    await user.type(overrideInput, "yes please");
    await user.click(screen.getByRole("button", { name: "Allow this location" }));

    await waitFor(() =>
      expect(api.submitLocation).toHaveBeenLastCalledWith(blockedLocation, "yes please"),
    );
    expect(await screen.findByTestId("sync-block")).toHaveTextContent("did not match");
    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();

    await user.clear(screen.getByLabelText("Type USE SYNC FOLDER to override"));
    await user.type(screen.getByLabelText("Type USE SYNC FOLDER to override"), "USE SYNC FOLDER");
    await user.click(screen.getByRole("button", { name: "Allow this location" }));

    expect(await screen.findByRole("heading", { name: "Your names" })).toBeInTheDocument();
    expect(api.submitLocation).toHaveBeenLastCalledWith(blockedLocation, "USE SYNC FOLDER");
    expect(screen.queryByTestId("sync-block")).toBeNull();
  });

  it("shows validation errors without advancing and supports multiple addresses", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<WorkspaceSetup initialSnapshot={fresh} api={api} />);

    await advanceToNames(user, api);
    vi.mocked(api.submitNames).mockResolvedValueOnce({
      kind: "invalid",
      field: "names",
      message: "Enter at least one display name in Latin or Arabic.",
    });
    await user.click(screen.getByRole("button", { name: "Continue" }));

    const alert = await screen.findByTestId("setup-error");
    expect(alert).toHaveTextContent("Enter at least one display name in Latin or Arabic.");
    expect(screen.getByRole("heading", { name: "Your names" })).toBeInTheDocument();

    vi.mocked(api.submitNames).mockResolvedValueOnce(
      updated(
        snapshot({
          state: state({
            stage: "addresses",
            displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
          }),
        }),
      ),
    );
    await user.type(screen.getByLabelText("Latin display name"), "Mira Hanna");
    await user.type(screen.getByLabelText("Arabic display name"), "ميرا حنا");
    await user.click(screen.getByRole("button", { name: "Continue" }));

    const addressesHeading = await screen.findByRole("heading", { name: "Your addresses" });
    expect(addressesHeading).toBeInTheDocument();
    expect(api.submitNames).toHaveBeenLastCalledWith({ latin: "Mira Hanna", arabic: "ميرا حنا" });

    // Invalid address keeps the step and shows the backend message.
    vi.mocked(api.submitAddresses).mockResolvedValueOnce({
      kind: "invalid",
      field: "addresses",
      message: '"not-an-email" is not a valid email address.',
    });
    await user.type(screen.getByLabelText("Sending address 1"), "not-an-email");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByTestId("setup-error")).toHaveTextContent("not a valid email address");
    expect(screen.getByRole("heading", { name: "Your addresses" })).toBeInTheDocument();

    // Add and remove address rows, then submit the full list.
    await user.click(screen.getByRole("button", { name: "Add another address" }));
    await user.click(screen.getByRole("button", { name: "Add another address" }));
    expect(screen.getByLabelText("Sending address 3")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Remove address 3" }));
    expect(screen.queryByLabelText("Sending address 3")).toBeNull();

    await user.clear(screen.getByLabelText("Sending address 1"));
    await user.type(screen.getByLabelText("Sending address 1"), "mira@example.com");
    await user.type(screen.getByLabelText("Sending address 2"), "ميرا@example.org");
    vi.mocked(api.submitAddresses).mockResolvedValueOnce(
      updated(
        snapshot({
          state: state({
            stage: "review",
            displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
            addresses: ["mira@example.com", "ميرا@example.org"],
          }),
        }),
      ),
    );
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(
      await screen.findByRole("heading", { name: "Review and create your folder" }),
    ).toBeInTheDocument();
    expect(api.submitAddresses).toHaveBeenLastCalledWith([
      "mira@example.com",
      "ميرا@example.org",
    ]);
  });

  it("reviews the Workspace areas, shows the creating state, and completes", async () => {
    const user = userEvent.setup();
    const completeSnapshot = snapshot({
      state: state({
        stage: "complete",
        status: "completed",
        timestamp: "2026-12-15T09:05:00Z",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com", "mira.ar@example.org"],
      }),
      setupComplete: true,
    });
    let resolveComplete: (outcome: SetupOutcome) => void = () => {};
    const pendingComplete = new Promise<SetupOutcome>((resolve) => {
      resolveComplete = resolve;
    });
    const api = makeApi({
      completeSetup: vi.fn().mockReturnValueOnce(pendingComplete),
    });
    const onOpenWorkspace = vi.fn();
    render(
      <WorkspaceSetup initialSnapshot={fresh} api={api} onOpenWorkspace={onOpenWorkspace} />,
    );

    await advanceToReview(user, api);

    // Review shows collected data, OS, and the folder structure behind a disclosure.
    expect(screen.getByTestId("detected-os")).toHaveTextContent("Windows");
    expect(screen.getByTestId("review-path")).toHaveTextContent(WORKSPACE);
    expect(screen.getByTestId("review-addresses")).toHaveTextContent("mira@example.com");
    expect(screen.getByTestId("review-addresses")).toHaveTextContent("mira.ar@example.org");
    expect(screen.queryByText(/Private Zone|Safe Zone/)).toBeNull();
    const whatGetsCreated = screen.getByTestId("what-gets-created");
    expect(whatGetsCreated).not.toHaveAttribute("open");
    await user.click(within(whatGetsCreated).getByText("What gets created"));
    expect(whatGetsCreated).toHaveAttribute("open");
    for (const folder of [
      "data/private/raw",
      "data/private/eml",
      "data/private/maps",
      "data/private/facts.json",
      "data/private/inbox",
      "data/private/restored",
      "data/private/review",
      "data/private/edits",
      "data/safe",
      "profile",
      "drafts",
      "feedback",
      "tests",
      "prompts",
    ]) {
      const matches = within(whatGetsCreated).getAllByText(folder);
      expect(matches.length, `expected ${folder} in review`).toBeGreaterThan(0);
    }
    expect(within(whatGetsCreated).getByText("Stays on this PC")).toBeInTheDocument();
    expect(within(whatGetsCreated).getByText("Safe to share with the AI")).toBeInTheDocument();
    expect(screen.getByText(/does not read or import any mail/i)).toBeInTheDocument();

    // Creating state: button disabled with progress label while pending.
    await user.click(screen.getByRole("button", { name: "Create folder" }));
    expect(api.completeSetup).toHaveBeenCalledTimes(1);
    const busyButton = screen.getByRole("button", { name: /Creating your folder/ });
    expect(busyButton).toBeDisabled();
    expect(busyButton).toHaveAttribute("aria-busy", "true");

    await act(async () => {
      resolveComplete(updated(completeSnapshot));
    });

    const complete = await screen.findByTestId("setup-complete");
    expect(complete).toHaveTextContent("Your folder is ready");
    expect(screen.getByTestId("detected-os")).toHaveTextContent("Windows");
    expect(complete).toHaveTextContent(WORKSPACE);
    expect(complete).toHaveTextContent("No mail has been read");
    expect(screen.queryByText(/Private Zone|Safe Zone/)).toBeNull();
    expect(screen.queryByTestId("resume-banner")).toBeNull();

    await user.click(screen.getByRole("button", { name: "Open your folder" }));
    expect(onOpenWorkspace).toHaveBeenCalledWith(completeSnapshot);
  });

  it("resumes at the saved step with prefilled answers and a resume notice", async () => {
    const user = userEvent.setup();
    const saved = snapshot({
      state: state({
        stage: "addresses",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
      }),
    });
    const api = makeApi({
      submitAddresses: vi.fn().mockResolvedValueOnce(
        updated(
          snapshot({
            state: state({
              stage: "review",
              displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
              addresses: ["mira@example.com", "mira.ar@example.org"],
            }),
          }),
        ),
      ),
    });
    render(<WorkspaceSetup initialSnapshot={saved} api={api} />);

    expect(screen.getByTestId("resume-banner")).toHaveTextContent(/Resume setup/i);
    expect(screen.getByTestId("resume-banner")).toHaveTextContent(/step 3 of 4/i);
    expect(screen.getByTestId("resume-banner")).toHaveTextContent("Your addresses");
    expect(screen.getByRole("heading", { name: "Your addresses" })).toBeInTheDocument();
    expect(
      within(screen.getByRole("list", { name: "Setup steps" }))
        .getByText("Your addresses")
        .closest("li"),
    ).toHaveAttribute("aria-current", "step");
    expect(screen.getByLabelText("Sending address 1")).toHaveValue("mira@example.com");
    const folderDetails = screen.getByTestId("setup-folder-details");
    expect(folderDetails).not.toHaveAttribute("open");
    expect(folderDetails).toHaveTextContent(WORKSPACE);
    await user.click(within(folderDetails).getByText("Show details"));
    expect(folderDetails).toHaveAttribute("open");

    await user.click(screen.getByRole("button", { name: "Add another address" }));
    await user.type(screen.getByLabelText("Sending address 2"), "mira.ar@example.org");
    await user.click(screen.getByRole("button", { name: "Continue" }));

    const review = await screen.findByRole("heading", {
      name: "Review and create your folder",
    });
    expect(review).toBeInTheDocument();
    // Saved names are still shown in review even though the names form was skipped.
    expect(screen.getByText("Mira Hanna")).toBeInTheDocument();
    expect(screen.getByText("ميرا حنا")).toBeInTheDocument();
    expect(screen.queryByTestId("resume-banner")).toBeNull();
  });

  it("resumes directly at review and lets the user step back to addresses", async () => {
    const user = userEvent.setup();
    const saved = snapshot({
      state: state({
        stage: "review",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
        syncOverride: true,
        syncRoot: "Dropbox",
      }),
    });
    const api = makeApi();
    render(<WorkspaceSetup initialSnapshot={saved} api={api} />);

    expect(screen.getByRole("heading", { name: "Review and create your folder" })).toBeInTheDocument();
    expect(screen.getByTestId("resume-banner")).toHaveTextContent(/step 4 of 4/i);
    expect(
      within(screen.getByRole("list", { name: "Setup steps" }))
        .getByText("Review")
        .closest("li"),
    ).toHaveAttribute("aria-current", "step");
    expect(screen.getByText(/Override recorded.*Dropbox/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("heading", { name: "Your addresses" })).toBeInTheDocument();
    expect(screen.getByLabelText("Sending address 1")).toHaveValue("mira@example.com");
  });

  it("shows startup problems on the choosing step and reports backend failures", async () => {
    const user = userEvent.setup();
    const problem = snapshot({
      problem: "Workspace folder not found: C:\\Old\\EmailWorkspace. Choose a folder to continue.",
    });
    const api = makeApi({
      submitLocation: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "failed",
          message: "Could not create the Workspace folder: access denied.",
        }),
    });
    render(<WorkspaceSetup initialSnapshot={problem} api={api} />);

    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();
    expect(screen.getByTestId("setup-problem")).toHaveTextContent("Workspace folder not found");

    await user.type(screen.getByLabelText("Your folder"), "D:\\EmailWorkspace");
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(await screen.findByTestId("setup-error")).toHaveTextContent("access denied");
    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();
  });

  it("shows a failed state when the backend rejects a step", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      submitLocation: vi.fn().mockRejectedValueOnce(new Error("backend unavailable")),
    });
    render(<WorkspaceSetup initialSnapshot={fresh} api={api} />);

    await user.type(screen.getByLabelText("Your folder"), WORKSPACE);
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(await screen.findByTestId("setup-error")).toHaveTextContent("backend unavailable");
    expect(screen.getByRole("heading", { name: "Choose your folder" })).toBeInTheDocument();
  });
});
