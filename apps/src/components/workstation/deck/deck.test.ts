import { describe, expect, test } from "vitest";
import { parseDeckFromText, parseDeckMapJson } from "./deckModel";

describe("deckModel", () => {
  test("parses arunika-deck JSON slides, elements, notes, and media_base64", () => {
    const doc = parseDeckMapJson(
      {
        title: "Board Deck",
        author: "Finance",
        aspect: "widescreen16x9",
        slides: [
          {
            title: "Q4 Highlights",
            subtitle: "FY26",
            notes: "Emphasize margin.",
            elements: [
              {
                kind: "text_box",
                x_pt: 48,
                y_pt: 120,
                w_pt: 800,
                h_pt: 200,
                bullet: true,
                paragraphs: [[{ text: "ARR +42%", bold: true }]],
              },
              {
                kind: "table",
                x_pt: 48,
                y_pt: 330,
                w_pt: 500,
                h_pt: 120,
                rows: [
                  ["Metric", "Value"],
                  ["NRR", "118%"],
                ],
                has_header: true,
              },
            ],
          },
        ],
        media_base64: { "logo.png": "AAAA" },
      },
      "Fallback"
    );

    expect(doc.title).toBe("Board Deck");
    expect(doc.slides).toHaveLength(1);
    expect(doc.slides[0].notes).toBe("Emphasize margin.");
    expect(doc.slides[0].elements[0]).toMatchObject({ kind: "text_box", bullet: true });
    expect(doc.slides[0].elements[1]).toMatchObject({ kind: "table", hasHeader: true });
    expect(doc.mediaBase64["logo.png"]).toBe("AAAA");
  });

  test("falls back to markdown slide splitting for plain text", () => {
    const doc = parseDeckFromText("# Intro\n- First\n---\n# Summary\n- Done", "Deck");
    expect(doc.slides).toHaveLength(2);
    expect(doc.slides[0].title).toBe("Intro");
    expect(doc.slides[1].title).toBe("Summary");
  });
});
