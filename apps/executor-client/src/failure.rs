//! Redacts structured transaction errors into bounded operational classes.

use serde_json::Value;

pub const BEST_DIRECTION_QUOTE_INCOMPLETE_CODE: u64 = 6016;
pub const BEST_DIRECTION_QUOTE_INCOMPLETE: &str = "instruction-2-custom-6016";

#[must_use]
pub fn is_best_direction_quote_incomplete(error: &str) -> bool {
    serde_json::from_str::<Value>(error).ok().and_then(|value| {
        value
            .get("InstructionError")
            .and_then(Value::as_array)
            .and_then(|parts| parts.get(1))
            .and_then(|detail| detail.get("Custom"))
            .and_then(Value::as_u64)
    }) == Some(BEST_DIRECTION_QUOTE_INCOMPLETE_CODE)
}

#[must_use]
pub fn classify_transaction_failure(error: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(error) else {
        return "unclassified-transaction-error".to_owned();
    };
    if let Some(parts) = value.get("InstructionError").and_then(Value::as_array) {
        let instruction_index = parts.first().and_then(Value::as_u64).unwrap_or_default();
        let Some(detail) = parts.get(1) else {
            return format!("instruction-{instruction_index}-error");
        };
        if let Some(code) = detail.get("Custom").and_then(Value::as_u64) {
            return format!("instruction-{instruction_index}-custom-{code}");
        }
        if let Some(name) = detail.as_str() {
            return format!(
                "instruction-{instruction_index}-{}",
                sanitize_error_label(name)
            );
        }
        if let Some(name) = detail.as_object().and_then(|object| object.keys().next()) {
            return format!(
                "instruction-{instruction_index}-{}",
                sanitize_error_label(name)
            );
        }
        return format!("instruction-{instruction_index}-error");
    }
    if let Some(name) = value.as_str() {
        return sanitize_error_label(name);
    }
    value
        .as_object()
        .and_then(|object| object.keys().next())
        .map_or_else(
            || "unclassified-transaction-error".to_owned(),
            |name| sanitize_error_label(name),
        )
}

fn sanitize_error_label(value: &str) -> String {
    let mut label = String::with_capacity(value.len().min(64));
    for character in value.chars().take(64) {
        if character.is_ascii_alphanumeric() {
            label.push(character.to_ascii_lowercase());
        } else if !label.ends_with('-') {
            label.push('-');
        }
    }
    let label = label.trim_matches('-');
    if label.is_empty() {
        "unclassified-transaction-error".to_owned()
    } else {
        label.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_structured_failures_without_raw_error_text() {
        assert_eq!(
            classify_transaction_failure(r#"{"InstructionError":[2,{"Custom":6016}]}"#),
            BEST_DIRECTION_QUOTE_INCOMPLETE
        );
        assert!(is_best_direction_quote_incomplete(
            r#"{"InstructionError":[9,{"Custom":6016}]}"#
        ));
        assert!(!is_best_direction_quote_incomplete(
            r#"{"InstructionError":[2,{"Custom":6017}]}"#
        ));
        assert_eq!(
            classify_transaction_failure(r#"{"InstructionError":[2,{"Custom":6017}]}"#),
            "instruction-2-custom-6017"
        );
        assert_eq!(
            classify_transaction_failure(r#"{"InstructionError":[1,"InvalidAccountData"]}"#),
            "instruction-1-invalidaccountdata"
        );
        assert_eq!(
            classify_transaction_failure("not-json"),
            "unclassified-transaction-error"
        );
    }

    #[test]
    fn quote_incomplete_code_matches_the_pinned_executor_idl() {
        let idl: Value =
            serde_json::from_str(include_str!("../../../idl/sol_arb_executor.json")).unwrap();
        let code = idl
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|errors| {
                errors.iter().find(|error| {
                    error.get("name").and_then(Value::as_str)
                        == Some("BestDirectionQuoteIncomplete")
                })
            })
            .and_then(|error| error.get("code"))
            .and_then(Value::as_u64);
        assert_eq!(code, Some(BEST_DIRECTION_QUOTE_INCOMPLETE_CODE));
    }
}
