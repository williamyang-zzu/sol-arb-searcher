# Shred 大单意图：开发与禁发验收（2026-11-12）

实现范围见 ADR-094 和 [接口边界](shred-large-trade-intents.md)。本轮完成了
受支持范围的离线回归、真实 Shadow 和真实客户端禁发链路；**完整报价/成交验收
仍未通过**：实际4次模拟均返回 QuoteIncomplete。没有真实广播、ATA 创建/关闭或
Program 升级。不能把模拟返回、名义金额或历史盈利样本作为盈利保证。

## 代码与构建

基线 `c82ce49a9c037a4674cb80cc211b39d93160e271`，开始时工作区干净；测量完成时修改未提交。
随后用户已提交为 `5ca20bde62795dfadb2f229da414a01ef29921b4`；另行授权的
[受限实盘 Smoke](shred-amount-live-2026-11-12.md) 使用该提交，不能与本页禁发窗口混算。
项目实际选择 Rust/Cargo1.89.0，未修改全局默认、SDK/Cargo 锁或代理工具链。
新增 Jupiter 协议 IDL 与版本锁记录；Executor ABI、Pump/Meteora 原有 pin 不变。

- Entry 使用可配置的整数名义金额门槛，默认值及完整条件见 `.env.example` 的
  `SEARCHER_SHRED_MIN_TRADE_QUOTE_LAMPORTS`。不再把完整目标冲击估计当作必经门槛。
- Yellowstone-only 保留原成功事件波动逻辑。Shadow 不激活 Entry；Early 保留
  Unknown/冷状态的原执行后回退，但不允许已可靠判定低于门槛的同一事件绕过拒绝。
- Trigger v4 区分 PriceMovement/LargeTradeIntent；后者没有伪造的正 bps。
  Monitor v6 保留可空原因、金额对照、接收/估值完成提前量，旧数据库只读报告兼容。
- 延用同一完整账户流、严格早于目标 slot/原始 Entry 接收时刻的不可变历史视图。
  Pump 最小估值 cohort；DLMM Token 输入只增加同版本活跃价格 Bin，不做目标完整填充遍历。
  缺状态仅为后续独立事件提示后台准备，不补救当前事件、不引入事件 RPC。
- 金额型或跨类型候选不主动抢占 Active；纯波动原有规则、一个 Active/一个 Pending、
  跨源去重、已知失败撤销未发送工作、钱包就绪及发送保护不变。

最终 full workspace **536通过、0失败、3个外部 Surfpool 场景明确忽略/未运行**；
包括实际 Monitor4000attempt 压力测试。严格 workspace/all-target Clippy、fmt/diff、
协议 IDL 哈希和三个 `--release --locked --offline` 二进制构建通过。
增加了 Legacy/v0/v1 路由提取、v1 Jupiter→真实 loopback worker→严格历史状态→名义估值
且零事件 RPC、两类 Trigger→Feed→钱包 lease→Burst→v0构建→loopback模拟等回归。
最初 sandbox 不允许 socket 的失败不算通过；授权 loopback 复验通过。
两处旧测试仍期待 impact 计数，已改为明确校验新金额计数并完整复验。

实测结束后仅补一项路由 worker **测试文件**，无生产源码变化；最终三个 Release SHA
与两轮实测完全一致。两轮目录的 `final-verification.json` 记录这一点及完整哈希：

| 二进制 | SHA256 |
|---|---|
| Monitor | `4496e863dd4bb7d13ae1897a44466bfdc891d116be26939f1cb3c26b7346f706` |
| Searcher | `2a92b52d2ea772273b9a7fe522bd2faf65c85c35a43c59b7122d622e7353df49` |
| Executor Client | `df40c385c452b416d3fc94df165e54c68a9f29b86f0f119b04b51dcc6a124858` |

原6笔中，仅第3笔现可提取 fee-free Jupiter route_v2 意图；第1/4笔存在未支持的
非零平台费，第2/5/6笔的外层调用仍未适配，第2笔实际包含多个 AMM Swap。
提取成功不证明具有历史 cohort 或会触发。共享账户路由、其他指令族、任意 CPI、
分拆/多跳、Ledger、ExactOut、未知扩展及费用归属继续保守回退。
Jupiter V4 声明解析不等于新增直接 Pump `_v2` 或扩大池状态兼容范围。

## 真实 Shadow

目录：`/root/mev/arb-runtime/runs/shred-amount-shadow-10m-20261112T080301Z-7e91f2`。
北京时间 **16:05:10.670–16:15:11.072，有效600.4秒**；排除冷启动并等待源/预热健康稳定60秒。
只启动 Monitor/Searcher；无 Executor 订阅时未发布 Trigger 不作为 IPC 缺失。
121/121采样源就绪，READY19–61。NTP、代理版本/二进制及已有 loopback 防火墙限制核验通过。

| 正值名义观察的精确窗口对照 | 数量 |
|---|---:|
| 具备严格先前 slot/版本证明的观察 |11674|
| 匹配成功执行事件 |276|
| 明确关联到失败目标交易 |11398|
| 该已估值 cohort 的未匹配 Unknown |0|
| 达到金额门槛 / 其中匹配成功执行 |7 / 7|

失败数是**目标交易**的明确执行失败，不是本程序广播失败。尚未解析、无状态、未能
完成估值的其他 cohort 不包含在这个分母中，不能将其未匹配填零。名义值向下取整为0
的拒绝只进入有界计数/诊断，不伪造正值交易记录。7次独立、受限、窗口后的只读
getTransaction 确认以上7个大单均为直接 Legacy 调用；不能称为真实 v1/CPI 大单验收。

|276个成功执行对照，本机单调时钟测量|P50|P95|
|---|---:|---:|
| Entry 接收领先 Yellowstone 接收 |130.529ms|249.105ms|
| 名义估值完成仍领先 Yellowstone |129.452ms|248.698ms|
| Entry 接收至估值完成 |0.724ms|1.730ms|

名义预算不等于实际消耗，Token mark 估值不等于实际输出。已匹配的109个声明 WSOL
输入中只有10个与执行 quote 完全相等；其余可能包含预算/费用语义。134个 Token 输入、
33个 Token 输出估值也不应当作完整填充预测。逐笔金额差保存在 `nominal-correlations.json`。

另外单列600.001秒周期计数窗口：23510batch/740265tx（193717Legacy、303755v0、242793v1），
103633intent/77routed、11968valued/7amount-pass、485state miss、0decode reject/0估值阶段拒绝。
精确有效窗口 **16次 intent 队列拒绝**；未观察到 raw-full、429、帧错误或断流日志。
47309次诊断 try-lock miss 表明逐签名 trace 有损，不能宣称无丢包。
707次后台 baseline read，173次最低 slot 未达到；696次 ALT 后台任务均成功。
事件 RPC fallback0。ALT 独立命中率未单独记录，保持 Unknown，不能用任务成功数替代。

Searcher峰值170.24MiB/平均18.20%单核，Monitor11.53MiB，代理867.08MiB。
这是该窗口观测，不是控制变量性能对比。DB quick_check正常，生产源码/三个二进制匹配，
Searcher/Monitor 已停止，手动代理保留。

先前 `shred-amount-shadow-10m-20261112T075149Z-1f6d65` 仅145.1有效秒后由代理停止：
当时对照只保留门槛以上样本，遗漏普通已估值交易；修复观测范围后重新计时。
该部分证据保留，**不计作完成验收**，没有降低门槛或延长窗口凑样本。

## shred-early 真实客户端禁发窗口

目录：`/root/mev/arb-runtime/runs/shred-amount-early-sim-10m-20261112T081929Z-979e4f`。
北京时间 **16:21:38.842–16:31:39.142，有效600.3秒**。实际客户端启动日志确认
Simulate、钱包预热开启、send关闭、ATA create/close分别关闭；旧钱包目录80条记录保留，
未删除管理证据。模拟 envelope 延用10s/500attempt、20ms、动态0.005–0.25WSOL、CU350000、
CU price300、配置tip5000；未启用真实 Smoke 或花费确认。

121/121采样源就绪，READY15–60。3794个正值观察中131个成功执行对照、3663个已知目标失败，
该 cohort 未匹配0；13个金额达标，10个成功对照/3个已知失败。
本机接收领先P50/P9514.448/30.293ms；估值完成领先13.814/29.584ms（129/131为正）；
接收至估值0.720/1.596ms。与 Shadow 的主要差异已存在于**接收提前量**，本地估值耗时相近；
不能把不同时间/交易集合的差异归因为额外 RPC、early串行操作或受控性能变化。

| 实际闭环 | 数量/结果 |
|---|---|
| Trigger 发布/接收 |12 / 12（金额8、原波动回退4）|
| 启动 Burst |1，来源 LargeTradeIntent/LocalTokenInput|
| 构建 / 模拟响应 |4 / 4|
| 模拟结果 |4×`instruction-2-best-direction-quote-incomplete`|
| 后续保护 |249次等待上下文 tick 跳过，最终 execution-context-failure 结束|
| 客户端钱包就绪拒绝 |11个 Trigger；不推断都是首次缺 ATA|
| 真实广播/ACK/账户创建/关闭 |均无；未将模拟签名当作落链交易|

钱包最后68READY/80目录，42个当前要求，519次后台查询、0RPC错误、0创建/关闭。
15946是累计容量延迟重试计数，不是15946个 token 或 RPC。严禁删目录或临时创建 ATA
来让本次验收通过。Searcher另有11次当前冷事件跳过、2次本地空报价窗口拒绝。

周期计数窗口：21619batch/687546tx（193345Legacy、274519v0、219682v1），97232intent/
80routed、3876valued/13amount-pass、346state miss、5次估值阶段拒绝、0decode reject。
精确窗口39次intent拒绝，未观察到raw-full/429/帧错误/断流；38612次诊断try-lock miss。
889次后台baseline/159最低slot失败；590ALT任务均成功，事件RPCfallback0。
Searcher峰值163.58MiB/平均16.14%单核，客户端15.31MiB、Monitor11.36MiB、代理859.14MiB。

### 单笔实际激活样本

Trigger `6XnvwV6WygQatJ7fjvEJSMHDduzMRmqVWajh8RiVV9Pd`：

- 原始目标签名：`3tWRjU4MmeEoEwPQ8tnKq3s8K8Q8XasLMGSCeMPYcuWevA7jTdQMnajCZAYQCAaszGDp78ehg8VnU5WKueeMKLz9`。
- 原始 slot468457333；严格基线468457332、version1508、instruction0。
- 名义9363495041lamports，LocalTokenInput；窗口后1次只读查询确认是直接 Legacy 调用。
- 接收领先8613µs；估值完成领先7860µs，即接收至估值约753µs。
- 金额观察记录→Trigger发布3ms；发布/接收/Burst启动记录在同一毫秒，不能解释为真实0ms。
- Burst启动→首笔构建1ms；构建→首笔模拟返回23ms。观察记录→发布包含路由选择、本地物化
  和发布，未单独保存各段精确耗时；不能拆成凭空的零值。
- 4个模拟签名、完整时间线及更新/停止行为见 `client-chain-analysis.json`。
  模拟没有链上slot/index，也没有 Sender ACK 或真实落链时刻。

QuoteIncomplete 不能仅凭名称归因为缺 BinArray，也不证明双方向都不完整；未进行当时
完整快照/Program日志的逐笔重放。本轮没有改 Program、16Bin边界、金额、费用或保护。
已证明的是客户端本地就绪、Feed、构建、模拟返回和失败反馈闭环；**完整报价/成交仍未通过**。

## 证据与后续边界

每个完整目录均保存 `monitor.log`、`searcher.log`、`monitor.sqlite3`、`resources.jsonl`、
`public-settings.json`、`preparation.json`、`window-start.json`、`observation-ended.json`、
`stopped.json`、`amount-acceptance-analysis.json`、`nominal-observations.json`、
`nominal-correlations.json`、`eligible-intents.json`、`verification/` 和 `final-verification.json`。
Early额外有 `executor.log`、`executor-exit.json`、`client-chain-analysis.json`、
`activated-target-version.json`；Shadow有 `eligible-target-versions.json`。
复制的 `analyze-amount-run.py`/`summarize-amount-client.py` 仅查询本轮明确数据库/日志。
证据文件保存在私有运行目录，不含实际配置/钱包内容，不写入Git。

发布及模拟阶段部分可空 reason 字段由同一 trigger_id 的显式观察/接收记录对照，
不将缺失字段默认成 executed。当前逐阶段 trace 主要围绕原有 executed Material Events，
并非所有新金额事件都具有完整分段导出；缺失保持Unknown。ALT独立命中率亦未取得。

真实 v1/CPI 金额激活、正常完整报价/成交、更多路由/池模式、容量稳定性及所有故障恢复
尚未全部验收；离线 v1-router worker和历史单笔指令提取不能替代这些真实样本。
本轮不自动扩展协议/关闭保护/创建账户，也不授权真实 Smoke。全部本轮三进程已停止，
退出码0；用户手动代理保留。未安装软件、改防火墙、执行deploy.sh、启动systemd或commit/push。
