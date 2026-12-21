export class BaseFormatter {
  prefix() {
    return "RPT";
  }
}

export function cleanLabel(text) {
  return String(text).trim();
}
