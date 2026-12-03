//! Bounded file logging for the desktop entry point.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tracing_appender::non_blocking::{NonBlocking, WorkerGuard};

use crate::paths::AppPaths;

const LOG_FILE_NAME: &str = "fefw-editor.log";
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ROTATED_FILES: usize = 4;

/// Keeps the non-blocking writer alive so buffered lines reach disk on exit.
#[derive(Debug)]
#[must_use = "keep the guard alive while writing logs"]
pub struct LoggingGuard {
    _worker: WorkerGuard,
    writer: NonBlocking,
}

impl LoggingGuard {
    /// Clones the writer; keep this guard alive while the clone is used.
    pub fn writer(&self) -> NonBlocking {
        self.writer.clone()
    }
}

/// Opens file logging, or reports why the process must stay on stderr.
///
/// # Errors
///
/// Returns the reason if the log directory, exclusive lock or active log cannot be opened.
pub fn init_file_logging(paths: &AppPaths) -> Result<LoggingGuard, String> {
    let path = paths.log_file();
    let Some(directory) = path.parent() else {
        return Err("the log file has no parent directory".into());
    };
    if let Err(error) = fs::create_dir_all(directory) {
        return Err(format!("could not create the log directory: {error}"));
    }
    let writer = match SizeRotatingWriter::open(directory) {
        Ok(writer) => writer,
        Err(error) => return Err(format!("could not open the log file: {error}")),
    };
    let (writer, worker) = tracing_appender::non_blocking(writer);
    Ok(LoggingGuard {
        _worker: worker,
        writer,
    })
}

struct SizeRotatingWriter {
    directory: PathBuf,
    file: File,
    written: u64,
    _lock: File,
}

impl SizeRotatingWriter {
    fn open(directory: &Path) -> io::Result<Self> {
        // Keep the lock on a stable file: the active log is renamed during rotation.
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(directory.join("fefw-editor.lock"))?;
        lock.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "another editor instance is already writing the log",
            ),
            fs::TryLockError::Error(error) => error,
        })?;
        let path = directory.join(LOG_FILE_NAME);
        if fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
            rotate(directory, &path)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written = file.metadata()?.len();
        Ok(Self {
            directory: directory.to_path_buf(),
            file,
            written,
            _lock: lock,
        })
    }
}

impl Write for SizeRotatingWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.written >= MAX_LOG_BYTES {
            self.file.flush()?;
            let path = self.directory.join(LOG_FILE_NAME);
            rotate(&self.directory, &path)?;
            self.file = OpenOptions::new().create(true).append(true).open(path)?;
            self.written = 0;
        }
        let available = (MAX_LOG_BYTES - self.written).min(buffer.len() as u64) as usize;
        let written = self.file.write(&buffer[..available])?;
        self.written += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn rotate(directory: &Path, active: &Path) -> io::Result<()> {
    if !active.exists() {
        return Ok(());
    }
    fs::remove_file(directory.join(rotated_name(MAX_ROTATED_FILES))).or_else(ignore_not_found)?;
    for index in (1..MAX_ROTATED_FILES).rev() {
        fs::rename(
            directory.join(rotated_name(index)),
            directory.join(rotated_name(index + 1)),
        )
        .or_else(ignore_not_found)?;
    }
    fs::rename(active, directory.join(rotated_name(1)))
}

fn rotated_name(index: usize) -> String {
    format!("fefw-editor.{index}.log")
}

fn ignore_not_found(error: io::Error) -> io::Result<()> {
    if error.kind() == io::ErrorKind::NotFound {
        Ok(())
    } else {
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn competing_process_cannot_rotate_owned_logs() {
        const PROBE_DIRECTORY: &str = "FEFW_LOG_LOCK_TEST_DIRECTORY";
        if let Some(directory) = std::env::var_os(PROBE_DIRECTORY) {
            let error = SizeRotatingWriter::open(Path::new(&directory))
                .err()
                .expect("the other process owns the log directory");
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
            return;
        }

        let directory = tempfile::tempdir().expect("temporary log directory");
        let mut owner = SizeRotatingWriter::open(directory.path()).expect("first writer");
        owner
            .write_all(&vec![b'x'; MAX_LOG_BYTES as usize])
            .expect("fill the owned log");

        let probe = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args([
                "--exact",
                "logging::tests::competing_process_cannot_rotate_owned_logs",
                "--nocapture",
            ])
            .env(PROBE_DIRECTORY, directory.path())
            .output()
            .expect("run the competing process");
        assert!(
            probe.status.success(),
            "competing process must be refused: {}{}",
            String::from_utf8_lossy(&probe.stdout),
            String::from_utf8_lossy(&probe.stderr)
        );
        assert!(
            !directory.path().join(rotated_name(1)).exists(),
            "a refused writer must not rotate the owner's full log"
        );

        owner.write_all(b"owner").expect("the owner can rotate");
        drop(owner);
        let mut next = SizeRotatingWriter::open(directory.path()).expect("released directory");
        next.write_all(b"next").expect("the next writer can append");
        assert_eq!(
            fs::read(directory.path().join(LOG_FILE_NAME)).expect("active log"),
            b"ownernext"
        );
        assert_eq!(
            fs::metadata(directory.path().join(rotated_name(1)))
                .expect("rotated log")
                .len(),
            MAX_LOG_BYTES
        );
    }

    #[test]
    fn logging_guard_flushes_and_releases_the_directory_on_drop() {
        let directory = tempfile::tempdir().expect("temporary app directory");
        let paths = AppPaths::new(directory.path().to_path_buf());
        let guard = init_file_logging(&paths).expect("initialize logging");
        assert!(
            init_file_logging(&paths).is_err(),
            "another logger cannot share the active file"
        );
        guard
            .writer()
            .write_all(b"last line\n")
            .expect("enqueue log");
        drop(guard);
        assert_eq!(
            fs::read(paths.log_file()).expect("flushed log"),
            b"last line\n"
        );
        // WorkerGuard waits for the final flush but does not join the worker thread.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let _next = loop {
            match init_file_logging(&paths) {
                Ok(guard) => break guard,
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(error) => panic!("log directory was not released: {error}"),
            }
        };
    }

    #[test]
    fn rotation_keeps_a_bounded_number_of_files() {
        let directory = tempfile::tempdir().expect("temporary log directory");
        let mut writer = SizeRotatingWriter::open(directory.path()).expect("open");
        for _ in 0..(MAX_ROTATED_FILES + 2) {
            writer
                .write_all(&vec![b'x'; MAX_LOG_BYTES as usize])
                .expect("write a full file");
        }
        writer
            .write_all(b"active")
            .expect("active log remains writable");

        for index in 1..=MAX_ROTATED_FILES {
            assert!(directory.path().join(rotated_name(index)).is_file());
        }
        assert!(
            !directory
                .path()
                .join(rotated_name(MAX_ROTATED_FILES + 1))
                .exists()
        );
        assert!(
            fs::read(directory.path().join(LOG_FILE_NAME))
                .expect("active")
                .ends_with(b"active")
        );
    }

    #[test]
    fn oversized_write_rotates_at_the_limit_without_losing_bytes() {
        let directory = tempfile::tempdir().expect("temporary log directory");
        let mut writer = SizeRotatingWriter::open(directory.path()).expect("open");
        let payload = vec![b'x'; MAX_LOG_BYTES as usize + 17];

        writer.write_all(&payload).expect("write oversized record");

        let rotated = fs::read(directory.path().join(rotated_name(1))).expect("rotated log");
        let active = fs::read(directory.path().join(LOG_FILE_NAME)).expect("active log");
        assert_eq!(rotated.len(), MAX_LOG_BYTES as usize, "rotated file size");
        assert_eq!(active.len(), 17, "active file size");
        assert_eq!(
            rotated.into_iter().chain(active).collect::<Vec<_>>(),
            payload
        );
    }
}
