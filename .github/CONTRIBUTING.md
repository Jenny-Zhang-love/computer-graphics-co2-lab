# 贡献指南

## 开发和提交

1. 主仓库的 `main` 保留可演示版本，`codex/develop` 用于日常合并和联调。开始新任务前，先同步主仓库最新的 `codex/develop`，再以它为起点建立功能分支。
2. 按分工修改对应模块。需要调整共用 API 或默认参数时，先和维护者确认受影响的模块与验收样例。组内成员从小组群获取接口约定。
3. 提交消息格式为 `特征: 改动总结`，例如 `特征: 添加实验状态转换`。
4. 组员将功能分支推到自己的 Fork，再向**主仓库的 `codex/develop`** 发起 PR。维护者也从功能分支向 `codex/develop` 提交改动，并负责审核、合并和最终联调。确认可演示后，由维护者将 `codex/develop` 合入 `main`。

## 分支命名

格式为 `类型/成员标识/任务名称`。成员标识用 GitHub 用户名或组内约定的短名，任务名使用小写英文和连字符。一个分支对应一项可独立验证的改动。

| 类型 | 用途 | 示例 |
| --- | --- | --- |
| `feat` | 新功能 | `feat/alex/render-picking` |
| `fix` | 缺陷修复 | `fix/lin/liquid-seal-check` |
| `docs` | 文档更新 | `docs/lin/experiment-notes` |

## 本地验证

提交 PR 前检查 Rust 格式并运行默认测试。默认构建面向 Ubuntu 22.04 和 Windows。修改 CUDA 部分时，在 Ubuntu 上额外验证 `--features cuda`，并在 PR 中注明验证环境。

```sh
cargo fmt --check
cargo test --locked --no-default-features
```

PR 描述写明改动范围、验证平台和测试结果。涉及可见交互时，附上复现步骤或截图。组内接口文档经小组群共享，PR 只需说明公开代码的接口变化及其影响。
