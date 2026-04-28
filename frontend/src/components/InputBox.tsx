import { useRef, useEffect } from 'react'
import { ArrowUp, RotateCcw, Square } from 'lucide-react'
import RefCombobox from './RefCombobox'

interface Props {
  projects: Record<string, string>
  projectName: string
  gitRef: string
  repoUrl: string
  question: string
  isLoading: boolean
  onProjectChange: (name: string) => void
  onGitRefChange: (v: string) => void
  onRepoUrlChange: (v: string) => void
  onQuestionChange: (v: string) => void
  onSubmit: () => void
  onCancel: () => void
  onClear: () => void
}

export default function InputBox({
  projects,
  projectName,
  gitRef,
  repoUrl,
  question,
  isLoading,
  onProjectChange,
  onGitRefChange,
  onRepoUrlChange,
  onQuestionChange,
  onSubmit,
  onCancel,
  onClear,
}: Props) {
  const textareaRef = useRef<HTMLTextAreaElement>(null)
  const isManual = projectName === '__manual__'
  const canSubmit = !isLoading && gitRef.trim() && question.trim() && (repoUrl.trim() || !isManual)

  // Auto-resize textarea
  useEffect(() => {
    const el = textareaRef.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = Math.min(el.scrollHeight, 200) + 'px'
  }, [question])

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault()
      if (canSubmit) onSubmit()
    }
  }

  return (
    <div className="flex-shrink-0 border-t border-[#E5E3DB] bg-[#FAF9F6]">
      <div className="max-w-3xl mx-auto px-4 py-4">
        {/* Top row: project + git ref */}
        <div className="flex gap-2 mb-2">
          {/* Project selector */}
          <div className="flex-1">
            <select
              value={projectName}
              onChange={(e) => onProjectChange(e.target.value)}
              className="w-full bg-[#F3F2EF] border border-[#E5E3DB] rounded-lg px-3 py-1.5 text-sm text-[#1A1B1E] appearance-none focus:outline-none focus:border-stone-400 transition-colors cursor-pointer"
              style={{
                backgroundImage: `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 12 12'%3E%3Cpath fill='%236B6B6B' d='M6 8L1 3h10z'/%3E%3C/svg%3E")`,
                backgroundRepeat: 'no-repeat',
                backgroundPosition: 'right 10px center',
                paddingRight: '28px',
              }}
            >
              {Object.keys(projects).map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
              <option value="__manual__">── 手动输入 ──</option>
            </select>
          </div>

          {/* Git ref combobox */}
          <RefCombobox
            value={gitRef}
            onChange={onGitRefChange}
            projectName={projectName}
            disabled={isLoading}
          />
        </div>

        {/* Repo URL (manual mode) */}
        {isManual && (
          <div className="mb-2">
            <input
              value={repoUrl}
              onChange={(e) => onRepoUrlChange(e.target.value)}
              placeholder="git@gitlab.yourcompany.com:org/project.git"
              className="w-full bg-[#F3F2EF] border border-[#E5E3DB] rounded-lg px-3 py-1.5 text-sm text-[#1A1B1E] placeholder-[#A8A59F] focus:outline-none focus:border-stone-400 transition-colors font-mono"
            />
          </div>
        )}

        {/* Main input box */}
        <div className="relative flex flex-col bg-white border border-[#E5E3DB] rounded-2xl shadow-[0_2px_8px_rgba(0,0,0,0.04)] focus-within:border-stone-300 focus-within:ring-1 focus-within:ring-stone-200 transition-all duration-200">
          {/* Repo URL auto-filled indicator */}
          {!isManual && repoUrl && (
            <div className="px-4 pt-3 pb-0">
              <span className="text-[11px] font-mono text-[#A8A59F] truncate block">{repoUrl}</span>
            </div>
          )}

          {/* Textarea */}
          <textarea
            ref={textareaRef}
            value={question}
            onChange={(e) => onQuestionChange(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="请输入你的问题..."
            rows={2}
            className="w-full bg-transparent px-4 pt-3 pb-2 text-[15px] text-[#1A1B1E] placeholder-[#C5C2BC] focus:outline-none resize-none leading-relaxed"
            style={{ minHeight: '64px', maxHeight: '200px' }}
          />

          {/* Bottom bar */}
          <div className="flex items-center justify-between px-3 pb-3 pt-1">
            <div className="flex items-center gap-2">
              <span className="text-[11px] text-[#C5C2BC]">Ctrl + Enter 发送</span>
            </div>

            <div className="flex items-center gap-2">
              {/* Clear */}
              <button
                onClick={onClear}
                title="清空对话"
                className="p-1.5 text-stone-400 rounded-lg hover:bg-stone-100 hover:text-stone-600 transition-colors duration-150"
              >
                <RotateCcw size={15} strokeWidth={1.8} />
              </button>

              {/* Cancel / Submit */}
              {isLoading ? (
                <button
                  onClick={onCancel}
                  className="p-2 rounded-lg bg-stone-100 text-stone-500 hover:bg-stone-200 hover:text-stone-700 transition-all duration-150"
                  title="取消"
                >
                  <Square size={16} strokeWidth={2} className="fill-current" />
                </button>
              ) : (
                <button
                  onClick={onSubmit}
                  disabled={!canSubmit}
                  className={`p-2 rounded-lg transition-all duration-150 ${
                    canSubmit
                      ? 'bg-terra text-white hover:bg-[#C96745] shadow-sm'
                      : 'bg-stone-100 text-stone-300 cursor-not-allowed'
                  }`}
                >
                  <ArrowUp size={16} strokeWidth={2.5} />
                </button>
              )}
            </div>
          </div>
        </div>

        <p className="text-center text-[11px] text-[#C5C2BC] mt-2">
          Mimir 会自动 clone 源码并搜索相关实现。
        </p>
      </div>
    </div>
  )
}
