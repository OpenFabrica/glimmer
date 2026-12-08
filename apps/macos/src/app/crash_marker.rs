//! 崩溃标记：进程被致命信号杀掉时在数据目录留一个空文件，下次启动据此知道上一次是崩溃退出的。
//!
//! macOS 在输入法连续崩溃后，会在当时开着的每个应用进程里把它标成不可用，只有重启那个应用才恢复
//! （2026-12-08 复盘，见 architecture.md「崩溃不丢」）。输入法自己查不到这个状态，只能告诉用户上次崩过。
//! 正常结束（系统发 SIGTERM、注销、关机）不走这些信号，不留标记。

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

/// 崩溃退出会收到的信号：`abort`（panic 穿出 ObjC 回调）、非法内存访问、`CFRelease(NULL)` 这类断点陷阱。
const FATAL_SIGNALS: [libc::c_int; 6] = [
    libc::SIGABRT,
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGILL,
    libc::SIGFPE,
    libc::SIGTRAP,
];

/// 标记文件名，放在用户数据目录下。
const MARKER_FILE: &str = "crashed";

/// 信号处理函数里要用的路径：处理函数里不能分配内存，所以启动时就备好。
static MARKER_PATH: OnceLock<CString> = OnceLock::new();

/// 读走上一次留下的标记，再给这一次装上信号处理。返回上一次是否崩溃退出。
pub fn arm() -> bool {
    let Some(path) = super::paths::user_data_dir().map(|dir| dir.join(MARKER_FILE)) else {
        return false;
    };
    let crashed = take(&path);
    remember(&path);
    watch(&FATAL_SIGNALS);
    crashed
}

/// 标记在就删掉并返回 true。
fn take(path: &Path) -> bool {
    std::fs::remove_file(path).is_ok()
}

fn remember(path: &Path) {
    if let Ok(path) = CString::new(path.as_os_str().as_bytes()) {
        let _ = MARKER_PATH.set(path);
    }
}

/// 给这些信号装上 [`leave_marker`]；`SA_RESETHAND` 让它只跑一次，之后回到缺省动作。
/// `SA_ONSTACK` 用 Rust 运行时备好的备用栈：栈溢出时原来的栈已经用完，处理函数在上面跑不起来。
fn watch(signals: &[libc::c_int]) {
    for &signal in signals {
        // SAFETY: 全零的 sigaction 是合法初值；处理函数只调异步信号安全的函数
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = leave_marker as *const () as usize;
            action.sa_flags = libc::SA_RESETHAND | libc::SA_ONSTACK;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
}

/// 建空标记文件，再把同一个信号按缺省动作重发：进程照常被杀，系统照常出崩溃报告。
extern "C" fn leave_marker(signal: libc::c_int) {
    if let Some(path) = MARKER_PATH.get() {
        // SAFETY: open / close / raise 都是异步信号安全的，路径是启动时备好的 C 字符串
        unsafe {
            let file = libc::open(
                path.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC,
                0o600,
            );
            if file >= 0 {
                libc::close(file);
            }
        }
    }
    // SAFETY: 处理函数已被 SA_RESETHAND 摘掉，信号在返回时按缺省动作送达
    unsafe {
        libc::raise(signal);
    }
}

#[cfg(test)]
mod tests {
    use super::{remember, take, watch};

    #[test]
    fn fatal_signal_leaves_a_marker_that_is_read_once() {
        let path = std::env::temp_dir().join(format!("glimmer-crashed-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert!(!take(&path));
        remember(&path);
        // 用 SIGUSR1 代替真崩溃信号：缺省动作同样是杀进程，但系统不出崩溃报告
        // SAFETY: 子进程只调 sigaction / raise / _exit
        let child = unsafe { libc::fork() };
        assert!(child >= 0);
        if child == 0 {
            watch(&[libc::SIGUSR1]);
            unsafe {
                libc::raise(libc::SIGUSR1);
                libc::_exit(0);
            }
        }
        let mut status = 0;
        // SAFETY: child 是上面 fork 出来的进程
        unsafe { libc::waitpid(child, &mut status, 0) };
        assert!(libc::WIFSIGNALED(status));
        assert_eq!(libc::WTERMSIG(status), libc::SIGUSR1);
        assert!(take(&path));
        assert!(!take(&path));
    }
}
