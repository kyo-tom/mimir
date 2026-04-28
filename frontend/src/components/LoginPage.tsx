import { useState } from 'react'

interface Props {
  onLogin: (token: string, username: string) => void
}

export default function LoginPage({ onLogin }: Props) {
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    setLoading(true)
    setError('')
    try {
      const r = await fetch('/api/auth/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ username, password }),
      })
      if (!r.ok) {
        setError('用户名或密码错误')
        return
      }
      const data = await r.json()
      onLogin(data.token, data.user.username)
    } catch {
      setError('网络错误，请重试')
    } finally {
      setLoading(false)
    }
  }

  return (
    <div className="flex h-screen items-center justify-center bg-[#FAF9F6]">
      <div className="bg-white rounded-xl shadow-sm border border-[#E5E3DB] p-8 w-80">
        <div className="flex items-center gap-2.5 mb-6">
          <div className="w-7 h-7 rounded-full bg-terra flex items-center justify-center flex-shrink-0">
            <span className="text-white text-xs font-bold leading-none">M</span>
          </div>
          <span className="font-serif text-lg font-normal text-[#1A1B1E] tracking-tight">Mimir</span>
        </div>
        <h2 className="text-base font-medium text-[#1A1B1E] mb-4">登录</h2>
        <form onSubmit={handleSubmit} className="space-y-3">
          <input
            type="text"
            placeholder="用户名"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            className="w-full px-3 py-2 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
            required
            autoFocus
          />
          <input
            type="password"
            placeholder="密码"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            className="w-full px-3 py-2 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
            required
          />
          {error && <p className="text-xs text-red-500">{error}</p>}
          <button
            type="submit"
            disabled={loading}
            className="w-full py-2 bg-[#1A1B1E] text-white text-sm rounded-lg hover:bg-[#2d2e33] disabled:opacity-50 transition-colors"
          >
            {loading ? '登录中...' : '登录'}
          </button>
        </form>
      </div>
    </div>
  )
}
