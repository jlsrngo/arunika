use crate::value::GridValue;

pub fn format_value(value: &GridValue, format_code: &str) -> String {
    let code = format_code.trim();
    if code.is_empty() || code.eq_ignore_ascii_case("General") || code == "@" {
        return value.as_display_string();
    }

    let sections = split_sections(code);
    match value {
        GridValue::Empty => String::new(),
        GridValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        GridValue::Text(s) => {
            if sections.len() >= 4 {
                apply_text_section(sections[3], s)
            } else {
                s.to_string()
            }
        }
        GridValue::Number(n) => {
            let num = *n;
            let (section, is_explicit_neg) = if num > 0.0 {
                (sections[0], false)
            } else if num < 0.0 {
                if sections.len() >= 2 {
                    (sections[1], true)
                } else {
                    (sections[0], false)
                }
            } else if sections.len() >= 3 {
                (sections[2], false)
            } else {
                (sections[0], false)
            };
            format_number_section(num, section, is_explicit_neg)
        }
    }
}

fn split_sections(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, ch) in code.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if ch == ';' && !in_quotes {
            out.push(&code[start..i]);
            start = i + 1;
        }
    }
    out.push(&code[start..]);
    out
}

fn apply_text_section(section: &str, text: &str) -> String {
    let cleaned = strip_tokens(section);
    if cleaned.contains('@') {
        cleaned.replace('@', text)
    } else {
        text.to_string()
    }
}

fn strip_tokens(section: &str) -> String {
    let mut out = String::with_capacity(section.len());
    let mut chars = section.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '[' => {
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            }
            '_' | '*' => {
                chars.next();
            }
            '\\' => {
                if let Some(c) = chars.next() {
                    out.push(c);
                }
            }
            '"' => {
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    out.push(c);
                }
            }
            _ => out.push(ch),
        }
    }
    out
}

fn is_date_or_time_format(clean: &str) -> bool {
    let lower = clean.to_ascii_lowercase();
    lower.contains("yyyy")
        || lower.contains("yy")
        || lower.contains("dd")
        || lower.contains("hh")
        || lower.contains("ss")
        || (lower.contains('m') && (lower.contains('d') || lower.contains('y') || lower.contains('h') || lower.contains('s')))
}

fn format_number_section(num: f64, raw_section: &str, explicit_neg_section: bool) -> String {
    let clean = strip_tokens(raw_section);
    if clean.trim().eq_ignore_ascii_case("General") {
        return GridValue::Number(num).as_display_string();
    }
    if is_date_or_time_format(&clean) {
        return format_excel_datetime(num, &clean);
    }

    let is_percent = clean.contains('%');
    let mut scaled = if is_percent { num * 100.0 } else { num };
    let negative = scaled < 0.0;
    if negative && (explicit_neg_section || clean.starts_with('(')) {
        scaled = scaled.abs();
    } else if negative {
        scaled = scaled.abs();
    }

    let first_ph = clean.find(['0', '#', '?']);
    let last_ph = clean.rfind(['0', '#', '?']);
    let (Some(start_ph), Some(end_ph)) = (first_ph, last_ph) else {
        return clean;
    };

    let prefix = &clean[..start_ph];
    let pattern = &clean[start_ph..=end_ph];
    let suffix = &clean[end_ph + 1..];

    let has_grouping = pattern.contains(',');
    let (int_pat, dec_pat) = match pattern.split_once('.') {
        Some((a, b)) => (a, b),
        None => (pattern, ""),
    };

    let dec_places = dec_pat.chars().filter(|c| *c == '0' || *c == '#').count();
    let min_int_digits = int_pat.chars().filter(|c| *c == '0').count();

    let factor = 10f64.powi(dec_places as i32);
    let rounded = (scaled * factor).round() / factor;
    let formatted_raw = format!("{rounded:.dec_places$}");
    let (int_part, dec_part) = match formatted_raw.split_once('.') {
        Some((a, b)) => (a, b),
        None => (formatted_raw.as_str(), ""),
    };

    let mut int_str = if int_part == "0" && min_int_digits == 0 && dec_places > 0 {
        String::new()
    } else if int_part.len() < min_int_digits {
        format!("{}{}", "0".repeat(min_int_digits - int_part.len()), int_part)
    } else {
        int_part.to_string()
    };

    if has_grouping && int_str.len() > 3 {
        int_str = insert_thousands_commas(&int_str);
    }

    let mut num_body = int_str;
    if !dec_pat.is_empty() {
        let mut trimmed_dec = dec_part.to_string();
        let min_dec = dec_pat.chars().filter(|c| *c == '0').count();
        while trimmed_dec.len() > min_dec && trimmed_dec.ends_with('0') {
            trimmed_dec.pop();
        }
        if !trimmed_dec.is_empty() {
            num_body.push('.');
            num_body.push_str(&trimmed_dec);
        }
    }

    let sign = if negative && !explicit_neg_section {
        "-"
    } else {
        ""
    };
    format!("{sign}{prefix}{num_body}{suffix}")
}

fn insert_thousands_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub(crate) fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

pub(crate) fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub(crate) fn ymd_to_excel_serial(year: i32, month: i64, day: i64) -> Option<i64> {
    let adjusted_year = if (0..=1899).contains(&year) {
        year + 1900
    } else {
        year
    };
    if !(0..=9999).contains(&adjusted_year) {
        return None;
    }
    let total_months = (adjusted_year as i64) * 12 + (month - 1);
    let ny = total_months.div_euclid(12) as i32;
    let nm = (total_months.rem_euclid(12) + 1) as u32;
    let month_start = days_from_civil(ny, nm, 1);
    let mar_1_1900 = days_from_civil(1900, 3, 1);
    let month_base = if month_start >= mar_1_1900 {
        month_start + 25569
    } else {
        month_start + 25568
    };
    let serial = month_base + (day - 1);
    if !(0..=2958465).contains(&serial) {
        return None;
    }
    Some(serial)
}

pub(crate) fn serial_to_ymd(serial: i64) -> (i32, u32, u32) {
    if serial == 0 {
        return (1900, 1, 0);
    }
    if serial == 60 {
        return (1900, 2, 29);
    }
    let adjusted = if serial > 60 { serial - 1 } else { serial };
    let z = adjusted + 2415020;
    let a = z + 32044;
    let b = (4 * a + 3) / 146097;
    let c = a - (146097 * b) / 4;
    let d = (4 * c + 3) / 1461;
    let e = c - (1461 * d) / 4;
    let m = (5 * e + 2) / 153;
    let day = (e - (153 * m + 2) / 5 + 1) as u32;
    let month = (m + 3 - 12 * (m / 10)) as u32;
    let year = (100 * b + d - 4800 + (m / 10)) as i32;
    (year, month, day)
}

fn format_excel_datetime(serial: f64, clean: &str) -> String {
    if serial < 0.0 {
        return "#NUM!".to_string();
    }
    let days = serial.floor() as i64;
    let frac = serial - (days as f64);
    let total_secs = (frac * 86400.0).round() as u32;
    let hour = (total_secs / 3600) % 24;
    let min = (total_secs % 3600) / 60;
    let sec = total_secs % 60;
    let (year, month, day) = serial_to_ymd(days);

    let mut out = clean.to_string();
    let pairs = [
        ("yyyy", format!("{year:04}")),
        ("YYYY", format!("{year:04}")),
        ("yy", format!("{:02}", year.rem_euclid(100))),
        ("YY", format!("{:02}", year.rem_euclid(100))),
        ("dd", format!("{day:02}")),
        ("DD", format!("{day:02}")),
        ("hh", format!("{hour:02}")),
        ("HH", format!("{hour:02}")),
        ("mm", format!("{month:02}")),
        ("MM", format!("{month:02}")),
        ("ss", format!("{sec:02}")),
        ("SS", format!("{sec:02}")),
    ];

    let has_time = clean.contains(':');
    for (pat, val) in pairs {
        if (pat == "mm" || pat == "MM") && has_time && !clean.to_ascii_lowercase().contains("yyyy") {
            out = out.replace(pat, &format!("{min:02}"));
        } else {
            out = out.replace(pat, &val);
        }
    }
    if has_time && clean.to_ascii_lowercase().contains("yyyy") {
        if let Some(colon_idx) = out.find(':') {
            let after = &out[colon_idx + 1..];
            if let Some(replaced) = after.strip_prefix(&format!("{month:02}")) {
                out = format!("{}:{}{}", &out[..colon_idx], format!("{min:02}"), replaced);
            }
        }
    }
    out
}
