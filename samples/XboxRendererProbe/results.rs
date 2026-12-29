//! The outcome of a case and its record in the result file.

use serde_json::{json, Value};

/// Why a case did not pass: the call that failed and the code it returned.
#[derive(Clone, Debug)]
pub struct Failure {
    pub status: &'static str,
    pub detail: String,
    pub egl: Option<i32>,
    pub hresult: Option<u32>,
}

pub type Result<T = ()> = std::result::Result<T, Failure>;

impl Failure {
    pub fn new(detail: impl Into<String>) -> Self {
        Self {
            status: "failed",
            detail: detail.into(),
            egl: None,
            hresult: None,
        }
    }

    /// The system does not offer the route at all: a library or entry point is missing.
    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self {
            status: "unsupported",
            ..Self::new(detail)
        }
    }

    /// `call` returned the failure code `hresult`.
    pub fn hresult(call: impl Into<String>, hresult: u32) -> Self {
        Self {
            hresult: Some(hresult),
            ..Self::new(call)
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"status": self.status, "detail": self.detail, "errors": self.errors()})
    }

    fn errors(&self) -> Value {
        json!({
            "egl": self.egl.map(|code| format!("0x{code:04X}")),
            "hresult": self.hresult.map(hex),
        })
    }
}

pub fn hex(code: u32) -> String {
    format!("0x{code:08X}")
}

/// Fails with `call` when `code` is a failure HRESULT.
pub fn check(call: &str, code: i32) -> Result {
    if code < 0 {
        Err(Failure::hresult(call, code as u32))
    } else {
        Ok(())
    }
}

/// The record of a finished case.
pub fn record(name: &str, parameters: &Value, measurements: Value, result: &Result) -> Value {
    let (status, detail, errors) = match result {
        Ok(()) => ("ok", Value::Null, json!({"egl": null, "hresult": null})),
        Err(error) => (error.status, json!(error.detail), error.errors()),
    };
    json!({
        "name": name,
        "parameters": parameters,
        "status": status,
        "detail": detail,
        "errors": errors,
        "measurements": measurements
    })
}

/// A measurement that may fail without failing its case.
pub fn nested(result: Result<Value>) -> Value {
    result.unwrap_or_else(|error| error.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_records_the_call_and_the_code() {
        let error = Failure::hresult("CreateSwapChainForCoreWindow", 0x887A_0001);
        let row = record(
            "swapchain_d3d12",
            &json!({"frames": 60}),
            json!({}),
            &Err(error),
        );
        assert_eq!(row["status"], "failed");
        assert_eq!(row["detail"], "CreateSwapChainForCoreWindow");
        assert_eq!(row["errors"]["hresult"], "0x887A0001");
        assert!(row["errors"]["egl"].is_null());
        assert_eq!(row["parameters"]["frames"], 60);
    }

    #[test]
    fn a_pass_has_no_detail_and_no_codes() {
        let row = record("d3d12_device", &json!({}), json!({"levels": 4}), &Ok(()));
        assert_eq!(row["status"], "ok");
        assert!(row["detail"].is_null());
        assert!(row["errors"]["hresult"].is_null());
        assert_eq!(row["measurements"]["levels"], 4);
    }

    #[test]
    fn only_negative_codes_are_failures() {
        assert!(check("Present", 0).is_ok());
        assert!(
            check("Present", 0x087A_0001).is_ok(),
            "DXGI_STATUS_OCCLUDED"
        );
        let error = check("Present", 0x887A_0005_u32 as i32).expect_err("device removed");
        assert_eq!(error.hresult, Some(0x887A_0005));
    }

    #[test]
    fn a_nested_failure_stays_a_value() {
        let value = nested(Err(Failure::unsupported("dxcompiler.dll")));
        assert_eq!(value["status"], "unsupported");
        assert_eq!(nested(Ok(json!(7))), 7);
    }
}
