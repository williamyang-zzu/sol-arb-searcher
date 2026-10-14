#!/usr/bin/env bash
# 只导出本轮结果；不会签名、广播或创建账户。
set -euo pipefail
# 第一项参数是 Executor 输出的发送总结 JSON。
report_file="${1:?用法: finish-smoke.sh <smoke-report.json> [monitor.sqlite3]}"
# 从脚本所在位置定位项目，不依赖操作者当前目录。
project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# 切到项目目录，由 Rust 程序内部加载配置；Shell 不读取或 source .env。
cd -- "$project_dir"
# 可选第二项只指定公开的本地数据库路径，不包含 RPC 凭据。
if [[ $# -ge 2 ]]; then
  # 只覆写 Monitor 数据库路径，不改变任何交易参数。
  export MONITOR_DATABASE_PATH="$2"
fi
# 发送清单由 Executor 自动写入，与发送总结使用相同文件名前缀。
manifest_file="${report_file%.*}.broadcasts.json"
# 完整链上统计另存文件，不覆盖发送总结或清单。
output_file="${report_file%.*}.monitor.json"
# 等待最多 90 秒；缺失项保持未知，后续可再次运行同一命令补齐。
exec ./target/debug/sol-arb-monitor smoke-report --manifest "$manifest_file" --output "$output_file" --wait-ms 90000
