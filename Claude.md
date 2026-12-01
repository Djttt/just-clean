下面我按照一个真正准备立项、开发和后续商业化的软件项目来设计，而不只是做一份功能介绍。

项目暂定名称：SpacePilot AI（智能磁盘管家）

核心定位：面向 macOS 和 Windows 的 AI 跨平台磁盘空间管理软件，使用 Flutter 构建统一交互界面，Rust 构建高性能文件扫描与安全清理引擎，通过本地小模型和云端大模型实现智能文件分析、清理策略推荐和自然语言交互。

我建议采用一个重要的产品原则：

先解决磁盘空间问题，再解决用户不知道哪些文件可以删除的问题。

因此，第一版必须先具备稳定的扫描、分析、安全确认和恢复能力，AI 是增强层，而不是整个软件的运行前提。
SpacePilot AI
Intelligent Storage Management

产品方案 V1.0









arkenage.com


双平台

macOS / Windows

混合 AI

本地 + 云端

安全优先

确认、隔离、恢复



一、产品需求文档（PRD）
1.1 产品目标
产品解决的问题
普通用户：
- 不知道磁盘空间被什么文件占用了。
- 不知道哪些缓存可以删除。
- 下载目录堆积了大量文件。
- 重复照片、视频和压缩包占据空间。
- 担心删除错误文件导致软件无法运行。
- 不知道如何清理 macOS 和 Windows 的系统垃圾。
开发者：
- Docker 镜像和构建缓存占用大量空间。
- npm、pnpm、pip、uv 等依赖缓存持续增长。
- IDE 索引和编译缓存占用空间。
- 本地 LLM 模型、量化模型和数据集占据大量磁盘。
- Git 仓库、虚拟环境和构建产物难以区分。
- 不清楚哪些开发资源可以重新生成。
产品目标
指标	MVP 目标
首次扫描	5 分钟内完成典型用户目录扫描
扫描覆盖率	覆盖用户授权的主要目录
重复文件识别	基于内容哈希准确识别
扫描稳定性	支持暂停、继续和取消
清理安全性	所有清理操作可追踪
文件恢复	隔离区支持恢复
AI 响应	支持本地分析和云端分析
离线能力	不联网也能完成基础扫描与清理

这里的扫描时间是产品验收目标，需要通过不同硬件、文件数量和磁盘类型的基准测试验证，不能作为所有电脑的性能承诺。
1.2 用户角色










普通用户

关注：释放空间、清理简单、操作安全、不需要理解文件系统。













开发者

关注：Docker、开发缓存、模型文件、构建产物、项目依赖和大型数据集。



1.3 功能范围
建议划分为四个版本。
模块	MVP	V1.1	V2.0
磁盘空间分析	必做		
大文件扫描	必做		
缓存识别	必做		
重复文件识别	必做		
安全清理及恢复	必做		
AI 文件解释	必做		
本地 AI	基础版		
云端 AI	基础版		
图片相似识别		计划	
Docker 专项清理		计划	
模型文件管理		计划	
AI 自动清理计划			计划
定期空间管理			计划

MVP 必须控制范围。 不建议第一版就做注册登录、云端文件同步、自动删除、图片视觉模型和完整的开发者插件生态。
1.4 功能需求详细说明
F01：磁盘空间分析
P0
用户打开软件后进入首页。

展示：
- 当前磁盘及分区。
- 总容量。
- 已使用容量。
- 剩余容量。
- 文件系统信息。
- 空间占用分类。
- 最近一次扫描时间。
支持选择扫描范围：
1. 用户主目录。
2. 下载目录。
3. 桌面。
4. 文档目录。
5. 指定磁盘或文件夹。
首次运行时，通过引导让用户授权目录访问权限。

注意：不要默认扫描所有系统目录。先以用户授权范围为主，系统目录只通过明确的系统适配器读取可安全分析的信息。
F02：智能文件扫描
P0
扫描引擎需要支持：
扫描类型	识别方法
大文件	文件大小
临时文件	文件特征 + 规则
缓存	应用目录 + 缓存规则
重复文件	文件大小预筛选 + SHA-256
旧安装包	文件格式 + 路径规则
开发缓存	工具目录 + 规则
未使用文件	时间、路径、文件关系等多因素

扫描状态：
- 等待中。
- 扫描中。
- 暂停。
- 已取消。
- 扫描完成。
- 扫描失败。
每个扫描任务支持增量更新，避免每次启动软件都重新计算所有文件哈希。
F03：AI 智能分析
P0
AI 主要解决传统规则引擎难以理解的问题。

例如：

用户发现：

/Users/user/Library/Caches/某应用/

占用了 12 GB。

传统工具只知道这个目录很大。

AI 可以结合应用规则、文件特征和已知清理机制，解释：
- 这是哪个应用的数据。
- 可能有什么用途。
- 是否可以重新生成。
- 清理后可能有什么影响。
- 建议使用什么清理方式。
输出必须结构化：
{
  "category": "application_cache",
  "risk_level": "low",
  "recommendation": "review_and_clean",
  "reason": "该目录包含应用生成的缓存数据",
  "possible_impact": "下次使用应用时可能重新生成",
  "requires_confirmation": true
}


这里的 risk_level 和 recommendation 只是 AI 的分析结果，最终是否允许清理必须由本地安全规则引擎决定。
F04：重复文件管理
P0
提供三个视图：
- 完全重复文件。
- 相似文件（后续版本）。
- 重复文件集合。
重复文件算法：
1. 文件大小预筛选。
2. 对候选文件计算 SHA-256。
3. 按哈希值分组。
4. 展示重复组。
5. 用户选择保留副本。
6. 对其他副本进行隔离处理。
绝不能默认选择最新文件之外的所有文件进行删除。用户需要能够看到路径、修改时间和文件来源。
F05：大文件分析
P0
提供：
- Top 100 大文件。
- 按文件类型排序。
- 按目录排序。
- 按修改时间排序。
- 文件占用空间分布。
- 直接打开文件所在目录。
开发者模式可以显示：
- Docker 数据。
- 模型权重。
- Python 虚拟环境。
- Node.js 依赖。
- 编译缓存。
- 数据集。
F06：安全清理
P0
这是最高优先级模块。

清理流程：
1. 用户选择待清理项目
2. 检查文件是否仍存在、是否发生变化
3. 本地策略引擎检查风险和权限
4. 显示预计释放空间及可能影响
5. 用户明确确认
6. 移动到隔离区或使用受支持的应用清理机制
7. 验证结果，记录操作日志

有几个特殊约束：
- 系统文件、用户文档、数据库和密钥默认禁止自动清理。
- 符号链接不能跟随扫描边界之外的路径。
- 清理前重新验证文件身份和属性。
- 不允许通过文件名匹配就执行删除。
- 不允许将不可恢复的操作伪装成可撤销操作。
- 不能保证恢复时必须诚实告知用户，例如文件被外部程序修改或磁盘损坏。
F07：AI 对话助手
P1，建议 MVP 提供基础版
提供自然语言交互：
- 帮我释放 20 GB。
- 哪些文件占用了最多空间？
- 分析一下我的 Docker 空间。
- 找出可能可以删除的旧安装包。
- 为什么我的磁盘越来越满？
AI 通过工具调用扫描引擎，不直接接触文件系统写操作。

例如：
用户：
帮我释放 20GB，不要影响我的开发环境。

Agent：
1. 扫描授权目录。
2. 识别缓存、安装包、大文件。
3. 过滤项目源码、数据库、模型文件等重要资源。
4. 汇总低风险候选。
5. 生成清理计划。
6. 用户确认后执行。


二、核心产品交互流程
我建议采用五步闭环：
从打开软件到释放空间
01 · 磁盘概览
首页

128.6 GB
示例：建议检查的可释放空间


点击开始智能扫描


02 · 扫描过程

文件分析、缓存识别、重复检测、大文件统计。


03 · AI 分析

展示文件用途、占用空间、风险和清理理由。


04 · 清理确认

用户勾选需要清理的项目，查看预计释放空间。


05 · 清理完成

显示实际释放空间、操作记录和可恢复文件。


三、系统架构设计
架构上我建议采用：

Flutter UI + Rust Core + Python/ONNX AI Runtime + 可选云端 LLM。

但需要注意：Python 不应该成为桌面软件运行的必要依赖。第一版可以用 ONNX Runtime 的原生接口运行模型，Python 仅用于模型实验、训练和离线评估。
3.1 总体架构
Flutter Application

UI · 状态管理 · 用户交互 · 页面路由


Application Service Layer

扫描任务调度 · 清理计划 · AI 会话 · 用户权限


Rust Core Engine
Storage Scanner

File Metadata

Hash & Dedup

Rule Engine

Safe Cleaner

Quarantine Manager

Platform Adapter

SQLite Repository




Local AI

ONNX Runtime

本地分类、Embedding、Rerank、模型推理

Cloud AI

LLM API

复杂语义理解、Agent、自然语言交互



Platform Native APIs

macOS Foundation / Windows Win32 / Recycle Bin / Trash


3.2 模块职责
模块	职责	技术
Flutter UI	页面、交互、状态	Flutter / Riverpod
App Service	业务流程和任务编排	Dart
Scanner	目录扫描和文件元数据	Rust
Analyzer	文件分类、占用分析	Rust
Dedup	重复文件识别	Rust + SHA-256
Rule Engine	安全规则和清理资格	Rust
Cleaner	清理执行	Rust + Native API
Quarantine	文件隔离与恢复	Rust
AI Runtime	本地模型推理	ONNX Runtime
AI Agent	云端模型和工具编排	Dart 或 Rust
Repository	数据存储	SQLite

3.3 Flutter 与 Rust 通信
推荐采用 Flutter FFI，不建议把所有扫描操作都通过 HTTP 服务完成。

理由：
- 不需要启动独立本地服务。
- 不需要管理本地端口。
- 减少进程间通信开销。
- 方便打包和部署。
- Rust 可以直接提供统一核心 API。
通信分成两种：

命令接口：
abstract interface class DiskCleanerCore {
  Future<String> startScan(ScanConfig config);

  Future<void> pauseScan(String taskId);

  Future<void> resumeScan(String taskId);

  Future<void> cancelScan(String taskId);

  Future<ScanResult> getScanResult(String taskId);

  Future<CleanupPlan> createCleanupPlan(
    List<String> candidateIds,
  );

  Future<CleanupResult> executeCleanup(
    String planId,
    String confirmationToken,
  );

  Future<void> restoreQuarantinedFile(String itemId);
}


事件接口：

扫描进度、发现文件、扫描完成等属于持续事件，不建议每扫描一个文件就调用一次 Flutter FFI。

建议：
- Rust 使用 Tokio 管理任务。
- 事件按批次聚合。
- 使用 Stream、事件通道或原生回调向 Flutter 发送进度。
- 每 100～300ms 更新一次 UI。
- 大量文件元数据写入 SQLite 时使用批量事务。
3.4 扫描引擎设计
扫描引擎是最重要的底层组件。

推荐使用生产者-消费者架构：
目录遍历器

WalkDir / 自定义遍历器


Metadata

文件属性

Classifier

类型识别

Filter

安全过滤



Bounded Async Channel

限流、背压、取消控制


批量数据库写入

SQLite Transaction


扫描需要处理以下边界情况：
1. 权限不足的文件。
2. 正在被其他程序使用的文件。
3. 符号链接和循环目录。
4. 网络挂载磁盘。
5. 文件扫描过程中被修改。
6. 超长路径和特殊文件名。
7. Windows Junction、Reparse Point。
8. macOS 权限受限目录。
9. 硬链接。
10. 休眠、拔出或断开的外接磁盘。
建议每个扫描任务具有独立的 scan_id，支持取消和状态恢复。

扫描时不要读取所有文件内容。普通文件只读取元数据，只有重复文件检测和特定分析任务才需要读取文件内容。
3.5 文件扫描与哈希策略
不要对几百万个文件直接进行完整 SHA-256。

采用分层策略：
第一层：文件元数据
    ↓
按文件大小分组
    ↓
筛选存在多个相同大小文件的组
    ↓
计算小块内容指纹（可选）
    ↓
完整 SHA-256
    ↓
建立重复文件组


扫描优化：
- 文件大小不同，直接排除。
- 单个文件没有重复候选，不计算哈希。
- 已计算过且文件未发生变化的哈希可复用。
- 大文件哈希采用流式读取。
- 对系统繁忙和低电量设备降低扫描并发度。
另外，文件哈希只是识别相同内容的工具，不代表这个文件就可以删除。
3.6 清理安全架构
这里建议采用独立的 SafeCleaner 模块。

清理计划和实际执行必须分离。
CleanupCandidate
      ↓
Policy Engine
      ↓
Cleanup Plan
      ↓
User Confirmation
      ↓
Revalidate File Identity
      ↓
Quarantine / Native Cleanup
      ↓
Verify & Audit


最重要的设计：AI 没有删除文件的权限。

建议执行器只接受本地策略引擎签发的清理计划，并对以下信息进行验证：
- 文件真实路径。
- 文件身份标识（平台支持时）。
- 文件大小和修改时间。
- 所属扫描任务。
- 用户授权范围。
- 清理规则版本。
- 清理方式。
- 用户确认状态。
在 macOS 上，使用系统 Trash 机制；Windows 使用回收站机制。对于需要隔离保存的文件，必须记录原始位置、目标位置和恢复状态。

不要自行递归删除用户目录来模拟回收站。

四、AI 系统设计
4.1 混合 AI 架构
我建议分成三个层次：
层级	模块	作用
L1	规则引擎	确定文件类型和风险
L2	本地 AI	文件分类、语义分析
L3	云端 LLM	复杂分析和 Agent

本地 AI 应该优先解决低成本、隐私敏感、需要离线执行的任务。

云端 AI 用于用户主动发起的复杂分析，不需要上传整个磁盘扫描结果。
4.2 本地 AI 模型选型
这里不建议一开始就使用大型语言模型。

建议：
能力	推荐方案	用途
文件分类	规则 + 小型分类模型	识别文件类型
文本 Embedding	小型多语言 Embedding	文件内容语义分析
图片相似	pHash	重复图片
文件语义分类	小型 ONNX 模型	辅助分类
本地自然语言	0.6B～1.5B 级模型（可选）	简单指令理解
云端 Agent	高能力 LLM	复杂分析

我建议将本地小模型设计为可选下载组件，而不是软件安装包的一部分。

这样可以控制安装体积。

对于普通用户，基础清理不需要加载任何大模型。
4.3 云端 AI Agent
推荐采用工具调用方式。

Agent 只能使用只读扫描工具和清理计划生成工具。

工具设计：
get_disk_overview()
scan_directory(path, filters)
get_large_files(limit, min_size)
get_duplicate_groups()
get_cache_candidates()
analyze_file_metadata(file_ids)
get_cleanup_candidates()
create_cleanup_plan(candidate_ids)


注意：不要提供 delete_file(path) 这种可以被 LLM 任意调用的工具。

执行清理只能通过独立的本地确认流程。
Agent 工作流程
#chatgpt-mermaid-_r_10c_{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;fill:rgb(237, 237, 237);}@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}@keyframes dash{to{stroke-dashoffset:0;}}#chatgpt-mermaid-_r_10c_ .edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-_r_10c_ .edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-_r_10c_ .error-icon{fill:rgb(48, 48, 48);}#chatgpt-mermaid-_r_10c_ .error-text{fill:rgb(237, 237, 237);stroke:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .edge-thickness-normal{stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .edge-thickness-thick{stroke-width:3.5px;}#chatgpt-mermaid-_r_10c_ .edge-pattern-solid{stroke-dasharray:0;}#chatgpt-mermaid-_r_10c_ .edge-thickness-invisible{stroke-width:0;fill:none;}#chatgpt-mermaid-_r_10c_ .edge-pattern-dashed{stroke-dasharray:3;}#chatgpt-mermaid-_r_10c_ .edge-pattern-dotted{stroke-dasharray:2;}#chatgpt-mermaid-_r_10c_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10c_ .marker.cross{stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10c_ svg{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;}#chatgpt-mermaid-_r_10c_ p{margin:0;}#chatgpt-mermaid-_r_10c_ .label{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";color:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .cluster-label text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .cluster-label span{color:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .cluster-label span p{background-color:transparent;}#chatgpt-mermaid-_r_10c_ .label text,#chatgpt-mermaid-_r_10c_ span{fill:rgb(237, 237, 237);color:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .node rect,#chatgpt-mermaid-_r_10c_ .node circle,#chatgpt-mermaid-_r_10c_ .node ellipse,#chatgpt-mermaid-_r_10c_ .node polygon,#chatgpt-mermaid-_r_10c_ .node path{fill:rgb(52, 24, 11);stroke:rgb(172, 79, 35);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .rough-node .label text,#chatgpt-mermaid-_r_10c_ .node .label text,#chatgpt-mermaid-_r_10c_ .image-shape .label,#chatgpt-mermaid-_r_10c_ .icon-shape .label{text-anchor:middle;}#chatgpt-mermaid-_r_10c_ .node .katex path{fill:#000;stroke:#000;stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .rough-node .label,#chatgpt-mermaid-_r_10c_ .node .label,#chatgpt-mermaid-_r_10c_ .image-shape .label,#chatgpt-mermaid-_r_10c_ .icon-shape .label{text-align:center;}#chatgpt-mermaid-_r_10c_ .node.clickable{cursor:pointer;}#chatgpt-mermaid-_r_10c_ .root .anchor path{fill:rgb(175, 175, 175)!important;stroke-width:0;stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10c_ .arrowheadPath{fill:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10c_ .edgePath .path{stroke:rgb(175, 175, 175);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .flowchart-link{stroke:rgb(175, 175, 175);fill:none;}#chatgpt-mermaid-_r_10c_ .edgeLabel{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-_r_10c_ .edgeLabel p{background-color:rgb(0, 0, 0);}#chatgpt-mermaid-_r_10c_ .edgeLabel rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-_r_10c_ .labelBkg{background-color:rgba(0, 0, 0, 0.5);}#chatgpt-mermaid-_r_10c_ .cluster rect{fill:rgb(48, 48, 48);stroke:rgba(255, 255, 255, 0.15);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .cluster text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ .cluster span{color:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:12px;background:rgb(48, 48, 48);border:1px solid rgba(255, 255, 255, 0.15);border-radius:2px;pointer-events:none;z-index:100;}#chatgpt-mermaid-_r_10c_ .flowchartTitleText{text-anchor:middle;font-size:18px;fill:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10c_ rect.text{fill:none;stroke-width:0;}#chatgpt-mermaid-_r_10c_ .icon-shape,#chatgpt-mermaid-_r_10c_ .image-shape{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-_r_10c_ .icon-shape p,#chatgpt-mermaid-_r_10c_ .image-shape p{background-color:rgb(0, 0, 0);padding:2px;}#chatgpt-mermaid-_r_10c_ .icon-shape .label rect,#chatgpt-mermaid-_r_10c_ .image-shape .label rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-_r_10c_ .label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}#chatgpt-mermaid-_r_10c_ .node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert;}#chatgpt-mermaid-_r_10c_ .node .neo-node{stroke:rgb(172, 79, 35);}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node rect,#chatgpt-mermaid-_r_10c_ [data-look="neo"].cluster rect,#chatgpt-mermaid-_r_10c_ [data-look="neo"].node polygon{stroke:url(#chatgpt-mermaid-_r_10c_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10c_ [data-look="neo"].swimlane.cluster rect{filter:none;}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node path{stroke:url(#chatgpt-mermaid-_r_10c_-gradient);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node .outer-path{filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node .neo-line path{stroke:rgb(172, 79, 35);filter:none;}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node circle{stroke:url(#chatgpt-mermaid-_r_10c_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10c_ [data-look="neo"].node circle .state-start{fill:#000000;}#chatgpt-mermaid-_r_10c_ [data-look="neo"].icon-shape .icon{fill:url(#chatgpt-mermaid-_r_10c_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10c_ [data-look="neo"].icon-shape .icon-neo path{stroke:url(#chatgpt-mermaid-_r_10c_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10c_ .node text{font-size:14px;font-weight:600;letter-spacing:normal;fill:rgb(255, 183, 144);}#chatgpt-mermaid-_r_10c_ .edgeLabels text{font-size:13px;font-weight:600;letter-spacing:-0.08px;fill:rgb(255, 183, 144);}#chatgpt-mermaid-_r_10c_ .node tspan[font-weight="normal"],#chatgpt-mermaid-_r_10c_ .edgeLabels tspan[font-weight="normal"]{font-weight:600;}#chatgpt-mermaid-_r_10c_ .edgeLabel .label rect{opacity:1;rx:13px;ry:13px;fill:rgb(40, 17, 5);stroke:rgb(92, 56, 31);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .node rect,#chatgpt-mermaid-_r_10c_ .node circle,#chatgpt-mermaid-_r_10c_ .node ellipse,#chatgpt-mermaid-_r_10c_ .node polygon,#chatgpt-mermaid-_r_10c_ .node path{fill:rgb(74, 34, 6);stroke:rgba(255, 255, 255, 0.1);stroke-width:1px;}#chatgpt-mermaid-_r_10c_ .node rect{rx:16px;ry:16px;}#chatgpt-mermaid-_r_10c_ .mermaid-decision .label-container{fill:rgb(40, 17, 5);stroke:rgb(92, 56, 31);stroke-dasharray:2,2;}#chatgpt-mermaid-_r_10c_ .edgePaths .flowchart-link{stroke:rgb(175, 175, 175);stroke-width:1px;stroke-linecap:round;stroke-linejoin:round;}#chatgpt-mermaid-_r_10c_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10c_ :root{--mermaid-font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";}用户自然语言请求LLM 意图理解任务规划调用本地只读工具扫描结果本地规则引擎过滤LLM 生成分析报告本地生成清理计划用户确认安全执行器验证与审计





4.4 隐私设计
这是产品需要明确向用户承诺的部分。

默认原则：
- 文件扫描全部在本地执行。
- 文件路径默认不上传云端。
- 文件内容默认不上传云端。
- AI 只接收完成任务所需的最少元数据。
- 云端分析必须有明确提示。
- API Key 使用系统安全凭据存储。
- 用户可以关闭云端 AI。
- 本地 AI 可独立工作。
例如，发送给云端的内容不应该是：
/Users/xxx/Company/Project/secret_project/config.json


而应该优先抽象为：
{
  "file_type": "json",
  "size_bytes": 104857600,
  "directory_category": "development_cache",
  "extension": ".json",
  "modified_days_ago": 120
}


如果文件名或路径确实有助于分析，必须先得到用户授权，并进行必要的敏感信息处理。

五、数据库 Schema 设计
数据库采用 SQLite。

我建议数据库分为六个领域：
1. 磁盘与目录。
2. 文件索引。
3. 扫描任务。
4. 清理建议。
5. 清理执行。
6. AI 分析。
5.1 ER 关系设计
#chatgpt-mermaid-_r_10m_{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;fill:rgb(237, 237, 237);}@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}@keyframes dash{to{stroke-dashoffset:0;}}#chatgpt-mermaid-_r_10m_ .edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-_r_10m_ .edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-_r_10m_ .error-icon{fill:rgb(48, 48, 48);}#chatgpt-mermaid-_r_10m_ .error-text{fill:rgb(237, 237, 237);stroke:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10m_ .edge-thickness-normal{stroke-width:1px;}#chatgpt-mermaid-_r_10m_ .edge-thickness-thick{stroke-width:3.5px;}#chatgpt-mermaid-_r_10m_ .edge-pattern-solid{stroke-dasharray:0;}#chatgpt-mermaid-_r_10m_ .edge-thickness-invisible{stroke-width:0;fill:none;}#chatgpt-mermaid-_r_10m_ .edge-pattern-dashed{stroke-dasharray:3;}#chatgpt-mermaid-_r_10m_ .edge-pattern-dotted{stroke-dasharray:2;}#chatgpt-mermaid-_r_10m_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10m_ .marker.cross{stroke:rgb(175, 175, 175);}#chatgpt-mermaid-_r_10m_ svg{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;}#chatgpt-mermaid-_r_10m_ p{margin:0;}#chatgpt-mermaid-_r_10m_ .entityBox{fill:rgb(52, 24, 11);stroke:rgb(172, 79, 35);}#chatgpt-mermaid-_r_10m_ .relationshipLabelBox{fill:rgb(48, 48, 48);opacity:0.7;background-color:rgb(48, 48, 48);}#chatgpt-mermaid-_r_10m_ .relationshipLabelBox rect{opacity:0.5;}#chatgpt-mermaid-_r_10m_ .labelBkg{background-color:rgba(48, 48, 48, 0.5);}#chatgpt-mermaid-_r_10m_ .edgeLabel{background-color:rgb(0, 0, 0);}#chatgpt-mermaid-_r_10m_ .edgeLabel .label rect{fill:rgb(0, 0, 0);}#chatgpt-mermaid-_r_10m_ .edgeLabel .label text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10m_ .edgeLabel .label{fill:rgb(172, 79, 35);font-size:14px;}#chatgpt-mermaid-_r_10m_ .label{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";color:rgb(237, 237, 237);}#chatgpt-mermaid-_r_10m_ .edge-pattern-dashed{stroke-dasharray:8,8;}#chatgpt-mermaid-_r_10m_ .node rect,#chatgpt-mermaid-_r_10m_ .node circle,#chatgpt-mermaid-_r_10m_ .node ellipse,#chatgpt-mermaid-_r_10m_ .node polygon{fill:rgb(52, 24, 11);stroke:rgb(172, 79, 35);stroke-width:1px;}#chatgpt-mermaid-_r_10m_ .relationshipLine{stroke:rgb(175, 175, 175);stroke-width:1px;fill:none;}#chatgpt-mermaid-_r_10m_ .marker{fill:none!important;stroke:rgb(175, 175, 175)!important;stroke-width:1;}#chatgpt-mermaid-_r_10m_ [data-look=neo].labelBkg{background-color:rgba(48, 48, 48, 0.5);}#chatgpt-mermaid-_r_10m_ .node .neo-node{stroke:rgb(172, 79, 35);}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node rect,#chatgpt-mermaid-_r_10m_ [data-look="neo"].cluster rect,#chatgpt-mermaid-_r_10m_ [data-look="neo"].node polygon{stroke:url(#chatgpt-mermaid-_r_10m_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10m_ [data-look="neo"].swimlane.cluster rect{filter:none;}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node path{stroke:url(#chatgpt-mermaid-_r_10m_-gradient);stroke-width:1px;}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node .outer-path{filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node .neo-line path{stroke:rgb(172, 79, 35);filter:none;}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node circle{stroke:url(#chatgpt-mermaid-_r_10m_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10m_ [data-look="neo"].node circle .state-start{fill:#000000;}#chatgpt-mermaid-_r_10m_ [data-look="neo"].icon-shape .icon{fill:url(#chatgpt-mermaid-_r_10m_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10m_ [data-look="neo"].icon-shape .icon-neo path{stroke:url(#chatgpt-mermaid-_r_10m_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-_r_10m_ :root{--mermaid-font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";}DISKSSCAN_TASKSFILE_ENTRIESCLEANUP_CANDIDATESCLEANUP_PLANSCLEANUP_PLAN_ITEMSCLEANUP_OPERATIONSQUARANTINE_ITEMSAI_ANALYSESFILE_HASHESDUPLICATE_GROUPSDUPLICATE_MEMBERSscanned_bydiscoverscandidategeneratescontainsselectedexecutescreatesanalyzed_byhashed_bycontainsbelongs_to





5.2 核心表
表名	作用
disks	磁盘信息
scan_tasks	扫描任务
scan_roots	用户授权的扫描目录
file_entries	文件元数据索引
file_hashes	文件内容哈希
duplicate_groups	重复文件组
duplicate_members	重复组成员
cleanup_rules	清理规则
cleanup_candidates	清理候选
cleanup_plans	清理计划
cleanup_plan_items	计划项目
cleanup_operations	清理执行记录
quarantine_items	隔离文件
ai_analyses	AI 分析结果
app_settings	软件设置

5.3 SQL Schema
以下是第一版可直接开始实现的基础 Schema。

PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

-- 1. 磁盘
CREATE TABLE disks (
    id TEXT PRIMARY KEY,
    mount_point TEXT NOT NULL,
    volume_name TEXT,
    filesystem TEXT,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    available_bytes INTEGER NOT NULL DEFAULT 0,
    used_bytes INTEGER NOT NULL DEFAULT 0,
    platform TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 2. 扫描任务
CREATE TABLE scan_tasks (
    id TEXT PRIMARY KEY,
    disk_id TEXT,
    status TEXT NOT NULL,
    scan_type TEXT NOT NULL,
    files_scanned INTEGER DEFAULT 0,
    bytes_scanned INTEGER DEFAULT 0,
    errors_count INTEGER DEFAULT 0,
    started_at INTEGER,
    completed_at INTEGER,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (disk_id) REFERENCES disks(id)
);

-- 3. 授权扫描目录
CREATE TABLE scan_roots (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    root_path TEXT NOT NULL,
    permission_status TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id)
        REFERENCES scan_tasks(id)
);

-- 4. 文件元数据
CREATE TABLE file_entries (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    disk_id TEXT,
    parent_id TEXT,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    extension TEXT,
    mime_type TEXT,
    file_type TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER,
    modified_at INTEGER,
    accessed_at INTEGER,
    file_id TEXT,
    device_id TEXT,
    is_directory INTEGER NOT NULL DEFAULT 0,
    is_symlink INTEGER NOT NULL DEFAULT 0,
    is_hidden INTEGER NOT NULL DEFAULT 0,
    scan_status TEXT NOT NULL DEFAULT 'indexed',
    created_record_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id)
        REFERENCES scan_tasks(id)
);

CREATE INDEX idx_files_scan
ON file_entries(scan_task_id);

CREATE INDEX idx_files_size
ON file_entries(size_bytes DESC);

CREATE INDEX idx_files_type
ON file_entries(file_type);

CREATE INDEX idx_files_path
ON file_entries(path);

-- 5. 文件哈希
CREATE TABLE file_hashes (
    id TEXT PRIMARY KEY,
    file_entry_id TEXT NOT NULL,
    algorithm TEXT NOT NULL,
    hash_value TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    modified_at INTEGER,
    computed_at INTEGER NOT NULL,
    FOREIGN KEY (file_entry_id)
        REFERENCES file_entries(id),
    UNIQUE(file_entry_id, algorithm)
);

CREATE INDEX idx_hash_value
ON file_hashes(algorithm, hash_value);

-- 6. 重复文件组
CREATE TABLE duplicate_groups (
    id TEXT PRIMARY KEY,
    algorithm TEXT NOT NULL,
    hash_value TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    member_count INTEGER NOT NULL,
    total_wasted_bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE duplicate_members (
    id TEXT PRIMARY KEY,
    group_id TEXT NOT NULL,
    file_entry_id TEXT NOT NULL,
    keep_recommended INTEGER DEFAULT 0,
    FOREIGN KEY (group_id)
        REFERENCES duplicate_groups(id),
    FOREIGN KEY (file_entry_id)
        REFERENCES file_entries(id)
);

-- 7. 清理规则
CREATE TABLE cleanup_rules (
    id TEXT PRIMARY KEY,
    rule_name TEXT NOT NULL,
    category TEXT NOT NULL,
    platform TEXT NOT NULL,
    rule_version INTEGER NOT NULL,
    risk_level TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    rule_config_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 8. 清理候选
CREATE TABLE cleanup_candidates (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    file_entry_id TEXT,
    rule_id TEXT,
    category TEXT NOT NULL,
    risk_level TEXT NOT NULL,
    estimated_bytes INTEGER NOT NULL DEFAULT 0,
    recommendation TEXT NOT NULL,
    reason TEXT,
    ai_analysis_id TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at INTEGER NOT NULL,
    FOREIGN KEY (scan_task_id)
        REFERENCES scan_tasks(id),
    FOREIGN KEY (file_entry_id)
        REFERENCES file_entries(id),
    FOREIGN KEY (rule_id)
        REFERENCES cleanup_rules(id)
);

-- 9. 清理计划
CREATE TABLE cleanup_plans (
    id TEXT PRIMARY KEY,
    scan_task_id TEXT NOT NULL,
    status TEXT NOT NULL,
    estimated_bytes INTEGER NOT NULL,
    confirmation_token_hash TEXT,
    created_at INTEGER NOT NULL,
    confirmed_at INTEGER,
    completed_at INTEGER,
    FOREIGN KEY (scan_task_id)
        REFERENCES scan_tasks(id)
);

CREATE TABLE cleanup_plan_items (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL,
    candidate_id TEXT NOT NULL,
    action_type TEXT NOT NULL,
    status TEXT NOT NULL,
    FOREIGN KEY (plan_id)
        REFERENCES cleanup_plans(id),
    FOREIGN KEY (candidate_id)
        REFERENCES cleanup_candidates(id)
);

-- 10. 清理操作
CREATE TABLE cleanup_operations (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL,
    status TEXT NOT NULL,
    operation_type TEXT NOT NULL,
    requested_bytes INTEGER NOT NULL DEFAULT 0,
    actual_bytes INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    started_at INTEGER,
    completed_at INTEGER,
    FOREIGN KEY (plan_id)
        REFERENCES cleanup_plans(id)
);

-- 11. 隔离区
CREATE TABLE quarantine_items (
    id TEXT PRIMARY KEY,
    operation_id TEXT NOT NULL,
    original_path TEXT NOT NULL,
    quarantine_path TEXT,
    file_size INTEGER NOT NULL,
    file_hash TEXT,
    original_file_id TEXT,
    status TEXT NOT NULL,
    quarantined_at INTEGER NOT NULL,
    expires_at INTEGER,
    restored_at INTEGER,
    FOREIGN KEY (operation_id)
        REFERENCES cleanup_operations(id)
);

-- 12. AI 分析
CREATE TABLE ai_analyses (
    id TEXT PRIMARY KEY,
    target_type TEXT NOT NULL,
    target_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    model_name TEXT,
    category TEXT,
    risk_level TEXT,
    recommendation TEXT,
    explanation TEXT,
    confidence REAL,
    input_metadata_json TEXT,
    result_json TEXT,
    created_at INTEGER NOT NULL
);

-- 13. 软件设置
CREATE TABLE app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);



5.4 数据库设计需要进一步注意的事项
上面的 Schema 是 MVP 起点，还需要在实现时补充：
- 所有时间统一采用 UTC Unix 时间戳。
- 路径必须保留原始平台格式，不能随意转换大小写。
- Windows 路径比较与 macOS 路径比较应分别处理。
- 文件索引要考虑硬链接和文件身份变化。
- file_id 应配合设备标识使用，不能假设跨磁盘唯一。
- 文件修改后应废弃旧哈希。
- 清理计划必须绑定扫描结果和规则版本。
- AI 原始输出应限制长度，并进行结构校验。
- 隔离文件需要校验哈希，防止恢复错文件。
另外，建议后续加入 scan_sessions、scan_errors、app_profiles 和 storage_snapshots，用于增量扫描、错误统计、应用识别和磁盘历史趋势。

六、Flutter + Rust 项目目录
建议使用 Monorepo。

不要将 Flutter 和 Rust 代码全部放在一个目录里。核心引擎应该能够独立编译、测试，未来也方便开发 CLI 工具或其他前端。
6.1 项目总目录

spacepilot-ai/
│
├── apps/
│   └── desktop/
│       ├── lib/
│       │   ├── main.dart
│       │   ├── app.dart
│       │   │
│       │   ├── core/
│       │   │   ├── router/
│       │   │   ├── theme/
│       │   │   ├── constants/
│       │   │   ├── errors/
│       │   │   └── services/
│       │   │
│       │   ├── features/
│       │   │   ├── dashboard/
│       │   │   ├── disk_scan/
│       │   │   ├── large_files/
│       │   │   ├── duplicate_files/
│       │   │   ├── cleanup/
│       │   │   ├── quarantine/
│       │   │   ├── ai_assistant/
│       │   │   ├── settings/
│       │   │   └── history/
│       │   │
│       │   ├── data/
│       │   │   ├── repositories/
│       │   │   ├── datasources/
│       │   │   └── models/
│       │   │
│       │   └── shared/
│       │       ├── widgets/
│       │       └── utils/
│       │
│       ├── assets/
│       ├── test/
│       └── pubspec.yaml
│
├── crates/
│   ├── core/
│   │   ├── scanner/
│   │   ├── analyzer/
│   │   ├── duplicate/
│   │   ├── rules/
│   │   ├── cleaner/
│   │   ├── quarantine/
│   │   ├── storage/
│   │   ├── database/
│   │   ├── ai_runtime/
│   │   └── task_manager/
│   │
│   ├── platform/
│   │   ├── platform_common/
│   │   ├── platform_macos/
│   │   └── platform_windows/
│   │
│   ├── ffi/
│   └── cli/
│
├── ai/
│   ├── models/
│   ├── prompts/
│   ├── schemas/
│   ├── evaluation/
│   └── model_configs/
│
├── config/
│   ├── cleanup_rules/
│   │   ├── common/
│   │   ├── macos/
│   │   └── windows/
│   └── file_signatures/
│
├── migrations/
│   ├── 001_initial.sql
│   └── 002_ai_analysis.sql
│
├── scripts/
│   ├── build_macos.sh
│   ├── build_windows.ps1
│   ├── build_rust.sh
│   └── package_models.py
│
├── tests/
│   ├── integration/
│   ├── fixtures/
│   ├── safety/
│   └── benchmark/
│
├── docs/
│   ├── PRD.md
│   ├── ARCHITECTURE.md
│   ├── DATABASE.md
│   ├── SECURITY.md
│   └── DEVELOPMENT.md
│
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
└── LICENSE



6.2 Rust Crate 职责
建议每个 crate 独立职责。
Crate	具体职责
scanner	目录遍历、元数据提取
analyzer	文件分类、目录分析
duplicate	文件哈希和重复分组
rules	风险策略、规则匹配
cleaner	清理计划与执行
quarantine	隔离、恢复
storage	磁盘和空间分析
database	SQLite 数据访问
ai_runtime	本地 ONNX 推理
task_manager	任务生命周期和并发控制
platform_macos	macOS 原生接口
platform_windows	Windows 原生接口
ffi	Dart/Rust 通信
cli	命令行调试工具

推荐使用 Workspace 统一管理：

[workspace]
resolver = "2"
members = [
  "crates/core/scanner",
  "crates/core/analyzer",
  "crates/core/duplicate",
  "crates/core/rules",
  "crates/core/cleaner",
  "crates/core/quarantine",
  "crates/core/storage",
  "crates/core/database",
  "crates/core/ai_runtime",
  "crates/core/task_manager",
  "crates/platform/platform_common",
  "crates/platform/platform_macos",
  "crates/platform/platform_windows",
  "crates/ffi",
  "crates/cli",
]

[workspace.dependencies]
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.32", features = ["bundled"] }
sha2 = "0.10"
walkdir = "2"
uuid = { version = "1", features = ["v4"] }
thiserror = "2"
tracing = "0.1"



版本号仅作为初始依赖建议，实际开发时统一锁定经过测试的版本。
6.3 Flutter 技术栈
建议：
功能	技术
UI	Flutter
状态管理	Riverpod
路由	GoRouter
图表	fl_chart
数据模型	Freezed
JSON	json_serializable
本地设置	shared_preferences
FFI	flutter_rust_bridge
日志	logging
国际化	intl

重点推荐 flutter_rust_bridge，它能减少手工编写 Dart FFI 和 Rust C ABI 代码的工作量。

但需要注意其代码生成版本与 Flutter、Rust 工具链的兼容性，项目初始化时就应建立可重复的代码生成流程。

七、开发任务拆分与里程碑
建议按照 8 个 Sprint 组织开发。以下是一个小型开发团队的初始估算，不代表固定工期。
开发路线图
1. Sprint 0：工程初始化
   基础设施
   Flutter、Rust Workspace、FFI、CI、项目规范。
2. Sprint 1：磁盘扫描
   核心能力
   磁盘信息、目录扫描、文件元数据、进度管理。
3. Sprint 2：文件分析
   核心能力
   大文件、缓存、重复文件、空间统计。
4. Sprint 3：安全清理
   核心能力
   风险规则、清理计划、隔离、恢复。
5. Sprint 4：UI 完整化
   用户体验
   首页、扫描结果、文件管理、清理中心。
6. Sprint 5：AI 接入
   智能化
   本地模型、云端 LLM、结构化输出、Agent 工具。
7. Sprint 6：跨平台适配
   平台验证
   macOS、Windows 权限、回收站、打包。
8. Sprint 7：测试与发布
   发布准备
   安全测试、性能测试、安装包、自动更新。

7.1 Sprint 0：工程初始化
具体任务：
- [ ] 创建 Git 仓库。
- [ ] 初始化 Flutter 桌面项目。
- [ ] 初始化 Rust Workspace。
- [ ] 集成 flutter_rust_bridge。
- [ ] 建立 Dart/Rust 通信测试。
- [ ] 集成 SQLite。
- [ ] 建立统一日志。
- [ ] 配置 GitHub Actions。
- [ ] 配置 macOS 和 Windows 构建环境。
验收：两个平台都可以启动软件，并成功调用 Rust 返回磁盘信息。
7.2 Sprint 1：磁盘扫描引擎
- [ ] 获取磁盘分区。
- [ ] 获取容量信息。
- [ ] 实现目录递归遍历。
- [ ] 实现文件元数据提取。
- [ ] 实现文件类型识别。
- [ ] 实现扫描进度。
- [ ] 实现任务暂停、继续和取消。
- [ ] 实现权限异常处理。
- [ ] 实现扫描结果入库。
验收：能够扫描用户授权目录，正确统计文件数量和空间占用。
7.3 Sprint 2：文件分析引擎
- [ ] 大文件分析。
- [ ] 文件分类统计。
- [ ] 缓存规则系统。
- [ ] SHA-256 哈希。
- [ ] 重复文件分组。
- [ ] 增量扫描。
- [ ] 扫描结果排序。
- [ ] 清理候选生成。
验收：可以发现重复文件和大文件，生成结构化候选列表。
7.4 Sprint 3：安全清理系统
- [ ] 清理风险分级。
- [ ] 禁止目录规则。
- [ ] 文件身份校验。
- [ ] 清理计划生成。
- [ ] 用户确认机制。
- [ ] macOS Trash 适配。
- [ ] Windows Recycle Bin 适配。
- [ ] 隔离区管理。
- [ ] 文件恢复。
- [ ] 操作日志。
验收：清理、恢复和异常中断场景都能通过自动化测试。
7.5 Sprint 4：Flutter UI
- [ ] 首页仪表盘。
- [ ] 磁盘空间图表。
- [ ] 扫描动画和进度。
- [ ] 扫描结果页面。
- [ ] 大文件页面。
- [ ] 重复文件页面。
- [ ] 清理确认弹窗。
- [ ] 清理完成页面。
- [ ] 隔离区页面。
- [ ] 设置页面。
验收：普通用户不看技术文档，也能独立完成一次清理。
7.6 Sprint 5：AI 系统
- [ ] 本地模型加载。
- [ ] ONNX Runtime 推理。
- [ ] 模型下载与版本管理。
- [ ] 本地文件分类。
- [ ] 云端 API 配置。
- [ ] Prompt 管理。
- [ ] Agent 工具注册。
- [ ] AI 结果 Schema 校验。
- [ ] 隐私过滤。
- [ ] AI 分析结果展示。
验收：断网时基础扫描与清理正常；联网时可以进行复杂文件分析。
7.7 Sprint 6～7：发布
- [ ] macOS 签名和公证。
- [ ] Windows 安装包。
- [ ] 安装与卸载测试。
- [ ] 多种文件系统测试。
- [ ] 大文件扫描性能测试。
- [ ] 内存占用测试。
- [ ] 恶意路径和符号链接测试。
- [ ] 清理恢复测试。
- [ ] 用户使用引导。
- [ ] 更新机制。
验收：发布版本具备可安装、可卸载、可升级和可靠恢复的能力。

八、核心安全设计与测试体系
这个产品和普通文件管理器不同，它拥有文件清理能力，因此安全性应该作为独立工程，而不是开发结束后再补充。
8.1 安全等级策略
建议建立一套不可被 AI 覆盖的本地策略。
风险等级	示例	系统行为
SAFE	确认可重新生成的缓存	允许生成清理计划
LOW	临时文件	用户确认后清理
MEDIUM	旧安装包、构建产物	明确展示文件信息并确认
HIGH	个人文档、数据库、项目文件	默认禁止
BLOCKED	系统关键文件、密钥	禁止清理

特别注意：
- 不要仅凭文件名判断安全性。
- 不要仅凭文件修改时间判断文件价值。
- 不要允许 AI 提高文件的安全等级。
- 不要因为用户要求释放 50GB 就降低安全标准。
- 清理计划生成之后，文件发生变化必须重新验证。
8.2 测试体系
建议专门创建 tests/safety/。
测试类型	测试内容
单元测试	哈希、文件分类、规则判断
集成测试	扫描到清理完整流程
跨平台测试	Windows/macOS 文件行为
权限测试	无权限目录
恢复测试	隔离文件恢复
异常测试	清理中途崩溃
并发测试	扫描与文件修改同时发生
性能测试	大量小文件、大型文件
隐私测试	检查云端请求的数据
AI 安全测试	Prompt Injection、越权工具调用

建议特别建立一个虚拟测试文件系统，里面包含：
- 重复文件。
- 特殊字符文件名。
- 超长路径。
- 符号链接。
- 只读文件。
- 大型文件。
- 被占用文件。
- 模拟系统文件。
- 重要文档。
- 模拟恶意文件名和伪造扩展名。
测试程序必须保证不会误操作真实用户文件。
九、MVP 发布验收标准
我建议不要以「功能开发完成」作为发布标准，而是以真实用户能否安全地释放空间作为标准。
SpacePilot AI · MVP 验收清单
验收进度
0/24



1. 基础扫描
[ ] macOS 正常扫描授权目录
[ ] Windows 正常扫描授权目录
[ ] 支持暂停、恢复和取消
[ ] 支持扫描错误提示
[ ] 正确统计文件大小


2. 文件分析
[ ] 正确识别大文件
[ ] SHA-256 识别完全重复文件
[ ] 缓存规则能够更新
[ ] 重复文件组正确计算空间


3. 安全清理
[ ] 重要目录默认禁止清理
[ ] 清理前二次确认
[ ] 清理前验证文件身份
[ ] 支持隔离和恢复
[ ] 操作记录可查询


4. AI 能力
[ ] 本地 AI 可独立运行
[ ] 云端 AI 可以关闭
[ ] 云端数据发送前明确授权
[ ] AI 无法直接删除文件
[ ] 结构化输出经过本地验证


5. 发布质量
[ ] macOS 安装和卸载正常
[ ] Windows 安装和卸载正常
[ ] 扫描异常不导致程序崩溃
[ ] 清理异常有明确提示
[ ] 无未经授权的数据上传

重置验收清单
十、商业化与后续版本规划
虽然第一版重点是 MVP，但架构应该预留商业化空间。

我建议采用免费基础功能 + 高级 AI 功能的模式。
功能	免费版	Pro
磁盘扫描		
大文件分析		
重复文件识别		
安全清理		
文件恢复		
AI 智能分析	基础额度	高级额度
自然语言 Agent	有限体验	完整功能
高级开发者分析	基础	完整
空间趋势报告	基础	完整

这里我有一个建议：不要把基本的安全清理和文件恢复做成付费门槛。这两个是产品可信度的基础。
十一、开发顺序：我建议这样真正开始写代码
如果由我来负责技术架构，我不会首先开发 AI，也不会先做复杂 UI。

我会按照下面的顺序推进：
第一周：建立技术底座
第一优先级
1. Flutter 桌面项目初始化。
2. Rust Workspace 初始化。
3. 集成 flutter_rust_bridge。
4. Rust 获取磁盘信息。
5. Flutter 展示磁盘信息。
6. SQLite 初始化。
   
   第二周：实现真正的扫描引擎
7. Rust 递归目录扫描。
8. 文件元数据采集。
9. 大文件排序。
10. 文件分类。
11. 扫描进度实时更新。
12. 扫描结果入库。
    
    第三周：完成第一条清理闭环
13. 缓存规则。
14. 重复文件检测。
15. 清理候选列表。
16. 安全规则。
17. 用户确认。
18. 隔离与恢复。
    
    第四周：完成可演示版本
19. Flutter 首页。
20. 扫描页面。
21. 文件分析页面。
22. 清理确认页面。
23. 清理报告。
24. macOS + Windows 基础验证。
    
    这是以熟悉技术栈、单人或小团队快速开发为前提的压缩计划，完整跨平台发布还需要后续测试与迭代。

十二、我的最终技术建议
综合考虑产品目标，我会把技术路线固定为：
层次	最终选择
产品形态	Flutter Desktop
首发平台	macOS + Windows
核心引擎	Rust
FFI	flutter_rust_bridge
并发	Tokio
文件遍历	WalkDir / 自定义遍历器
哈希	SHA-256
数据库	SQLite
状态管理	Riverpod
本地推理	ONNX Runtime
云端 AI	OpenAI-compatible API
AI 架构	Tool Calling Agent
安全机制	Policy Engine + Quarantine
开发模式	Monorepo

还有三个架构决策值得提前确定：
1. Rust Core 必须独立于 Flutter。 未来可以直接基于同一引擎开发 CLI、自动化任务或其他桌面前端。
2. 规则引擎必须独立于 AI。 模型升级、云端断网或 API 失效，都不能影响基础清理安全。
3. 本地数据必须优先。 不要为了 AI 分析把整个文件索引上传云端。

十三、下一步：进入工程实施
现在 PRD、架构、Schema 和目录结构已经有了初步方案。接下来最重要的是把设计落成一个真正能运行的项目。

我建议先完成一个技术验证版本：
Phase 1 · 技术验证
建议立即开始

一个可运行的最小闭环
Flutter + Rust + SQLite








chexy.io


第一版只实现五个功能：
- [ ] 获取 macOS / Windows 磁盘信息。
- [ ] 扫描用户指定文件夹。
- [ ] 统计文件大小并找出 Top 100。
- [ ] 识别完全重复文件。
- [ ] 将用户确认的测试文件移入系统回收站。
技术验证成功标准：

Flutter 能调用 Rust，Rust 能扫描文件并写入 SQLite，前端能实时看到结果，并完成安全清理闭环。

建议的 Git 仓库名称

spacepilot-ai
项目技术定位

Cross-platform AI Storage Cleaner

 复制名称

我最推荐的开发策略：先做出一个不依赖 AI、但扫描和清理都可靠的 SpacePilot，再逐步加入本地模型和云端 Agent。

这样即使 AI 模型无法下载、没有网络或者电脑性能较弱，软件仍然是一个完整、好用的磁盘清理产品。