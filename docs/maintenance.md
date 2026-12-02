# 维护与发行

## 本机边界

默认只运行 `./dev.ps1`。CheckCore 只编译四个独立 std 源文件的测试二进制，串行运行并清理临时目录。Check/Test/Build/Run 需要显式选择，会编译 Cargo 依赖。所有子进程在挂起创建后配置 Job Object，再 assign、resume；CPU/整树内存/亲和性/优先级配置任一步失败都终止挂起进程。默认内存是 job commit 限制，不是工作集或系统可用内存保证；到达限制可出现分配失败或进程退出。CPU 控制与现有父 Job 不兼容时也会失败，不能移除限制偷偷重试。

`PI_SCRATCH_DIR` 可指定已存在的临时根目录；未设置时使用系统 temp。不要将临时目录指向源码树。`npm run check` 无法证明桌面 UI、音频输出、动态库 ABI 或跨平台运行正确。秘密扫描仅覆盖常见令牌/私钥形态，用户 Key 不得进源码、控制台、URL诊断、CI变量输出或 artifact。

## GitHub runner

应用 CI 固定 Rust 1.96.0、Cargo jobs 1、禁用增量：格式检查、核心独立测试、JS/schema 检查，以及 Windows/macOS 上 desktop/codec-host cargo check。依赖编译只留给 runner。两仓独立；不使用 repository_dispatch、跨仓通知、额外 PAT 或 Pages。读取公开插件仓只为了验证，不打入主应用发行包。

应用发行仅响应 `v*` tag 或 workflow_dispatch 的已有 tag。tag 必须精确等于 `v` 加 `[workspace.package].version`，Windows x64 和 macOS ARM64 用明确 target 构建两个 package。脚本验证两个二进制都存在才生成归档与 SHA256。macOS 交叉 target 为 `aarch64-apple-darwin`，产物为 `.app/Contents/MacOS/{mewzich,mewzich-codec-host}`，带 Info.plist；Windows ZIP 包两个相邻 EXE。没有移动平台占位安装包。

构建 job 只有 contents:read；上传 artifact 后，独立 publish job 下载两个平台 artifact、校验摘要，才使用本仓 GITHUB_TOKEN contents:write 创建新 Release。已有 Release（包括 draft）拒绝覆盖；网络或认证错误也不视为不存在。不调用 clobber，不改旧资产。若发布中断留下部分 Release，应人工检查后用新版本发行，不能覆盖。CI 与发行尚未远端验收；工作流配置不是成功构建证明。

Windows 归档未签名。macOS .app 未签名、未公证，可能被 Gatekeeper 阻止，不能宣称具备可信安装体验。正式发行前需要证书、签名、公证、平台运行与音频设备测试，并收集所用依赖许可证文本；这些未在本轮执行。

## 初始化与版本

两仓尚无初始 commit，不能生成真实源码 SHA 或远端发行。先由维护者审核源码、许可证与轻量检查，再自行建立初始提交及推送。本轮维护不做 commit/push，不触发 CI/Release。插件 SDK bootstrap 可以暂用 main，但 CI 必须记录实际 resolved 40位 SHA；主仓首次提交后，将插件 sdk-ref.txt 固定为经过验证的 40位 SHA。
