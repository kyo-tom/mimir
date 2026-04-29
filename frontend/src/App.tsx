import { useState, useEffect, useRef, useCallback } from 'react'
import type { ChatTurn, Segment, HistoryItem, HistorySession, WsEvent, ToolCall } from './types'
import Sidebar from './components/Sidebar'
import ChatView from './components/ChatView'
import InputBox from './components/InputBox'
import LoginPage from './components/LoginPage'
import ProfileModal from './components/ProfileModal'
import StatsModal from './components/StatsModal'
import ChangePasswordModal from './components/ChangePasswordModal'

function makeId() {
  return Math.random().toString(36).slice(2)
}

function randomUUID(): string {
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0
    return (c === 'x' ? r : (r & 0x3) | 0x8).toString(16)
  })
}

const TOKEN_KEY = 'mimir_token'
const USERNAME_KEY = 'mimir_username'

export default function App() {
  // Auth state
  const [token, setToken] = useState<string | null>(() => localStorage.getItem(TOKEN_KEY))
  const [username, setUsername] = useState<string>(() => localStorage.getItem(USERNAME_KEY) || '')
  const [showProfile, setShowProfile] = useState(false)
  const [showStats, setShowStats] = useState(false)
  const [showChangePassword, setShowChangePassword] = useState(false)

  const [projects, setProjects] = useState<Record<string, string>>({})
  const [history, setHistory] = useState<HistoryItem[]>([])

  // Form state
  const [projectName, setProjectName] = useState('')
  const [gitRef, setGitRef] = useState('')
  const [repoUrl, setRepoUrl] = useState('')
  const [question, setQuestion] = useState('')

  // Chat state
  const [turns, setTurns] = useState<ChatTurn[]>([])
  const [isLoading, setIsLoading] = useState(false)
  const [sessionId, setSessionId] = useState(() => randomUUID())

  const wsRef = useRef<WebSocket | null>(null)
  const currentAssistantId = useRef<string | null>(null)
  const pendingCacheHits = useRef<Set<string>>(new Set())
  const tokenRef = useRef(token)
  const isLoadingRef = useRef(false)

  // Keep refs in sync with state
  useEffect(() => { tokenRef.current = token }, [token])
  useEffect(() => { isLoadingRef.current = isLoading }, [isLoading])

  function handleLogin(newToken: string, newUsername: string) {
    localStorage.setItem(TOKEN_KEY, newToken)
    localStorage.setItem(USERNAME_KEY, newUsername)
    setToken(newToken)
    setUsername(newUsername)
  }

  function handleLogout() {
    localStorage.removeItem(TOKEN_KEY)
    localStorage.removeItem(USERNAME_KEY)
    setToken(null)
    setUsername('')
    setHistory([])
    setTurns([])
    if (wsRef.current) {
      wsRef.current.close()
      wsRef.current = null
    }
  }

  // Authenticated fetch — returns null and logs out on 401
  const authFetch = useCallback(async (url: string, options: RequestInit = {}) => {
    const t = tokenRef.current
    const headers: Record<string, string> = {
      ...(options.headers as Record<string, string>),
      ...(t ? { Authorization: `Bearer ${t}` } : {}),
    }
    const r = await fetch(url, { ...options, headers })
    if (r.status === 401) {
      handleLogout()
      return null
    }
    return r
  }, [])

  // Load projects (no auth needed)
  useEffect(() => {
    if (!token) return
    fetch('/api/projects')
      .then((r) => r.json())
      .then((data: Record<string, string>) => {
        setProjects(data)
        const first = Object.keys(data)[0]
        if (first) {
          setProjectName(first)
          setRepoUrl(data[first])
        }
      })
      .catch(() => {})
  }, [token])

  // Load history
  const loadHistory = useCallback(() => {
    if (!tokenRef.current) return
    authFetch('/api/history?limit=30')
      .then((r) => r?.json())
      .then((data?: HistoryItem[]) => { if (data) setHistory(data) })
      .catch(() => {})
  }, [authFetch])

  useEffect(() => {
    if (token) loadHistory()
  }, [token, loadHistory])

  // Handle project change
  function handleProjectChange(name: string) {
    setProjectName(name)
    if (name === '__manual__') {
      setRepoUrl('')
    } else {
      setRepoUrl(projects[name] || '')
    }
  }

  // History click — fill form and render all Q&A turns in the session
  function handleHistoryClick(session: HistorySession) {
    const proj = Object.keys(projects).includes(session.project_name)
      ? session.project_name
      : '__manual__'
    setProjectName(proj)
    setRepoUrl(proj === '__manual__' ? '' : projects[session.project_name] || '')
    setGitRef(session.git_ref)
    setQuestion(session.items[session.items.length - 1].question)

    const newTurns: ChatTurn[] = session.items.flatMap((item) => [
      {
        id: makeId(),
        type: 'user' as const,
        projectName: item.project_name,
        gitRef: item.git_ref,
        question: item.question,
      },
      {
        id: makeId(),
        type: 'assistant' as const,
        segments: [{ text: item.answer, tools: [] }],
        streaming: false,
      },
    ])
    setTurns(newTurns)
  }

  function updateTurn(id: string, updater: (t: ChatTurn) => ChatTurn) {
    setTurns((prev) => prev.map((t) => (t.id === id ? updater(t) : t)))
  }

  function updateToolCall(
    assistantId: string,
    toolId: string,
    updater: (tc: ToolCall) => ToolCall,
  ) {
    setTurns((prev) =>
      prev.map((t) => {
        if (t.id !== assistantId || t.type !== 'assistant') return t
        return {
          ...t,
          liveTools: (t.liveTools || []).map((tc) =>
            tc.id === toolId ? updater(tc) : tc,
          ),
        }
      }),
    )
  }

  function handleSubmit() {
    if (isLoading || !token) return
    const q = question.trim()
    const ref = gitRef.trim()
    const url = repoUrl.trim()
    const proj =
      projectName === '__manual__'
        ? url.split('/').pop()?.replace('.git', '') || 'repo'
        : projectName

    if (!q || !ref) return
    if (projectName === '__manual__' && !url) return

    if (wsRef.current) {
      wsRef.current.close()
      wsRef.current = null
    }

    setIsLoading(true)
    setQuestion('')

    const turnId = makeId()
    const assistantId = makeId()
    currentAssistantId.current = assistantId
    pendingCacheHits.current = new Set()

    const userTurn: ChatTurn = {
      id: turnId,
      type: 'user',
      projectName: proj,
      gitRef: ref,
      question: q,
    }
    const assistantTurn: ChatTurn = {
      id: assistantId,
      type: 'assistant',
      segments: [],
      liveText: '',
      liveTools: [],
      streaming: true,
    }
    setTurns((prev) => [...prev, userTurn, assistantTurn])

    const proto = location.protocol === 'https:' ? 'wss' : 'ws'
    const ws = new WebSocket(`${proto}://${location.host}/ws/ask`)
    wsRef.current = ws

    ws.onopen = () => {
      ws.send(
        JSON.stringify({
          repo_url: url,
          project_name: proj,
          git_ref: ref,
          question: q,
          session_id: sessionId,
          token: tokenRef.current,
        }),
      )
    }

    ws.onmessage = (e) => {
      const ev: WsEvent = JSON.parse(e.data)
      const aid = currentAssistantId.current!

      // Helper: flush live content into a finalized segment
      function flushLive(t: ChatTurn): ChatTurn {
        const hasContent = !!(t.liveText || t.liveTools?.length)
        if (!hasContent) return t
        const seg: Segment = { text: t.liveText || '', tools: t.liveTools || [] }
        return { ...t, segments: [...(t.segments || []), seg], liveText: '', liveTools: [] }
      }

      if (ev.type === 'progress') {
        updateTurn(aid, (t) => ({ ...t, prepStatus: ev.text }))
      } else if (ev.type === 'llm_start') {
        // Finalize the previous LLM turn's content into a segment, start fresh
        updateTurn(aid, (t) => ({
          ...flushLive(t),
          prepStatus: undefined,
          isWaitingLlm: true,
          llmStartedAt: Date.now(),
        }))
      } else if (ev.type === 'tool_start') {
        const newTool: ToolCall = {
          id: ev.id, tool: ev.tool, input: ev.input, cmd_kind: ev.cmd_kind,
          status: 'pending', expanded: true,
        }
        updateTurn(aid, (t) => ({ ...t, isWaitingLlm: false, liveTools: [...(t.liveTools || []), newTool] }))
      } else if (ev.type === 'tool_cache_hit') {
        pendingCacheHits.current.add(ev.id)
      } else if (ev.type === 'tool_end') {
        const isCached = pendingCacheHits.current.has(ev.id)
        pendingCacheHits.current.delete(ev.id)
        updateToolCall(aid, ev.id, (tc) => ({ ...tc, status: isCached ? 'cached' : 'done', result: ev.result }))
      } else if (ev.type === 'text_delta') {
        updateTurn(aid, (t) => ({ ...t, isWaitingLlm: false, liveText: (t.liveText || '') + ev.text }))
      } else if (ev.type === 'done') {
        updateTurn(aid, (t) => ({ ...flushLive(t), prepStatus: undefined, streaming: false, isWaitingLlm: false }))
        setIsLoading(false)
        wsRef.current = null
        loadHistory()
      } else if (ev.type === 'error') {
        setTurns((prev) => [
          ...prev.filter((t) => t.id !== aid),
          { id: aid, type: 'error', errorText: ev.text },
        ])
        setIsLoading(false)
        wsRef.current = null
      }
    }

    ws.onerror = () => {
      setTurns((prev) => [
        ...prev,
        { id: makeId(), type: 'error', errorText: 'WebSocket 连接错误' },
      ])
      setIsLoading(false)
    }

    ws.onclose = () => {
      if (isLoadingRef.current) {
        setIsLoading(false)
        const aid = currentAssistantId.current
        if (aid) {
          setTurns((prev) =>
            prev.map((t) => {
              if (t.id !== aid || t.type !== 'assistant') return t
              const hasContent = !!(t.liveText || t.liveTools?.length)
              const seg = { text: t.liveText || '', tools: t.liveTools || [] }
              return {
                ...t,
                prepStatus: undefined,
                segments: hasContent ? [...(t.segments || []), seg] : (t.segments || []),
                liveText: undefined,
                liveTools: undefined,
                streaming: false,
                isWaitingLlm: false,
              }
            }),
          )
        }
      }
    }
  }

  function handleCancel() {
    if (wsRef.current) {
      wsRef.current.close()
      wsRef.current = null
    }
    setIsLoading(false)
    const aid = currentAssistantId.current
    if (aid) {
      setTurns((prev) =>
        prev.map((t) => {
          if (t.id !== aid || t.type !== 'assistant') return t
          const hasContent = !!(t.liveText || t.liveTools?.length)
          const seg = { text: t.liveText || '', tools: t.liveTools || [] }
          return {
            ...t,
            prepStatus: undefined,
            segments: hasContent ? [...(t.segments || []), seg] : (t.segments || []),
            liveText: undefined,
            liveTools: undefined,
            streaming: false,
            isWaitingLlm: false,
          }
        }),
      )
    }
  }

  async function handleDeleteSession(sessionId: string) {
    const r = await authFetch(`/api/history/session/${sessionId}`, { method: 'DELETE' })
    if (r?.ok) setHistory((prev) => prev.filter((item) => item.session_id !== sessionId))
  }

  async function handlePinSession(sessionId: string, pinned: boolean) {
    const r = await authFetch(`/api/history/session/${sessionId}/pin`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ pinned }),
    })
    if (r?.ok) setHistory((prev) => prev.map((item) => item.session_id === sessionId ? { ...item, pinned } : item))
  }

  async function handleClear() {
    if (wsRef.current) {
      wsRef.current.close()
      wsRef.current = null
    }
    setTurns([])
    setIsLoading(false)
    try {
      await authFetch(`/api/session/${sessionId}/clear`)
    } catch {}
    setSessionId(randomUUID())
  }

  // Show login page if not authenticated
  if (!token) {
    return <LoginPage onLogin={handleLogin} />
  }

  return (
    <div className="flex h-screen overflow-hidden bg-[#FAF9F6]">
      <Sidebar
        history={history}
        username={username}
        onNewChat={handleClear}
        onHistoryClick={handleHistoryClick}
        onDeleteSession={handleDeleteSession}
        onPinSession={handlePinSession}
        onLogout={handleLogout}
        onProfile={() => setShowProfile(true)}
        onStats={() => setShowStats(true)}
        onChangePassword={() => setShowChangePassword(true)}
      />

      <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
        <ChatView turns={turns} />
        <InputBox
          projects={projects}
          projectName={projectName}
          gitRef={gitRef}
          repoUrl={repoUrl}
          question={question}
          isLoading={isLoading}
          onProjectChange={handleProjectChange}
          onGitRefChange={setGitRef}
          onRepoUrlChange={setRepoUrl}
          onQuestionChange={setQuestion}
          onSubmit={handleSubmit}
          onCancel={handleCancel}
          onClear={handleClear}
        />
      </div>

      {showProfile && token && (
        <ProfileModal token={token} onClose={() => setShowProfile(false)} />
      )}
      {showStats && token && (
        <StatsModal token={token} username={username} onClose={() => setShowStats(false)} />
      )}
      {showChangePassword && token && (
        <ChangePasswordModal token={token} onClose={() => setShowChangePassword(false)} onLogout={handleLogout} />
      )}
    </div>
  )
}
