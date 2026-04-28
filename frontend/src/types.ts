export interface ToolCall {
  id: string
  tool: string
  input: Record<string, string>
  cmd_kind?: string | null
  status: 'pending' | 'done' | 'cached'
  result?: string
  expanded: boolean
}

export interface ChatTurn {
  id: string
  type: 'user' | 'assistant' | 'error'
  // user turn
  projectName?: string
  gitRef?: string
  question?: string
  // tool calls (shared between user and assistant rendering)
  toolCalls?: ToolCall[]
  toolsDone?: boolean
  // assistant turn
  answer?: string
  streaming?: boolean
  llmStartedAt?: number
  isWaitingLlm?: boolean
  // error
  errorText?: string
}

export interface HistoryItem {
  id: number
  session_id: string
  project_name: string
  git_ref: string
  question: string
  answer: string
  created_at: number
  pinned: boolean
}

export interface HistorySession {
  session_id: string
  project_name: string
  git_ref: string
  items: HistoryItem[]
  created_at: number  // earliest item
  updated_at: number  // latest item
  pinned: boolean
}

export interface User {
  id: number
  username: string
}

export interface LlmConfig {
  protocol: string
  api_key: string
  model: string
  base_url: string
}

export type WsEvent =
  | { type: 'tool_start'; id: string; tool: string; input: Record<string, string>; cmd_kind?: string | null }
  | { type: 'tool_cache_hit'; id: string; tool: string }
  | { type: 'tool_end'; id: string; tool: string; result: string }
  | { type: 'progress'; text: string }
  | { type: 'text_delta'; text: string }
  | { type: 'llm_start' }
  | { type: 'done' }
  | { type: 'error'; text: string }
