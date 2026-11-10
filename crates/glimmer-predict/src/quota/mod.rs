//! 请求量控制：按分钟限流，按月记请求数。联想、翻译、释义兜底发出去的每个请求都先过这里。

mod ledger;
mod request_quota;

pub use request_quota::RequestQuota;
