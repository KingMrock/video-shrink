use anyhow::{bail, ensure, Result};
use std::{
    io::{BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Job {
    cancelled: AtomicBool,
    child: Mutex<Option<Child>>,
}
impl Job {
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.cancelled(), "Cancelled");
        Ok(())
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }
    pub fn run(
        &self,
        c: &mut Command,
        timeout: Option<Duration>,
        mut progress: impl FnMut(&str),
    ) -> Result<Vec<u8>> {
        let (stdout, stderr) = {
            let mut lock = self.child.lock().unwrap();
            self.check()?;
            ensure!(lock.is_none(), "Video engine is busy");
            let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            let pipes = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
            *lock = Some(child);
            pipes
        };
        let err = thread::spawn(move || {
            let mut tail = Vec::new();
            let mut r = stderr;
            let mut buf = [0; 4096];
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 {
                    break;
                }
                tail.extend_from_slice(&buf[..n]);
                if tail.len() > 8192 {
                    tail.drain(..tail.len() - 8192);
                }
            }
            tail
        });
        let mut timed_out = false;
        let bytes = if let Some(limit) = timeout {
            let reader = thread::spawn(move || {
                let mut b = Vec::new();
                stdout.take(64 * 1024 * 1024).read_to_end(&mut b).map(|_| b)
            });
            let start = Instant::now();
            loop {
                {
                    let mut guard = self.child.lock().unwrap();
                    let child = guard.as_mut().unwrap();
                    if !matches!(child.try_wait(), Ok(None)) {
                        break;
                    }
                    if start.elapsed() > limit {
                        let _ = child.kill();
                        timed_out = true;
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(12));
            }
            reader.join().unwrap()
        } else {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                progress(&line);
            }
            Ok(Vec::new())
        };
        let mut child = self.child.lock().unwrap().take().unwrap();
        let status = child.wait()?;
        let tail = err.join().unwrap();
        self.check()?;
        ensure!(!timed_out, "Video engine timed out");
        if !status.success() {
            let text = String::from_utf8_lossy(&tail);
            let lines: Vec<_> = text.trim().lines().collect();
            if lines.is_empty() {
                bail!("Video engine stopped ({status})")
            }
            bail!("{}", lines[lines.len().saturating_sub(3)..].join("\n"))
        }
        Ok(bytes?)
    }
}
pub fn capture(c: &mut Command, timeout: Duration) -> Result<Vec<u8>> {
    Job::default().run(c, Some(timeout), |_| {})
}
