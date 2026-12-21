import sys
import zipfile
from pathlib import Path
from openpyxl import load_workbook


def inspect_pair(orig_path: Path, rt_path: Path):
    name = orig_path.stem
    orig = load_workbook(orig_path, data_only=False)
    rt = load_workbook(rt_path, data_only=False)
    ows = orig.active
    rws = rt.active

    if name == "defined_names":
        o_cnt = len(orig.defined_names)
        r_cnt = len(rt.defined_names)
        return ("Terjaga" if o_cnt == r_cnt and o_cnt > 0 else "Hilang", f"orig={o_cnt}, rt={r_cnt}")
    if name == "table":
        o_cnt = len(ows.tables)
        r_cnt = len(rws.tables)
        return ("Terjaga" if o_cnt == r_cnt and o_cnt > 0 else "Hilang", f"orig={o_cnt}, rt={r_cnt}")
    if name == "conditional_formatting":
        o_cnt = len(list(ows.conditional_formatting))
        r_cnt = len(list(rws.conditional_formatting))
        return ("Terjaga" if o_cnt == r_cnt and o_cnt > 0 else "Hilang", f"orig_cf={o_cnt}, rt_cf={r_cnt}")
    if name == "data_validation":
        o_cnt = len(ows.data_validations.dataValidation)
        r_cnt = len(rws.data_validations.dataValidation)
        return ("Terjaga" if o_cnt == r_cnt and o_cnt > 0 else "Hilang", f"orig_dv={o_cnt}, rt_dv={r_cnt}")
    if name == "comments":
        o_c = ows["A1"].comment is not None
        r_c = rws["A1"].comment is not None
        return ("Terjaga" if o_c and r_c else "Hilang", f"orig={o_c}, rt={r_c}")
    if name == "hyperlink":
        o_h = ows["A1"].hyperlink.target if ows["A1"].hyperlink else None
        r_h = rws["A1"].hyperlink.target if rws["A1"].hyperlink else None
        return ("Terjaga" if o_h and o_h == r_h else "Hilang", f"orig={o_h}, rt={r_h}")
    if name == "sheet_protection":
        o_p = bool(ows.protection.sheet)
        r_p = bool(rws.protection.sheet)
        return ("Terjaga" if o_p and r_p else "Hilang", f"orig={o_p}, rt={r_p}")
    if name == "hidden_rows_cols":
        o_r = bool(ows.row_dimensions[2].hidden)
        r_r = bool(rws.row_dimensions[2].hidden)
        o_c = bool(ows.column_dimensions["B"].hidden)
        r_c = bool(rws.column_dimensions["B"].hidden)
        if o_r == r_r and o_c == r_c:
            return ("Terjaga", f"row2={r_r}, colB={r_c}")
        if r_r or r_c:
            return ("Berubah", f"row2={o_r}->{r_r}, colB={o_c}->{r_c}")
        return ("Hilang", f"row2={o_r}->{r_r}, colB={o_c}->{r_c}")
    if name == "print_area_titles":
        o_pa, r_pa = bool(ows.print_area), bool(rws.print_area)
        o_pt, r_pt = bool(ows.print_title_rows), bool(rws.print_title_rows)
        o_or, r_or = ows.page_setup.orientation, rws.page_setup.orientation
        if o_pa == r_pa and o_pt == r_pt and o_or == r_or:
            return ("Terjaga", f"area={r_pa}, titles={r_pt}, orient={r_or}")
        if r_pa or r_pt or r_or == o_or:
            return ("Berubah", f"area={o_pa}->{r_pa}, titles={o_pt}->{r_pt}, orient={o_or}->{r_or}")
        return ("Hilang", f"area={o_pa}->{r_pa}, titles={o_pt}->{r_pt}, orient={o_or}->{r_or}")
    if name == "rich_text":
        with zipfile.ZipFile(orig_path) as oz, zipfile.ZipFile(rt_path) as rz:
            o_rich = any(
                b"<rPr>" in oz.read(fn)
                for fn in oz.namelist()
                if fn == "xl/sharedStrings.xml" or fn.startswith("xl/worksheets/sheet")
            )
            r_txt = rws["A1"].value
            r_rich = any(
                b"<rPr>" in rz.read(fn)
                for fn in rz.namelist()
                if fn == "xl/sharedStrings.xml" or fn.startswith("xl/worksheets/sheet")
            )
        if o_rich and r_rich and r_txt == "Bold and Italic":
            return ("Terjaga", f"rich preserved: {r_txt!r}")
        if r_txt == "Bold and Italic":
            return ("Berubah", "teks terjaga tapi format rich-text (<rPr>) diratakan")
        return ("Hilang", f"val={r_txt!r}")
    if name == "theme_color_fonts":
        of = ows["A1"].font
        rf = rws["A1"].font
        ob = bool(ows["A1"].border and ows["A1"].border.left and ows["A1"].border.left.style)
        rb = bool(rws["A1"].border and rws["A1"].border.left and rws["A1"].border.left.style)
        o_theme = of.color is not None and of.color.type == "theme"
        r_theme = rf.color is not None and rf.color.type == "theme"
        o_ft = ows["A1"].fill.fgColor if (ows["A1"].fill and ows["A1"].fill.fgColor) else None
        r_ft = rws["A1"].fill.fgColor if (rws["A1"].fill and rws["A1"].fill.fgColor) else None
        fill_ok = (
            o_ft is not None
            and r_ft is not None
            and o_ft.type == r_ft.type == "theme"
            and o_ft.theme == r_ft.theme
            and abs((o_ft.tint or 0.0) - (r_ft.tint or 0.0)) < 1e-6
        )
        same_font = of.name == rf.name and of.size == rf.size
        if same_font and o_theme and r_theme and of.color.theme == rf.color.theme and fill_ok and ob == rb:
            return (
                "Terjaga",
                f"font={rf.name}/{rf.size}, theme={rf.color.theme}, fill_theme={r_ft.theme}/tint={r_ft.tint}, border={rb}",
            )
        return (
            "Berubah",
            f"font={of.name}/{of.size}->{rf.name}/{rf.size}, theme={o_theme}->{r_theme}, fill_ok={fill_ok}, bold={rf.bold}, border={ob}->{rb}",
        )
    if name == "merge":
        o_m = {str(x) for x in ows.merged_cells.ranges}
        r_m = {str(x) for x in rws.merged_cells.ranges}
        return ("Terjaga" if o_m == r_m and o_m else "Hilang", f"orig={o_m}, rt={r_m}")
    if name == "freeze_pane":
        return (
            "Terjaga" if ows.freeze_panes == rws.freeze_panes else "Hilang",
            f"orig={ows.freeze_panes}, rt={rws.freeze_panes}",
        )
    if name == "charts":
        o_cnt = len(ows._charts)
        r_cnt = len(rws._charts)
        return ("Terjaga" if o_cnt == r_cnt and o_cnt > 0 else "Hilang", f"orig={o_cnt}, rt={r_cnt}")
    if name == "hidden_sheet":
        o_s = orig["Secret"].sheet_state
        r_s = rt["Secret"].sheet_state if "Secret" in rt.sheetnames else "missing"
        if o_s == r_s:
            return ("Terjaga", f"state={r_s}")
        if r_s != "missing":
            return ("Berubah", f"state={o_s}->{r_s}")
        return ("Hilang", "sheet missing")
    if name == "array_formula":
        o_v = type(ows["C1"].value).__name__
        r_v = repr(rws["C1"].value)
        with zipfile.ZipFile(rt_path) as rz:
            sxml = rz.read("xl/worksheets/sheet1.xml").decode("utf-8", "ignore")
            has_arr = 't="array"' in sxml
        if has_arr:
            return ("Terjaga", f"array formula kept")
        return ("Berubah", f"orig={o_v}, rt={r_v}")
    if name == "custom_numfmt":
        o1, r1 = ows["A1"].number_format, rws["A1"].number_format
        o2, r2 = ows["A2"].number_format, rws["A2"].number_format
        return (
            "Terjaga" if o1 == r1 and o2 == r2 else "Berubah",
            f"A1={o1!r}->{r1!r}, A2={o2!r}->{r2!r}",
        )
    if name == "dates":
        o1, r1 = ows["A1"].value, rws["A1"].value
        o1f, r1f = ows["A1"].number_format, rws["A1"].number_format
        o2f, r2f = ows["A2"].number_format, rws["A2"].number_format
        ok = str(o1)[:10] == str(r1)[:10] and o1f == r1f and o2f == r2f
        return ("Terjaga" if ok else "Berubah", f"A1={r1!r} ({r1f}), A2fmt={o2f}->{r2f}")
    return ("Hilang", "unknown fixture")


def main():
    orig_dir = Path(sys.argv[1])
    rt_dir = Path(sys.argv[2])
    print("| Fixture | Status | Detail |")
    print("| --- | --- | --- |")
    for orig_file in sorted(orig_dir.glob("*.xlsx")):
        rt_file = rt_dir / orig_file.name
        if not rt_file.exists():
            print(f"| {orig_file.stem} | Hilang | roundtrip file missing |")
            continue
        status, detail = inspect_pair(orig_file, rt_file)
        print(f"| {orig_file.stem} | {status} | {detail} |")


if __name__ == "__main__":
    main()
