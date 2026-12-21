export interface Serializable {
  toSummary(): string;
}

export class BaseDocument {
  constructor(public docId: string) {}
}
