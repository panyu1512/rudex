//! Local log (RNF-10): leveled lines in `<app_log_dir>/rudex.log`, also echoed to stderr. Nothing leaves the machine.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_BYTES: u64 = 1024 * 1024;
static FILE: OnceLock<Mutex<File>> = OnceLock::new();

/// Opens `dir/rudex.log`; an existing log over 1 MiB first becomes `rudex.log.1` (only one old log is kept).
/// shortcut: rotation is checked only at startup, fine while only rare warnings are logged; rotate on write if
/// per-event logging is ever added.
pub fn init(dir: &Path) {
    match open_rotated(dir) {
        Ok(file) => {
            let _ = FILE.set(Mutex::new(file));
        }
        Err(e) => eprintln!("local log disabled ({}): {e}", dir.display()),
    }
    info(&format!(
        "Rudex {} on {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
}

fn open_rotated(dir: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("rudex.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        std::fs::rename(&path, dir.join("rudex.log.1"))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

pub fn info(msg: &str) {
    write("INFO", msg);
}

pub fn warn(msg: &str) {
    write("WARN", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

fn write(level: &str, msg: &str) {
    let now = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default();
    let line = format!("{now} {level} {msg}\n");
    eprint!("{line}");
    if let Some(file) = FILE.get()
        && let Ok(mut f) = file.lock()
    {
        let _ = f.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_large_log_is_rotated_and_a_small_one_appended_to() {
        let dir = std::env::temp_dir().join(format!("rudex-applog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("rudex.log");

        std::fs::write(&log, "small\n").unwrap();
        drop(super::open_rotated(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "small\n");
        assert!(!dir.join("rudex.log.1").exists());

        let big = vec![b'x'; usize::try_from(super::MAX_BYTES).unwrap() + 1];
        std::fs::write(&log, &big).unwrap();
        drop(super::open_rotated(&dir).unwrap());
        assert_eq!(std::fs::metadata(&log).unwrap().len(), 0);
        assert_eq!(std::fs::read(dir.join("rudex.log.1")).unwrap(), big);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
