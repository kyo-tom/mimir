# Mimir Roadmap

## Token 消耗高的根本原因

看 `agent.py` 的循环：每一轮 LLM 调用都把**完整的消息历史**重新发送，包括所有之前的工具调用结果。一次完整问答可能走 5-6 轮：

```
第1轮: system(~800 tokens) + user + tool定义(~2000 tokens)
第2轮: 第1轮所有内容 + git_clone结果 + git_checkout结果
第3轮: 第2轮所有内容 + list_directory结果
第4轮: 第3轮所有内容 + read_file结果(最多60K chars!)
第5轮: 第4轮所有内容 + search_code结果 + ...
```

`read_file` 一次最多 60K chars（≈15K tokens），读 3 个文件就是 45K tokens，叠加历史后最后几轮每次可能消耗 60K+ tokens。

## 并发隔离的根本原因

`git checkout` 是原地修改工作区的。`code-cache/chunjun/` 是所有人共享的单一目录，A 用户查 v1.12、B 用户查 v1.13，两个 checkout 会互相覆盖，文件读取期间分支可能被切走。

---

## Phase 1 — 稳定性修复（P0，应立即做）

### 1.1 并发隔离：用 `git worktree` 替代原地 checkout

**问题**：`code-cache/project/` 是共享工作区，并发 checkout 互相覆盖。
**方案**：为每个请求用 `git worktree add` 创建独立工作树，会话结束后删除。

```
code-cache/
└── chunjun/           ← bare repo 或主 clone，只做 fetch
    └── worktrees/
        ├── sess_abc_v1.12/   ← 会话 A 的隔离工作区
        └── sess_def_v1.13/   ← 会话 B 的隔离工作区
```

- `git worktree` 复用 object store，磁盘占用远小于完整 clone
- 会话结束（WebSocket 断开）时 `git worktree remove` 清理

### 1.2 磁盘管理：code-cache 无限增长

**问题**：clone 后从不清理，长期运行磁盘会被撑满。
**方案**：
- worktree 在会话结束时强制清理
- 主 clone 记录最后访问时间，超过 N 天未使用的项目定时清理
- 启动时检查磁盘剩余空间，不足时拒绝新 clone

### 1.3 Git 操作的错误恢复

**问题**：网络中断导致 clone 到一半，下次启动遇到损坏的仓库，`git fetch` 报错后无法自愈。
**方案**：检测到仓库损坏时（`.git` 存在但 fetch 失败）自动删除重新 clone；clone 用临时目录，成功后再 rename。

---

## Phase 2 — Token 消耗优化（P1，核心竞争力）

### 2.1 工具结果不进历史（最有效）

**问题**：所有工具结果累积在 `messages` 里反复发送。
**方案**：工具结果用完即丢，只保留 LLM 的决策过程，不保留原始返回内容。Anthropic API 支持 `cache_control` 标记哪些内容不计费重复发送。

实际上对于单次问答场景，甚至可以更激进：工具结果只注入一次，之后从 messages 中裁剪掉大体积的 tool_result，只保留摘要。

### 2.2 用 `run_shell` 替代僵硬的文件工具

**问题**：现有三个工具（`list_directory`、`read_file`、`search_code`）是对 shell 命令的手工封装，能力有限：

| 现有工具 | 等价命令 | 局限 |
|---------|---------|------|
| `read_file` | `cat file` | 只能整文件读，不能按行范围 |
| `search_code` | `grep -rn -E` | 没有上下文行（`-A/-B/-C`），不能组合 |
| `list_directory` | `ls` | 不能递归、不能按类型过滤 |

LLM 想做 `grep -rn "JdbcDialect" --include="*.java" -A 5 | head -40` 这种事，现在根本表达不了。

**方案**：保留 git 系列工具，用一个 `run_shell` 工具替换上述三个。工作目录锁定在仓库根目录，LLM 可自由使用 Linux 工具：

```bash
grep -rn "jdbcUrl" --include="*.java" -B2 -A5
find . -name "*.java" -path "*/connector/jdbc/*"
sed -n '120,180p' src/main/java/Foo.java
awk '/class JdbcDialect/,/^}/' src/Foo.java
cat -n src/Foo.java | head -60
wc -l $(find . -name "*.java") | sort -rn | head -20
```

LLM 本来就在大量 shell 命令上训练过，工具换成这个后能自然地选用最合适的命令，定位更精准，token 消耗更低。

**安全边界**：
- `cwd` 强制为 repo 路径，无法逃逸到其他目录
- 拦截写操作关键字（`>`、`>>`、`rm`、`git commit`、`chmod`、`sudo` 等）
- 输出截断在 ~8K chars，防止单次工具结果把上下文塞满
- 超时 30s

### 2.3 代码索引 + 向量检索（中期）

**问题**：Agent 靠 grep + 反复读文件定位答案，每次都要多轮 LLM 调用。
**方案**：
- 项目 checkout 后离线构建索引（函数/类/符号级别）
- 问题先经向量检索找到相关代码片段，直接注入第一轮 LLM 调用
- 理想情况下 1-2 轮就能回答，token 减少 70% 以上
- 工具：`tree-sitter`（语法感知分块）+ `sqlite-vec` 或本地 embedding

### 2.4 提示词优化

当前 system prompt 说 "Be thorough"，实际上在鼓励 LLM 多读文件。改为明确的 token 效率指引：
- 优先用精准命令定位，再确认，不要整文件读取
- 找到答案立即回答，不要"为了全面"继续探索

### 2.5 同版本问答缓存

**问题**：同一个项目+版本被多人反复问，每次都重新跑 agent。
**方案**：对 `(project, git_ref, question_hash)` 做语义缓存，相似问题直接返回缓存答案，可选 TTL（版本稳定后答案不变）。

---

## Phase 3 — 产品功能完善（P2）

### 3.1 多轮对话（Follow-up）

**问题**：每次问题都是新会话，无法追问"那这个参数在哪里用到的？"
**方案**：WebSocket 会话内保留对话上下文，支持用户继续追问。前端增加清空对话按钮。

### 3.2 HTTPS 仓库支持

**问题**：目前只管理 SSH 密钥，公司内部混用 HTTPS 的场景无法处理。
**方案**：支持 `projects.yml` 中配置 HTTP 凭据（通过 `git credential` 或 token），或从环境变量注入。

### 3.3 Clone 进度实时推送

**问题**：大仓库 clone 需要几分钟，前端完全没有反馈，用户不知道是挂了还是在跑。
**方案**：`git clone --progress` 的 stderr 是实时输出的，解析后通过 WebSocket 推送 `{"type": "progress", "text": "Receiving objects: 45%"}` 到前端。

### 3.4 访问控制

**问题**：服务暴露后任何人都能查任意仓库，也能消耗大量 API token。
**方案**：
- 基础：配置白名单 IP 或简单 API Token 认证
- 进阶：对接 SSO，按用户记录 token 消耗

### 3.5 问答历史记录

**问题**：答案问完就消失，下次同样的问题要重新问。
**方案**：
- 本地 SQLite 存储问答历史 `(project, ref, question, answer, timestamp)`
- 前端展示历史记录，支持搜索
- 可选：相同问题直接展示历史答案（配合 2.6 的缓存）

---

## Phase 4 — 工程化（P3）

### 4.1 可观测性

- 结构化日志（每次问答记录：项目、版本、耗时、token 消耗、工具调用次数）
- 关键指标暴露：`/metrics` 端点，供 Prometheus 采集
- 异常报警：LLM 调用失败、token 超限、git 操作超时

### 4.2 容器化部署

- `Dockerfile` + `docker-compose.yml`
- 健康检查端点 `GET /health`
- 环境变量通过 docker secrets 注入，不挂载 `.env` 文件

### 4.3 限流与配额

- 全局并发 clone 限制（避免同时 N 个大仓库 clone 把带宽打满）
- 按用户/IP 的 token 消耗配额
- 请求队列：clone 任务排队，不允许无限并发

---

## 优先级总结

| 优先级 | 项目 | 收益 | 难度 |
|--------|------|------|------|
| P0 | git worktree 并发隔离 | 消除数据竞争 | 中 |
| P0 | git 错误恢复 | 服务稳定性 | 低 |
| P1 | `run_shell` 替代僵硬文件工具 | 更精准定位，Token -30%~50% | 低 |
| P1 | 工具结果裁剪/不进历史 | Token -40% | 低 |
| P1 | clone 进度推送 | 体验大幅提升 | 低 |
| P1 | 磁盘管理 | 长期运维 | 低 |
| P2 | 代码索引+向量检索 | Token -70%，速度翻倍 | 高 |
| P2 | 多轮对话 | 核心产品能力 | 中 |
| P2 | 问答历史 | 降低重复消耗 | 低 |
| P3 | 容器化 + 可观测性 | 生产就绪 | 中 |

**最小投入最大收益的起手式**：先做 **1.1（worktree 隔离）** + **2.2（run_shell）** + **2.1（工具结果裁剪）** + **3.3（clone 进度）**，这四项改动量不大，但能解决并发安全问题、降低约一半 token 消耗、同时大幅改善用户体验。
