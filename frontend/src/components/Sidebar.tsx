import { useState, useRef, useEffect } from 'react'
import { Plus, Clock, MessageSquare, LogOut, Settings, Trash2, Star, BarChart2, PanelLeftClose, PanelLeftOpen, KeyRound } from 'lucide-react'
import type { HistoryItem, HistorySession } from '../types'

interface Props {
  history: HistoryItem[]
  username?: string
  onNewChat: () => void
  onHistoryClick: (session: HistorySession) => void
  onDeleteSession?: (sessionId: string) => void
  onPinSession?: (sessionId: string, pinned: boolean) => void
  onLogout?: () => void
  onProfile?: () => void
  onStats?: () => void
  onChangePassword?: () => void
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
        pinned: item.pinned,
      })
    }
    const s = map.get(sid)!
    s.items.push(item)
    if (item.created_at < s.created_at) s.created_at = item.created_at
    if (item.created_at > s.updated_at) s.updated_at = item.created_at
    if (item.pinned) s.pinned = true
  }
  for (const s of map.values()) {
    s.items.sort((a, b) => a.created_at - b.created_at)
  }
  return Array.from(map.values()).sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
    return b.updated_at - a.updated_at
  })
}

export default function Sidebar({
  history,
  username,
  onNewChat,
  onHistoryClick,
  onDeleteSession,
  onPinSession,
  onLogout,
  onProfile,
  onStats,
  onChangePassword,
}: Props) {
  const sessions = groupBySessions(history)
  const [collapsed, setCollapsed] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!menuOpen) return
    function handleClick(e: MouseEvent) {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false)
      }
    }
    document.addEventListener('mousedown', handleClick)
    return () => document.removeEventListener('mousedown', handleClick)
  }, [menuOpen])

  if (collapsed) {
    return (
      <aside className="w-10 flex-shrink-0 bg-surface border-r border-[#E5E3DB] flex flex-col h-full overflow-hidden transition-all duration-200">
        <div className="flex flex-col items-center pt-4 gap-3">
          <button
            onClick={() => setCollapsed(false)}
            title="展开侧边栏"
            className="p-1.5 text-[#A8A59F] hover:text-[#1A1B1E] hover:bg-[#EBE9E4] rounded transition-colors"
          >
            <PanelLeftOpen size={15} />
          </button>
          <button
            onClick={onNewChat}
            title="新建对话"
            className="p-1.5 text-[#A8A59F] hover:text-[#1A1B1E] hover:bg-[#EBE9E4] rounded transition-colors"
          >
            <Plus size={15} />
          </button>
        </div>
      </aside>
    )
  }

  return (
    <aside className="w-64 flex-shrink-0 bg-surface border-r border-[#E5E3DB] flex flex-col h-full overflow-hidden transition-all duration-200">
      {/* Logo */}
      <div className="px-5 pt-6 pb-4 flex-shrink-0">
        <div className="flex items-center justify-between mb-5">
          <div className="flex items-center gap-2.5">
            <div className="w-7 h-7 rounded-full bg-terra flex items-center justify-center flex-shrink-0">
              <span className="text-white text-xs font-bold leading-none">M</span>
            </div>
            <span className="font-serif text-lg font-normal text-[#1A1B1E] tracking-tight">Mimir</span>
          </div>
          <button
            onClick={() => setCollapsed(true)}
            title="收起侧边栏"
            className="p-1 text-[#A8A59F] hover:text-[#1A1B1E] hover:bg-[#EBE9E4] rounded transition-colors"
          >
            <PanelLeftClose size={15} />
          </button>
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
              <div
                key={session.session_id}
                onClick={() => onHistoryClick(session)}
                className="w-full text-left px-3 py-2.5 rounded-lg hover:bg-[#EBE9E4] transition-colors duration-150 group cursor-pointer"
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
                  <div className="flex items-center gap-0.5 flex-shrink-0 opacity-0 group-hover:opacity-100 transition-opacity">
                    {onPinSession && (
                      <button
                        onClick={(e) => { e.stopPropagation(); onPinSession(session.session_id, !session.pinned) }}
                        title={session.pinned ? '取消置顶' : '置顶'}
                        className="p-0.5 rounded hover:bg-[#D4D2CC] transition-colors"
                      >
                        <Star
                          size={11}
                          className={session.pinned ? 'text-amber-400 fill-amber-400' : 'text-[#A8A59F]'}
                        />
                      </button>
                    )}
                    {onDeleteSession && (
                      <button
                        onClick={(e) => { e.stopPropagation(); onDeleteSession(session.session_id) }}
                        title="删除"
                        className="p-0.5 rounded hover:bg-[#D4D2CC] transition-colors"
                      >
                        <Trash2 size={11} className="text-[#A8A59F] hover:text-red-400 transition-colors" />
                      </button>
                    )}
                  </div>
                </div>
                <p className="text-xs text-[#6B6B6B] truncate leading-relaxed">
                  {session.items[0].question}
                </p>
                <div className="flex items-center justify-between mt-0.5">
                  <p className="text-[10px] text-[#A8A59F]">{timeAgo(session.updated_at)}</p>
                  <div className="flex items-center gap-1.5">
                    {session.pinned && (
                      <Star size={9} className="text-amber-400 fill-amber-400" />
                    )}
                    {session.items.length > 1 && (
                      <span className="flex items-center gap-0.5 text-[10px] text-[#A8A59F]">
                        <MessageSquare size={10} />
                        {session.items.length}
                      </span>
                    )}
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="px-4 py-3 border-t border-[#E5E3DB] flex-shrink-0">
        {username ? (
          <div className="relative" ref={menuRef}>
            <div className="flex items-center justify-between">
              <button
                onClick={() => setMenuOpen((v) => !v)}
                className="flex items-center gap-2 min-w-0 flex-1 px-1 py-0.5 rounded hover:bg-[#EBE9E4] transition-colors"
              >
                <div className="w-5 h-5 rounded-full bg-[#EBE9E4] flex items-center justify-center flex-shrink-0">
                  <span className="text-[10px] font-medium text-[#6B6B6B]">
                    {username[0]?.toUpperCase()}
                  </span>
                </div>
                <span className="text-[11px] text-[#6B6B6B] truncate">{username}</span>
              </button>
              {onLogout && (
                <button
                  onClick={onLogout}
                  title="退出登录"
                  className="p-1 text-[#A8A59F] hover:text-[#1A1B1E] transition-colors rounded flex-shrink-0"
                >
                  <LogOut size={14} />
                </button>
              )}
            </div>

            {menuOpen && (
              <div className="absolute bottom-full left-0 mb-1 w-44 bg-white border border-[#E5E3DB] rounded-lg shadow-lg overflow-hidden z-10">
                {onProfile && (
                  <button
                    onClick={() => { setMenuOpen(false); onProfile() }}
                    className="w-full flex items-center gap-2.5 px-3 py-2.5 text-xs text-[#1A1B1E] hover:bg-[#FAF9F6] transition-colors"
                  >
                    <Settings size={13} className="text-[#6B6B6B]" />
                    LLM 配置
                  </button>
                )}
                {onStats && (
                  <button
                    onClick={() => { setMenuOpen(false); onStats() }}
                    className="w-full flex items-center gap-2.5 px-3 py-2.5 text-xs text-[#1A1B1E] hover:bg-[#FAF9F6] transition-colors"
                  >
                    <BarChart2 size={13} className="text-[#6B6B6B]" />
                    使用统计
                  </button>
                )}
                {onChangePassword && (
                  <button
                    onClick={() => { setMenuOpen(false); onChangePassword() }}
                    className="w-full flex items-center gap-2.5 px-3 py-2.5 text-xs text-[#1A1B1E] hover:bg-[#FAF9F6] transition-colors"
                  >
                    <KeyRound size={13} className="text-[#6B6B6B]" />
                    修改密码
                  </button>
                )}
              </div>
            )}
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
