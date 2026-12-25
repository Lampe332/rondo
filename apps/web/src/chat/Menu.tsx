// A "Mehr" button and its menu: beside the button on wide screens, a sheet from below on a phone.
// It looks like the persona menu (`.pm`, style.css), whose items are choices; these are actions.

import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent as ReactKeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useMenu } from "../persona/menu";
import { Icon, type IconName } from "../ui";

export type MenuItem = {
  key: string;
  icon: IconName;
  label: string;
  /** A second, quieter line. */
  note?: string;
  disabled?: boolean;
  /** Something there waits for you: a dot, said as `mark`. */
  mark?: string;
  /** An address, or what a tap does. */
  href?: string;
  run?: () => void;
};

type Props = {
  label: string;
  title?: string;
  items: MenuItem[];
  className?: string;
  /** Says that one of the items carries a mark. */
  mark?: string;
  /** Before the button takes the focus: what is selected in the page may be read here. */
  onPress?: (button: HTMLElement) => void;
  children?: ReactNode;
};

const EDGE = 8;
const WIDTH = 264;

export function MoreMenu({ label, title = label, items, className = "", mark, onPress, children }: Props) {
  const { open, setOpen, button, close } = useMenu();
  return (
    <>
      <button
        ref={button}
        type="button"
        className={`icon-btn cv-more ${className}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={mark ? `${label}, ${mark}` : label}
        title={title}
        onPointerDown={(e) => onPress?.(e.currentTarget)}
        onMouseDown={onPress && ((e) => e.preventDefault())}
        onClick={(e) => {
          if (e.detail === 0) onPress?.(e.currentTarget); // opened with the keyboard
          setOpen(!open);
        }}
      >
        {children ?? <Icon name="more" small />}
        {mark && <i className="cv-dot" aria-hidden="true" />}
      </button>
      {open && <Popup label={label} items={items} anchor={button.current} onClose={close} />}
    </>
  );
}

function Popup({ label, items, anchor, onClose }: { label: string; items: MenuItem[]; anchor: HTMLElement | null; onClose: (refocus: boolean) => void }) {
  const [sheet] = useState(() => window.matchMedia("(max-width: 767px)").matches);
  const [place, setPlace] = useState<CSSProperties | undefined>(undefined);
  const [up, setUp] = useState(false);
  const menu = useRef<HTMLDivElement>(null);

  // Below the button, or above it where there is more room; never outside the window.
  useLayoutEffect(() => {
    if (sheet || !anchor) return;
    const fit = () => {
      const r = anchor.getBoundingClientRect();
      const height = menu.current?.scrollHeight ?? 0;
      const below = window.innerHeight - r.bottom - 6 - EDGE;
      const above = r.top - 6 - EDGE;
      const upward = below < height && above > below;
      const width = Math.min(WIDTH, window.innerWidth - 2 * EDGE);
      // It hangs from the button's nearer edge, towards the middle of the window.
      const wish = r.left + r.width / 2 > window.innerWidth / 2 ? r.right - width : r.left;
      const left = Math.min(Math.max(wish, EDGE), window.innerWidth - EDGE - width);
      setUp(upward);
      setPlace(upward ? { left, width, bottom: window.innerHeight - r.top + 6, maxHeight: Math.max(160, above) } : { left, width, top: r.bottom + 6, maxHeight: Math.max(160, below) });
    };
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, [anchor, sheet]);

  const all = () => [...(menu.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? [])];
  useEffect(() => {
    all()[0]?.focus({ preventScroll: true });
  }, []);

  const onKey = (e: ReactKeyboardEvent) => {
    const list = all();
    const at = list.indexOf(document.activeElement as HTMLElement);
    const to = (i: number) => {
      e.preventDefault();
      list[(i + list.length) % list.length]?.focus();
    };
    if (e.key === "ArrowDown") to(at + 1);
    else if (e.key === "ArrowUp") to(at < 0 ? list.length - 1 : at - 1);
    else if (e.key === "Home") to(0);
    else if (e.key === "End") to(list.length - 1);
    else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose(true);
    } else if (e.key === "Tab") onClose(false);
  };

  return createPortal(
    <>
      <div className={`pm-scrim${sheet ? " sheet" : ""}`} onPointerDown={() => onClose(false)} aria-hidden="true" />
      <div ref={menu} className={`pm cv-menu${sheet ? " sheet" : up ? "" : " down"}`} role="menu" aria-label={label} style={place} onKeyDown={onKey}>
        {sheet && <i className="pm-grab" aria-hidden="true" />}
        <div className="pm-list">
          {items.map((o) => {
            const inner = (
              <>
                <span className="pm-ico">
                  <Icon name={o.icon} small />
                </span>
                <span className="pm-text">
                  <b>{o.label}</b>
                  {o.note && <small>{o.note}</small>}
                </span>
                {o.mark && <i className="cv-dot" role="img" aria-label={o.mark} title={o.mark} />}
              </>
            );
            return o.href ? (
              <a key={o.key} role="menuitem" tabIndex={-1} className="pm-item" href={o.href} onClick={() => onClose(false)}>
                {inner}
              </a>
            ) : (
              <button
                key={o.key}
                type="button"
                role="menuitem"
                tabIndex={-1}
                className="pm-item"
                disabled={o.disabled}
                // The selected text stays selected while its menu is used.
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  onClose(true);
                  o.run?.();
                }}
              >
                {inner}
              </button>
            );
          })}
        </div>
      </div>
    </>,
    document.body,
  );
}
