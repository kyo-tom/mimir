# Mimir · 源码问答助手

> 给它一个 Git 仓库地址和版本号，然后直接问问题。

---

## 它是什么

Mimir 是一个面向技术支持和研发团队的**源码智能问答工具**。它能自动 clone 指定版本的代码仓库，像一位熟悉代码的工程师一样在源码中检索、阅读、理解，并用自然语言回答问题。

不需要在本地 checkout 代码，不需要打开 IDE，不需要知道哪个文件在哪——直接问。

---

## 核心能力

**跨版本源码问答** — 指定任意 Tag / Branch，切换到对应版本后回答，答案与版本严格对应。

**参数与配置解析** — 某个参数的作用、默认值、合法取值、在哪里生效。

**代码实现定位** — 接口 / 类 / 方法在哪个文件哪一行，数据怎么流转，错误码在哪里抛出。

**多轮追问** — 同一会话内连续追问，无需重复说明项目和版本，Agent 保留完整上下文。

---

## 技术架构

```
浏览器（React + TypeScript + Tailwind CSS）
  │  WebSocket 实时流 · REST API
  ▼
后端（Rust · Axum · 端口 8000）
  ├── JWT 认证（多用户，每人独立 LLM 配置和历史记录）
  ├── 会话管理（内存，2 小时 TTL）
  ├── 问答历史（SQLite，按用户隔离）
  └── 仓库缓存管理（自动清理 30 天未访问）
  ▼
Agentic Loop
  ├── 工具：git_clone_or_update · git_checkout · git_list_tags · run_shell
  ├── 支持 Anthropic Claude / OpenAI 兼容接口（含第三方代理）
  ├── Tool result budget：控制上下文窗口占用
  └── ShellCache：同 Session 内相同命令去重
```

---

## 项目结构

```
mimir/
├── backend/
│   ├── src/
│   │   ├── main.rs          # 入口 + 后台任务
│   │   ├── server.rs        # Axum 路由 + WebSocket + 认证端点
│   │   ├── agent.rs         # Agentic loop
│   │   ├── tools.rs         # Git 工具 + run_shell + ShellCache
│   │   ├── llm_client.rs    # LLM 抽象（Anthropic / OpenAI）
│   │   ├── history.rs       # SQLite CRUD
│   │   ├── state.rs         # 共享状态
│   │   ├── auth.rs          # JWT + bcrypt
│   │   └── user.rs          # 用户 + LLM 配置管理
│   ├── config/
│   │   ├── projects.yml     # 项目名 → 仓库地址映射
│   │   └── system.txt       # Agent 系统提示词
│   ├── data/                # 运行时数据（.gitignore 保护）
│   │   ├── .ssh/            #   自动生成的 SSH 密钥
│   │   ├── code-cache/      #   克隆的仓库缓存
│   │   └── mimir_history.db #   问答历史数据库
│   ├── Cargo.toml
│   └── Dockerfile
├── frontend/
│   ├── src/
│   │   ├── App.tsx
│   │   ├── types.ts
│   │   └── components/
│   │       ├── LoginPage.tsx    # 登录页
│   │       ├── ProfileModal.tsx # LLM 配置弹窗
│   │       ├── Sidebar.tsx      # 历史记录 + 用户菜单
│   │       ├── ChatView.tsx     # 对话视图
│   │       ├── InputBox.tsx     # 问题输入框
│   │       ├── ToolBlock.tsx    # 工具调用展示
│   │       └── RefCombobox.tsx  # Git ref 选择器
│   ├── Dockerfile
│   └── nginx.conf
└── docker-compose.yml
```

---

## 快速开始（Docker，推荐）

### 1. 构建镜像

```bash
cd backend && docker build -t mimir-be .
cd ../frontend && docker build -t mimir-fe .
```

### 2. 配置项目列表（可选）

镜像内置了默认的 `projects.yml` 和 `system.txt`，可直接启动使用。

如需自定义，在宿主机创建配置目录并挂载到容器：

```bash
mkdir -p backend/config
# 编辑 backend/config/projects.yml
```

```yaml
projects:
  chunjun: ssh://git@gitlab.example.com:10022/org/chunjun.git
  my-project: git@github.com:org/my-project.git
```

然后在 `docker-compose.yml` 的 `mimir-be` 服务下添加挂载：

```yaml
volumes:
  - ./backend/config:/app/config:ro
  - ./backend/data:/app/data
```

支持 SSH 和 HTTPS 两种地址格式。也可以在界面上手动填写仓库地址，无需提前配置。

### 3. 启动

```bash
docker compose up -d
```

访问 [http://localhost:8123](http://localhost:8123)

### 4. 配置 SSH 密钥（访问私有仓库时）

首次启动后，SSH 密钥自动生成并保存到 `backend/data/.ssh/`：

```bash
cat backend/data/.ssh/id_ed25519.pub
```

将输出的公钥添加到 GitLab / GitHub → SSH Keys 即可。

### 5. 登录并配置 LLM

默认账号：**admin / admin**

登录后点击左下角 ⚙ **Settings**，填写 LLM 配置：

| 字段 | 说明 |
|------|------|
| 协议 | `Anthropic` 或 `OpenAI / 兼容` |
| API Key | 你的 API Key（留空使用服务端环境变量） |
| Model | 模型 ID（留空使用默认） |
| Base URL | 自定义代理地址（留空使用官方地址） |

每个用户的 LLM 配置独立保存，未配置时回退到服务端环境变量。

---

## 本地开发

```bash
# 后端（监听 :8000）
cd backend && cargo run

# 前端（监听 :5173，自动代理 /api 和 /ws 到 :8000）
cd frontend && npm install && npm run dev
```

---

## 环境变量

服务端可通过环境变量配置**全局默认** LLM（用户未配置时的 fallback）：

| 变量 | 说明 | 默认值 |
|------|------|--------|
| `LLM_PROTOCOL` | `anthropic` 或 `openai` | `anthropic` |
| `ANTHROPIC_API_KEY` | Anthropic API Key | — |
| `ANTHROPIC_MODEL` | 模型 ID | `claude-sonnet-4-6` |
| `ANTHROPIC_BASE_URL` | 自定义代理地址 | — |
| `OPENAI_API_KEY` | OpenAI 兼容 API Key | — |
| `OPENAI_MODEL` | 模型 ID | `gpt-4o` |
| `OPENAI_BASE_URL` | 兼容接口地址 | — |
| `JWT_SECRET` | JWT 签名密钥（不设则随机生成，重启后 token 失效） | — |

---

## API 路由

| 方法 | 路径 | 说明 |
|------|------|------|
| `POST` | `/api/auth/login` | 登录，返回 JWT token |
| `GET` | `/api/auth/me` | 当前用户信息 |
| `GET` | `/api/projects` | 项目列表 |
| `GET` | `/api/refs/:project` | branches / tags |
| `GET` | `/api/history` | 当前用户历史记录 |
| `GET/PUT` | `/api/profile/llm` | 用户 LLM 配置 |
| `WS` | `/ws/ask` | 问答（payload 含 `token` 字段） |

---

## 当前限制

- **仓库需可访问**：SSH 密钥或 HTTPS 凭据需提前配置，首次 clone 大仓库需等待。
- **静态代码分析**：基于源码文本，不会实际运行代码或访问运行时状态。
- **输出截断**：单次工具调用输出上限 8000 字符，超长文件建议用 `sed -n` 按行范围读取。
- **并发**：设计为小团队内部工具，多用户共享机器的磁盘和 CPU。
