import { AnimatePresence, motion } from 'motion/react';
import { Loader2, MapPin, Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { CitySuggestion } from '../types';

interface CitySearchRowProps {
  label: string;
  currentCity: string;
  placeholder: string;
  applyLabel: string;
  searchingLabel: string;
  noResultsLabel: string;
  suggestions: CitySuggestion[];
  loading: boolean;
  onQueryChange: (q: string) => void;
  onClearSearch: () => void;
  onApplyCity: (city: string) => void;
  onSelectSuggestion: (sug: CitySuggestion) => void;
}

export function CitySearchRow({
  label,
  currentCity,
  placeholder,
  applyLabel,
  searchingLabel,
  noResultsLabel,
  suggestions,
  loading,
  onQueryChange,
  onClearSearch,
  onApplyCity,
  onSelectSuggestion,
}: CitySearchRowProps) {
  const [inputValue, setInputValue] = useState(currentCity);
  const [open, setOpen] = useState(false);
  const [highlightIdx, setHighlightIdx] = useState<number>(-1);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const debounceRef = useRef<number | null>(null);

  useEffect(() => {
    if (!open) {
      setInputValue(currentCity);
    }
  }, [currentCity, open]);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
        onClearSearch();
      }
    };
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [onClearSearch]);

  const scheduleSearch = (next: string) => {
    if (debounceRef.current !== null) {
      window.clearTimeout(debounceRef.current);
    }
    const trimmed = next.trim();
    if (trimmed.length < 2) {
      onClearSearch();
      return;
    }
    debounceRef.current = window.setTimeout(() => {
      onQueryChange(trimmed);
    }, 220);
  };

  const commitManual = () => {
    const trimmed = inputValue.trim();
    if (trimmed) {
      onApplyCity(trimmed);
      setOpen(false);
      onClearSearch();
    }
  };

  const showDropdown = open && (loading || suggestions.length > 0 || inputValue.trim().length >= 2);

  return (
    <div ref={containerRef} className="relative px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span className="text-[13.5px] font-medium" style={{ color: 'var(--text-primary)' }}>
          {label}
        </span>
        <div className="flex flex-1 items-center justify-end gap-2" style={{ minWidth: 240 }}>
          <div className="relative w-full max-w-[260px]">
            <Search
              size={14}
              className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2"
              style={{ color: 'var(--text-tertiary)' }}
            />
            <input
              type="text"
              value={inputValue}
              placeholder={placeholder}
              onFocus={() => setOpen(true)}
              onChange={(e) => {
                const next = e.target.value;
                setInputValue(next);
                setOpen(true);
                setHighlightIdx(-1);
                scheduleSearch(next);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Escape') {
                  setOpen(false);
                  setInputValue(currentCity);
                  onClearSearch();
                } else if (e.key === 'ArrowDown') {
                  if (suggestions.length > 0) {
                    e.preventDefault();
                    setHighlightIdx((prev) => (prev + 1) % suggestions.length);
                  }
                } else if (e.key === 'ArrowUp') {
                  if (suggestions.length > 0) {
                    e.preventDefault();
                    setHighlightIdx((prev) =>
                      prev <= 0 ? suggestions.length - 1 : prev - 1
                    );
                  }
                } else if (e.key === 'Enter') {
                  e.preventDefault();
                  if (highlightIdx >= 0 && suggestions[highlightIdx]) {
                    const sug = suggestions[highlightIdx];
                    setInputValue(sug.name);
                    setOpen(false);
                    onSelectSuggestion(sug);
                  } else {
                    commitManual();
                  }
                }
              }}
              className="h-[34px] w-full rounded-[10px] border-0 pr-3 pl-8 text-[13px] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
              style={{
                background: 'var(--bg-input)',
                color: 'var(--text-primary)',
              }}
            />

            <AnimatePresence>
              {showDropdown && (
                <motion.div
                  initial={{ opacity: 0, y: -4, scale: 0.98 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: -4, scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 500, damping: 34 }}
                  className="absolute right-0 left-0 z-50 mt-1.5 overflow-hidden rounded-[12px]"
                  style={{
                    background: 'var(--bg-elevated)',
                    border: '1px solid var(--border-card)',
                    boxShadow: 'var(--glass-rim), var(--shadow-sheet)',
                    backdropFilter: 'blur(24px)',
                  }}
                >
                  {loading ? (
                    <div
                      className="flex items-center gap-2 px-3 py-2.5 text-[12px]"
                      style={{ color: 'var(--text-secondary)' }}
                    >
                      <Loader2 size={13} className="animate-spin" />
                      <span>{searchingLabel}</span>
                    </div>
                  ) : suggestions.length === 0 ? (
                    <div
                      className="px-3 py-2.5 text-[12px]"
                      style={{ color: 'var(--text-tertiary)' }}
                    >
                      {noResultsLabel}
                    </div>
                  ) : (
                    <div className="max-h-[196px] overflow-y-auto py-1">
                      {suggestions.map((sug, idx) => {
                        const active = idx === highlightIdx;
                        const sub = [sug.admin1, sug.country]
                          .filter(
                            (s): s is string =>
                              !!s &&
                              s.trim().length > 0 &&
                              s.trim().toLowerCase() !== sug.name.trim().toLowerCase()
                          )
                          .join(', ');
                        return (
                          <button
                            key={`${sug.name}-${sug.latitude}-${sug.longitude}`}
                            type="button"
                            onMouseEnter={() => setHighlightIdx(idx)}
                            onClick={() => {
                              setInputValue(sug.name);
                              setOpen(false);
                              onSelectSuggestion(sug);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2.5 border-0 px-3 py-2 text-left transition-colors"
                            style={{
                              background: active ? 'var(--accent-soft)' : 'transparent',
                              color: 'var(--text-primary)',
                            }}
                          >
                            <MapPin
                              size={13}
                              style={{ color: active ? 'var(--accent)' : 'var(--text-tertiary)' }}
                            />
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[12.5px] font-medium">{sug.name}</div>
                              {sub && (
                                <div
                                  className="truncate text-[11px]"
                                  style={{ color: 'var(--text-secondary)' }}
                                >
                                  {sub}
                                </div>
                              )}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  )}
                </motion.div>
              )}
            </AnimatePresence>
          </div>

          <button type="button" onClick={commitManual} className="ios-button ios-button-accent h-[34px]">
            {applyLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
