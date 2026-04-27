import { useState } from 'react'
import { ChevronDown, ChevronRight, Zap, Check, Loader } from 'lucide-react'
import type { ToolCall } from '../types'

interface ToolBlockProps {
  tools: ToolCall[]
  isDone: boolean
}

function toolSummary(tool: ToolCall): string {
  const { input } = tool
  if (tool.tool === 'run_shell') return input.command || ''
  if (tool.tool === 'git_clone_or_update') return input.repo_url || ''
  if (tool.tool === 'git_checkout') return `${input.project_name} @ ${input.ref}`
  if (tool.tool === 'git_list_tags') return input.project_name || ''
  return JSON.stringify(input)
}

function toolLabel(name: string): string {
  const map: Record<string, string> = {
    git_clone_or_update: 'git clone / update',
    git_checkout: 'git checkout',
    git_list_tags: 'git list tags',
    run_shell: 'shell',
  }
  return map[name] || name
}

function StatusBadge({ status }: { status: ToolCall['status'] }) {
  if (status === 'pending')
    return (
      <span className="flex items-center gap-1 text-[10px] font-medium px-2 py-0.5 rounded-full bg-amber-50 text-amber-600 border border-amber-100">
        <Loader size={9} className="animate-spin-slow" />
        执行中
      </span>
    )
  if (status === 'cached')
    return (
      <span className="flex items-center gap-1 text-[10px] font-medium px-2 py-0.5 rounded-full bg-sky-50 text-sky-600 border border-sky-100">
        <Zap size={9} />
        缓存
      </span>
    )
  return (
    <span className="flex items-center gap-1 text-[10px] font-medium px-2 py-0.5 rounded-full bg-emerald-50 text-emerald-600 border border-emerald-100">
      <Check size={9} strokeWidth={2.5} />✓
    </span>
  )
}

function SingleTool({ call }: { call: ToolCall }) {
  const [resultExpanded, setResultExpanded] = useState(false)
  const summary = toolSummary(call)
  const isCollapsible = call.cmd_kind === 'search' || call.cmd_kind === 'list'

  return (
    <div className="bg-white border border-[#E5E3DB] rounded-lg overflow-hidden">
      <div className="flex items-center gap-2.5 px-3 py-2">
        <span className="text-[11px] font-medium text-stone-500 flex-shrink-0">
          {toolLabel(call.tool)}
        </span>
        <span className="flex-1 font-mono text-[11px] text-stone-400 truncate">{summary}</span>
        <StatusBadge status={call.status} />
      </div>

      {call.result && (
        <div className="border-t border-[#F0EEE9]">
          <div
            className={`font-mono text-[11px] text-emerald-700 px-3 py-2 whitespace-pre-wrap break-all leading-relaxed ${
              isCollapsible && !resultExpanded ? 'max-h-14 overflow-hidden' : ''
            }`}
          >
            {call.result}
          </div>
          {isCollapsible && (
            <button
              onClick={() => setResultExpanded(!resultExpanded)}
              className="w-full text-left px-3 pb-2 text-[10px] text-stone-400 hover:text-stone-600 transition-colors flex items-center gap-1"
            >
              {resultExpanded ? (
                <>
                  <ChevronDown size={10} />
                  收起
                </>
              ) : (
                <>
                  <ChevronRight size={10} />
                  展开搜索结果
                </>
              )}
            </button>
          )}
        </div>
      )}
    </div>
  )
}

export default function ToolBlock({ tools, isDone }: ToolBlockProps) {
  const [collapsed, setCollapsed] = useState(true)

  // 进行中时显示最后一个正在执行的工具；没有 pending 则取最后一个
  const activeTool = !isDone
    ? (tools.filter((t) => t.status === 'pending').at(-1) ?? tools.at(-1))
    : null

  return (
    <div className="border border-[#E5E3DB] rounded-xl overflow-hidden bg-[#FAFAF8]">
      {/* Header */}
      <button
        onClick={() => setCollapsed(!collapsed)}
        className="w-full flex items-center gap-2.5 px-4 py-3 text-left hover:bg-[#F3F2EF] transition-colors duration-150"
      >
        {!isDone ? (
          <div className="w-3.5 h-3.5 rounded-full border-2 border-stone-300 border-t-terra animate-spin-slow flex-shrink-0" />
        ) : (
          <div className="w-3.5 h-3.5 rounded-full bg-stone-200 flex items-center justify-center flex-shrink-0">
            <Check size={8} className="text-stone-500" strokeWidth={3} />
          </div>
        )}

        {isDone ? (
          <span className="flex-1 text-xs font-medium text-stone-500">
            使用了 {tools.length} 个工具
          </span>
        ) : activeTool ? (
          <span className="flex-1 flex items-baseline gap-2 min-w-0">
            <span className="text-xs font-medium text-stone-500 flex-shrink-0">
              {toolLabel(activeTool.tool)}
            </span>
            <span className="font-mono text-[11px] text-stone-400 truncate">
              {toolSummary(activeTool)}
            </span>
          </span>
        ) : (
          <span className="flex-1 text-xs font-medium text-stone-500">调用工具中...</span>
        )}

        <ChevronDown
          size={13}
          className={`text-stone-400 transition-transform duration-200 flex-shrink-0 ${collapsed ? '-rotate-90' : ''}`}
        />
      </button>

      {/* Tools list */}
      {!collapsed && (
        <div className="px-3 pb-3 space-y-2 border-t border-[#EBE9E4]">
          <div className="h-2" />
          {tools.map((call) => (
            <SingleTool key={call.id} call={call} />
          ))}
        </div>
      )}
    </div>
  )
}
