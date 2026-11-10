//! 后台落盘：把已经序列化好的文件内容交给一个写线程，调用方不等 fsync。

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use super::write_atomic_now;

/// 一份等着写的文件。
struct Job {
    /// 目标路径。
    path: PathBuf,

    /// 只有本用户可读写（0600）。
    private: bool,

    /// 完整的文件内容。
    bytes: Vec<u8>,
}

/// 后台写线程。任务按提交顺序写，同一个文件后提交的一定后写；[`Self::drain`] 等到全部写完。
pub(super) struct DeferredWriter {
    /// 任务通道；线程起不来时为 `None`，这时提交的任务当场写。
    jobs: Option<Sender<Job>>,

    /// 还没写完的任务数，配条件变量给 [`Self::drain`] 等。
    pending: Arc<(Mutex<usize>, Condvar)>,
}

impl DeferredWriter {
    /// 起写线程。线程随进程结束；进程被杀时没写完的任务丢掉，磁盘上留着旧文件（写法本身是原子的）。
    pub(super) fn spawn() -> Self {
        let (jobs, job_rx) = channel::<Job>();
        let pending = Arc::new((Mutex::new(0usize), Condvar::new()));
        let thread_pending = Arc::clone(&pending);
        let spawned = std::thread::Builder::new()
            .name("glimmer-storage".to_owned())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    write_job(&job);
                    let (count, done) = &*thread_pending;
                    let mut count = count.lock().unwrap_or_else(|e| e.into_inner());
                    *count = count.saturating_sub(1);
                    done.notify_all();
                }
            });
        if let Err(error) = &spawned {
            tracing::warn!(%error, "起不了后台落盘线程，改成当场写");
        }
        Self {
            jobs: spawned.is_ok().then_some(jobs),
            pending,
        }
    }

    /// 交一份文件内容去写。写失败只记日志：调用方已经当它写了，下次数据再变会重写整份。
    pub(super) fn submit(&self, path: PathBuf, private: bool, bytes: Vec<u8>) {
        let job = Job {
            path,
            private,
            bytes,
        };
        let Some(jobs) = &self.jobs else {
            write_job(&job);
            return;
        };
        {
            let (count, _) = &*self.pending;
            *count.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        }
        if let Err(unsent) = jobs.send(job) {
            // 写线程没了（不该发生）：当场写，计数退回去
            write_job(&unsent.0);
            let (count, done) = &*self.pending;
            let mut count = count.lock().unwrap_or_else(|e| e.into_inner());
            *count = count.saturating_sub(1);
            done.notify_all();
        }
    }

    /// 等到交过的任务全部写完。
    pub(super) fn drain(&self) {
        let (count, done) = &*self.pending;
        let mut count = count.lock().unwrap_or_else(|e| e.into_inner());
        while *count > 0 {
            count = done.wait(count).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// 把一份任务原子地写下去，失败记日志。
fn write_job(job: &Job) {
    let written: io::Result<()> = write_atomic_now(&job.path, job.private, |writer| {
        writer.write_all(&job.bytes)
    });
    if let Err(error) = written {
        tracing::warn!(path = %job.path.display(), %error, "后台落盘失败");
    }
}
