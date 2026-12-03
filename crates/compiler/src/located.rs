//! Variables located at direct addresses (`Start AT %IX0.0 : BOOL`).
//!
//! The memory areas of a PLC (inputs, outputs, bit memory, ...) are byte
//! arrays, so `%QB0` and `%QX0.0` … `%QX0.7` are the same memory and `%MW10`
//! holds `%MB10` (high byte) and `%MB11` (low byte), big-endian as on S7
//! CPUs. Every located variable keeps its own slot; writing one updates the
//! slots of all located variables that overlap it.
//!
//! An address is `%` + area + size + byte[.bit]. The area is any letters
//! (`I`, `Q`, `M`, `V`, `SM`, `AI`, ...), the size `X` (bit, may be left
//! out), `B`, `W` or `D`.

use plcloudsim_core::Value;

use crate::ir::Elem;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub area: String,
    pub byte: u32,
    /// `Some` for a bit.
    pub bit: Option<u8>,
    /// Size in bytes (1 for a bit).
    pub size: u32,
}

/// A located variable of a compiled program.
#[derive(Debug, Clone)]
pub struct Located {
    pub slot: usize,
    pub elem: Elem,
    pub at: Location,
    /// Indices (into the program's located list) of the variables sharing memory with this one.
    pub overlaps: Vec<usize>,
}

/// Parses the text after `%`.
pub fn parse_location(text: &str) -> Result<Location, String> {
    let bad = || format!("'%{text}' is not a direct address; write e.g. %IX0.0, %QB0, %MW10");
    let split = text.find(|c: char| c.is_ascii_digit()).ok_or_else(bad)?;
    let (letters, rest) = text.split_at(split);
    let (number, bit) = match rest.split_once('.') {
        Some((n, b)) => (n, Some(b)),
        None => (rest, None),
    };
    let byte: u32 = number.parse().map_err(|_| bad())?;
    let (area, size, bit) = match bit {
        Some(b) => {
            let bit: u8 = b
                .parse()
                .ok()
                .filter(|b| *b < 8)
                .ok_or_else(|| format!("'%{text}': the bit is 0 … 7"))?;
            let area = match letters.strip_suffix('X') {
                Some(a) if !a.is_empty() => a,
                _ => letters,
            };
            (area, 1, Some(bit))
        }
        None => {
            let (area, size) = match letters.chars().last() {
                Some('B') => (&letters[..letters.len() - 1], 1),
                Some('W') => (&letters[..letters.len() - 1], 2),
                Some('D') => (&letters[..letters.len() - 1], 4),
                _ => {
                    return Err(format!(
                        "'%{text}': a bit needs its number (%IX0.0); bytes, words and double words are B, W, D"
                    ));
                }
            };
            (area, size, None)
        }
    };
    if area.is_empty() || !area.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(bad());
    }
    Ok(Location {
        area: area.to_string(),
        byte,
        bit,
        size,
    })
}

/// Checks that a variable of type `elem` fits the location.
pub fn check_type(at: &Location, elem: Elem) -> Result<(), String> {
    let size = match elem {
        Elem::Bool => 0,
        Elem::Byte | Elem::SInt | Elem::USInt => 1,
        Elem::Word | Elem::Int | Elem::UInt => 2,
        Elem::DWord | Elem::DInt | Elem::UDInt | Elem::Real => 4,
        _ => {
            return Err(format!(
                "a {} can't be located at a direct address",
                elem.name()
            ));
        }
    };
    let ok = if size == 0 {
        at.bit.is_some()
    } else {
        at.bit.is_none() && at.size == size
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "a {} doesn't fit this address ({})",
            elem.name(),
            describe(at)
        ))
    }
}

fn describe(at: &Location) -> &'static str {
    match (at.bit, at.size) {
        (Some(_), _) => "a bit",
        (_, 1) => "a byte",
        (_, 2) => "a word",
        _ => "a double word",
    }
}

/// Do two locations share memory?
pub fn overlap(a: &Location, b: &Location) -> bool {
    if a.area != b.area || a.byte >= b.byte + b.size || b.byte >= a.byte + a.size {
        return false;
    }
    match (a.bit, b.bit) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    }
}

/// The bytes of a value, big-endian. A BOOL gives one byte with its bit set.
fn to_bytes(v: &Value, at: &Location) -> Vec<u8> {
    match v {
        Value::Bool(b) => vec![u8::from(*b) << at.bit.unwrap_or(0)],
        Value::Byte(x) | Value::USInt(x) => vec![*x],
        Value::SInt(x) => x.to_be_bytes().to_vec(),
        Value::Word(x) | Value::UInt(x) => x.to_be_bytes().to_vec(),
        Value::Int(x) => x.to_be_bytes().to_vec(),
        Value::DWord(x) | Value::UDInt(x) => x.to_be_bytes().to_vec(),
        Value::DInt(x) => x.to_be_bytes().to_vec(),
        Value::Real(x) => x.to_bits().to_be_bytes().to_vec(),
        _ => vec![0; at.size as usize],
    }
}

fn from_bytes(bytes: &[u8], elem: Elem, at: &Location) -> Value {
    let b2 = || [bytes[0], bytes[1]];
    let b4 = || [bytes[0], bytes[1], bytes[2], bytes[3]];
    match elem {
        Elem::Bool => Value::Bool(bytes[0] >> at.bit.unwrap_or(0) & 1 == 1),
        Elem::Byte => Value::Byte(bytes[0]),
        Elem::USInt => Value::USInt(bytes[0]),
        Elem::SInt => Value::SInt(i8::from_be_bytes([bytes[0]])),
        Elem::Word => Value::Word(u16::from_be_bytes(b2())),
        Elem::UInt => Value::UInt(u16::from_be_bytes(b2())),
        Elem::Int => Value::Int(i16::from_be_bytes(b2())),
        Elem::DWord => Value::DWord(u32::from_be_bytes(b4())),
        Elem::UDInt => Value::UDInt(u32::from_be_bytes(b4())),
        Elem::DInt => Value::DInt(i32::from_be_bytes(b4())),
        Elem::Real => Value::Real(f32::from_bits(u32::from_be_bytes(b4()))),
        _ => Value::Bool(false),
    }
}

/// After `located[index]` was written, updates the variables overlapping it.
pub fn propagate(located: &[Located], index: usize, mem: &mut [Value]) {
    let src = &located[index];
    let src_bytes = to_bytes(&mem[src.slot], &src.at);
    for &k in &src.overlaps {
        let dst = &located[k];
        let mut bytes = to_bytes(&mem[dst.slot], &dst.at);
        for (i, byte) in bytes.iter_mut().enumerate() {
            let address = dst.at.byte + i as u32;
            if address < src.at.byte || address >= src.at.byte + src.at.size {
                continue;
            }
            let from = src_bytes[(address - src.at.byte) as usize];
            *byte = match (src.at.bit, dst.at.bit) {
                // A bit changes one bit of the byte.
                (Some(b), None) => (*byte & !(1 << b)) | (from & (1 << b)),
                _ => from,
            };
        }
        mem[dst.slot] = from_bytes(&bytes, dst.elem, &dst.at);
    }
}

/// Links every located variable to the ones it overlaps.
pub fn link(located: &mut [Located]) {
    // Group by area and byte, so that large programs stay fast.
    let mut by_byte: std::collections::HashMap<(String, u32), Vec<usize>> =
        std::collections::HashMap::new();
    for (i, l) in located.iter().enumerate() {
        for b in l.at.byte..l.at.byte + l.at.size {
            by_byte.entry((l.at.area.clone(), b)).or_default().push(i);
        }
    }
    for i in 0..located.len() {
        let mut found = Vec::new();
        let at = located[i].at.clone();
        for b in at.byte..at.byte + at.size {
            for &k in &by_byte[&(at.area.clone(), b)] {
                if k != i && !found.contains(&k) && overlap(&at, &located[k].at) {
                    found.push(k);
                }
            }
        }
        located[i].overlaps = found;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_addresses() {
        let l = |t: &str| parse_location(t).unwrap();
        assert_eq!(
            l("IX0.3"),
            Location {
                area: "I".into(),
                byte: 0,
                bit: Some(3),
                size: 1
            }
        );
        assert_eq!(l("I1.7").bit, Some(7));
        assert_eq!(l("SM0.1").area, "SM");
        assert_eq!(l("QB0").size, 1);
        assert_eq!(
            l("VW100"),
            Location {
                area: "V".into(),
                byte: 100,
                bit: None,
                size: 2
            }
        );
        assert_eq!(l("AIW2").area, "AI");
        assert_eq!(l("SMD10").size, 4);
        assert!(parse_location("I0.8").is_err());
        assert!(parse_location("M10").is_err());
    }

    #[test]
    fn overlapping_memory() {
        let l = |t: &str| parse_location(t).unwrap();
        assert!(overlap(&l("MW10"), &l("MB11")));
        assert!(overlap(&l("MW10"), &l("M11.2")));
        assert!(!overlap(&l("MW10"), &l("MB12")));
        assert!(!overlap(&l("M0.0"), &l("M0.1")));
        assert!(!overlap(&l("I0.0"), &l("Q0.0")));
    }

    fn run(src: &str) -> plcloudsim_core::Plc {
        let program = crate::StProgram::compile(src).expect("compiles");
        let mut plc = plcloudsim_core::Plc::new();
        plc.load_program(Box::new(program));
        plc.start();
        plc
    }

    #[test]
    fn bytes_bits_and_words_share_memory() {
        let mut plc = run("VAR_GLOBAL
                q0 AT %QX0.0 : BOOL; q7 AT %QX0.7 : BOOL; qb AT %QB0 : BYTE;
                mw AT %MW10 : INT; mb11 AT %MB11 : BYTE; m11 AT %MX11.1 : BOOL;
                v AT %VD0 : DINT; r AT %VD4 : REAL; vw AT %VW6 : WORD;
                init AT %VW20 : INT := 258; low AT %VB21 : BYTE;
                i0 AT %I0.0 : BOOL; ib AT %IB0 : BYTE;
                step : INT;
            END_VAR
            PROGRAM Main
                step := step + 1;
                IF step = 1 THEN qb := 16#81; mw := 258; r := 1.0; END_IF;
                IF step = 2 THEN q0 := FALSE; m11 := FALSE; END_IF;
            END_PROGRAM");
        let ms = std::time::Duration::from_millis(10);
        plc.scan(ms);
        let get = |plc: &plcloudsim_core::Plc, n: &str| plc.tags().get(n).cloned().unwrap();
        assert_eq!(get(&plc, "q0"), Value::Bool(true));
        assert_eq!(get(&plc, "q7"), Value::Bool(true));
        assert_eq!(get(&plc, "mb11"), Value::Byte(2));
        assert_eq!(get(&plc, "m11"), Value::Bool(true));
        assert_eq!(get(&plc, "vw"), Value::Word(0));
        assert_eq!(
            get(&plc, "low"),
            Value::Byte(2),
            "initial values are shared"
        );
        let _ = get(&plc, "v");
        assert_eq!(f32::from_bits(0x3F80_0000), 1.0);
        plc.scan(ms);
        assert_eq!(get(&plc, "qb"), Value::Byte(0x80));
        assert_eq!(get(&plc, "mw"), Value::Int(256));
        // A write from outside (an input switch) reaches the byte.
        plc.tags_mut().set("i0", Value::Bool(true));
        plc.scan(ms);
        assert_eq!(get(&plc, "ib"), Value::Byte(1));
        plc.tags_mut().set("ib", Value::Byte(0));
        plc.scan(ms);
        assert_eq!(get(&plc, "i0"), Value::Bool(false));
    }

    #[test]
    fn reports_bad_locations() {
        let errors = crate::compile("VAR_GLOBAL a AT %QB0 : INT; b AT %M10 : BYTE; END_VAR PROGRAM Main VAR c AT %Q0.0 : BOOL; END_VAR END_PROGRAM").unwrap_err();
        let text: Vec<_> = errors.iter().map(|e| e.message.clone()).collect();
        assert!(text.iter().any(|m| m.contains("doesn't fit")), "{text:?}");
        assert!(
            text.iter().any(|m| m.contains("needs its number")),
            "{text:?}"
        );
        assert!(text.iter().any(|m| m.contains("only global")), "{text:?}");
    }
}
