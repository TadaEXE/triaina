//! Width constraints are solved separately from electrical connectivity.
use super::ast::{Expr, Slice};
use crate::common::{
    diagnostic::{Diagnostic, DiagnosticCode as Code},
    span::Span,
};
use std::collections::BTreeMap;
pub(super) type Bus = usize;
pub(super) type LaneLinks = Vec<(Bus, Vec<(Bus, usize)>)>;
pub(super) type Params = BTreeMap<String, Bus>;
pub(super) type Result<T> = std::result::Result<T, Diagnostic>;

pub(super) fn error(span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error(Code::Wiring, span, msg)
}
pub(super) const MAX_LANES: usize = 1_000_000;

#[derive(Default)]
pub(super) struct Groups(Vec<usize>);
impl Groups {
    pub fn add(&mut self) -> usize {
        let i = self.0.len();
        self.0.push(i);
        i
    }
    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    pub fn merge(&mut self, a: usize, b: usize) {
        let a = self.root(a);
        let b = self.root(b);
        self.0[a] = b;
    }
}

#[derive(Default)]
pub(super) struct Widths {
    pub equal: Groups,
    known: Vec<Option<usize>>,
    origins: Vec<Span>,
}

impl Widths {
    pub fn bus(&mut self, span: Span) -> Bus {
        self.known.push(None);
        self.origins.push(span);
        self.equal.add()
    }
    pub fn count(&self) -> usize {
        self.known.len()
    }
    pub fn get(&mut self, i: Bus) -> Option<usize> {
        self.known[self.equal.root(i)]
    }
    pub fn fix(&mut self, i: Bus, n: usize, span: Span) -> Result<()> {
        if n == 0 || n > MAX_LANES {
            return Err(Diagnostic::error(
                Code::Width,
                span,
                format!("Invalid or oversized width {n}"),
            ));
        }
        let root = self.equal.root(i);
        if let Some(old) = self.known[root]
            && old != n
        {
            return Err(Diagnostic::error(
                Code::Width,
                span,
                format!("Width mismatch: {old} and {n}"),
            ));
        }
        self.known[root] = Some(n);
        Ok(())
    }
    pub fn unify(&mut self, a: Bus, b: Bus, s: Span) -> Result<()> {
        if let Some(n) = self.get(a) {
            self.fix(b, n, s)?
        }
        self.equal.merge(a, b);
        Ok(())
    }
    pub fn require(&mut self, i: Bus) -> Result<usize> {
        self.get(i)
            .ok_or_else(|| Diagnostic::error(Code::Width, self.origins[i], "Unresolved width"))
    }
}

// Exact checked rational arithmetic for compile-time expressions.
pub(super) fn rational(
    expr: &Expr,
    params: &Params,
    widths: &mut Widths,
    s: Span,
) -> Result<Option<(i128, i128)>> {
    match expr {
        Expr::Number(n) => Ok(Some((i128::from(*n), 1))),
        Expr::Param(p) => {
            let bus = params
                .get(p)
                .ok_or_else(|| error(s, format!("Unknown parameter #{p}")))?;
            Ok(widths.get(*bus).map(|w| (w as i128, 1)))
        }
        Expr::Binary(a, op, b) => {
            let (Some((a, b)), Some((c, d))) = (
                rational(a, params, widths, s)?,
                rational(b, params, widths, s)?,
            ) else {
                return Ok(None);
            };
            let overflow = || error(s, "Numeric expression exceeds supported precision");
            let (n, d) = match op {
                '+' => (
                    a.checked_mul(d)
                        .and_then(|v| v.checked_add(c.checked_mul(b)?)),
                    b.checked_mul(d),
                ),
                '-' => (
                    a.checked_mul(d)
                        .and_then(|v| v.checked_sub(c.checked_mul(b)?)),
                    b.checked_mul(d),
                ),
                '*' => (a.checked_mul(c), b.checked_mul(d)),
                _ if c == 0 => return Err(error(s, "Division by zero")),
                _ => (a.checked_mul(d), b.checked_mul(c)),
            };
            let (mut n, mut d) = (n.ok_or_else(overflow)?, d.ok_or_else(overflow)?);
            if d < 0 {
                n = n.checked_neg().ok_or_else(overflow)?;
                d = d.checked_neg().ok_or_else(overflow)?;
            }
            let (mut x, mut y) = (n.unsigned_abs(), d as u128);
            while y != 0 {
                (x, y) = (y, x % y);
            }
            Ok(Some((n / x as i128, d / x as i128)))
        }
    }
}

pub(super) fn integer(e: &Expr, p: &Params, w: &mut Widths, s: Span) -> Result<Option<i64>> {
    rational(e, p, w, s)?
        .map(|(n, d)| {
            if d != 1 {
                return Err(error(s, "Expected integer"));
            }
            i64::try_from(n).map_err(|_| error(s, "Integer out of range"))
        })
        .transpose()
}

pub(super) enum Operation {
    Width(Bus, Expr),
    Concat(Bus, Vec<Bus>),
    Slice(Bus, Bus, Slice),
    Repeat(Bus, Bus, Expr),
    Assert(Expr, String, Expr),
}
pub(super) struct Constraint(pub Span, pub Params, pub Operation);

impl Constraint {
    /// Return false until all operands are known. Mapping indices use written order.
    pub fn apply(&self, w: &mut Widths, links: &mut LaneLinks) -> Result<bool> {
        let Self(s, p, op) = self;
        let s = *s;
        macro_rules! known {
            ($v:expr) => {
                match $v {
                    Some(n) => n,
                    None => return Ok(false),
                }
            };
        }
        let (out, parts) = match op {
            Operation::Width(bus, expr) => {
                let n = known!(integer(expr, p, w, s)?);
                w.fix(
                    *bus,
                    usize::try_from(n).map_err(|_| error(s, "Invalid width"))?,
                    s,
                )?;
                return Ok(true);
            }
            Operation::Assert(a, op, b) => {
                let (a, b) = (known!(rational(a, p, w, s)?), known!(rational(b, p, w, s)?));
                let (Some(x), Some(y)) = (a.0.checked_mul(b.1), b.0.checked_mul(a.1)) else {
                    return Err(error(s, "Comparison overflow"));
                };
                if !match op.as_str() {
                    "==" => x == y,
                    "!=" => x != y,
                    "<" => x < y,
                    ">" => x > y,
                    "<=" => x <= y,
                    _ => x >= y,
                } {
                    return Err(error(s, "Compile-time assertion failed"));
                }
                return Ok(true);
            }
            Operation::Concat(out, items) => {
                let mut v = vec![];
                for &id in items {
                    let n = known!(w.get(id));
                    if v.len() + n > MAX_LANES {
                        return Err(error(s, "Concatenation too wide"));
                    }
                    v.extend((0..n).map(|i| (id, i)));
                }
                (out, v)
            }
            Operation::Repeat(out, id, count) => {
                let n = known!(w.get(*id));
                let times = known!(integer(count, p, w, s)?);
                let len = usize::try_from(times)
                    .ok()
                    .and_then(|t| t.checked_mul(n))
                    .filter(|&t| t <= MAX_LANES)
                    .ok_or_else(|| error(s, "Invalid repetition count"))?;
                if len == 0 {
                    let root = w.equal.root(*out);
                    if w.known[root].is_some() {
                        return Err(error(s, "Empty vector"));
                    }
                    w.known[root] = Some(0);
                    return Ok(true);
                }
                (out, (0..len).map(|i| (*id, i % n)).collect())
            }
            Operation::Slice(out, id, slice) => {
                let n = known!(w.get(*id)) as i64;
                let norm = |i: i64| if i < 0 { n + i } else { i };
                let mut parts = vec![];
                match slice {
                    Slice::Index(e) => {
                        let i = norm(known!(integer(e, p, w, s)?));
                        if !(0..n).contains(&i) {
                            return Err(error(s, "Index out of bounds"));
                        }
                        parts.push((*id, (n - 1 - i) as usize));
                    }
                    Slice::Range(start, end, step) => {
                        let step = if let Some(e) = step {
                            known!(integer(e, p, w, s)?)
                        } else {
                            1
                        };
                        if step == 0 {
                            return Err(error(s, "Zero slice step"));
                        }
                        let (lo, hi) = if step > 0 { (0, n) } else { (-1, n - 1) };
                        let mut i = if let Some(e) = start {
                            norm(known!(integer(e, p, w, s)?)).clamp(lo, hi)
                        } else if step > 0 {
                            lo
                        } else {
                            hi
                        };
                        let stop = if let Some(e) = end {
                            norm(known!(integer(e, p, w, s)?)).clamp(lo, hi)
                        } else if step > 0 {
                            hi
                        } else {
                            lo
                        };
                        while if step > 0 { i < stop } else { i > stop } {
                            parts.push((*id, (n - 1 - i) as usize));
                            i = i.saturating_add(step);
                        }
                        parts.reverse();
                    }
                }
                (out, parts)
            }
        };
        w.fix(*out, parts.len(), s)?;
        links.push((*out, parts));
        Ok(true)
    }
}

pub(super) fn constant(expr: &Expr, span: Span) -> Result<u32> {
    integer(expr, &Params::new(), &mut Widths::default(), span)?
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| error(span, "Expected a nonnegative 32-bit integer"))
}
