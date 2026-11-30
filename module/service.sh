#!/system/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (c) 2025-2026 Seyud
# Device Faker: https://github.com/Seyud/device_faker

# DPI 兜底恢复：`wm density` 写入的是跨重启保留的系统设置。若上次 DPI 伪装会话
# 在激活期间被重启 / companion 被杀打断，companion 落盘的原始密度会留在下面的
# 文件里；开机完成后据此恢复，避免伪装密度永久残留。
# 路径与 src/companion/density.rs 的 DENSITY_STATE_PATH 保持一致。
STATE_FILE=/data/adb/device_faker/state/density.orig

[ -f "$STATE_FILE" ] || exit 0

until [ "$(getprop sys.boot_completed)" = "1" ]; do
    sleep 2
done

ORIG=$(cat "$STATE_FILE" 2>/dev/null)
case "$ORIG" in
    reset) wm density reset >/dev/null 2>&1 && rm -f "$STATE_FILE" ;;
    '' | *[!0-9]*) rm -f "$STATE_FILE" ;;
    *) wm density "$ORIG" >/dev/null 2>&1 && rm -f "$STATE_FILE" ;;
esac
