import { describe, expect, test } from "vitest";
import { computeWordStats, parseWordFromText, parseWordMapJson } from "./wordModel";

describe("wordModel viewer parser", () => {
  test("parses Markdown headings, lists, and tables", () => {
    const md = [
      "# Executive Memo",
      "",
      "- Revenue up 24%",
      "- Margin stable",
      "",
      "| Branch | Total |",
      "| --- | --- |",
      "| Jakarta | 250000 |",
    ].join("\n");

    const doc = parseWordFromText(md, "Memo");
    expect(doc.blocks.length).toBe(4);
    expect(doc.blocks[0]).toMatchObject({ kind: "heading", level: 1, text: "Executive Memo" });
    expect(doc.blocks[1]).toMatchObject({ kind: "paragraph", listKind: "bullet" });
    expect(doc.blocks[3]).toMatchObject({ kind: "table", hasHeader: true });
    expect(doc.wordCount).toBeGreaterThan(8);
  });

  test("parses arunika-docs word map JSON", () => {
    const doc = parseWordMapJson(
      {
        paragraphs: [{ index: 1, text: "First paragraph here." }],
        tables: [{ index: 1, rows: [["A", "B"], ["1", "2"]] }],
      },
      "Imported.docx"
    );
    expect(doc.title).toBe("Imported.docx");
    expect(doc.blocks.length).toBe(2);
    expect(doc.blocks[0]).toMatchObject({ kind: "paragraph", text: "First paragraph here." });
    expect(doc.blocks[1]).toMatchObject({ kind: "table" });
    expect(computeWordStats(doc.blocks).wordCount).toBe(7);
  });
});
