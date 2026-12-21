import { BaseFormatter, cleanLabel } from "./utils";

export class MonthlyReport extends BaseFormatter {
  render(title) {
    return `${this.prefix()}:${cleanLabel(title)}`;
  }
}

export function buildReportTitle(raw) {
  return cleanLabel(raw);
}
