export interface ToolCall {
  id: string
  tool: string
  input: Record<string, string>
  cmd_kind?: string | null
  status: 'pending' | 'done' | 'cached'
  result?: string
  expanded: boolean
}

// One segment = one LLM call's output (text before tools + the tools themselves)
export interface Segment {
  text: string       // text the model emitted before calling tools in this turn
  tools: ToolCall[]  // tools called in this LLM turn
}

export interface ChatTurn {
  id: string
  type: 'user' | 'assistant' | 'error'
  // user turn
  projectName?: string
  gitRef?: string
  question?: string
  // assistant turn — segment model (one segment per LLM call)
  segments?: Segment[]    // finalized segments
  liveText?: string       // text being streamed in the current LLM turn
  liveTools?: ToolCall[]  // tools executing in the current LLM turn
  streaming?: boolean
  prepStatus?: string
  isWaitingLlm?: boolean
  llmStartedAt?: number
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
