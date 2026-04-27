# Mimir · 源码问答助手

> 给它一个 Git 仓库地址和版本号，然后直接问问题。

---

## 它是什么

Mimir 是一个面向技术支持和研发团队的**源码智能问答工具**。它能自动 clone 指定版本的代码仓库，像一位熟悉代码的工程师一样在源码中检索、阅读、理解，并用自然语言回答问题。

不需要在本地 checkout 代码，不需要打开 IDE，不需要知道哪个文件在哪——直接问。

---

## 核心能力

### 跨版本源码问答

指定任意 Git Tag、Branch 或 Commit，Mimir 切换到对应版本后再回答，确保答案与版本严格对应：

```
flinkx release_1.12_6.3.x 中，StarRocks connector 的 poolSize 参数默认值是多少？
```

```
release_2.0.x 和 release_1.12.x 的连接池配置有什么区别？
```

### 参数与配置解析

对框架/中间件类项目，Mimir 擅长回答：
- 某个参数的作用是什么？不配置默认是多少？
- 这个参数在哪里被读取、在哪里生效？
- 有哪些合法取值？边界条件是什么？

### 代码实现定位

- 某个接口/类/方法在哪个文件、哪一行实现的？
- 这个功能的入口在哪里，数据怎么流转？
- 某个错误码是在哪里抛出的？

### 多轮追问（会话记忆）

同一对话中连续追问，无需重复说明项目和版本：

```
Q1: poolSize 参数的作用是什么？
Q2: 那 connectionTimeout 呢？
Q3: 这两个参数在哪个类里被读取？
```

---

## 可以用来做什么

### 技术支持提效

| 场景 | 传统方式 | 使用 Mimir |
|------|---------|-----------|
| 客户问某个参数怎么配置 | 拉代码 → IDE 搜索 → 阅读源码（10–30 分钟） | 直接问（1 分钟） |
| 确认某版本是否有某功能 | 查 changelog、找 tag、看代码（20 分钟） | 指定版本直接问（1 分钟） |
| 排查配置项的默认行为 | 全局搜索变量名、追踪赋值链（30 分钟） | 直接问（2 分钟） |
| 跨版本对比某个功能实现 | 分别 checkout 两个版本对比（1 小时） | 两次提问（3 分钟） |

### 研发自助答疑

- **新人熟悉陌生模块**：不用打扰 senior，直接问代码结构和设计意图
- **接入评估**：评估引入某个开源组件的成本，直接问接口设计和配置复杂度
- **PR Review 前准备**：快速了解被改动模块的上下文和依赖关系

### 知识库沉淀

历史问答自动保存，同类问题的答案可以复用，团队知识自然积累。

---

## 工作原理

```
用户提问
  └→ 克隆/更新仓库 (git clone / fetch)
       └→ 切换版本   (git checkout tag/branch)
            └→ 两步搜索：
                  第一步：定位文件  (grep -rl / find)
                  第二步：读取内容  (sed -n / grep -n -A -B)
                       └→ 生成回答（跟随提问语言，中/英文）
```

Agent 自主决定执行几轮工具调用，每一步的工具调用过程实时展示在界面上。

---

## 技术架构

```
浏览器 (React + TypeScript + Tailwind)
  │  WebSocket 实时流式 · REST API
  ▼
后端 (Rust · Axum)
  · 会话管理（内存，2 小时 TTL）
  · 历史记录（SQLite）
  · 仓库缓存管理（自动清理 30 天未访问）
  │
  ▼
Agentic Loop
  · 工具：git_clone_or_update · git_checkout · git_list_tags · run_shell
  · 支持 Anthropic Claude / OpenAI 兼容接口
  · Tool result budget：控制上下文窗口占用
  · ShellCache：同 session 内相同命令去重
```

同时提供 **Python 版后端**（FastAPI），两个后端功能等价，可按需选择。

---

## 环境要求

**Python 后端**
- Python 3.11+
- [uv](https://docs.astral.sh/uv/) 包管理器

**Rust 后端**（可选，性能更好）
- Rust 工具链（`rustup` 安装）
- Node.js 18+（仅构建前端时需要）

两个后端都需要：Git

---

## 快速开始

### 1. 安装 uv

```bash
curl -LsSf https://astral.sh/uv/install.sh | sh
```

### 2. 安装依赖

```bash
cd mimir
uv sync
```

### 3. 配置环境变量

复制示例配置并填写 API Key：

```bash
cp .env.example .env
```

编辑 `.env`，选择 LLM 协议并填写对应配置：

**使用 Anthropic：**
```env
LLM_PROTOCOL=anthropic
ANTHROPIC_API_KEY=sk-ant-...
ANTHROPIC_MODEL=claude-sonnet-4-6   # 可选，默认 claude-sonnet-4-6
```

**使用 OpenAI 兼容接口（如 LongCat、DeepSeek 等）：**
```env
LLM_PROTOCOL=openai
OPENAI_API_KEY=your-key
OPENAI_BASE_URL=https://api.xxx.com/v1
OPENAI_MODEL=gpt-4o
```

### 4. 配置项目列表（可选）

编辑 `projects.yml`，添加常用项目：

```yaml
projects:
  chunjun: ssh://git@gitlab.example.com:10022/org/chunjun.git
  flinkx: git@gitlab.example.com:org/flinkx.git
```

支持 SSH 和 HTTPS 两种 URL 格式。也可以在前端界面手动填写仓库地址，无需提前配置。

### 5. 配置 SSH 密钥（访问私有仓库时）

首次启动时会自动生成 SSH 密钥对，并打印公钥：

```
============================================================
SSH 公钥已生成，请将以下内容添加到 GitLab:
  GitLab → 右上角头像 → Preferences → SSH Keys
============================================================
ssh-ed25519 AAAA... mimir
============================================================
```

将打印的公钥添加到 GitLab/GitHub 的 SSH Keys 中即可。公钥保存在 `.ssh/id_ed25519.pub`，后续启动不再重复打印。

### 6. 启动服务

**Python 后端：**
```bash
uv run mimir
# 或指定端口
uv run uvicorn mimir.server:app --host 0.0.0.0 --port 8000 --reload
```

**Rust 后端：**
```bash
cd backend && cargo run --release
```

**前端（开发模式，代理到 8000 端口）：**
```bash
cd frontend-v2 && npm install && npm run dev
# 访问 http://localhost:5173
```

**前端（生产构建，由后端直接服务）：**
```bash
cd frontend-v2 && npm run build
# 构建产物在 frontend-v2-dist/，由后端 /static 路由服务
```

访问 [http://localhost:8000](http://localhost:8000) 打开 Web 界面。

---

## 使用方式

在 Web 界面中：

1. **选择项目**：从下拉菜单选择（来自 `projects.yml`），或手动填写仓库 URL
2. **填写 Git Tag/Branch**：如 `v1.12.0`、`main`、`release/1.12`
3. **输入问题**：支持中文和英文
4. 按 **Ask** 按钮或 `Ctrl+Enter` 提交

Agent 会实时展示每一步工具调用过程，最终给出带有文件路径和行号的代码级答案。

---

## 项目结构

```
mimir/
├── src/mimir/               # Python 后端
│   ├── server.py            #   FastAPI HTTP + WebSocket
│   ├── agent.py             #   Agentic loop 核心逻辑
│   ├── llm_client.py        #   LLM 协议适配（Anthropic / OpenAI）
│   ├── tools.py             #   Git 与文件系统工具
│   └── ssh_setup.py         #   SSH 密钥自动管理
├── backend/                 # Rust 后端
│   ├── src/
│   │   ├── main.rs          #   入口 + 后台任务
│   │   ├── server.rs        #   Axum 路由 + WebSocket
│   │   ├── agent.rs         #   Agentic loop
│   │   ├── tools.rs         #   工具实现 + ShellCache
│   │   ├── llm_client.rs    #   LLM 抽象层
│   │   ├── history.rs       #   SQLite CRUD
│   │   └── state.rs         #   共享状态
│   └── Cargo.toml
├── frontend/                # 原始前端（单文件 HTML）
│   └── index.html
├── frontend-v2/             # React 前端（Claude.ai 风格）
│   └── src/
│       ├── App.tsx
│       └── components/
│           ├── Sidebar.tsx
│           ├── ChatView.tsx
│           ├── ToolBlock.tsx
│           ├── InputBox.tsx
│           └── RefCombobox.tsx
├── projects.yml             # 项目名 → 仓库地址映射
├── .env.example             # 环境变量模板
└── mimir_history.db         # 问答历史（自动生成）
```

---

## 环境变量完整说明

| 变量 | 说明 | 默认值 |
|------|------|--------|
| `LLM_PROTOCOL` | 使用的 LLM 协议：`anthropic` 或 `openai` | `anthropic` |
| `ANTHROPIC_API_KEY` | Anthropic API Key | — |
| `ANTHROPIC_BASE_URL` | Anthropic 代理地址（可选） | — |
| `ANTHROPIC_MODEL` | Anthropic 模型 ID | `claude-sonnet-4-6` |
| `OPENAI_API_KEY` | OpenAI 兼容 API Key | — |
| `OPENAI_BASE_URL` | OpenAI 兼容接口地址 | — |
| `OPENAI_MODEL` | OpenAI 兼容模型 ID | `gpt-4o` |
| `CODE_CACHE_DIR` | 代码缓存目录 | `~/code-cache` |

---

## 开发

```bash
# Python 后端热重载
uv run uvicorn mimir.server:app --reload

# Rust 后端开发模式
cd backend && cargo run

# 前端热重载（自动代理到 :8000）
cd frontend-v2 && npm run dev
```

---

## 当前限制

- **仓库需可访问**：SSH 密钥或 HTTPS 凭据需提前配置。首次 clone 大仓库需等待。
- **静态代码分析**：回答基于源码文本，不会实际运行代码或访问运行时状态。
- **输出截断**：单次工具调用输出上限 8000 字符，超长文件建议使用 `sed -n` 按行范围读取。
- **并发**：当前为小团队内部工具设计，多用户共享同一台机器的磁盘和 CPU。
