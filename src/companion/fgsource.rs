// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2025-2026 Seyud
// Device Faker: https://github.com/Seyud/device_faker

//! 前台源装配：惰性启动 UidObserver（失败退 0.5s dumpsys 轮询）。

use std::{
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use log::warn;

use super::session::handle_fg_event;

pub(super) static FG_OBSERVER_STARTED: OnceLock<()> = OnceLock::new();

/// 首次 Apply 时惰性启动前台源线程（UidObserver → 轮询兜底）。
pub(super) fn spawn_fg_observer_once() {
    FG_OBSERVER_STARTED.get_or_init(|| {
        let sink: crate::fg_observer::FgSink =
            std::sync::Arc::new(|top: &[String]| handle_fg_event(top));
        crate::fg_observer::spawn_fg_source(sink);
    });
}

/// 前台源（observer 或轮询）是否已就绪。
pub(super) fn fg_ready() -> bool {
    crate::fg_observer::FG_READY.load(std::sync::atomic::Ordering::Acquire)
}

/// D2 限频告警间隔：同一分钟内最多一条 WARN。
pub(super) const FG_WARN_INTERVAL: Duration = Duration::from_secs(60);

/// D2 限频 WARN：前台源未就绪时属性/密度一律不应用。
pub(super) fn warn_fg_unavailable() {
    // 用 Option 表示「还没告警过」。旧实现初始化为 `Instant::now() - 60s`：开机后
    // 单调时钟不足 60 秒时这个减法会 panic，而 release 构建 `panic = "abort"`，
    // 会直接把 root companion 进程带走（开机自启的已配置 app 恰好会在这时触发）。
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let due = LAST
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|mut last| {
            let notify = last.is_none_or(|at| at.elapsed() >= FG_WARN_INTERVAL);
            if notify {
                *last = Some(Instant::now());
            }
            notify
        })
        .unwrap_or(false);
    if due {
        warn!(
            "foreground source not ready; session registration pending activation (will apply once FG events arrive)"
        );
    }
}
