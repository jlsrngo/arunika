use crate::addr::{CellRef, RangeRef};
use crate::model::GridModel;
use crate::value::{normalize_15_sig_digits, GridValue};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    QuotedIdent(String),
    Bang,
    LParen,
    RParen,
    Comma,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

fn tokenize(input: &str) -> Result<Vec<Tok>, String> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            ',' | ';' => {
                out.push(Tok::Comma);
                i += 1;
            }
            ':' => {
                out.push(Tok::Colon);
                i += 1;
            }
            '!' => {
                out.push(Tok::Bang);
                i += 1;
            }
            '\'' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'\'' {
                    i += 1;
                }
                let s = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                out.push(Tok::QuotedIdent(s.to_string()));
                if i < bytes.len() {
                    i += 1;
                }
            }
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '%' => {
                out.push(Tok::Percent);
                i += 1;
            }
            '=' => {
                out.push(Tok::Eq);
                i += 1;
            }
            '<' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'>' {
                    out.push(Tok::Ne);
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::Le);
                    i += 2;
                } else {
                    out.push(Tok::Lt);
                    i += 1;
                }
            }
            '>' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::Ge);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            '"' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                let s = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                out.push(Tok::Str(s.to_string()));
                if i < bytes.len() {
                    i += 1;
                }
            }
            c if c.is_ascii_digit() || c == '.' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_digit() || bytes[i] == b'.')
                {
                    i += 1;
                }
                let s = std::str::from_utf8(&bytes[start..i]).unwrap_or("0");
                let n = s.parse::<f64>().map_err(|_| format!("#VALUE! ({s})"))?;
                out.push(Tok::Num(n));
            }
            c if c.is_ascii_alphabetic() || c == '$' || c == '_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$' || bytes[i] == b'_')
                {
                    i += 1;
                }
                let s = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                if s.eq_ignore_ascii_case("TRUE") {
                    out.push(Tok::Bool(true));
                } else if s.eq_ignore_ascii_case("FALSE") {
                    out.push(Tok::Bool(false));
                } else {
                    out.push(Tok::Ident(s.to_string()));
                }
            }
            other => return Err(format!("#VALUE! unexpected `{other}`")),
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum ArgVal {
    Scalar(GridValue),
    Range {
        vals: Vec<GridValue>,
        rows: usize,
        cols: usize,
        meta: Vec<(bool, bool)>,
    },
}

fn formula_calls_subtotal(expr: &str) -> bool {
    let Ok(toks) = tokenize(expr) else {
        return false;
    };
    for pair in toks.windows(2) {
        if let (Tok::Ident(name), Tok::LParen) = (&pair[0], &pair[1]) {
            if name.eq_ignore_ascii_case("SUBTOTAL") {
                return true;
            }
        }
    }
    false
}

impl ArgVal {
    fn into_scalar(self) -> GridValue {
        match self {
            ArgVal::Scalar(v) => v,
            ArgVal::Range { mut vals, .. } => vals.drain(..).next().unwrap_or(GridValue::Empty),
        }
    }

    fn as_number(&self) -> f64 {
        match self {
            ArgVal::Scalar(v) => to_num(v),
            ArgVal::Range { vals, .. } => vals.first().map(to_num).unwrap_or(0.0),
        }
    }

    fn dims(&self) -> (usize, usize) {
        match self {
            ArgVal::Scalar(_) => (1, 1),
            ArgVal::Range { rows, cols, .. } => (*rows, *cols),
        }
    }

    fn flat_vals(&self) -> Vec<GridValue> {
        match self {
            ArgVal::Scalar(v) => vec![v.clone()],
            ArgVal::Range { vals, .. } => vals.clone(),
        }
    }
}

fn neumaier_sum(nums: &[f64]) -> f64 {
    let mut sum = 0.0;
    let mut c = 0.0;
    for &x in nums {
        let t = sum + x;
        if sum.abs() >= x.abs() {
            c += (sum - t) + x;
        } else {
            c += (x - t) + sum;
        }
        sum = t;
    }
    sum + c
}

fn excel_num_cmp(a: f64, b: f64) -> std::cmp::Ordering {
    let na = normalize_15_sig_digits(a);
    let nb = normalize_15_sig_digits(b);
    na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
}

fn values_equal(a: &GridValue, b: &GridValue) -> bool {
    match (a, b) {
        (GridValue::Empty, GridValue::Empty) => true,
        (GridValue::Number(na), GridValue::Number(nb)) => {
            normalize_15_sig_digits(*na) == normalize_15_sig_digits(*nb)
        }
        (GridValue::Bool(ba), GridValue::Bool(bb)) => ba == bb,
        _ => a
            .as_display_string()
            .eq_ignore_ascii_case(&b.as_display_string()),
    }
}

fn wildcard_match(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.chars().flat_map(|c| c.to_lowercase()).collect();
    let mut p_tokens: Vec<(bool, char)> = Vec::new();
    let mut chars = pattern.chars();
    while let Some(ch) = chars.next() {
        if ch == '~' {
            if let Some(esc) = chars.next() {
                for lc in esc.to_lowercase() {
                    p_tokens.push((false, lc));
                }
            } else {
                p_tokens.push((false, '~'));
            }
        } else if ch == '*' || ch == '?' {
            p_tokens.push((true, ch));
        } else {
            for lc in ch.to_lowercase() {
                p_tokens.push((false, lc));
            }
        }
    }
    let m = t.len();
    let n = p_tokens.len();
    let mut dp = vec![vec![false; n + 1]; m + 1];
    dp[0][0] = true;
    for j in 1..=n {
        if p_tokens[j - 1] == (true, '*') {
            dp[0][j] = dp[0][j - 1];
        }
    }
    for i in 1..=m {
        for j in 1..=n {
            let (wild, pc) = p_tokens[j - 1];
            if wild && pc == '*' {
                dp[i][j] = dp[i][j - 1] || dp[i - 1][j];
            } else if (wild && pc == '?') || (!wild && t[i - 1] == pc) {
                dp[i][j] = dp[i - 1][j - 1];
            }
        }
    }
    dp[m][n]
}

enum CompiledCriteria {
    NumGe(f64),
    NumLe(f64),
    NumGt(f64),
    NumLt(f64),
    NumEq(f64),
    NumNever,
    NotEmpty,
    NotPattern(String, bool, Option<f64>),
    Pattern(String, bool, Option<f64>),
    EmptyOrZero,
    Exact(GridValue),
}

impl CompiledCriteria {
    fn compile(criteria: &GridValue) -> Self {
        if let GridValue::Text(crit) = criteria {
            let s = crit.as_ref();
            if let Some(rest) = s.strip_prefix(">=") {
                return rest.trim().parse::<f64>().map_or(Self::NumNever, Self::NumGe);
            }
            if let Some(rest) = s.strip_prefix("<=") {
                return rest.trim().parse::<f64>().map_or(Self::NumNever, Self::NumLe);
            }
            if let Some(rest) = s.strip_prefix("<>") {
                if rest.trim().is_empty() {
                    return Self::NotEmpty;
                }
                let has_wc = rest.contains('*') || rest.contains('?');
                let num = if has_wc { None } else { rest.trim().parse::<f64>().ok() };
                return Self::NotPattern(rest.to_lowercase(), has_wc, num);
            }
            if let Some(rest) = s.strip_prefix('>') {
                return rest.trim().parse::<f64>().map_or(Self::NumNever, Self::NumGt);
            }
            if let Some(rest) = s.strip_prefix('<') {
                return rest.trim().parse::<f64>().map_or(Self::NumNever, Self::NumLt);
            }
            let pat = s.strip_prefix('=').unwrap_or(s);
            let has_wc = pat.contains('*') || pat.contains('?');
            let num = if has_wc { None } else { pat.trim().parse::<f64>().ok() };
            return Self::Pattern(pat.to_lowercase(), has_wc, num);
        }
        if criteria.is_empty() {
            return Self::EmptyOrZero;
        }
        if let GridValue::Number(n) = criteria {
            return Self::NumEq(*n);
        }
        Self::Exact(criteria.clone())
    }

    #[inline]
    fn matches_pattern(val: &GridValue, pat_lower: &str, has_wc: bool, num: Option<f64>) -> bool {
        if let Some(target_num) = num {
            return match val {
                GridValue::Number(n) => (*n - target_num).abs() < 1e-12,
                GridValue::Text(t) => {
                    t.trim().parse::<f64>().is_ok_and(|n| (n - target_num).abs() < 1e-12)
                }
                GridValue::Empty => false,
                GridValue::Bool(_) => false,
            };
        }
        if has_wc {
            return match val {
                GridValue::Empty => wildcard_match("", pat_lower),
                GridValue::Text(t) => wildcard_match(&t.to_lowercase(), pat_lower),
                GridValue::Number(n) => wildcard_match(&n.to_string().to_lowercase(), pat_lower),
                GridValue::Bool(b) => wildcard_match(if *b { "true" } else { "false" }, pat_lower),
            };
        }
        match val {
            GridValue::Empty => pat_lower.is_empty(),
            GridValue::Text(t) => t.to_lowercase() == pat_lower,
            GridValue::Number(n) => n.to_string().to_lowercase() == pat_lower,
            GridValue::Bool(b) => {
                (if *b { "true" } else { "false" }) == pat_lower
            }
        }
    }

    #[inline]
    fn matches(&self, val: &GridValue) -> bool {
        match self {
            Self::NumGe(target) => match val {
                GridValue::Number(n) => *n >= *target,
                GridValue::Text(t) => t.trim().parse::<f64>().is_ok_and(|n| n >= *target),
                _ => false,
            },
            Self::NumLe(target) => match val {
                GridValue::Number(n) => *n <= *target,
                GridValue::Text(t) => t.trim().parse::<f64>().is_ok_and(|n| n <= *target),
                _ => false,
            },
            Self::NumGt(target) => match val {
                GridValue::Number(n) => *n > *target,
                GridValue::Text(t) => t.trim().parse::<f64>().is_ok_and(|n| n > *target),
                _ => false,
            },
            Self::NumLt(target) => match val {
                GridValue::Number(n) => *n < *target,
                GridValue::Text(t) => t.trim().parse::<f64>().is_ok_and(|n| n < *target),
                _ => false,
            },
            Self::NumEq(target) => match val {
                GridValue::Number(n) => (*n - *target).abs() < 1e-12,
                GridValue::Text(t) => t.trim().parse::<f64>().is_ok_and(|n| (n - *target).abs() < 1e-12),
                _ => false,
            },
            Self::NumNever => false,
            Self::NotEmpty => !val.is_empty(),
            Self::NotPattern(pat, has_wc, num) => !Self::matches_pattern(val, pat, *has_wc, *num),
            Self::Pattern(pat, has_wc, num) => Self::matches_pattern(val, pat, *has_wc, *num),
            Self::EmptyOrZero => {
                matches!(val, GridValue::Empty)
                    || matches!(val, GridValue::Number(n) if *n == 0.0)
            }
            Self::Exact(target) => values_equal(val, target),
        }
    }
}

#[allow(dead_code)]
fn matches_criteria(val: &GridValue, criteria: &GridValue) -> bool {
    CompiledCriteria::compile(criteria).matches(val)
}

fn collect_multi_criteria_indices(
    target_range: Option<&ArgVal>,
    pairs: &[ArgVal],
) -> Result<Vec<usize>, String> {
    if pairs.len() < 2 || !pairs.len().is_multiple_of(2) {
        return Err("#VALUE!".to_string());
    }
    let expected_dims = target_range
        .map(ArgVal::dims)
        .unwrap_or_else(|| pairs[0].dims());
    let mut flat_ranges = Vec::with_capacity(pairs.len() / 2);
    let mut crits = Vec::with_capacity(pairs.len() / 2);
    let mut i = 0;
    while i + 1 < pairs.len() {
        let r = &pairs[i];
        if r.dims() != expected_dims {
            return Err("#VALUE!".to_string());
        }
        flat_ranges.push(r.flat_vals());
        let crit_val = pairs[i + 1].clone().into_scalar();
        crits.push(CompiledCriteria::compile(&crit_val));
        i += 2;
    }
    let len = expected_dims.0 * expected_dims.1;
    let mut out = Vec::new();
    for idx in 0..len {
        let ok = flat_ranges
            .iter()
            .zip(crits.iter())
            .all(|(vals, crit)| crit.matches(&vals[idx]));
        if ok {
            out.push(idx);
        }
    }
    Ok(out)
}

fn to_num(v: &GridValue) -> f64 {
    match v {
        GridValue::Empty => 0.0,
        GridValue::Number(n) => *n,
        GridValue::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        GridValue::Text(s) => s.trim().parse::<f64>().unwrap_or(0.0),
    }
}

fn to_num_strict(v: &GridValue) -> Result<f64, String> {
    match v {
        GridValue::Empty => Ok(0.0),
        GridValue::Number(n) => Ok(*n),
        GridValue::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        GridValue::Text(s) => {
            let t = s.trim();
            if t.starts_with('#') {
                return Err(t.to_string());
            }
            if t.is_empty() {
                return Ok(0.0);
            }
            t.parse::<f64>().map_err(|_| "#VALUE!".to_string())
        }
    }
}

fn to_bool(v: &GridValue) -> bool {
    match v {
        GridValue::Empty => false,
        GridValue::Bool(b) => *b,
        GridValue::Number(n) => *n != 0.0,
        GridValue::Text(s) => s.eq_ignore_ascii_case("true"),
    }
}

const MAX_EVAL_DEPTH: usize = 256;

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    model: &'a GridModel,
    sheets: &'a [&'a GridModel],
    visiting: &'a mut HashSet<(String, CellRef)>,
    cache: &'a mut HashMap<(String, CellRef), Result<GridValue, String>>,
    prefer_cached: bool,
}

fn compare_scalars(op: &Tok, lv: &GridValue, rv: &GridValue) -> bool {
    match (lv, rv) {
        (GridValue::Text(a), GridValue::Text(b)) => {
            let la = a.to_lowercase();
            let lb = b.to_lowercase();
            match op {
                Tok::Eq => la == lb,
                Tok::Ne => la != lb,
                Tok::Lt => la < lb,
                Tok::Le => la <= lb,
                Tok::Gt => la > lb,
                Tok::Ge => la >= lb,
                _ => false,
            }
        }
        _ => {
            let a = to_num(lv);
            let b = to_num(rv);
            match op {
                Tok::Eq => excel_num_cmp(a, b) == std::cmp::Ordering::Equal,
                Tok::Ne => excel_num_cmp(a, b) != std::cmp::Ordering::Equal,
                Tok::Lt => excel_num_cmp(a, b) == std::cmp::Ordering::Less,
                Tok::Le => excel_num_cmp(a, b) != std::cmp::Ordering::Greater,
                Tok::Gt => excel_num_cmp(a, b) == std::cmp::Ordering::Greater,
                Tok::Ge => excel_num_cmp(a, b) != std::cmp::Ordering::Less,
                _ => false,
            }
        }
    }
}

fn value_type_rank(v: &GridValue) -> u8 {
    match v {
        GridValue::Number(_) => 0,
        GridValue::Text(_) => 1,
        GridValue::Bool(_) => 2,
        GridValue::Empty => 3,
    }
}

fn cmp_values_excel(a: &GridValue, b: &GridValue, descending: bool) -> std::cmp::Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return std::cmp::Ordering::Equal,
        (true, false) => return std::cmp::Ordering::Greater,
        (false, true) => return std::cmp::Ordering::Less,
        (false, false) => {}
    }
    let ord = match (a, b) {
        (GridValue::Number(na), GridValue::Number(nb)) => {
            na.partial_cmp(nb).unwrap_or(std::cmp::Ordering::Equal)
        }
        (GridValue::Text(ta), GridValue::Text(tb)) => ta.to_lowercase().cmp(&tb.to_lowercase()),
        (GridValue::Bool(ba), GridValue::Bool(bb)) => ba.cmp(bb),
        _ => value_type_rank(a).cmp(&value_type_rank(b)),
    };
    if descending {
        ord.reverse()
    } else {
        ord
    }
}

fn today_excel_serial() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(st: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            year: 1970,
            month: 1,
            day_of_week: 0,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe {
            GetLocalTime(&mut st);
        }
        if let Some(serial) =
            crate::numfmt::ymd_to_excel_serial(st.year as i32, st.month as i64, st.day as i64)
        {
            return serial;
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    secs.div_euclid(86_400) + 25_569
}

fn slice_eq(a: &[GridValue], b: &[GridValue]) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| values_equal(x, y))
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned()?;
        self.pos += 1;
        Some(t)
    }

    fn find_sheet(&self, sheet_name: &str) -> Result<&'a GridModel, String> {
        if self.model.name.eq_ignore_ascii_case(sheet_name) {
            return Ok(self.model);
        }
        self.sheets
            .iter()
            .copied()
            .find(|s| s.name.eq_ignore_ascii_case(sheet_name))
            .ok_or_else(|| "#REF!".to_string())
    }

    fn eval_cell_on(&mut self, target: &'a GridModel, addr: CellRef) -> Result<GridValue, String> {
        if let Some(expr) = target.formulas.get(&addr) {
            let key = (target.name.to_ascii_lowercase(), addr);
            if let Some(cached) = self.cache.get(&key) {
                return cached.clone();
            }
            if self.prefer_cached {
                let stored = target.get_cell(addr);
                if let GridValue::Text(ref s) = stored {
                    if s.starts_with('#') {
                        return Err(s.to_string());
                    }
                }
                return Ok(stored);
            }
            if self.visiting.contains(&key) {
                return Err("#CIRC!".to_string());
            }
            if self.visiting.len() >= MAX_EVAL_DEPTH {
                return Err("#REF!".to_string());
            }
            self.visiting.insert(key.clone());
            let res = eval_formula_with_visiting(
                target,
                self.sheets,
                expr,
                self.visiting,
                self.cache,
                self.prefer_cached,
            );
            self.visiting.remove(&key);
            self.cache.insert(key, res.clone());
            res
        } else {
            Ok(target.get_cell(addr))
        }
    }

    fn eval_cell(&mut self, addr: CellRef) -> Result<GridValue, String> {
        self.eval_cell_on(self.model, addr)
    }

    fn parse_reference_arg(&mut self) -> Result<(&'a GridModel, RangeRef), String> {
        let (target, first_tok) = match self.next() {
            Some(Tok::QuotedIdent(sheet_name)) => {
                if !matches!(self.peek(), Some(Tok::Bang)) {
                    return Err("#REF!".to_string());
                }
                self.next();
                let target = self.find_sheet(&sheet_name)?;
                let Some(Tok::Ident(addr_tok)) = self.next() else {
                    return Err("#REF!".to_string());
                };
                (target, addr_tok)
            }
            Some(Tok::Ident(ident)) => {
                if matches!(self.peek(), Some(Tok::Bang)) {
                    self.next();
                    let target = self.find_sheet(&ident)?;
                    let Some(Tok::Ident(addr_tok)) = self.next() else {
                        return Err("#REF!".to_string());
                    };
                    (target, addr_tok)
                } else {
                    (self.model, ident)
                }
            }
            _ => return Err("#VALUE!".to_string()),
        };
        let a = CellRef::parse(&first_tok).ok_or_else(|| "#REF!".to_string())?;
        if matches!(self.peek(), Some(Tok::Colon)) {
            self.next();
            let Some(Tok::Ident(end_tok)) = self.next() else {
                return Err("#REF!".to_string());
            };
            let b = CellRef::parse(&end_tok).ok_or_else(|| "#REF!".to_string())?;
            Ok((target, RangeRef::new(a, b)))
        } else {
            Ok((target, RangeRef::new(a, a)))
        }
    }

    fn eval_ref_string(&mut self, raw: &str) -> Result<ArgVal, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("#REF!".to_string());
        }
        let (target, addr_part) = if let Some((sheet_raw, rest)) = trimmed.rsplit_once('!') {
            let sheet_clean = sheet_raw
                .trim()
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .unwrap_or(sheet_raw.trim());
            (self.find_sheet(sheet_clean)?, rest.trim())
        } else {
            (self.model, trimmed)
        };
        if let Some((a_raw, b_raw)) = addr_part.split_once(':') {
            let a = CellRef::parse(a_raw.trim()).ok_or_else(|| "#REF!".to_string())?;
            let b = CellRef::parse(b_raw.trim()).ok_or_else(|| "#REF!".to_string())?;
            return self.eval_range_on(target, RangeRef::new(a, b));
        }
        let addr = CellRef::parse(addr_part).ok_or_else(|| "#REF!".to_string())?;
        Ok(ArgVal::Scalar(self.eval_cell_on(target, addr)?))
    }

    fn eval_range_on(&mut self, target: &'a GridModel, range: RangeRef) -> Result<ArgVal, String> {
        let mut vals = Vec::new();
        let mut meta = Vec::new();
        for r in range.start.row..=range.end.row {
            let is_hidden = target.hidden_rows.contains(&r);
            for c in range.start.col..=range.end.col {
                let addr = CellRef::new(r, c);
                let is_sub = target
                    .formulas
                    .get(&addr)
                    .map(|expr| formula_calls_subtotal(expr))
                    .unwrap_or(false);
                vals.push(self.eval_cell_on(target, addr)?);
                meta.push((is_sub, is_hidden));
            }
        }
        Ok(ArgVal::Range {
            vals,
            rows: range.height() as usize,
            cols: range.width() as usize,
            meta,
        })
    }

    fn parse_cmp(&mut self) -> Result<ArgVal, String> {
        let left = self.parse_add()?;
        match self.peek().cloned() {
            Some(op @ (Tok::Eq | Tok::Ne | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge)) => {
                self.next();
                let right = self.parse_add()?;
                match (left, right) {
                    (ArgVal::Scalar(lv), ArgVal::Scalar(rv)) => {
                        Ok(ArgVal::Scalar(GridValue::Bool(compare_scalars(&op, &lv, &rv))))
                    }
                    (ArgVal::Range { vals, rows, cols, .. }, ArgVal::Scalar(rv)) => {
                        let out: Vec<GridValue> = vals
                            .iter()
                            .map(|lv| GridValue::Bool(compare_scalars(&op, lv, &rv)))
                            .collect();
                        let len = out.len();
                        Ok(ArgVal::Range {
                            vals: out,
                            rows,
                            cols,
                            meta: vec![(false, false); len],
                        })
                    }
                    (ArgVal::Scalar(lv), ArgVal::Range { vals, rows, cols, .. }) => {
                        let out: Vec<GridValue> = vals
                            .iter()
                            .map(|rv| GridValue::Bool(compare_scalars(&op, &lv, rv)))
                            .collect();
                        let len = out.len();
                        Ok(ArgVal::Range {
                            vals: out,
                            rows,
                            cols,
                            meta: vec![(false, false); len],
                        })
                    }
                    (
                        ArgVal::Range { vals: lvals, rows: lr, cols: lc, .. },
                        ArgVal::Range { vals: rvals, rows: rr, cols: rc, .. },
                    ) => {
                        if lr != rr || lc != rc {
                            return Err("#VALUE!".to_string());
                        }
                        let out: Vec<GridValue> = lvals
                            .iter()
                            .zip(rvals.iter())
                            .map(|(lv, rv)| GridValue::Bool(compare_scalars(&op, lv, rv)))
                            .collect();
                        let len = out.len();
                        Ok(ArgVal::Range {
                            vals: out,
                            rows: lr,
                            cols: lc,
                            meta: vec![(false, false); len],
                        })
                    }
                }
            }
            _ => Ok(left),
        }
    }

    fn parse_add(&mut self) -> Result<ArgVal, String> {
        let mut left = self.parse_mul()?;
        while let Some(op) = self.peek().cloned() {
            match op {
                Tok::Plus | Tok::Minus => {
                    self.next();
                    let right = self.parse_mul()?;
                    let a = left.as_number();
                    let b = right.as_number();
                    let v = if matches!(op, Tok::Plus) { a + b } else { a - b };
                    let v = if a != 0.0
                        && b != 0.0
                        && v.abs() <= a.abs().max(b.abs()) * 1e-15
                    {
                        0.0
                    } else {
                        v
                    };
                    left = ArgVal::Scalar(GridValue::Number(v));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<ArgVal, String> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek().cloned() {
            match op {
                Tok::Star | Tok::Slash => {
                    self.next();
                    let right = self.parse_unary()?;
                    let a = left.as_number();
                    let b = right.as_number();
                    let v = if matches!(op, Tok::Star) {
                        a * b
                    } else {
                        if b == 0.0 {
                            return Err("#DIV/0!".to_string());
                        }
                        a / b
                    };
                    left = ArgVal::Scalar(GridValue::Number(v));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<ArgVal, String> {
        if matches!(self.peek(), Some(Tok::Minus)) {
            self.next();
            let v = self.parse_unary()?;
            return Ok(ArgVal::Scalar(GridValue::Number(-v.as_number())));
        }
        if matches!(self.peek(), Some(Tok::Plus)) {
            self.next();
            return self.parse_unary();
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<ArgVal, String> {
        let mut val = self.parse_primary()?;
        while matches!(self.peek(), Some(Tok::Percent)) {
            self.next();
            let scalar = val.into_scalar();
            let n = to_num_strict(&scalar)?;
            val = ArgVal::Scalar(GridValue::Number(n / 100.0));
        }
        Ok(val)
    }

    fn parse_primary(&mut self) -> Result<ArgVal, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(ArgVal::Scalar(GridValue::Number(n))),
            Some(Tok::Str(s)) => Ok(ArgVal::Scalar(GridValue::Text(Arc::from(s)))),
            Some(Tok::Bool(b)) => Ok(ArgVal::Scalar(GridValue::Bool(b))),
            Some(Tok::LParen) => {
                let inner = self.parse_cmp()?;
                if matches!(self.peek(), Some(Tok::RParen)) {
                    self.next();
                }
                Ok(inner)
            }
            Some(Tok::QuotedIdent(sheet_name)) => {
                if matches!(self.peek(), Some(Tok::Bang)) {
                    self.next();
                    let target = self.find_sheet(&sheet_name)?;
                    let Some(Tok::Ident(ref_name)) = self.next() else {
                        return Err("#REF!".to_string());
                    };
                    if matches!(self.peek(), Some(Tok::Colon)) {
                        self.next();
                        let Some(Tok::Ident(end_name)) = self.next() else {
                            return Err("#REF!".to_string());
                        };
                        let a = CellRef::parse(&ref_name).ok_or_else(|| "#REF!".to_string())?;
                        let b = CellRef::parse(&end_name).ok_or_else(|| "#REF!".to_string())?;
                        return self.eval_range_on(target, RangeRef::new(a, b));
                    }
                    let addr = CellRef::parse(&ref_name).ok_or_else(|| "#REF!".to_string())?;
                    return Ok(ArgVal::Scalar(self.eval_cell_on(target, addr)?));
                }
                Err("#VALUE!".to_string())
            }
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::Bang)) {
                    self.next();
                    let target = self.find_sheet(&name)?;
                    let Some(Tok::Ident(ref_name)) = self.next() else {
                        return Err("#REF!".to_string());
                    };
                    if matches!(self.peek(), Some(Tok::Colon)) {
                        self.next();
                        let Some(Tok::Ident(end_name)) = self.next() else {
                            return Err("#REF!".to_string());
                        };
                        let a = CellRef::parse(&ref_name).ok_or_else(|| "#REF!".to_string())?;
                        let b = CellRef::parse(&end_name).ok_or_else(|| "#REF!".to_string())?;
                        return self.eval_range_on(target, RangeRef::new(a, b));
                    }
                    let addr = CellRef::parse(&ref_name).ok_or_else(|| "#REF!".to_string())?;
                    return Ok(ArgVal::Scalar(self.eval_cell_on(target, addr)?));
                }
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next();
                    if name.eq_ignore_ascii_case("IFERROR") {
                        let first_res = if !matches!(self.peek(), Some(Tok::RParen)) {
                            Some(self.parse_cmp())
                        } else {
                            None
                        };
                        let mut fallback = ArgVal::Scalar(GridValue::Empty);
                        if matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                            if !matches!(self.peek(), Some(Tok::RParen)) {
                                fallback = self.parse_cmp().unwrap_or(ArgVal::Scalar(GridValue::Empty));
                            }
                        }
                        while matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                            let _ = self.parse_cmp();
                        }
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        return match first_res {
                            Some(Ok(v)) => {
                                let is_err_str = matches!(
                                    &v,
                                    ArgVal::Scalar(GridValue::Text(s)) if s.starts_with('#')
                                );
                                if is_err_str {
                                    Ok(fallback)
                                } else {
                                    Ok(v)
                                }
                            }
                            _ => Ok(fallback),
                        };
                    }
                    if name.eq_ignore_ascii_case("ISNUMBER") {
                        let first_res = if !matches!(self.peek(), Some(Tok::RParen)) {
                            Some(self.parse_cmp())
                        } else {
                            None
                        };
                        let mut extra = false;
                        while matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                            extra = true;
                            let _ = self.parse_cmp();
                        }
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        if first_res.is_none() || extra {
                            return Err("#VALUE!".to_string());
                        }
                        let is_num = matches!(
                            first_res,
                            Some(Ok(ArgVal::Scalar(GridValue::Number(_))))
                        );
                        return Ok(ArgVal::Scalar(GridValue::Bool(is_num)));
                    }
                    if name.eq_ignore_ascii_case("INDIRECT") {
                        let ref_arg = if !matches!(self.peek(), Some(Tok::RParen)) {
                            self.parse_cmp()?
                        } else {
                            return Err("#VALUE!".to_string());
                        };
                        while matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                            let _ = self.parse_cmp();
                        }
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        let raw_ref = ref_arg.into_scalar().as_display_string();
                        return self.eval_ref_string(&raw_ref);
                    }
                    if name.eq_ignore_ascii_case("OFFSET") {
                        let (target_sheet, base_range) = self.parse_reference_arg()?;
                        let mut rest = Vec::new();
                        while matches!(self.peek(), Some(Tok::Comma)) {
                            self.next();
                            rest.push(self.parse_cmp()?);
                        }
                        if matches!(self.peek(), Some(Tok::RParen)) {
                            self.next();
                        }
                        if rest.len() < 2 || rest.len() > 4 {
                            return Err("#VALUE!".to_string());
                        }
                        let row_off = to_num_strict(&rest[0].clone().into_scalar())?.trunc() as i64;
                        let col_off = to_num_strict(&rest[1].clone().into_scalar())?.trunc() as i64;
                        let height = rest
                            .get(2)
                            .map(|a| to_num_strict(&a.clone().into_scalar()).map(|n| n.trunc() as i64))
                            .transpose()?
                            .unwrap_or(base_range.height() as i64);
                        let width = rest
                            .get(3)
                            .map(|a| to_num_strict(&a.clone().into_scalar()).map(|n| n.trunc() as i64))
                            .transpose()?
                            .unwrap_or(base_range.width() as i64);
                        if height < 1 || width < 1 {
                            return Err("#REF!".to_string());
                        }
                        let sr = base_range.start.row as i64 + row_off;
                        let sc = base_range.start.col as i64 + col_off;
                        let er = sr + height - 1;
                        let ec = sc + width - 1;
                        if sr < 0
                            || sc < 0
                            || er >= crate::addr::MAX_ROWS as i64
                            || ec >= crate::addr::MAX_COLS as i64
                        {
                            return Err("#REF!".to_string());
                        }
                        let range = RangeRef::new(
                            CellRef::new(sr as u32, sc as u32),
                            CellRef::new(er as u32, ec as u32),
                        );
                        if height == 1 && width == 1 {
                            return Ok(ArgVal::Scalar(self.eval_cell_on(target_sheet, range.start)?));
                        }
                        return self.eval_range_on(target_sheet, range);
                    }
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        loop {
                            args.push(self.parse_cmp()?);
                            if matches!(self.peek(), Some(Tok::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if matches!(self.peek(), Some(Tok::RParen)) {
                        self.next();
                    }
                    return self.eval_fn(&name, args);
                }

                if matches!(self.peek(), Some(Tok::Colon)) {
                    self.next();
                    if let Some(Tok::Ident(end_name)) = self.next() {
                        let a = CellRef::parse(&name).ok_or_else(|| "#REF!".to_string())?;
                        let b = CellRef::parse(&end_name).ok_or_else(|| "#REF!".to_string())?;
                        let range = RangeRef::new(a, b);
                        return self.eval_range_on(self.model, range);
                    }
                    return Err("#REF!".to_string());
                }

                if let Some(addr) = CellRef::parse(&name) {
                    return Ok(ArgVal::Scalar(self.eval_cell(addr)?));
                }
                if let Some((_, nr_range)) = self
                    .model
                    .named_ranges
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&name))
                {
                    return self.eval_range_on(self.model, *nr_range);
                }
                for s in self.sheets {
                    if let Some((_, nr_range)) = s
                        .named_ranges
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(&name))
                    {
                        return self.eval_range_on(s, *nr_range);
                    }
                }
                Err(format!("#NAME? ({name})"))
            }
            _ => Err("#VALUE!".to_string()),
        }
    }

    fn eval_fn(&self, name: &str, args: Vec<ArgVal>) -> Result<ArgVal, String> {
        let upper = name.to_ascii_uppercase();
        let collect_nums = |items: &[ArgVal]| -> Vec<f64> {
            let mut nums = Vec::new();
            for item in items {
                match item {
                    ArgVal::Scalar(GridValue::Number(n)) => nums.push(*n),
                    ArgVal::Scalar(GridValue::Bool(b)) => nums.push(if *b { 1.0 } else { 0.0 }),
                    ArgVal::Range { vals, .. } => {
                        for v in vals {
                            if let GridValue::Number(n) = v {
                                nums.push(*n);
                            }
                        }
                    }
                    _ => {}
                }
            }
            nums
        };

        match upper.as_str() {
            "SUM" => {
                let nums = collect_nums(&args);
                Ok(ArgVal::Scalar(GridValue::Number(neumaier_sum(&nums))))
            }
            "SUMPRODUCT" => {
                if args.is_empty() {
                    return Err("#VALUE!".to_string());
                }
                let expected = args[0].dims();
                let mut flats = Vec::with_capacity(args.len());
                for a in &args {
                    if a.dims() != expected {
                        return Err("#VALUE!".to_string());
                    }
                    flats.push(a.flat_vals());
                }
                let len = expected.0 * expected.1;
                let mut terms = Vec::with_capacity(len);
                for idx in 0..len {
                    let mut prod = 1.0;
                    for arr in &flats {
                        let v = &arr[idx];
                        let n = match v {
                            GridValue::Number(x) => *x,
                            GridValue::Text(s) if s.starts_with('#') => {
                                return Err(s.to_string());
                            }
                            _ => 0.0,
                        };
                        prod *= n;
                    }
                    terms.push(prod);
                }
                Ok(ArgVal::Scalar(GridValue::Number(neumaier_sum(&terms))))
            }
            "PMT" => {
                if args.len() < 3 || args.len() > 5 {
                    return Err("#VALUE!".to_string());
                }
                let rate = to_num_strict(&args[0].clone().into_scalar())?;
                let nper = to_num_strict(&args[1].clone().into_scalar())?;
                let pv = to_num_strict(&args[2].clone().into_scalar())?;
                let fv = args
                    .get(3)
                    .map(|a| to_num_strict(&a.clone().into_scalar()))
                    .transpose()?
                    .unwrap_or(0.0);
                let pay_type = args
                    .get(4)
                    .map(|a| to_num_strict(&a.clone().into_scalar()))
                    .transpose()?
                    .unwrap_or(0.0);
                let pmt_type = if pay_type != 0.0 { 1.0 } else { 0.0 };
                if nper == 0.0 {
                    return Err("#NUM!".to_string());
                }
                let res = if rate == 0.0 {
                    -(pv + fv) / nper
                } else {
                    let factor = (1.0 + rate).powf(nper);
                    if !factor.is_finite() || (factor - 1.0).abs() < 1e-15 {
                        return Err("#NUM!".to_string());
                    }
                    -(pv * factor + fv) * rate / ((1.0 + rate * pmt_type) * (factor - 1.0))
                };
                if !res.is_finite() {
                    return Err("#NUM!".to_string());
                }
                Ok(ArgVal::Scalar(GridValue::Number(res)))
            }
            "NPV" => {
                if args.len() < 2 {
                    return Err("#VALUE!".to_string());
                }
                let rate = to_num_strict(&args[0].clone().into_scalar())?;
                if (1.0 + rate) == 0.0 {
                    return Err("#DIV/0!".to_string());
                }
                if 1.0 + rate < 0.0 {
                    return Err("#NUM!".to_string());
                }
                let vals = collect_nums(&args[1..]);
                let mut total = 0.0;
                for (i, v) in vals.iter().enumerate() {
                    total += v / (1.0 + rate).powi((i + 1) as i32);
                }
                if !total.is_finite() {
                    return Err("#NUM!".to_string());
                }
                Ok(ArgVal::Scalar(GridValue::Number(total)))
            }
            "IRR" => {
                if args.is_empty() || args.len() > 2 {
                    return Err("#VALUE!".to_string());
                }
                let cash_flows = collect_nums(&args[..1]);
                let has_pos = cash_flows.iter().any(|v| *v > 0.0);
                let has_neg = cash_flows.iter().any(|v| *v < 0.0);
                if cash_flows.len() < 2 || !has_pos || !has_neg {
                    return Err("#NUM!".to_string());
                }
                let mut rate = args
                    .get(1)
                    .map(|a| to_num_strict(&a.clone().into_scalar()))
                    .transpose()?
                    .unwrap_or(0.1);
                if rate <= -1.0 || !rate.is_finite() {
                    return Err("#NUM!".to_string());
                }
                let mut converged = false;
                for _ in 0..100 {
                    let base = 1.0 + rate;
                    if base <= 1e-12 || !base.is_finite() {
                        break;
                    }
                    let mut npv = 0.0;
                    let mut d_npv = 0.0;
                    for (t, cf) in cash_flows.iter().enumerate() {
                        let ti = t as i32;
                        let denom = base.powi(ti);
                        if !denom.is_finite() || denom == 0.0 {
                            npv = f64::NAN;
                            break;
                        }
                        npv += cf / denom;
                        if ti > 0 {
                            d_npv -= (ti as f64) * cf / (denom * base);
                        }
                    }
                    if !npv.is_finite() || !d_npv.is_finite() || d_npv.abs() < 1e-18 {
                        break;
                    }
                    let next_rate = rate - npv / d_npv;
                    if !next_rate.is_finite() {
                        break;
                    }
                    if (next_rate - rate).abs() < 1e-10 {
                        rate = next_rate;
                        converged = true;
                        break;
                    }
                    rate = next_rate;
                }
                if !converged || rate <= -1.0 || !rate.is_finite() {
                    return Err("#NUM!".to_string());
                }
                Ok(ArgVal::Scalar(GridValue::Number(rate)))
            }
            "AVERAGE" | "AVG" => {
                let nums = collect_nums(&args);
                if nums.is_empty() {
                    return Err("#DIV/0!".to_string());
                }
                let sum = neumaier_sum(&nums);
                Ok(ArgVal::Scalar(GridValue::Number(sum / nums.len() as f64)))
            }
            "MIN" => {
                let nums = collect_nums(&args);
                let v = nums.into_iter().reduce(f64::min).unwrap_or(0.0);
                Ok(ArgVal::Scalar(GridValue::Number(v)))
            }
            "MAX" => {
                let nums = collect_nums(&args);
                let v = nums.into_iter().reduce(f64::max).unwrap_or(0.0);
                Ok(ArgVal::Scalar(GridValue::Number(v)))
            }
            "COUNT" => {
                let nums = collect_nums(&args);
                Ok(ArgVal::Scalar(GridValue::Number(nums.len() as f64)))
            }
            "SUBTOTAL" => {
                if args.len() < 2 {
                    return Err("#VALUE!".to_string());
                }
                let raw_code = to_num_strict(&args[0].clone().into_scalar())?;
                if raw_code.fract() != 0.0 {
                    return Err("#VALUE!".to_string());
                }
                let code_i = raw_code as i32;
                let skip_hidden = (101..=111).contains(&code_i);
                let code = if (1..=11).contains(&code_i) {
                    code_i
                } else if skip_hidden {
                    code_i - 100
                } else {
                    return Err("#VALUE!".to_string());
                };
                let rest = &args[1..];
                let mut filtered_vals = Vec::new();
                for item in rest {
                    match item {
                        ArgVal::Scalar(v) => filtered_vals.push(v.clone()),
                        ArgVal::Range { vals, meta, .. } => {
                            for (idx, v) in vals.iter().enumerate() {
                                let (is_sub, is_hidden) =
                                    meta.get(idx).copied().unwrap_or((false, false));
                                if is_sub || (skip_hidden && is_hidden) {
                                    continue;
                                }
                                filtered_vals.push(v.clone());
                            }
                        }
                    }
                }
                let nums: Vec<f64> = filtered_vals
                    .iter()
                    .filter_map(|v| match v {
                        GridValue::Number(n) => Some(*n),
                        _ => None,
                    })
                    .collect();
                let result = match code {
                    1 => {
                        if nums.is_empty() {
                            return Err("#DIV/0!".to_string());
                        }
                        neumaier_sum(&nums) / nums.len() as f64
                    }
                    2 => nums.len() as f64,
                    3 => filtered_vals.iter().filter(|v| !v.is_empty()).count() as f64,
                    4 => nums.into_iter().reduce(f64::max).unwrap_or(0.0),
                    5 => nums.into_iter().reduce(f64::min).unwrap_or(0.0),
                    6 => {
                        if nums.is_empty() {
                            0.0
                        } else {
                            nums.into_iter().product()
                        }
                    }
                    7 => {
                        if nums.len() < 2 {
                            return Err("#DIV/0!".to_string());
                        }
                        let mean = nums.iter().sum::<f64>() / nums.len() as f64;
                        let var = nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
                            / (nums.len() - 1) as f64;
                        var.sqrt()
                    }
                    8 => {
                        if nums.is_empty() {
                            return Err("#DIV/0!".to_string());
                        }
                        let mean = nums.iter().sum::<f64>() / nums.len() as f64;
                        let var =
                            nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / nums.len() as f64;
                        var.sqrt()
                    }
                    9 => neumaier_sum(&nums),
                    10 => {
                        if nums.len() < 2 {
                            return Err("#DIV/0!".to_string());
                        }
                        let mean = nums.iter().sum::<f64>() / nums.len() as f64;
                        nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
                            / (nums.len() - 1) as f64
                    }
                    11 => {
                        if nums.is_empty() {
                            return Err("#DIV/0!".to_string());
                        }
                        let mean = nums.iter().sum::<f64>() / nums.len() as f64;
                        nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / nums.len() as f64
                    }
                    _ => return Err("#VALUE!".to_string()),
                };
                Ok(ArgVal::Scalar(GridValue::Number(result)))
            }
            "COUNTA" => {
                let mut count = 0usize;
                for item in &args {
                    match item {
                        ArgVal::Scalar(v) if !v.is_empty() => count += 1,
                        ArgVal::Range { vals, .. } => {
                            count += vals.iter().filter(|v| !v.is_empty()).count();
                        }
                        _ => {}
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Number(count as f64)))
            }
            "ABS" => {
                let n = args.first().map(|a| a.as_number().abs()).unwrap_or(0.0);
                Ok(ArgVal::Scalar(GridValue::Number(n)))
            }
            "ROUND" => {
                let n = args.first().map(|a| a.as_number()).unwrap_or(0.0);
                let digits = args.get(1).map(|a| a.as_number() as i32).unwrap_or(0);
                let factor = 10f64.powi(digits);
                Ok(ArgVal::Scalar(GridValue::Number((n * factor).round() / factor)))
            }
            "ROUNDUP" | "ROUNDDOWN" => {
                if args.len() != 2 {
                    return Err("#VALUE!".to_string());
                }
                let n = to_num_strict(&args[0].clone().into_scalar())?;
                let d_raw = to_num_strict(&args[1].clone().into_scalar())?;
                let digits = d_raw.trunc() as i32;
                let factor = 10f64.powi(digits);
                if !factor.is_finite() || factor == 0.0 {
                    return Err("#NUM!".to_string());
                }
                let scaled = n.abs() * factor;
                let rounded_abs = if (scaled - scaled.round()).abs() < 1e-12 {
                    scaled.round()
                } else if upper == "ROUNDUP" {
                    scaled.ceil()
                } else {
                    scaled.floor()
                };
                let mut res = rounded_abs / factor;
                if n < 0.0 && res != 0.0 {
                    res = -res;
                }
                Ok(ArgVal::Scalar(GridValue::Number(res)))
            }
            "IF" => {
                let cond = args
                    .first()
                    .map(|a| to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                if cond {
                    Ok(args
                        .get(1)
                        .cloned()
                        .unwrap_or(ArgVal::Scalar(GridValue::Bool(true))))
                } else {
                    Ok(args
                        .get(2)
                        .cloned()
                        .unwrap_or(ArgVal::Scalar(GridValue::Bool(false))))
                }
            }
            "CONCAT" | "CONCATENATE" => {
                let mut s = String::new();
                for item in args {
                    match item {
                        ArgVal::Scalar(v) => s.push_str(&v.as_display_string()),
                        ArgVal::Range { vals, .. } => {
                            for v in vals {
                                s.push_str(&v.as_display_string());
                            }
                        }
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(s))))
            }
            "LEN" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_default();
                Ok(ArgVal::Scalar(GridValue::Number(s.chars().count() as f64)))
            }
            "UPPER" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string().to_uppercase())
                    .unwrap_or_default();
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(s))))
            }
            "LOWER" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string().to_lowercase())
                    .unwrap_or_default();
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(s))))
            }
            "TODAY" => {
                let serial = today_excel_serial();
                Ok(ArgVal::Scalar(GridValue::Number(serial as f64)))
            }
            "DATE" => {
                if args.len() != 3 {
                    return Err("#VALUE!".to_string());
                }
                let y = to_num_strict(&args[0].clone().into_scalar())?.trunc() as i32;
                let m = to_num_strict(&args[1].clone().into_scalar())?.trunc() as i64;
                let d = to_num_strict(&args[2].clone().into_scalar())?.trunc() as i64;
                let serial = crate::numfmt::ymd_to_excel_serial(y, m, d)
                    .ok_or_else(|| "#NUM!".to_string())?;
                Ok(ArgVal::Scalar(GridValue::Number(serial as f64)))
            }
            "YEAR" | "MONTH" | "DAY" => {
                if args.len() != 1 {
                    return Err("#VALUE!".to_string());
                }
                let serial = to_num_strict(&args[0].clone().into_scalar())?.floor();
                if serial < 0.0 {
                    return Err("#NUM!".to_string());
                }
                let (y, m, d) = crate::numfmt::serial_to_ymd(serial as i64);
                let out = match upper.as_str() {
                    "YEAR" => y as f64,
                    "MONTH" => m as f64,
                    _ => d as f64,
                };
                Ok(ArgVal::Scalar(GridValue::Number(out)))
            }
            "EOMONTH" | "EDATE" => {
                if args.len() != 2 {
                    return Err("#VALUE!".to_string());
                }
                let start = to_num_strict(&args[0].clone().into_scalar())?.floor();
                let months = to_num_strict(&args[1].clone().into_scalar())?.trunc() as i64;
                if start < 0.0 {
                    return Err("#NUM!".to_string());
                }
                let (y, m, d) = crate::numfmt::serial_to_ymd(start as i64);
                let total_months = (y as i64) * 12 + (m as i64 - 1) + months;
                let ny = total_months.div_euclid(12) as i32;
                let nm = (total_months.rem_euclid(12) + 1) as u32;
                let max_d = crate::numfmt::days_in_month(ny, nm);
                let nd = if upper == "EOMONTH" {
                    max_d
                } else {
                    d.min(max_d)
                };
                let serial = crate::numfmt::ymd_to_excel_serial(ny, nm as i64, nd as i64)
                    .ok_or_else(|| "#NUM!".to_string())?;
                Ok(ArgVal::Scalar(GridValue::Number(serial as f64)))
            }
            "TEXTJOIN" => {
                if args.len() < 3 {
                    return Err("#VALUE!".to_string());
                }
                let delim = args[0].clone().into_scalar().as_display_string();
                let ignore_empty = to_bool(&args[1].clone().into_scalar());
                let mut parts = Vec::new();
                for item in &args[2..] {
                    for v in item.flat_vals() {
                        if let GridValue::Text(s) = &v {
                            if s.starts_with('#') {
                                return Err(s.to_string());
                            }
                        }
                        let s = v.as_display_string();
                        if ignore_empty && s.is_empty() {
                            continue;
                        }
                        parts.push(s);
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(
                    parts.join(&delim),
                ))))
            }
            "SWITCH" => {
                if args.len() < 3 {
                    return Err("#VALUE!".to_string());
                }
                let expr = args[0].clone().into_scalar();
                let rest = &args[1..];
                let mut i = 0;
                while i + 1 < rest.len() {
                    let cand = rest[i].clone().into_scalar();
                    if values_equal(&expr, &cand) {
                        return Ok(rest[i + 1].clone());
                    }
                    i += 2;
                }
                if rest.len() % 2 == 1 {
                    return Ok(rest[rest.len() - 1].clone());
                }
                Err("#N/A".to_string())
            }
            "MINIFS" | "MAXIFS" => {
                let Some(target_arg) = args.first() else {
                    return Err("#VALUE!".to_string());
                };
                if args.len() < 3 || !(args.len() - 1).is_multiple_of(2) {
                    return Err("#VALUE!".to_string());
                }
                let matched = collect_multi_criteria_indices(Some(target_arg), &args[1..])?;
                let vals = target_arg.flat_vals();
                let mut best: Option<f64> = None;
                for idx in matched {
                    if let Some(GridValue::Number(n)) = vals.get(idx) {
                        best = Some(match best {
                            None => *n,
                            Some(cur) => {
                                if upper == "MINIFS" {
                                    cur.min(*n)
                                } else {
                                    cur.max(*n)
                                }
                            }
                        });
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Number(best.unwrap_or(0.0))))
            }
            "TEXT" => {
                let val = args
                    .first()
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let fmt = args
                    .get(1)
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_else(|| "General".to_string());
                let formatted = crate::numfmt::format_value(&val, &fmt);
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(formatted))))
            }
            "LEFT" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_default();
                let n = args.get(1).map(|a| a.as_number().max(0.0) as usize).unwrap_or(1);
                let out: String = s.chars().take(n).collect();
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(out))))
            }
            "RIGHT" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_default();
                let n = args.get(1).map(|a| a.as_number().max(0.0) as usize).unwrap_or(1);
                let chars: Vec<char> = s.chars().collect();
                let start = chars.len().saturating_sub(n);
                let out: String = chars[start..].iter().collect();
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(out))))
            }
            "MID" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_default();
                let start_1 = args.get(1).map(|a| a.as_number()).unwrap_or(1.0);
                let len = args.get(2).map(|a| a.as_number().max(0.0) as usize).unwrap_or(0);
                if start_1 < 1.0 {
                    return Err("#VALUE!".to_string());
                }
                let out: String = s.chars().skip(start_1 as usize - 1).take(len).collect();
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(out))))
            }
            "TRIM" => {
                let s = args
                    .first()
                    .map(|a| a.clone().into_scalar().as_display_string())
                    .unwrap_or_default();
                let normalized = s.split_whitespace().collect::<Vec<_>>().join(" ");
                Ok(ArgVal::Scalar(GridValue::Text(Arc::from(normalized))))
            }
            "AND" => {
                let all_true = args
                    .iter()
                    .flat_map(|a| a.flat_vals())
                    .filter(|v| !v.is_empty())
                    .all(|v| to_bool(&v));
                Ok(ArgVal::Scalar(GridValue::Bool(all_true)))
            }
            "OR" => {
                let any_true = args
                    .iter()
                    .flat_map(|a| a.flat_vals())
                    .filter(|v| !v.is_empty())
                    .any(|v| to_bool(&v));
                Ok(ArgVal::Scalar(GridValue::Bool(any_true)))
            }
            "NOT" => {
                let b = args
                    .first()
                    .map(|a| to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                Ok(ArgVal::Scalar(GridValue::Bool(!b)))
            }
            "IFS" => {
                let mut i = 0usize;
                while i + 1 < args.len() {
                    if to_bool(&args[i].clone().into_scalar()) {
                        return Ok(args[i + 1].clone());
                    }
                    i += 2;
                }
                Err("#N/A".to_string())
            }
            "COUNTIF" => {
                let range_vals = args.first().map(|a| a.flat_vals()).unwrap_or_default();
                let crit = args
                    .get(1)
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let compiled = CompiledCriteria::compile(&crit);
                let count = range_vals
                    .iter()
                    .filter(|v| compiled.matches(v))
                    .count();
                Ok(ArgVal::Scalar(GridValue::Number(count as f64)))
            }
            "SUMIF" => {
                let range_vals = args.first().map(|a| a.flat_vals()).unwrap_or_default();
                let crit = args
                    .get(1)
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let compiled = CompiledCriteria::compile(&crit);
                let sum_vals = args
                    .get(2)
                    .map(|a| a.flat_vals())
                    .unwrap_or_else(|| range_vals.clone());
                let mut matched_nums = Vec::new();
                for (idx, v) in range_vals.iter().enumerate() {
                    if compiled.matches(v) {
                        if let Some(GridValue::Number(n)) = sum_vals.get(idx) {
                            matched_nums.push(*n);
                        }
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Number(neumaier_sum(&matched_nums))))
            }
            "SUMIFS" => {
                let Some(sum_arg) = args.first() else {
                    return Err("#VALUE!".to_string());
                };
                if args.len() < 3 || !(args.len() - 1).is_multiple_of(2) {
                    return Err("#VALUE!".to_string());
                }
                let matched = collect_multi_criteria_indices(Some(sum_arg), &args[1..])?;
                let sum_vals = sum_arg.flat_vals();
                let mut matched_nums = Vec::new();
                for idx in matched {
                    if let Some(GridValue::Number(n)) = sum_vals.get(idx) {
                        matched_nums.push(*n);
                    }
                }
                Ok(ArgVal::Scalar(GridValue::Number(neumaier_sum(&matched_nums))))
            }
            "COUNTIFS" => {
                if args.len() < 2 || !args.len().is_multiple_of(2) {
                    return Err("#VALUE!".to_string());
                }
                let matched = collect_multi_criteria_indices(None, &args)?;
                Ok(ArgVal::Scalar(GridValue::Number(matched.len() as f64)))
            }
            "AVERAGEIF" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err("#VALUE!".to_string());
                }
                let range_vals = args[0].flat_vals();
                let crit = args[1].clone().into_scalar();
                let compiled = CompiledCriteria::compile(&crit);
                let avg_vals = args
                    .get(2)
                    .map(|a| a.flat_vals())
                    .unwrap_or_else(|| range_vals.clone());
                let mut matched_nums = Vec::new();
                for (idx, v) in range_vals.iter().enumerate() {
                    if compiled.matches(v) {
                        if let Some(GridValue::Number(n)) = avg_vals.get(idx) {
                            matched_nums.push(*n);
                        }
                    }
                }
                if matched_nums.is_empty() {
                    return Err("#DIV/0!".to_string());
                }
                Ok(ArgVal::Scalar(GridValue::Number(
                    neumaier_sum(&matched_nums) / matched_nums.len() as f64,
                )))
            }
            "AVERAGEIFS" => {
                let Some(avg_arg) = args.first() else {
                    return Err("#VALUE!".to_string());
                };
                if args.len() < 3 || !(args.len() - 1).is_multiple_of(2) {
                    return Err("#VALUE!".to_string());
                }
                let matched = collect_multi_criteria_indices(Some(avg_arg), &args[1..])?;
                let avg_vals = avg_arg.flat_vals();
                let mut matched_nums = Vec::new();
                for idx in matched {
                    if let Some(GridValue::Number(n)) = avg_vals.get(idx) {
                        matched_nums.push(*n);
                    }
                }
                if matched_nums.is_empty() {
                    return Err("#DIV/0!".to_string());
                }
                Ok(ArgVal::Scalar(GridValue::Number(
                    neumaier_sum(&matched_nums) / matched_nums.len() as f64,
                )))
            }
            "MATCH" => {
                let needle = args
                    .first()
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let haystack = args.get(1).map(|a| a.flat_vals()).unwrap_or_default();
                let match_type = args.get(2).map(|a| a.as_number() as i32).unwrap_or(1);
                if match_type == 0 {
                    for (idx, v) in haystack.iter().enumerate() {
                        if values_equal(v, &needle) {
                            return Ok(ArgVal::Scalar(GridValue::Number((idx + 1) as f64)));
                        }
                    }
                    return Err("#N/A".to_string());
                }
                let target = to_num(&needle);
                if haystack.iter().all(|v| matches!(v, GridValue::Empty)) {
                    return Err("#N/A".to_string());
                }
                let mut lo = 0usize;
                let mut hi = haystack.len();
                let mut best: Option<usize> = None;
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if matches!(haystack[mid], GridValue::Empty) {
                        hi = mid;
                        continue;
                    }
                    let cur = to_num(&haystack[mid]);
                    if match_type > 0 {
                        if cur <= target {
                            best = Some(mid + 1);
                            lo = mid + 1;
                        } else {
                            hi = mid;
                        }
                    } else if cur >= target {
                        best = Some(mid + 1);
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                best.map(|p| ArgVal::Scalar(GridValue::Number(p as f64)))
                    .ok_or_else(|| "#N/A".to_string())
            }
            "INDEX" => {
                let Some(ArgVal::Range { vals, rows, cols, .. }) = args.first() else {
                    return Err("#REF!".to_string());
                };
                let row_1 = args.get(1).map(|a| a.as_number() as isize).unwrap_or(1);
                let col_1 = args.get(2).map(|a| a.as_number() as isize).unwrap_or(1);
                if row_1 < 1 || col_1 < 1 || row_1 as usize > *rows || col_1 as usize > *cols {
                    return Err("#REF!".to_string());
                }
                let idx = (row_1 as usize - 1) * (*cols) + (col_1 as usize - 1);
                Ok(ArgVal::Scalar(vals.get(idx).cloned().unwrap_or(GridValue::Empty)))
            }
            "HLOOKUP" => {
                let needle = args
                    .first()
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let Some(ArgVal::Range { vals, rows, cols, .. }) = args.get(1) else {
                    return Err("#VALUE!".to_string());
                };
                let row_idx = args.get(2).map(|a| a.as_number() as isize).unwrap_or(1);
                if row_idx < 1 || row_idx as usize > *rows {
                    return Err("#REF!".to_string());
                }
                let exact = args
                    .get(3)
                    .map(|a| !to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                if exact {
                    for c in 0..*cols {
                        if values_equal(&vals[c], &needle) {
                            let res_idx = (row_idx as usize - 1) * (*cols) + c;
                            return Ok(ArgVal::Scalar(vals[res_idx].clone()));
                        }
                    }
                    Err("#N/A".to_string())
                } else {
                    let target = to_num(&needle);
                    let mut best_col: Option<usize> = None;
                    for (c, v) in vals.iter().take(*cols).enumerate() {
                        if to_num(v) <= target {
                            best_col = Some(c);
                        }
                    }
                    match best_col {
                        Some(c) => {
                            let res_idx = (row_idx as usize - 1) * (*cols) + c;
                            Ok(ArgVal::Scalar(vals[res_idx].clone()))
                        }
                        None => Err("#N/A".to_string()),
                    }
                }
            }
            "VLOOKUP" => {
                let needle = args
                    .first()
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let Some(ArgVal::Range { vals, rows, cols, .. }) = args.get(1) else {
                    return Err("#VALUE!".to_string());
                };
                let col_idx = args.get(2).map(|a| a.as_number() as isize).unwrap_or(1);
                if col_idx < 1 || col_idx as usize > *cols {
                    return Err("#REF!".to_string());
                }
                let exact = args
                    .get(3)
                    .map(|a| !to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                if exact {
                    for r in 0..*rows {
                        let key_cell = &vals[r * (*cols)];
                        if values_equal(key_cell, &needle) {
                            let res_idx = r * (*cols) + (col_idx as usize - 1);
                            return Ok(ArgVal::Scalar(vals[res_idx].clone()));
                        }
                    }
                    Err("#N/A".to_string())
                } else {
                    let target = to_num(&needle);
                    let mut best_row: Option<usize> = None;
                    for r in 0..*rows {
                        if to_num(&vals[r * (*cols)]) <= target {
                            best_row = Some(r);
                        }
                    }
                    match best_row {
                        Some(r) => {
                            let res_idx = r * (*cols) + (col_idx as usize - 1);
                            Ok(ArgVal::Scalar(vals[res_idx].clone()))
                        }
                        None => Err("#N/A".to_string()),
                    }
                }
            }
            "XLOOKUP" => {
                let needle = args
                    .first()
                    .map(|a| a.clone().into_scalar())
                    .unwrap_or(GridValue::Empty);
                let lookup_vals = args.get(1).map(|a| a.flat_vals()).unwrap_or_default();
                let return_vals = args.get(2).map(|a| a.flat_vals()).unwrap_or_default();
                for (idx, v) in lookup_vals.iter().enumerate() {
                    if values_equal(v, &needle) {
                        return Ok(ArgVal::Scalar(
                            return_vals.get(idx).cloned().unwrap_or(GridValue::Empty),
                        ));
                    }
                }
                if let Some(fallback) = args.get(3) {
                    Ok(fallback.clone())
                } else {
                    Err("#N/A".to_string())
                }
            }
            "FILTER" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err("#VALUE!".to_string());
                }
                let (arows, acols) = args[0].dims();
                let avals = args[0].flat_vals();
                let (irows, icols) = args[1].dims();
                let ivals = args[1].flat_vals();
                let by_row = irows == arows && icols == 1;
                let by_col = icols == acols && irows == 1;
                if by_row {
                    let mut kept = Vec::new();
                    let mut out_rows = 0usize;
                    for r in 0..arows {
                        if to_bool(&ivals[r]) {
                            for c in 0..acols {
                                kept.push(avals[r * acols + c].clone());
                            }
                            out_rows += 1;
                        }
                    }
                    if out_rows == 0 {
                        if let Some(fb) = args.get(2) {
                            return Ok(fb.clone());
                        }
                        return Err("#CALC!".to_string());
                    }
                    let len = kept.len();
                    Ok(ArgVal::Range {
                        vals: kept,
                        rows: out_rows,
                        cols: acols,
                        meta: vec![(false, false); len],
                    })
                } else if by_col {
                    let mut keep_cols = Vec::new();
                    for (c, iv) in ivals.iter().take(acols).enumerate() {
                        if to_bool(iv) {
                            keep_cols.push(c);
                        }
                    }
                    if keep_cols.is_empty() {
                        if let Some(fb) = args.get(2) {
                            return Ok(fb.clone());
                        }
                        return Err("#CALC!".to_string());
                    }
                    let out_cols = keep_cols.len();
                    let mut kept = Vec::with_capacity(arows * out_cols);
                    for r in 0..arows {
                        for &c in &keep_cols {
                            kept.push(avals[r * acols + c].clone());
                        }
                    }
                    let len = kept.len();
                    Ok(ArgVal::Range {
                        vals: kept,
                        rows: arows,
                        cols: out_cols,
                        meta: vec![(false, false); len],
                    })
                } else {
                    Err("#VALUE!".to_string())
                }
            }
            "SORT" => {
                if args.is_empty() || args.len() > 4 {
                    return Err("#VALUE!".to_string());
                }
                let (rows, cols) = args[0].dims();
                let vals = args[0].flat_vals();
                let sort_idx = args
                    .get(1)
                    .map(|a| to_num_strict(&a.clone().into_scalar()).map(|n| n.trunc() as isize))
                    .transpose()?
                    .unwrap_or(1);
                let sort_order = args
                    .get(2)
                    .map(|a| to_num_strict(&a.clone().into_scalar()).map(|n| n.trunc() as i32))
                    .transpose()?
                    .unwrap_or(1);
                let by_col = args
                    .get(3)
                    .map(|a| to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                if sort_order != 1 && sort_order != -1 {
                    return Err("#VALUE!".to_string());
                }
                let desc = sort_order == -1;
                if by_col {
                    if sort_idx < 1 || sort_idx as usize > rows {
                        return Err("#VALUE!".to_string());
                    }
                    let kr = sort_idx as usize - 1;
                    let mut order: Vec<usize> = (0..cols).collect();
                    order.sort_by(|&a, &b| {
                        cmp_values_excel(&vals[kr * cols + a], &vals[kr * cols + b], desc)
                    });
                    let mut out = Vec::with_capacity(vals.len());
                    for r in 0..rows {
                        for &c in &order {
                            out.push(vals[r * cols + c].clone());
                        }
                    }
                    let len = out.len();
                    Ok(ArgVal::Range {
                        vals: out,
                        rows,
                        cols,
                        meta: vec![(false, false); len],
                    })
                } else {
                    if sort_idx < 1 || sort_idx as usize > cols {
                        return Err("#VALUE!".to_string());
                    }
                    let kc = sort_idx as usize - 1;
                    let mut order: Vec<usize> = (0..rows).collect();
                    order.sort_by(|&a, &b| {
                        cmp_values_excel(&vals[a * cols + kc], &vals[b * cols + kc], desc)
                    });
                    let mut out = Vec::with_capacity(vals.len());
                    for &r in &order {
                        for c in 0..cols {
                            out.push(vals[r * cols + c].clone());
                        }
                    }
                    let len = out.len();
                    Ok(ArgVal::Range {
                        vals: out,
                        rows,
                        cols,
                        meta: vec![(false, false); len],
                    })
                }
            }
            "UNIQUE" => {
                if args.is_empty() || args.len() > 3 {
                    return Err("#VALUE!".to_string());
                }
                let (rows, cols) = args[0].dims();
                let vals = args[0].flat_vals();
                let by_col = args
                    .get(1)
                    .map(|a| to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                let exactly_once = args
                    .get(2)
                    .map(|a| to_bool(&a.clone().into_scalar()))
                    .unwrap_or(false);
                if by_col {
                    let mut col_slices: Vec<Vec<GridValue>> = Vec::with_capacity(cols);
                    for c in 0..cols {
                        let col: Vec<GridValue> =
                            (0..rows).map(|r| vals[r * cols + c].clone()).collect();
                        col_slices.push(col);
                    }
                    let mut kept: Vec<Vec<GridValue>> = Vec::new();
                    if exactly_once {
                        for (i, col) in col_slices.iter().enumerate() {
                            let cnt = col_slices
                                .iter()
                                .filter(|other| slice_eq(col, other))
                                .count();
                            if cnt == 1 {
                                kept.push(col_slices[i].clone());
                            }
                        }
                    } else {
                        for col in &col_slices {
                            if !kept.iter().any(|k| slice_eq(k, col)) {
                                kept.push(col.clone());
                            }
                        }
                    }
                    if kept.is_empty() {
                        return Err("#CALC!".to_string());
                    }
                    let out_cols = kept.len();
                    let mut out = Vec::with_capacity(rows * out_cols);
                    for r in 0..rows {
                        for col in &kept {
                            out.push(col[r].clone());
                        }
                    }
                    let len = out.len();
                    Ok(ArgVal::Range {
                        vals: out,
                        rows,
                        cols: out_cols,
                        meta: vec![(false, false); len],
                    })
                } else {
                    let row_slices: Vec<&[GridValue]> = (0..rows)
                        .map(|r| &vals[r * cols..(r + 1) * cols])
                        .collect();
                    let mut kept: Vec<&[GridValue]> = Vec::new();
                    if exactly_once {
                        for row in &row_slices {
                            let cnt = row_slices.iter().filter(|other| slice_eq(row, other)).count();
                            if cnt == 1 {
                                kept.push(*row);
                            }
                        }
                    } else {
                        for row in &row_slices {
                            if !kept.iter().any(|k| slice_eq(k, row)) {
                                kept.push(*row);
                            }
                        }
                    }
                    if kept.is_empty() {
                        return Err("#CALC!".to_string());
                    }
                    let out_rows = kept.len();
                    let mut out = Vec::with_capacity(out_rows * cols);
                    for row in kept {
                        out.extend(row.iter().cloned());
                    }
                    let len = out.len();
                    Ok(ArgVal::Range {
                        vals: out,
                        rows: out_rows,
                        cols,
                        meta: vec![(false, false); len],
                    })
                }
            }
            _ => Err(format!("#NAME? ({upper})")),
        }
    }
}

fn eval_formula_arg_with_visiting(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
    visiting: &mut HashSet<(String, CellRef)>,
    cache: &mut HashMap<(String, CellRef), Result<GridValue, String>>,
    prefer_cached: bool,
) -> Result<ArgVal, String> {
    let toks = tokenize(expr)?;
    if toks.is_empty() {
        return Ok(ArgVal::Scalar(GridValue::Empty));
    }
    let mut parser = Parser {
        toks: &toks,
        pos: 0,
        model,
        sheets,
        visiting,
        cache,
        prefer_cached,
    };
    parser.parse_cmp()
}

fn eval_formula_with_visiting(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
    visiting: &mut HashSet<(String, CellRef)>,
    cache: &mut HashMap<(String, CellRef), Result<GridValue, String>>,
    prefer_cached: bool,
) -> Result<GridValue, String> {
    Ok(eval_formula_arg_with_visiting(model, sheets, expr, visiting, cache, prefer_cached)?.into_scalar())
}

pub fn eval_formula_array_with_cache(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
    cache: &mut HashMap<(String, CellRef), Result<GridValue, String>>,
) -> Result<(Vec<GridValue>, usize, usize), String> {
    let mut visiting = HashSet::new();
    match eval_formula_arg_with_visiting(model, sheets, expr, &mut visiting, cache, false)? {
        ArgVal::Scalar(v) => Ok((vec![v], 1, 1)),
        ArgVal::Range { vals, rows, cols, .. } => Ok((vals, rows, cols)),
    }
}

pub fn eval_formula_array_from_stored(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
    cache: &mut HashMap<(String, CellRef), Result<GridValue, String>>,
) -> Result<(Vec<GridValue>, usize, usize), String> {
    let mut visiting = HashSet::new();
    match eval_formula_arg_with_visiting(model, sheets, expr, &mut visiting, cache, true)? {
        ArgVal::Scalar(v) => Ok((vec![v], 1, 1)),
        ArgVal::Range { vals, rows, cols, .. } => Ok((vals, rows, cols)),
    }
}

pub fn eval_formula_array_in_workbook(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
) -> Result<(Vec<GridValue>, usize, usize), String> {
    let mut cache = HashMap::new();
    eval_formula_array_with_cache(model, sheets, expr, &mut cache)
}

pub fn eval_formula_array(model: &GridModel, expr: &str) -> Result<(Vec<GridValue>, usize, usize), String> {
    eval_formula_array_in_workbook(model, &[model], expr)
}

pub fn eval_formula(model: &GridModel, expr: &str) -> GridValue {
    eval_formula_in_workbook(model, &[model], expr)
}

pub fn eval_formula_in_workbook(
    model: &GridModel,
    sheets: &[&GridModel],
    expr: &str,
) -> GridValue {
    let mut visiting = HashSet::new();
    let mut cache = HashMap::new();
    match eval_formula_with_visiting(model, sheets, expr, &mut visiting, &mut cache, false) {
        Ok(v) => v,
        Err(err) => GridValue::Text(Arc::from(err)),
    }
}

pub(crate) fn collect_local_formula_deps(expr: &str, model: &GridModel) -> (Vec<CellRef>, Vec<RangeRef>) {
    let self_name = model.name.to_ascii_lowercase();
    let (cells, ranges) = collect_formula_deps_qualified(expr, model);
    let local_cells = cells
        .into_iter()
        .filter(|(s, _)| *s == self_name)
        .map(|(_, c)| c)
        .collect();
    let local_ranges = ranges
        .into_iter()
        .filter(|(s, _)| *s == self_name)
        .map(|(_, r)| r)
        .collect();
    (local_cells, local_ranges)
}

type QualifiedDeps = (Vec<(String, CellRef)>, Vec<(String, RangeRef)>);

fn collect_formula_deps_qualified(
    expr: &str,
    model: &GridModel,
) -> QualifiedDeps {
    let Ok(tokens) = tokenize(expr) else {
        return (Vec::new(), Vec::new());
    };
    let self_name = model.name.to_ascii_lowercase();
    let mut cells = Vec::new();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let mut sheet_name = self_name.clone();
        let mut idx = i;
        if idx + 1 < tokens.len() && tokens[idx + 1] == Tok::Bang {
            match &tokens[idx] {
                Tok::Ident(s) | Tok::QuotedIdent(s) => {
                    sheet_name = s.to_ascii_lowercase();
                    idx += 2;
                }
                _ => {}
            }
        }
        match tokens.get(idx) {
            Some(Tok::Ident(name)) => {
                if idx + 1 < tokens.len() && tokens[idx + 1] == Tok::LParen {
                    i = idx + 1;
                    continue;
                }
                if idx + 2 < tokens.len() && tokens[idx + 1] == Tok::Colon {
                    if let Some(Tok::Ident(end_name)) = tokens.get(idx + 2) {
                        let start_clean = name.replace('$', "");
                        let end_clean = end_name.replace('$', "");
                        if let Some(r) = RangeRef::parse(&format!("{start_clean}:{end_clean}")) {
                            ranges.push((sheet_name, r));
                            i = idx + 3;
                            continue;
                        }
                    }
                }
                let clean = name.replace('$', "");
                if let Some(addr) = CellRef::parse(&clean) {
                    cells.push((sheet_name, addr));
                } else if sheet_name == self_name {
                    if let Some((_, nr)) = model
                        .named_ranges
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    {
                        ranges.push((sheet_name, *nr));
                    }
                }
                i = idx + 1;
            }
            _ => {
                i = idx + 1;
            }
        }
    }
    (cells, ranges)
}

fn collect_range_hits(
    by_col: &HashMap<u32, Vec<u32>>,
    range: RangeRef,
    out: &mut Vec<CellRef>,
) {
    for col in range.start.col..=range.end.col {
        if let Some(rows) = by_col.get(&col) {
            let start_idx = rows.partition_point(|&r| r < range.start.row);
            for &row in &rows[start_idx..] {
                if row > range.end.row {
                    break;
                }
                out.push(CellRef::new(row, col));
            }
        }
    }
}

pub fn topo_sort_formulas(model: &GridModel) -> (Vec<CellRef>, Vec<CellRef>) {
    use std::collections::{BTreeMap, BTreeSet};

    let formula_keys: Vec<CellRef> = model.formulas.keys().copied().collect();
    if formula_keys.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let formula_set: HashSet<CellRef> = formula_keys.iter().copied().collect();
    let mut by_col: HashMap<u32, Vec<u32>> = HashMap::new();
    for &k in &formula_keys {
        by_col.entry(k.col).or_default().push(k.row);
    }
    for rows in by_col.values_mut() {
        rows.sort_unstable();
    }

    let self_name = model.name.to_ascii_lowercase();
    let mut indegree: HashMap<CellRef, usize> = formula_keys.iter().map(|&k| (k, 0)).collect();
    let mut dependents: HashMap<CellRef, Vec<CellRef>> = HashMap::new();
    let mut hits = Vec::new();

    for &node in &formula_keys {
        let Some(expr) = model.formulas.get(&node) else {
            continue;
        };
        let (cell_deps, range_deps) = collect_formula_deps_qualified(expr, model);
        let mut unique_deps: HashSet<CellRef> = HashSet::new();
        for (sh, c) in cell_deps {
            if sh == self_name && formula_set.contains(&c) {
                unique_deps.insert(c);
            }
        }
        for (sh, r) in range_deps {
            if sh == self_name {
                hits.clear();
                collect_range_hits(&by_col, r, &mut hits);
                for cand in hits.drain(..) {
                    unique_deps.insert(cand);
                }
            }
        }
        indegree.insert(node, unique_deps.len());
        for dep in unique_deps {
            dependents.entry(dep).or_default().push(node);
        }
    }

    let mut ready: BTreeSet<CellRef> = indegree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(&k, _)| k)
        .collect();
    let mut order = Vec::with_capacity(formula_keys.len());

    while let Some(&node) = ready.first() {
        ready.remove(&node);
        order.push(node);
        if let Some(children) = dependents.get(&node) {
            for &child in children {
                if let Some(deg) = indegree.get_mut(&child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
    }

    let visited: BTreeSet<CellRef> = order.iter().copied().collect();
    let cycles: Vec<CellRef> = formula_keys
        .into_iter()
        .filter(|k| !visited.contains(k))
        .collect();
    let _ = BTreeMap::<(), ()>::new();
    (order, cycles)
}

pub type WorkbookTopo = (Vec<(usize, CellRef)>, Vec<(usize, CellRef)>);

pub fn topo_sort_workbook(sheets: &[&GridModel]) -> WorkbookTopo {
    use std::collections::VecDeque;

    let mut sheet_idx_by_name: HashMap<String, usize> = HashMap::new();
    let mut nodes: Vec<(usize, CellRef)> = Vec::new();
    let mut node_id: HashMap<(usize, CellRef), usize> = HashMap::new();
    let mut by_sheet_col: Vec<HashMap<u32, Vec<u32>>> = Vec::with_capacity(sheets.len());

    for (si, sh) in sheets.iter().enumerate() {
        sheet_idx_by_name.insert(sh.name.to_ascii_lowercase(), si);
        let mut by_col: HashMap<u32, Vec<u32>> = HashMap::new();
        for &addr in sh.formulas.keys() {
            let id = nodes.len();
            nodes.push((si, addr));
            node_id.insert((si, addr), id);
            by_col.entry(addr.col).or_default().push(addr.row);
        }
        for rows in by_col.values_mut() {
            rows.sort_unstable();
        }
        by_sheet_col.push(by_col);
    }

    if nodes.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut indegree = vec![0usize; nodes.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut hits = Vec::new();
    let mut unique_deps: HashSet<usize> = HashSet::new();

    for (id, &(si, addr)) in nodes.iter().enumerate() {
        let sh = sheets[si];
        let Some(expr) = sh.formulas.get(&addr) else {
            continue;
        };
        let (cell_deps, range_deps) = collect_formula_deps_qualified(expr, sh);
        unique_deps.clear();
        for (sname, c) in cell_deps {
            if let Some(&target_si) = sheet_idx_by_name.get(&sname) {
                if let Some(&dep_id) = node_id.get(&(target_si, c)) {
                    unique_deps.insert(dep_id);
                }
            }
        }
        for (sname, r) in range_deps {
            if let Some(&target_si) = sheet_idx_by_name.get(&sname) {
                hits.clear();
                collect_range_hits(&by_sheet_col[target_si], r, &mut hits);
                for cand in hits.drain(..) {
                    if let Some(&dep_id) = node_id.get(&(target_si, cand)) {
                        unique_deps.insert(dep_id);
                    }
                }
            }
        }
        indegree[id] = unique_deps.len();
        for &dep_id in &unique_deps {
            dependents[dep_id].push(id);
        }
    }

    let mut ready = VecDeque::new();
    for (id, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            ready.push_back(id);
        }
    }

    let mut order_ids = Vec::with_capacity(nodes.len());
    let mut visited = vec![false; nodes.len()];
    while let Some(id) = ready.pop_front() {
        visited[id] = true;
        order_ids.push(id);
        for &child in &dependents[id] {
            indegree[child] = indegree[child].saturating_sub(1);
            if indegree[child] == 0 {
                ready.push_back(child);
            }
        }
    }

    let order = order_ids.into_iter().map(|id| nodes[id]).collect();
    let cycles = nodes
        .into_iter()
        .enumerate()
        .filter(|(id, _)| !visited[*id])
        .map(|(_, n)| n)
        .collect();
    (order, cycles)
}
