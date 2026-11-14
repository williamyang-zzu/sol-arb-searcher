# 构建工具与环境

本页集中记录 `sol-arb-searcher` 的构建基线，避免新机器只凭系统默认版本安装。
工具版本与依赖版本是两件事；修改它们都需要重新验证，不要顺手升级全部依赖。

## 版本与来源

| 项目 | 本仓库要求或基线 | 来源及含义 |
| --- | --- | --- |
| 宿主 Rust / Cargo | **1.89.0** | 根目录 `rust-toolchain.toml` 固定；包含 rustfmt、Clippy，使用 minimal profile |
| Rust 最低版本声明 | 1.89 | `Cargo.toml` 的 `rust-version`；官方 Entry wire 依赖要求至少此版本，实际工具链选择仍由项目 pin 决定 |
| Rust 依赖 | 提交的锁定版本 | `Cargo.lock`；构建使用 `--locked`，不执行未经审查的 `cargo update` |
| Node.js / npm | 22.x / 10.x | `package.json` 的 engines 范围；仅 TS/parity/Surfpool 辅助工具需要，未锁定精确补丁版本 |
| TypeScript / ts-node | 5.9.2 / 10.9.2 | `package.json` 与 `package-lock.json`；使用 `npm ci` 安装锁定依赖 |
| Surfpool npm 测试包 | 1.5.0 | `@solana/surfpool`；不意味着另行安装的全局 CLI 已被锁定 |
| Protobuf 编译器 | Cargo 锁定的 vendored 二进制 | 三个 gRPC 构建脚本显式使用 `protoc-bin-vendored`，不要求另装系统 `protoc` |
| SQLite / Zstd | Cargo 依赖配套源码 | SQLite 开启 bundled，Zstd 使用 native 构建依赖；仍需要系统 C 编译器及链接器 |
| 操作系统、C 编译器、systemd | 不在仓库固定精确版本 | 远程验收记录实际版本，不能由 Rust pin 推断 Linux 或系统服务已经验收 |

只构建和运行三个 Rust 进程，不需要 Node/npm、Anchor CLI、Solana CLI 或
Surfpool。`sqlite3` 命令行只是人工查询的可选工具，Monitor 不依赖它启动。

## Rust 安装与选择

先按 [rustup 官方说明](https://rust-lang.github.io/rustup/installation/index.html)
安装 rustup；不要把 Ubuntu 的 `apt install cargo` 当成项目工具链的固定方式。
安装软件属于单独的运维授权，不由构建或部署脚本自动执行。

已有 rustup 时，可手动安装本仓库要求的工具链：

```bash
# 安装指定工具链及检查工具，不修改全局默认 Rust。
rustup toolchain install 1.89.0 --profile minimal --component rustfmt --component clippy --no-self-update
```

如果原来没有全局默认工具链，rustup 首次安装可能自动设置它；安装后用
`rustup default none` 恢复原状。已有全局默认时保留原值。

进入本仓库后检查：

```bash
# 应显示 1.89.0 工具链；如不一致，先排查覆盖设置。
rustup show active-toolchain
rustc --version
cargo --version
```

正常通过 rustup 使用 `cargo`/`rustc` 时，仓库文件会选择 1.89.0；未安装的工具链
或组件可能触发下载。`cargo +版本`、`RUSTUP_TOOLCHAIN` 和 rustup 目录覆盖可以
优先于此文件，不要只见文件存在便认为实际编译器一定正确。不要打印整个环境；
依据上述版本输出排查。选择规则见 [rustup 官方文档](https://rust-lang.github.io/rustup/overrides.html)。

## Linux 构建与运行依赖

Ubuntu 24.04 LTS / amd64 可作为新服务器安装基线；这不是已完成 Linux 验收的声明。
常用构建基础包为 `build-essential`、`pkg-config`、`ca-certificates`、`curl`、`git`。
`build-essential` 提供 C 编译器和链接工具；Node 测试工具另行按需安装。
先检查缺项，再经授权安装，不自动安装整套链上开发环境。

生产 systemd 部署另外需要 Bash、systemd、GNU `timeout`、`install`、`sudo`、
`useradd`、`getent` 等，见 [服务运维说明](server-operations.md)。完整 Release 编译
与三个进程的长期运行是不同负载，内存紧张时可手动加 `--jobs 1`，不要改业务配置。

## 构建和检查命令

在仓库根目录运行；这些命令本身不会启动生产服务或发起主网交易：

```bash
git status --short
git rev-parse HEAD
rustc --version
cargo --version
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --release --locked \
  -p sol-arb-monitor \
  -p sol-arb-searcher \
  -p sol-arb-executor-client
```

构建辅助 example 时请另发一条 `cargo build ... --example 名称`。
`--example` 会选择辅助目标，不能把它附在上述三个应用的构建命令后就认为主程序
也已重建；需要明确主程序目标时，使用 `--bin sol-arb-monitor`、
`--bin sol-arb-searcher`、`--bin sol-arb-executor-client`，再单独构建 example。

`--locked` 不等于断网：新机器仍可能下载锁定依赖。仅在本机已有完整缓存时加
`--offline`；缺缓存不能算业务回归失败，也不能悄悄改锁文件。已有显式 ignored 的
外部 Surfpool 测试不会因此自动运行，必须单独记录未运行项。`deploy.sh` 最后还会
启动服务，不是单纯的构建命令，首次验收不要直接用它代替上述检查。

可选 TS 工具使用 `npm ci`、`npm run typecheck`。实际 Surfpool 测试可能克隆外部
账户状态，须按 [测试框架说明](../tests/surfpool/README.md) 单独配置并验收。
不要通过全局安装最新版 SDK 替代锁文件。

## 不同仓库与产物不能混用

- 此 pin 只控制本仓库的 native Rust 编译，不编译链上 Program。
- `sol-arb-executor` 自己的宿主 Rust、Anchor、Agave 与 SBF platform-tools 由它的
  `rust-toolchain.toml`、`Anchor.toml` 和 `docs/protocol-versions.md` 说明；SBF 内置
  rustc 可能不同于各仓库宿主版本。不要把 SBF 工具链设置成 Searcher 的默认编译器。
- 普通运行不要求服务器存在 sibling 仓库；受控 Surfpool 场景才需要与
  `executor-version.lock` 匹配的 `.so`。不得因构建 Searcher 顺手升级 Program。
- LocalShred Lite 代理单独 checkout、单独按其固定提交和工具链构建。本仓库记录
  的 Agave Entry wire 版本不是要求安装同版 Solana CLI；不要直接给代理套用此
  Rust pin。真实代理验收见 [Shred 接入说明](shred-integration.md)。
- Mac 二进制不能直接作为 Linux 产物使用。每个目标主机重新构建同一提交的
  Searcher、Executor Client 和 Monitor，不能混用旧 schema 的二进制。

## 验收证据边界

历史 Mac 验证使用 Rust/Cargo 1.88.0。ADR-087 为隔离的官方 Entry v1 解码依赖
将当前 native 构建基线及 manifest 最低声明调整为 1.89.0 / 1.89；这不升级原有
交易构建 SDK，不改变链上 ABI，也不替代代理独立的 1.97.1 工具链。
最新实际运行的检查和结果记录于 [工作状态](work-status.md)。Linux 安装、原生
依赖、Release 构建、systemd 和真实 LocalShred 仍须在目标服务器分别验收。
