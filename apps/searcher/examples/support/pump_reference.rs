//! Diagnostic official-IDL scalar inspection; never a production schema pin.
use anyhow::{bail, ensure, Context, Result};
use arb_contracts::Address;
use serde_json::{json, Value};

// Diagnostic scalar inspection derives offsets/types from the hash-checked official
// reference IDL. It never quotes a trade or changes the production protocol pin.
pub fn pool_fields(data: &[u8], schema: &Value) -> Result<Value> {
    let fields = schema["types"]
        .as_array()
        .context("IDL types absent")?
        .iter()
        .find(|v| v["name"] == "Pool")
        .and_then(|v| v.pointer("/type/fields"))
        .and_then(Value::as_array)
        .context("IDL Pool fields absent")?;
    let discriminator: Vec<u8> = schema["accounts"]
        .as_array()
        .context("IDL accounts absent")?
        .iter()
        .find(|v| v["name"] == "Pool")
        .context("IDL Pool account absent")?["discriminator"]
        .as_array()
        .context("IDL discriminator absent")?
        .iter()
        .map(|v| {
            v.as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .context("invalid discriminator")
        })
        .collect::<Result<_>>()?;
    ensure!(
        discriminator.len() == 8 && data.starts_with(&discriminator),
        "Pool discriminator mismatch"
    );
    let mut offset = 8_usize;
    let mut result = json!({});
    for field in fields {
        let name = field["name"].as_str().context("IDL field name absent")?;
        let kind = field["type"]
            .as_str()
            .context("unsupported diagnostic IDL type")?;
        let size = match kind {
            "u8" | "bool" => 1,
            "u16" => 2,
            "u64" => 8,
            "i128" => 16,
            "pubkey" => 32,
            _ => bail!("unsupported diagnostic scalar"),
        };
        let end = offset.checked_add(size).context("IDL offset overflow")?;
        let value = match data.get(offset..end) {
            None => json!({"unavailable":"account shorter than reference layout"}),
            Some(bytes) => match kind {
                "u8" => json!(bytes[0]),
                "bool" => {
                    ensure!(bytes[0] <= 1, "invalid Pool bool");
                    json!(bytes[0] == 1)
                }
                "u16" => json!(u16::from_le_bytes(bytes.try_into()?)),
                "u64" => json!(u64::from_le_bytes(bytes.try_into()?)),
                "i128" => json!(i128::from_le_bytes(bytes.try_into()?).to_string()),
                "pubkey" => json!(Address::new(bytes.try_into()?).to_string()),
                _ => unreachable!(),
            },
        };
        result[name] = value;
        offset = end;
    }
    Ok(result)
}
