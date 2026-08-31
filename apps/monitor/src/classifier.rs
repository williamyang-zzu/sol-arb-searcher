//! Normalizes landed, reverted, expired, and transport-uncertain outcomes.

use arb_contracts::MonitorErrorClass;

#[must_use]
pub fn rpc_error(error: &str) -> (MonitorErrorClass, &'static str) {
    if error.contains("429") {
        (MonitorErrorClass::RpcRateLimited, "rpc-rate-limited")
    } else if error.contains("transport failed") || error.contains("timed out") {
        (MonitorErrorClass::RpcTransport, "rpc-transport")
    } else {
        (MonitorErrorClass::RpcResponse, "rpc-response")
    }
}

#[must_use]
pub fn program_error(error: &str) -> (MonitorErrorClass, String) {
    (
        MonitorErrorClass::ProgramRollback,
        sol_arb_executor_client::failure::classify_transaction_failure(error),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifications_are_bounded_and_redacted() {
        assert_eq!(rpc_error("HTTP 429").1, "rpc-rate-limited");
        assert_eq!(
            program_error(r#"{"InstructionError":[2,{"Custom":6017}]}"#).1,
            "instruction-2-no-profitable-direction"
        );
    }
}
