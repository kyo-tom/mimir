import { useEffect, useRef, useState } from 'react'
import { marked } from 'marked'
import { AlertCircle } from 'lucide-react'
import type { ChatTurn } from '../types'
import ToolBlock from './ToolBlock'

marked.setOptions({ breaks: true, gfm: true })

interface Props {
  turns: ChatTurn[]
}

function UserTurn({ turn }: { turn: ChatTurn }) {
  return (
    <div className="flex gap-4 animate-fade-in">
      {/* Avatar */}
      <div className="w-8 h-8 rounded-full bg-stone-200 flex items-center justify-center flex-shrink-0 mt-0.5">
        <span className="text-xs font-semibold text-stone-500">U</span>
      </div>

      <div className="flex-1 min-w-0">
        {/* Meta */}
        <div className="flex items-center gap-2 mb-1.5">
          <span className="text-sm font-semibold text-[#1A1B1E]">{turn.projectName}</span>
          {turn.gitRef && (
            <span className="text-[11px] px-2 py-0.5 rounded-full bg-[#EBE9E4] text-[#6B6B6B] font-mono">
              {turn.gitRef}
            </span>
          )}
        </div>
        {/* Question */}
        <p className="text-[15px] text-[#1A1B1E] leading-relaxed">{turn.question}</p>
      </div>
    </div>
  )
}

function ThinkingIndicator({ startedAt }: { startedAt?: number }) {
  const [elapsed, setElapsed] = useState(0)

  useEffect(() => {
    if (!startedAt) return
    const id = setInterval(() => setElapsed(Math.floor((Date.now() - startedAt) / 1000)), 500)
    return () => clearInterval(id)
  }, [startedAt])

  if (!startedAt) return <div className="cursor-blink text-stone-300 text-sm">等待模型响应...</div>
  return (
    <div className="cursor-blink text-stone-400 text-sm">
      正在思考
      <span className="text-stone-300 ml-1 font-mono text-xs">{elapsed}s</span>
    </div>
  )
}

function AssistantTurn({ turn }: { turn: ChatTurn }) {
  const html = turn.answer ? (marked.parse(turn.answer) as string) : ''

  return (
    <div className="flex gap-4 animate-fade-in">
      {/* Logo dot */}
      <div className="w-8 h-8 flex items-center justify-center flex-shrink-0 mt-0.5">
        <div className="w-5 h-5 rounded-full bg-terra flex items-center justify-center">
          <span className="text-white text-[9px] font-bold">M</span>
        </div>
      </div>

      <div className="flex-1 min-w-0">
        <p className="text-[11px] font-semibold text-[#A8A59F] uppercase tracking-widest mb-3">
          助手回答
        </p>

        {/* Tool block */}
        {turn.toolCalls && turn.toolCalls.length > 0 && (
          <div className="mb-4">
            <ToolBlock tools={turn.toolCalls} isDone={!!turn.toolsDone} />
          </div>
        )}

        {/* Thinking indicator — shown whenever LLM is being called */}
        {turn.isWaitingLlm && (
          <div className={turn.toolCalls?.length ? 'mt-3' : ''}>
            <ThinkingIndicator startedAt={turn.llmStartedAt} />
          </div>
        )}

        {/* Answer */}
        {turn.answer ? (
          <div
            className={`prose-mimir ${turn.streaming ? 'cursor-blink' : ''}`}
            dangerouslySetInnerHTML={{ __html: html }}
          />
        ) : !turn.streaming && !turn.isWaitingLlm && !turn.toolCalls?.length ? (
          <p className="text-sm text-stone-300">（未收到回答）</p>
        ) : null}
      </div>
    </div>
  )
}

function ErrorTurn({ turn }: { turn: ChatTurn }) {
  return (
    <div className="flex gap-4 animate-fade-in">
      <div className="w-8 h-8 flex items-center justify-center flex-shrink-0">
        <AlertCircle size={18} className="text-red-400" />
      </div>
      <div className="flex-1 bg-red-50 border border-red-100 rounded-xl px-4 py-3">
        <p className="text-sm text-red-700 leading-relaxed">{turn.errorText}</p>
      </div>
    </div>
  )
}

export default function ChatView({ turns }: Props) {
  const bottomRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' })
  }, [turns])

  if (turns.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center text-center px-8">
        <div className="w-14 h-14 rounded-full bg-terra/10 flex items-center justify-center mb-5">
          <div className="w-7 h-7 rounded-full bg-terra flex items-center justify-center">
            <span className="text-white text-sm font-bold">M</span>
          </div>
        </div>
        <h2 className="font-serif text-2xl text-[#1A1B1E] mb-2 font-normal">Mimir</h2>
        <p className="text-sm text-[#6B6B6B] leading-relaxed max-w-sm">
          选择项目和版本，输入你的问题，助手将自动检索源码并给出解答。
        </p>
        <div className="mt-6 flex flex-wrap gap-2 justify-center">
          {[
            'MySQL 插件的 jdbcUrl 怎么配置？',
            'StarRocks sink 的 poolSize 默认值是多少？',
            '增量同步的 polling 逻辑在哪里实现？',
            'Oracle reader 支持哪些参数？',
            'Kerberos 认证怎么配置？',
          ].map(
            (q) => (
              <span
                key={q}
                className="text-xs px-3 py-1.5 rounded-full bg-[#F3F2EF] text-[#6B6B6B] border border-[#E5E3DB]"
              >
                {q}
              </span>
            ),
          )}
        </div>
      </div>
    )
  }

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="max-w-3xl mx-auto px-6 py-8 space-y-8">
        {turns.map((turn) => {
          if (turn.type === 'user') return <UserTurn key={turn.id} turn={turn} />
          if (turn.type === 'assistant') return <AssistantTurn key={turn.id} turn={turn} />
          if (turn.type === 'error') return <ErrorTurn key={turn.id} turn={turn} />
          return null
        })}

        <div ref={bottomRef} className="h-1" />
      </div>
    </div>
  )
}
