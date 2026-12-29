//! Full real & complex arithmetic engine matching Schulrechner / math.js semantics.
//!
//! Includes angle-aware trigonometry (Deg/Rad/Gra), hyperbolic & inverse functions,
//! `nthRootComplex` with Schulrechner's exact root preference ordering, and exact
//! factorial (0..=170) + Lanczos Gamma for non-integers and complex values.

use std::cmp::Ordering;
use std::f64::consts::{FRAC_PI_2, LN_10, PI};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    Syntax,
    Calc,
    Timeout,
}

impl MathError {
    pub fn message_es(self) -> &'static str {
        match self {
            MathError::Syntax => "Error de sintaxis",
            MathError::Calc => "Error de cálculo",
            MathError::Timeout => "Cálculo demasiado complejo o cancelado",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngleMode {
    Deg,
    Rad,
    Gra,
}

impl AngleMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AngleMode::Deg => "Deg",
            AngleMode::Rad => "Rad",
            AngleMode::Gra => "Gra",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "Deg" => Some(AngleMode::Deg),
            "Rad" => Some(AngleMode::Rad),
            "Gra" => Some(AngleMode::Gra),
            _ => None,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            AngleMode::Deg => AngleMode::Rad,
            AngleMode::Rad => AngleMode::Gra,
            AngleMode::Gra => AngleMode::Deg,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Complex = Complex { re: 0.0, im: 0.0 };
    pub const ONE: Complex = Complex { re: 1.0, im: 0.0 };
    pub const I: Complex = Complex { re: 0.0, im: 1.0 };

    #[inline]
    pub fn real(re: f64) -> Self {
        Self {
            re: clean_zero(re),
            im: 0.0,
        }
    }

    #[inline]
    pub fn new(re: f64, im: f64) -> Self {
        Self {
            re: clean_zero(re),
            im: clean_zero(im),
        }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    #[inline]
    pub fn is_real(self) -> bool {
        self.im == 0.0
    }

    /// Cleans numerical noise in imaginary/real parts caused by floating point trig.
    #[inline]
    pub fn clean_tiny(self) -> Self {
        let mut re = clean_zero(self.re);
        let mut im = clean_zero(self.im);
        if re != 0.0 && im != 0.0 && im.abs() <= 1e-14 * re.abs() {
            im = 0.0;
        } else if im != 0.0 && re != 0.0 && re.abs() <= 1e-14 * im.abs() {
            re = 0.0;
        }
        Self { re, im }
    }

    #[inline]
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    #[inline]
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    #[inline]
    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// Returns the principal argument `arg(z)` in the requested angle mode.
    pub fn arg_in_mode(self, angle: AngleMode) -> Result<Self, MathError> {
        let c = self.clean_tiny();
        let rad = c.arg();
        check_finite(from_radians(Self::real(rad), angle))
    }

    /// Modulo operator `a mod b` (floor-based Euclidean remainder for real values).
    pub fn rem_mod(self, rhs: Self) -> Result<Self, MathError> {
        let a = self.clean_tiny();
        let b = rhs.clean_tiny();
        if a.im != 0.0 || b.im != 0.0 || b.re == 0.0 {
            return Err(MathError::Calc);
        }
        const MAX_EXACT_INT: f64 = 9_007_199_254_740_992.0; // 2^53
        if a.re.abs() <= MAX_EXACT_INT
            && b.re.abs() <= MAX_EXACT_INT
            && a.re.fract() == 0.0
            && b.re.fract() == 0.0
        {
            let mut r = a.re % b.re;
            if r != 0.0 && (r < 0.0) != (b.re < 0.0) {
                r += b.re;
            }
            return check_finite(Self::real(r));
        }
        let q = a.re / b.re;
        if !q.is_finite() {
            return Err(MathError::Calc);
        }
        let mut r = a.re % b.re;
        if r != 0.0 && (r < 0.0) != (b.re < 0.0) {
            r += b.re;
        }
        if q.abs() < 1e10 {
            let tol = (1e-12 * b.re.abs() * q.abs().max(1.0)).min(1e-6 * b.re.abs());
            if r.abs() <= tol || (r - b.re).abs() <= tol {
                r = 0.0;
            }
        }
        check_finite(Self::real(r))
    }

    /// Combinations `nCr` for non-negative integers `0 <= r <= n`.
    /// Uses exact `u128` multiplicative arithmetic when possible, falling back to
    /// overflow-safe `f64` multiplicative computation so `170 nCr 85` succeeds without overflow.
    pub fn ncr(self, rhs: Self) -> Result<Self, MathError> {
        let a = self.clean_tiny();
        let b = rhs.clean_tiny();
        if a.im != 0.0 || b.im != 0.0 || !is_exact_int(a.re) || !is_exact_int(b.re) {
            return Err(MathError::Calc);
        }
        if a.re < 0.0 || b.re < 0.0 || b.re > a.re {
            return Err(MathError::Calc);
        }
        if a.re > 1e15 {
            return Err(MathError::Calc);
        }
        let n = a.re as u64;
        let r = b.re as u64;
        let k = r.min(n - r);
        if k == 0 {
            return Ok(Self::ONE);
        }
        if k == 1 {
            return check_finite(Self::real(n as f64));
        }
        if k > 2000 {
            // Even C(4000, 2000) >> f64::MAX
            return Err(MathError::Calc);
        }
        // Try exact u128 multiplicative formula first
        let mut exact: Option<u128> = Some(1u128);
        for i in 1..=k {
            let num = (n - k + i) as u128;
            let den = i as u128;
            if let Some(acc) = exact {
                let g = gcd_u128(acc, den);
                let den_r = den / g;
                let num_r = num / den_r;
                exact = (acc / g).checked_mul(num_r);
            } else {
                break;
            }
        }
        if let Some(val) = exact {
            return check_finite(Self::real(val as f64));
        }
        // Overflow-safe f64 multiplicative fallback (e.g. 170 nCr 85 ≈ 7.7e49)
        let mut res = 1.0f64;
        for i in 1..=k {
            let num = (n - k + i) as f64;
            let den = i as f64;
            res = if res > 1e290 {
                (res / den) * num
            } else {
                (res * num) / den
            };
            if !res.is_finite() {
                return Err(MathError::Calc);
            }
        }
        if res < 9_007_199_254_740_992.0 {
            res = res.round();
        }
        check_finite(Self::real(res))
    }

    /// Permutations `nPr` for non-negative integers `0 <= r <= n`.
    pub fn npr(self, rhs: Self) -> Result<Self, MathError> {
        let a = self.clean_tiny();
        let b = rhs.clean_tiny();
        if a.im != 0.0 || b.im != 0.0 || !is_exact_int(a.re) || !is_exact_int(b.re) {
            return Err(MathError::Calc);
        }
        if a.re < 0.0 || b.re < 0.0 || b.re > a.re {
            return Err(MathError::Calc);
        }
        if a.re > 1e15 {
            return Err(MathError::Calc);
        }
        let n = a.re as u64;
        let r = b.re as u64;
        if r == 0 {
            return Ok(Self::ONE);
        }
        if r > 170 && n >= 2 {
            // For r > 170, product of >170 distinct positive integers >= 171! > f64::MAX
            return Err(MathError::Calc);
        }
        // Exact u128 first
        let mut exact: Option<u128> = Some(1u128);
        for i in 0..r {
            if let Some(acc) = exact {
                exact = acc.checked_mul((n - i) as u128);
            } else {
                break;
            }
        }
        if let Some(val) = exact {
            return check_finite(Self::real(val as f64));
        }
        let mut res = 1.0f64;
        for i in 0..r {
            res *= (n - i) as f64;
            if !res.is_finite() {
                return Err(MathError::Calc);
            }
        }
        if res < 9_007_199_254_740_992.0 {
            res = res.round();
        }
        check_finite(Self::real(res))
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, rhs: Self) -> Result<Self, MathError> {
        let out = Self::new(self.re + rhs.re, self.im + rhs.im);
        check_finite(out)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, rhs: Self) -> Result<Self, MathError> {
        let out = Self::new(self.re - rhs.re, self.im - rhs.im);
        check_finite(out)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, rhs: Self) -> Result<Self, MathError> {
        let out = if self.im == 0.0 && rhs.im == 0.0 {
            Self::real(self.re * rhs.re)
        } else {
            Self::new(
                self.re * rhs.re - self.im * rhs.im,
                self.re * rhs.im + self.im * rhs.re,
            )
        };
        check_finite(out)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn div(self, rhs: Self) -> Result<Self, MathError> {
        if rhs.re == 0.0 && rhs.im == 0.0 {
            return Err(MathError::Calc);
        }
        let out = if self.im == 0.0 && rhs.im == 0.0 {
            Self::real(self.re / rhs.re)
        } else {
            // Smith's overflow-safe complex division
            if rhs.re.abs() >= rhs.im.abs() {
                let r = rhs.im / rhs.re;
                let denom = rhs.re + rhs.im * r;
                if denom == 0.0 {
                    return Err(MathError::Calc);
                }
                Self::new((self.re + self.im * r) / denom, (self.im - self.re * r) / denom)
            } else {
                let r = rhs.re / rhs.im;
                let denom = rhs.im + rhs.re * r;
                if denom == 0.0 {
                    return Err(MathError::Calc);
                }
                Self::new((self.re * r + self.im) / denom, (self.im * r - self.re) / denom)
            }
        };
        check_finite(out)
    }

    pub fn exp(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            return check_finite(Self::real(self.re.exp()));
        }
        let r = self.re.exp();
        let (s, c) = self.im.sin_cos();
        check_finite(Self::new(r * c, r * s).clean_tiny())
    }

    pub fn ln(self) -> Result<Self, MathError> {
        if self.re == 0.0 && self.im == 0.0 {
            return Err(MathError::Calc);
        }
        if self.im == 0.0 && self.re > 0.0 {
            return check_finite(Self::real(self.re.ln()));
        }
        check_finite(Self::new(self.abs().ln(), self.arg()))
    }

    pub fn log10(self) -> Result<Self, MathError> {
        if self.re == 0.0 && self.im == 0.0 {
            return Err(MathError::Calc);
        }
        if self.im == 0.0 && self.re > 0.0 {
            return check_finite(Self::real(self.re.log10()));
        }
        let l = self.ln()?;
        check_finite(Self::new(l.re / LN_10, l.im / LN_10))
    }

    pub fn log_base(base: Self, arg: Self) -> Result<Self, MathError> {
        let lb = base.ln()?;
        let la = arg.ln()?;
        la.div(lb)
    }

    pub fn sqrt(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            if self.re >= 0.0 {
                return check_finite(Self::real(self.re.sqrt()));
            } else {
                return check_finite(Self::new(0.0, (-self.re).sqrt()));
            }
        }
        let max_comp = self.re.abs().max(self.im.abs());
        let (re_s, im_s, scale_out) = if max_comp > 1e150 {
            (self.re * 0.25, self.im * 0.25, 2.0)
        } else {
            (self.re, self.im, 1.0)
        };
        let r = re_s.hypot(im_s);
        let t = (0.5 * (r + re_s.abs())).sqrt();
        let (re, im) = if re_s >= 0.0 {
            (t * scale_out, (im_s / (2.0 * t)) * scale_out)
        } else {
            ((im_s.abs() / (2.0 * t)) * scale_out, im_s.signum() * t * scale_out)
        };
        check_finite(Self::new(re, im))
    }

    pub fn pow(self, exp: Self) -> Result<Self, MathError> {
        if self.re == 0.0 && self.im == 0.0 {
            if exp.re == 0.0 && exp.im == 0.0 {
                return Ok(Self::ONE);
            }
            if exp.im == 0.0 && exp.re > 0.0 {
                return Ok(Self::ZERO);
            }
            return Err(MathError::Calc);
        }
        if self.im == 0.0 && exp.im == 0.0 {
            if self.re > 0.0 {
                return check_finite(Self::real(self.re.powf(exp.re)));
            }
            // Negative real base with exact integer exponent stays purely real
            if is_exact_int(exp.re) && exp.re.abs() <= 9_007_199_254_740_992.0 {
                if exp.re.abs() <= 2_147_483_647.0 {
                    let n = exp.re as i32;
                    return check_finite(Self::real(self.re.powi(n)));
                }
                let mag = self.re.abs().powf(exp.re);
                let signed = if (exp.re as i64) & 1 == 0 { mag } else { -mag };
                return check_finite(Self::real(signed));
            }
        }
        // Integer exponent for complex base via binary exponentiation avoids tiny trig errors
        if exp.im == 0.0 && is_exact_int(exp.re) && exp.re.abs() <= 1024.0 {
            let n = exp.re as i32;
            return pow_int_complex(self, n);
        }
        let l = self.ln()?;
        let prod = l.mul(exp)?;
        prod.exp()
    }

    /// Schulrechner `nthRootComplex(n, input)` matching `logic.upstream.js`.
    pub fn nth_root_complex(n: Self, input: Self) -> Result<Self, MathError> {
        if n.re == 0.0 && n.im == 0.0 {
            return Err(MathError::Calc);
        }
        if input.re == 0.0 && input.im == 0.0 {
            if n.im == 0.0 && n.re > 0.0 {
                return Ok(Self::ZERO);
            }
            return Err(MathError::Calc);
        }
        if n.im == 0.0 && is_exact_int(n.re) && n.re.abs() <= 1000.0 {
            let k_signed = n.re as i32;
            let k = k_signed.unsigned_abs();
            let root = nth_root_pos_int(k, input)?;
            if k_signed < 0 {
                return Self::ONE.div(root);
            }
            return Ok(root);
        }
        let inv_n = Self::ONE.div(n)?;
        input.pow(inv_n)
    }

    pub fn sin(self, angle: AngleMode) -> Result<Self, MathError> {
        if !self.is_finite() {
            return Err(MathError::Calc);
        }
        let out = if self.im == 0.0 {
            let v = match angle {
                AngleMode::Deg => sin_cos_deg_or_gra(self.re, 90.0).0,
                AngleMode::Gra => sin_cos_deg_or_gra(self.re, 100.0).0,
                AngleMode::Rad => clean_trig_rad(self.re.sin()),
            };
            Self::real(v)
        } else {
            let (sa, ca) = match angle {
                AngleMode::Deg => sin_cos_deg_or_gra(self.re, 90.0),
                AngleMode::Gra => sin_cos_deg_or_gra(self.re, 100.0),
                AngleMode::Rad => self.re.sin_cos(),
            };
            let im_rad = match angle {
                AngleMode::Deg => self.im * (PI / 180.0),
                AngleMode::Gra => self.im * (PI / 200.0),
                AngleMode::Rad => self.im,
            };
            let sb = im_rad.sinh();
            let cb = im_rad.cosh();
            Self::new(sa * cb, ca * sb)
        };
        check_finite(out)
    }

    pub fn cos(self, angle: AngleMode) -> Result<Self, MathError> {
        if !self.is_finite() {
            return Err(MathError::Calc);
        }
        let out = if self.im == 0.0 {
            let v = match angle {
                AngleMode::Deg => sin_cos_deg_or_gra(self.re, 90.0).1,
                AngleMode::Gra => sin_cos_deg_or_gra(self.re, 100.0).1,
                AngleMode::Rad => clean_trig_rad(self.re.cos()),
            };
            Self::real(v)
        } else {
            let (sa, ca) = match angle {
                AngleMode::Deg => sin_cos_deg_or_gra(self.re, 90.0),
                AngleMode::Gra => sin_cos_deg_or_gra(self.re, 100.0),
                AngleMode::Rad => self.re.sin_cos(),
            };
            let im_rad = match angle {
                AngleMode::Deg => self.im * (PI / 180.0),
                AngleMode::Gra => self.im * (PI / 200.0),
                AngleMode::Rad => self.im,
            };
            let sb = im_rad.sinh();
            let cb = im_rad.cosh();
            Self::new(ca * cb, -sa * sb)
        };
        check_finite(out)
    }

    pub fn tan(self, angle: AngleMode) -> Result<Self, MathError> {
        if !self.is_finite() {
            return Err(MathError::Calc);
        }
        if self.im == 0.0 {
            match angle {
                AngleMode::Deg => {
                    return tan_deg_or_gra(self.re, 90.0);
                }
                AngleMode::Gra => {
                    return tan_deg_or_gra(self.re, 100.0);
                }
                AngleMode::Rad => {
                    let v = self.re.tan();
                    if v.abs() > 1e15 {
                        // Catch pi/2 numerical pole cleanly
                        let k = (self.re / FRAC_PI_2).round();
                        if (k as i64) % 2 != 0 && (self.re - k * FRAC_PI_2).abs() < 1e-14 {
                            return Err(MathError::Calc);
                        }
                    }
                    return check_finite(Self::real(clean_trig_rad(v)));
                }
            }
        }
        let im_rad = match angle {
            AngleMode::Deg => self.im * (PI / 180.0),
            AngleMode::Gra => self.im * (PI / 200.0),
            AngleMode::Rad => self.im,
        };
        if im_rad.abs() > 20.0 {
            return Ok(Self::new(0.0, im_rad.signum()));
        }
        let s = self.sin(angle)?;
        let c = self.cos(angle)?;
        s.div(c)
    }

    pub fn asin(self, angle: AngleMode) -> Result<Self, MathError> {
        let rad = if self.im == 0.0 && self.re.abs() <= 1.0 {
            Self::real(self.re.asin())
        } else if self.im > 0.0 || (self.im == 0.0 && self.re < 0.0) {
            return Ok(from_radians(self.neg().asin(AngleMode::Rad)?.neg(), angle));
        } else {
            let max_comp = self.re.abs().max(self.im.abs());
            if max_comp > 1e150 {
                // Asymptote for im < 0 || (im == 0 && re >= 0):
                // iz + sqrt(1 - z^2) ≈ 2 * iz = (2 * |im|, 2 * re)
                let scale = max_comp;
                let h = (self.re / scale).hypot(self.im / scale);
                let ln_mag = std::f64::consts::LN_2 + h.ln() + scale.ln();
                let arg = self.re.atan2(-self.im);
                Self::new(arg, -ln_mag)
            } else {
                // -i * ln(i*z + sqrt(1 - z^2))
                let iz = Self::new(-self.im, self.re);
                let one_minus_z2 = Self::ONE.sub(self.mul(self)?)?;
                let root = one_minus_z2.sqrt()?;
                let l = iz.add(root)?.ln()?;
                Self::new(l.im, -l.re)
            }
        };
        check_finite(from_radians(rad, angle))
    }

    pub fn acos(self, angle: AngleMode) -> Result<Self, MathError> {
        let rad = if self.im == 0.0 && self.re.abs() <= 1.0 {
            Self::real(self.re.acos())
        } else {
            let as_val = self.asin(AngleMode::Rad)?;
            Self::real(FRAC_PI_2).sub(as_val)?
        };
        check_finite(from_radians(rad, angle))
    }

    pub fn atan(self, angle: AngleMode) -> Result<Self, MathError> {
        let rad = if self.im == 0.0 {
            Self::real(self.re.atan())
        } else {
            // (i/2) * ln((i + z) / (i - z))
            let num = Self::I.add(self)?;
            let den = Self::I.sub(self)?;
            if den.re == 0.0 && den.im == 0.0 {
                return Err(MathError::Calc);
            }
            let l = num.div(den)?.ln()?;
            Self::new(-0.5 * l.im, 0.5 * l.re)
        };
        check_finite(from_radians(rad, angle))
    }

    pub fn sinh(self) -> Result<Self, MathError> {
        let out = if self.im == 0.0 {
            Self::real(self.re.sinh())
        } else {
            let (sb, cb) = self.im.sin_cos();
            Self::new(self.re.sinh() * cb, self.re.cosh() * sb)
        };
        check_finite(out)
    }

    pub fn cosh(self) -> Result<Self, MathError> {
        let out = if self.im == 0.0 {
            Self::real(self.re.cosh())
        } else {
            let (sb, cb) = self.im.sin_cos();
            Self::new(self.re.cosh() * cb, self.re.sinh() * sb)
        };
        check_finite(out)
    }

    pub fn tanh(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            return check_finite(Self::real(self.re.tanh()));
        }
        if self.re.abs() > 20.0 {
            return Ok(Self::real(self.re.signum()));
        }
        let s = self.sinh()?;
        let c = self.cosh()?;
        s.div(c)
    }

    pub fn asinh(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            return check_finite(Self::real(self.re.asinh()));
        }
        if self.re < 0.0 || (self.re == 0.0 && self.im < 0.0) {
            return Ok(self.neg().asinh()?.neg());
        }
        let max_comp = self.re.abs().max(self.im.abs());
        if max_comp > 1e150 {
            let scale = max_comp;
            let h = (self.re / scale).hypot(self.im / scale);
            let ln_mag = std::f64::consts::LN_2 + h.ln() + scale.ln();
            let arg = self.im.atan2(self.re);
            return check_finite(Self::new(ln_mag, arg));
        }
        // ln(z + sqrt(z^2 + 1))
        let inner = self.mul(self)?.add(Self::ONE)?.sqrt()?;
        self.add(inner)?.ln()
    }

    pub fn acosh(self) -> Result<Self, MathError> {
        if self.im == 0.0 && self.re >= 1.0 {
            return check_finite(Self::real(self.re.acosh()));
        }
        // ln(z + sqrt(z - 1) * sqrt(z + 1))
        let s1 = self.sub(Self::ONE)?.sqrt()?;
        let s2 = self.add(Self::ONE)?.sqrt()?;
        let inner = s1.mul(s2)?;
        self.add(inner)?.ln()
    }

    pub fn atanh(self) -> Result<Self, MathError> {
        if self.im == 0.0 && self.re.abs() < 1.0 {
            return check_finite(Self::real(self.re.atanh()));
        }
        if self.im == 0.0 && self.re.abs() == 1.0 {
            return Err(MathError::Calc);
        }
        // 0.5 * ln((1 + z) / (1 - z))
        let num = Self::ONE.add(self)?;
        let den = Self::ONE.sub(self)?;
        let l = num.div(den)?.ln()?;
        check_finite(Self::new(0.5 * l.re, 0.5 * l.im))
    }

    /// Factorial `z! = Gamma(z + 1)`: exact integer path up to 170! and
    /// Lanczos Gamma approximation (g=7, n=9) for non-integers and complex values.
    pub fn factorial(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            let x = self.re;
            if is_exact_int(x) {
                if x < 0.0 {
                    return Err(MathError::Calc);
                }
                let n = x as u64;
                if n > 170 {
                    return Err(MathError::Calc);
                }
                let mut acc = 1.0f64;
                for i in 2..=n {
                    acc *= i as f64;
                }
                return check_finite(Self::real(acc));
            }
            return gamma_real(x + 1.0).map(Self::real);
        }
        gamma_complex(Self::new(self.re + 1.0, self.im))
    }
}

#[inline]
fn clean_zero(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}

#[inline]
fn check_finite(c: Complex) -> Result<Complex, MathError> {
    if c.is_finite() {
        Ok(c)
    } else {
        Err(MathError::Calc)
    }
}

#[inline]
fn is_exact_int(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}

#[inline]
fn round_decimals(x: f64, places: i32) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let scale = 10f64.powi(places);
    let r = (x * scale).round() / scale;
    clean_zero(r)
}

#[inline]
fn clean_trig_rad(x: f64) -> f64 {
    if x.abs() < 1e-15 {
        0.0
    } else {
        x
    }
}

#[inline]
fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

#[inline]
fn reduce_angle_quadrant(x: f64, q_unit: f64) -> (i32, f64) {
    if x.abs() < q_unit * 0.5 {
        return (0, x);
    }
    let period = 4.0 * q_unit;
    let d = x.rem_euclid(period);
    let q = (d / q_unit).round() as i32;
    let rem = d - (q as f64) * q_unit;
    (q.rem_euclid(4), rem)
}

#[inline]
fn sin_cos_deg_or_gra(x: f64, q_unit: f64) -> (f64, f64) {
    let (quad, rem) = reduce_angle_quadrant(x, q_unit);
    if rem == 0.0 {
        return match quad {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        };
    }
    let rad = rem * (PI / (2.0 * q_unit));
    let (s, c) = rad.sin_cos();
    match quad {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

fn tan_deg_or_gra(x: f64, q_unit: f64) -> Result<Complex, MathError> {
    let (quad, rem) = reduce_angle_quadrant(x, q_unit);
    if (quad == 1 || quad == 3) && rem.abs() <= 1e-12 {
        return Err(MathError::Calc);
    }
    if rem == 0.0 {
        return Ok(Complex::ZERO);
    }
    let rad = rem * (PI / (2.0 * q_unit));
    let v = match quad {
        0 | 2 => rad.tan(),
        _ => -1.0 / rad.tan(),
    };
    check_finite(Complex::real(v))
}

#[inline]
fn from_radians(z: Complex, angle: AngleMode) -> Complex {
    match angle {
        AngleMode::Rad => z,
        AngleMode::Deg => {
            let factor = 180.0 / PI;
            if z.im == 0.0 {
                Complex::real(round_decimals(z.re * factor, 13))
            } else {
                Complex::new(z.re * factor, z.im * factor)
            }
        }
        AngleMode::Gra => {
            let factor = 200.0 / PI;
            if z.im == 0.0 {
                Complex::real(round_decimals(z.re * factor, 13))
            } else {
                Complex::new(z.re * factor, z.im * factor)
            }
        }
    }
}

fn pow_int_complex(mut base: Complex, n: i32) -> Result<Complex, MathError> {
    let neg = n < 0;
    let mut exp = n.unsigned_abs();
    let mut acc = Complex::ONE;
    while exp > 0 {
        if exp & 1 == 1 {
            acc = acc.mul(base)?;
        }
        exp >>= 1;
        if exp > 0 {
            base = base.mul(base)?;
        }
    }
    if neg {
        Complex::ONE.div(acc)
    } else {
        Ok(acc)
    }
}

/// Schulrechner `sortComplexNumber` comparator (`logic.upstream.js` lines 1–13).
/// Larger elements sort LAST; real roots (`im == 0`) always beat complex roots.
fn sort_complex_schulrechner(a: &Complex, b: &Complex) -> Ordering {
    if a.im == b.im {
        a.re.total_cmp(&b.re)
    } else if a.im == 0.0 {
        Ordering::Greater
    } else if b.im == 0.0 {
        Ordering::Less
    } else if a.re == b.re {
        a.im.total_cmp(&b.im)
    } else {
        a.re.total_cmp(&b.re)
    }
}

fn nth_root_pos_int(k: u32, input: Complex) -> Result<Complex, MathError> {
    if k == 1 {
        return Ok(input);
    }
    if k == 2 {
        return input.sqrt();
    }
    let r = input.abs().powf(1.0 / (k as f64));
    let theta = input.arg();
    let kf = k as f64;
    let mut best: Option<Complex> = None;
    for m in 0..k {
        let angle = (theta + 2.0 * PI * (m as f64)) / kf;
        let (s, c) = angle.sin_cos();
        let mut re = r * c;
        let mut im = r * s;
        if im.abs() <= 1e-13 * r {
            im = 0.0;
        }
        if re.abs() <= 1e-13 * r {
            re = 0.0;
        }
        let cand = Complex::new(re, im);
        best = match best {
            None => Some(cand),
            Some(prev) => {
                if sort_complex_schulrechner(&cand, &prev) == Ordering::Greater {
                    Some(cand)
                } else {
                    Some(prev)
                }
            }
        };
    }
    check_finite(best.ok_or(MathError::Calc)?)
}

// Lanczos coefficients for g = 7, n = 9 (15+ significant digits accuracy)
const LANCZOS_G: f64 = 7.0;
const LANCZOS_P: [f64; 9] = [
    0.999_999_999_999_809_9,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_1,
    -176.615_029_162_140_6,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];
const SQRT_2PI: f64 = 2.5066282746310005;

fn gamma_real(z: f64) -> Result<f64, MathError> {
    if !z.is_finite() {
        return Err(MathError::Calc);
    }
    if z <= 0.0 && is_exact_int(z) {
        return Err(MathError::Calc);
    }
    if z < 0.5 {
        let sin_pz = (PI * z).sin();
        if sin_pz.abs() < 1e-15 {
            return Err(MathError::Calc);
        }
        let g = gamma_real(1.0 - z)?;
        let out = PI / (sin_pz * g);
        if out.is_finite() {
            return Ok(out);
        } else {
            return Err(MathError::Calc);
        }
    }
    let zm1 = z - 1.0;
    let mut x = LANCZOS_P[0];
    for (i, &coeff) in LANCZOS_P.iter().enumerate().skip(1) {
        x += coeff / (zm1 + i as f64);
    }
    let t = zm1 + LANCZOS_G + 0.5;
    let log_g = (zm1 + 0.5) * t.ln() - t;
    let out = if log_g > 700.0 && x > 0.0 {
        (log_g + (SQRT_2PI * x).ln()).exp()
    } else {
        log_g.exp() * SQRT_2PI * x
    };
    if out.is_finite() {
        Ok(out)
    } else {
        Err(MathError::Calc)
    }
}

fn gamma_complex(z: Complex) -> Result<Complex, MathError> {
    if z.re < 0.5 {
        let pi_z = Complex::new(PI * z.re, PI * z.im);
        let sin_pz = pi_z.sin(AngleMode::Rad)?;
        let one_minus_z = Complex::ONE.sub(z)?;
        let g = gamma_complex(one_minus_z)?;
        return Complex::real(PI).div(sin_pz.mul(g)?);
    }
    let zm1 = Complex::new(z.re - 1.0, z.im);
    let mut x = Complex::real(LANCZOS_P[0]);
    for (i, &coeff) in LANCZOS_P.iter().enumerate().skip(1) {
        let denom = Complex::new(zm1.re + i as f64, zm1.im);
        x = x.add(Complex::real(coeff).div(denom)?)?;
    }
    let t = Complex::new(zm1.re + LANCZOS_G + 0.5, zm1.im);
    let exp_term = Complex::new(zm1.re + 0.5, zm1.im);
    let log_g = exp_term.mul(t.ln()?)?.sub(t)?;
    let out = if log_g.re > 700.0 {
        let log_coeff = Complex::real(SQRT_2PI).mul(x)?.ln()?;
        log_g.add(log_coeff)?.exp()?
    } else {
        log_g.exp()?.mul(Complex::real(SQRT_2PI))?.mul(x)?
    };
    check_finite(out)
}
