import { useEffect, useState } from 'react'
import { X, MessageSquare, LogIn } from 'lucide-react'

interface Stats {
  question_count: number
  login_count: number
}

interface Props {
  token: string
  username: string
  onClose: () => void
}

export default function StatsModal({ token, username, onClose }: Props) {
  const [stats, setStats] = useState<Stats | null>(null)
  const [error, setError] = useState('')

  useEffect(() => {
    fetch('/api/profile/stats', {
      headers: { Authorization: `Bearer ${token}` },
    })
      .then((r) => r.json())
      .then((data) => setStats(data))
      .catch(() => setError('加载失败'))
  }, [token])

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30" onClick={onClose}>
      <div
        className="bg-white rounded-xl shadow-xl w-80 p-6 relative"
        onClick={(e) => e.stopPropagation()}
      >
        <button
          onClick={onClose}
          className="absolute top-4 right-4 text-[#A8A59F] hover:text-[#1A1B1E] transition-colors"
        >
          <X size={16} />
        </button>

        <h2 className="text-sm font-semibold text-[#1A1B1E] mb-1">使用统计</h2>
        <p className="text-[11px] text-[#A8A59F] mb-5">{username}</p>

        {error && <p className="text-xs text-red-400">{error}</p>}

        {!stats && !error && (
          <p className="text-xs text-[#A8A59F]">加载中…</p>
        )}

        {stats && (
          <div className="space-y-3">
            <div className="flex items-center justify-between px-4 py-3 bg-[#FAF9F6] rounded-lg">
              <div className="flex items-center gap-2.5">
                <MessageSquare size={15} className="text-terra" />
                <span className="text-xs text-[#6B6B6B]">累计提问</span>
              </div>
              <span className="text-lg font-semibold text-[#1A1B1E]">{stats.question_count}</span>
            </div>
            <div className="flex items-center justify-between px-4 py-3 bg-[#FAF9F6] rounded-lg">
              <div className="flex items-center gap-2.5">
                <LogIn size={15} className="text-terra" />
                <span className="text-xs text-[#6B6B6B]">登录次数</span>
              </div>
              <span className="text-lg font-semibold text-[#1A1B1E]">{stats.login_count}</span>
            </div>
          </div>
        )}
      </div>
    </div>
  )
}
