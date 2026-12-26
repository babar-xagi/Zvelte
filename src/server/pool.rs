//! Each actor owns both ends of one child's protocol. Only a complete reply
//! allows reuse. A timeout or cancelled stream retires that process.
use serde_json::Value;
use std::{
    io,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{Mutex, OwnedSemaphorePermit, Semaphore, mpsc},
    task::JoinSet,
    time::{Instant, sleep, timeout, timeout_at},
};

const MAX_FRAME: usize = 1024 * 1024;
const MAX_STREAM: usize = 16 * MAX_FRAME;
#[derive(Clone, Copy, Debug)]
pub enum Failure {
    Busy,
    Timeout,
    Worker,
    Invalid,
    Unknown,
}

pub type Replies = mpsc::Receiver<Result<String, Failure>>;
struct Job {
    // Keep the permit until the worker has consumed the entire reply, even
    // if the HTTP client goes away during the transaction.
    _writer: Option<OwnedSemaphorePermit>,
    line: Vec<u8>,
    stream: bool,
    deadline: Instant,
    tx: mpsc::Sender<Result<String, Failure>>,
}
pub struct Pool {
    writer: Arc<Semaphore>,
    waiters: Semaphore,
    jobs: mpsc::Sender<Job>,
    alive: Arc<AtomicUsize>,
    limit: Duration,
}
pub struct Launch {
    pub root: PathBuf,
    pub script: PathBuf,
    pub python: String,
    pub methods: Vec<String>,
}
struct Worker {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Worker {
    async fn spawn(config: &Launch) -> io::Result<Self> {
        let mut child = Command::new(&config.python)
            .current_dir(&config.root)
            .arg("-u")
            .arg(&config.script)
            .arg("--zvelte-serve")
            .args(&config.methods)
            .env("PYTHONIOENCODING", "utf-8")
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut worker = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        };
        let line = timeout(Duration::from_secs(10), Self::frame(&mut worker.output)).await??;
        if line != r#"{"ready":true}"# {
            return Err(io::Error::other(
                "invalid worker handshake, rebuild with zvelte build",
            ));
        }
        Ok(worker)
    }

    async fn frame(output: &mut (impl tokio::io::AsyncBufRead + Unpin)) -> io::Result<String> {
        let mut bytes = Vec::with_capacity(128);
        output
            // Reserve both bytes of a Windows CRLF terminator.
            .take(MAX_FRAME as u64 + 2)
            .read_until(b'\n', &mut bytes)
            .await?;
        if bytes.pop() != Some(b'\n') {
            return Err(io::Error::other("worker stopped or exceeded frame limit"));
        }
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        if bytes.len() > MAX_FRAME {
            return Err(io::Error::other("worker exceeded frame limit"));
        }
        String::from_utf8(bytes).map_err(io::Error::other)
    }

    async fn exchange(&mut self, job: &Job) -> io::Result<()> {
        self.input.write_all(&job.line).await?;
        let mut remaining = MAX_STREAM;
        loop {
            let line = Self::frame(&mut self.output).await?;
            remaining = remaining
                .checked_sub(line.len())
                .ok_or_else(|| io::Error::other("stream limit"))?;
            let msg: Value = serde_json::from_str(&line)?;
            if msg.get("error").is_some() {
                // Never forward application exceptions or diagnostic fields.
                let _ = job.tx.send(Ok(r#"{"error":"RPC failed"}"#.into())).await;
                return Ok(());
            }
            let done = if job.stream {
                msg["done"] == true
            } else {
                msg.get("result").is_some()
            };
            if !done && !(job.stream && msg.get("chunk").is_some()) {
                return Err(io::Error::other("invalid worker frame"));
            }
            job.tx
                .send(Ok(line))
                .await
                .map_err(|_| io::Error::other("request cancelled"))?;
            if done {
                return Ok(());
            }
        }
    }

    async fn stop(mut self) {
        let _ = self.child.kill().await;
    }
}

impl Pool {
    pub async fn start(
        config: Launch,
        count: usize,
        limit: Duration,
        actors: &mut JoinSet<()>,
    ) -> Result<Self, String> {
        let launch = Arc::new(config);
        let (tx, rx) = mpsc::channel::<Job>(count * 4);
        let rx = Arc::new(Mutex::new(rx));
        let alive = Arc::new(AtomicUsize::new(0));
        let mut starting = JoinSet::new();
        for _ in 0..count {
            let launch = launch.clone();
            starting.spawn(async move { Worker::spawn(&launch).await });
        }
        while let Some(worker) = starting.join_next().await {
            let mut worker = worker.map_err(|e| e.to_string())?.map_err(|e| {
                format!(
                    "Python startup failed: {e}. Check the executable, build and --allow methods."
                )
            })?;
            let (launch, rx, alive) = (launch.clone(), rx.clone(), alive.clone());
            let lifecycle = tx.downgrade();
            alive.fetch_add(1, Ordering::Relaxed);
            actors.spawn(async move {
                loop {
                    let job = tokio::select! {
                        job=async {rx.lock().await.recv().await}=>match job {
                            Some(job)=>Some(job),
                            None=>{worker.stop().await;return}
                        },
                        _=worker.child.wait()=>None,
                    };
                    if let Some(job) = job {
                        if job.tx.is_closed() {
                            continue;
                        }
                        if Instant::now() >= job.deadline {
                            let _ = job.tx.try_send(Err(Failure::Busy));
                            continue;
                        }
                        // A backed-up stream still needs room for its terminal error.
                        let Ok(terminal) = job.tx.try_reserve() else {
                            continue;
                        };
                        let failure = tokio::select! {
                            res=timeout_at(job.deadline,worker.exchange(&job))=>match res {
                                Ok(Ok(()))=>continue,
                                Ok(Err(_))=>Failure::Worker,
                                Err(_)=>Failure::Timeout,
                            },
                            _=job.tx.closed()=>Failure::Worker,
                        };
                        terminal.send(Err(failure));
                    }
                    alive.fetch_sub(1, Ordering::Relaxed);
                    eprintln!("zvelte: replacing unavailable RPC worker");
                    worker.stop().await;
                    // Never retry a submitted call. It could have caused a side effect.
                    let mut backoff = Duration::from_millis(100);
                    loop {
                        if lifecycle.strong_count() == 0 {
                            return;
                        }
                        sleep(backoff).await;
                        if lifecycle.strong_count() == 0 {
                            return;
                        }
                        match Worker::spawn(&launch).await {
                            Ok(next) => {
                                worker = next;
                                break;
                            }
                            Err(e) => eprintln!("zvelte: worker restart failed: {e}"),
                        }
                        backoff = (backoff * 2).min(Duration::from_secs(5));
                    }
                    alive.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        Ok(Self {
            writer: Arc::new(Semaphore::new(1)),
            waiters: Semaphore::new(count * 4),
            jobs: tx,
            alive,
            limit,
        })
    }

    pub fn ready(&self) -> bool {
        self.alive.load(Ordering::Relaxed) > 0
    }

    pub async fn submit(
        &self,
        line: Vec<u8>,
        stream: bool,
        serial: bool,
    ) -> Result<Replies, Failure> {
        if !self.ready() {
            return Err(Failure::Busy);
        }
        let deadline = Instant::now() + self.limit;
        // SQLite permits only one writer. Wait in FIFO order here so a queued
        // write never occupies a Python process that could serve a read.
        let writer = if serial {
            let _slot = self.waiters.try_acquire().map_err(|_| Failure::Busy)?;
            Some(
                timeout_at(deadline, self.writer.clone().acquire_owned())
                    .await
                    .map_err(|_| Failure::Timeout)?
                    .map_err(|_| Failure::Busy)?,
            )
        } else {
            None
        };
        let (tx, rx) = mpsc::channel(if stream { 5 } else { 2 });
        self.jobs
            .try_send(Job {
                line,
                stream,
                deadline,
                _writer: writer,
                tx,
            })
            .map_err(|_| Failure::Busy)?;
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_FRAME, Worker};

    #[tokio::test]
    async fn worker_frames_accept_lf_and_crlf_without_trimming_payloads() {
        for end in ["\n", "\r\n"] {
            let frames = format!("{{\"ready\":true}}{end} {{\"result\":1}} {end}");
            let mut input = frames.as_bytes();
            assert_eq!(
                Worker::frame(&mut input).await.unwrap(),
                r#"{"ready":true}"#
            );
            assert_eq!(
                Worker::frame(&mut input).await.unwrap(),
                r#" {"result":1} "#
            );
            assert!(Worker::frame(&mut input).await.is_err());
            let limit = "x".repeat(MAX_FRAME) + end;
            assert_eq!(
                Worker::frame(&mut limit.as_bytes()).await.unwrap().len(),
                MAX_FRAME
            );
            let oversize = "x".repeat(MAX_FRAME + 1) + end;
            assert!(Worker::frame(&mut oversize.as_bytes()).await.is_err());
        }
        for bad in [b"partial\r".as_slice(), b"\xff\n"] {
            assert!(Worker::frame(&mut &bad[..]).await.is_err());
        }
    }
}
