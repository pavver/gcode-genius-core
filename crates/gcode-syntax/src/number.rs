//! Reads a number the way the dialect's firmware does.
//!
//! The value is computed exactly (correctly rounded) on the fast path of up to
//! 15 significant digits and powers of ten up to 22; other numbers fall back to
//! the standard library parser.

use crate::Flags;
use crate::rules::NumberRules;
use gcode_db::syntax::{CommaInNumber, Exponent};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NumberRead {
    pub end: usize,
    pub value: f64,
    pub flags: Flags,
}

const POW10: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// Can a number start here (sign, digit, dot or a special value)?
pub(crate) fn starts_number(rules: &NumberRules, text: &[u8], at: usize) -> bool {
    match text.get(at) {
        Some(b'0'..=b'9' | b'.' | b'-') => true,
        Some(b'+') => rules.plus_sign,
        Some(_) => special_value(rules, text, at).is_some(),
        None => false,
    }
}

fn special_value(rules: &NumberRules, text: &[u8], at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    rules.special_values.iter().find_map(|name| {
        let candidate = rest.get(..name.len())?;
        let ends = rest
            .get(name.len())
            .is_none_or(|b| !b.is_ascii_alphanumeric());
        (candidate.eq_ignore_ascii_case(name) && ends).then_some(name.len())
    })
}

fn skip_spaces(text: &[u8], mut at: usize, enabled: bool) -> usize {
    while enabled && matches!(text.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at
}

struct Digits {
    mantissa: u64,
    /// Significant digits kept in `mantissa`.
    kept: u32,
    /// Power of ten to apply to `mantissa`.
    exp10: i32,
    any: bool,
}

impl Digits {
    fn push(&mut self, digit: u8, fraction: bool) {
        self.any = true;
        if self.mantissa == 0 && digit == 0 {
            if fraction {
                self.exp10 -= 1;
            }
            return;
        }
        if self.kept < 19 {
            self.mantissa = self.mantissa * 10 + u64::from(digit);
            self.kept += 1;
            if fraction {
                self.exp10 -= 1;
            }
        } else if !fraction {
            self.exp10 += 1;
        }
    }
}

/// Reads a number starting at `at`. Leading spaces are the caller's business.
pub(crate) fn read_number(rules: &NumberRules, text: &[u8], at: usize) -> NumberRead {
    let spaces = rules.spaces_inside;
    let mut flags = Flags::default();
    let mut i = at;
    let mut negative = false;
    match text.get(i) {
        Some(b'-') => {
            negative = true;
            i += 1;
        }
        Some(b'+') if rules.plus_sign => i += 1,
        _ => {}
    }
    i = skip_spaces(text, i, spaces);
    if let Some(len) = special_value(rules, text, i) {
        let name = &text[i..i + len];
        let value = if name.eq_ignore_ascii_case(b"nan") {
            f64::NAN
        } else {
            f64::INFINITY
        };
        return NumberRead {
            end: i + len,
            value: if negative { -value } else { value },
            flags: Flags::HAS_VALUE,
        };
    }

    let mut digits = Digits {
        mantissa: 0,
        kept: 0,
        exp10: 0,
        any: false,
    };
    let mut int_digits = false;
    let mut fraction = false;
    let mut fraction_digits = false;
    loop {
        match text.get(i) {
            Some(&b) if b.is_ascii_digit() => {
                digits.push(b - b'0', fraction);
                if fraction {
                    fraction_digits = true;
                } else {
                    int_digits = true;
                }
                i += 1;
            }
            Some(b'.') if !fraction => {
                fraction = true;
                i += 1;
            }
            Some(b',') if !fraction && rules.comma == CommaInNumber::DecimalSeparator => {
                fraction = true;
                i += 1;
            }
            Some(b',') if rules.comma == CommaInNumber::Error && digits.any => {
                flags.insert(Flags::BAD_NUMBER);
                break;
            }
            Some(b' ' | b'\t') if spaces => {
                let next = skip_spaces(text, i, true);
                if text
                    .get(next)
                    .is_some_and(|b| b.is_ascii_digit() || (*b == b'.' && !fraction))
                {
                    i = next;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    if !digits.any {
        flags.insert(Flags::NO_DIGITS);
    }
    if fraction && !int_digits && fraction_digits && !rules.leading_dot {
        flags.insert(Flags::BAD_NUMBER);
    }
    if fraction && int_digits && !fraction_digits && !rules.trailing_dot {
        flags.insert(Flags::BAD_NUMBER);
    }

    if digits.any
        && let Some((end, exponent)) = read_exponent(rules, text, i, fraction && !fraction_digits)
    {
        i = end;
        digits.exp10 = digits.exp10.saturating_add(exponent);
        flags.insert(Flags::EXPONENT);
    }

    let value = if digits.any {
        to_f64(&digits, text, at, i)
    } else {
        0.0
    };
    NumberRead {
        end: i,
        value: if negative { -value } else { value },
        flags: flags | Flags::HAS_VALUE,
    }
}

/// `e5`, `E-3` after the mantissa when the dialect reads exponents.
fn read_exponent(
    rules: &NumberRules,
    text: &[u8],
    at: usize,
    after_dot: bool,
) -> Option<(usize, i32)> {
    let allowed = match rules.exponent {
        Exponent::None => false,
        Exponent::Full => true,
        // RepRapFirmware: only an E directly after a digit.
        Exponent::EAfterDigit => !after_dot,
    };
    if !allowed || !matches!(text.get(at), Some(b'e' | b'E')) {
        return None;
    }
    let mut i = at + 1;
    let negative = match text.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let start = i;
    let mut value: i32 = 0;
    while let Some(&b) = text.get(i).filter(|b| b.is_ascii_digit()) {
        value = value.saturating_mul(10).saturating_add(i32::from(b - b'0'));
        i += 1;
    }
    (i > start).then_some((i, if negative { -value } else { value }))
}

fn to_f64(digits: &Digits, text: &[u8], start: usize, end: usize) -> f64 {
    if digits.mantissa == 0 {
        return 0.0;
    }
    let exp = digits.exp10;
    if digits.mantissa < (1 << 53) && exp.unsigned_abs() <= 22 {
        let m = digits.mantissa as f64;
        let p = POW10[exp.unsigned_abs() as usize];
        return if exp < 0 { m / p } else { m * p };
    }
    slow_parse(text, start, end)
}

/// The standard parser on the number without whitespace and sign; a decimal
/// comma (the only way a comma gets into the number) becomes a dot.
fn slow_parse(text: &[u8], start: usize, end: usize) -> f64 {
    let cleaned: String = text[start..end]
        .iter()
        .filter(|b| b.is_ascii_digit() || matches!(b, b'.' | b',' | b'e' | b'E' | b'-'))
        .map(|&b| if b == b',' { '.' } else { char::from(b) })
        .collect();
    let cleaned = cleaned.trim_start_matches('-');
    cleaned.parse::<f64>().unwrap_or(0.0)
}
