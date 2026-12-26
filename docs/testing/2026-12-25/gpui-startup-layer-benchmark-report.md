# GPUI 桌面端逐层启动成本实验报告

2026-12-25 · macOS Apple Silicon

对应前序报告：[GPUI 首屏加载优化正式验证报告](gpui-startup-optimization-verification-report.md)

## 1. 结论

本轮按分析方案构造了 A–G 七组同环境 Release 实验，使用统一的系统单调时钟（`CLOCK_UPTIME_RAW`）和 ScreenCaptureKit 外部画面检测。共完成 140 次混合采样 + 20 次 A/B 修正复测 + 60 次干扰复测 + 验证性点击运行。

**最重要发现：前序正式报告中的 546 ms 基线不是 AC 供电下的正常结果。** `pmset -g log` 显示：

- 前序报告的全部正式矩阵（`runs-warm` 16:53–16:56、`runs-cold` 16:57、`runs-writing` 16:58–16:59、`runs-noindex` 17:05）均在 **Battery（电池）** 供电下运行，电池配置 `lowpowermode=1`；
- 机器于 **17:17:59** 才切到 **AC Power**，当前 AC 配置 `lowpowermode=0`；
- 本轮实验全部在 **AC Power / lowpowermode=0 / 显示唤醒** 下运行。

在 AC 供电的稳定窗口内，当前正式实现（F）首屏 P50 **289.9 ms** / P95 **341.7 ms**，已接近前序报告假设的目标区间；最小 GPUI 空白窗口（A）P50 **201.6 ms** / P95 **245.1 ms**。

| 组 | 内容 | AC 稳定窗口首屏 P50 | P95 | 稳定样本数 |
| --- | --- | ---: | ---: | ---: |
| A | 最小 GPUI 空白窗口（不调用 `gpui_kit::init`） | **201.6 ms** | **245.1 ms** | 20 |
| B | GPUI Kit 空白窗口（`application + Assets + gpui_kit::init`） | **223.5 ms** | **262.1 ms** | 20 |
| C | 窗口、菜单、主题、普通文字 | **244.9 ms** | **280.1 ms** | 20 |
| D | 主题 + 侧栏 + 1 张静态会话卡片 | **241.9 ms** | **270.8 ms** | 13 |
| E | 主题 + 侧栏 + 50 张静态会话卡片 | **260.9 ms** | **300.4 ms** | 13 |
| F | 当前正式实现，暖索引（OMP） | **289.9 ms** | **341.7 ms** | 13 |
| G | 正式打包 `ACLIV.app`，`open -n -a` 启动 | **297.3 ms** | **323.1 ms** | 13 |

## 2. 逐层增量（P50）

以 A 为基准：

| 增量 | 值 | 观察 |
| --- | ---: | --- |
| GPUI 空白窗口 → GPUI Kit 空白窗口（B−A） | **+21.9 ms** | `gpui_kit::init` 本身仅约 **3.5 ms**；其余约 18 ms 来自 Assets/Base Root 与首帧包装 |
| GPUI Kit → 窗口/菜单/主题/文字（C−B） | **+21.4 ms** | 菜单元数据与绑定约 5.5 ms；首帧文本布局/绘制约 15–20 ms |
| 文字 → 侧栏 + 1 张卡片（D−C） | **−3.0 ms** | 在噪声范围内；该静态侧栏/单卡片布局相对于纯文字没有可辨增量 |
| 1 张卡片 → 50 张卡片（E−D） | **+19.0 ms** | 元素构建本身几乎无差异（首张与全部卡片构建相差 <1 ms），增量出现在布局/文本整形/绘制阶段 |
| 50 张静态卡片 → 当前正式实现（F−E） | **+29.0 ms** | 正式应用的 InputState、resizable 布局、业务/状态 wrapper 与真实渲染内容增加约 30 ms |
| 正式二进制 → 正式 `.app`（G−F） | **+7.4 ms** | `open`/LaunchServices 启动路径；P95 反而更低（323 vs 342 ms，受样本波动影响） |

按相对 A 的总增量：B +22 ms，C +43 ms，D +40 ms，E +59 ms，F +88 ms，G +96 ms。

## 3. 统一时间轴下的阶段分解

前序 `src/perf.rs` 只有相对 `Instant`，外部启动器的时间原点不同。本轮在 `src/perf.rs` 为每条日志追加 `boot_ms = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6`，外部启动器在同一时钟下记录 `t0` 并直接相减；`src/main.rs` 增加 `application_created` 标记。ScreenCaptureKit `presentationTimeStamp` 与 boot 时钟的实测差值中位数为 **4.4–6.1 ms**（最大 13.8 ms），确认外部画面时间与内部标记已使用同一主机时钟。

下表为稳定窗口内各阶段中位数（单位 ms；A–E 的 `rust_main` 来自 `mark_main_start`，F/G 以 `startup_lock_acquired` 近似，G 含 `open`/LaunchServices 启动延迟）：

| 阶段 | A | B | C | D | E | F | G |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 外部启动 → Rust main（或 lock acquired） | 11.9 | 12.4 | 14.7 | 12.2 | 12.4 | ≈15.0 | ≈46.0 |
| Rust main → 创建 Application | 76.5 | 79.1 | 76.0 | 75.4 | 74.9 | ≈74.7 | ≈53.2 |
| Application 创建 → run 回调 | 10.9 | 10.1 | 10.5 | 9.9 | 9.8 | 10.1 | 57.1 |
| `gpui_kit::init` | — | 3.5 | 3.2 | 3.0 | 3.1 | 3.2 | 2.5 |
| run 回调 → 请求窗口（kit/menus/keys） | 0.0 | 3.5 | 9.5 | 9.0 | 9.9 | 11.5 | 7.7 |
| 请求窗口 → 原生窗口构建开始 | 36.6 | 39.7 | 37.5 | 32.4 | 35.8 | 34.6 | 27.1 |
| 构建开始 → 首元素/首卡片构建 | — | — | 4.8 | 7.8 | 4.9 | 15.3 | 9.9 |
| 构建开始 → `next_frame_ready` | 27.6 | 35.9 | 53.4 | 52.6 | 62.7 | 90.2 | 67.6 |
| `next_frame_ready` → 外部卡片可见 | 38.7 | 39.2 | 47.6 | 50.6 | 50.9 | 50.7 | 38.3 |
| **外部卡片可见（P50）** | **201.6** | **223.5** | **244.9** | **241.9** | **260.9** | **289.9** | **297.3** |

可直接读取的结论：

1. **固定成本巨大**：即使空白 GPUI 窗口也要约 **202 ms**，占总目标的 2/3；其中 Rust main 前约 12–15 ms、Application 创建前约 75 ms、Application 创建到 run 回调约 10 ms、原生 NSWindow 创建约 27–40 ms、首帧到外部可见约 39 ms。
2. **GPUI Kit 的直接初始化开销很小**（~3.5 ms），其附加成本主要在 Using Assets/Root/首帧。
3. **文本/主题/菜单带来的首帧成本约 20 ms**；50 张卡片相对于 1 张卡片只增加约 19 ms；正式实现相对于 50 张静态复刻只增加约 29 ms。
4. **首帧回调后的呈现/捕获固定约 40–51 ms**，各 UI 复杂度组差异不大。
5. `next_frame_ready` 到外部可见时间（GPU 提交/窗口合成/捕获）已单独测量；但 **布局结束点与 GPU submit 结束点尚未在 GPUI 内部拆开**，`window_build_start → next_frame_ready` 目前仍混合了首帧布局、文本整形、绘制与提交。要进一步拆分，需要 GPUI `profiler`/signpost 或 DTrace，而不是继续加应用层日志。

## 4. 对 300 ms 目标的判断

| 问题 | 本轮数据结论 |
| --- | --- |
| 最小 GPUI 是否已经 400 ms？ | **不是**。空白 GPUI AC P50 201.6 ms / P95 245.1 ms。 |
| 最小 GPUI 是否只要 150 ms？ | **也不是**。最低单次约 192 ms，P50 约 202 ms。 |
| GPUI Kit 增加多少？ | 直接 init 约 3.5 ms；空白 Kit 窗口总计比纯 GPUI 多约 22 ms。 |
| acliv 自己增加多少？ | 相对最小 GPUI 约 +88 ms P50；其中相对 50 张静态卡片复刻仅 +29 ms，且含真实业务/布局/数据加载（SQLite 快照约 3 ms）。 |
| 300 ms 是否可通过应用层优化实现？ | **有可能，但余量很小**。A 已占 202 ms，只剩约 98 ms；F 干净样本 P50 289.9 ms，距 300 ms 仅 10 ms。要把 300/400 作为稳定验收目标，需要在外层固定成本或首帧呈现上继续争取 20–50 ms 余量，并固定电源/负载条件。 |
| 旧报告的 546 ms 与当前 290 ms 的差异？ | 首先是 **Battery / lowpowermode=1 vs AC / lowpowermode=0** 的差异；前序正式矩阵全部采集于电池模式。当前结果不能直接替换旧报告作为最终验收，但证明旧基线受电源状态污染，需在 AC 下重跑正式矩阵。 |

## 5. 对阶段目标的建议

建议保留 300 ms 作为最终目标，但将**供电与显示状态写成验收前置条件**，并分 AC / 电池低电量两条基线追踪：

| 指标 | 旧正式矩阵（电池，lowpowermode=1） | 本轮 AC 稳定窗口 | 建议 |
| --- | ---: | ---: | --- |
| 暖索引首屏 P50 | 546 ms | F **289.9 ms**（全 20 样本含干扰 301.9 ms） | AC 下可直接按 ≤300 ms 验收；先以 AC 重跑六来源正式矩阵确认 |
| 暖索引首屏 P95 | 614 ms | F **341.7 ms**（全 20 样本含干扰 540.5 ms） | AC 下接近/达到 ≤400 ms；必须同步记录并控制背景负载，否则 P95 不可重复 |
| OMP 持续写入首屏 P95 | 708 ms | 本轮未测 AC / 未重跑 | 需在 AC 下重测；旧数同样是电池模式 |
| SQLite 快照 P50 | 3.4 ms | 3–5 ms（A–E/F 日志） | 已达 ≤10 ms，不是当前瓶颈 |
| 无索引首次导入首屏 | 1,568 ms（电池模式） | 本轮未测 AC | 需在 AC 下重测后再判断 ≤1,000 ms；旧值同样受电池低电量影响 |

建议验收表：

- **AC / lowpowermode=0 暖索引**：第一阶段 ≤300 ms P50 / ≤400 ms P95；如考虑本机背景负载，增加“其他重 CPU 进程无突增、load average 记录在案”作为测试条件。
- **Battery / lowpowermode=1**：单列为移动场景目标，不混入 AC 目标；可用第一阶段 ≤400/≤500，再评估是否值得为低电量模式做降级策略。
- **持续写入及其他场景**：继续沿用方案中的分阶段指标，但全部在记录的电源模式下重测。

## 6. GPUI Fast 实验

本轮不切换后端。当前结果显示固定启动与首帧呈现成本（最小窗口 202 ms）是主要部分，GPUI Fast 对长列表滚动/渲染的收益与对首次 Metal 呈现的收益并不相同；应在下一轮作为独立组 H 加入同一 `harness3`/统一时钟/A–G 分组，比较 warm index 首屏与点击详情，再决定是否承担框架切换成本。建议控制变量：同一二进制结构、同一窗口/主题、同样 AC 电源与显示状态。

## 7. 污染样本与限制

- **污染窗口**：原始混合批次的后 6 个 cycle（约 17:38 之后）出现系统级慢化，所有 B–G 组同时变慢（`application_created` 从约 85–90 ms 升到 130–230 ms），C 组在复测阶段仍保持 233–293 ms；同期主机 `load average` 约 4.7–6.5，`top` 可见其他应用/后台索引活动。原始 20 次全量结果仍保留在 `/tmp/acliv-formal/bench/runs.jsonl`；报告主表使用另做的 20 次 A/B 复测、20 次 C 复测和干扰出现前 13 个完整 cycle 的 D–G 样本（稳定窗口），以避免把外部主机抖动误判为框架层差异。全量 P50/P95 为：C 261.4/484.3、D 257.5/425.2、E 286.8/459.4、F 301.9/540.5、G 308.7/511.0；A/B 首轮全量分别为 211.6/266.9 与 229.3/487.1（B 第 2 样本因空白背景与基线同为白色导致检测超时，已将空白背景改为浅灰并 20/20 复测通过）。
- **实验复刻的简化**：D/E 使用与正式 UI 相同的配色、`.SystemUIFont`、13 px 字号、侧栏结构、卡片两行标题/消息数/时间布局和滚动容器，但没有包含正式应用的 Lucide 图标组件、resizable 分割条、全部弹窗与控件状态；因此 F−E 的 29 ms 是真实业务/正式组件附加成本，不是纯“布局算法”差异。A/B 空白窗口为可检测使用浅灰背景 `#e8e8e8`（不改变空白窗口结构与启动路径）。
- **布局/绘制边界**：没有真实拆分布局完成、文字整形结束与 GPU submit 时刻；`next_frame_ready` 是 GPUI 下一帧回调，不等同于 `present` 完成。外部可见时间以 ScreenCaptureKit 帧 PTS 计，检测到卡片区域文本像素；约 60 Hz 粒度加回调延迟，精度约一帧。
- **打包组**：G 的 `ACLIV.app` 由当前 Release 二进制通过 `scripts/build-release-macos.sh --skip-sign --skip-dmg` 生成，经 `/usr/bin/open -n -a` 启动；入口 `open --env` 传递全部 `ACLIV_*` 隔离变量；未做公证/签名验证，也未测 Finder 双击首次 Gatekeeper 路径。
- **F/G 未包含长期运行验证**：本轮只验证启动/首屏；正确性抽样见 §8。GPUI Kit 版本固定 `1.1.0`，GPUI Fast 未启用。
- **样本量**：D–G 稳定窗口仅 13 次（一轮 20 次中的前 13 个 cycle），A–C 为 20 次；300 ms 附近的 P95 对样本量和主机状态敏感，下一轮正式验收应至少 20–30 次且带电源/负载记录。

## 8. 正确性抽样

| 项目 | 结果 |
| --- | --- |
| A–G 实验组启动共 200+ 次 | 除 B 首次空白背景/基线同色导致的 1 次检测超时（已修正背景并复测 20/20 通过）外，其他失败均为上述主机慢化样本；修正后无启动失败 |
| F（正式二进制）OMP 暖索引点击校验，harness3 | 通过；`session_hash_ok=true`，点击→详情可见 54.1 ms，会话哈希 `c65de6750cffe0bc` |
| G（`ACLIV.app`）OMP 暖索引点击校验，`open -n -a` | 通过；`session_hash_ok=true`，点击→详情可见 70.5 ms，同一会话哈希 |
| 测试期间用户开发版 `ACLIV.app`（pid 54750） | 未被触碰，仍在运行 |

## 9. 复现资料与代码变更

- 实验 crate：`/tmp/acliv-formal/gpui-bench`（`bench-a` 为 A，`bench-kit b|c|d|e` 为 B–E）
- 外部启动/检测器：`/tmp/acliv-formal/harness3.swift`（统一 boot 时钟、目标进程窗口门控、200 ms 基线静置、ScreenCaptureKit + 可选点击）
- 运行编排与原始数据：`/tmp/acliv-formal/bench.py`、`/tmp/acliv-formal/bench/runs.jsonl`、`/tmp/acliv-formal/bench/shots/{A..G}/list.png`
- 正式二进制：`target/release/acliv`，SHA-256 `44487aab060e8fb0b71868921fdce17e1a1522f333ad562e965d19e02fd6c1a0`
- 打包产物：`/tmp/acliv-formal/pkg-current/ACLIV.app`（与上面二进制相同哈希）
- 实验二进制：`target/release/bench-a`（11 MB，`be7effe3…`）、`target/release/bench-kit`（17 MB，`0967c19d…`）
- 本轮生产代码改动：
  - `src/perf.rs`：每条 perf 日志追加 `boot_ms`（macOS `CLOCK_UPTIME_RAW`），支持外部启动器与内部阶段的统一单调时间轴；
  - `src/main.rs`：在创建 GPUI `Application` 后记录 `application_created`。
