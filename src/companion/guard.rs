// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2025-2026 Seyud
// Device Faker: https://github.com/Seyud/device_faker

//! 全局属性写入的安全护栏。
//!
//! companion 以 root 身份经 resetprop 直接改写**全局**属性区（`companion_resetprop`
//! 模式）。配置除了用户手写，还可能来自 WebUI 在线模板库导入的第三方模板——模板可以
//! 携带 `packages`、`custom_props` 与 `companion_resetprop = true`，导入后目标 app 一启动
//! 就会生效。为防止一份恶意或写错的模板借本模块打开 ADB 远程调试、关闭 adb 鉴权、改写
//! init 控制属性等，这里拒绝写入/删除与调试通道、USB 功能、init 控制、SELinux 相关的
//! 属性键。
//!
//! 只作用于全局写入（companion）；进程内 COW 只影响目标 app 自身，不受此限制。

use std::collections::HashMap;

/// 整个前缀族都不允许全局写入或删除。
const BLOCKED_PREFIXES: &[&str] = &[
    // init 服务控制（ctl.start / ctl.stop / ctl.restart ...）
    "ctl.",
    // SELinux 相关开关
    "selinux.",
    // adb：TCP 端口、adb root、鉴权开关
    "service.adb.",
    "persist.adb.",
    "persist.service.adb.",
    "ro.adb.",
    // USB 功能（切换到 adb / mtp 等）
    "sys.usb.",
    "persist.sys.usb.",
    "persist.vendor.usb.",
    // 关机 / 重启
    "sys.powerctl",
    // 旧版 root 开关
    "persist.sys.root_access",
];

/// 调试 / 安全开关：只允许写成「更安全」的值。
///
/// `(key, 允许写入的值, 是否允许删除)`。删除 `ro.debuggable` 等同于 0（安全方向），
/// 删除 `ro.secure` 会让部分组件按「不安全」处理，因此不允许。
const GUARDED_SWITCHES: &[(&str, &str, bool)] = &[
    ("ro.debuggable", "0", true),
    ("ro.force.debuggable", "0", true),
    ("ro.secure", "1", false),
];

fn has_blocked_prefix(key: &str) -> bool {
    BLOCKED_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

/// 全局写入 `key = value` 是否被拒绝。
pub(super) fn is_blocked_set(key: &str, value: &str) -> bool {
    if has_blocked_prefix(key) {
        return true;
    }
    GUARDED_SWITCHES
        .iter()
        .any(|(guarded, safe_value, _)| *guarded == key && value.trim() != *safe_value)
}

/// 全局删除 `key` 是否被拒绝。
pub(super) fn is_blocked_delete(key: &str) -> bool {
    if has_blocked_prefix(key) {
        return true;
    }
    GUARDED_SWITCHES
        .iter()
        .any(|(guarded, _, delete_ok)| *guarded == key && !delete_ok)
}

/// 从一次 Apply 请求里剔除被拒绝的键，返回被剔除的键（已排序，便于日志稳定）。
pub(super) fn strip_blocked(
    props: &mut HashMap<String, String>,
    delete_props: &mut Vec<String>,
) -> Vec<String> {
    let mut refused = Vec::new();
    props.retain(|key, value| {
        let blocked = is_blocked_set(key, value);
        if blocked {
            refused.push(key.clone());
        }
        !blocked
    });
    delete_props.retain(|key| {
        let blocked = is_blocked_delete(key);
        if blocked {
            refused.push(key.clone());
        }
        !blocked
    });
    refused.sort();
    refused.dedup();
    refused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_remote_debug_channels() {
        assert!(is_blocked_set("persist.adb.tcp.port", "5555"));
        assert!(is_blocked_set("service.adb.tcp.port", "5555"));
        assert!(is_blocked_set("service.adb.root", "1"));
        assert!(is_blocked_set("ro.adb.secure", "0"));
        assert!(is_blocked_set("persist.sys.usb.config", "adb"));
        assert!(is_blocked_set("ctl.start", "adbd"));
        assert!(is_blocked_set("sys.powerctl", "reboot"));
        assert!(is_blocked_delete("ro.adb.secure"));
    }

    #[test]
    fn guarded_switches_only_allow_safe_direction() {
        assert!(is_blocked_set("ro.debuggable", "1"));
        assert!(!is_blocked_set("ro.debuggable", "0"));
        assert!(!is_blocked_delete("ro.debuggable"));
        assert!(is_blocked_set("ro.secure", "0"));
        assert!(!is_blocked_set("ro.secure", "1"));
        assert!(is_blocked_delete("ro.secure"));
    }

    #[test]
    fn device_identity_props_pass() {
        for key in [
            "ro.product.model",
            "ro.product.vendor.brand",
            "ro.build.fingerprint",
            "ro.soc.model",
            "ro.vendor.boot_security_patch",
            "persist.sys.locale",
            "ro.boot.verifiedbootstate",
        ] {
            assert!(!is_blocked_set(key, "x"), "{key} should pass");
            assert!(!is_blocked_delete(key), "{key} delete should pass");
        }
    }

    #[test]
    fn strip_blocked_reports_and_removes() {
        let mut props = HashMap::from([
            ("ro.product.model".to_string(), "X".to_string()),
            ("persist.adb.tcp.port".to_string(), "5555".to_string()),
        ]);
        let mut deletes = vec!["ro.secure".to_string(), "ro.product.marketname".to_string()];
        let refused = strip_blocked(&mut props, &mut deletes);
        assert_eq!(refused, vec!["persist.adb.tcp.port", "ro.secure"]);
        assert!(props.contains_key("ro.product.model"));
        assert_eq!(deletes, vec!["ro.product.marketname"]);
    }
}
