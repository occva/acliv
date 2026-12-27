# acliv 文档

仓库开发指南见 [AGENTS.md](../AGENTS.md)。本目录按文档用途分类。除工具约定文件 `CLAUDE.md` 和发布说明（`releases/`）外，目录名与文件名使用小写短横线命名。

| 目录 | 内容 | 文档 |
| --- | --- | --- |
| [`core/`](core/) | 主线产品功能的设计与实现说明 | [搜索能力升级方案](core/search-upgrade-plan.md)、[中英双语实现说明](core/i18n-implementation-guide.md)、[历史对话清理](core/history-cleanup.md) |
| [`development/`](development/) | 工程开发、重构、性能优化和发布流程 | [重构规划](development/refactor-plan.md)、[发布自动化方案](development/release-automation-plan.md)、[会话详情异步加载方案](development/detail-async-loading-plan.md)、[Provider 优化方案](development/provider-optimization-plan.md) |
| [`extensions/`](extensions/) | 非主线但独立的产品能力与部署模式 | [内置更新方案](extensions/auto-update-spec.md)、[Linux Web 部署与管理](extensions/linux-deploy-optimization-plan.md)、[Web Skill 与桌面 MCP](extensions/cli-mcp.md) |
| [`research/`](research/) | 调研、对比分析和未定稿设计草案 | [Claude 历史解析后续优化](research/claude-history-future-optimizations.md)、[OMP 子代理会话存储与清理边界调研](research/omp-subagent-storage.md)、[ZCode Provider 调研与实现说明](research/zcode-provider-implementation.md)、[GPUI 分模块迁移方案](research/gpui-migration-plan.md)、[索引精简与仅本程序数据库维护方案](research/index-slimming-and-db-maintenance.md) |
| [`testing/`](testing/) | 测试与性能报告 | [Provider 刷新性能与一致性测试报告](testing/2026-12-23/provider-optimization-test-report.md)、[GPUI 桌面端性能测试报告](testing/2026-12-25/gpui-performance-test-report.md)、[GPUI 首屏加载优化正式验证报告](testing/2026-12-25/gpui-startup-optimization-verification-report.md)、[GPUI 桌面端逐层启动成本实验报告](testing/2026-12-25/gpui-startup-layer-benchmark-report.md) |
| [`releases/`](releases/) | 版本发布说明 | 版本文件由发布脚本维护，不移动路径 |

## 测试报告规则

测试报告放在 `testing/<YYYY-MM-DD>/` 目录下，日期使用实际测试执行日期；同一天的多份报告放在同一日期目录中。文件名使用小写短横线。
