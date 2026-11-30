// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (c) 2025-2026 Seyud
// Device Faker: https://github.com/Seyud/device_faker

//! 密度（`wm density`）读写与恢复。
//!
//! `wm density <N>` 写的是 `Settings.Secure.display_density_forced`，**跨重启保留**。
//! 会话只在内存里记着原始值：激活期间若设备重启或 companion 被杀，伪装密度会永久
//! 留在系统里。因此激活前把原始值落盘到 [`DENSITY_STATE_PATH`]，正常恢复后删除；
//! 残留文件由 `service.sh`（开机）/ `uninstall.sh`（卸载）兜底恢复，下一次 Apply
//! 也会优先采用它作为原始值。

use std::{fs, io, path::Path};

/// DPI 会话激活期间的「原始密度」落盘位置。内容为 `reset` 或十进制密度值。
/// 与 `module/service.sh`、`module/uninstall.sh` 中的路径保持一致。
pub(super) const DENSITY_STATE_PATH: &str = "/data/adb/device_faker/state/density.orig";

pub(super) fn run_wm_density(args: &[&str]) -> anyhow::Result<String> {
    let mut command = std::process::Command::new("/system/bin/wm");
    command.arg("density").args(args);

    let output =
        match command.output() {
            Ok(output) => output,
            Err(first_error) => {
                // Some root environments expose Android tools through PATH only.
                let mut fallback = std::process::Command::new("wm");
                fallback.arg("density").args(args).output().map_err(|second_error| {
                anyhow::anyhow!(
                    "failed to execute /system/bin/wm ({first_error}) or wm ({second_error})"
                )
            })?
            }
        };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        anyhow::bail!(
            "wm density {:?} failed with status {}: {}",
            args,
            output.status,
            stderr.trim()
        );
    }

    let mut text = stdout.into_owned();
    if !stderr.trim().is_empty() {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    Ok(text)
}

pub(super) fn query_density_override() -> anyhow::Result<Option<u32>> {
    let output = run_wm_density(&[])?;
    for line in output.lines() {
        let Some((label, value)) = line.split_once(':') else {
            continue;
        };
        if !label.trim().eq_ignore_ascii_case("override density") {
            continue;
        }

        let value = value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("reset") || value == "0" {
            return Ok(None);
        }

        let density = value
            .parse::<u32>()
            .map_err(|e| anyhow::anyhow!("invalid Override density value '{value}': {e}"))?;
        return Ok(Some(density));
    }

    // AOSP omits the Override density line when no override is active.
    Ok(None)
}

pub(super) fn set_density(density: Option<u32>) -> anyhow::Result<()> {
    let density_string;
    let args = if let Some(density) = density {
        density_string = density.to_string();
        vec![density_string.as_str()]
    } else {
        vec!["reset"]
    };
    run_wm_density(&args).map(|_| ())
}

pub(super) fn restore_density(original_density: Option<u32>) -> anyhow::Result<()> {
    set_density(original_density)
}

/// 解析落盘的原始密度：`reset` → `Some(None)`，正整数 → `Some(Some(n))`，其余 → `None`。
fn parse_density_state(text: &str) -> Option<Option<u32>> {
    match text.trim() {
        "reset" => Some(None),
        value => value.parse::<u32>().ok().filter(|d| *d > 0).map(Some),
    }
}

/// 读取上次未正常收尾的会话留下的原始密度（没有残留或内容无效时返回 `None`）。
pub(super) fn read_density_state() -> Option<Option<u32>> {
    let text = fs::read_to_string(DENSITY_STATE_PATH).ok()?;
    parse_density_state(&text)
}

/// 激活前落盘原始密度。已有残留文件时保留它（它记录的才是最早的真实原始值）。
pub(super) fn write_density_state(original_density: Option<u32>) -> io::Result<()> {
    let path = Path::new(DENSITY_STATE_PATH);
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = original_density.map_or_else(|| "reset".to_string(), |d| d.to_string());
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format!("{text}\n"))?;
    fs::rename(&tmp, path)
}

/// 原始密度已成功恢复：删除落盘记录。
pub(super) fn clear_density_state() {
    let _ = fs::remove_file(DENSITY_STATE_PATH);
}

#[cfg(test)]
mod tests {
    use super::parse_density_state;

    #[test]
    fn parses_density_state() {
        assert_eq!(parse_density_state("reset\n"), Some(None));
        assert_eq!(parse_density_state(" 440\n"), Some(Some(440)));
        assert_eq!(parse_density_state("0"), None);
        assert_eq!(parse_density_state("-1"), None);
        assert_eq!(parse_density_state("abc"), None);
        assert_eq!(parse_density_state(""), None);
    }
}
