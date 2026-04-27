import { useState, useEffect, useRef, useCallback } from 'react'
import type { ChatTurn, HistoryItem, WsEvent, ToolCall } from './types'
import Sidebar from './components/Sidebar'
import ChatView from './components/ChatView'
import InputBox from './components/InputBox'

function makeId() {
  return Math.random().toString(36).slice(2)
}

export default function App() {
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
  const [sessionId, setSessionId] = useState(() => crypto.randomUUID())

  const wsRef = useRef<WebSocket | null>(null)
  const currentAssistantId = useRef<string | null>(null)
  const pendingCacheHits = useRef<Set<string>>(new Set())

  // Load projects
  useEffect(() => {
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
  }, [])

  // Load history
  const loadHistory = useCallback(() => {
    fetch('/api/history?limit=30')
      .then((r) => r.json())
      .then((data: HistoryItem[]) => setHistory(data))
      .catch(() => {})
  }, [])

  useEffect(() => {
    loadHistory()
  }, [loadHistory])

  // Handle project change
  function handleProjectChange(name: string) {
    setProjectName(name)
    if (name === '__manual__') {
      setRepoUrl('')
    } else {
      setRepoUrl(projects[name] || '')
    }
  }

  // History click — fill form and render the saved Q&A
  function handleHistoryClick(item: HistoryItem) {
    const proj = Object.keys(projects).includes(item.project_name)
      ? item.project_name
      : '__manual__'
    setProjectName(proj)
    setRepoUrl(proj === '__manual__' ? '' : projects[item.project_name] || '')
    setGitRef(item.git_ref)
    setQuestion(item.question)

    const uid = makeId()
    const aid = makeId()
    setTurns([
      {
        id: uid,
        type: 'user',
        projectName: item.project_name,
        gitRef: item.git_ref,
        question: item.question,
      },
      {
        id: aid,
        type: 'assistant',
        answer: item.answer,
        streaming: false,
        toolsDone: true,
      },
    ])
  }

  // Update a specific turn
  function updateTurn(id: string, updater: (t: ChatTurn) => ChatTurn) {
    setTurns((prev) => prev.map((t) => (t.id === id ? updater(t) : t)))
  }

  // Update a tool call within the current assistant turn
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
          toolCalls: (t.toolCalls || []).map((tc) =>
            tc.id === toolId ? updater(tc) : tc,
          ),
        }
      }),
    )
  }

  // Submit question
  function handleSubmit() {
    if (isLoading) return
    const q = question.trim()
    const ref = gitRef.trim()
    const url = repoUrl.trim()
    const proj =
      projectName === '__manual__'
        ? url.split('/').pop()?.replace('.git', '') || 'repo'
        : projectName

    if (!q || !ref) return
    if (projectName === '__manual__' && !url) return

    // Close existing ws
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

    // Add user turn
    const userTurn: ChatTurn = {
      id: turnId,
      type: 'user',
      projectName: proj,
      gitRef: ref,
      question: q,
    }
    // Add assistant turn (empty, will fill via events)
    const assistantTurn: ChatTurn = {
      id: assistantId,
      type: 'assistant',
      toolCalls: [],
      toolsDone: false,
      answer: '',
      streaming: true,
    }
    setTurns((prev) => [...prev, userTurn, assistantTurn])

    // Open WebSocket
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
        }),
      )
    }

    ws.onmessage = (e) => {
      const ev: WsEvent = JSON.parse(e.data)
      const aid = currentAssistantId.current!

      if (ev.type === 'tool_start') {
        const newTool: ToolCall = {
          id: ev.id,
          tool: ev.tool,
          input: ev.input,
          cmd_kind: ev.cmd_kind,
          status: 'pending',
          expanded: true,
        }
        setTurns((prev) =>
          prev.map((t) => {
            if (t.id !== aid || t.type !== 'assistant') return t
            return { ...t, toolCalls: [...(t.toolCalls || []), newTool] }
          }),
        )
      } else if (ev.type === 'tool_cache_hit') {
        pendingCacheHits.current.add(ev.id)
      } else if (ev.type === 'tool_end') {
        const isCached = pendingCacheHits.current.has(ev.id)
        pendingCacheHits.current.delete(ev.id)
        updateToolCall(aid, ev.id, (tc) => ({
          ...tc,
          status: isCached ? 'cached' : 'done',
          result: ev.result,
        }))
      } else if (ev.type === 'text_delta') {
        updateTurn(aid, (t) => ({ ...t, answer: (t.answer || '') + ev.text }))
      } else if (ev.type === 'done') {
        updateTurn(aid, (t) => ({ ...t, streaming: false, toolsDone: true }))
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
      if (isLoading) {
        setIsLoading(false)
      }
    }
  }

  // Clear session
  async function handleClear() {
    if (wsRef.current) {
      wsRef.current.close()
      wsRef.current = null
    }
    setTurns([])
    setIsLoading(false)
    try {
      await fetch(`/api/session/${sessionId}/clear`)
    } catch {}
    setSessionId(crypto.randomUUID())
  }

  return (
    <div className="flex h-screen overflow-hidden bg-[#FAF9F6]">
      {/* Sidebar */}
      <Sidebar
        history={history}
        onNewChat={handleClear}
        onHistoryClick={handleHistoryClick}
      />

      {/* Main */}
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
          onClear={handleClear}
        />
      </div>
    </div>
  )
}
