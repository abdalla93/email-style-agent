import { useEffect, useState } from "react";

import type { ReviewEmail, ReviewFields } from "./types";

const FIELD_LABELS: Array<{ key: keyof ReviewFields; label: string }> = [
  { key: "subject", label: "Subject" },
  { key: "greeting", label: "Greeting" },
  { key: "body", label: "Body" },
  { key: "signoff", label: "Sign-off" },
  { key: "incomingText", label: "Incoming text" },
];

function FieldColumn({
  title,
  variant,
  fields,
  testId,
}: {
  title: string;
  variant: "raw" | "redacted";
  fields: ReviewFields;
  testId: string;
}) {
  return (
    <div className={`review-column review-column-${variant}`} data-testid={testId}>
      <h3>{title}</h3>
      {FIELD_LABELS.map(({ key, label }) =>
        fields[key] ? (
          <div className="review-field" key={key}>
            <span className="field-label">{label}</span>
            <pre dir="auto" data-testid={`${testId}-${key}`}>
              {fields[key]}
            </pre>
          </div>
        ) : null,
      )}
    </div>
  );
}

export interface SideBySideReviewProps {
  emails: ReviewEmail[];
}

export default function SideBySideReview({ emails }: SideBySideReviewProps) {
  const [selectedIndex, setSelectedIndex] = useState(0);

  useEffect(() => {
    if (selectedIndex >= emails.length) {
      setSelectedIndex(0);
    }
  }, [emails.length, selectedIndex]);

  const selected = emails[selectedIndex] ?? null;

  return (
    <section className="card review-section" aria-labelledby="review-side-title" data-testid="side-by-side">
      <div className="review-section-head">
        <div>
          <p className="eyebrow">Private Zone · in-app only</p>
          <h2 id="review-side-title">Raw vs redacted review</h2>
        </div>
        <span className="review-meta" data-testid="review-email-count">
          {emails.length} {emails.length === 1 ? "email" : "emails"}
        </span>
      </div>
      <p className="review-private-note" data-testid="review-private-note">
        Raw mail is read from the Private Zone only to display it to you here. It is never written
        to the Safe Zone, logged, or included in any Composer prompt.
      </p>

      {emails.length === 0 ? (
        <p className="action-note" data-testid="side-by-side-empty">
          No parsed emails yet. Run a pilot batch to review raw vs redacted text.
        </p>
      ) : (
        <>
          <div className="review-email-list" role="list" aria-label="Emails to review" data-testid="review-email-list">
            {emails.map((email, index) => (
              <button
                key={email.id}
                type="button"
                role="listitem"
                className={`review-email-chip${index === selectedIndex ? " review-email-chip-active" : ""}`}
                aria-pressed={index === selectedIndex}
                onClick={() => setSelectedIndex(index)}
                data-testid={`review-email-${index}`}
              >
                <span className="review-email-id">{email.id}</span>
                <span className="review-email-lang">{email.language}</span>
                {email.isHoldout ? <span className="badge">Holdout</span> : null}
              </button>
            ))}
          </div>

          {selected ? (
            <article className="review-email-detail" data-testid="review-email-detail" data-id={selected.id}>
              <div className="review-email-detail-head">
                <span className="review-email-id">{selected.id}</span>
                <span className="review-email-lang">{selected.language}</span>
                {selected.date ? <span className="review-meta">{selected.date.slice(0, 10)}</span> : null}
                {selected.isHoldout ? <span className="badge">Holdout thread</span> : null}
              </div>
              <div className="review-columns">
                <FieldColumn
                  title="Raw (Private Zone)"
                  variant="raw"
                  fields={selected.raw}
                  testId="raw-panel"
                />
                <FieldColumn
                  title="Redacted (Safe Zone)"
                  variant="redacted"
                  fields={selected.redacted}
                  testId="redacted-panel"
                />
              </div>
            </article>
          ) : null}
        </>
      )}
    </section>
  );
}
