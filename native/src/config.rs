use super::*;
use std::cmp::Ordering;
fn int_range(k: &str) -> Option<(i128, i128)> {
    let bits = match k {
        "Byte" | "SByte" => 8,
        "Int16" | "UInt16" => 16,
        "Int32" | "UInt32" => 32,
        "Int64" | "UInt64" => 64,
        _ => return None,
    };
    Some(if k.starts_with('U') || k == "Byte" {
        (0, (1i128 << bits) - 1)
    } else {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    })
}
fn float_limit(k: &str) -> Option<&'static str> {
    match k {
        "Single" => Some("3.4028235e38"),
        "Double" => Some("1.7976931348623157e308"),
        "Decimal" => Some("79228162514264337593543950335"),
        _ => None,
    }
}
// Compare decimal significands without rounding through a binary float.
struct Decimal {
    sign: i8,
    power: i128,
    digits: String,
}
impl Decimal {
    fn parse(text: &str) -> Result<Self> {
        static VALID: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[Ee][+-]?[0-9]+)?$").unwrap()
        });
        ensure!(
            VALID.is_match(text),
            "Enter a number using a decimal point."
        );
        let unsigned = text.trim_start_matches(['-', '+']);
        let (base, e) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        let exp = e.parse::<i64>().context("Invalid number.")? as i128;
        let parts = base.replace('.', "");
        let significant = parts.trim_start_matches('0');
        let digits = significant.trim_end_matches('0').to_owned();
        let sign = if digits.is_empty() {
            0
        } else if text.starts_with('-') {
            -1
        } else {
            1
        };
        let power = exp + base.find('.').unwrap_or(base.len()) as i128
            - (parts.len() - significant.len()) as i128;
        Ok(Self {
            sign,
            power,
            digits,
        })
    }
    fn abs_cmp(&self, b: &Self) -> Ordering {
        (self.sign.abs(), self.power, &self.digits).cmp(&(b.sign.abs(), b.power, &b.digits))
    }
    fn le(&self, b: &Self) -> bool {
        if self.sign != b.sign {
            return self.sign < b.sign;
        }
        match self.sign {
            0 => true,
            1 => !self.abs_cmp(b).is_gt(),
            _ => !self.abs_cmp(b).is_lt(),
        }
    }
}
fn number(kind: &str, s: &str) -> Result<Decimal> {
    if let Some((lo, hi)) = int_range(kind) {
        let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
        ensure!(
            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
            "Enter a whole number."
        );
        ensure!(
            s.parse::<i128>().is_ok_and(|n| (lo..=hi).contains(&n)),
            "Enter a value from {lo} to {hi}."
        );
    }
    let n = Decimal::parse(s)?;
    if let Some(limit) = float_limit(kind) {
        ensure!(
            !n.abs_cmp(&Decimal::parse(limit)?).is_gt(),
            "Number is too large."
        );
    }
    Ok(n)
}
fn validate_parts(
    kind: &str,
    choices: &[&str],
    flags: bool,
    limits: Option<(&str, &str)>,
    value: &str,
) -> Result<()> {
    ensure!(!value.contains(['\r', '\n', '\0']), "Use a single line.");
    ensure!(value.trim() == value, "Remove spaces at the start or end.");
    if !choices.is_empty() {
        let ok = |v: &str| choices.contains(&v);
        ensure!(
            if flags {
                value.split(',').all(|x| ok(x.trim()))
            } else {
                ok(value)
            },
            "Choose a listed value."
        );
    } else if kind == "Boolean" {
        ensure!(
            value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false"),
            "Expected true or false."
        );
        return Ok(());
    } else if kind == "String" {
        return Ok(());
    } else {
        ensure!(
            int_range(kind).is_some() || float_limit(kind).is_some(),
            "Unknown type."
        );
    }
    if int_range(kind).is_some() || float_limit(kind).is_some() {
        let v = number(kind, value)?;
        if let Some((lo, hi)) = limits {
            ensure!(
                number(kind, lo)?.le(&v) && v.le(&number(kind, hi)?),
                "Enter a value from {lo} to {hi}."
            );
        }
    }
    Ok(())
}
fn validate(f: &V, value: &str) -> Result<()> {
    let kind = txt(&f["kind"]);
    let raw_choices = f.get("choices").and_then(V::as_array);
    let choices: Vec<&str> = raw_choices
        .into_iter()
        .flatten()
        .map(txt)
        .collect();
    let limits = f["limits"]
        .as_array()
        .filter(|a| a.len() >= 2)
        .map(|a| (txt(&a[0]), txt(&a[1])));
    validate_parts(kind, &choices, f["flags"] == true, limits, value)
}
fn title(s: &str) -> String {
    if s.is_ascii() {
        let b = s.as_bytes();
        let mut out = String::with_capacity(b.len() + 4);
        let mut prev = b' ';
        for i in 0..b.len() {
            let c = b[i];
            if c.is_ascii_uppercase()
                && (prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase()
                        && b.get(i + 1).is_some_and(u8::is_ascii_lowercase)))
            {
                out.push(' ');
            }
            out.push(if c == b'_' { ' ' } else { c as char });
            prev = c;
        }
        return out;
    }
    let mut chars = s.chars().peekable();
    let mut out = String::with_capacity(s.len());
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if c.is_ascii_uppercase()
            && (prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase()
                    && chars.peek().is_some_and(char::is_ascii_lowercase)))
        {
            out.push(' ');
        }
        out.push(if c == '_' { ' ' } else { c });
        prev = c;
    }
    out
}
fn scan<'a>(text: &'a str) -> V {
    let est = (text.len() / 48).min(512);
    let mut fields = Vec::with_capacity(est);
    let mut skipped = 0usize;
    let mut seen: HashSet<(&'a str, &'a str)> = HashSet::with_capacity(est);
    let mut section: &'a str = "";
    let mut comments: Vec<&'a str> = Vec::with_capacity(8);
    let mut desc = String::new();
    let mut choices: Vec<&'a str> = Vec::new();

    let mut process_line = |i: usize, start: usize, line: &'a str| -> bool {
        let body = line.trim_end_matches(['\r', '\n']);
        let s = body.trim();
        if s.starts_with('#') {
            comments.push(s);
            return true;
        }
        if let Some(header) = s.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            section = header.trim();
        } else if !s.is_empty() && !s.starts_with(';') {
            if let Some((name, raw)) = body.split_once('=') {
                let key = name.trim();
                if !seen.insert((section, key)) {
                    fields.clear();
                    skipped += 1;
                    return false;
                }
                let mut kind = "";
                let mut default = None;
                let mut acceptable = None;
                let mut range = None;
                let mut flags = false;
                desc.clear();
                for c in comments.drain(..) {
                    if let Some(v) = c.strip_prefix("##") {
                        if !desc.is_empty() {
                            desc.push(' ');
                        }
                        desc.push_str(v.trim());
                    } else if c.starts_with("# Multiple values") {
                        flags = true;
                    } else if let Some((k, v)) = c[1..].split_once(':') {
                        match k.trim() {
                            "Setting type" => kind = v.trim(),
                            "Default value" => default = Some(v.trim()),
                            "Acceptable values" => acceptable = Some(v.trim()),
                            "Acceptable value range" => range = Some(v.trim()),
                            _ => {}
                        }
                    }
                }
                choices.clear();
                if let Some(x) = acceptable {
                    choices.extend(x.split(',').map(str::trim));
                }
                let mut limits_pair = None;
                let mut bad_limits = false;
                if let Some(s) = range {
                    let mut parts = s.strip_prefix("From ").unwrap_or(s).split(" to ");
                    match (parts.next(), parts.next(), parts.next()) {
                        (Some(lo), Some(hi), None)
                            if int_range(kind).is_some() || float_limit(kind).is_some() =>
                        {
                            limits_pair = Some((lo, hi));
                        }
                        _ => bad_limits = true,
                    }
                }
                if key.is_empty()
                    || section.is_empty()
                    || body.contains('\0')
                    || kind.is_empty()
                    || choices.contains(&"")
                    || (flags && choices.is_empty())
                    || bad_limits
                {
                    skipped += 1;
                    return true;
                }
                let value = raw.trim();
                if validate_parts(kind, &choices, flags, limits_pair, value).is_err() {
                    skipped += 1;
                    return true;
                }
                let valid_default = default
                    .filter(|&x| validate_parts(kind, &choices, flags, limits_pair, x).is_ok());
                let slider = int_range(kind).is_some()
                    && limits_pair.is_some_and(|(lo, hi)| {
                        lo.parse::<i64>().is_ok_and(|n| n.unsigned_abs() < 1 << 30)
                            && hi.parse::<i64>().is_ok_and(|n| n.unsigned_abs() < 1 << 30)
                    });
                let desc_trimmed = desc.trim();
                let cap = 7
                    + usize::from(!desc_trimmed.is_empty())
                    + usize::from(!choices.is_empty())
                    + usize::from(flags)
                    + usize::from(limits_pair.is_some())
                    + usize::from(slider)
                    + usize::from(valid_default.is_some());
                let mut field = Map::with_capacity(cap);
                field.insert("index".to_owned(), V::from(i));
                field.insert("section".to_owned(), V::String(section.to_owned()));
                field.insert("key".to_owned(), V::String(key.to_owned()));
                field.insert("title".to_owned(), V::String(title(key)));
                field.insert("value".to_owned(), V::String(value.to_owned()));
                field.insert("kind".to_owned(), V::String(kind.to_owned()));
                field.insert(
                    "start".to_owned(),
                    V::from(start + body.len() - raw.trim_start().len()),
                );
                if !desc_trimmed.is_empty() {
                    field.insert("description".to_owned(), V::String(desc_trimmed.to_owned()));
                }
                if !choices.is_empty() {
                    field.insert(
                        "choices".to_owned(),
                        V::Array(choices.iter().map(|&c| V::String(c.to_owned())).collect()),
                    );
                }
                if flags {
                    field.insert("flags".to_owned(), V::Bool(true));
                }
                if let Some((lo, hi)) = limits_pair {
                    field.insert(
                        "limits".to_owned(),
                        V::Array(vec![V::String(lo.to_owned()), V::String(hi.to_owned())]),
                    );
                }
                if slider {
                    field.insert("slider".to_owned(), V::Bool(true));
                }
                if let Some(x) = valid_default {
                    field.insert("default".to_owned(), V::String(x.to_owned()));
                }
                fields.push(V::Object(field));
            } else {
                skipped += 1;
            }
        }
        comments.clear();
        true
    };

    let has_special_breaks = text
        .as_bytes()
        .iter()
        .any(|&b| b >= 0x80 || matches!(b, 0x0b | 0x0c | 0x1c..=0x1e));
    if !has_special_breaks {
        let bytes = text.as_bytes();
        let mut pos = 0;
        let mut i = 0;
        while pos < bytes.len() {
            let start = pos;
            while pos < bytes.len() && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
                pos += 1;
            }
            if pos < bytes.len() {
                if bytes[pos] == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
                    pos += 2;
                } else {
                    pos += 1;
                }
            }
            if !process_line(i, start, &text[start..pos]) {
                break;
            }
            i += 1;
        }
    } else {
        let mut offset = 0;
        for (i, line) in text
            .split_inclusive([
                '\r', '\n', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}',
                '\u{2029}',
            ])
            .enumerate()
        {
            let start = offset;
            offset += line.len();
            if line == "\n" && text[..start].ends_with('\r') {
                continue;
            }
            if !process_line(i, start, line) {
                break;
            }
        }
    }

    let mut data = Map::with_capacity(4);
    data.insert("skipped".to_owned(), V::from(skipped));
    data.insert("fields".to_owned(), V::Array(fields));
    V::Object(data)
}
fn render(text: &str, fields: &V, changes: &V) -> Result<String> {
    let mut out = text.to_owned();
    for f in arr(fields)?.iter().rev() {
        if let Some(v) = changes[f["index"].to_string()].as_str() {
            validate(f, v)?;
            let pos = f["start"].as_u64().context("Invalid field")? as usize;
            out.replace_range(pos..pos + txt(&f["value"]).len(), v);
        }
    }
    Ok(out)
}
pub fn handle(m: &mut Manager, q: &V) -> Result<V> {
    let name = txt(&q["key"]);
    safe(name)?;
    ensure!(
        !name.contains('/') && name.ends_with(".cfg"),
        "Invalid config filename"
    );
    let rel = format!("{CONFIG}{name}");
    let bytes = fs::read(m.path(&rel)?)?;
    let hash = sha(&bytes);
    let raw = std::str::from_utf8(&bytes)?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut data = scan(text);
    if q["op"] == "config" {
        data["text"] = json!(text);
        data["hash"] = json!(hash);
        return Ok(data);
    }
    ensure!(
        q["hash"] == hash,
        "File changed while installing. Retry the import: {rel}"
    );
    let draft = if let Some(s) = q["raw"].as_str() {
        if s == text.replace("\r\n", "\n").replace('\r', "\n") {
            text.to_owned()
        } else if text.contains("\r\n") {
            s.replace('\n', "\r\n")
        } else {
            s.to_owned()
        }
    } else {
        render(text, &data["fields"], &q["changes"])?
    };
    if q["op"] == "draft" {
        return Ok(json!(draft));
    }
    if draft != text {
        let mut output = raw.as_bytes()[..raw.len() - text.len()].to_vec();
        output.extend_from_slice(draft.as_bytes());
        let mut changes = Files::new();
        changes.insert(rel.clone(), m.blob(&output)?);
        let mut observed = Files::new();
        observed.insert(rel, json!(hash));
        m.commit(changes, observed, Files::new())?;
    }
    Ok(V::Null)
}
pub fn error(q: &V) -> V {
    json!(
        validate(&q["field"], txt(&q["value"]))
            .err()
            .map(|e| e.to_string())
    )
}

#[test]
fn lossless() {
    let text = "[Test]\r\n# Setting type: UInt64\r\nSize = 18446744073709551615  \r\nUnknown = p\n";
    let d = scan(text);
    assert_eq!(d["skipped"], 1);
    let f = &d["fields"][0];
    assert!(validate(f, "18446744073709551616").is_err());
    let changes = json!({f["index"].to_string():"15"});
    assert_eq!(
        render(text, &d["fields"], &changes).unwrap(),
        text.replace("18446744073709551615", "15")
    );
    assert_eq!(scan(&(text.to_string() + "Size=x"))["fields"], json!([]));
}
