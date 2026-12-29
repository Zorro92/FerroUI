//! The result file, written before and after every case, and what a later start makes of it.
//!
//! A case is `started` in the file while it runs. When the process ends in the middle of one, the
//! next start finds that record, marks the case `crashed`, and goes on with the cases that have no
//! record. A case the user or the system interrupted is `interrupted` instead and runs again.

use crate::results::{record, Result};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

const STARTED: &str = "started";
const INTERRUPTED: &str = "interrupted";
const CRASHED: &str = "crashed";
/// The record that holds the identity of the build whose results the file has.
const RUN: &str = "run";
/// The record that ends a complete run: the next start begins a new one.
const SUMMARY: &str = "summary";

pub struct Journal {
    path: Option<PathBuf>,
    records: Vec<Value>,
    write_error: Option<String>,
}

impl Journal {
    /// Continues the unfinished run of the same `build` in the file at `path`, or starts a new one.
    pub fn open(path: Option<PathBuf>, build: &str) -> Self {
        let records = path
            .as_deref()
            .and_then(read_records)
            .and_then(|records| resume(records, build))
            .unwrap_or_else(|| {
                vec![record(
                    RUN,
                    &json!({"build": build}),
                    json!({"starts": 0}),
                    &Ok(()),
                )]
            });
        let mut journal = Self {
            path,
            records,
            write_error: None,
        };
        let starts = &mut journal.records[0]["measurements"]["starts"];
        *starts = json!(starts.as_u64().unwrap_or(0) + 1);
        journal.save(true);
        journal
    }

    #[cfg(test)]
    fn records(&self) -> &[Value] {
        &self.records
    }

    /// The status of the case, when it has a record.
    pub fn status(&self, name: &str, parameters: &Value) -> Option<&str> {
        self.records
            .iter()
            .find(|row| row["name"] == name && row["parameters"] == *parameters)
            .and_then(|row| row["status"].as_str())
    }

    /// Writes that the case runs now. Exactly one case can run at a time.
    pub fn start(&mut self, name: &str, parameters: &Value) {
        let mut row = record(name, parameters, json!({}), &Ok(()));
        row["status"] = json!(STARTED);
        self.records.push(row);
        self.save(true);
    }

    /// Writes the call the running case makes next, so a crash shows it.
    pub fn step(&mut self, call: &str) {
        if let Some(row) = self.running() {
            row["detail"] = json!(call);
            self.save(false);
        }
    }

    /// Writes that the running case is interrupted, or goes on after an interruption.
    pub fn set_interrupted(&mut self, interrupted: bool) {
        if let Some(row) = self.running() {
            row["status"] = json!(if interrupted { INTERRUPTED } else { STARTED });
            self.save(true);
        }
    }

    /// Replaces the record of the running case with its outcome.
    pub fn finish(&mut self, measurements: Value, result: &Result) {
        if let Some(row) = self.running() {
            let name = row["name"].as_str().unwrap_or_default().to_owned();
            *row = record(&name, &row["parameters"].clone(), measurements, result);
            self.save(true);
        }
    }

    /// How many cases ended with each status.
    pub fn counts(&self) -> Value {
        let mut counts = json!({});
        for row in self.records.iter().filter(|row| row["name"] != RUN) {
            let status = row["status"].as_str().unwrap_or("unknown");
            counts[status] = json!(counts[status].as_u64().unwrap_or(0) + 1);
        }
        counts
    }

    pub fn any_crashed(&self) -> bool {
        self.records.iter().any(|row| row["status"] == CRASHED)
    }

    /// Ends the run, so the next start begins a new one.
    pub fn finish_run(&mut self) {
        let row = record(SUMMARY, &json!({}), self.counts(), &Ok(()));
        self.records.push(row);
        self.save(true);
    }

    /// The last failure to write the file, reported once.
    pub fn take_write_error(&mut self) -> Option<String> {
        self.write_error.take()
    }

    fn running(&mut self) -> Option<&mut Value> {
        self.records
            .last_mut()
            .filter(|row| row["status"] == STARTED || row["status"] == INTERRUPTED)
    }

    /// `sync` waits for the disk, for the records that must survive a restart of the console.
    fn save(&mut self, sync: bool) {
        let Some(path) = &self.path else { return };
        if let Err(error) = write_records(path, &self.records, sync) {
            self.write_error = Some(error.to_string());
        }
    }
}

fn read_records(path: &Path) -> Option<Vec<Value>> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The new content goes to a file beside `path` first: a crash leaves the old or the new records,
/// never a part of them.
fn write_records(path: &Path, records: &[Value], sync: bool) -> std::io::Result<()> {
    let temporary = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(records)?)?;
    if sync {
        file.sync_all()?;
    }
    drop(file);
    std::fs::rename(temporary, path)
}

/// The records a run of `build` continues from, or `None` when it has to start over.
fn resume(mut records: Vec<Value>, build: &str) -> Option<Vec<Value>> {
    let run = records.first()?;
    let same_build = run["name"] == RUN && run["parameters"]["build"] == build;
    if !same_build || records.iter().any(|row| row["name"] == SUMMARY) {
        return None;
    }
    records.retain(|row| row["status"] != INTERRUPTED);
    for row in records.iter_mut().filter(|row| row["status"] == STARTED) {
        row["status"] = json!(CRASHED);
        row["detail"] = json!(match row["detail"].as_str() {
            Some(call) => format!("The process ended in this case. Last step: {call}"),
            None => "The process ended in this case, before its first step".to_owned(),
        });
    }
    Some(records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::Failure;

    /// A result file of its own for each test, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("renderer-probe-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&folder).expect("a folder for the test");
            Self(folder)
        }

        fn open(&self, build: &str) -> Journal {
            Journal::open(Some(self.0.join("results.json")), build)
        }

        fn on_disk(&self) -> Vec<Value> {
            read_records(&self.0.join("results.json")).expect("a readable result file")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_case_is_on_disk_before_and_after_it_runs() {
        let folder = Folder::new("before-and-after");
        let mut journal = folder.open("1");
        journal.start("d3d12_device", &json!({"level": "12_0"}));
        assert_eq!(folder.on_disk()[1]["status"], "started");
        journal.step("D3D12CreateDevice");
        assert_eq!(folder.on_disk()[1]["detail"], "D3D12CreateDevice");
        journal.finish(json!({"tier": 3}), &Ok(()));
        let row = &folder.on_disk()[1];
        assert_eq!(row["status"], "ok");
        assert!(
            row["detail"].is_null(),
            "the step of a finished case is gone"
        );
        assert_eq!(row["measurements"]["tier"], 3);
        assert_eq!(journal.take_write_error(), None);
    }

    #[test]
    fn a_case_the_process_died_in_is_crashed_and_has_a_record() {
        let folder = Folder::new("crash");
        let mut journal = folder.open("1");
        journal.start("d3d11_levels", &json!({"level": "11_0"}));
        journal.finish(
            json!({}),
            &Err(Failure::hresult("D3D11CreateDevice", 0x8007_0057)),
        );
        journal.start("angle", &json!({"level": "9_3"}));
        journal.step("eglInitialize");
        drop(journal);

        let journal = folder.open("1");
        assert_eq!(
            journal.status("d3d11_levels", &json!({"level": "11_0"})),
            Some("failed")
        );
        assert_eq!(
            journal.status("angle", &json!({"level": "9_3"})),
            Some("crashed")
        );
        assert_eq!(
            journal.status("angle", &json!({"level": "10_0"})),
            None,
            "other cases still run"
        );
        assert!(journal.any_crashed());
        let rows = folder.on_disk();
        assert_eq!(
            rows[2]["status"], "crashed",
            "saved by the start that found it"
        );
        assert!(rows[2]["detail"]
            .as_str()
            .expect("a detail")
            .ends_with("eglInitialize"));
        assert_eq!(rows[0]["measurements"]["starts"], 2);
    }

    #[test]
    fn a_second_crash_keeps_the_first() {
        let folder = Folder::new("two-crashes");
        for name in ["first", "second"] {
            folder.open("1").start(name, &json!({}));
        }
        let journal = folder.open("1");
        assert_eq!(journal.status("first", &json!({})), Some("crashed"));
        assert_eq!(journal.status("second", &json!({})), Some("crashed"));
        assert_eq!(journal.counts()["crashed"], 2);
    }

    #[test]
    fn an_interrupted_case_runs_again() {
        let folder = Folder::new("interrupted");
        let mut journal = folder.open("1");
        journal.start("direct2d", &json!({}));
        journal.set_interrupted(true);
        drop(journal);
        let journal = folder.open("1");
        assert_eq!(journal.status("direct2d", &json!({})), None);
        assert!(!journal.any_crashed());
    }

    #[test]
    fn a_case_that_goes_on_after_an_interruption_can_still_crash() {
        let folder = Folder::new("continued");
        let mut journal = folder.open("1");
        journal.start("direct2d", &json!({}));
        journal.set_interrupted(true);
        journal.set_interrupted(false);
        drop(journal);
        assert_eq!(
            folder.open("1").status("direct2d", &json!({})),
            Some("crashed")
        );
    }

    #[test]
    fn a_finished_run_and_another_build_start_over() {
        let folder = Folder::new("start-over");
        let mut journal = folder.open("1");
        journal.start("angle", &json!({}));
        journal.finish(json!({}), &Ok(()));
        drop(journal);
        assert_eq!(folder.open("2").records().len(), 1, "another build");

        let mut journal = folder.open("2");
        journal.start("angle", &json!({}));
        journal.finish(json!({}), &Ok(()));
        journal.finish_run();
        assert_eq!(
            folder.on_disk().last().expect("records")["measurements"]["ok"],
            1
        );
        assert_eq!(folder.open("2").records().len(), 1, "a finished run");
    }

    #[test]
    fn an_unreadable_file_starts_over() {
        let folder = Folder::new("unreadable");
        for content in ["", "[{\"name\": \"run\"", "{}", "[]", "[1]"] {
            std::fs::write(folder.0.join("results.json"), content).expect("the file is written");
            let journal = folder.open("1");
            assert_eq!(journal.records().len(), 1, "{content:?}");
            assert_eq!(journal.records()[0]["name"], "run");
        }
    }

    #[test]
    fn a_failed_write_is_reported_once_and_does_not_stop_the_run() {
        let folder = Folder::new("no-folder");
        let mut journal = Journal::open(Some(folder.0.join("absent").join("results.json")), "1");
        assert!(journal.take_write_error().is_some());
        assert!(journal.take_write_error().is_none());
        journal.start("angle", &json!({}));
        journal.finish(json!({}), &Ok(()));
        assert_eq!(journal.status("angle", &json!({})), Some("ok"));
    }
}
