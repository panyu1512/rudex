import { useState } from "react";
import { useConfig } from "../stores/config";

const NONE: string[] = [];

export function ConfigErrors() {
  // Selectors must return a stable reference: a fresh `[]` per call makes zustand re-render forever.
  const errors = useConfig((s) => s.loaded?.errors) ?? NONE;
  const [dismissed, setDismissed] = useState<string[] | null>(null);
  if (errors.length === 0 || dismissed === errors) return null;

  return (
    <div role="alert" className="config-errors">
      <ul>
        {errors.map((e) => (
          <li key={e}>{e}</li>
        ))}
      </ul>
      <button type="button" aria-label="Dismiss" onClick={() => setDismissed(errors)}>
        ×
      </button>
    </div>
  );
}
