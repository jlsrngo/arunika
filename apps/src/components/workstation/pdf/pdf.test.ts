import { describe, expect, it } from "vitest";
import { parsePdfFromText, parsePdfMapJson } from "./pdfModel";

describe("pdfModel", () => {
  it("parses arunika-pdf document payload with elements, annotations, and bookmarks", () => {
    const doc = parsePdfMapJson({
      title: "Q4 Board Brief",
      author: "Finance",
      pages: [
        {
          width_pt: 595.28,
          height_pt: 841.89,
          header: "Confidential",
          footer: "Page {page} of {pages}",
          watermark: "DRAFT",
          elements: [
            { kind: "heading", level: 1, text: "Revenue Summary", x_pt: 54, y_pt: 56 },
            { kind: "text", text: "ARR increased 42% YoY.", x_pt: 54, y_pt: 92, font_size_pt: 11 },
            {
              kind: "table",
              x_pt: 54,
              y_pt: 130,
              rows: [
                ["Quarter", "ARR"],
                ["Q4", "$14.2M"],
              ],
              has_header: true,
            },
          ],
          annotations: [{ x_pt: 60, y_pt: 90, text: "Verified", author: "CFO" }],
        },
      ],
      bookmarks: [{ title: "Revenue Summary", page_index: 0, level: 1 }],
    });

    expect(doc.title).toBe("Q4 Board Brief");
    expect(doc.pages).toHaveLength(1);
    expect(doc.pages[0].elements).toHaveLength(3);
    expect(doc.pages[0].annotations[0].author).toBe("CFO");
    expect(doc.bookmarks[0].title).toBe("Revenue Summary");
  });

  it("falls back cleanly to plain text lines", () => {
    const doc = parsePdfFromText("Title Line\nSecond line", "Notes.pdf");
    expect(doc.title).toBe("Notes.pdf");
    expect(doc.pages[0].elements).toHaveLength(2);
    expect(doc.pages[0].elements[0].kind).toBe("heading");
  });
});
