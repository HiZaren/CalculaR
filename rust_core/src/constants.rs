//! All 40 scientific physical constants (CONST 01..40 matching Schulrechner)
//! plus built-in mathematical constants (π, e, %).

#[derive(Clone, Copy, Debug)]
pub struct PhysicalConst {
    pub number: u8, // 1..=40
    pub text: &'static str,
    pub sub: &'static str,
    pub italic: bool,
    pub label: &'static str,
    pub detail: &'static str,
    pub value: f64,
}

pub const PHYSICAL_CONSTANTS: [PhysicalConst; 40] = [
    PhysicalConst { number: 1,  text: "m",   sub: "p",  italic: true,  label: "01: mp",  detail: "Masa del protón",        value: 1.672621637e-27 },
    PhysicalConst { number: 2,  text: "m",   sub: "n",  italic: true,  label: "02: mn",  detail: "Masa del neutrón",       value: 1.674927211e-27 },
    PhysicalConst { number: 3,  text: "m",   sub: "e",  italic: true,  label: "03: me",  detail: "Masa del electrón",      value: 9.10938215e-31 },
    PhysicalConst { number: 4,  text: "m",   sub: "μ",  italic: true,  label: "04: mμ",  detail: "Masa del muón",          value: 1.8835313e-28 },
    PhysicalConst { number: 5,  text: "a",   sub: "0",  italic: true,  label: "05: a0",  detail: "Radio de Bohr",          value: 5.291772086e-11 },
    PhysicalConst { number: 6,  text: "h",   sub: "",   italic: true,  label: "06: h",   detail: "Constante de Planck",    value: 6.62606896e-34 },
    PhysicalConst { number: 7,  text: "μ",   sub: "N",  italic: true,  label: "07: μN",  detail: "Magnetón nuclear",       value: 5.05078324e-27 },
    PhysicalConst { number: 8,  text: "μ",   sub: "B",  italic: true,  label: "08: μB",  detail: "Magnetón de Bohr",       value: 9.27400915e-24 },
    PhysicalConst { number: 9,  text: "ħ",   sub: "",   italic: true,  label: "09: ħ",   detail: "Constante de Dirac",     value: 1.054571628e-34 },
    PhysicalConst { number: 10, text: "α",   sub: "",   italic: true,  label: "10: α",   detail: "Estructura fina",        value: 7.297352538e-3 },
    PhysicalConst { number: 11, text: "r",   sub: "e",  italic: true,  label: "11: re",  detail: "Radio del electrón",     value: 2.817940289e-15 },
    PhysicalConst { number: 12, text: "λ",   sub: "c",  italic: true,  label: "12: λc",  detail: "Long. Compton",          value: 2.426310218e-12 },
    PhysicalConst { number: 13, text: "γ",   sub: "p",  italic: true,  label: "13: γp",  detail: "Rel. giromagnética p",   value: 267522209.9 },
    PhysicalConst { number: 14, text: "λ",   sub: "cp", italic: true,  label: "14: λcp", detail: "Long. Compton protón",   value: 1.321409845e-15 },
    PhysicalConst { number: 15, text: "λ",   sub: "cn", italic: true,  label: "15: λcn", detail: "Long. Compton neutrón",  value: 1.319590895e-15 },
    PhysicalConst { number: 16, text: "R",   sub: "∞",  italic: true,  label: "16: R∞",  detail: "Constante de Rydberg",   value: 10973731.57 },
    PhysicalConst { number: 17, text: "u",   sub: "",   italic: true,  label: "17: u",   detail: "Masa atómica unif.",     value: 1.660538782e-27 },
    PhysicalConst { number: 18, text: "μ",   sub: "p",  italic: true,  label: "18: μp",  detail: "Momento mag. protón",    value: 1.410606662e-26 },
    PhysicalConst { number: 19, text: "μ",   sub: "e",  italic: true,  label: "19: μe",  detail: "Momento mag. electrón",  value: -9.28476377e-24 },
    PhysicalConst { number: 20, text: "μ",   sub: "n",  italic: true,  label: "20: μn",  detail: "Momento mag. neutrón",   value: -9.6623641e-27 },
    PhysicalConst { number: 21, text: "μ",   sub: "μ",  italic: true,  label: "21: μμ",  detail: "Momento mag. muón",      value: -4.49044786e-26 },
    PhysicalConst { number: 22, text: "F",   sub: "",   italic: true,  label: "22: F",   detail: "Constante de Faraday",   value: 96485.3399 },
    PhysicalConst { number: 23, text: "e",   sub: "",   italic: true,  label: "23: e",   detail: "Carga elemental",        value: 1.602176487e-19 },
    PhysicalConst { number: 24, text: "N",   sub: "A",  italic: true,  label: "24: NA",  detail: "Número de Avogadro",     value: 6.02214179e23 },
    PhysicalConst { number: 25, text: "k",   sub: "",   italic: true,  label: "25: k",   detail: "Constante Boltzmann",    value: 1.3806504e-23 },
    PhysicalConst { number: 26, text: "V",   sub: "m",  italic: true,  label: "26: Vm",  detail: "Volumen molar gas",      value: 0.022413996 },
    PhysicalConst { number: 27, text: "R",   sub: "",   italic: true,  label: "27: R",   detail: "Constante de gases",     value: 8.314472 },
    PhysicalConst { number: 28, text: "c",   sub: "0",  italic: true,  label: "28: c0",  detail: "Velocidad de la luz",    value: 299792458.0 },
    PhysicalConst { number: 29, text: "c",   sub: "1",  italic: true,  label: "29: c1",  detail: "1.ª const. radiación",   value: 3.74177118e-16 },
    PhysicalConst { number: 30, text: "c",   sub: "2",  italic: true,  label: "30: c2",  detail: "2.ª const. radiación",   value: 0.014387752 },
    PhysicalConst { number: 31, text: "σ",   sub: "",   italic: true,  label: "31: σ",   detail: "Stefan-Boltzmann",       value: 5.6704e-8 },
    PhysicalConst { number: 32, text: "ε",   sub: "0",  italic: true,  label: "32: ε0",  detail: "Permitividad vacío",     value: 8.854187817e-12 },
    PhysicalConst { number: 33, text: "μ",   sub: "0",  italic: true,  label: "33: μ0",  detail: "Permeabilidad vacío",    value: 1.256637061e-6 },
    PhysicalConst { number: 34, text: "Φ",   sub: "0",  italic: true,  label: "34: Φ0",  detail: "Cuanto flujo mag.",      value: 2.067833667e-15 },
    PhysicalConst { number: 35, text: "g",   sub: "",   italic: true,  label: "35: g",   detail: "Gravedad estándar",      value: 9.80665 },
    PhysicalConst { number: 36, text: "G",   sub: "0",  italic: true,  label: "36: G0",  detail: "Cuanto conductancia",    value: 7.7480917e-5 },
    PhysicalConst { number: 37, text: "Z",   sub: "0",  italic: true,  label: "37: Z0",  detail: "Impedancia del vacío",   value: 376.7303134 },
    PhysicalConst { number: 38, text: "t",   sub: "",   italic: true,  label: "38: t",   detail: "Temperatura Celsius 0",  value: 273.15 },
    PhysicalConst { number: 39, text: "G",   sub: "",   italic: true,  label: "39: G",   detail: "Const. gravitacional",   value: 6.67428e-11 },
    PhysicalConst { number: 40, text: "atm", sub: "",   italic: false, label: "40: atm", detail: "Atmósfera estándar",     value: 101325.0 },
];

pub fn get_physical_const(number: u8) -> Option<&'static PhysicalConst> {
    if (1..=40).contains(&number) {
        Some(&PHYSICAL_CONSTANTS[(number - 1) as usize])
    } else {
        None
    }
}
