#!/usr/bin/env bash
# 离线验收启动包装脚本；替换交易与报告命令，不加载配置、不访问网络。
set -euo pipefail
# 从测试脚本位置定位源码目录。
project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
# 每次测试使用自己的临时目录。
fixture_dir="$(mktemp -d "${TMPDIR:-/tmp}/arb-smoke-wrapper.XXXXXX")"
# 测试结束只删除明确创建的日志文件和空目录。
trap 'rm -f -- "$fixture_dir/calls"; rmdir -- "$fixture_dir"' EXIT
# 分别验证正常完成、Executor 故障、导出故障以及两者都故障。
for scenario in '0 0 0' '7 0 7' '0 9 9' '7 9 7'; do
  # 本行只解析写死的三个测试退出码，不涉及运行配置。
  read -r executor_code report_code expected_code <<<"$scenario"
  # 清空这一轮的命令记录。
  : >"$fixture_dir/calls"
  # 把 env/bash/cd 替换为函数，确保绝不启动真实 Executor 或 Monitor。
  if SMOKE_WRAPPER_PROJECT="$project_dir" SMOKE_WRAPPER_LOG="$fixture_dir/calls" \
    SMOKE_WRAPPER_EXECUTOR_CODE="$executor_code" SMOKE_WRAPPER_REPORT_CODE="$report_code" \
    zsh -f -c '
      # 替换固定的本机目录，让离线测试也能在其他机器运行。
      cd() { builtin cd -- "$SMOKE_WRAPPER_PROJECT"; }
      # env 在被测脚本中仅用于启动 Executor；不执行传入的任何参数。
      env() { print -r -- executor >> "$SMOKE_WRAPPER_LOG"; return "$SMOKE_WRAPPER_EXECUTOR_CODE"; }
      # bash 在被测脚本中仅用于报告导出；同样只记录而不执行。
      bash() { print -r -- report >> "$SMOKE_WRAPPER_LOG"; return "$SMOKE_WRAPPER_REPORT_CODE"; }
      # 函数替身已经就绪，现在才解释真实包装脚本。
      source "$1"
    ' smoke-wrapper "$project_dir/ops/scripts/run-executor.sh"; then
    # 正常退出记为零。
    actual_code=0
  else
    # 保留异常退出码，供下面断言比较。
    actual_code=$?
  fi
  # 两个阶段必须各运行一次，且先执行再导出。
  [[ "$(<"$fixture_dir/calls")" == $'executor\nreport' ]]
  # 任一阶段失败，都不能伪装为成功。
  [[ "$actual_code" == "$expected_code" ]]
done
# 仅输出离线验收结论，不输出策略、配置或钱包资料。
echo 'smoke wrapper offline tests passed'
