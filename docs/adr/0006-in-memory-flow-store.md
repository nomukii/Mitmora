# ADR-0006 流量存储：内存快照 + 事件广播，由 runtime 注册的记录插件写入

- 状态：已接受
- 日期：2026-12-09
- 相关：NFR-PERF-006、FR-UI、FR-MCP-002、ARCHITECTURE.md §5（mitmora-store、mitmora-runtime）

## 背景

界面、MCP、CLI 都需要读取流量列表和详情，并在流量变化时得到通知。流量数量可能达到十万级，
包体可能很大，内存必须有上限（NFR-PERF-006）。引擎（`mitmora-proxy`）与存储（`mitmora-store`）
同在 L2，互相不能依赖。

## 决策

1. **数据结构**：`FlowStore` 在内存里保存 `Arc<Flow>` 快照。`BTreeMap<序号, FlowId>` 维护创建顺序，
   `HashMap<FlowId, (序号, Arc<Flow>)>` 按 id 查找；同一 id 再次写入时原位替换快照，不改变顺序。
   读取方拿到的是不可变快照，引擎后续修改不会影响已发出的快照。
2. **容量**：默认最多 5 万条或包体合计 1 GiB，超出时从最旧的开始淘汰；单条超过包体上限的流量仍保留
   （至少保留最新一条，便于查看）。
3. **事件**：`tokio::sync::broadcast` 推送 `Added/Updated/Removed/Cleared`。订阅者落后时收到
   `Lagged`，自行用 `list` 全量重拉，存储不为慢订阅者缓存。
4. **写入方式**：不在引擎里定义 `FlowSink` trait。由 `mitmora-runtime` 注册一个“记录插件”
   （实现引擎的 `Addon` trait），在 `request_headers`、`response`、`error` 等钩子把流量快照写入存储。
   这样引擎只暴露一套扩展接口（Addon），存储写入点与插件钩子天然一致，也便于以后把存储换成插件
   （ADR-0010）。
5. **大包体落盘**推迟到 M3 与流式传输一起做：届时 `Body` 增加落盘变体，存储计算内存占用时只计入内存部分。

## 备选方案

- **引擎定义 `FlowSink` trait、存储实现它**（ARCHITECTURE 早期草案）：多一套与 Addon 平行的接口，
  调用时机要单独维护；被记录插件方案取代。
- **SQLite 等嵌入式数据库**：查询能力强，但每次钩子都要序列化，延迟和依赖都更重；会话持久化在 M9
  用流量文件格式解决。
- **`Vec` + 线性查找**：实现简单，但按 id 更新和删除是 O(n)，十万条时不可接受。

## 后果

- 列表分页目前是 O(offset)，过滤和二级索引（主机、状态）随 M4 过滤表达式一起加入。
- 记录插件必须在插件链最后注册，才能看到其他插件修改后的结果；runtime 负责保证这一点。
