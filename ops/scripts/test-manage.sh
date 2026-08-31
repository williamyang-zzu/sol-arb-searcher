#!/usr/bin/env bash

# 运维脚本回归测试遇到任何不一致立即失败。
set -Eeuo pipefail

# 根据测试脚本自身位置定位待测 manage.sh 和命令替身。
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# 使用系统临时目录创建唯一日志，避免污染仓库。
START_LOG="$(mktemp -t sol-arb-manage-start.XXXXXX)"
# stop 使用独立日志，避免依赖过滤或清空前一个文件。
STOP_LOG="$(mktemp -t sol-arb-manage-stop.XXXXXX)"
# 失败路径使用第三个独立日志。
FAIL_LOG="$(mktemp -t sol-arb-manage-fail.XXXXXX)"
# 退出时只删除本测试明确创建的三个临时文件。
trap 'rm -f -- "${START_LOG}" "${STOP_LOG}" "${FAIL_LOG}"' EXIT

# 运行 start；所有 systemd、Socket 和 TCP 操作都被离线替身接管。
OPS_TEST_LOG="${START_LOG}" \
SYSTEMCTL_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
FILE_TEST_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
TIMEOUT_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
SUDO_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
SERVICE_READY_TIMEOUT_SECS=2 \
EXECUTOR_STABILITY_SECS=1 \
"${SCRIPT_DIR}/manage.sh" start >/dev/null

# 只提取 start 行，排除正常的 is-active 就绪轮询。
ACTUAL_START_ORDER="$(awk '$1 == "start" { print }' "${START_LOG}")"
# 明确定义期望的正向依赖顺序。
EXPECTED_START_ORDER="$(printf '%s\n' 'start sol-arb-monitor.service' 'start sol-arb-searcher.service' 'start sol-arb-executor-client.service')"
# 启动顺序必须精确一致。
[[ "${ACTUAL_START_ORDER}" == "${EXPECTED_START_ORDER}" ]]

# 使用同一离线替身执行 status，验证带标签的健康输出。
STATUS_OUTPUT="$(OPS_TEST_LOG="${START_LOG}" \
  SYSTEMCTL_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  FILE_TEST_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  TIMEOUT_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  SUDO_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  SERVICE_READY_TIMEOUT_SECS=2 \
  EXECUTOR_STABILITY_SECS=1 \
  "${SCRIPT_DIR}/manage.sh" status)"
# 状态输出必须明确标识三个进程并报告健康。
[[ "${STATUS_OUTPUT}" == *"Monitor: active"* && "${STATUS_OUTPUT}" == *"Searcher: active"* && "${STATUS_OUTPUT}" == *"Executor Client: active"* && "${STATUS_OUTPUT}" == *"健康检查通过"* ]]

# 运行 stop；同样只使用离线命令替身。
OPS_TEST_LOG="${STOP_LOG}" \
SYSTEMCTL_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
FILE_TEST_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
TIMEOUT_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
SUDO_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
SERVICE_READY_TIMEOUT_SECS=2 \
EXECUTOR_STABILITY_SECS=1 \
"${SCRIPT_DIR}/manage.sh" stop >/dev/null

# 只提取 stop 行。
ACTUAL_STOP_ORDER="$(awk '$1 == "stop" { print }' "${STOP_LOG}")"
# 明确定义期望的反向依赖顺序。
EXPECTED_STOP_ORDER="$(printf '%s\n' 'stop sol-arb-executor-client.service' 'stop sol-arb-searcher.service' 'stop sol-arb-monitor.service')"
# 停止顺序必须精确一致。
[[ "${ACTUAL_STOP_ORDER}" == "${EXPECTED_STOP_ORDER}" ]]

# 模拟 Searcher 进程 active 但本机 gRPC Feed 始终未监听。
if OPS_TEST_LOG="${FAIL_LOG}" \
  OPS_TEST_FAIL_KIND=tcp \
  SYSTEMCTL_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  FILE_TEST_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  TIMEOUT_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  SUDO_COMMAND="${SCRIPT_DIR}/test-command-fixture.sh" \
  SERVICE_READY_TIMEOUT_SECS=2 \
  EXECUTOR_STABILITY_SECS=1 \
  "${SCRIPT_DIR}/manage.sh" start >/dev/null 2>&1; then
  # 依赖未就绪却返回成功属于严重回归。
  echo "manage.sh unexpectedly started through an unavailable Searcher Feed" >&2
  # 显式返回失败。
  exit 1
fi
# 失败路径绝不能启动 Executor Client。
if grep -q '^start sol-arb-executor-client.service$' "${FAIL_LOG}"; then
  # 输出固定错误，不泄露测试环境。
  echo "manage.sh started Executor Client before Searcher Feed readiness" >&2
  # 显式返回失败。
  exit 1
fi

# 输出单一成功结论，方便本地或 CI 查看。
echo "manage.sh orchestration test passed"
