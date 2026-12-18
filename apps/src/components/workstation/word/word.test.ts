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

  test("parses full arunika-word JSON with TOC, image, watermark, and revisions", () => {
    const doc = parseWordMapJson(
      {
        title: "Full Doc",
        blocks: [
          { kind: "toc", title: "Contents" },
          {
            kind: "para",
            props: { style_id: "Normal", align: "left" },
            runs: [
              {
                text: "Added",
                props: {},
                revision: { kind: "insert", author: "Reviewer", date: "2026-01-01" },
              },
            ],
          },
          { kind: "image", media_id: "logo.png", width_pt: 72, height_pt: 72, alt: "Logo" },
        ],
        section: { watermark: "DRAFT" },
        media_base64: { "logo.png": "AAAA" },
      },
      "Fallback"
    );
    expect(doc.watermark).toBe("DRAFT");
    expect(doc.mediaBase64?.["logo.png"]).toBe("AAAA");
    expect(doc.blocks[0]).toMatchObject({ kind: "toc", title: "Contents" });
    expect(doc.blocks[2]).toMatchObject({ kind: "image", mediaId: "logo.png" });
  });

  test("parses table cell span, v_merge, shading, and paragraph styling", () => {
    const doc = parseWordMapJson(
      {
        title: "Styled",
        blocks: [
          {
            kind: "para",
            props: {
              style_id: "Normal",
              align: "center",
              shading: "#F1F5F9",
              border_bottom: true,
              indent_left_pt: 18,
            },
            runs: [{ text: "Notice", props: {} }],
          },
          {
            kind: "table",
            rows: [
              {
                is_header: true,
                cells: [
                  { blocks: [{ runs: [{ text: "Merged" }] }], span: 2, shading: "#1E293B" },
                ],
              },
              {
                is_header: false,
                cells: [
                  { blocks: [{ runs: [{ text: "North" }] }], span: 1, v_merge: "restart" },
                  { blocks: [{ runs: [{ text: "100" }] }], span: 1 },
                ],
              },
            ],
          },
        ],
      },
      "Styled"
    );
    expect(doc.blocks[0]).toMatchObject({
      kind: "paragraph",
      shading: "#F1F5F9",
      borderBottom: true,
      indentLeftPt: 18,
    });
    expect(doc.blocks[1]).toMatchObject({
      kind: "table",
      hasHeader: true,
    });
    if (doc.blocks[1].kind === "table") {
      expect(doc.blocks[1].cellGrid?.[0]?.[0]).toMatchObject({ span: 2, shading: "#1E293B" });
      expect(doc.blocks[1].cellGrid?.[1]?.[0]).toMatchObject({ vMerge: "restart" });
    }
  });

  test("parses Equation, ContentControl, Shape, Bibliography, SectionBreak, Field, Chart, and SmartArt", () => {
    const doc = parseWordMapJson(
      {
        title: "Rich Blocks",
        blocks: [
          { kind: "equation", latex: "E = mc^2" },
          {
            kind: "content_control",
            tag: "approved",
            alias: "Approval",
            control_kind: "check_box",
            checked: true,
          },
          {
            kind: "shape",
            shape_kind: "round_rect",
            text: "Summary Callout",
            width_pt: 220,
            height_pt: 48,
            fill_color: "#FEF3C7",
            border_color: "#D97706",
          },
          { kind: "bibliography", title: "References", style: "IEEE" },
          { kind: "section_break", break_type: "continuous", columns: 2 },
          { kind: "field", field_kind: "ref", target: "fig-1", label: "Figure 1" },
          {
            kind: "chart",
            title: "Sales",
            chart_kind: "line",
            categories: ["Q1", "Q2"],
            series: [{ name: "Actual", values: [12, 18] }],
          },
          { kind: "smart_art", layout: "process", items: ["Draft", "Review", "Sign"] },
        ],
        citations: [
          {
            id: "c1",
            author: "Arunika Team",
            title: "Pure Rust Engines",
            year: "2026",
            publisher: "Arunika Press",
          },
        ],
        endnotes: [{ id: 1, text: "Primary audit note." }],
      },
      "Rich"
    );
    expect(doc.blocks.length).toBe(8);
    expect(doc.blocks[0]).toMatchObject({ kind: "equation", latex: "E = mc^2" });
    expect(doc.blocks[1]).toMatchObject({ kind: "content_control", checked: true });
    expect(doc.blocks[2]).toMatchObject({ kind: "shape", shapeKind: "round_rect" });
    expect(doc.blocks[3]).toMatchObject({ kind: "bibliography", style: "IEEE" });
    expect(doc.blocks[4]).toMatchObject({ kind: "section_break", columns: 2 });
    expect(doc.blocks[5]).toMatchObject({ kind: "field", label: "Figure 1" });
    expect(doc.blocks[6]).toMatchObject({ kind: "chart", chartKind: "line" });
    expect(doc.blocks[7]).toMatchObject({ kind: "smart_art", layout: "process" });
    expect(doc.citations.length).toBe(1);
    expect(doc.endnotes.length).toBe(1);
  });
});
