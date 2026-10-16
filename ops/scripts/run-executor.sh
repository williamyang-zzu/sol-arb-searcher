#!/bin/zsh

# Stop immediately when the executor process cannot be started correctly.
set -e

# Run from the repository root so dotenv loads the existing private .env file.
cd /Users/bitlayer/mev/sol-arb-searcher

# 记录 Executor 退出状态；即使异常退出，也尝试导出已经提交的交易结果。
executor_status=0

# Start the bounded 10-minute run: 200ms interval, at most 100 sends per 20s burst.
env \
  CANDIDATE_FEED_URL=http://127.0.0.1:50171 \
  TRIGGER_FEED_URL=http://127.0.0.1:50171 \
  MONITOR_ENABLED=true \
  MONITOR_SOCKET_PATH=/tmp/arb-smoke-15m-RiG3ep/monitor.sock \
  EXECUTOR_SCHEDULING_MODE=material-event \
  EXECUTION_MODE=best-direction \
  EXECUTOR_BURST_DURATION_MS=20000 \
  EXECUTOR_MAX_BURST_TX=100 \
  EXECUTOR_PREEMPT_PRICE_MOVE_MARGIN_BPS=100 \
  EXECUTOR_MATERIAL_ACTIVATION_MAX_AGE_MS=10000 \
  TRANSACTION_INTERVAL_MS=200 \
  WSOL_AMOUNT_IN=5000000 \
  MIN_PROFIT_LAMPORTS=7000 \
  COMPUTE_UNIT_LIMIT=300000 \
  COMPUTE_UNIT_PRICE_MICRO_LAMPORTS=3000 \
  EXECUTOR_SEND_ENABLED=true \
  EXECUTOR_SIMULATE_ONLY=false \
  EXECUTOR_SMOKE_MODE=true \
  EXECUTOR_NETWORK=mainnet \
  EXECUTOR_MAINNET_ACK=I_UNDERSTAND_THIS_SENDS_REAL_TRANSACTIONS \
  SMOKE_RUN_DURATION_SECS=1200 \
  SMOKE_MAX_BROADCASTS=6000 \
  SMOKE_MAX_NEW_TARGET_ATAS=10 \
  SMOKE_REPORT_FILE=/tmp/arb-smoke-15m-RiG3ep/smoke-report.json \
  ATA_PREPARER_ENABLED=true \
  ATA_PREPARER_MAINNET_ACK=I_UNDERSTAND_ATA_PREPARATION_SPENDS_SOL \
  ATA_PREPARER_STATE_FILE=/tmp/arb-smoke-15m-RiG3ep/ata-cache-state.json \
  RUST_LOG=info \
  ./target/debug/sol-arb-executor-client || executor_status=$?

# Executor 停止发送后，独立 Monitor 按本轮签名清单导出统计。
# 该步骤只读数据库，不会追加交易；等待有明确截止时间。
# 导出失败也必须保留非零状态，不能仅凭脚本运行结束判断测试成功。
report_status=0
# 保持 Monitor 运行，先完成只读导出；本脚本不停止后台依赖进程。
bash ./ops/scripts/finish-smoke.sh /tmp/arb-smoke-15m-RiG3ep/smoke-report.json /tmp/arb-smoke-15m-RiG3ep/monitor.sqlite3 || report_status=$?
# 优先返回真实的 Executor 故障，避免被后续导出成功覆盖。
if (( executor_status != 0 )); then
  # Executor 已保存清单和异常停止原因，操作员可用同一清单重新导出。
  exit "$executor_status"
fi
# Executor 正常退出但报告导出失败时，同样不能标为验收成功。
exit "$report_status"
