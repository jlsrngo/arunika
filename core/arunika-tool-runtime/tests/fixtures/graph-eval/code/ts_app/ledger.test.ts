import { LedgerSheet, formatLedgerLabel } from "./ledger";

export function verifyLedgerSheet(): boolean {
  const sheet = new LedgerSheet("LDG-1", 2500);
  return sheet.toSummary() === formatLedgerLabel("LDG-1", 2500);
}
