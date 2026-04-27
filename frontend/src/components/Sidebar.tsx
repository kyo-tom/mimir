import { Plus, Clock, ChevronRight } from 'lucide-react'
import type { HistoryItem } from '../types'

interface Props {
  history: HistoryItem[]
  onNewChat: () => void
  onHistoryClick: (item: HistoryItem) => void
}

function timeAgo(ts: number): string {
  const diff = Date.now() / 1000 - ts
  if (diff < 60) return '刚刚'
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`
  if (diff < 86400 * 7) return `${Math.floor(diff / 86400)} 天前`
  const d = new Date(ts * 1000)
  return `${d.getMonth() + 1}/${d.getDate()}`
}

export default function Sidebar({ history, onNewChat, onHistoryClick }: Props) {
  return (
    <aside className="w-64 flex-shrink-0 bg-surface border-r border-[#E5E3DB] flex flex-col h-full overflow-hidden">
      {/* Logo */}
      <div className="px-5 pt-6 pb-4 flex-shrink-0">
        <div className="flex items-center gap-2.5 mb-5">
          <div className="w-7 h-7 rounded-full bg-terra flex items-center justify-center flex-shrink-0">
            <span className="text-white text-xs font-bold leading-none">M</span>
          </div>
          <span className="font-serif text-lg font-normal text-[#1A1B1E] tracking-tight">Mimir</span>
        </div>

        <button
          onClick={onNewChat}
          className="w-full flex items-center gap-2 px-3 py-2 rounded-lg text-sm text-[#1A1B1E] bg-white border border-[#E5E3DB] hover:border-[#D4D2CC] hover:bg-stone-50 transition-all duration-150 shadow-sm group"
        >
          <Plus size={15} className="text-[#6B6B6B] group-hover:text-[#1A1B1E] transition-colors" />
          <span>新建对话</span>
        </button>
      </div>

      {/* History */}
      <div className="flex-1 overflow-y-auto px-3 pb-4">
        {history.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-10 text-[#A8A59F]">
            <Clock size={18} strokeWidth={1.5} />
            <p className="text-xs text-center leading-relaxed">暂无历史记录</p>
          </div>
        ) : (
          <div className="space-y-0.5">
            <p className="text-[10px] font-medium text-[#A8A59F] uppercase tracking-widest px-2 mb-2">
              历史记录
            </p>
            {history.map((item) => (
              <button
                key={item.id}
                onClick={() => onHistoryClick(item)}
                className="w-full text-left px-3 py-2.5 rounded-lg hover:bg-[#EBE9E4] transition-colors duration-150 group"
              >
                <div className="flex items-start justify-between gap-1 mb-1">
                  <div className="flex items-center gap-1.5 flex-1 min-w-0">
                    <span className="text-[11px] font-medium text-[#1A1B1E] truncate">
                      {item.project_name}
                    </span>
                    <span className="text-[10px] text-[#A8A59F] bg-[#EBE9E4] px-1.5 py-0.5 rounded flex-shrink-0">
                      {item.git_ref}
                    </span>
                  </div>
                  <ChevronRight
                    size={12}
                    className="text-[#C5C2BC] opacity-0 group-hover:opacity-100 flex-shrink-0 mt-0.5 transition-opacity"
                  />
                </div>
                <p className="text-xs text-[#6B6B6B] truncate leading-relaxed">{item.question}</p>
                <p className="text-[10px] text-[#A8A59F] mt-0.5">{timeAgo(item.created_at)}</p>
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="px-5 py-3 border-t border-[#E5E3DB] flex-shrink-0">
        <p className="text-[11px] text-[#A8A59F] leading-relaxed">
          自动 clone 源码 · 理解参数
        </p>
      </div>
    </aside>
  )
}
