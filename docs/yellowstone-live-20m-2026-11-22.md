# Yellowstone 主网20分钟 Smoke — 2026-11-22

用户手动启动真实 Executor。本轮已按时完成，Monitor、Searcher、Executor 和观察器均已退出。时间默认北京时间（Asia/Shanghai）。本记录是实测证据，不是安全审计或盈利保证。

## 运行边界与检查

- main 基线 `e96d0c2bd9d71cb6e736b04e65c4d2c297e25af9`。初始仅有上一轮准备过期的 work-status 文档记录，予以保留；业务源码、依赖、锁文件、Program、真实配置和权限未修改，未安装软件、运行 deploy.sh/systemd 或 commit/push。
- 实际项目工具链 Rust/Cargo **1.89.0**。三个 Release 重新执行 `cargo build --release --locked --offline -p sol-arb-monitor -p sol-arb-searcher -p sol-arb-executor-client` 通过；Executor binary 13项测试、格式和运行脚本语法检查通过。生产源码未变，完整 workspace、严格 Clippy 和外部 Surfpool 本轮未重跑。
- Monitor→Searcher 于16:39:26启动。16:42:26初次就绪后，主 Yellowstone 于16:43:09.940735断开，16:43:10.791073恢复，造成稳定计时重置；用户16:43:38首次启动因仅稳定12.4秒而被拦截，Executor未启动、未花费资金。16:44:39复核稳定73.5秒。断开根因未在本轮确认。
- 用户随后于16:45:52手动启动；原生钱包初始化完成 **16:46:16.268419**，耗时24102ms，READY57。有效窗口 **16:46:16.268419–17:06:16.268419，1200秒**，启动时间不计入。原生退出原因 `duration-limit`，没有延长、自动重跑或门槛变更。
- 准备期间真实发送、创建及关闭ATA独立禁用。实际钱包和秘密仅由既有应用内部加载；代理不参与，未验收 Shred。

| 参数 | 本轮实际值 |
| --- | --- |
| 信号／接入／业务／调度 | yellowstone／yellowstone／material-event／material-event |
| Burst／间隔／启动年龄 | 5000ms／最多250次，20ms间隔；activation1000ms |
| 有效时长／总广播上限 | 1200秒／30000笔 |
| 执行／金额 | best-direction／dynamic 5000000–250000000 lamports |
| CU／优先费／配置tip | 350000／300 micro-lamports每CU／5000 lamports |
| Sender | Helius SWQoS-only，官方AMS HTTP，明确允许 regional HTTP |
| 池预热 | 严格本地，64作用域／1024账户／67108864字节 |
| 钱包／ATA管理 | 预热开启；目录80；允许创建与受保护关闭；闲置300秒 |
| ATA及资金预算 | 本轮新建尝试100；租金0.2SOL；滚动24h新建100；累计维护费0.2SOL |
| 收集 | 本轮数据库＋精确广播清单＋Release Monitor；最多300秒 |

Signer：`DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`。持久 checkpoint、ATA缓存和资金历史沿用仓库外 state；未清空累计或24小时预算。策略指纹与上轮一致，未输出策略数值。

启动前、手动Executor启动前和结束后六个部署头一致：Executor451514604、Pump471854493、Fee471854409、DLMM423977638、SPL Token419472000、Token2022 460497271。结束查询context472484432。新鲜只读查询取得的Executor482720字节代码前缀匹配锁定SHA256 `60b39efeb2ca5398c17e742005272a404bd9e53fcafc30fe2cbf5e31c062337c`，剩余容量全零。Pump/Fee的62项固定状态对照是11月21日历史证据，本轮未重跑；部署头核验不是完整代码/ABI证明、历史银行重放或持续升级监视。

## 事件与结果

| 指标 | 结果 |
| --- | ---: |
| Material Event／Trigger／Burst／参与Token | 414／33／5／3 |
| 来源 | 5个均为Yellowstone executed正常路径，不是Shred回退 |
| 广播／唯一签名／ACK | 924／924／924 |
| 成功／回滚／过期／未知 | 1／923／0／0 |
| NoProfitableDirection／QuoteIncomplete／其他错误 | 889／34／0 |
| 终态／明细／财务／区块index | 全部完整，各缺失0 |
| CU | 均值63691；P50 63318；P95 64483；最小58233；最大241346 |
| Sender ACK延迟 | P50/P95均0ms，最大3ms；整数毫秒0不等于物理零延迟 |
| Executor／tee／导出／完整性退出码 | 全部0 |

33个Trigger中5个启动Burst，23个因 `wallet-prewarm-not-ready` 跳过。另5个在相同目标已Active时被记录，不重启或延长Burst；原生日志合计3次上下文刷新、2次same-target忽略。最后两个同毫秒记录不能逐一强行对应到不同Trigger。Monitor无生命周期事件的情况由原生日志补充核对，详见trigger-outcomes和non-activating-trigger-log-evidence。

Searcher另记录328次target-not-in-universe路由拒绝、44次prewarm-current-event-skipped、6次所有DLMM候选报价窗口为空、2次所有候选储备为空的本地拒绝。这些是不同阶段记录，不应简单相加成唯一交易漏斗。

| Burst | 广播 | 成功／回滚 | 启动至结束记录跨度 | tick跳过 |
| --- | ---: | --- | ---: | ---: |
| 1 | 220 | 0／220 | 4713ms | 0 |
| 2 | 221 | 0／221 | 4718ms | 0 |
| 3 | 35 | 0／35 | 4784ms | 202 |
| 4 | 217 | 0／217 | 4634ms | 0 |
| 5 | 231 | 1／230 | 4935ms | 0 |

五个Burst均按原规则timeout结束。配置5000ms是上限，检测至启动的时间不补足。202个tick全部位于Burst3，原生日志确认为等待执行上下文刷新；发送容量和blockhash跳过0。Monitor该类tick原因字段未提供明确值，不能将null视为0，以上归因依靠日志。50TPS是配置节奏，不代表实际持续吞吐。

## 费用及成功样本

| 套利交易资金项 | lamports | SOL |
| --- | ---: | ---: |
| 毛WSOL变化 | 31717 | 0.000031717 |
| 全部交易手续费 | 4717020 | 0.004717020 |
| 实际支付Sender tip | 5000 | 0.000005000 |
| 扣上述全部费用后净额 | -4690303 | -0.004690303 |

这只是套利交易净额，整轮为亏损。配置tip并非每笔实际支付tip：回滚交易的tip转账亦回滚。账户维护实际费用、租金支付及回收均为Unknown，未填零或混入套利手续费，不能把上述净额称为包含全部账户维护费用的资金总变化。

唯一成功交易位于 **Burst5第189笔广播**（该Burst原生manifest按sequence排序，1起）：
- 签名：`3HwUUZj65DzAkwGGZGwSG2fppHco794KzvazN3fbuBPkueN3GowvTgwPLTqm6gSXdJ1PFzPtpwgGQjeMKo2iyquD`。
- slot/index：**472484050/198**（index从0开始）；CU **241346**。
- 毛31717、交易手续费5105、实际tip5000，单笔净 **21612lamports = 0.000021612SOL**。成功样本来自Monitor完整链上明细，不是本地历史银行回放。
- 仅记录本仓库本轮结果，未修改同级Executor里程碑。

## 触发交易与Burst首笔

通过现有MONITOR_RPC_URL只读getBlock/signatures补查10个不同slot，10条全部匹配；index从0开始。首笔均回滚，成功的是Burst5后续第189笔。

| Burst | 角色 | 完整签名 | slot | index |
| --- | --- | --- | ---: | ---: |
| 1 | 触发交易 | `5SkfjYWDk3efjsKHXmhCLwQUyG3Dsq9jnWFSqhscq2pHjQQsWqH549pgfYkBFsD3QYUaxWCYDJP7sMQYTfYHGwKa` | 472479684 | 1 |
| 1 | 首笔交易 | `3bEVos7XyuVVqNadxwv8NSuUA1k12BiFGjxBTBTzL7WSWQjyD5dz7GfMLX3BGkVpPE4r7Fb8W1dQ4cbDQqAULcrz` | 472479686 | 208 |
| 2 | 触发交易 | `2ADGcMTP8tRvh8MecZZPwXHDzzQXzQmhRQFhro57ywYevbsF9YkvFWUaugMYr4uV4SE3HLLiFGrktjPMVtgTB46g` | 472479855 | 139 |
| 2 | 首笔交易 | `2Ai4arR949hADLuQ6Bpnkb5YvoGPBXyiYnwxUEzeau2mLegnaiiEPCF4ZTgNvcPyGgQjs7xP5xyGFRywmmwdWPZp` | 472479857 | 207 |
| 3 | 触发交易 | `2nWvPemBTxXsaySsJAxKAoCuyVxNrZEHNunYWAc3mDaVed9pEQNaw4euWc6iow68hgexhdh19vAFZ4hMri1oZ9Up` | 472482221 | 189 |
| 3 | 首笔交易 | `425hqsKAFBBpYqKWvRxu6j4MLW7LjJJjmjBEbTK2UcMkUpvbuzsctrGd27ow6rxpEDvdDdiWLBLp7k1S6bswkJdk` | 472482222 | 215 |
| 4 | 触发交易 | `wJRG4riRLuzaniDFka2Qf5En7o15PvCkhc69QVj4ybaRsVkx6MCiuYvGLvtdE6DWEC4quLTy8QkvGMwDGcVwTxU` | 472483908 | 11 |
| 4 | 首笔交易 | `2kcuTYcTX47Tc8mRwUWvUXjfpTyKct2DYkLF4CGv4r3TuC8adEDNKKPLAdG9ivhqFzS1TPCQf5rS8dwPRDeBAVJK` | 472483910 | 96 |
| 5 | 触发交易 | `pasgjUkXhdLgN6QiunzPom22JEdBAyQcMbxjk121185HMDoikWPenbd3T6cm5su2SByxrxZFNvQwBMQyBD2f6BM` | 472484030 | 160 |
| 5 | 首笔交易 | `3BSPE1EmsaSSQYZwwoBnuXWwoSdyKCFHUkS7vQyx23FE4w4ikw1fkmnCGNV3uUbQayEps5BkiWyh4E2rzfAQ3KhG` | 472484031 | 112 |

| Burst | 本地检测 | Trigger发布 | Trigger接收 | Burst启动 | 首笔提交 | ACK | 检测→提交 | 提交→ACK | slot差 |
| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: |
| 1 | 16:49:14.447 | 16:49:14.734 | 16:49:14.734 | 16:49:14.735 | 16:49:14.735 | 16:49:14.735 | 288ms | 0ms | +2 |
| 2 | 16:49:51.649 | 16:49:51.933 | 16:49:51.933 | 16:49:51.933 | 16:49:51.934 | 16:49:51.934 | 285ms | 0ms | +2 |
| 3 | 16:58:20.860 | 16:58:21.078 | 16:58:21.078 | 16:58:21.078 | 16:58:21.079 | 16:58:21.079 | 219ms | 0ms | +1 |
| 4 | 17:04:25.510 | 17:04:25.877 | 17:04:25.877 | 17:04:25.877 | 17:04:25.877 | 17:04:25.878 | 367ms | 1ms | +2 |
| 5 | 17:04:51.965 | 17:04:52.030 | 17:04:52.031 | 17:04:52.031 | 17:04:52.031 | 17:04:52.032 | 66ms | 1ms | +1 |

以上是本机阶段事件时间，不是原始交易执行开始、原始网络包到达或链上精确毫秒时间。ACK代表Sender受理，不代表落链。相同毫秒记录不证明物理零耗时；slot差不能直接换算成精确毫秒。事件检测至发布287/284/218/367/65ms，当前证据不细分所有内部操作，不能直接将总时长归因RPC。

## 预热、恢复与资源

- 有效窗口5秒采样240/240源就绪，池READY40–60。有效窗口日志未见主流/预热流断开、源失效、HTTP429、压缩/帧错误或panic；准备期那次主流重连已单独记录。采样及日志不等于零丢包证明。
- 预热周期诊断采样增量：local_hits422/local_misses45/事件RPC回退0；后台baseline读取838，失败180均为最低slot未满足，rate-limit0。周期计数时间边界不同于有效窗口，不能宣称这些就是精确窗口RPC总量；本地命中数也不是Trigger数。
- 钱包窗口内40个诊断样本，READY55–57，零样本0。不是全市场或每个Trigger对应目标都READY的证明。23次钱包拒绝与全局非零READY并不矛盾。
- 最后周期诊断：目录80、required37、READY55、rpc_query_admissions1209、rpc_errors0、confirmed creations0/closures0，40个窗口内周期样本的control_pending均为true，不证明采样间每一瞬间状态。未读取钱包文件、管理状态或维护收据。0个确认不是“未发生任何维护提交/花费”的证明；保留或支付混合计数2765000lamports不是实际费用。创建/回收链路本轮未完成正向验收，pending根因待单独分析。

| 进程 | 峰值RSS MiB | 平均CPU（单核100%） |
| --- | ---: | ---: |
| monitor | 17.81 | 2.03% |
| searcher | 327.59 | 8.80% |
| executor-client | 16.88 | 0.41% |

## 收尾与证据

本轮target/release/sol-arb-monitor smoke-report明确使用本轮MONITOR_DATABASE_PATH及smoke-report.broadcasts.json，300秒收集上限内立即补齐。Executor/tee/导出/完整性退出码全部0；SQLite integrity_check=ok，三个生产者内部sequence缺口0，源码及三个Release哈希未变。17:06:17.112142本轮进程逆序停止；17:06:59宿主机/proc再次核实Monitor/Searcher/Executor/观察器均已退出，未停止其他服务。所有运行文件保留在：

`/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a`

| 证据 | 绝对路径 |
| --- | --- |
| monitor.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/monitor.log` |
| searcher.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/searcher.log` |
| executor.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/executor.log` |
| monitor.sqlite3 | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/monitor.sqlite3` |
| smoke-report.broadcasts.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/smoke-report.broadcasts.json` |
| smoke-report.monitor.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/smoke-report.monitor.json` |
| final-analysis.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/final-analysis.json` |
| latency-report.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/latency-report.json` |
| burst-pair-indexes.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/burst-pair-indexes.json` |
| success-samples.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/success-samples.json` |
| wallet-readiness-timeline.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/wallet-readiness-timeline.json` |
| operational-analysis.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/operational-analysis.json` |
| trigger-outcomes.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/trigger-outcomes.json` |
| non-activating-trigger-log-evidence.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/non-activating-trigger-log-evidence.json` |
| process-final-check.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/process-final-check.json` |
| deployment-after.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/deployment-after.json` |

套利广播没有待补的终态、明细、财务或区块index。仍待解决/验收：钱包维护pending与创建/回收正向链路、23个事件的钱包证明缺失、QuoteIncomplete之后的上下文等待、维护真实资金收据核算、部分检测→发布阶段的内部耗时。没有关闭保护、擅自修复策略或增加新交易来通过本轮。

只读复查已持久化的精确套利报告（不会加载钱包、补发交易或自动补齐维护收据）：

```bash
cd /root/mev/sol-arb-searcher
MONITOR_DATABASE_PATH=/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/monitor.sqlite3 \
  target/release/sol-arb-monitor smoke-report \
  --manifest /root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/smoke-report.broadcasts.json \
  --output /root/mev/arb-runtime/runs/ys-wallet-live-20m-20261122T083838Z-93cd5a/smoke-report.readonly-recheck.json \
  --wait-ms 0
```
