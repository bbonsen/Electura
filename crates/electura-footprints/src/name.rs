//! Parsing of the dimension tokens KiCad footprint names are built from.

/// A plain decimal number: digits with at most one point, nothing else (`1.27`, `10`, `0.5`).
pub(crate) fn number(s: &str) -> Option<f64> {
    if s.is_empty() || s.len() > 8 || !s.bytes().all(|c| c.is_ascii_digit() || c == b'.') || s.bytes().filter(|c| *c == b'.').count() > 1 {
        return None;
    }
    if s.starts_with('.') || s.ends_with('.') {
        return None;
    }
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

/// A pin count: digits only, 1 to 400.
pub(crate) fn count(s: &str) -> Option<usize> {
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|n| (1..=400).contains(n))
}

/// `P1.27mm` with prefix `P` → 1.27. The number must be positive.
pub(crate) fn mm(token: &str, prefix: &str) -> Option<f64> {
    number(token.strip_prefix(prefix)?.strip_suffix("mm")?).filter(|v| *v > 0.0)
}

/// `3.9x4.9mm` → (3.9, 4.9), with an optional prefix (`EP3.35x3.35mm`).
pub(crate) fn mm2(token: &str, prefix: &str) -> Option<(f64, f64)> {
    let (a, b) = token.strip_prefix(prefix)?.strip_suffix("mm")?.split_once('x')?;
    Some((number(a).filter(|v| *v > 0.0)?, number(b).filter(|v| *v > 0.0)?))
}

/// Whether two dimensions from a name are the same value.
pub(crate) fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}
