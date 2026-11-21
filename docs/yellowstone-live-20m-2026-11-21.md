# Yellowstone 主网 20 分钟 Smoke — 2026-11-21

本轮由用户手动启动真实 Executor，现已按时完成并停止本轮三个进程。所有时间默认北京时间（Asia/Shanghai）。本记录是运行证据，不是安全审计或未来盈利保证。

## 运行边界与构建

- 初始 main/工作区干净，基线 `b365f356484b0f9d69775688576cd3a96bc58560`；本轮仅新增结果文档，未修改业务源码、依赖、版本锁、真实配置或 Program，未安装软件、运行 deploy.sh/systemd 或 commit/push。
- 实际项目 Rust/Cargo **1.89.0**；三个 Release 使用 `cargo build --release --locked --offline -p sol-arb-monitor -p sol-arb-searcher -p sol-arb-executor-client` 重建通过。Executor binary 13 项测试、fmt 和本轮 Bash/Python 语法检查通过。生产源码未变，本轮未重跑完整 workspace 或严格 Clippy；外部 Surfpool 未运行。
- 原生钱包就绪后有效窗口 **18:02:35.952007–18:22:35.952007，1200 秒**；启动约24秒不计入。原生结束原因 `duration-limit`，没有自动延长或重跑。
- Monitor→Searcher 启动，同步/新鲜度/健康非零池 READY 稳定76.3秒后交给用户手动启动 Executor；准备阶段独立关闭真实发送和账户操作。纯 Yellowstone 不需要或启动 LocalShred 代理。

| 参数 | 本轮实际覆盖 |
| --- | --- |
| 信号／接入／业务／调度 | yellowstone／yellowstone／material-event／material-event |
| Burst／发送间隔 | 5000ms／最多250次；20ms间隔 |
| 启动事件最大年龄／总广播上限 | 1000ms／30000 |
| 模式／输入范围 | best-direction／dynamic，5000000–250000000 lamports |
| CU／优先费／tip | 350000／300 micro-lamports每CU／5000 lamports |
| 广播 | Helius SWQoS-only，官方AMS HTTP，明确允许 regional HTTP |
| 池预热 | 严格本地视图；64作用域／1024账户／67108864字节；事件后缺状态跳过 |
| 钱包预热／ATA | 开启；创建和受保护关闭开启；目录80；最小闲置300秒 |
| 新建ATA尝试／资金预算 | 本轮最多100；租金上限0.2SOL；滚动24h新建100；累计维护费上限0.2SOL |
| 结果收集 | 精确广播清单，Release Monitor，本轮DB，最多300秒 |

Signer：`DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2`。持久 checkpoint 与账户管理历史沿用仓库外 state 目录；新 run epoch 仅重置本轮计数，未清空滚动24h或累计资金账。与上轮策略指纹相同，未输出私有策略数值。

## 启动前依赖部署变化

部署检查先发现 Pump **469811067→471854493**，随后发现 Fee **456132171→471854409**，均未直接忽略。通过原生 MONITOR_RPC_URL 内部加载配置只读采集完整公开镜像；不读取钱包。当前代码容量 SHA256：

- Pump：`c75b6c042e6111965915ebafaba02fd4b241ff508326f6d7c83873910bba1722`。
- Fee：`303fd7a4540bcd42e9ce715cb7ee5bcde9a1dae27605955d6a45228ed9503e73`。

复用已安装独立 LiteSVM，**同时**替换这两个新镜像，其余已保存账户/输入/程序保持固定：48个Legacy买入控制（32成功/16预期失败）、6个Axiom买入控制（全成功）、8个卖出控制（6个产生相同Pump事件后仍在下游失败，2个在目标前拒绝）。总计62项，38整笔成功/24预期整笔失败，所测结果、事件字节及成功返回账户与旧组合一致。卖出组件一致不能冒充整条路由成功；这些是非原子混合、反事实固定状态测试，不是当前原子快照、历史重放或所有池型/ABI证明。Pump-only先行54项对照不替代上述双镜像62项结果。

当前链上 Executor 的482720字节前缀匹配锁定 SHA256 `60b39efeb2ca5398c17e742005272a404bd9e53fcafc30fe2cbf5e31c062337c`，剩余容量全零，部署slot451514604；这不是源码可复现构建证明。只在本轮仓库外运行检查中固定已复核部署头，仓库协议锁与历史fixture未变。六个依赖/Executor部署头在启动前、手动发送前、结束后检查一致；结束context472103894。没有持续升级监视，也没有将结束时头检查说成再次完整镜像核验。

## 事件、广播和结果

| 指标 | 结果 |
| --- | ---: |
| Material Event／Trigger／Burst／Burst参与Token | 257／10／3／3 |
| 来源 | 三个Burst均为Yellowstone executed正常路径；非Shred回退 |
| 广播／唯一签名／ACK | 470／470／470 |
| 成功／回滚／过期／未知 | 1／469／0／0 |
| NoProfitableDirection／QuoteIncomplete／其他链上错误 | 443／26／0 |
| 终态／明细／财务／区块index | 全部完整；各缺失0 |
| CU | 平均69040；P50 65271；P95 153521；最小61549；最大332567 |
| Sender ACK延迟 | P50/P95均0ms，最大1ms；整数毫秒分辨率，0不代表物理零延迟 |
| Executor／tee／导出／完整性退出码 | 全部0 |

10个Trigger的去向：3个启动Burst，5个因wallet-prewarm-not-ready跳过，2个在首个Active Burst内刷新同Token上下文、不重启或延长Burst。后两项在18:06:04.021接收，18:06:04.022有两条原生same-target-context-refreshed日志，详见trigger-outcomes.json及non-activating-trigger-log-evidence.json。257个Material Event内另有223个target-not-in-universe路由拒绝、24个Searcher prewarm-current-event-skipped。不同阶段计数不能视为唯一交易数或简单相加漏斗。

| Burst | 广播 | 结果 | 结束 | 启动至结束记录跨度 |
| --- | ---: | --- | --- | ---: |
| 1 | 214 | 1成功／213无盈利回滚 | timeout | 4565ms |
| 2 | 230 | 230无盈利回滚 | timeout | 4897ms |
| 3 | 26 | 26报价不完整回滚 | timeout | 4887ms |

5000ms是配置上限；保留原事件有效期/截止规则，检测到启动之间的时间不会重新补足。50TPS是配置节奏，不是实际持续吞吐。本轮另有217个tick等待执行上下文刷新而跳过，全部位于Burst3；发送容量/blockhash跳过日志均0。Monitor这些tick的原因字段为null，以上归因来自相应原生日志交叉核对，不把null直接当0。

## 费用与成功样本

| 套利交易资金项 | lamports | SOL |
| --- | ---: | ---: |
| 毛WSOL变化 | 2411939 | 0.002411939 |
| 全部470笔交易手续费 | 2399350 | 0.002399350 |
| 实际支付Sender tip | 5000 | 0.000005000 |
| 扣上述全部费用后净额 | **7589** | **0.000007589** |

这里仅为套利交易净额。ATA维护真实支付手续费、租金支付/回收尚未逐笔链上核账，均为Unknown，不填零，也不并入套利手续费；所以不能据此判断整轮含账户管理费用后的总盈亏。原生日志最后一期累计29创建/31关闭，属于周期性诊断计数，不能替代每笔收据；maintenance_reserved_or_paid_lamports=2750000是保留或支付的混合计数，不能作为实际支付费用。

成功交易是Burst1第 **62** 笔广播（按精确manifest的该Burst sequence排序），不是首笔：

- 签名：`5pqaVzMkauCK7PMpJtqL7KcBGPESb2tGq7VcPdPFS51gTwx3PBN7JFCMbmzZgfqh1o6bpJFFUR4414v9UXX3JDkD`。
- slot/index：**472099275/263**，index从0开始；CU332567。
- 毛2411939、手续费5105、实际tip5000、单笔净2401834lamports=0.002401834SOL；其余回滚交易手续费仍需从整轮收益扣除。
- 按用户后续明确要求，成功执行事实已补入[同级Executor里程碑](../../sol-arb-executor/docs/mainnet-milestones.md)及其既有JSON回归样本；触发/价差归因细节保留本报告。13样本算术、9动态事件辅助离线检查通过；Node/npm及依赖缺失，原TypeScript套件未运行。未提交或推送。

## 成功交易的直接价差来源复核

用户指定比较两笔后续买入，使用原生 MONITOR_RPC_URL 只读采集3笔finalized交易和1个完整finalized区块（281笔），共4次RPC；未启动任何生产进程、读取钱包、签名或发送交易。

证据支持：**两笔连续买入共同推高同一个Pump池，后执行的5nQa交易是本次实际0.25SOL路线从亏转盈的最后一推；d1z交易是前置累积冲击。** 这不证明删除任意一笔后的全银行/动态金额搜索完整反事实，也不能将后者视为独立且唯一来源。它们均不是最早启动Burst的5Mjs触发交易。

| 执行顺序（均slot472099275） | 签名 | 操作及实际用户WSOL支出 |
| --- | --- | --- |
| index260 | `d1zGPJ2pBjHkqeRfzL6t4Erna7Bs8KNTMCcJYRYkBKRkkfCvnJK5D7ttry2b8b4ihPjUDixFBHt1p8KNsHRc7ra` | Pump买入335028.361437 Token，支出5.080971560SOL |
| index261 | `5nQaEu9AiiBdWJmT64BGM62gRNqnQcbqpTNoDfxmVgsFAdyYESoyQrVSvYAHwKJwm3U1qLYQhw7iQYc6F7kwHP8Q` | 同Pump池买入271959.638962 Token，支出4.176500028SOL |
| index263 | `5pqaVzMkauCK7PMpJtqL7KcBGPESb2tGq7VcPdPFS51gTwx3PBN7JFCMbmzZgfqh1o6bpJFFUR4414v9UXX3JDkD` | Meteora用0.25SOL买入16642.895398 Token，Pump卖出收到0.252411939SOL |

Pump池`DjbLtX1HRGZZrJgJ7CwTX6SN3D7tBLiytkGwomBUwTVB`，Meteora池`FUzBjcJKSVw3RShNGHEqWPoiwyRhnPCsxLWccMKjByd6`。前笔Pump两储备账户post与后笔pre精确一致，后笔post又与套利pre精确一致；index262没有涉及这两个池或四个储备账户。两次买入都没有调用或变更该Meteora池；同slot时钟不变。

离线复用现有Rust协议事件解码、固定IDL字段及`impact_math::pump_sell_base_in`，固定**实际已成交的Meteora买入腿**（0.25SOL→16642.895398Token），只替换卖出腿的Pump储备/虚拟储备，使用实际成功卖出的20/5/65bps费率；买入腿包含Meteora费用，卖出结果包含Pump费用。反事实未重新搜索金额或构建完整历史bank：

| Pump状态 | 预计卖回SOL | 减去0.25SOL成本，尚未扣交易手续费/tip |
| --- | ---: | ---: |
| 两笔前 | 0.245921808 | −0.004078192 |
| d1z后、5nQa前 | 0.249472675 | **−0.000527325** |
| 5nQa后 | **0.252411939** | **+0.002411939** |

最后一行与实际Pump输出精确相等；再扣5105lamports交易手续费、5000lamports实际tip，单笔净2401834lamports。d1z之后即使按实际成功卖出的费率仍亏；5nQa把这条已成交路线推过了边界。最早阶段实际买入事件creator费率70bps，之后为65bps；表中统一65bps是条件性固定费率隔离复核，不能冒充重新执行每个历史状态的动态费率/金额搜索。此前还有其他池交易，本结论只回答指定两笔在该局部状态区间内的作用。尤其不能根据固定0.25SOL买入腿亏损，就断言d1z之后所有较小金额或另一方向也无法套利；完整动态金额搜索的历史账户重放尚未完成。

用`(实际quote储备+虚拟quote储备)/base储备`作现货价格对比，两次相邻变化约+1.44416%、+1.17840%，累积约+2.63958%；不是K线涨幅、成交均价或跨池实际套利收益率。完整输入、生产Rust复核程序及结果保存在本轮`success-impact-attribution/`：`successful-arbitrage.json`、`candidate-a.json`、`candidate-b.json`、`block-472099275.json`、`decoded-events.json`、`fixed-leg-counterfactuals.json`、`attribution-summary.json`。事件原始包可能同时包含Swap/Swap2两种Meteora事件形状，不据此重复计作两个买入腿；实际金额以同一成功交易账户变化交叉核验。

## 三组触发与首笔交易

slot是Solana区块槽编号，index为confirmed getBlock/signatures核验的0起索引。三个首笔均回滚。

| Burst | 角色 | 完整签名 | slot | index |
| --- | --- | --- | ---: | ---: |
| 1 | 触发交易 | `5MjsQHMPtScfR2LG3aZ1U38y6qJ9fpsyiUmJRHcJtrVCDD3iCbdru9sK6VUwABEgcn83pPvF4sDnP79Nj9CHJqpL` | 472099267 | 6 |
| 1 | Burst首笔 | `5CSXJVFAPYm8sozxNcrTDGCXghF3EVv5BK6cxbj76NzbyrFKjKpcEn2HtYR3CfXHz6iRx71GytfhFyNcayYYPtt9` | 472099269 | 194 |
| 2 | 触发交易 | `3yJ6Qg5ZMDiGEN6rabzHy5MctAGZUxmpULpaUY49kwfhJ4tnS9V7CvD78W8UvExfBx8oeCqJqE2XGDrD4KbDfqwY` | 472103489 | 163 |
| 2 | Burst首笔 | `TMUur2nXjm7wAcGPvjjp8k31qPAgYxk5c8cX3QM7jH8GPvD9aQ9JYpE9QjXd8FQxRv7WFFbAzjGA5dLzsfcrPZY` | 472103491 | 35 |
| 3 | 触发交易 | `3qRVYw1FwNyKzoY1EkUZQDKPNxs6ik8RDTaJqTC7ZCjB9D7Yug1tfoPDBRokRgGNPDn5HSDZi5WREVsi9ci7xGMC` | 472103582 | 59 |
| 3 | Burst首笔 | `2DQbKGS7R8PzZ2Jb319exVTFF1YRvUv7PNyFDvX8VYwBBFzXGLjdoDwmLsCaLAPDHoYQRCyQPrVrfN12nfjWM5nR` | 472103583 | 77 |

| Burst | 本地事件检测 | Trigger发布/接收、Burst启动、首笔提交（同ms记录） | Sender ACK | 检测→提交 | 提交→ACK | slot差 |
| --- | --- | --- | --- | ---: | ---: | ---: |
| 1 | 18:06:01.825 | 18:06:02.261 | 18:06:02.262 | 436ms | 1ms | +2 |
| 2 | 18:21:11.605 | 18:21:11.710 | 18:21:11.711 | 105ms | 1ms | +2 |
| 3 | 18:21:32.375 | 18:21:32.489 | 18:21:32.490 | 114ms | 1ms | +1 |

这些是本机阶段事件记录时间，不是原始交易开始执行时间，也不是原始网络报文到达时间。相同毫秒不证明物理零耗时；ACK表示Sender受理，不代表上链。精确链上毫秒执行时间和真实网络接收提前量Unknown，slot差不能直接换算成精确毫秒。Burst1的436ms位于事件检测→发布一段；本轮没有进一步定位其内部细分原因，不能凭总时长断言是RPC查询。

## 就绪、恢复和资源

- 源状态5秒采样239/240就绪；有1次主流断线：18:18:18.150718，18.152921源失效、18.152951预热epoch失效，18:18:19.109596重新Synced、19.109601源ready，恢复约0.958883秒。没有把就绪采样说成全程无断线。
- 池READY采样51–63；事件RPCfallback增量0。后台预热诊断采样增量486次baseline读取、117次最低slot未满足、0rate-limit；这些周期计数边界不同于精确事件窗口，不宣称逐笔RPC总量。
- 钱包诊断37个窗口内样本，READY范围0–74，15个零样本。两组零样本如下；只证明采样值，不证明样本间持续为零：

| 首个零样本 | 最后零样本 | 零样本数 | 后续首个非零样本 |
| --- | --- | ---: | --- |
| 18:07:58.319 | 18:13:54.710 | 12 | 18:14:30.776 |
| 18:15:02.825 | 18:16:14.885 | 3 | 18:16:44.891 |

- 5个客户端Trigger因为钱包证明未就绪跳过，37个诊断样本不足以把全部跳过归因到某个全局零区间或某一账户管理动作。钱包READY连续性仍是待解决事项；本轮未改变保护或擅自修改维护参数。
- 有效窗口未观察到HTTP429、压缩/帧格式错误或panic；日志计数不是网络零丢包证明。纯Yellowstone未验收任何Entry wire、预测或提前量。

| 进程 | 峰值RSS MiB | 平均CPU（单核100%口径） |
| --- | ---: | ---: |
| monitor | 15.30 | 1.57% |
| searcher | 374.92 | 8.48% |
| executor-client | 16.50 | 0.32% |

## 收尾、证据与未完成项

精确manifest由`target/release/sol-arb-monitor smoke-report`导出，明确使用本轮MONITOR_DATABASE_PATH，清单、output均在本轮目录。complete/terminal_states_complete/financial_totals_complete均true，unresolved/details/index/financial缺失均0。SQLite integrity_check=ok，生产者内部sequence缺口0；源码/Release哈希检查无变化。18:22:39.278881依逆序停止本轮进程，宿主机/proc再次核对三个PID均已退出；没有停止其他服务或启动代理。

运行目录（所有本轮文件均保留，未放Git）：

`/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76`

| 证据 | 绝对路径 |
| --- | --- |
| monitor.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/monitor.log` |
| searcher.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/searcher.log` |
| executor.log | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/executor.log` |
| monitor.sqlite3 | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/monitor.sqlite3` |
| smoke-report.broadcasts.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/smoke-report.broadcasts.json` |
| smoke-report.monitor.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/smoke-report.monitor.json` |
| final-analysis.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/final-analysis.json` |
| latency-report.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/latency-report.json` |
| burst-pair-indexes.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/burst-pair-indexes.json` |
| success-samples.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/success-samples.json` |
| wallet-readiness-timeline.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/wallet-readiness-timeline.json` |
| source-recovery-timeline.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/source-recovery-timeline.json` |
| operational-analysis.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/operational-analysis.json` |
| trigger-outcomes.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/trigger-outcomes.json` |
| non-activating-trigger-log-evidence.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/non-activating-trigger-log-evidence.json` |
| process-final-check.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/process-final-check.json` |
| pump-deployment-review/pump-and-fee/comparison.json | `/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/pump-deployment-review/pump-and-fee/comparison.json` |

套利广播清单没有待补链上记录。未完成项：钱包READY连续性、报价失败后的执行上下文等待、ATA维护实际资金收据核算、Burst1发布前436ms的内部细分归因；这些均未在本轮宣称修复。没有新一轮发送、账户操作或程序升级的追加授权。若只读复查已持久化套利结果，可执行以下命令，不会启动交易或账户操作：

```bash
cd /root/mev/sol-arb-searcher
MONITOR_DATABASE_PATH=/root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/monitor.sqlite3 \
  target/release/sol-arb-monitor smoke-report \
  --manifest /root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/smoke-report.broadcasts.json \
  --output /root/mev/arb-runtime/runs/ys-wallet-live-20m-20261121T094829Z-135c76/smoke-report.readonly-recheck.json \
  --wait-ms 0
```

该命令已实际执行并复核：470笔、成功/回滚/费用/净额等关键字段与原报表一致，退出0。它读取SQLite与公开签名清单，不会自行补齐ATA维护收据；本轮已完整的套利记录无需重新启动生产进程。
