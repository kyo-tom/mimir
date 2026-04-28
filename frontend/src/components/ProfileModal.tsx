import { useState, useEffect } from 'react'
import { X, Eye, EyeOff } from 'lucide-react'
import type { LlmConfig } from '../types'

interface Props {
  token: string
  onClose: () => void
}

export default function ProfileModal({ token, onClose }: Props) {
  const [config, setConfig] = useState<LlmConfig>({
    protocol: 'anthropic',
    api_key: '',
    model: '',
    base_url: '',
  })
  const [saving, setSaving] = useState(false)
  const [saved, setSaved] = useState(false)
  const [saveError, setSaveError] = useState('')
  const [showKey, setShowKey] = useState(false)

  useEffect(() => {
    fetch('/api/profile/llm', {
      headers: { Authorization: `Bearer ${token}` },
    })
      .then((r) => r.json())
      .then((data: LlmConfig) => setConfig(data))
      .catch(() => {})
  }, [token])

  async function handleSave() {
    setSaving(true)
    setSaved(false)
    setSaveError('')
    try {
      const r = await fetch('/api/profile/llm', {
        method: 'PUT',
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Bearer ${token}`,
        },
        body: JSON.stringify(config),
      })
      if (!r.ok) {
        const err = await r.json().catch(() => ({}))
        setSaveError(err.error || `保存失败 (${r.status})`)
        return
      }
      setSaved(true)
      setTimeout(() => {
        setSaved(false)
        onClose()
      }, 800)
    } catch {
      setSaveError('网络错误，请重试')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="fixed inset-0 bg-black/30 flex items-center justify-center z-50" onClick={onClose}>
      <div
        className="bg-white rounded-xl shadow-lg border border-[#E5E3DB] p-6 w-96"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-base font-medium text-[#1A1B1E]">LLM 配置</h2>
          <button
            onClick={onClose}
            className="text-[#A8A59F] hover:text-[#1A1B1E] transition-colors"
          >
            <X size={18} />
          </button>
        </div>
        <div className="space-y-3">
          <div>
            <label className="text-xs text-[#6B6B6B] mb-1 block">协议</label>
            <select
              value={config.protocol}
              onChange={(e) => setConfig((c) => ({ ...c, protocol: e.target.value }))}
              className="w-full px-3 py-2 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
            >
              <option value="anthropic">Anthropic</option>
              <option value="openai">OpenAI / 兼容</option>
            </select>
          </div>
          <div>
            <label className="text-xs text-[#6B6B6B] mb-1 block">
              API Key（留空使用服务端默认）
            </label>
            <div className="relative">
              <input
                type={showKey ? 'text' : 'password'}
                value={config.api_key}
                onChange={(e) => setConfig((c) => ({ ...c, api_key: e.target.value }))}
                placeholder="sk-..."
                className="w-full px-3 py-2 pr-9 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
              />
              <button
                type="button"
                onClick={() => setShowKey((v) => !v)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[#A8A59F] hover:text-[#1A1B1E] transition-colors"
              >
                {showKey ? <EyeOff size={15} /> : <Eye size={15} />}
              </button>
            </div>
          </div>
          <div>
            <label className="text-xs text-[#6B6B6B] mb-1 block">
              Model（留空使用默认）
            </label>
            <input
              type="text"
              value={config.model}
              onChange={(e) => setConfig((c) => ({ ...c, model: e.target.value }))}
              placeholder="claude-sonnet-4-6"
              className="w-full px-3 py-2 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
            />
          </div>
          <div>
            <label className="text-xs text-[#6B6B6B] mb-1 block">
              Base URL（留空使用默认）
            </label>
            <input
              type="text"
              value={config.base_url}
              onChange={(e) => setConfig((c) => ({ ...c, base_url: e.target.value }))}
              placeholder="https://api.anthropic.com"
              className="w-full px-3 py-2 text-sm border border-[#E5E3DB] rounded-lg focus:outline-none focus:border-[#C5C2BC] bg-white"
            />
          </div>
        </div>
        {saveError && (
          <p className="text-xs text-red-500 mt-3">{saveError}</p>
        )}
        <div className="flex justify-end gap-2 mt-4">
          <button
            onClick={onClose}
            className="px-4 py-2 text-sm text-[#6B6B6B] hover:text-[#1A1B1E] transition-colors"
          >
            取消
          </button>
          <button
            onClick={handleSave}
            disabled={saving}
            className="px-4 py-2 text-sm bg-[#1A1B1E] text-white rounded-lg hover:bg-[#2d2e33] disabled:opacity-50 transition-colors"
          >
            {saved ? '已保存 ✓' : saving ? '保存中...' : '保存'}
          </button>
        </div>
      </div>
    </div>
  )
}
