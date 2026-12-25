//! Writes files on its own thread, so the window never waits for Equalizer APO.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Queue {
    /// Only the newest output matters; older ones are dropped.
    output: Option<(String, Instant)>,
    files: Vec<(PathBuf, Vec<u8>)>,
    quit: bool,
}

#[derive(Default, Clone)]
pub struct Status {
    pub error: Option<String>,
    /// Time from the change to the finished file.
    pub delay: Option<Duration>,
}

pub struct Writer {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn new(dir: PathBuf, done: impl Fn() + Send + 'static) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let status = Arc::new(Mutex::new(Status::default()));
        let (q, s) = (queue.clone(), status.clone());
        let thread = thread::Builder::new().name("writer".into()).spawn(move || work(&dir, &q, &s, &done)).expect("writer thread");
        Writer { queue, status, thread: Some(thread) }
    }

    pub fn output(&self, text: String) {
        self.with(|q| q.output = Some((text, Instant::now())));
    }

    pub fn file(&self, path: PathBuf, data: Vec<u8>) {
        self.with(|q| {
            q.files.retain(|(p, _)| *p != path);
            q.files.push((path, data));
        });
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    fn with(&self, f: impl FnOnce(&mut Queue)) {
        f(&mut self.queue.0.lock().unwrap());
        self.queue.1.notify_one();
    }
}

impl Drop for Writer {
    /// Finishes what is queued before the program ends.
    fn drop(&mut self) {
        self.with(|q| q.quit = true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn work(dir: &Path, queue: &(Mutex<Queue>, Condvar), status: &Mutex<Status>, done: &dyn Fn()) {
    loop {
        let (output, files, quit) = {
            let idle = |q: &mut Queue| q.output.is_none() && q.files.is_empty() && !q.quit;
            let mut q = queue.1.wait_while(queue.0.lock().unwrap(), idle).unwrap();
            (q.output.take(), std::mem::take(&mut q.files), q.quit)
        };
        let mut error = None;
        let mut delay = None;
        if let Some((text, since)) = &output {
            match write_output(dir, text, PATIENCE) {
                Ok(()) => delay = Some(since.elapsed()),
                Err(e) => error = Some(format!("peace.txt: {e}")),
            }
        }
        for (path, data) in files {
            if let Err(e) = fs::write(&path, data) {
                error = Some(format!("{}: {e}", path.display()));
            }
        }
        let mut s = status.lock().unwrap();
        // The window only needs to hear about a change of the message.
        let news = s.error != error;
        if let Some(e) = error.as_ref().filter(|_| news) { crate::log::write(e); }
        s.error = error;
        s.delay = delay.or(s.delay);
        drop(s);
        if news { done(); }
        if quit && queue.0.lock().unwrap().output.is_none() {
            return;
        }
    }
}

/// Replaces `peace.txt`. While `config.txt` is open for writing Equalizer APO
/// waits before reading, so it never sees a half-written file (as in Peace).
pub fn write_output(dir: &Path, text: &str, patience: Duration) -> io::Result<()> {
    let path = dir.join("peace.txt");
    if fs::read(&path).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    let until = Instant::now() + patience;
    let _lock = open(&dir.join("config.txt"), OpenOptions::new().append(true), until)?;
    let mut file = open(&path, OpenOptions::new().write(true).create(true).truncate(false), until)?;
    file.write_all(text.as_bytes())?;
    file.set_len(text.len() as u64)
}

/// Opens a file, waiting while another program holds it.
fn open(path: &Path, options: &OpenOptions, until: Instant) -> io::Result<File> {
    const SHARING_VIOLATION: i32 = 32;
    loop {
        match options.open(path) {
            Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) && Instant::now() < until => thread::sleep(Duration::from_millis(1)),
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peace-rs-{name}-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("config.txt"), "Include: peace.txt\r\n").unwrap();
        d
    }

    #[test]
    fn shorter_text_leaves_no_tail() {
        let d = folder("tail");
        write_output(&d, "a long first version", PATIENCE).unwrap();
        write_output(&d, "short", PATIENCE).unwrap();
        assert_eq!(fs::read_to_string(d.join("peace.txt")).unwrap(), "short");
        assert_eq!(fs::read_to_string(d.join("config.txt")).unwrap(), "Include: peace.txt\r\n");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn caller_does_not_wait_for_a_busy_reader() {
        let d = folder("busy");
        // Equalizer APO reads with FILE_SHARE_READ only.
        let reader = OpenOptions::new().read(true).share_mode(1).open(d.join("config.txt")).unwrap();
        let w = Writer::new(d.clone(), || ());
        let t = Instant::now();
        for i in 0..100 { w.output(format!("version {i}")); }
        assert!(t.elapsed() < Duration::from_millis(50), "{:?}", t.elapsed());
        thread::sleep(Duration::from_millis(100));
        assert!(!d.join("peace.txt").exists());
        drop(reader);
        drop(w);
        assert_eq!(fs::read_to_string(d.join("peace.txt")).unwrap(), "version 99");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn gives_up_with_an_error() {
        let d = folder("stuck");
        let _reader = OpenOptions::new().read(true).share_mode(1).open(d.join("config.txt")).unwrap();
        assert!(write_output(&d, "x", Duration::from_millis(30)).is_err());
        drop(_reader);
        fs::remove_dir_all(d).unwrap();
    }
}
