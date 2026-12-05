use std::collections::HashMap;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// 进行中请求的取消令牌注册表：request_id -> token
#[derive(Default)]
pub struct Cancels(pub Mutex<HashMap<String, CancellationToken>>);
