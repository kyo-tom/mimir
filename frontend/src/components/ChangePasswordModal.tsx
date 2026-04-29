import { useState } from 'react'
import { X, Eye, EyeOff } from 'lucide-react'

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

interface Props {
  token: string
  onClose: () => void
  onLogout: () => void
}

export default function ChangePasswordModal({ token, onClose, onLogout }: Props) {
  const [currentPassword, setCurrentPassword] = useState('')
  const [newPassword, setNewPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState('')
  const [success, setSuccess] = useState(false)
  const [loading, setLoading] = useState(false)

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault()
    if (newPassword !== confirm) {
      setError('两次输入的新密码不一致')
      return
    }
    setLoading(true)
    setError('')
    try {
      const r = await fetch('/api/profile/password', {
        method: 'PUT',
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({ current_password: currentPassword, new_password: newPassword }),
      })
      const data = await r.json()
      if (!r.ok) {
        setError(data.error || '修改失败')
        return
      }
      setSuccess(true)
      setTimeout(() => onLogout(), 1500)
    } catch {
      setError('网络错误，请重试')
    } finally {
      setLoading(false)
    }
  }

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

        <h2 className="text-sm font-semibold text-[#1A1B1E] mb-5">修改密码</h2>

        {success ? (
          <div className="text-center py-4">
            <p className="text-sm text-green-600 mb-4">密码修改成功，即将退出登录…</p>
            <button
              onClick={onClose}
              className="px-4 py-1.5 bg-[#1A1B1E] text-white text-sm rounded-lg hover:bg-[#2d2e33] transition-colors"
            >
              关闭
            </button>
          </div>
        ) : (
          <form onSubmit={handleSubmit} className="space-y-3">
            <PasswordInput placeholder="当前密码" value={currentPassword} onChange={setCurrentPassword} autoFocus />
            <PasswordInput placeholder="新密码" value={newPassword} onChange={setNewPassword} />
            <PasswordInput placeholder="确认新密码" value={confirm} onChange={setConfirm} />
            {error && <p className="text-xs text-red-500">{error}</p>}
            <button
              type="submit"
              disabled={loading}
              className="w-full py-2 bg-[#1A1B1E] text-white text-sm rounded-lg hover:bg-[#2d2e33] disabled:opacity-50 transition-colors"
            >
              {loading ? '修改中...' : '确认修改'}
            </button>
          </form>
        )}
      </div>
    </div>
  )
}
