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
}

impl MathError {
    pub fn message_es(self) -> &'static str {
        match self {
            MathError::Syntax => "Error de sintaxis",
            MathError::Calc => "Error de cálculo",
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
    pub fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Result<Self, MathError> {
        let out = Self::new(self.re + rhs.re, self.im + rhs.im);
        check_finite(out)
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Result<Self, MathError> {
        let out = Self::new(self.re - rhs.re, self.im - rhs.im);
        check_finite(out)
    }

    #[inline]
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
        let r = self.abs();
        let re = ((r + self.re) * 0.5).max(0.0).sqrt();
        let im_mag = ((r - self.re) * 0.5).max(0.0).sqrt();
        let im = if self.im < 0.0 { -im_mag } else { im_mag };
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
            if is_exact_int(exp.re) && exp.re.abs() <= 2_147_483_647.0 {
                let n = exp.re as i32;
                return check_finite(Self::real(self.re.powi(n)));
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
        let z = to_radians(self, angle);
        let out = if z.im == 0.0 {
            let v = z.re.sin();
            Self::real(match angle {
                AngleMode::Deg | AngleMode::Gra => round_decimals(v, 15),
                AngleMode::Rad => clean_trig_rad(v),
            })
        } else {
            let (sa, ca) = z.re.sin_cos();
            let sb = z.im.sinh();
            let cb = z.im.cosh();
            Self::new(sa * cb, ca * sb)
        };
        check_finite(out)
    }

    pub fn cos(self, angle: AngleMode) -> Result<Self, MathError> {
        let z = to_radians(self, angle);
        let out = if z.im == 0.0 {
            let v = z.re.cos();
            Self::real(match angle {
                AngleMode::Deg | AngleMode::Gra => round_decimals(v, 15),
                AngleMode::Rad => clean_trig_rad(v),
            })
        } else {
            let (sa, ca) = z.re.sin_cos();
            let sb = z.im.sinh();
            let cb = z.im.cosh();
            Self::new(ca * cb, -sa * sb)
        };
        check_finite(out)
    }

    pub fn tan(self, angle: AngleMode) -> Result<Self, MathError> {
        if self.im == 0.0 {
            match angle {
                AngleMode::Deg => {
                    let rem = self.re.rem_euclid(180.0);
                    if (rem - 90.0).abs() <= 1e-12 {
                        return Err(MathError::Calc);
                    }
                    let v = (self.re * PI / 180.0).tan();
                    return check_finite(Self::real(round_decimals(v, 15)));
                }
                AngleMode::Gra => {
                    let rem = self.re.rem_euclid(200.0);
                    if (rem - 100.0).abs() <= 1e-12 {
                        return Err(MathError::Calc);
                    }
                    let v = (self.re * PI / 200.0).tan();
                    return check_finite(Self::real(round_decimals(v, 15)));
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
        let s = self.sin(angle)?;
        let c = self.cos(angle)?;
        s.div(c)
    }

    pub fn asin(self, angle: AngleMode) -> Result<Self, MathError> {
        let rad = if self.im == 0.0 && self.re.abs() <= 1.0 {
            Self::real(self.re.asin())
        } else {
            // -i * ln(i*z + sqrt(1 - z^2))
            let iz = Self::new(-self.im, self.re);
            let one_minus_z2 = Self::ONE.sub(self.mul(self)?)?;
            let root = one_minus_z2.sqrt()?;
            let l = iz.add(root)?.ln()?;
            Self::new(l.im, -l.re)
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
        let s = self.sinh()?;
        let c = self.cosh()?;
        s.div(c)
    }

    pub fn asinh(self) -> Result<Self, MathError> {
        if self.im == 0.0 {
            return check_finite(Self::real(self.re.asinh()));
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
fn to_radians(z: Complex, angle: AngleMode) -> Complex {
    let factor = match angle {
        AngleMode::Deg => PI / 180.0,
        AngleMode::Rad => return z,
        AngleMode::Gra => PI / 200.0,
    };
    Complex::new(z.re * factor, z.im * factor)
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
    if k == 2 && input.im == 0.0 && input.re >= 0.0 {
        return check_finite(Complex::real(input.re.sqrt()));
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
        if im.abs() <= 1e-13 * r.max(1.0) {
            im = 0.0;
        }
        if re.abs() <= 1e-13 * r.max(1.0) {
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
    0.99999999999980993,
    676.5203681218851,
    -1259.1392167224028,
    771.32342877765313,
    -176.61502916214059,
    12.507343278686905,
    -0.13857109526572012,
    9.9843695780195716e-6,
    1.5056327351493116e-7,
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
    let out = SQRT_2PI * t.powf(zm1 + 0.5) * (-t).exp() * x;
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
    let pow_t = t.pow(exp_term)?;
    let neg_t_exp = t.neg().exp()?;
    let out = Complex::real(SQRT_2PI).mul(pow_t)?.mul(neg_t_exp)?.mul(x)?;
    check_finite(out)
}
