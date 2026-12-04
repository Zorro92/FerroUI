//! Stable JSON records and summary statistics shared by measurement cases.

use serde_json::{json, Value};

#[derive(Debug)]
pub struct Failure {
    pub status: &'static str,
    pub detail: String,
    pub egl: Option<i32>,
    pub gl: Option<u32>,
    pub hresult: Option<u32>,
}

pub type Result<T = ()> = std::result::Result<T, Failure>;

impl Failure {
    pub fn new(detail: impl Into<String>) -> Self {
        Self {
            status: "failed",
            detail: detail.into(),
            egl: None,
            gl: None,
            hresult: None,
        }
    }

    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self {
            status: "unsupported",
            ..Self::new(detail)
        }
    }
}

pub fn record(name: &str, parameters: Value, measurements: Value, result: Result) -> Value {
    let (status, detail, egl, gl, hr) = match result {
        Ok(()) => ("ok", None, None, None, None),
        Err(error) => (
            error.status,
            Some(error.detail),
            error.egl.map(|code| format!("0x{code:04X}")),
            error.gl.map(|code| format!("0x{code:04X}")),
            error.hresult.map(|code| format!("0x{:08X}", code)),
        ),
    };
    json!({
        "name": name,
        "parameters": parameters,
        "status": status,
        "detail": detail,
        "errors": { "egl": egl, "gl": gl, "hresult": hr },
        "measurements": measurements
    })
}

/// GetData returns S_FALSE while the GPU still owns the query result.
pub fn query_ready(code: i32) -> Result<bool> {
    if code < 0 {
        return Err(Failure {
            hresult: Some(code as u32),
            ..Failure::new("GetData")
        });
    }
    Ok(code == 0)
}

pub fn stats(mut samples: Vec<f64>, unit: &str) -> Value {
    samples.sort_by(f64::total_cmp);
    if samples.is_empty() {
        return Value::Null;
    }
    let mid = samples.len() / 2;
    let median = if samples.len().is_multiple_of(2) {
        (samples[mid - 1] + samples[mid]) / 2.0
    } else {
        samples[mid]
    };
    json!({
        "unit": unit,
        "samples": samples.len(),
        "min": samples.first(),
        "median": median,
        "max": samples.last()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_keep_missing_and_present_error_codes_distinct() {
        let mut failure = Failure::unsupported("format");
        failure.hresult = Some(0x887a0004);
        let entry = record("format", json!({}), json!({}), Err(failure));
        assert_eq!(entry["status"], "unsupported");
        assert_eq!(entry["errors"]["hresult"], "0x887A0004");
        assert!(entry["errors"]["gl"].is_null());
    }

    #[test]
    fn get_data_distinguishes_pending_queries_from_errors() {
        assert!(!query_ready(1).expect("S_FALSE is pending"));
        assert!(query_ready(0).expect("S_OK is ready"));
        let code = 0x887a0005;
        assert_eq!(
            query_ready(code as i32)
                .expect_err("device removed")
                .hresult,
            Some(code)
        );
    }

    #[test]
    fn even_samples_have_an_interpolated_median() {
        assert_eq!(stats(vec![1.0, 4.0, 2.0, 3.0], "MB/s")["median"], 2.5);
        assert!(stats(vec![], "MB/s").is_null());
    }
}
