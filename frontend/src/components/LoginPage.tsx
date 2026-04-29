import { useState } from 'react'
import { Eye, EyeOff } from 'lucide-react'

interface Props {
  onLogin: (token: string, username: string) => void
}

function PasswordInput({
  placeholder,
  value,
  onChange,
  autoFocus,
}: {
  placeholder: string
  value: string
  onChange: (v: string) => void
  autoFocus?: boolean
}) {
  const [show, setShow] = useState(false)
  return (
    <div className="relative">
      <input
        type={show ? 'text' : 'password'}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full px-3 py-2 pr-9 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
        required
        autoFocus={autoFocus}
      />
      <button
        type="button"
        onClick={() => setShow((v) => !v)}
        className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#A8A59F] hover:text-[#6B6B6B] transition-colors"
        tabIndex={-1}
      >
        {show ? <EyeOff size={14} /> : <Eye size={14} />}
      </button>
    </div>
  )
}

export default function LoginPage({ onLogin }: Props) {
  const [mode, setMode] = useState<'login' | 'register'>('login')
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(false)

  function switchMode(m: 'login' | 'register') {
    setMode(m)
    setError('')
    setConfirm('')
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (mode === 'register' && password !== confirm) {
      setError('两次输入的密码不一致')
      return
    }
    setLoading(true)
    setError('')
    try {
      const url = mode === 'login' ? '/api/auth/login' : '/api/auth/register'
      const r = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ username, password }),
      })
      const data = await r.json()
      if (!r.ok) {
        setError(data.error || (mode === 'login' ? '用户名或密码错误' : '注册失败'))
        return
      }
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

        <div className="flex gap-4 mb-5 border-b border-[#E5E3DB]">
          <button
            onClick={() => switchMode('login')}
            className={`pb-2 text-sm font-medium border-b-2 transition-colors ${
              mode === 'login'
                ? 'border-[#1A1B1E] text-[#1A1B1E]'
                : 'border-transparent text-[#A8A59F] hover:text-[#6B6B6B]'
            }`}
          >
            登录
          </button>
          <button
            onClick={() => switchMode('register')}
            className={`pb-2 text-sm font-medium border-b-2 transition-colors ${
              mode === 'register'
                ? 'border-[#1A1B1E] text-[#1A1B1E]'
                : 'border-transparent text-[#A8A59F] hover:text-[#6B6B6B]'
            }`}
          >
            注册
          </button>
        </div>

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
          <PasswordInput placeholder="密码" value={password} onChange={setPassword} />
          {mode === 'register' && (
            <PasswordInput placeholder="确认密码" value={confirm} onChange={setConfirm} />
          )}
          {error && <p className="text-xs text-red-500">{error}</p>}
          <button
            type="submit"
            disabled={loading}
            className="w-full py-2 bg-[#1A1B1E] text-white text-sm rounded-lg hover:bg-[#2d2e33] disabled:opacity-50 transition-colors"
          >
            {loading
              ? mode === 'login' ? '登录中...' : '注册中...'
              : mode === 'login' ? '登录' : '注册'}
          </button>
        </form>
      </div>
    </div>
  )
}
