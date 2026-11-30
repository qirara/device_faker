#!/system/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (c) 2025-2026 Seyud
# Device Faker: https://github.com/Seyud/device_faker

# 卸载前先处理 DPI 残留：若有未收尾的 DPI 伪装会话，按落盘的原始密度恢复
# （uninstall.sh 通常在开机早期执行，此时 wm 不可用，放到后台等开机完成）。
STATE_FILE=/data/adb/device_faker/state/density.orig
if [ -f "$STATE_FILE" ]; then
    ORIG=$(cat "$STATE_FILE" 2>/dev/null)
    case "$ORIG" in
        reset | [1-9]*)
            (
                until [ "$(getprop sys.boot_completed)" = "1" ]; do
                    sleep 2
                done
                case "$ORIG" in
                    reset) wm density reset ;;
                    *[!0-9]*) ;;
                    *) wm density "$ORIG" ;;
                esac
            ) >/dev/null 2>&1 &
            ;;
    esac
fi

rm -rf /data/adb/device_faker
