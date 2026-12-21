import datetime
from pathlib import Path
from openpyxl import Workbook
from openpyxl.cell.rich_text import CellRichText, TextBlock
from openpyxl.cell.text import InlineFont
from openpyxl.chart import BarChart, LineChart, Reference
from openpyxl.comments import Comment
from openpyxl.formatting.rule import CellIsRule, ColorScaleRule, FormulaRule
from openpyxl.styles import Alignment, Border, Color, Font, PatternFill, Side
from openpyxl.utils import quote_sheetname
from openpyxl.workbook.defined_name import DefinedName
from openpyxl.worksheet.datavalidation import DataValidation
from openpyxl.worksheet.formula import ArrayFormula
from openpyxl.worksheet.table import Table, TableStyleInfo

OUT = Path(__file__).parent / "generated"
OUT.mkdir(parents=True, exist_ok=True)


def make_defined_names():
    wb = Workbook()
    ws = wb.active
    ws.title = "Data"
    ws["A1"] = 10
    ws["A2"] = 20
    ws["B1"] = "=SUM(MyRange)"
    dn = DefinedName("MyRange", attr_text=f"{quote_sheetname('Data')}!$A$1:$A$2")
    wb.defined_names.add(dn)
    wb.save(OUT / "defined_names.xlsx")


def make_table():
    wb = Workbook()
    ws = wb.active
    ws.title = "Sales"
    ws.append(["Item", "Qty", "Amount"])
    ws.append(["Widget", 2, 100])
    ws.append(["Gadget", 3, 150])
    tbl = Table(displayName="SalesTable", ref="A1:C3")
    tbl.tableStyleInfo = TableStyleInfo(name="TableStyleMedium2", showRowStripes=True)
    ws.add_table(tbl)
    wb.save(OUT / "table.xlsx")


def make_conditional_formatting():
    wb = Workbook()
    ws = wb.active
    for i, val in enumerate([10, 50, 90], start=1):
        ws.cell(i, 1, val)
    fill = PatternFill(start_color="00FF00", end_color="00FF00", fill_type="solid")
    ws.conditional_formatting.add("A1:A3", CellIsRule(operator="greaterThan", formula=["40"], fill=fill))
    ws.conditional_formatting.add(
        "A1:A3",
        ColorScaleRule(start_type="min", start_color="FF0000", end_type="max", end_color="00FF00"),
    )
    ws.conditional_formatting.add("A1:A3", FormulaRule(formula=["A1>80"], fill=fill))
    wb.save(OUT / "conditional_formatting.xlsx")


def make_data_validation():
    wb = Workbook()
    ws = wb.active
    dv_list = DataValidation(type="list", formula1='"Open,Closed,Pending"', allow_blank=True)
    dv_num = DataValidation(type="whole", operator="between", formula1="1", formula2="100")
    ws.add_data_validation(dv_list)
    ws.add_data_validation(dv_num)
    dv_list.add("A1:A3")
    dv_num.add("B1:B3")
    ws["A1"] = "Open"
    ws["B1"] = 50
    wb.save(OUT / "data_validation.xlsx")


def make_comments():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Revenue"
    ws["A1"].comment = Comment("Check Q4 accrual", "Auditor")
    wb.save(OUT / "comments.xlsx")


def make_hyperlink():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Docs"
    ws["A1"].hyperlink = "https://example.com/docs"
    wb.save(OUT / "hyperlink.xlsx")


def make_sheet_protection():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Locked"
    ws.protection.sheet = True
    ws.protection.selectLockedCells = True
    wb.save(OUT / "sheet_protection.xlsx")


def make_hidden_rows_cols():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Visible"
    ws["A2"] = "HiddenRow"
    ws["B1"] = "HiddenCol"
    ws.row_dimensions[2].hidden = True
    ws.column_dimensions["B"].hidden = True
    wb.save(OUT / "hidden_rows_cols.xlsx")


def make_print_area_titles():
    wb = Workbook()
    ws = wb.active
    ws.title = "Report"
    ws.append(["Header", "Value"])
    ws.append(["Row1", 100])
    ws.print_area = "A1:B2"
    ws.print_title_rows = "1:1"
    ws.page_setup.orientation = ws.ORIENTATION_LANDSCAPE
    ws.page_setup.paperSize = ws.PAPERSIZE_A4
    ws.sheet_properties.pageSetUpPr.fitToPage = True
    ws.page_setup.fitToWidth = 1
    ws.page_setup.fitToHeight = 0
    wb.save(OUT / "print_area_titles.xlsx")


def make_rich_text():
    wb = Workbook()
    ws = wb.active
    rt = CellRichText(
        TextBlock(InlineFont(b=True), "Bold"),
        " and ",
        TextBlock(InlineFont(i=True), "Italic"),
    )
    ws["A1"] = rt
    wb.save(OUT / "rich_text.xlsx")


def make_theme_color_fonts():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Themed"
    ws["A1"].font = Font(name="Georgia", size=14, bold=True, color=Color(theme=4))
    ws["A1"].fill = PatternFill(fill_type="solid", fgColor=Color(theme=2, tint=0.5))
    thin = Side(style="thin", color="222222")
    ws["A1"].border = Border(left=thin, right=thin, top=thin, bottom=thin)
    ws["A1"].alignment = Alignment(horizontal="center")
    wb.save(OUT / "theme_color_fonts.xlsx")


def make_merge():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Title"
    ws.merge_cells("A1:C1")
    wb.save(OUT / "merge.xlsx")


def make_freeze_pane():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = "Header"
    ws.freeze_panes = "B2"
    wb.save(OUT / "freeze_pane.xlsx")


def make_charts():
    wb = Workbook()
    ws = wb.active
    ws.append(["Month", "Sales", "Cost"])
    ws.append(["Jan", 100, 60])
    ws.append(["Feb", 120, 70])
    bar = BarChart()
    bar.title = "Monthly Sales"
    bar.add_data(Reference(ws, min_col=2, min_row=1, max_row=3), titles_from_data=True)
    bar.set_categories(Reference(ws, min_col=1, min_row=2, max_row=3))
    ws.add_chart(bar, "E2")
    line = LineChart()
    line.title = "Monthly Cost"
    line.add_data(Reference(ws, min_col=3, min_row=1, max_row=3), titles_from_data=True)
    ws.add_chart(line, "E18")
    wb.save(OUT / "charts.xlsx")


def make_hidden_sheet():
    wb = Workbook()
    ws1 = wb.active
    ws1.title = "Main"
    ws1["A1"] = "Visible"
    ws2 = wb.create_sheet("Secret")
    ws2["A1"] = "HiddenData"
    ws2.sheet_state = "hidden"
    wb.save(OUT / "hidden_sheet.xlsx")


def make_array_formula():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = 1
    ws["A2"] = 2
    ws["B1"] = 10
    ws["B2"] = 20
    ws["C1"] = ArrayFormula("C1:C2", "=A1:A2*B1:B2")
    wb.save(OUT / "array_formula.xlsx")


def make_custom_numfmt():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = 12345.67
    ws["A1"].number_format = '#,##0.00_);(#,##0.00)'
    ws["A2"] = 0.125
    ws["A2"].number_format = "0.0%"
    wb.save(OUT / "custom_numfmt.xlsx")


def make_dates():
    wb = Workbook()
    ws = wb.active
    ws["A1"] = datetime.date(2024, 1, 15)
    ws["A1"].number_format = "yyyy-mm-dd"
    ws["A2"] = datetime.date(2025, 12, 31)
    ws["A2"].number_format = "dd/mm/yyyy"
    wb.save(OUT / "dates.xlsx")


if __name__ == "__main__":
    for fn in [
        make_defined_names,
        make_table,
        make_conditional_formatting,
        make_data_validation,
        make_comments,
        make_hyperlink,
        make_sheet_protection,
        make_hidden_rows_cols,
        make_print_area_titles,
        make_rich_text,
        make_theme_color_fonts,
        make_merge,
        make_freeze_pane,
        make_charts,
        make_hidden_sheet,
        make_array_formula,
        make_custom_numfmt,
        make_dates,
    ]:
        fn()
    print(f"Generated 18 fixtures in {OUT}")
