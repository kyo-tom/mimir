import { Plus, Clock, ChevronRight, MessageSquare, LogOut, Settings } from 'lucide-react'
import type { HistoryItem, HistorySession } from '../types'

interface Props {
  history: HistoryItem[]
  username?: string
  onNewChat: () => void
  onHistoryClick: (session: HistorySession) => void
  onLogout?: () => void
  onProfile?: () => void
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

function groupBySessions(items: HistoryItem[]): HistorySession[] {
  const map = new Map<string, HistorySession>()
  for (const item of items) {
    const sid = item.session_id || `__solo_${item.id}`
    if (!map.has(sid)) {
      map.set(sid, {
        session_id: sid,
        project_name: item.project_name,
        git_ref: item.git_ref,
        items: [],
        created_at: item.created_at,
        updated_at: item.created_at,
      })
    }
    const s = map.get(sid)!
    s.items.push(item)
    if (item.created_at < s.created_at) s.created_at = item.created_at
    if (item.created_at > s.updated_at) s.updated_at = item.created_at
  }
  for (const s of map.values()) {
    s.items.sort((a, b) => a.created_at - b.created_at)
  }
  return Array.from(map.values()).sort((a, b) => b.updated_at - a.updated_at)
}

export default function Sidebar({
  history,
  username,
  onNewChat,
  onHistoryClick,
  onLogout,
  onProfile,
}: Props) {
  const sessions = groupBySessions(history)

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
        {sessions.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-10 text-[#A8A59F]">
            <Clock size={18} strokeWidth={1.5} />
            <p className="text-xs text-center leading-relaxed">暂无历史记录</p>
          </div>
        ) : (
          <div className="space-y-0.5">
            <p className="text-[10px] font-medium text-[#A8A59F] uppercase tracking-widest px-2 mb-2">
              历史记录
            </p>
            {sessions.map((session) => (
              <button
                key={session.session_id}
                onClick={() => onHistoryClick(session)}
                className="w-full text-left px-3 py-2.5 rounded-lg hover:bg-[#EBE9E4] transition-colors duration-150 group"
              >
                <div className="flex items-start justify-between gap-1 mb-1">
                  <div className="flex items-center gap-1.5 flex-1 min-w-0">
                    <span className="text-[11px] font-medium text-[#1A1B1E] truncate">
                      {session.project_name}
                    </span>
                    <span className="text-[10px] text-[#A8A59F] bg-[#EBE9E4] px-1.5 py-0.5 rounded flex-shrink-0">
                      {session.git_ref}
                    </span>
                  </div>
                  <ChevronRight
                    size={12}
                    className="text-[#C5C2BC] opacity-0 group-hover:opacity-100 flex-shrink-0 mt-0.5 transition-opacity"
                  />
                </div>
                <p className="text-xs text-[#6B6B6B] truncate leading-relaxed">
                  {session.items[0].question}
                </p>
                <div className="flex items-center justify-between mt-0.5">
                  <p className="text-[10px] text-[#A8A59F]">{timeAgo(session.updated_at)}</p>
                  {session.items.length > 1 && (
                    <span className="flex items-center gap-0.5 text-[10px] text-[#A8A59F]">
                      <MessageSquare size={10} />
                      {session.items.length}
                    </span>
                  )}
                </div>
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="px-4 py-3 border-t border-[#E5E3DB] flex-shrink-0">
        {username ? (
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 min-w-0">
              <div className="w-5 h-5 rounded-full bg-[#EBE9E4] flex items-center justify-center flex-shrink-0">
                <span className="text-[10px] font-medium text-[#6B6B6B]">
                  {username[0]?.toUpperCase()}
                </span>
              </div>
              <span className="text-[11px] text-[#6B6B6B] truncate">{username}</span>
            </div>
            <div className="flex gap-1 flex-shrink-0">
              {onProfile && (
                <button
                  onClick={onProfile}
                  title="LLM 配置"
                  className="p-1 text-[#A8A59F] hover:text-[#1A1B1E] transition-colors rounded"
                >
                  <Settings size={14} />
                </button>
              )}
              {onLogout && (
                <button
                  onClick={onLogout}
                  title="退出登录"
                  className="p-1 text-[#A8A59F] hover:text-[#1A1B1E] transition-colors rounded"
                >
                  <LogOut size={14} />
                </button>
              )}
            </div>
          </div>
        ) : (
          <p className="text-[11px] text-[#A8A59F] leading-relaxed">
            基于源码的深度问答
          </p>
        )}
      </div>
    </aside>
  )
}
