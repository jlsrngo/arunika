use crate::addr::{CellRef, RangeRef};
use crate::model::GridModel;
use crate::value::GridValue;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    LParen,
    RParen,
    Comma,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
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
    Range(Vec<GridValue>),
}

impl ArgVal {
    fn into_scalar(self) -> GridValue {
        match self {
            ArgVal::Scalar(v) => v,
            ArgVal::Range(mut v) => v.drain(..).next().unwrap_or(GridValue::Empty),
        }
    }

    fn as_number(&self) -> f64 {
        match self {
            ArgVal::Scalar(v) => to_num(v),
            ArgVal::Range(v) => v.first().map(to_num).unwrap_or(0.0),
        }
    }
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

fn to_bool(v: &GridValue) -> bool {
    match v {
        GridValue::Empty => false,
        GridValue::Bool(b) => *b,
        GridValue::Number(n) => *n != 0.0,
        GridValue::Text(s) => s.eq_ignore_ascii_case("true"),
    }
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    model: &'a GridModel,
    visiting: &'a mut HashSet<CellRef>,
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

    fn eval_cell(&mut self, addr: CellRef) -> Result<GridValue, String> {
        if let Some(expr) = self.model.formulas.get(&addr) {
            if self.visiting.contains(&addr) {
                return Err("#CIRC!".to_string());
            }
            self.visiting.insert(addr);
            let res = eval_formula_with_visiting(self.model, expr, self.visiting);
            self.visiting.remove(&addr);
            res
        } else {
            Ok(self.model.get_cell(addr))
        }
    }

    fn parse_cmp(&mut self) -> Result<ArgVal, String> {
        let left = self.parse_add()?;
        match self.peek().cloned() {
            Some(op @ (Tok::Eq | Tok::Ne | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge)) => {
                self.next();
                let right = self.parse_add()?;
                let lv = left.into_scalar();
                let rv = right.into_scalar();
                let res = match (&lv, &rv) {
                    (GridValue::Text(a), GridValue::Text(b)) => match op {
                        Tok::Eq => a.eq_ignore_ascii_case(b),
                        Tok::Ne => !a.eq_ignore_ascii_case(b),
                        Tok::Lt => a.as_ref() < b.as_ref(),
                        Tok::Le => a.as_ref() <= b.as_ref(),
                        Tok::Gt => a.as_ref() > b.as_ref(),
                        Tok::Ge => a.as_ref() >= b.as_ref(),
                        _ => false,
                    },
                    _ => {
                        let a = to_num(&lv);
                        let b = to_num(&rv);
                        match op {
                            Tok::Eq => (a - b).abs() < 1e-12,
                            Tok::Ne => (a - b).abs() >= 1e-12,
                            Tok::Lt => a < b,
                            Tok::Le => a <= b,
                            Tok::Gt => a > b,
                            Tok::Ge => a >= b,
                            _ => false,
                        }
                    }
                };
                Ok(ArgVal::Scalar(GridValue::Bool(res)))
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
        self.parse_primary()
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
            Some(Tok::Ident(name)) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next();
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
                        let mut vals = Vec::new();
                        for r in range.start.row..=range.end.row {
                            for c in range.start.col..=range.end.col {
                                vals.push(self.eval_cell(CellRef::new(r, c))?);
                            }
                        }
                        return Ok(ArgVal::Range(vals));
                    }
                    return Err("#REF!".to_string());
                }

                let addr = CellRef::parse(&name).ok_or_else(|| format!("#NAME? ({name})"))?;
                Ok(ArgVal::Scalar(self.eval_cell(addr)?))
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
                    ArgVal::Range(vs) => {
                        for v in vs {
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
                Ok(ArgVal::Scalar(GridValue::Number(nums.into_iter().sum())))
            }
            "AVERAGE" | "AVG" => {
                let nums = collect_nums(&args);
                if nums.is_empty() {
                    return Err("#DIV/0!".to_string());
                }
                let sum: f64 = nums.iter().sum();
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
            "COUNTA" => {
                let mut count = 0usize;
                for item in &args {
                    match item {
                        ArgVal::Scalar(v) if !v.is_empty() => count += 1,
                        ArgVal::Range(vs) => {
                            count += vs.iter().filter(|v| !v.is_empty()).count();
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
                        ArgVal::Range(vs) => {
                            for v in vs {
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
            _ => Err(format!("#NAME? ({upper})")),
        }
    }
}

fn eval_formula_with_visiting(
    model: &GridModel,
    expr: &str,
    visiting: &mut HashSet<CellRef>,
) -> Result<GridValue, String> {
    let toks = tokenize(expr)?;
    if toks.is_empty() {
        return Ok(GridValue::Empty);
    }
    let mut parser = Parser {
        toks: &toks,
        pos: 0,
        model,
        visiting,
    };
    Ok(parser.parse_cmp()?.into_scalar())
}

pub fn eval_formula(model: &GridModel, expr: &str) -> GridValue {
    let mut visiting = HashSet::new();
    match eval_formula_with_visiting(model, expr, &mut visiting) {
        Ok(v) => v,
        Err(err) => GridValue::Text(Arc::from(err)),
    }
}
