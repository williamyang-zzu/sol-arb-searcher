#!/usr/bin/env bash

# 遇到错误、未定义变量或管道失败时立即退出，避免带病继续操作服务。
set -Eeuo pipefail

# 固定三个服务的依赖顺序，启动时从左到右，停止时从右到左。
MONITOR_SERVICE="sol-arb-monitor.service"
# Searcher 必须在 Monitor 就绪之后启动。
SEARCHER_SERVICE="sol-arb-searcher.service"
# Executor Client 必须最后启动，避免连接尚未就绪的 Trigger Feed。
EXECUTOR_SERVICE="sol-arb-executor-client.service"

# Monitor 的生产默认 Socket；自定义路径时可临时设置 MONITOR_READY_SOCKET 覆盖。
MONITOR_READY_SOCKET="${MONITOR_READY_SOCKET:-/run/sol-arb-monitor/monitor.sock}"
# Searcher Candidate/Trigger Feed 默认只监听本机；自定义绑定时可覆盖这两个值。
SEARCHER_READY_HOST="${SEARCHER_READY_HOST:-127.0.0.1}"
# Searcher Candidate/Trigger Feed 的默认 gRPC 端口。
SEARCHER_READY_PORT="${SEARCHER_READY_PORT:-50051}"
# 每个依赖最多等待 60 秒，慢机器可通过 SERVICE_READY_TIMEOUT_SECS 调大。
SERVICE_READY_TIMEOUT_SECS="${SERVICE_READY_TIMEOUT_SECS:-60}"
# Executor 启动后继续观察 5 秒，避免把立即崩溃误判为启动成功。
EXECUTOR_STABILITY_SECS="${EXECUTOR_STABILITY_SECS:-5}"
# systemctl 默认使用系统命令；测试可注入不触碰真实服务的替身。
SYSTEMCTL_COMMAND="${SYSTEMCTL_COMMAND:-systemctl}"
# Socket 类型检查默认使用系统 test；测试可注入无副作用替身。
FILE_TEST_COMMAND="${FILE_TEST_COMMAND:-/usr/bin/test}"
# TCP 探测默认使用 GNU timeout；测试可注入无副作用替身。
TIMEOUT_COMMAND="${TIMEOUT_COMMAND:-timeout}"
# 非 root 默认使用 sudo；测试可注入不提升权限的替身。
SUDO_COMMAND="${SUDO_COMMAND:-sudo}"

# 输出统一错误信息，方便 systemd 运维时快速定位失败阶段。
fail() {
  # 所有错误统一写到 stderr，便于脚本调用方区分正常输出。
  echo "错误：$*" >&2
  # 返回非零状态，让部署脚本和 CI 能可靠发现失败。
  exit 1
}

# 非 root 用户通过 sudo 执行 systemd 操作；root 用户则直接执行。
run_privileged() {
  # EUID 为 0 表示当前已经拥有系统管理权限。
  if [[ "${EUID}" -eq 0 ]]; then
    # 原样执行命令和参数，避免 eval 带来的注入与转义风险。
    "$@"
  else
    # 只把明确的 systemd/文件检查命令交给 sudo。
    "${SUDO_COMMAND}" -- "$@"
  fi
}

# 检查正整数配置，防止错误等待参数造成无限循环或算术异常。
require_positive_integer() {
  # 第一个参数是待校验值，第二个参数是便于报错的配置名。
  local value="$1"
  # 保存配置名，仅用于固定格式错误提示。
  local name="$2"
  # 只接受不以 0 开头的十进制正整数。
  [[ "${value}" =~ ^[1-9][0-9]*$ ]] || fail "${name} 必须是正整数"
}

# 等待指定 systemd 服务进入 active 状态。
wait_for_active() {
  # 保存目标服务名，避免循环中重复读取位置参数。
  local service="$1"
  # 从零开始累计等待秒数。
  local elapsed=0
  # 在超时前每秒检查一次服务状态。
  while (( elapsed < SERVICE_READY_TIMEOUT_SECS )); do
    # is-active 只检查状态，不会打印环境变量或配置内容。
    if run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${service}"; then
      # 服务进入 active 后立即返回成功。
      return 0
    fi
    # 等待一秒，避免高频轮询 systemd。
    sleep 1
    # 更新已经等待的时间。
    elapsed=$((elapsed + 1))
  done
  # 超时后中止整个启动链，不继续启动下游服务。
  fail "${service} 在 ${SERVICE_READY_TIMEOUT_SECS}s 内没有进入 active；请运行 ops/scripts/manage.sh status"
}

# 等待 Monitor 创建私有 Unix Socket，确认其接收端真正可用。
wait_for_monitor_socket() {
  # 从零开始累计等待秒数。
  local elapsed=0
  # 在超时前每秒检查一次 Socket 文件类型。
  while (( elapsed < SERVICE_READY_TIMEOUT_SECS )); do
    # /usr/bin/test -S 只判断是否为 Socket，不读取 Socket 或任何配置。
    if run_privileged "${FILE_TEST_COMMAND}" -S "${MONITOR_READY_SOCKET}"; then
      # Socket 已创建，Monitor 可以接受生产端连接。
      return 0
    fi
    # 等待一秒，给 Monitor 留出数据库初始化和绑定时间。
    sleep 1
    # 更新已经等待的时间。
    elapsed=$((elapsed + 1))
  done
  # Socket 未出现时阻止 Searcher 启动。
  fail "Monitor Socket 在 ${SERVICE_READY_TIMEOUT_SECS}s 内没有就绪；请检查 ${MONITOR_SERVICE}"
}

# 使用 Bash 的 /dev/tcp 检查 Searcher 本机 gRPC 监听端口。
searcher_port_is_ready() {
  # timeout 限制单次连接探测，避免异常网络栈让脚本卡住。
  "${TIMEOUT_COMMAND}" 1 bash -c 'exec 3<>"/dev/tcp/${1}/${2}"' _ "${SEARCHER_READY_HOST}" "${SEARCHER_READY_PORT}" >/dev/null 2>&1
}

# 等待 Searcher 真正监听 Candidate/Trigger Feed，而不只看进程状态。
wait_for_searcher_feed() {
  # 从零开始累计等待秒数。
  local elapsed=0
  # 在超时前每秒执行一次短连接探测。
  while (( elapsed < SERVICE_READY_TIMEOUT_SECS )); do
    # 服务必须保持 active，同时 gRPC TCP 端口也必须已经监听。
    if run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${SEARCHER_SERVICE}" && searcher_port_is_ready; then
      # 两项条件同时满足才允许启动 Executor Client。
      return 0
    fi
    # 等待一秒，避免冷启动快照期间频繁连接。
    sleep 1
    # 更新已经等待的时间。
    elapsed=$((elapsed + 1))
  done
  # Feed 未就绪时阻止 Executor Client 启动。
  fail "Searcher Feed 在 ${SERVICE_READY_TIMEOUT_SECS}s 内没有监听 ${SEARCHER_READY_HOST}:${SEARCHER_READY_PORT}"
}

# 按 Monitor、Searcher、Executor Client 的依赖顺序启动。
start_services() {
  # 先启动持久化与终态采集服务。
  run_privileged "${SYSTEMCTL_COMMAND}" start "${MONITOR_SERVICE}"
  # 确认 Monitor 进程处于 active。
  wait_for_active "${MONITOR_SERVICE}"
  # 确认 Monitor Socket 已经可以接受连接。
  wait_for_monitor_socket
  # 再启动负责链上监听、筛选和 Trigger 发布的 Searcher。
  run_privileged "${SYSTEMCTL_COMMAND}" start "${SEARCHER_SERVICE}"
  # 确认 Searcher 进程处于 active。
  wait_for_active "${SEARCHER_SERVICE}"
  # 确认 Searcher 的本机 gRPC Feed 已经实际监听。
  wait_for_searcher_feed
  # 最后启动负责构建、签名与广播的 Executor Client。
  run_privileged "${SYSTEMCTL_COMMAND}" start "${EXECUTOR_SERVICE}"
  # 确认 Executor Client 进程处于 active。
  wait_for_active "${EXECUTOR_SERVICE}"
  # 观察一个短稳定窗口，捕获配置错误导致的立即退出。
  sleep "${EXECUTOR_STABILITY_SECS}"
  # 稳定窗口结束后必须仍为 active，否则启动验收失败。
  run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${EXECUTOR_SERVICE}" || fail "${EXECUTOR_SERVICE} 未通过 ${EXECUTOR_STABILITY_SECS}s 稳定性检查"
  # 给运维人员输出不含任何配置值的成功摘要。
  echo "启动成功：Monitor、Searcher、Executor Client 均已就绪。"
}

# 按依赖的反方向停止，避免上游先停造成下游异常重试。
stop_services() {
  # 先停止可能继续构建或广播交易的 Executor Client。
  run_privileged "${SYSTEMCTL_COMMAND}" stop "${EXECUTOR_SERVICE}"
  # 再停止 Trigger 和候选数据生产者 Searcher。
  run_privileged "${SYSTEMCTL_COMMAND}" stop "${SEARCHER_SERVICE}"
  # 最后停止仍可能补采集终态的 Monitor。
  run_privileged "${SYSTEMCTL_COMMAND}" stop "${MONITOR_SERVICE}"
  # 输出不含敏感信息的停止结果。
  echo "停止完成：Executor Client、Searcher、Monitor 均已停止。"
}

# 展示简洁状态；不会读取或打印 runtime.env。
show_status() {
  # 保存 Monitor 状态；inactive 不应让状态命令提前退出。
  local monitor_state
  # 丢弃 systemctl 自己的错误文字，只保留标准状态词。
  monitor_state="$(run_privileged "${SYSTEMCTL_COMMAND}" is-active "${MONITOR_SERVICE}" 2>/dev/null || true)"
  # 保存 Searcher 状态；inactive 不应让状态命令提前退出。
  local searcher_state
  # 丢弃 systemctl 自己的错误文字，只保留标准状态词。
  searcher_state="$(run_privileged "${SYSTEMCTL_COMMAND}" is-active "${SEARCHER_SERVICE}" 2>/dev/null || true)"
  # 保存 Executor Client 状态；inactive 不应让状态命令提前退出。
  local executor_state
  # 丢弃 systemctl 自己的错误文字，只保留标准状态词。
  executor_state="$(run_privileged "${SYSTEMCTL_COMMAND}" is-active "${EXECUTOR_SERVICE}" 2>/dev/null || true)"
  # 缺少 unit 时统一显示 unknown。
  monitor_state="${monitor_state:-unknown}"
  # 缺少 unit 时统一显示 unknown。
  searcher_state="${searcher_state:-unknown}"
  # 缺少 unit 时统一显示 unknown。
  executor_state="${executor_state:-unknown}"
  # 使用明确标签输出，避免三行 active 无法区分服务。
  printf 'Monitor: %s\nSearcher: %s\nExecutor Client: %s\n' "${monitor_state}" "${searcher_state}" "${executor_state}"
  # 补充一次依赖就绪性检查并输出明确结论。
  if run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${MONITOR_SERVICE}" && run_privileged "${FILE_TEST_COMMAND}" -S "${MONITOR_READY_SOCKET}" && run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${SEARCHER_SERVICE}" && searcher_port_is_ready && run_privileged "${SYSTEMCTL_COMMAND}" is-active --quiet "${EXECUTOR_SERVICE}"; then
    # 所有进程与本地通信端点均正常。
    echo "健康检查通过：服务状态与本地通信端点均正常。"
  else
    # 返回非零状态，方便外部监控发现异常。
    fail "健康检查未通过；可运行 ops/scripts/manage.sh logs 查看脱敏服务日志"
  fi
}

# 持续查看三个服务日志；日志内容由应用自身脱敏规则约束。
follow_logs() {
  # -f 持续跟随，Ctrl+C 只退出日志查看，不停止服务。
  run_privileged journalctl -f --no-pager -u "${MONITOR_SERVICE}" -u "${SEARCHER_SERVICE}" -u "${EXECUTOR_SERVICE}"
}

# 在执行任何操作前校验等待配置。
require_positive_integer "${SERVICE_READY_TIMEOUT_SECS}" "SERVICE_READY_TIMEOUT_SECS"
# Executor 稳定观察期同样必须是正整数。
require_positive_integer "${EXECUTOR_STABILITY_SECS}" "EXECUTOR_STABILITY_SECS"
# Linux 部署必须提供 systemctl。
command -v "${SYSTEMCTL_COMMAND}" >/dev/null 2>&1 || fail "未找到 systemctl；该脚本只支持 systemd Linux"
# TCP 就绪探测依赖 GNU coreutils 的 timeout。
command -v "${TIMEOUT_COMMAND}" >/dev/null 2>&1 || fail "未找到 timeout；请安装 GNU coreutils"
# 非 root 环境必须提供 sudo 或显式测试替身。
if [[ "${EUID}" -ne 0 ]]; then
  # 只检查命令存在，不读取 sudo 配置或凭据。
  command -v "${SUDO_COMMAND}" >/dev/null 2>&1 || fail "非 root 运维需要 sudo"
fi

# 读取第一个位置参数作为管理动作，默认仅查看状态而不改变服务。
ACTION="${1:-status}"
# 管理脚本只接受一个动作，拒绝悄悄忽略多余参数。
(( $# <= 1 )) || fail "用法：$0 {start|stop|restart|status|logs}"
# 根据动作执行单一、明确的运维流程。
case "${ACTION}" in
  # start 严格按依赖顺序启动并执行就绪检查。
  start)
    # 调用统一启动函数。
    start_services
    ;;
  # stop 严格按反向依赖顺序停止。
  stop)
    # 调用统一停止函数。
    stop_services
    ;;
  # restart 先完整停止再重新执行有序启动和健康检查。
  restart)
    # 先按反向依赖顺序停止。
    stop_services
    # 再按正向依赖顺序启动。
    start_services
    ;;
  # status 是无副作用的默认操作。
  status)
    # 输出进程与本地端点健康状态。
    show_status
    ;;
  # logs 统一跟随三个服务，便于关联排查。
  logs)
    # 打开 systemd 日志跟随模式。
    follow_logs
    ;;
  # 其他输入一律拒绝，避免误执行。
  *)
    # 输出固定用法，不包含任何环境或密钥信息。
    fail "用法：$0 {start|stop|restart|status|logs}"
    ;;
esac
