//! Reading a spreadsheet in a process of its own. The library that reads it
//! copies a text into every cell that shares it, so a small file can ask for
//! more memory than the server has. Here that ends the reading, not the API.
//!
//! The API starts its own program again as `read-sheet`: the file goes to its
//! stdin, and what a layout understood of it comes back as JSON.

use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{ExitStatus, Stdio},
    sync::Arc,
    time::Duration,
};

use anyhow::Context;
use rlimit::Resource;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::Semaphore,
    time::timeout,
};

use super::{
    ImportLayout,
    sheet::{self, FileProblem, Found, RawPerson},
};
use crate::ApiError;

/// The memory of the process that reads. A list of 30,000 people needs about
/// half of it.
const MEMORY_MAX: u64 = 512 * 1024 * 1024;
/// How long a file may take, and how long the next one waits for its turn.
const PATIENCE: Duration = Duration::from_secs(60);
/// More than `sheet`'s limits let the process answer.
const ANSWER_MAX: u64 = 48 * 1024 * 1024;

/// The command `read-sheet`: a file on stdin, its [`Found`] on stdout.
///
/// # Errors
/// Fails when the limits cannot be set or a pipe breaks.
pub fn read_sheet() -> anyhow::Result<()> {
    Resource::AS
        .set(MEMORY_MAX, MEMORY_MAX)
        .context("limiting the memory")?;
    // Running out of memory aborts, and a core dump would keep the residents.
    Resource::CORE.set(0, 0).context("forbidding core dumps")?;
    let mut file = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut file)
        .context("reading the file")?;
    let found = sheet::read(&file);
    let mut answer = std::io::BufWriter::new(std::io::stdout().lock());
    serde_json::to_writer(&mut answer, &found).context("answering")?;
    answer.flush().context("answering")
}

/// Reads the spreadsheets of the server, one at a time. Clones share the turn.
#[derive(Clone)]
pub struct SheetReader {
    program: PathBuf,
    args: &'static [&'static str],
    patience: Duration,
    turn: Arc<Semaphore>,
}

impl SheetReader {
    /// `program` is this very binary.
    #[must_use]
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            args: &["read-sheet"],
            patience: PATIENCE,
            turn: Arc::new(Semaphore::new(1)),
        }
    }

    /// The people of a file, and which layout it has.
    ///
    /// # Errors
    /// `Unavailable` (`import_busy`) when the turn does not come within 60
    /// seconds; 422 `validation_failed` for any [`FileProblem`].
    pub(super) async fn read(
        &self,
        file: &[u8],
    ) -> Result<(ImportLayout, Vec<RawPerson>), ApiError> {
        let _turn = timeout(self.patience, self.turn.acquire())
            .await
            .map_err(|_| ApiError::Unavailable("import_busy"))?
            .context("waiting to read a file")?;
        // A request that goes away drops the process, which ends it.
        let mut process = Command::new(&self.program)
            .args(self.args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // What a panic says may quote a cell.
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("starting to read a file")?;
        let mut stdin = process.stdin.take().context("no way to send the file")?;
        let stdout = process.stdout.take().context("no way to get the answer")?;
        let exchange = async {
            // One that ended early closes the pipe; how it ended says more.
            let _ = stdin.write_all(file).await;
            drop(stdin);
            let mut answer = Vec::new();
            stdout
                .take(ANSWER_MAX + 1)
                .read_to_end(&mut answer)
                .await
                .context("reading the answer")?;
            if answer.len() as u64 > ANSWER_MAX {
                tracing::warn!("a spreadsheet's reader answered too much");
                return Ok(Err(FileProblem::TooComplex));
            }
            let status = process.wait().await.context("waiting for the reader")?;
            anyhow::Ok(understood(status, &answer))
        };
        let Ok(found) = timeout(self.patience, exchange).await else {
            tracing::warn!("a spreadsheet's reader took too long");
            end(&mut process).await;
            return Err(FileProblem::TooComplex.into());
        };
        end(&mut process).await;
        Ok(found??)
    }
}

/// Make sure that the process is gone before the next file has its turn. One
/// that ended by itself cannot be killed, which is no error here.
async fn end(process: &mut Child) {
    let _ = process.kill().await;
}

/// The answer of a process that ended.
fn understood(status: ExitStatus, answer: &[u8]) -> Found {
    if status.success()
        && let Ok(found) = serde_json::from_slice(answer)
    {
        return found;
    }
    tracing::warn!(%status, "a spreadsheet's reader failed");
    Err(if ran_out(status) {
        FileProblem::TooComplex
    } else {
        FileProblem::Unreadable
    })
}

/// Whether the process gave up for want of memory: it aborts then, while a
/// panic only ends it.
#[cfg(unix)]
fn ran_out(status: ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;

    const SIGABRT: i32 = 6;
    status.signal() == Some(SIGABRT)
}

#[cfg(not(unix))]
fn ran_out(_status: ExitStatus) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that runs a shell script instead.
    fn script(script: &'static [&'static str; 2], patience: Duration) -> SheetReader {
        SheetReader {
            program: "/bin/sh".into(),
            args: script,
            patience,
            turn: Arc::new(Semaphore::new(1)),
        }
    }

    async fn code(reader: &SheetReader) -> String {
        match reader.read(&vec![0; 1_000_000]).await {
            Err(ApiError::Validation(errors)) => errors[0].code.clone(),
            Err(other) => other.to_string(),
            Ok(_) => "read".to_owned(),
        }
    }

    const LONG: Duration = Duration::from_secs(30);

    #[tokio::test]
    async fn a_reader_that_dies_is_an_unreadable_file() {
        for dying in [
            &["-c", "exit 101"],
            // It answers, but not in our words.
            &["-c", "cat > /dev/null; echo '{}'"],
            &["-c", "kill -SEGV $$"],
        ] {
            assert_eq!(code(&script(dying, LONG)).await, "file_unreadable");
        }
        assert_eq!(
            code(&script(&["-c", "kill -ABRT $$"], LONG)).await,
            "file_too_complex"
        );
    }

    #[tokio::test]
    async fn a_reader_that_never_ends_is_stopped() {
        let hanging = script(&["-c", "exec sleep 600"], Duration::from_millis(200));
        assert_eq!(code(&hanging).await, "file_too_complex");
        let talking = script(&["-c", "cat > /dev/null; exec yes"], LONG);
        assert_eq!(code(&talking).await, "file_too_complex");
    }

    /// Whether a process with this argument runs.
    fn runs(argument: &str) -> bool {
        std::fs::read_dir("/proc")
            .unwrap()
            .filter_map(|entry| std::fs::read(entry.ok()?.path().join("cmdline")).ok())
            .any(|line| {
                line.split(|byte| *byte == 0)
                    .any(|a| a == argument.as_bytes())
            })
    }

    async fn until(condition: impl Fn() -> bool) {
        for _ in 0..500 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("it never came to that");
    }

    #[tokio::test]
    async fn a_request_that_goes_away_ends_its_reader() {
        // A time that no other process sleeps.
        let reader = script(&["-c", "exec sleep 61734"], LONG);
        let request = tokio::spawn({
            let reader = reader.clone();
            async move { code(&reader).await }
        });
        until(|| runs("61734")).await;
        assert_eq!(reader.turn.available_permits(), 0);
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        assert_eq!(reader.turn.available_permits(), 1);
        until(|| !runs("61734")).await;
    }

    #[tokio::test]
    async fn files_are_read_one_at_a_time() {
        let reader = script(&["-c", "exit 1"], Duration::from_millis(100));
        let turn = reader.turn.clone().acquire_owned().await.unwrap();
        assert_eq!(code(&reader).await, "unavailable: import_busy");
        drop(turn);
        assert_eq!(code(&reader).await, "file_unreadable");
    }

    #[tokio::test]
    async fn the_reader_gets_nothing_of_our_environment() {
        let reader = script(
            &[
                "-c",
                "cat > /dev/null; test -z \"$CARGO_MANIFEST_DIR\" && kill -ABRT $$",
            ],
            LONG,
        );
        assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok());
        assert_eq!(code(&reader).await, "file_too_complex");
    }
}
