import { useState } from "react";

export interface CandidateReviewProps {
  candidates: string[];
  names: string[];
  auditHits: number | null;
  busy: boolean;
  onAddName: (name: string) => Promise<void>;
  onRerun: () => Promise<void>;
}

export default function CandidateReview({
  candidates,
  names,
  auditHits,
  busy,
  onAddName,
  onRerun,
}: CandidateReviewProps) {
  const [draftName, setDraftName] = useState("");

  async function handleAddDraft() {
    const trimmed = draftName.trim();
    if (!trimmed) {
      return;
    }
    await onAddName(trimmed);
    setDraftName("");
  }

  return (
    <section className="card review-section" aria-labelledby="review-candidates-title" data-testid="candidate-review">
      <div className="review-section-head">
        <div>
          <p className="eyebrow">Stays on this PC</p>
          <h2 id="review-candidates-title">Names to check</h2>
        </div>
        <span className="review-meta" data-testid="candidate-count">
          {candidates.length} {candidates.length === 1 ? "name" : "names"} to check
        </span>
      </div>
      <p className="review-private-note">
        Names that look like people but are not in your list yet are hidden by default and shown
        here for your eyes only. Add a name or alias and re-run hiding; it clears from this list
        and keeps the same hidden detail.
      </p>

      {candidates.length === 0 ? (
        <p className="action-note" data-testid="candidates-empty">
          No names to check. Every name found is already hidden.
        </p>
      ) : (
        <ul className="candidate-list" data-testid="candidate-list">
          {candidates.map((candidate, index) => (
            <li key={candidate} className="candidate-row" data-testid={`candidate-${index}`}>
              <span dir="auto" className="candidate-name">
                {candidate}
              </span>
              <button
                type="button"
                className="secondary-button"
                onClick={() => void onAddName(candidate)}
                disabled={busy}
                data-testid={`candidate-add-${index}`}
              >
                Add to names list
              </button>
            </li>
          ))}
        </ul>
      )}

      <div className="candidate-controls">
        <div className="review-form-row">
          <label className="field-label" htmlFor="candidate-name-input">
            Add a name or alias
          </label>
          <div className="review-input-row">
            <input
              id="candidate-name-input"
              type="text"
              dir="auto"
              value={draftName}
              onChange={(event) => setDraftName(event.target.value)}
              placeholder="Name or alias"
              disabled={busy}
              data-testid="name-input"
            />
            <button
              type="button"
              className="primary-button"
              onClick={() => void handleAddDraft()}
              disabled={busy || draftName.trim().length === 0}
              data-testid="add-name-button"
            >
              {busy ? "Working…" : "Add name and re-run"}
            </button>
          </div>
        </div>
        <div className="review-form-row">
          <button
            type="button"
            className="secondary-button"
            onClick={() => void onRerun()}
            disabled={busy}
            data-testid="rerun-redaction-button"
          >
            Re-run hiding
          </button>
          <p className="action-note">
            {names.length} {names.length === 1 ? "name" : "names"} hidden · privacy check{" "}
            <strong data-testid="candidate-audit-hits">
              {auditHits === null
                ? "not run"
                : auditHits === 0
                  ? "clean"
                  : `${auditHits} ${auditHits === 1 ? "match" : "matches"}`}
            </strong>
          </p>
        </div>
      </div>
    </section>
  );
}
