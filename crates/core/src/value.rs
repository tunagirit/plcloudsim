use std::fmt;

/// A value held by a PLC tag.
///
/// Covers the IEC 61131-3 elementary types. Bit strings (`BYTE` … `LWORD`)
/// are shown in hexadecimal, `TIME` is stored in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `BOOL`
    Bool(bool),
    /// `SINT` (8-bit signed)
    SInt(i8),
    /// `INT` (16-bit signed)
    Int(i16),
    /// `DINT` (32-bit signed)
    DInt(i32),
    /// `LINT` (64-bit signed)
    LInt(i64),
    /// `USINT` (8-bit unsigned)
    USInt(u8),
    /// `UINT` (16-bit unsigned)
    UInt(u16),
    /// `UDINT` (32-bit unsigned)
    UDInt(u32),
    /// `ULINT` (64-bit unsigned)
    ULInt(u64),
    /// `BYTE` (8-bit bit string)
    Byte(u8),
    /// `WORD` (16-bit bit string)
    Word(u16),
    /// `DWORD` (32-bit bit string)
    DWord(u32),
    /// `LWORD` (64-bit bit string)
    LWord(u64),
    /// `REAL` (32-bit float)
    Real(f32),
    /// `LREAL` (64-bit float)
    LReal(f64),
    /// `TIME`, in milliseconds
    Time(i64),
    /// `STRING`
    String(String),
}

impl Value {
    /// IEC 61131-3 type name of this value.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "BOOL",
            Value::SInt(_) => "SINT",
            Value::Int(_) => "INT",
            Value::DInt(_) => "DINT",
            Value::LInt(_) => "LINT",
            Value::USInt(_) => "USINT",
            Value::UInt(_) => "UINT",
            Value::UDInt(_) => "UDINT",
            Value::ULInt(_) => "ULINT",
            Value::Byte(_) => "BYTE",
            Value::Word(_) => "WORD",
            Value::DWord(_) => "DWORD",
            Value::LWord(_) => "LWORD",
            Value::Real(_) => "REAL",
            Value::LReal(_) => "LREAL",
            Value::Time(_) => "TIME",
            Value::String(_) => "STRING",
        }
    }

    /// Returns the inner `bool`, or `None` if this is not a `BOOL`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// `true` if both values have the same type.
    pub fn same_type(&self, other: &Value) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Formats a duration in milliseconds as an IEC literal, e.g. `T#1h30m5s`.
pub fn format_duration(ms: i64) -> String {
    if ms == 0 {
        return "T#0ms".to_string();
    }
    let sign = if ms < 0 { "-" } else { "" };
    let mut rest = ms.unsigned_abs();
    let mut out = format!("T#{sign}");
    for (unit, size) in [
        ("d", 86_400_000),
        ("h", 3_600_000),
        ("m", 60_000),
        ("s", 1_000),
        ("ms", 1),
    ] {
        if rest >= size {
            out.push_str(&format!("{}{unit}", rest / size));
            rest %= size;
        }
    }
    out
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(v) => write!(f, "{}", if *v { "TRUE" } else { "FALSE" }),
            Value::SInt(v) => write!(f, "{v}"),
            Value::Int(v) => write!(f, "{v}"),
            Value::DInt(v) => write!(f, "{v}"),
            Value::LInt(v) => write!(f, "{v}"),
            Value::USInt(v) => write!(f, "{v}"),
            Value::UInt(v) => write!(f, "{v}"),
            Value::UDInt(v) => write!(f, "{v}"),
            Value::ULInt(v) => write!(f, "{v}"),
            Value::Byte(v) => write!(f, "16#{v:02X}"),
            Value::Word(v) => write!(f, "16#{v:04X}"),
            Value::DWord(v) => write!(f, "16#{v:08X}"),
            Value::LWord(v) => write!(f, "16#{v:016X}"),
            // Debug formatting keeps the decimal point: 3.0 instead of 3.
            Value::Real(v) => write!(f, "{v:?}"),
            Value::LReal(v) => write!(f, "{v:?}"),
            Value::Time(v) => write!(f, "{}", format_duration(*v)),
            Value::String(v) => write!(f, "{v}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_iec_style() {
        assert_eq!(Value::Bool(true).to_string(), "TRUE");
        assert_eq!(Value::Bool(false).to_string(), "FALSE");
        assert_eq!(Value::Word(0xFF).to_string(), "16#00FF");
        assert_eq!(Value::Real(3.0).to_string(), "3.0");
        assert_eq!(Value::String("abc".into()).to_string(), "abc");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0), "T#0ms");
        assert_eq!(format_duration(1_500), "T#1s500ms");
        assert_eq!(format_duration(5_405_000), "T#1h30m5s");
        assert_eq!(format_duration(-2_000), "T#-2s");
    }

    #[test]
    fn reports_type_name() {
        assert_eq!(Value::DInt(1).type_name(), "DINT");
        assert_eq!(Value::Time(1).type_name(), "TIME");
    }

    #[test]
    fn compares_types() {
        assert!(Value::Int(1).same_type(&Value::Int(2)));
        assert!(!Value::Int(1).same_type(&Value::DInt(1)));
    }
}
