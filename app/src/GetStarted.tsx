import { useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriGetStartedApi } from "./getStartedApi";
import type { GetStartedApi } from "./getStartedApi";
import {
  buildRequiredSteps,
  INITIAL_CHECKLIST_STATUS,
  isChecklistReady,
  OPTIONAL_CARDS,
} from "./getStartedModel";
import type { ChecklistStatus, ProbeState, RequiredStep } from "./getStartedModel";
import type { AppSection } from "./navigation";
import "./getStarted.css";

export interface GetStartedProps {
  api?: GetStartedApi;
  onNavigate: (section: AppSection) => void;
}

function badgeText(step: RequiredStep): string {
  switch (step.state) {
    case "loading":
      return "Checking…";
    case "done":
      return "Done";
    case "error":
      return "Not checked";
    case "todo":
      return step.isNext ? "Next step" : "Not done yet";
  }
}

function RequiredStepList({
  steps,
  onNavigate,
}: {
  steps: RequiredStep[];
  onNavigate: (section: AppSection) => void;
}) {
  return (
    <ol className="get-started-steps">
      {steps.map((step, index) => (
        <li
          key={step.id}
          className={`get-started-step get-started-step-${step.state}${
            step.isNext ? " get-started-step-next" : ""
          }`}
          data-testid={`get-started-step-${step.id}`}
          data-state={step.state}
          data-next={step.isNext ? "true" : undefined}
        >
          <span className="get-started-step-mark" aria-hidden="true">
            {step.state === "done" ? "✓" : index + 1}
          </span>
          <div className="get-started-step-body">
            <div className="get-started-step-head">
              <h3>{step.title}</h3>
              <span className="get-started-step-badge">{badgeText(step)}</span>
            </div>
            <p className="get-started-step-desc">{step.description}</p>
            {step.state === "error" ? (
              <p className="get-started-step-note" role="status">
                We couldn&apos;t check this step right now.
              </p>
            ) : null}
            <div className="get-started-step-actions">
              <button
                type="button"
                className={step.isNext ? "primary-button" : "secondary-button"}
                onClick={() => onNavigate(step.target)}
              >
                {step.actionLabel}
              </button>
            </div>
          </div>
        </li>
      ))}
    </ol>
  );
}

export default function GetStarted({ api = tauriGetStartedApi, onNavigate }: GetStartedProps) {
  const [status, setStatus] = useState<ChecklistStatus>(INITIAL_CHECKLIST_STATUS);

  useEffect(() => {
    let active = true;
    setStatus(INITIAL_CHECKLIST_STATUS);

    function settle(key: keyof ChecklistStatus, next: ProbeState) {
      if (active) {
        setStatus((current) => ({ ...current, [key]: next }));
      }
    }

    function load<T>(key: keyof ChecklistStatus, request: () => Promise<T>, probe: (value: T) => ProbeState) {
      request()
        .then((value) => settle(key, probe(value)))
        .catch(() => settle(key, { state: "error" }));
    }

    load("mail", () => api.getSources(), (view) => ({
      state: "ready",
      done: view.sources.length > 0,
    }));
    load("hidden", () => api.getReview(), (outcome) => {
      if (outcome.status === "ready") {
        return {
          state: "ready",
          done: outcome.snapshot.checkpoint !== null,
          pilotDone: outcome.snapshot.pilot !== null,
        };
      }
      if (outcome.code === "pilot_required" || outcome.code === "no_emails") {
        return { state: "ready", done: false, pilotDone: false };
      }
      return { state: "error" };
    });
    load("search", () => api.getIndex(), (snapshot) => ({
      state: "ready",
      done: snapshot.index.exists,
    }));
    load("style", () => api.getAnalysis(), (snapshot) => ({
      state: "ready",
      done: snapshot.hasStats,
    }));
    load("firstEmail", () => api.getDraft(), (snapshot) => ({
      state: "ready",
      done: snapshot.drafts.length > 0,
    }));

    return () => {
      active = false;
    };
  }, [api]);

  const steps = buildRequiredSteps(status);
  const ready = isChecklistReady(status);

  return (
    <div className="get-started" data-testid="get-started-screen">
      <header className="page-header">
        <p className="eyebrow">Get started</p>
        <h1>{ready ? "You're ready" : "Get started"}</h1>
        <p className="page-lede">
          {ready
            ? "Everything is set up. Start with a new email or reply to one."
            : "Follow these five steps once. After that, writing an email is one click."}
        </p>
      </header>

      {ready ? (
        <>
          <div className="get-started-ready-actions" data-testid="get-started-ready-actions">
            <button
              type="button"
              className="primary-button"
              onClick={() => onNavigate("draft")}
            >
              Write an email
            </button>
            <button
              type="button"
              className="secondary-button"
              onClick={() => onNavigate("reply")}
            >
              Reply to an email
            </button>
          </div>
          <DetailsDisclosure
            summary="Setup complete"
            className="get-started-complete"
            testId="get-started-complete"
          >
            <RequiredStepList steps={steps} onNavigate={onNavigate} />
          </DetailsDisclosure>
        </>
      ) : (
        <section className="card get-started-card" aria-labelledby="get-started-steps-title">
          <h2 id="get-started-steps-title">Your setup steps</h2>
          <RequiredStepList steps={steps} onNavigate={onNavigate} />
        </section>
      )}

      <section className="get-started-optional" aria-labelledby="get-started-optional-title">
        <h2 id="get-started-optional-title">Make it better</h2>
        <p className="get-started-optional-lede">
          Optional extras you can set up whenever you like.
        </p>
        <ul className="get-started-optional-list">
          {OPTIONAL_CARDS.map((card) => (
            <li key={card.id} className="card get-started-optional-card">
              <h3>{card.title}</h3>
              <p>{card.description}</p>
              <button
                type="button"
                className="secondary-button"
                onClick={() => onNavigate(card.target)}
              >
                {card.actionLabel}
              </button>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
