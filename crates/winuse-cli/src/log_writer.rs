//! Writes the log without ever holding up whoever has something to say.
//!
//! The thread that has the input hooks and the keys of the emergency stop writes log lines as
//! well. A terminal holds all output back while somebody has text selected in it, and an app
//! can start a server and never read what it says. A thread that waits for that would take the
//! mouse and the stop keys of the whole PC with it.

use std::io::{self, Write};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::time::Duration;

use tracing_subscriber::fmt::MakeWriter;

/// Lines that may wait. Later ones are lost until there is room again.
const WAITING: usize = 2_048;
/// How long the end of the program is held up for lines that are still waiting.
const LAST_LINES: Duration = Duration::from_millis(400);

enum Entry {
    Line(Vec<u8>),
    /// Everything before this has been written.
    End(SyncSender<()>),
}

/// Where log lines go: into a queue that a thread of its own writes to `out`.
#[derive(Clone)]
pub struct LogQueue(SyncSender<Entry>);

impl LogQueue {
    pub fn to(out: impl Write + Send + 'static) -> Self {
        let (queue, entries) = sync_channel(WAITING);
        let writer = std::thread::Builder::new().name("deskuse-log".into());
        // Without a thread there is no log, and everything else works.
        let _ = writer.spawn(move || write_all(entries, out));
        Self(queue)
    }

    /// Lets the lines that are still waiting be written when it is dropped, if that does not
    /// take long.
    pub fn until_the_end(&self) -> LastLines {
        LastLines(self.clone())
    }
}

fn write_all(entries: Receiver<Entry>, mut out: impl Write) {
    for entry in entries {
        match entry {
            Entry::Line(line) => {
                let _ = out.write_all(&line);
            }
            Entry::End(done) => {
                let _ = out.flush();
                let _ = done.try_send(());
            }
        }
    }
}

pub struct LastLines(LogQueue);

impl Drop for LastLines {
    fn drop(&mut self) {
        let (done, written) = sync_channel(1);
        if (self.0).0.try_send(Entry::End(done)).is_ok() {
            let _ = written.recv_timeout(LAST_LINES);
        }
    }
}

impl Write for LogQueue {
    /// One call is one line.
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        match self.0.try_send(Entry::Line(line.to_vec())) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(line.len()),
            Err(TrySendError::Disconnected(_)) => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogQueue {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    #[derive(Clone, Default)]
    struct Paper(Arc<Mutex<Vec<u8>>>);

    impl Write for Paper {
        fn write(&mut self, text: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(text);
            Ok(text.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn everything_that_was_said_is_there_at_the_end() {
        let paper = Paper::default();
        let mut log = LogQueue::to(paper.clone());
        let last = log.until_the_end();
        for n in 0..100 {
            writeln!(log, "line {n}").unwrap();
        }
        drop(last);
        let written = String::from_utf8(paper.0.lock().unwrap().clone()).unwrap();
        assert_eq!(written.lines().count(), 100);
        assert!(written.ends_with("line 99\n"));
    }

    /// The emergency stop hung in its own log line while text was selected in the terminal.
    #[test]
    fn a_reader_that_never_reads_holds_nobody_up() {
        struct Stuck(Receiver<()>);
        impl Write for Stuck {
            fn write(&mut self, text: &[u8]) -> io::Result<usize> {
                let _ = self.0.recv();
                Ok(text.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (_never, reads) = std::sync::mpsc::channel();
        let mut log = LogQueue::to(Stuck(reads));
        let last = log.until_the_end();
        let started = Instant::now();
        for n in 0..WAITING * 2 {
            writeln!(log, "line {n}").unwrap();
        }
        drop(last);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
