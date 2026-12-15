//! Decimal annuities and fixed-asset calculations for worksheets and other hosts.
//! Cash flows use opposite signs for receipts and payments. No intermediate
//! payment is rounded to a currency's display precision.
use crate::formula::{Error, Number, Result};
use rust_decimal::{prelude::ToPrimitive, Decimal as D, RoundingStrategy};

pub const MAX_PERIODS: u32 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Payment,
    Interest,
    Principal,
    FutureValue,
    PresentValue,
    StraightLine,
    Round,
}

impl Function {
    /// Names are already uppercased by the formula parser.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "PMT" | "ПЛТ" => Self::Payment,
            "IPMT" | "ПРПЛТ" => Self::Interest,
            "PPMT" | "ОСПЛТ" => Self::Principal,
            "FV" | "БС" => Self::FutureValue,
            "PV" | "ПС" => Self::PresentValue,
            "SLN" | "АПЛ" => Self::StraightLine,
            "ROUND" | "ОКРУГЛ" => Self::Round,
            _ => return None,
        })
    }

    pub fn arity(self) -> (usize, usize) {
        match self {
            Self::Round => (2, 2),
            Self::StraightLine => (3, 3),
            Self::Interest | Self::Principal => (4, 6),
            _ => (3, 5),
        }
    }

    /// Supply zero for an omitted interior optional argument. A payment of
    /// zero in FV/PV represents a single sum without periodic contributions.
    pub fn evaluate(self, args: &[Number]) -> Result<Number> {
        let (min, max) = self.arity();
        if !(min..=max).contains(&args.len()) { return Err(Error::Syntax); }
        if self == Self::Round {
            return round(&args[0], &args[1]);
        }
        if self == Self::StraightLine {
            let mut answer = denomination(&args[0], &args[1])?;
            let life = integer(&args[2], 1, MAX_PERIODS)?;
            let basis = args[0].value.checked_sub(args[1].value).ok_or(Error::Limit)?;
            answer.value = div(basis, D::from(life))?;
            return Ok(answer);
        }

        let split = matches!(self, Self::Interest | Self::Principal);
        let term = if split { 2 } else { 1 };
        let rate = scalar(&args[0])?;
        if rate <= -D::ONE { return Err(Error::Limit); }
        let periods = integer(&args[term], 1, MAX_PERIODS)?;
        let period = if split { integer(&args[1], 1, periods)? } else { 1 };
        let due = args.get(term + 3).map(|v| integer(v, 0, 1)).transpose()?.unwrap_or(0) == 1;
        let zero = Number::scalar(D::ZERO);
        let first = &args[term + 1];
        let second = args.get(term + 2).unwrap_or(&zero);
        let mut answer = denomination(first, second)?;
        let plan = Annuity::new(rate, periods, due)?;
        let (a, b) = (first.value, second.value);
        answer.value = match self {
            Self::Payment => plan.payment(a, b)?,
            Self::Interest | Self::Principal => {
                let payment = plan.payment(a, b)?;
                let interest = plan.interest(a, b, payment, period)?;
                if self == Self::Interest { interest }
                else { payment.checked_sub(interest).ok_or(Error::Limit)? }
            }
            Self::FutureValue => plan.terminal(a, b, true)?,
            Self::PresentValue => plan.terminal(a, b, false)?,
            _ => unreachable!(),
        };
        Ok(answer)
    }
}

fn scalar(number: &Number) -> Result<D> {
    if number.plain() { Ok(number.value) } else { Err(Error::Unit) }
}

fn integer(number: &Number, min: u32, max: u32) -> Result<u32> {
    let value = scalar(number)?;
    if !value.fract().is_zero() { return Err(Error::Syntax); }
    value.to_u32().filter(|n| (min..=max).contains(n)).ok_or(Error::Limit)
}

/// Untyped constants adopt the unit and provenance of a typed cash flow.
fn denomination(a: &Number, b: &Number) -> Result<Number> {
    if a.plain() { return Ok(b.clone()); }
    if !b.plain() && (a.unit != b.unit || a.domain != b.domain) { return Err(Error::Unit); }
    Ok(a.clone())
}

fn add(a: D, b: D) -> Result<D> { a.checked_add(b).ok_or(Error::Limit) }
fn mul(a: D, b: D) -> Result<D> { a.checked_mul(b).ok_or(Error::Limit) }
fn div(a: D, b: D) -> Result<D> {
    if b.is_zero() { return Err(Error::Divide); }
    a.checked_div(b).ok_or(Error::Limit)
}

fn round(value: &Number, places: &Number) -> Result<Number> {
    let dp = scalar(places)?;
    if !dp.fract().is_zero() { return Err(Error::Syntax); }
    let dp = dp.to_i32().filter(|d| (-28..=28).contains(d)).ok_or(Error::Limit)?;
    let mut result = value.clone();
    let strategy = RoundingStrategy::MidpointAwayFromZero;
    result.value = if dp >= 0 {
        value.value.round_dp_with_strategy(dp as u32, strategy)
    } else {
        let factor = D::from(10u128.pow((-dp) as u32));
        // All left-of-point ties lie on whole numbers. Truncating first avoids
        // rounding a value just below a tie up to it during the division.
        let scaled = div(value.value.trunc(), factor)?;
        mul(scaled.round_dp_with_strategy(0, strategy), factor)?
    };
    Ok(result)
}

/// Sum 1 + x + ... + x^(n-1) by composing blocks of powers. In particular,
/// a tiny rate does not force subtraction of two nearly equal cash balances.
fn series(x: D, mut n: u32) -> Result<D> {
    if x == D::ONE { return Ok(D::from(n)); }
    let (mut power, mut block, mut sum) = (x, D::ONE, D::ZERO);
    while n != 0 {
        if n & 1 == 1 { sum = add(block, mul(power, sum)?)?; }
        n >>= 1;
        if n != 0 {
            block = add(block, mul(power, block)?)?;
            power = mul(power, power)?;
        }
    }
    Ok(sum)
}

/// Apply a contracting factor in chunks. Squaring a very small factor until
/// it rounds to zero before multiplying a large balance loses payable cents.
fn reduced(mut value: D, mut factor: D, mut n: u32) -> Result<D> {
    while n != 0 && !value.is_zero() {
        if factor < D::new(1, 7) {
            // Even Decimal::MAX reaches zero after at most nine such steps.
            value = mul(value, factor)?;
            n -= 1;
            continue;
        }
        if n & 1 == 1 { value = mul(value, factor)?; }
        n >>= 1;
        if n != 0 { factor = mul(factor, factor)?; }
    }
    Ok(value)
}

struct Annuity {
    rate: D,
    q: D,
    ratio: D,
    periods: u32,
    due: bool,
    factor: D,
}

impl Annuity {
    fn new(rate: D, periods: u32, due: bool) -> Result<Self> {
        let q = add(D::ONE, rate)?;
        let ratio = if q > D::ONE { div(D::ONE, q)? } else { q };
        if ratio.is_zero() { return Err(Error::Limit); }
        // For non-negative rates solve in present units. For negative rates
        // solve in future units. Both sums use a factor no greater than one.
        let mut factor = series(ratio, periods)?;
        if (rate >= D::ZERO) != due { factor = mul(factor, ratio)?; }
        Ok(Self { rate, q, ratio, periods, due, factor })
    }

    fn payment(&self, pv: D, fv: D) -> Result<D> {
        let (base, other) = if self.rate >= D::ZERO { (pv, fv) } else { (fv, pv) };
        let total = add(base, reduced(other, self.ratio, self.periods)?)?;
        div(-total, self.factor)
    }

    fn interest(&self, pv: D, fv: D, payment: D, period: u32) -> Result<D> {
        if self.rate.is_zero() || (self.due && period == 1) { return Ok(D::ZERO); }
        if period == 1 { return mul(-pv, self.rate); }
        let due = u32::from(self.due);
        let balance = if self.rate > D::ZERO {
            // Discount remaining payments back to the preceding accrual date.
            // This avoids magnifying the initial rounding error on long loans.
            let left = self.periods - period + 1;
            let payments = mul(payment, mul(self.ratio, series(self.ratio, left)?)?)?;
            -add(payments, reduced(fv, self.ratio, left + due)?)?
        } else {
            let paid = period - 1;
            let initial = reduced(pv, self.ratio, paid - due)?;
            add(initial, mul(payment, series(self.ratio, paid)?)?)?
        };
        mul(-balance, self.rate)
    }

    fn terminal(&self, payment: D, other: D, future: bool) -> Result<D> {
        if future == (self.rate <= D::ZERO) || self.rate.is_zero() {
            let sum = mul(payment, self.factor)?;
            return Ok(-add(sum, reduced(other, self.ratio, self.periods)?)?);
        }
        // Growth direction. Balance after n steps = initial balance plus
        // the first step's change times the geometric sum. A fixed balance
        // stays exact even if q^n would exceed the decimal range.
        let (base, rate, advance) = if future {
            (self.q, self.rate, self.due)
        } else {
            (div(D::ONE, self.q)?, div(-self.rate, self.q)?, !self.due)
        };
        let cash = if advance { mul(payment, base)? } else { payment };
        let change = add(mul(other, rate)?, cash)?;
        if change.is_zero() { return Ok(-other); }
        Ok(-add(other, mul(change, series(base, self.periods)?)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        formula::{evaluate, Cell},
        linked::{Binding, Kind},
        workbook::{Range, Sheet},
    };

    fn blank(_: usize, _: usize) -> Option<Cell> { Some(Cell::Empty) }
    fn number(raw: &str) -> D { D::from_str_exact(raw).unwrap() }
    fn value(expr: &str) -> D {
        evaluate(expr, blank).unwrap_or_else(|e| panic!("{expr}: {e:?}")).value
    }

    #[test]
    fn reference_cash_flows_and_bilingual_names() {
        // Independent worksheet examples from the Microsoft Support function
        // reference, plus boundary cases for residual balances and payments due.
        for (expr, result) in [
            ("PMT(8%/12,10,10000)", "-1037.03"),
            ("ПЛТ(8%/12;10;10000;;1)", "-1030.16"),
            ("PMT(6%/12;18*12;0;50000)", "-129.08"),
            ("IPMT(10%/12;1;36;8000)", "-66.67"),
            ("ПРПЛТ(10%;3;3;8000)", "-292.45"),
            ("PPMT(10%/12;1;24;2000)", "-75.62"),
            ("ОСПЛТ(8%;10;10;200000)", "-27598.05"),
            ("FV(6%/12;10;-200;-500;1)", "2581.40"),
            ("БС(12%/12;12;-1000)", "12682.50"),
            ("PV(10%;2;;1210)", "-1000"),
            ("ПС(10%;2;-110)", "190.91"),
            ("SLN(30000;7500;10)", "2250"),
            ("АПЛ(30000;7500;10)", "2250"),
            ("IPMT(2%;2;6;10000;200;1)", "-164.37"),
            ("IPMT(-4%;2;6;10000;200;1)", "338.41"),
            ("PPMT(-4%;6;6;10000;200;1)", "-1595.15"),
            ("ЧДД(10%;110;121)", "200"),
            ("EBITDA(100;7)", "107"),
        ] {
            assert_eq!(value(&format!("=ОКРУГЛ({expr};2)")), number(result), "{expr}");
        }
    }

    #[test]
    fn opposite_signs_zero_rates_large_terms_and_rounding() {
        for (expr, expected) in [
            ("=PMT(0;12;1200)", "-100"),
            ("=PMT(0;12;-1200;120)", "90"),
            ("=IPMT(0;7;12;1200)", "0"),
            ("=IPMT(2%;1;6;10000;200;1)", "0"),
            ("=PPMT(0;7;12;1200)", "-100"),
            ("=FV(0;12;100;-900)", "-300"),
            ("=PV(0;12;-100;100)", "1100"),
            ("=FV(10%;2;;-1000)", "1210"),
            ("=ROUND(PMT(100%;120000;1000);2)", "-1000"),
            ("=ROUND(PMT(0.00000000000000000000000001;360;36000);8)", "-100"),
            ("=ROUND(-1.475;2)", "-1.48"),
            ("=ОКРУГЛ(-150;-2)", "-200"),
            ("=ROUND(4.9999999999999999999999999999;-1)", "0"),
            ("=ROUND(245;-1)", "250"),
            ("=ROUND(FV(-4%;6;PMT(-4%;6;10000;200;1);10000;1);2)", "200"),
        ] {
            assert_eq!(value(expr), number(expected), "{expr}");
        }
    }

    #[test]
    fn validation_preserves_currency_and_rejects_bad_terms_and_mixed_domains() {
        let read = |_: usize, c: usize| Some(match c {
            1 => Cell::decimal("1200", "USD", "bank"),
            2 => Cell::decimal("100", "EUR", "bank"),
            _ => Cell::decimal("100", "USD", "other"),
        });
        let pmt = evaluate("=ПЛТ(0;12;A1)", read).unwrap();
        assert_eq!(pmt.value, number("-100"));
        assert_eq!(pmt.unit, "USD");
        assert_eq!(pmt.domain, "bank");
        let pv = evaluate("=ПС(0;12;100;A1)", read).unwrap();
        assert_eq!(pv.unit, pmt.unit);
        assert_eq!(pv.domain, pmt.domain);
        for (expr, expected) in [
            ("=PMT(-100%;12;1200)", Error::Limit),
            ("=PMT(1%;0;1200)", Error::Limit),
            ("=FV(0;120001;10)", Error::Limit),
            ("=PMT(1%;1.5;1200)", Error::Syntax),
            ("=IPMT(1%;0;12;1200)", Error::Limit),
            ("=PPMT(1%;13;12;1200)", Error::Limit),
            ("=PV(1%;6;1;0;2)", Error::Limit),
            ("=PV(1%;6;)", Error::Syntax),
            ("=PMT(1%;6;)", Error::Syntax),
            ("=SLN(1000;0;0)", Error::Limit),
            ("=ROUND(1;29)", Error::Limit),
            ("=ROUND(1;A1)", Error::Unit),
            ("=SLN(A1;B1;10)", Error::Unit),
            ("=PMT(1%;12;A1;C1)", Error::Unit),
            ("=PMT(A1;10;1)", Error::Unit),
            ("=FV(1%;A1;1)", Error::Unit),
            ("=FV(100%;120000;1)", Error::Limit),
        ] {
            assert_eq!(evaluate(expr, read), Err(expected), "{expr}");
        }
    }

    #[test]
    fn sum_if_tracks_only_the_matching_values_and_repairs_dependencies() {
        let mut sheet = Sheet::blank(5, 4);
        sheet.paste((1,1), "1\t10\n2\t=1/0\n1\t30", &blank).unwrap();
        sheet.paste((1,3), "=СУММЕСЛИ(A1:A3;1;B1:B3)", &blank).unwrap();
        let sum = |s: &Sheet| s.value((1,3), &blank);
        assert_eq!(sum(&sheet), Ok(Cell::decimal("40", "", "")));
        sheet.paste((2,1), "1", &blank).unwrap();
        assert_eq!(sum(&sheet), Err(Error::Divide));
        sheet.paste((2,2), "7", &blank).unwrap();
        assert_eq!(sum(&sheet), Ok(Cell::decimal("47", "", "")));
        let read = |r: usize, _: usize| Some(Cell::decimal(&r.to_string(), "kg", "inventory"));
        assert_eq!(evaluate("=SUMIF(A1:A3;\">=2\")", read).unwrap().value, D::from(5));
        assert_eq!(evaluate("=SUMIF(A1:A3;1;B1:B2)", read), Err(Error::Reference));
    }

    #[test]
    fn fill_monthly_schedule_then_refresh_the_same_link_on_rate_change() {
        let mut sheet = Sheet::blank(14, 4);
        sheet.paste((1,1), concat!(
            "12\t100000\t=12%/12\n",
            "1\t=ПЛТ($C$1;$A$1;$B$1)\t=ПРПЛТ($C$1;A2;$A$1;$B$1)\t=ОСПЛТ($C$1;A2;$A$1;$B$1)\n",
            "=A2+1"
        ), &blank).unwrap();
        for (from, to) in [
            (Range::new((3,1),(3,1)), Range::new((3,1),(13,1))),
            (Range::new((2,2),(2,4)), Range::new((2,2),(13,4))),
        ] {
            sheet.fill(from, to, &|_| String::new(), &blank).unwrap();
        }
        sheet.paste((14,1), "=ОКРУГЛ(СУММ(D2:D13);2)", &blank).unwrap();
        assert_eq!(sheet.value((14,1), &blank), Ok(Cell::decimal("-100000", "", "")));
        let link = Binding::new("cashflow", Range::new((2,3),(13,3)), Kind::Curve).unwrap();
        let snapshot = |s: &Sheet| link.snapshot(|key,r,c| {
            assert_eq!(key, "cashflow");
            s.value((r,c), &blank)
        });
        let before = snapshot(&sheet).unwrap();
        assert_eq!(before.values.len(), 12);
        assert_eq!(before.values[0], number("-1000"));
        assert_eq!(before.values[11].round_dp(2), number("-87.97"));
        assert!(before.values.windows(2).all(|p| p[0] < p[1]));
        sheet.paste((1,3), "=1/0", &blank).unwrap();
        let problem = snapshot(&sheet).unwrap_err();
        assert_eq!((problem.at, problem.error), ((2,3), Error::Divide));
        sheet.paste((1,3), "0", &blank).unwrap();
        assert!(snapshot(&sheet).unwrap().values.iter().all(|v| v.is_zero()));
        assert_eq!(sheet.value((14,1), &blank), Ok(Cell::decimal("-100000", "", "")));
    }
}
