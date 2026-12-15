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
          <p className="eyebrow">Private Zone · unknown names</p>
          <h2 id="review-candidates-title">Unknown-name candidates</h2>
        </div>
        <span className="review-meta" data-testid="candidate-count">
          {candidates.length} {candidates.length === 1 ? "candidate" : "candidates"}
        </span>
      </div>
      <p className="review-private-note">
        Unknown capitalized names are masked by default and listed here for your eyes only. Add a
        name or alias to the private names map and re-run redaction; it clears from this list and
        keeps the same placeholder.
      </p>

      {candidates.length === 0 ? (
        <p className="action-note" data-testid="candidates-empty">
          No unknown-name candidates. Every detected name is in the private map.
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
                Add to names map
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
            Re-run redaction
          </button>
          <p className="action-note">
            {names.length} {names.length === 1 ? "name" : "names"} in the private map · audit{" "}
            <strong data-testid="candidate-audit-hits">
              {auditHits === null ? "not run" : `${auditHits} hits`}
            </strong>
          </p>
        </div>
      </div>
    </section>
  );
}
