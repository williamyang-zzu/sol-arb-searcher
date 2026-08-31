#!/usr/bin/env bash

# 遇到错误、未定义变量或管道失败时立即退出，防止半成功部署被误认为成功。
set -Eeuo pipefail

# 根据脚本自身位置定位仓库，不依赖调用时所在目录。
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# ops/scripts 向上两级就是 sol-arb-searcher 仓库根目录。
REPOSITORY_DIR="$(cd -- "${SCRIPT_DIR}/../.." && pwd)"
# release 二进制统一安装到固定、只读的应用目录。
INSTALL_BIN_DIR="/opt/sol-arb-searcher/bin"
# systemd 单元统一安装到发行版通用的本地 unit 目录。
SYSTEMD_UNIT_DIR="/etc/systemd/system"
# 运行配置固定安装到仓库外，避免误提交到 Git。
RUNTIME_ENV_DESTINATION="/etc/sol-arb-searcher/runtime.env"
# 可选第一个参数是已有安全配置文件；省略时复用服务器上的现有配置。
RUNTIME_ENV_SOURCE="${1:-}"
# 三个服务使用独立的低权限系统账户运行。
SERVICE_USER="solarb"
# 服务账户使用同名专用组。
SERVICE_GROUP="solarb"

# 输出统一错误信息并返回非零状态。
fail() {
  # 错误信息写到 stderr，便于自动化区分。
  echo "错误：$*" >&2
  # 立即结束部署，避免继续覆盖或启动服务。
  exit 1
}

# --help 只展示固定用法，不访问配置、Cargo 或 systemd。
if [[ "${RUNTIME_ENV_SOURCE}" == "--help" || "${RUNTIME_ENV_SOURCE}" == "-h" ]]; then
  # 首次部署传安全配置路径，后续代码升级可以省略。
  echo "用法：$0 [/secure/path/runtime.env]"
  # 正常结束帮助流程。
  exit 0
fi
# 部署脚本最多接受一个配置文件路径。
(( $# <= 1 )) || fail "用法：$0 [/secure/path/runtime.env]"

# 非 root 用户通过 sudo 安装系统文件；root 用户直接执行。
run_privileged() {
  # 判断当前是否已经是 root。
  if [[ "${EUID}" -eq 0 ]]; then
    # 原样执行命令，禁止 eval。
    "$@"
  else
    # 只提升当前明确命令的权限。
    sudo -- "$@"
  fi
}

# 在修改服务器状态前检查所有本地构建工具。
command -v cargo >/dev/null 2>&1 || fail "未找到 cargo；请先安装项目锁定版本兼容的 Rust 工具链"
# 部署目标必须是使用 systemd 的 Linux 主机。
command -v systemctl >/dev/null 2>&1 || fail "未找到 systemctl；该脚本只支持 systemd Linux"
# install 用于复制并同时设置 owner/group/mode。
command -v install >/dev/null 2>&1 || fail "未找到 install 命令"
# 非 root 执行时必须能够通过 sudo 安装文件和管理服务。
if [[ "${EUID}" -ne 0 ]]; then
  # 只检查 sudo 命令是否存在，不提前读取任何凭据。
  command -v sudo >/dev/null 2>&1 || fail "非 root 部署需要 sudo"
fi

# 如果传入新配置文件，只验证它是普通文件，不读取或打印内容。
if [[ -n "${RUNTIME_ENV_SOURCE}" ]]; then
  # 拒绝不存在的配置路径。
  [[ -f "${RUNTIME_ENV_SOURCE}" ]] || fail "指定的 runtime.env 文件不存在"
  # 在切换到仓库目录前转成绝对路径，保证调用者传入相对路径时仍能正确安装。
  RUNTIME_ENV_SOURCE="$(cd -- "$(dirname -- "${RUNTIME_ENV_SOURCE}")" && pwd)/$(basename -- "${RUNTIME_ENV_SOURCE}")"
else
  # 未传配置时，服务器上必须已经存在生产配置。
  run_privileged /usr/bin/test -f "${RUNTIME_ENV_DESTINATION}" || fail "缺少 ${RUNTIME_ENV_DESTINATION}；首次部署请把安全配置文件路径作为第一个参数"
fi

# 切换到仓库根目录，保证 Cargo 使用正确的 workspace 和 lockfile。
cd -- "${REPOSITORY_DIR}"
# 使用锁定依赖构建三个生产 release 二进制，避免隐式升级依赖。
cargo build --release --locked -p sol-arb-monitor -p sol-arb-searcher -p sol-arb-executor-client

# 首次部署时创建无登录 Shell 的低权限系统账户。
if ! id -u "${SERVICE_USER}" >/dev/null 2>&1; then
  # --user-group 创建同名组，--home-dir 指向状态目录，--shell 禁止交互登录。
  run_privileged useradd --system --user-group --home-dir /var/lib/sol-arb-searcher --shell /usr/sbin/nologin "${SERVICE_USER}"
fi
# 确认系统自动创建或已经存在服务组。
getent group "${SERVICE_GROUP}" >/dev/null 2>&1 || fail "服务组 ${SERVICE_GROUP} 不存在"

# 更新二进制前先停止 Executor Client；首次部署时不存在 unit 属正常情况。
run_privileged systemctl stop sol-arb-executor-client.service >/dev/null 2>&1 || true
# 再停止 Searcher，避免继续产生新的 Trigger。
run_privileged systemctl stop sol-arb-searcher.service >/dev/null 2>&1 || true
# 最后停止 Monitor，给已广播签名最多的补采集时间。
run_privileged systemctl stop sol-arb-monitor.service >/dev/null 2>&1 || true
# 创建只读应用二进制目录。
run_privileged install -d -o root -g root -m 0755 "${INSTALL_BIN_DIR}"
# 创建仓库外的安全配置目录。
run_privileged install -d -o root -g "${SERVICE_GROUP}" -m 0750 /etc/sol-arb-searcher
# 如果提供了新配置，就以 root-only 权限安装且绝不打印内容。
if [[ -n "${RUNTIME_ENV_SOURCE}" ]]; then
  # EnvironmentFile 由 systemd 管理器读取，因此 0600 root:root 足够且更安全。
  run_privileged install -o root -g root -m 0600 "${RUNTIME_ENV_SOURCE}" "${RUNTIME_ENV_DESTINATION}"
fi

# 安装 Monitor release 二进制。
run_privileged install -o root -g root -m 0755 target/release/sol-arb-monitor "${INSTALL_BIN_DIR}/sol-arb-monitor"
# 安装 Searcher release 二进制。
run_privileged install -o root -g root -m 0755 target/release/sol-arb-searcher "${INSTALL_BIN_DIR}/sol-arb-searcher"
# 安装 Executor Client release 二进制。
run_privileged install -o root -g root -m 0755 target/release/sol-arb-executor-client "${INSTALL_BIN_DIR}/sol-arb-executor-client"

# 安装 Monitor systemd unit。
run_privileged install -o root -g root -m 0644 ops/systemd/sol-arb-monitor.service "${SYSTEMD_UNIT_DIR}/sol-arb-monitor.service"
# 安装 Searcher systemd unit。
run_privileged install -o root -g root -m 0644 ops/systemd/sol-arb-searcher.service "${SYSTEMD_UNIT_DIR}/sol-arb-searcher.service"
# 安装 Executor Client systemd unit。
run_privileged install -o root -g root -m 0644 ops/systemd/sol-arb-executor-client.service "${SYSTEMD_UNIT_DIR}/sol-arb-executor-client.service"
# 如果系统提供 systemd-analyze，则在启动前验证 unit 语法和依赖。
if command -v systemd-analyze >/dev/null 2>&1; then
  # verify 只读取 unit 定义，不读取或打印 EnvironmentFile 内容。
  run_privileged systemd-analyze verify "${SYSTEMD_UNIT_DIR}/sol-arb-monitor.service" "${SYSTEMD_UNIT_DIR}/sol-arb-searcher.service" "${SYSTEMD_UNIT_DIR}/sol-arb-executor-client.service"
fi
# 通知 systemd 重新加载刚安装的单元定义。
run_privileged systemctl daemon-reload
# 设置三个服务随服务器开机自动启动；这里只设置 enable，实际启动在就绪检查流程中完成。
run_privileged systemctl enable sol-arb-monitor.service sol-arb-searcher.service sol-arb-executor-client.service

# 调用统一管理脚本，严格按依赖顺序启动并执行就绪/稳定性检查。
"${SCRIPT_DIR}/manage.sh" start
# 输出不含配置内容的部署成功摘要。
echo "部署完成：release 二进制、systemd 单元和有序启动均已验收。"
