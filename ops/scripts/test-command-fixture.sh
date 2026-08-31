#!/usr/bin/env bash

# 这是无外部副作用的运维测试替身，任何异常都立即退出。
set -Eeuo pipefail

# 被当作 sudo 调用时，去掉分隔符并执行后面的测试替身命令。
if [[ "${1:-}" == "--" ]]; then
  # 删除 sudo 的 -- 参数。
  shift
  # 执行原始命令；测试中仍然只会回到本替身。
  exec "$@"
fi

# 根据第一个参数模拟 systemctl、test 或 timeout。
case "${1:-}" in
  # start 和 stop 只记录顺序，不触碰真实 systemd。
  start|stop)
    # 把公开服务名和动作写入临时测试日志。
    printf '%s\n' "$*" >>"${OPS_TEST_LOG:?}"
    ;;
  # is-active 始终模拟健康服务，并记录调用。
  is-active)
    # 把状态检查写入临时测试日志。
    printf '%s\n' "$*" >>"${OPS_TEST_LOG:?}"
    # 非 quiet 调用需要输出 systemctl 风格状态词。
    if [[ "${2:-}" != "--quiet" ]]; then
      # 固定返回 active，供 status 输出测试使用。
      echo "active"
    fi
    ;;
  # -S 模拟 Monitor Unix Socket 已就绪。
  -S)
    # 指定 file 失败模式时模拟 Monitor Socket 永远未创建。
    [[ "${OPS_TEST_FAIL_KIND:-}" != "file" ]]
    ;;
  # 数字 1 是 timeout 的秒数参数，模拟 TCP 探测成功。
  1)
    # 指定 tcp 失败模式时模拟 Searcher Feed 永远没有监听。
    [[ "${OPS_TEST_FAIL_KIND:-}" != "tcp" ]]
    ;;
  # 任何未预期调用都应使测试失败。
  *)
    # 错误只包含测试参数，不包含运行配置。
    echo "unexpected test command: $*" >&2
    # 返回失败，防止测试漏掉真实命令调用。
    exit 1
    ;;
esac
