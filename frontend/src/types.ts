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
  // error
  errorText?: string
}

export interface HistoryItem {
  id: number
  project_name: string
  git_ref: string
  question: string
  answer: string
  created_at: number
}

export type WsEvent =
  | { type: 'tool_start'; id: string; tool: string; input: Record<string, string>; cmd_kind?: string | null }
  | { type: 'tool_cache_hit'; id: string; tool: string }
  | { type: 'tool_end'; id: string; tool: string; result: string }
  | { type: 'progress'; text: string }
  | { type: 'text_delta'; text: string }
  | { type: 'done' }
  | { type: 'error'; text: string }
