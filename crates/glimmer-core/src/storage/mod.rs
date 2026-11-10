//! 学习数据、配置这类小文件的落盘方式：先写同目录的临时文件，落盘后再改名覆盖。
//!
//! 输入法进程随时可能被 launchd 杀掉或崩溃；直接 `File::create` 覆盖写，中途断掉就留下半个文件，
//! 用户攒的词频 / n-gram 整个报废。改名在同一文件系统上是原子的，所以任何时刻磁盘上要么是旧文件、要么是新文件。

mod deferred;

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use deferred::DeferredWriter;

/// 临时文件的后缀：与目标同目录（改名不能跨文件系统），带进程号避免两个进程互相覆盖。
fn temporary_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.tmp-{}", std::process::id()))
}

/// 原子地写 `path`：`write` 往写入端里写内容，写完 flush + fsync，再改名覆盖目标。
/// 中途任何一步失败都不碰目标文件，临时文件也清掉。
///
/// 在 [`deferred`] 的范围里调用时不当场写：内容先写进内存，交给后台线程去落盘，这里立刻返回 `Ok`。
pub fn write_atomic(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    write_atomic_with(path, false, write)
}

/// 同 [`write_atomic`]，但文件只有本用户可读写（0600）：放密钥的 `.env` 用。
pub fn write_atomic_private(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    write_atomic_with(path, true, write)
}

/// 在 `f` 里发生的 [`write_atomic`] 都改成后台落盘：序列化仍在当前线程（要读调用方的数据），fsync 与改名在写线程。
/// 给按键所在的线程定时保存学习数据用——五个文件各 fsync 一次要几十毫秒，不能卡住打字。
/// 进程退出前的保存不要用它（没写完的会丢）；之后任何一次当场写都会先等后台的写完，新旧不会写反。
pub fn deferred<R>(f: impl FnOnce() -> R) -> R {
    let previous = DEFERRING.with(|flag| flag.replace(true));
    let result = f();
    DEFERRING.with(|flag| flag.set(previous));
    result
}

/// 等后台落盘全部写完（没有在写的立刻返回）。
pub fn drain_deferred() {
    if let Some(writer) = WRITER.get() {
        writer.drain();
    }
}

thread_local! {
    /// 当前线程是否处在 [`deferred`] 的范围里。
    static DEFERRING: Cell<bool> = const { Cell::new(false) };
}

/// 后台写线程，第一次用到才起。
static WRITER: OnceLock<DeferredWriter> = OnceLock::new();

fn write_atomic_with(
    path: &Path,
    private: bool,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    if DEFERRING.with(Cell::get) {
        let mut bytes = Vec::new();
        write(&mut bytes)?;
        WRITER
            .get_or_init(DeferredWriter::spawn)
            .submit(path.to_owned(), private, bytes);
        return Ok(());
    }
    // 后台可能还排着同一个文件的旧内容：等它写完再写，不然旧的会盖掉新的
    drain_deferred();
    write_atomic_now(path, private, write)
}

/// 当场原子地写：临时文件 → flush + fsync → 改名。
fn write_atomic_now(
    path: &Path,
    private: bool,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let temporary = temporary_path(path);
    let result = (|| {
        let file = create(&temporary, private)?;
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// 建临时文件；`private` 时权限 0600（非 Unix 平台没有这个概念，照常建）。
fn create(path: &Path, private: bool) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    options.open(path)
}

/// 把 `text` 原子地写进 `path`。
pub fn write_atomic_str(path: &Path, text: &str) -> io::Result<()> {
    write_atomic(path, |writer| writer.write_all(text.as_bytes()))
}

/// 读一个可能被写坏的文本文件：不存在返回 `None`；不是合法 UTF-8 的部分按替换字符读进来，让按行解析去跳过坏行，
/// 而不是整个文件读不了。其余 io 错误照常返回。
pub fn read_text_lossy(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个测试一个目录：测试并行跑，共用目录时一个测试的临时文件会被另一个测试的目录扫描撞见
    fn scratch(test: &str, name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("glimmer-storage-{}-{test}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temporary() {
        let path = scratch("atomic", "atomic.tsv");
        write_atomic_str(&path, "old\n").unwrap();
        write_atomic_str(&path, "new\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .ends_with(&format!("tmp-{}", std::process::id()))
            })
            .collect();
        assert!(leftovers.is_empty(), "临时文件没清：{leftovers:?}");
    }

    #[test]
    fn failed_write_keeps_the_old_file() {
        let path = scratch("kept", "kept.tsv");
        write_atomic_str(&path, "old\n").unwrap();
        let result = write_atomic(&path, |writer| {
            writer.write_all(b"half")?;
            Err(io::Error::other("boom"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
        assert!(!temporary_path(&path).exists());
    }

    #[cfg(unix)]
    #[test]
    fn private_write_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch("private", "private.env");
        write_atomic_private(&path, |writer| writer.write_all(b"KEY=1\n")).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn lossy_read_tolerates_broken_utf8_and_missing_files() {
        let path = scratch("lossy", "broken.tsv");
        fs::write(&path, b"\xe5\xa5\xbd\t1\n\xe5\xa5\t2\n").unwrap();
        let text = read_text_lossy(&path).unwrap().unwrap();
        assert!(text.starts_with("好\t1\n"));
        assert!(text.contains('\u{FFFD}'));
        assert!(
            read_text_lossy(&scratch("lossy", "missing.tsv"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn deferred_writes_land_after_drain_and_keep_order() {
        let path = scratch("deferred", "deferred.tsv");
        deferred(|| {
            write_atomic_str(&path, "first\n").unwrap();
            write_atomic_str(&path, "second\n").unwrap();
        });
        drain_deferred();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second\n");
    }

    #[test]
    fn immediate_write_waits_for_deferred_ones() {
        let path = scratch("ordering", "ordering.tsv");
        deferred(|| write_atomic_str(&path, "old\n").unwrap());
        // 不显式 drain：当场写自己要等后台那份先落下去
        write_atomic_str(&path, "new\n").unwrap();
        drain_deferred();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
    }
}
