import { useLayoutEffect, useRef, useState } from "react";
import { PlayIcon } from "./icons";

/**
 * The script editor: a plain textarea with a line-number gutter.
 *
 * Script lines wrap, so a gutter row must be as tall as its line is on
 * screen. An invisible mirror, styled exactly like the textarea, measures each
 * line's wrapped height; the gutter follows the textarea's scroll. The line
 * under the cursor carries a play marker that previews it.
 */
export default function Editor({
  value,
  onChange,
  onCaret,
  caretLine,
  onPlayLine,
  canPlay,
  onKeyDown,
  placeholder,
  disabled,
  textareaRef,
}: {
  value: string;
  onChange: (value: string, caret: number) => void;
  onCaret: (caret: number) => void;
  caretLine: number;
  onPlayLine: (line: number) => void;
  canPlay: boolean;
  onKeyDown: (e: React.KeyboardEvent<HTMLTextAreaElement>) => void;
  placeholder: string;
  disabled: boolean;
  textareaRef: React.MutableRefObject<HTMLTextAreaElement | null>;
}) {
  const mirror = useRef<HTMLDivElement | null>(null);
  const [heights, setHeights] = useState<number[]>([]);
  const [scroll, setScroll] = useState(0);
  const [width, setWidth] = useState(0);
  const lines = value.split("\n");

  useLayoutEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    const ro = new ResizeObserver(() => setWidth(ta.clientWidth));
    ro.observe(ta);
    return () => ro.disconnect();
  }, [textareaRef]);

  useLayoutEffect(() => {
    const ta = textareaRef.current;
    const m = mirror.current;
    if (!ta || !m) return;
    const cs = getComputedStyle(ta);
    const padX = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight);
    Object.assign(m.style, {
      width: `${ta.clientWidth - padX}px`,
      font: cs.font,
      letterSpacing: cs.letterSpacing,
      lineHeight: cs.lineHeight,
      tabSize: cs.tabSize,
    });
    setHeights(Array.from(m.children).map((c) => (c as HTMLElement).offsetHeight));
  }, [value, width, textareaRef]);

  const top = textareaRef.current
    ? parseFloat(getComputedStyle(textareaRef.current).paddingTop)
    : 12;

  return (
    <div className={disabled ? "editor disabled" : "editor"}>
      <div className="gutter" aria-hidden="true">
        <div style={{ transform: `translateY(${top - scroll}px)` }}>
          {lines.map((_, i) => (
            <div
              key={i}
              className={i === caretLine ? "gutter-row current" : "gutter-row"}
              style={{ height: heights[i] ?? undefined }}
            >
              {i === caretLine && canPlay && lines[i].trim() ? (
                <button
                  className="gutter-play"
                  tabIndex={-1}
                  title="Hear this line (Ctrl + Enter)"
                  // Keep the cursor where it is.
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => onPlayLine(i)}
                >
                  <PlayIcon size={10} />
                </button>
              ) : null}
              <span className="gutter-num">{i + 1}</span>
            </div>
          ))}
        </div>
      </div>
      <textarea
        ref={textareaRef}
        className="script"
        value={value}
        onChange={(e) => onChange(e.target.value, e.target.selectionStart)}
        onKeyUp={(e) => onCaret(e.currentTarget.selectionStart)}
        onClick={(e) => onCaret(e.currentTarget.selectionStart)}
        onSelect={(e) => onCaret(e.currentTarget.selectionStart)}
        onScroll={(e) => setScroll(e.currentTarget.scrollTop)}
        onKeyDown={onKeyDown}
        placeholder={placeholder}
        spellCheck
        disabled={disabled}
        aria-label="Script"
      />
      <div ref={mirror} className="editor-mirror" aria-hidden="true">
        {lines.map((l, i) => (
          // A zero-width space keeps empty lines one row tall.
          <div key={i}>{l || "​"}</div>
        ))}
      </div>
    </div>
  );
}
