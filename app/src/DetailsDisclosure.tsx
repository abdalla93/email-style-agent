import type { ReactNode } from "react";

import "./details.css";

export interface DetailsDisclosureProps {
  /** Visible toggle text, e.g. "Show details" or "Technical details". */
  summary: string;
  children: ReactNode;
  className?: string;
  testId?: string;
}

/** Consistent, accessible disclosure for technical detail on main screens. */
export function DetailsDisclosure({
  summary,
  children,
  className,
  testId,
}: DetailsDisclosureProps) {
  return (
    <details
      className={`details-disclosure${className ? ` ${className}` : ""}`}
      data-testid={testId}
    >
      <summary className="details-disclosure-summary">{summary}</summary>
      <div className="details-disclosure-body">{children}</div>
    </details>
  );
}

export default DetailsDisclosure;
