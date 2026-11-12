# Typed Entry 大单模式：受限实盘 Smoke（2026-11-12）

当前阶段：**600秒实盘、精确清单结果收集及本轮进程收尾已完成。**
正式窗口北京时间 **17:46:30.705–17:56:30.705**，冷启动不计入其中。
取得1个直接Legacy的Entry金额触发实盘闭环；该Burst52笔均QuoteIncomplete回滚。
唯一盈利交易来自Yellowstone执行后回退，不能当成Entry金额触发盈利的证据。

代码提交 `5ca20bde62795dfadb2f229da414a01ef29921b4`，开始时工作区干净。
本轮独立目录：
`/root/mev/arb-runtime/runs/shred-amount-live-10m-20261112T094037Z-aae0ce`。
所有运行数据保存在仓库外，不复用上一轮数据库或报告；持久 checkpoint、钱包
账户管理日志保持原路径，不删除、不重置账户、滚动预算或未知操作的保护证据。

## 授权与边界

用户在本轮参数摘要后明确回复“已确认”，授权受限主网真实发送及目标 ATA 创建。
真实 Executor 仍由用户手动执行本轮 `run-executor.sh`，代理继续由用户管理。
程序内部加载既有私密配置；运维检查未读取、source或输出实际 `.env` 或签名钱包。
未执行 deploy.sh、systemd 部署、软件安装、Program/ALT 变更。

| 项目 | 本轮设置 |
|---|---|
| 信号/账户权威 | shred-early；Yellowstone 保持账户/恢复/执行权威 |
| Entry 门槛 | 名义5 SOL；受支持范围及合格本地先前账户视图 |
| 执行后回退 | 保留 Yellowstone 原波动路径；同事件可靠低于金额门槛的拒绝规则保留 |
| 有效交易窗口/广播上限 | 600秒或30000次广播，先达到者停止 |
| 单 Burst | 10秒/最多500次；间隔20ms，不等于实际达到50TPS |
| 发送/方向/金额 | helius-swqos；best-direction；dynamic0.005–0.25WSOL |
| CU/优先费/tip | 350000；300micro-lamports/CU；5000lamports |
| signer 公钥 | DNoB3hqJKTqL9axA1bZyD1yp9ngceJxnPsnoVocyboi2 |
| 本轮新建目标 ATA | 最多30个，不计已有账户；不是保证创建30个 |
| 钱包管理预算 | 租金总上限0.2SOL；滚动24h最多100个；维护手续费上限0.2SOL |
| 自动关闭 | 独立关闭 |
| READY 保护 | Searcher 严格本地预热、Executor 钱包证据、源新鲜度、blockhash、事件寿命全部保留 |

该授权是探索性实盘：上轮4次实际模拟均 QuoteIncomplete，尚无完整报价通过证据；
真实 v1/路由大单激活样本缺失，intent 队列仍可能丢弃。保留错误反馈、上下文暂停/
停止和 Unknown，不降低门槛、扩大 Program Bin 窗口或延长交易时间来制造样本。

## 已执行的准备检查

- 实际 Rust/Cargo1.89.0，项目工具链选择正确；三个 Release 均重新使用
  `cargo build --release --locked --offline` 构建，SHA与已验收禁发产物一致。
- 本轮原生配置 helper 只调用当前 Searcher/Executor 配置解析，不读取签名钱包、
  不运行准备线程、不连接 RPC、不发送；已核对参数及独立账户权限预算。
- Bash 语法及隔离替身测试通过：正常退出、Executor 失败、报告失败、两者失败；
  保留实时 tee 输出和真实退出码，同轮重复启动明确拒绝。
- 仓库旧 zsh wrapper 离线测试因缺 zsh 未运行，不记为通过，也未自动安装。
- 现有代理固定提交/二进制、Entry访问限制、NTP已只读确认，无业务进程/端口冲突。
- Monitor→Searcher已顺序启动，数据库及私有Unix Socket就绪。
- 北京时间17:44:50就绪检查通过：Synced、source-ready、Entry/history-ready，
  24个作用域READY，连续稳定60.9秒；尚无Executor或账户操作。启动脚本会再次核验，
  已有就绪记录不能替代启动时检查。

构建与包装测试证据位于本轮 `verification/`；公开参数、配置校验、源文件/二进制
哈希分别位于 `run-config.json`、`native-config-preflight.log`、`verified-hashes.json`。
逐进程身份与资源样本位于 `started.json`、`resources.jsonl`、`observation-status.json`。

## 结束与统计安排

等待 Synced、source freshness 和完整账户预热健康稳定至少60秒后，才提供手动
启动命令；冷启动不计入600秒交易窗口。未出现合格事件也按原期限结束。
Executor退出后 Monitor最多继续300秒结果收集，使用 Release Monitor、明确本轮
数据库与 `smoke-report.broadcasts.json` 精确清单导出。最后按逆序停止本轮进程，
保留全部文件。代理不随本轮停止。

实际完成情况及逐笔样本见下文。所有未记录的时间仍保持Unknown，ACK不作为执行时刻。


## 实际结果与漏斗

| 指标 | 数量 |
|---|---:|
| 执行后Material Event |98|
| 达到金额门槛的Entry观察 |2|
| Trigger发布/接收 |3 / 3|
| Burst / 参与Token |3 / 3|
| 广播/唯一签名/ACK |982 / 982 / 982|
| 成功/回滚/过期/未知 |1 / 978 / 3 / 0|
| NoProfitableDirection / QuoteIncomplete |926 / 52|
| 其他已归类链上回滚 |0|
| 落链详情/财务/区块内index缺失 |0 / 0 / 0|
| Executor/tee/导出/完整性检查退出码 |0 / 0 / 0 / 0|

98个执行后事件与2个Entry金额事件形成100个路由决策：88次不在可执行交集，7次本地
状态未就绪而永久跳过当前事件，1次本地空报价窗口拒绝，1次本地空储备拒绝，最终3次
选路/发布/激活。另一个金额样本名义6.939213004SOL，被明确的本地空报价窗口检查
拒绝，没有等待RPC、没有发布Trigger，不是Feed丢失。

| Burst | 来源 | 广播 | 结果/结束原因 |
|---|---|---:|---|
|1|Entry金额；直接Legacy；local-token-output|52|52QuoteIncomplete；execution-context-failure|
|2|Yellowstone波动回退；原交易v1|466|1成功、462NoProfitableDirection、3过期；timeout|
|3|Yellowstone波动回退；原交易v1|464|464NoProfitableDirection；timeout|

后两个原交易官方解码成功，但当前Entry提取返回Unsupported；不能把这个粗粒度错误
认定成v1解码失败或某个具体路由ABI问题。本轮没有真实v1/已适配路由大单激活样本。
三个Burst的激活至结束分别5.568、9.939、9.930秒，第一组由报价反馈保护提前终止，
另两组保留原事件时效/deadline。整轮982/600≈1.637笔/秒；配置50TPS不等于持续达到50TPS。

## 费用、账户准备与完整性

| 财务项目 | lamports | SOL |
|---|---:|---:|
| 套利交易手续费 |4997795|0.004997795|
| 实际Sender tip |5000|0.000005000|
| 毛WSOL增量 |618565|0.000618565|
| 扣交易费及实际tip后的整轮净收益 |−4384230|**−0.004384230**|
| 本轮账户维护手续费（另计）|75000|0.000075000|
| 本轮ATA租金占用（另计，可退资金）|22707600|0.022707600|

确认创建15个目标ATA、关闭0个，未超过本轮30个与持久预算；没有删除旧目录或管理
证据。管理账本run_creations15，无pending操作。15份本轮create_new/fsync回执以
Executor运行期文件mtime归属并写入final-analysis.json，不将旧维护交易计入本轮。
持久账本fees_reserved_or_paid300000lamports是累计值，本轮维护实付只有75000。
再计维护费而不扣可退租金，整轮净额为−0.004459230SOL；租金不混入套利手续费。

979笔落链交易的详情、手续费/实际tip/WSOL财务及index均完整；3笔为已判定过期，
不伪造其slot/index/CU。terminal_states_complete、financial_totals_complete和complete
均true，missing_details/missing_indexes/missing_all_fee_metrics均0。使用的是最终
Monitor结果，不是Executor的monitor-pending占位值。DB quick_check为ok，各producer
内部序号缺口0；这不证明原始Entry无丢弃。

落链CU均值63798，P50/P95为61839/92564，范围60603–259527。ACK延迟P50/P95为
10/18ms，范围6–157ms。ACK仅表示Sender接收，不代表上链或执行成功。

唯一成功交易来自Burst2的第108次实际广播：
`2AMmyfH8EPGtmArdVoNjCkF71DKHfuskiRhcQKCS2nfAfv8Yk9j2BxucdmH6zrACtgbjCLiZock91HW1itbzCKjx`，slot468481350/index60，
CU259527、手续费5105、实际tip5000、
毛WSOL618565、单笔净收益608460lamports。
单笔盈利不等于整轮盈利，也不证明Entry金额触发获得利润。

## 原始目标与首笔交易样本

index均为**0起算**。窗口结束后通过应用内部MONITOR_RPC_URL做6个唯一slot的
getBlock/signatures查询及3次getTransaction，确认索引、版本与支持范围；没有事件后
补救、重签、发送或RPC地址输出。原始响应保存在本轮私有目录。

| Burst | 角色 | 签名 | slot | index |
|---|---|---|---:|---:|
|1|原始目标|`2YxkjjHC6osjMFjqtGikUJUbCDLJfdXPnfnvpvJywg28s3MxKpncd4P6hqXqeqiMdVdvwPCah3md3ZKrdT3ah9pj`|468480417|121|
|1|首笔广播|`2vSsWw5ctEE5kKV2Qi5qWgCDUPcWdEynPCEH3qSDhxao3j3WXwLgNDn3Nm49CxUZwp4KThrYRxL1G8gFpuKoPYex`|468480418|448|
|2|原始目标|`EcSyWKveQxLyTyrXRAqmYbCW1EUFqNU7Wudz6DTaXdT9sGv7k2tE7kPhumwBczPtBmX6V6KsNPmzbuGrnRG6YAi`|468481339|15|
|2|首笔广播|`4JWEBCSUGWGjrwytGxWMAgMHpo6NJA1W2PPivpyoDXsxeXCaMWFRYGmEdjySwoymUY8dzEr4gn3LLAemx1xGSog4`|468481340|258|
|3|原始目标|`5sPvPXFhMqDiR7e2GThmsivBbLcnGUSHR3qbCExKwQYMTKQwHZ6qg9kGpqhSZBz4fW5GUdKxxpkxuFvLH2ATpSas`|468481508|255|
|3|首笔广播|`2LbG4JZRNoh6BcsXWz8JR35CZUrVXhxzhsF5nw5c8imNt45Pxg8r4by6uYRBPi4WYFhFABGLPyD1KSNFagXvgmG8`|468481510|20|

| 本机事件记录间隔 | Burst1 | Burst2 | Burst3 |
|---|---:|---:|---:|
| 名义估值观察/执行后检测→发布 |1ms|63ms|69ms|
| 发布→接收 |1ms|同毫秒|1ms|
| 接收→Burst启动 |2ms|同毫秒|同毫秒|
| 启动→首笔提交 |同毫秒|1ms|同毫秒|
| 观察/检测→首笔提交 |4ms|64ms|70ms|
| 首笔提交→Sender ACK |17ms|13ms|11ms|
| 提交→Monitor首次终态观察 |945ms|973ms|1500ms|
| 首笔slot减原始目标slot |1|1|2|

这是本机事件发出/Monitor查询观察时间；同毫秒不代表物理零耗时，slot差不能直接换算
精确毫秒。Monitor首次终态观察含轮询与处理等待，不是链上执行时刻。链上毫秒执行
时间仍Unknown，本轮没有增加ACK后实时订阅。

Burst1名义5.339954156SOL，基线slot468480416/version1316、目标468480417、指令index6。
Entry接收领先Yellowstone **9.853ms**，估值完成仍领先 **9.269ms**，接收至估值0.584ms。
本机北京时间17:47:45.705估值观察、.706发布、.707接收、.709启动/提交、.726ACK；
Yellowstone对照记录在.714发出。证明这笔走了提前金额触发，不证明能同slot成交或盈利。

## Entry对照、预热与资源

正式窗口1129个正值名义观察均有严格先前slot/版本证明：692匹配成功执行、437关联
明确目标失败，已估值cohort未匹配0。2个达标均匹配成功执行，其中1个通过执行路由
检查。未解析/缺状态等其他cohort仍为Unknown，不包含在这个分母中。
692个对照的Entry接收领先P50/P95为10.975/27.296ms，估值完成领先10.187/25.995ms，
接收至估值0.783/1.719ms；保留负提前量，不称为全部提前。名义预算/价格mark不是
完整填充预测，逐笔金额差见nominal-correlations.json。

周期计数另列北京时间17:45:49.167–17:55:49.167，约600秒，**与正式交易窗口错位**：
24178batch/797864tx（Legacy242965、v0299296、v1255603），109925intent/106routed，
1156valued/1154below/2pass、750unknown-state、7估值验证拒绝（1state/6unsupported），
decode/budget/malformed拒绝0。predicted_material是旧impact语义，不拿它统计新金额激活。

正式窗口42次intent队列拒绝，未观察到raw-full、显式HTTP429、帧错误或断流。
diagnostictry-lockmiss42204次，逐签名诊断有损，不能宣称零丢包。
120/120源就绪采样，路由READY31–62；周期后台604baseline read、185最低slot未达到，
事件RPCfallback0。最低slot失败在后台修复，不是让当前事件等待RPC。
ALT后台605任务成功/0失败，独立ALT命中率未单独记录，保持Unknown。

钱包最后80READY/80catalog、40required，588查询准入、0RPC错误、0冷Trigger拒绝。
capacity_deferred12305是重试推迟次数，不是独立Token或RPC数。Searcher的7次冷事件
跳过不混作Executor钱包拒绝。223个tick等待更新执行上下文，显式日志与事件数一致；
事件reason为空，故用日志补充分类。source-not-fresh、sender-capacity、sender-cadence、
stale-blockhash跳过均未观察到。跳过tick不算广播，也没有延长Burst。

| 进程 | 峰值RSS MiB | 平均单核CPU |
|---|---:|---:|
|searcher|338.01|18.87%|
|executor-client|16.98|0.47%|
|monitor|18.43|2.73%|
|proxy|866.24|12.62%|

以上为120次采样，不是与旧版的控制变量比较；64MiB预热payload上限不等于Searcher
总RSS上限。未主动断流或重启，不能宣称所有故障恢复场景重验通过。

## 收尾、文件与剩余边界

17:56:34完成逆序停止，最终仅用户管理的代理仍在运行。数据完整后立即结束收集，
未耗尽300秒上限，无重启/窗口延长。源文件及Release哈希仍匹配。没有待补齐的本轮
套利终态/财务/index记录。仅更新文档，没有业务源码、依赖、Program变更或commit/push。

所有文件的绝对路径以前文同一个RUN_DIR为前缀：

- 日志：monitor.log、searcher.log、executor.log。
- 数据库：monitor.sqlite3（相关WAL/SHM文件保留）。
- 精确清单：smoke-report.broadcasts.json。
- 最终链上报告：smoke-report.monitor.json；smoke-report.json仅作发送/ACK摘要。
- 完整统计：final-analysis.json、amount-acceptance-analysis.json。
- 样本：target-index-supplement.json、activated-target-versions.json。
- 对照：nominal-observations.json、nominal-correlations.json、eligible-intents.json。
- 分段时间：final-analysis.json内bursts为新金额样本权威，兼容latency-report.json保留。
- 证据：stopped.json、verified-hashes.json、verification/、resources.jsonl。

剩余：金额触发样本完整报价/成交仍未通过，真实v1/路由大单激活仍缺；队列/诊断有损、
全部断流恢复、独立ALT命中率和精确毫秒执行时刻未补齐。不能仅凭QuoteIncomplete扩大
Bin窗口或改Program。需要复查时，用明确本轮数据库和精确清单的Release Monitor只读
重导出即可。再次实盘/账户花费需另行确认，当前授权随窗口结束。
