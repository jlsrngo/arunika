import { BaseDocument, Serializable } from "./types";

export class LedgerSheet extends BaseDocument implements Serializable {
  constructor(docId: string, public total: number) {
    super(docId);
  }

  toSummary(): string {
    return formatLedgerLabel(this.docId, this.total);
  }
}

export function formatLedgerLabel(docId: string, total: number): string {
  return `${docId}=${total}`;
}
