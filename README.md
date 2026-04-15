# Mimir

基于 LLM 的代码问答 Agent。技术支持人员输入**项目名、Git Tag/Branch、问题**，Agent 自动 clone 源码、切换版本、阅读代码并给出答案。

---

## 环境要求

- Python 3.11+
- [uv](https://docs.astral.sh/uv/) 包管理器
- Git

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

```bash
uv run mimir
```

或直接用 uvicorn：

```bash
uv run uvicorn mimir.server:app --host 0.0.0.0 --port 8000 --reload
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
├── src/
│   └── mimir/
│       ├── __init__.py
│       ├── server.py        # FastAPI HTTP + WebSocket 服务器
│       ├── agent.py         # Agentic loop 核心逻辑
│       ├── llm_client.py    # LLM 协议适配（Anthropic / OpenAI）
│       ├── tools.py         # Git 与文件系统工具
│       └── ssh_setup.py     # SSH 密钥自动管理
├── frontend/
│   └── index.html           # Web Chat UI
├── docs/
│   └── architecture.md      # 架构详细说明
├── pyproject.toml           # 项目依赖（uv）
├── projects.yml             # 项目名 → 仓库地址映射
├── .env.example             # 环境变量模板
└── .env                     # 本地配置（不提交 git）
```

详细架构说明见 [docs/architecture.md](docs/architecture.md)。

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
# 安装依赖（含开发工具）
uv sync

# 以热重载模式启动
uv run uvicorn mimir.server:app --reload

# 直接运行入口
uv run mimir
```
