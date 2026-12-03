use std::fmt;

/// A value held by a PLC tag.
///
/// Covers a minimal set of IEC 61131-3 elementary types for now;
/// more types (BYTE, WORD, TIME, STRING, ...) will follow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    /// `BOOL`
    Bool(bool),
    /// `INT` (16-bit signed)
    Int(i16),
    /// `DINT` (32-bit signed)
    DInt(i32),
    /// `REAL` (32-bit float)
    Real(f32),
}

impl Value {
    /// IEC 61131-3 type name of this value.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "BOOL",
            Value::Int(_) => "INT",
            Value::DInt(_) => "DINT",
            Value::Real(_) => "REAL",
        }
    }

    /// Returns the inner `bool`, or `None` if this is not a `BOOL`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(v) => write!(f, "{}", if *v { "TRUE" } else { "FALSE" }),
            Value::Int(v) => write!(f, "{v}"),
            Value::DInt(v) => write!(f, "{v}"),
            Value::Real(v) => write!(f, "{v}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_bool_as_iec_literal() {
        assert_eq!(Value::Bool(true).to_string(), "TRUE");
        assert_eq!(Value::Bool(false).to_string(), "FALSE");
    }

    #[test]
    fn reports_type_name() {
        assert_eq!(Value::DInt(1).type_name(), "DINT");
    }
}
