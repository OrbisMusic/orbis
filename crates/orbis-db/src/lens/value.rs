use sea_query::Value;

pub(super) fn sea_to_rusqlite_value(v: Value) -> rusqlite::types::Value {
    match v {
        Value::Bool(Some(b)) => rusqlite::types::Value::Integer(i64::from(b)),
        Value::TinyInt(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::SmallInt(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::Int(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::BigInt(Some(n)) => rusqlite::types::Value::Integer(n),
        Value::TinyUnsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::SmallUnsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::Unsigned(Some(n)) => rusqlite::types::Value::Integer(i64::from(n)),
        Value::BigUnsigned(Some(n)) => rusqlite::types::Value::Integer(n as i64),
        Value::Float(Some(f)) => rusqlite::types::Value::Real(f64::from(f)),
        Value::Double(Some(f)) => rusqlite::types::Value::Real(f),
        Value::String(Some(s)) => rusqlite::types::Value::Text(s),
        Value::Bytes(Some(b)) => rusqlite::types::Value::Blob(b),
        _ => rusqlite::types::Value::Null,
    }
}
