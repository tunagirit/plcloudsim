//! JSON encoding of tag values (protocol section 3.1).

use plcloudsim_core::Value;
use serde_json::{Value as Json, json};

/// `{ "type": "INT", "value": 42 }`
pub fn encode(value: &Value) -> Json {
    let v = match value {
        Value::Bool(b) => json!(b),
        Value::SInt(n) => json!(n),
        Value::Int(n) => json!(n),
        Value::DInt(n) => json!(n),
        Value::USInt(n) | Value::Byte(n) => json!(n),
        Value::UInt(n) | Value::Word(n) => json!(n),
        Value::UDInt(n) | Value::DWord(n) => json!(n),
        // 64-bit integers are strings: JSON numbers lose precision above 2^53.
        Value::LInt(n) => json!(n.to_string()),
        Value::ULInt(n) | Value::LWord(n) => json!(n.to_string()),
        // NaN and infinity have no JSON representation and become null.
        Value::Real(r) => json!(r),
        Value::LReal(r) => json!(r),
        Value::Time(ms) => json!(ms),
        Value::String(s) => json!(s),
    };
    json!({ "type": value.type_name(), "value": v })
}

/// Why a JSON value could not be decoded.
#[derive(Debug, PartialEq)]
pub enum DecodeError {
    /// Not of the form `{ "type": ..., "value": ... }`, or out of range.
    Invalid(String),
    /// The `type` names no known type.
    UnknownType(String),
}

fn int<T: TryFrom<i128>>(v: &Json, ty: &str) -> Result<T, DecodeError> {
    let n: Option<i128> = match v {
        Json::Number(n) => n
            .as_i64()
            .map(i128::from)
            .or_else(|| n.as_u64().map(i128::from)),
        Json::String(s) => s.trim().parse().ok(),
        _ => None,
    };
    let n = n.ok_or_else(|| DecodeError::Invalid(format!("{ty} value must be an integer")))?;
    T::try_from(n).map_err(|_| DecodeError::Invalid(format!("{n} is out of range for {ty}")))
}

fn real(v: &Json, ty: &str) -> Result<f64, DecodeError> {
    match v {
        Json::Number(n) => n.as_f64(),
        Json::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or_else(|| DecodeError::Invalid(format!("{ty} value must be a number")))
}

/// Decodes `{ "type": "INT", "value": 42 }`.
pub fn decode(json: &Json) -> Result<Value, DecodeError> {
    let (Some(ty), Some(v)) = (json.get("type").and_then(Json::as_str), json.get("value")) else {
        return Err(DecodeError::Invalid(
            "expected { \"type\": ..., \"value\": ... }".to_string(),
        ));
    };
    let ty = ty.to_ascii_uppercase();
    let t = ty.as_str();
    Ok(match t {
        "BOOL" => Value::Bool(
            v.as_bool()
                .ok_or_else(|| DecodeError::Invalid("BOOL value must be true or false".into()))?,
        ),
        "SINT" => Value::SInt(int(v, t)?),
        "INT" => Value::Int(int(v, t)?),
        "DINT" => Value::DInt(int(v, t)?),
        "LINT" => Value::LInt(int(v, t)?),
        "USINT" => Value::USInt(int(v, t)?),
        "UINT" => Value::UInt(int(v, t)?),
        "UDINT" => Value::UDInt(int(v, t)?),
        "ULINT" => Value::ULInt(int(v, t)?),
        "BYTE" => Value::Byte(int(v, t)?),
        "WORD" => Value::Word(int(v, t)?),
        "DWORD" => Value::DWord(int(v, t)?),
        "LWORD" => Value::LWord(int(v, t)?),
        "REAL" => Value::Real(real(v, t)? as f32),
        "LREAL" => Value::LReal(real(v, t)?),
        "TIME" => Value::Time(int(v, t)?),
        "STRING" => Value::String(
            v.as_str()
                .ok_or_else(|| DecodeError::Invalid("STRING value must be a string".into()))?
                .to_string(),
        ),
        _ => return Err(DecodeError::UnknownType(ty)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_type() {
        let values = [
            Value::Bool(true),
            Value::SInt(-8),
            Value::Int(-120),
            Value::DInt(100_000),
            Value::LInt(-9_000_000_000_000_000_000),
            Value::USInt(200),
            Value::UInt(65535),
            Value::UDInt(u32::MAX),
            Value::ULInt(u64::MAX),
            Value::Byte(0xAB),
            Value::Word(0xABCD),
            Value::DWord(0xDEAD_BEEF),
            Value::LWord(u64::MAX),
            Value::Real(3.5),
            Value::LReal(0.1),
            Value::Time(-1500),
            Value::String("héllo".into()),
        ];
        for v in values {
            assert_eq!(decode(&encode(&v)), Ok(v.clone()), "{v:?}");
        }
    }

    #[test]
    fn sixty_four_bit_values_are_strings() {
        assert_eq!(
            encode(&Value::ULInt(u64::MAX)),
            json!({ "type": "ULINT", "value": "18446744073709551615" })
        );
    }

    #[test]
    fn rejects_bad_values() {
        assert_eq!(
            decode(&json!({ "type": "INT", "value": 40000 })),
            Err(DecodeError::Invalid("40000 is out of range for INT".into()))
        );
        assert_eq!(
            decode(&json!({ "type": "BOOL", "value": 1 })),
            Err(DecodeError::Invalid(
                "BOOL value must be true or false".into()
            ))
        );
        assert_eq!(
            decode(&json!({ "type": "FOO", "value": 1 })),
            Err(DecodeError::UnknownType("FOO".into()))
        );
    }
}
