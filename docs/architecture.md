# Mimir — 架构文档

## 项目简介

一个基于 LLM 的代码问答工具，技术支持人员只需输入**项目名、Git Tag/Branch、问题**，Agent 会自动 clone 源码、切换到对应版本、阅读代码并给出答案。

---

## 目录结构

```
mimir/
├── src/
│   └── mimir/
│       ├── __init__.py
│       ├── server.py        # HTTP + WebSocket 服务器（FastAPI）
│       ├── agent.py         # Agentic loop 核心逻辑
│       ├── llm_client.py    # LLM 协议适配层（Anthropic / OpenAI）
│       ├── tools.py         # 工具实现（git、文件系统）
│       └── ssh_setup.py     # SSH 密钥自动生成与管理
├── frontend/
│   └── index.html           # Web Chat UI（单文件）
├── docs/
│   └── architecture.md      # 本文档
├── pyproject.toml           # 项目依赖与构建配置（uv）
├── projects.yml             # 项目名 → 仓库地址 配置
├── .env                     # 运行时配置（API Key、模型等）
└── .ssh/                    # 自动生成的 SSH 密钥（.gitignore 已排除）
```

---

## 整体架构

```
浏览器
  │  用户填写：项目名 / Tag / 问题
  │
  ▼ WebSocket 连接 /ws/ask
┌─────────────────────────────────────┐
│           server.py                  │
│  FastAPI + WebSocket                 │
│  - 读取 projects.yml 补全 repo_url   │
│  - 将请求转发给 run_agent()           │
│  - 实时转发 agent 产生的事件流        │
└──────────────┬──────────────────────┘
               │ async for event
               ▼
┌─────────────────────────────────────┐
│           agent.py                   │
│  Agentic Loop                        │
│  while True:                         │
│    1. 调用 LLM（带工具定义）          │
│    2. 收到 tool_use → 执行工具        │
│    3. 把结果塞回 messages 继续        │
│    4. 收到 end_turn → 结束            │
└──────┬──────────────┬────────────────┘
       │              │
       ▼              ▼
┌────────────┐  ┌──────────────────────┐
│llm_client  │  │      tools.py         │
│.py         │  │                      │
│ Anthropic  │  │ git_clone_or_update  │
│ 或         │  │ git_checkout         │
│ OpenAI     │  │ git_list_tags        │
│ 统一接口   │  │ list_directory       │
└────────────┘  │ read_file            │
                │ search_code          │
                └──────────────────────┘
```

---

## 核心模块详解

### 1. `agent.py` — Agentic Loop

Agent 的工作方式是一个**循环**：每次把完整对话历史发给 LLM，LLM 决定调用哪些工具，Agent 执行后把结果追加到历史，再次发给 LLM，直到 LLM 给出最终回答。

```
用户问题
   │
   ▼
[LLM 调用] ──→ stop_reason=end_turn ──→ 输出回答，结束
   │
   └─→ stop_reason=tool_use
           │
           ▼
      [执行工具]  (asyncio.to_thread，不阻塞事件循环)
           │
           ▼
      把工具结果追加到 messages
           │
           └──→ 回到 [LLM 调用]
```

**关键设计**：
- `AsyncAnthropic` / `AsyncOpenAI` — 异步 API 调用，不阻塞 WebSocket
- `asyncio.to_thread(execute_tool, ...)` — git clone、grep 等 subprocess 在线程池中运行，不阻塞事件循环
- 每一步（tool_start / tool_end / text_delta）立即通过 WebSocket 推送，用户实时看到进度

**事件流格式**：
```
{"type": "tool_start",  "tool": "git_clone_or_update", "input": {...}}
{"type": "tool_end",    "tool": "git_clone_or_update", "result": "Cloned..."}
{"type": "tool_start",  "tool": "git_checkout",        "input": {...}}
{"type": "tool_end",    "tool": "git_checkout",        "result": "..."}
{"type": "text_delta",  "text": "jdbcUrl 是..."}
{"type": "done"}
```

---

### 2. `llm_client.py` — LLM 协议适配层

统一接口，屏蔽 Anthropic 和 OpenAI 的差异。

```python
# 统一返回类型
TextBlock(text="...")
ToolUseBlock(id="...", name="...", input={...})
LLMResponse(content=[...], stop_reason="end_turn"|"tool_use")
```

| 协议 | 类 | 触发条件 |
|------|----|---------|
| Anthropic | `AnthropicLLMClient` | `LLM_PROTOCOL=anthropic`（默认） |
| OpenAI 兼容 | `OpenAILLMClient` | `LLM_PROTOCOL=openai` |

**格式转换**（OpenAI 模式）：

Agent 内部统一使用 Anthropic 格式存储消息历史，发给 OpenAI 时实时转换：

```
Anthropic 格式                          OpenAI 格式
─────────────────────────────────────────────────────────
工具定义 input_schema               →  parameters
assistant: [TextBlock, ToolUseBlock] →  content + tool_calls
user: [tool_result]                  →  role:tool (一个结果一条)
```

---

### 3. `tools.py` — 工具实现

Agent 可以调用的 6 个工具，全部基于本地文件系统和 git 命令：

| 工具 | 作用 | 底层实现 |
|------|------|---------|
| `git_clone_or_update` | 首次 clone，已有则 fetch | `git clone` / `git fetch` |
| `git_checkout` | 切换到指定 tag/branch | `git checkout` |
| `git_list_tags` | 列出所有 tag | `git tag` |
| `list_directory` | 浏览目录结构 | `Path.iterdir()` |
| `read_file` | 读取文件内容（最多 60K 字符）| `Path.read_text()` |
| `search_code` | 全文搜索（支持正则）| `grep -rn -E` |

所有 git 命令通过 `GIT_SSH_COMMAND` 环境变量注入 SSH 密钥，无需修改系统 SSH 配置。

---

### 4. `ssh_setup.py` — SSH 密钥管理

| 情况 | 行为 |
|------|------|
| 首次启动（`.ssh/id_ed25519` 不存在） | 自动生成 ed25519 密钥对，打印公钥 |
| 后续启动 | 静默复用已有密钥，不打印任何内容 |

密钥存放位置：项目根目录 `.ssh/`（已加入 `.gitignore`）

---

### 5. `server.py` — HTTP 服务器

| 端点 | 说明 |
|------|------|
| `GET /` | 返回前端 HTML |
| `GET /api/projects` | 返回 `projects.yml` 中的项目列表 |
| `WS /ws/ask` | WebSocket：接收问题，流式返回 Agent 事件 |

启动时自动执行 `ssh_setup.setup()`。

---

### 6. `projects.yml` — 项目配置

```yaml
projects:
  chunjun: ssh://git@gitlab.example.com:10022/org/chunjun.git
  flinkx: git@gitlab.example.com:org/flinkx.git
```

前端下拉选择项目后自动填入仓库地址。若前端手动填写了仓库地址，以手动填写为准。

---

## 配置说明（`.env`）

```env
# 协议选择：anthropic（默认）或 openai
LLM_PROTOCOL=anthropic

# Anthropic 配置
ANTHROPIC_API_KEY=sk-ant-...
ANTHROPIC_BASE_URL=            # 可选，代理地址
ANTHROPIC_MODEL=claude-sonnet-4-6  # 可选，默认 claude-sonnet-4-6

# OpenAI 兼容配置
OPENAI_API_KEY=...
OPENAI_BASE_URL=https://api.xxx.com/v1
OPENAI_MODEL=gpt-4o

# 代码缓存目录（默认 ~/code-cache）
CODE_CACHE_DIR=/data/code-cache
```

---

## 数据流示例

用户问：`chunjun v1.12 中 jdbcUrl 怎么配置？`

```
1. 浏览器 → WebSocket → server.py
2. server.py 从 projects.yml 找到 repo_url，调用 run_agent()
3. agent.py 构造 user message，进入 agentic loop

   第1轮 LLM调用：
     LLM决定调用 git_clone_or_update + git_checkout
     → tool_start 事件推送到前端（显示"正在执行..."）
     → 执行 git clone（asyncio.to_thread）
     → tool_end 事件推送（显示执行结果）

   第2轮 LLM调用：
     LLM决定调用 list_directory
     → 执行，返回目录列表

   第3轮 LLM调用：
     LLM决定调用 search_code("jdbcUrl")
     → grep 搜索，返回匹配行

   第4轮 LLM调用：
     LLM决定调用 read_file(某个关键文件)
     → 读取文件内容

   第5轮 LLM调用：
     stop_reason=end_turn
     → text_delta 事件流式推送回答
     → done 事件

4. 前端实时渲染每一步的工具调用和最终回答
```
