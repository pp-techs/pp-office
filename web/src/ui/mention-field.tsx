// A comment box that offers the host's people after an `@`.

import { useLayoutEffect, useRef, useState } from "react";
import { usePeople, type Person } from "../embed";

/** Lower case without Vietnamese marks, so "binh" finds "Bình". */
const plain = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

/** The `@…` that ends at the caret, if one is being typed. */
function typed(value: string, caret: number): { start: number; query: string } | null {
  const m = /(^|\s)@([^@\n]{0,30})$/.exec(value.slice(0, caret));
  return m ? { start: caret - m[2].length - 1, query: plain(m[2]) } : null;
}

type Field = HTMLInputElement & HTMLTextAreaElement;

export function MentionField({
  multiline,
  value,
  onValue,
  onKeyDown,
  ...rest
}: { multiline?: boolean; value: string; onValue: (value: string) => void; onKeyDown?: (e: React.KeyboardEvent) => void } & Omit<React.TextareaHTMLAttributes<HTMLTextAreaElement>, "value" | "onChange" | "onKeyDown">) {
  const people = usePeople();
  const field = useRef<Field>(null);
  const [caret, setCaret] = useState<number | null>(null);
  const [active, setActive] = useState(0);
  const at = caret == null ? null : typed(value, caret);
  const found = at ? people.filter((p) => plain(p.name).includes(at.query)).slice(0, 8) : [];

  // Opens upward when the window has more room above the box than below it.
  const [up, setUp] = useState(false);
  const open = found.length > 0;
  useLayoutEffect(() => {
    if (!open || !field.current) return;
    const r = field.current.getBoundingClientRect();
    setUp(window.innerHeight - r.bottom < 230 && r.top > window.innerHeight - r.bottom);
  }, [open]);

  const pick = (person: Person) => {
    const before = `${value.slice(0, at!.start)}@${person.name} `;
    onValue(before + value.slice(caret!));
    setCaret(null);
    requestAnimationFrame(() => {
      field.current?.focus();
      field.current?.setSelectionRange(before.length, before.length);
    });
  };

  const keys = (e: React.KeyboardEvent) => {
    if (found.length > 0 && !e.ctrlKey && !e.metaKey && !e.altKey && !e.nativeEvent.isComposing) {
      const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? found.length - 1 : 0;
      if (step) setActive((active + step) % found.length);
      else if (e.key === "Enter" || e.key === "Tab") pick(found[active % found.length]);
      else if (e.key === "Escape") setCaret(null);
      else return onKeyDown?.(e);
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    onKeyDown?.(e);
  };

  const Tag = (multiline ? "textarea" : "input") as "textarea";
  return (
    <span className="mention-field">
      <Tag
        {...rest}
        ref={field}
        value={value}
        onChange={(e) => {
          onValue(e.target.value);
          setCaret(e.target.selectionStart);
          setActive(0);
        }}
        onKeyDown={keys}
        onBlur={() => setCaret(null)}
      />
      {found.length > 0 && (
        <span className={`mention-list${up ? " up" : ""}`} role="listbox">
          {found.map((p, i) => (
            <span
              key={p.id}
              role="option"
              aria-selected={i === active % found.length}
              // Before the box can lose the keyboard.
              onMouseDown={(e) => {
                e.preventDefault();
                pick(p);
              }}
            >
              {p.name}
            </span>
          ))}
        </span>
      )}
    </span>
  );
}
