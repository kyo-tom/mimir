import { useState, useRef, useEffect, useCallback } from 'react'
import { ChevronDown, Tag, GitBranch, Loader } from 'lucide-react'

interface RefsData {
  branches: string[]
  tags: string[]
}

interface Props {
  value: string
  onChange: (v: string) => void
  projectName: string
  disabled?: boolean
}

export default function RefCombobox({ value, onChange, projectName, disabled }: Props) {
  const [open, setOpen] = useState(false)
  const [filter, setFilter] = useState('')
  const [refs, setRefs] = useState<RefsData>({ branches: [], tags: [] })
  const [loading, setLoading] = useState(false)
  const [activeIdx, setActiveIdx] = useState(-1)

  const containerRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  // Fetch refs when project changes
  useEffect(() => {
    if (!projectName || projectName === '__manual__') {
      setRefs({ branches: [], tags: [] })
      return
    }
    setLoading(true)
    fetch(`/api/refs/${encodeURIComponent(projectName)}`)
      .then((r) => r.json())
      .then((data: RefsData) => setRefs(data))
      .catch(() => setRefs({ branches: [], tags: [] }))
      .finally(() => setLoading(false))
  }, [projectName])

  // Close on outside click
  useEffect(() => {
    function handleClick(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false)
        setFilter('')
        setActiveIdx(-1)
      }
    }
    document.addEventListener('mousedown', handleClick)
    return () => document.removeEventListener('mousedown', handleClick)
  }, [])

  // Build filtered list: branches first, then tags
  const q = filter.toLowerCase()
  const filteredBranches = refs.branches.filter(
    (b) => !q || b.toLowerCase().includes(q),
  )
  const filteredTags = refs.tags.filter(
    (t) => !q || t.toLowerCase().includes(q),
  )
  const hasRefs = filteredBranches.length > 0 || filteredTags.length > 0

  // Flat list for keyboard navigation
  const flatItems: Array<{ kind: 'branch' | 'tag'; name: string }> = [
    ...filteredBranches.map((b) => ({ kind: 'branch' as const, name: b })),
    ...filteredTags.map((t) => ({ kind: 'tag' as const, name: t })),
  ]

  const selectItem = useCallback(
    (name: string) => {
      onChange(name)
      setOpen(false)
      setFilter('')
      setActiveIdx(-1)
    },
    [onChange],
  )

  function handleInputChange(e: React.ChangeEvent<HTMLInputElement>) {
    const v = e.target.value
    onChange(v)
    setFilter(v)
    setOpen(true)
    setActiveIdx(-1)
  }

  function handleFocus() {
    setFilter('')
    setOpen(true)
    setActiveIdx(-1)
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        setOpen(true)
        return
      }
      return
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      setActiveIdx((i) => Math.min(i + 1, flatItems.length - 1))
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      setActiveIdx((i) => Math.max(i - 1, -1))
    } else if (e.key === 'Enter') {
      e.preventDefault()
      if (activeIdx >= 0 && flatItems[activeIdx]) {
        selectItem(flatItems[activeIdx].name)
      } else {
        setOpen(false)
        setFilter('')
      }
    } else if (e.key === 'Escape') {
      setOpen(false)
      setFilter('')
      setActiveIdx(-1)
    }
  }

  // Scroll active item into view
  useEffect(() => {
    if (!listRef.current || activeIdx < 0) return
    const el = listRef.current.querySelector(`[data-idx="${activeIdx}"]`)
    el?.scrollIntoView({ block: 'nearest' })
  }, [activeIdx])

  const noRefsYet =
    !loading && refs.branches.length === 0 && refs.tags.length === 0

  return (
    <div ref={containerRef} className="relative flex-1">
      <div
        className={`flex items-center bg-[#F3F2EF] border rounded-lg transition-all duration-150 ${
          open
            ? 'border-stone-400 ring-1 ring-stone-200'
            : 'border-[#E5E3DB] hover:border-stone-300'
        }`}
      >
        <input
          ref={inputRef}
          value={open && filter !== '' ? filter : value}
          onChange={handleInputChange}
          onFocus={handleFocus}
          onKeyDown={handleKeyDown}
          placeholder="Tag / Branch"
          disabled={disabled}
          className="flex-1 bg-transparent px-3 py-1.5 text-sm text-[#1A1B1E] placeholder-[#A8A59F] focus:outline-none font-mono min-w-0 disabled:opacity-50"
        />
        <button
          type="button"
          tabIndex={-1}
          onClick={() => {
            if (open) {
              setOpen(false)
              setFilter('')
            } else {
              setOpen(true)
              inputRef.current?.focus()
            }
          }}
          className="pr-2.5 text-[#A8A59F] hover:text-[#6B6B6B] transition-colors flex-shrink-0"
        >
          {loading ? (
            <Loader size={13} className="animate-spin-slow" />
          ) : (
            <ChevronDown
              size={13}
              className={`transition-transform duration-150 ${open ? 'rotate-180' : ''}`}
            />
          )}
        </button>
      </div>

      {/* Dropdown */}
      {open && (
        <div className="absolute z-50 top-full left-0 right-0 mt-1 bg-white border border-[#E5E3DB] rounded-xl shadow-[0_4px_16px_rgba(0,0,0,0.08)] overflow-hidden">
          <div
            ref={listRef}
            className="max-h-64 overflow-y-auto py-1"
          >
            {loading && (
              <div className="flex items-center gap-2 px-3 py-3 text-xs text-[#A8A59F]">
                <Loader size={12} className="animate-spin-slow" />
                加载分支和标签...
              </div>
            )}

            {!loading && noRefsYet && (
              <div className="px-3 py-3 text-xs text-[#A8A59F]">
                仓库尚未 clone，提问后将自动初始化。
              </div>
            )}

            {!loading && !noRefsYet && !hasRefs && (
              <div className="px-3 py-2 text-xs text-[#A8A59F]">
                无匹配结果，将使用手动输入的值
              </div>
            )}

            {/* Branches */}
            {filteredBranches.length > 0 && (
              <>
                <div className="flex items-center gap-1.5 px-3 pt-2 pb-1">
                  <GitBranch size={10} className="text-[#A8A59F]" />
                  <span className="text-[10px] font-semibold text-[#A8A59F] uppercase tracking-widest">
                    分支
                  </span>
                </div>
                {filteredBranches.map((branch, i) => (
                  <button
                    key={`b-${branch}`}
                    data-idx={i}
                    type="button"
                    onMouseDown={(e) => {
                      e.preventDefault()
                      selectItem(branch)
                    }}
                    onMouseEnter={() => setActiveIdx(i)}
                    className={`w-full text-left px-3 py-1.5 text-sm font-mono transition-colors duration-75 flex items-center gap-2 ${
                      activeIdx === i
                        ? 'bg-[#F3F2EF] text-[#1A1B1E]'
                        : 'text-[#1A1B1E] hover:bg-[#F8F7F4]'
                    } ${value === branch ? 'text-terra font-medium' : ''}`}
                  >
                    {value === branch && (
                      <span className="w-1.5 h-1.5 rounded-full bg-terra flex-shrink-0" />
                    )}
                    {value !== branch && <span className="w-1.5 flex-shrink-0" />}
                    {branch}
                  </button>
                ))}
              </>
            )}

            {/* Tags */}
            {filteredTags.length > 0 && (
              <>
                <div
                  className={`flex items-center gap-1.5 px-3 pb-1 ${
                    filteredBranches.length > 0 ? 'pt-2 border-t border-[#F0EEE9] mt-1' : 'pt-2'
                  }`}
                >
                  <Tag size={10} className="text-[#A8A59F]" />
                  <span className="text-[10px] font-semibold text-[#A8A59F] uppercase tracking-widest">
                    标签
                  </span>
                </div>
                {filteredTags.map((tag, i) => {
                  const flatIdx = filteredBranches.length + i
                  return (
                    <button
                      key={`t-${tag}`}
                      data-idx={flatIdx}
                      type="button"
                      onMouseDown={(e) => {
                        e.preventDefault()
                        selectItem(tag)
                      }}
                      onMouseEnter={() => setActiveIdx(flatIdx)}
                      className={`w-full text-left px-3 py-1.5 text-sm font-mono transition-colors duration-75 flex items-center gap-2 ${
                        activeIdx === flatIdx
                          ? 'bg-[#F3F2EF] text-[#1A1B1E]'
                          : 'text-[#1A1B1E] hover:bg-[#F8F7F4]'
                      } ${value === tag ? 'text-terra font-medium' : ''}`}
                    >
                      {value === tag && (
                        <span className="w-1.5 h-1.5 rounded-full bg-terra flex-shrink-0" />
                      )}
                      {value !== tag && <span className="w-1.5 flex-shrink-0" />}
                      {tag}
                    </button>
                  )
                })}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
